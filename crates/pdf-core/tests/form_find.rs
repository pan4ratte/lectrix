//! Find fields (section 6.15): the fields proposed for the sample flat form, measured
//! against the fields it asks for; none on a page that asks for none; none over the
//! form's own fields; and the found fields made in one undo step, as the app makes them.

mod common;

use common::{out_dir, qpdf_check, writing};
use pdf_core::forms::create::NewKind;
use pdf_core::forms::design::form_design;
use pdf_core::forms::edit::FormEdit;
use pdf_core::forms::find::Found;
use pdf_core::forms::{FieldKind, page_fields};
use pdf_core::ops::Operation;
use pdf_core::save::{SaveKind, save_atomic};
use pdf_core::session::Session;
use pdf_core::testgen::{FLAT_FORM_FIELDS, flat_form_document};

fn sample(name: &str) -> std::path::PathBuf {
    let dir = out_dir("form_find");
    let path = dir.join(name);
    writing(|| save_atomic(&flat_form_document().unwrap(), SaveKind::Full, None, &path).unwrap());
    path
}

fn within(rect: [f64; 4], zone: [f64; 4]) -> bool {
    rect[0] >= zone[0] && rect[1] >= zone[1] && rect[2] <= zone[2] && rect[3] <= zone[3]
}

/// What was found against what the page asks for: (expected entries missed, found fields
/// not expected).
fn measure(found: &[Found]) -> (Vec<String>, Vec<String>) {
    let mut left: Vec<&Found> = found.iter().collect();
    let mut missed = Vec::new();
    for (page, kind, name, zone) in FLAT_FORM_FIELDS {
        match left.iter().position(|f| {
            f.page == *page
                && f.kind == *kind
                && f.name.as_deref() == Some(*name)
                && within(f.rect, *zone)
        }) {
            Some(i) => {
                left.remove(i);
            }
            None => missed.push(format!("{kind:?} {name} in {zone:?}")),
        }
    }
    let extra = left
        .iter()
        .map(|f| format!("page {} {:?} {:?} at {:?}", f.page, f.kind, f.name, f.rect))
        .collect();
    (missed, extra)
}

#[test]
fn the_sample_flat_form_is_found_in_full() {
    let path = sample("flat.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let (found, _) = session.find_fields(0..10).unwrap();
    let (missed, extra) = measure(&found);
    assert!(
        missed.is_empty() && extra.is_empty(),
        "missed {missed:#?}\nextra {extra:#?}"
    );

    // Each option of a kind found.
    let comb = found
        .iter()
        .find(|f| f.name.as_deref() == Some("Postal code"))
        .unwrap();
    assert_eq!(comb.comb, Some(6));
    let comments = found
        .iter()
        .find(|f| f.name.as_deref() == Some("Comments"))
        .unwrap();
    assert!(comments.multiline);
    let full = found
        .iter()
        .find(|f| f.name.as_deref() == Some("Full legal name"))
        .unwrap();
    assert_eq!(full.tooltip, "1 Full legal name (as on your passport)");
    let radios: Vec<&Found> = found.iter().filter(|f| f.kind == NewKind::Radio).collect();
    assert!(
        radios
            .iter()
            .all(|r| r.group == radios[0].group && r.group.is_some())
    );
    let choices: Vec<&str> = radios.iter().filter_map(|r| r.choice.as_deref()).collect();
    assert_eq!(choices, ["Email", "Phone", "Post"]);
    // In reading order: the first row's two fields, then the next.
    let names: Vec<&str> = found
        .iter()
        .take(3)
        .filter_map(|f| f.name.as_deref())
        .collect();
    assert_eq!(names, ["Name", "Date", "Address"]);
    session.close();
}

#[test]
fn found_fields_are_made_in_one_step_and_found_again_nowhere() {
    let path = sample("made.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let (found, _) = session.find_fields(0..2).unwrap();
    let change = session
        .apply(Operation::EditForm {
            edit: FormEdit::AddFound(found.clone()),
        })
        .unwrap();
    assert_eq!(change.created_widgets.len(), found.len());
    assert_eq!(change.state.undo_name.as_deref(), Some("Find fields"));

    let design = session.form_design().unwrap().0;
    let names: Vec<&str> = design.widgets.iter().map(|w| w.name.as_str()).collect();
    // A name taken already gets the next free one; the radio buttons are one group.
    assert!(
        names.contains(&"Date") && names.contains(&"Date2"),
        "{names:?}"
    );
    let radios: Vec<_> = design
        .widgets
        .iter()
        .filter(|w| w.kind == FieldKind::Radio)
        .collect();
    assert_eq!(radios.len(), 3);
    assert!(
        radios
            .iter()
            .all(|r| r.name == "Contact by" && r.widgets == 3)
    );
    let exports: Vec<&str> = radios
        .iter()
        .map(|r| r.props.export_value.as_str())
        .collect();
    assert_eq!(exports, ["Email", "Phone", "Post"]);
    let comb = design
        .widgets
        .iter()
        .find(|w| w.name == "Postal code")
        .unwrap();
    assert!(comb.props.comb && comb.props.max_len == Some(6));
    let full = design
        .widgets
        .iter()
        .find(|w| w.name == "Full legal name")
        .unwrap();
    assert_eq!(
        full.props.tooltip,
        "1 Full legal name (as on your passport)"
    );
    let sign = design
        .widgets
        .iter()
        .find(|w| w.name == "Signature of applicant")
        .unwrap();
    assert_eq!(sign.kind, FieldKind::Signature);

    // Run again, it finds nothing: every place has its field.
    let (again, _) = session.find_fields(0..2).unwrap();
    assert!(again.is_empty(), "{again:#?}");

    let out = out_dir("form_find").join("made-saved.pdf");
    session.save(SaveKind::Full, Some(out.clone())).unwrap();
    qpdf_check(&out);
    session.undo().unwrap_err();
    session.close();

    // The fields fill in.
    let doc = common::open(&out);
    assert_eq!(page_fields(&doc, 0).unwrap().len(), found.len());
    assert!(form_design(&doc).unwrap().widgets.len() == found.len());
}

#[test]
fn a_find_is_undone_in_one_step() {
    let path = sample("undo.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let (found, _) = session.find_fields(0..1).unwrap();
    session
        .apply(Operation::EditForm {
            edit: FormEdit::AddFound(found),
        })
        .unwrap();
    session.undo().unwrap();
    assert!(session.form_design().unwrap().0.widgets.is_empty());
    session.close();
}
