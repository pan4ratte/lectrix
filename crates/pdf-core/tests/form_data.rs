//! Form data and the flattened copy (section 6.15): values exported as FDF and XFDF and
//! imported back, one undo step, read-only fields filled, what a field can't take refused;
//! a flattened copy that draws the fields (and, if asked, the annotations) into its pages
//! as they print and has no form left.

mod common;

use std::path::{Path, PathBuf};

use common::{open, out_dir, qpdf_check, writing};
use mupdf::TextPageFlags;
use mupdf::pdf::PdfDocument;
use pdf_core::annot::{Body, NewAnnotation, Rgb};
use pdf_core::forms::data::{self, DataValue, FieldData};
use pdf_core::forms::{FieldValue, FormField};
use pdf_core::geometry::Point;
use pdf_core::ops::Operation;
use pdf_core::save::{SaveKind, save_atomic};
use pdf_core::session::Session;
use pdf_core::testgen::form_document;

fn form_file(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    let doc = form_document().unwrap();
    writing(|| save_atomic(&doc, SaveKind::Full, None, &path)).unwrap();
    path
}

fn field(session: &Session, page: usize, name: &str) -> FormField {
    session
        .page_fields(page)
        .unwrap()
        .0
        .into_iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no field {name}"))
}

fn fill(session: &Session, page: usize, name: &str, value: FieldValue) {
    let id = field(session, page, name).id;
    session
        .apply(Operation::SetFieldValue { page, id, value })
        .unwrap();
}

fn text(s: &str) -> FieldValue {
    FieldValue::Text(s.into())
}

/// The sample form filled in: text with a line break and letters outside Latin-1, a
/// checkbox, a radio button, a dropdown and a list with two items.
fn filled_session(path: &Path) -> Session {
    let (session, _) = Session::open(path, None).unwrap();
    fill(&session, 0, "name", text("Anna Ïvanova (Ann)"));
    fill(&session, 0, "notes", text("first line\nsecond line"));
    fill(&session, 0, "agree", FieldValue::Checked(true));
    let blue = session
        .page_fields(0)
        .unwrap()
        .0
        .into_iter()
        .filter(|f| f.name == "colour")
        .nth(2)
        .unwrap();
    session
        .apply(Operation::SetFieldValue {
            page: 0,
            id: blue.id,
            value: FieldValue::Checked(true),
        })
        .unwrap();
    let country = field(&session, 0, "country");
    let last = country.options.last().unwrap().value.clone();
    fill(&session, 0, "country", FieldValue::Choice(vec![last]));
    let langs = field(&session, 0, "langs");
    let two = langs
        .options
        .iter()
        .take(2)
        .map(|o| o.value.clone())
        .collect();
    fill(&session, 0, "langs", FieldValue::Choice(two));
    session
}

/// What the viewer reads of every field, by name and widget order.
fn shown(session: &Session) -> Vec<(String, String, bool, Vec<String>)> {
    let mut out = Vec::new();
    for page in 0..2 {
        for f in session.page_fields(page).unwrap().0 {
            out.push((f.name, f.text, f.checked, f.selected));
        }
    }
    out
}

#[test]
fn values_go_out_and_come_back_in_as_fdf_and_xfdf() {
    let dir = out_dir("form-data-round-trip");
    let filled = filled_session(&form_file(&dir, "filled.pdf"));
    let values = filled.form_values().unwrap();
    // Every field with a value of its own, empty ones too; no push buttons or signatures.
    let names: Vec<&str> = values.iter().map(|v| v.name.as_str()).collect();
    for name in [
        "name", "notes", "code", "agree", "plain", "colour", "country", "langs",
    ] {
        assert!(names.contains(&name), "{name} missing from {names:?}");
    }
    assert!(values.contains(&FieldData {
        name: "agree".into(),
        value: DataValue::Name("Yes".into()),
    }));
    assert!(values.contains(&FieldData {
        name: "colour".into(),
        value: DataValue::Name("Blue".into()),
    }));
    assert!(
        values
            .iter()
            .any(|v| v.name == "langs" && matches!(&v.value, DataValue::Items(i) if i.len() == 2))
    );

    for (format, bytes) in [
        ("fdf", data::write_fdf(&values, Some("filled.pdf"))),
        (
            "xfdf",
            data::write_xfdf(&values, Some("filled.pdf")).into_bytes(),
        ),
    ] {
        std::fs::write(dir.join(format!("values.{format}")), &bytes).unwrap();
        let read = data::read_file(&bytes).unwrap();
        let (empty, _) =
            Session::open(&form_file(&dir, &format!("empty-{format}.pdf")), None).unwrap();
        let change = empty
            .apply(Operation::ImportFormData { values: read })
            .unwrap();
        let report = change.form_import.unwrap();
        assert!(report.filled >= 6, "{format}: {report:?}");
        assert!(report.unknown.is_empty(), "{format}: {report:?}");
        assert!(report.refused.is_empty(), "{format}: {report:?}");
        assert_eq!(shown(&empty), shown(&filled), "{format}");
        assert_eq!(
            empty.info().unwrap().state.undo_name.as_deref(),
            Some("Import form data")
        );

        let out = dir.join(format!("imported-{format}.pdf"));
        writing(|| empty.save(SaveKind::Full, Some(out.clone()))).unwrap();
        qpdf_check(&out);
    }
}

#[test]
fn import_fills_read_only_fields_and_reports_what_it_couldnt() {
    let dir = out_dir("form-data-import");
    let (session, _) = Session::open(&form_file(&dir, "form.pdf"), None).unwrap();
    let before = shown(&session);
    let values = vec![
        FieldData {
            name: "locked".into(),
            value: DataValue::Text("Set by import".into()),
        },
        FieldData {
            name: "no such field".into(),
            value: DataValue::Text("x".into()),
        },
        FieldData {
            name: "country".into(),
            value: DataValue::Text("Atlantis".into()),
        },
        FieldData {
            name: "name".into(),
            value: DataValue::Text("Bob".into()),
        },
        FieldData {
            name: "agree".into(),
            value: DataValue::Name("NotAState".into()),
        },
    ];
    let change = session.apply(Operation::ImportFormData { values }).unwrap();
    let report = change.form_import.unwrap();
    assert_eq!(report.filled, 2, "{report:?}");
    assert_eq!(report.unknown, vec!["no such field".to_owned()]);
    assert_eq!(
        report.refused,
        vec!["country".to_owned(), "agree".to_owned()]
    );
    assert_eq!(field(&session, 0, "locked").text, "Set by import");
    assert_eq!(field(&session, 0, "name").text, "Bob");

    // One undo step takes it all back.
    session.undo().unwrap();
    assert_eq!(shown(&session), before);
}

#[test]
fn a_file_that_is_not_form_data_is_refused() {
    assert!(matches!(
        data::read_file(b"%PDF-1.7\n1 0 obj<<>>endobj\n"),
        Err(pdf_core::Error::FormData(_))
    ));
}

fn page_text(doc: &PdfDocument, page: i32) -> String {
    let page = doc.load_page(page).unwrap();
    page.to_text_page(TextPageFlags::empty())
        .unwrap()
        .to_text()
        .unwrap()
}

fn annotation_subtypes(doc: &PdfDocument, page: i32) -> Vec<String> {
    let page = doc.find_page(page).unwrap();
    let Some(annots) = page.get_dict("Annots").unwrap() else {
        return Vec::new();
    };
    pdf_core::objects::array_items(&annots)
        .unwrap()
        .iter()
        .map(|a| {
            String::from_utf8_lossy(&a.get_dict("Subtype").unwrap().unwrap().as_name().unwrap())
                .into_owned()
        })
        .collect()
}

#[test]
fn a_flattened_copy_draws_the_fields_into_the_pages_and_has_no_form() {
    let dir = out_dir("flatten");
    let path = form_file(&dir, "form.pdf");
    let session = filled_session(&path);
    session
        .apply(Operation::AddAnnotation {
            annotation: NewAnnotation {
                page: 0,
                body: Body::Note {
                    at: Point { x: 300.0, y: 300.0 },
                    text: "A note".into(),
                },
                color: Rgb {
                    r: 1.0,
                    g: 0.8,
                    b: 0.0,
                },
                opacity: 1.0,
                author: "Tester".into(),
            },
        })
        .unwrap();
    // Fields that have no appearances yet are drawn on screen by MuPDF and in the copy by
    // Lectrix (ADR 0038); these get Lectrix's in the document too, so the pages compare.
    fill(&session, 0, "code", text("ABC123"));
    fill(&session, 0, "plain", FieldValue::Checked(true));
    let revision = session.info().unwrap().state.revision;
    let count = session.flatten_count().unwrap();
    assert!(count.fields >= 13 && count.annotations == 1, "{count:?}");

    // Fields only: the note stays, as an annotation.
    let out = dir.join("flattened.pdf");
    let done = writing(|| session.flatten_copy(&out, false)).unwrap();
    assert_eq!(done.flattened.fields, count.fields);
    assert_eq!(done.flattened.annotations, 0);
    qpdf_check(&out);
    let copy = open(&out);
    assert!(
        copy.catalog()
            .unwrap()
            .get_dict("AcroForm")
            .unwrap()
            .is_none()
    );
    assert_eq!(annotation_subtypes(&copy, 0), vec!["Text", "Popup"]);
    assert!(annotation_subtypes(&copy, 1).is_empty());
    let text = page_text(&copy, 0);
    assert!(text.contains("Anna Ïvanova (Ann)"), "{text}");
    assert!(text.contains("second line"), "{text}");
    // Each page looks as the document's prints, turned fields and the turned page with
    // its CropBox off (0, 0) too.
    let (flat, _) = Session::open(&out, None).unwrap();
    for page in 0..2 {
        let printed = session.print_list(page, false).unwrap().0;
        let printed = pdf_core::render::render_rgba(&printed, 1.0, None).unwrap();
        let copy = flat.print_list(page, false).unwrap().0;
        let copy = pdf_core::render::render_rgba(&copy, 1.0, None).unwrap();
        assert_eq!((copy.width, copy.height), (printed.width, printed.height));
        let differ = copy
            .data
            .chunks(4)
            .zip(printed.data.chunks(4))
            .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 24))
            .count();
        assert!(differ < 40, "page {page}: {differ} pixels differ");
    }
    // The document itself is as it was.
    assert_eq!(session.info().unwrap().state.revision, revision);
    assert!(!session.page_fields(0).unwrap().0.is_empty());

    // With the annotations: nothing interactive left.
    let out = dir.join("flattened-all.pdf");
    let done = writing(|| session.flatten_copy(&out, true)).unwrap();
    assert_eq!(done.flattened.annotations, 1);
    qpdf_check(&out);
    let copy = open(&out);
    assert!(annotation_subtypes(&copy, 0).is_empty());
}

#[test]
fn a_flattened_copy_leaves_out_what_does_not_print() {
    let dir = out_dir("flatten-print");
    let doc = form_document().unwrap();
    // The "name" field set not to print (as a form's Print button often is).
    let page = doc.find_page(0).unwrap();
    let annots = page.get_dict("Annots").unwrap().unwrap();
    for mut w in pdf_core::objects::array_items(&annots).unwrap() {
        if w.get_dict("T")
            .unwrap()
            .map(|t| t.as_string_lossy().unwrap())
            .as_deref()
            == Some("name")
        {
            w.dict_put("F", mupdf::pdf::PdfObject::new_int(0).unwrap())
                .unwrap();
        }
    }
    let path = dir.join("form.pdf");
    writing(|| save_atomic(&doc, SaveKind::Full, None, &path)).unwrap();
    let (session, _) = Session::open(&path, None).unwrap();
    fill(&session, 0, "name", text("Not printed"));
    fill(&session, 0, "code", text("ABC123"));
    let out = dir.join("flattened.pdf");
    writing(|| session.flatten_copy(&out, false)).unwrap();
    qpdf_check(&out);
    let text = page_text(&open(&out), 0);
    assert!(!text.contains("Not printed"), "{text}");
    assert!(text.contains('A') && text.contains('3'), "{text}");
    // Its own file is refused as the target.
    assert!(session.flatten_copy(&path, false).is_err());
}
