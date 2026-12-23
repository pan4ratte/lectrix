//! Form filling (section 6.15): reading fields, filling each type in, clearing the form,
//! hybrid and dynamic XFA, and what a fill writes.

mod common;

use std::path::{Path, PathBuf};

use common::{objects_written_after, open, out_dir, qpdf_check, writing};
use mupdf::pdf::{PdfDocument, PdfObject};
use pdf_core::Error;
use pdf_core::forms::xfa::{XfaForm, xfa_form};
use pdf_core::forms::{FieldKind, FieldValue, FormField, page_fields, reset_form, set_field_value};
use pdf_core::objects;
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

fn field<'a>(fields: &'a [FormField], name: &str) -> &'a FormField {
    fields
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no field {name}"))
}

fn fields(doc: &PdfDocument, page: usize) -> Vec<FormField> {
    page_fields(doc, page).unwrap()
}

fn fill(doc: &mut PdfDocument, page: usize, name: &str, value: FieldValue) -> pdf_core::Result<()> {
    let id = field(&fields(doc, page), name).id;
    set_field_value(doc, page, id, &value)
}

fn text(s: &str) -> FieldValue {
    FieldValue::Text(s.into())
}

/// The field object of `name` (top level, as `form_document` makes them).
fn field_object(doc: &PdfDocument, name: &str) -> PdfObject {
    let form = doc
        .catalog()
        .unwrap()
        .get_dict("AcroForm")
        .unwrap()
        .unwrap();
    let list = form.get_dict("Fields").unwrap().unwrap();
    objects::array_items(&list)
        .unwrap()
        .into_iter()
        .find(|f| {
            f.get_dict("T")
                .unwrap()
                .is_some_and(|t| t.as_string().unwrap() == name)
        })
        .unwrap()
}

fn name_value(obj: &PdfObject, key: &str) -> Option<String> {
    obj.get_dict(key)
        .unwrap()
        .filter(|v| v.is_name().unwrap())
        .map(|v| String::from_utf8_lossy(&v.as_name().unwrap()).into_owned())
}

fn kids(obj: &PdfObject) -> Vec<PdfObject> {
    objects::array_items(&obj.get_dict("Kids").unwrap().unwrap()).unwrap()
}

/// The decompressed normal appearance of a widget.
fn appearance(widget: &PdfObject) -> String {
    let n = widget
        .get_dict("AP")
        .unwrap()
        .unwrap()
        .get_dict("N")
        .unwrap()
        .unwrap();
    String::from_utf8_lossy(&n.read_stream().unwrap()).into_owned()
}

#[test]
fn reads_every_field_in_tab_order() {
    let doc = form_document().unwrap();
    let page1 = fields(&doc, 0);
    let names: Vec<&str> = page1.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "name", "notes", "code", "agree", "plain", "colour", "colour", "colour", "country",
            "langs", "locked", "turned", "address", "pin"
        ]
    );
    let name = field(&page1, "name");
    assert_eq!(name.kind, FieldKind::Text);
    assert_eq!(name.tooltip.as_deref(), Some("Full name"));
    assert_eq!(name.font_size, 12.0);
    // View space: y down from the top of the page.
    assert_eq!(name.rect, [150.0, 792.0 - 736.0, 450.0, 792.0 - 714.0]);
    assert!(field(&page1, "notes").multiline);
    let code = field(&page1, "code");
    assert!(code.comb && code.max_len == Some(6));
    assert!(field(&page1, "pin").password);
    assert_eq!(field(&page1, "turned").turn, 90);
    assert!(field(&page1, "locked").read_only);
    assert_eq!(field(&page1, "locked").text, "Fixed value");

    let colours: Vec<&FormField> = page1.iter().filter(|f| f.name == "colour").collect();
    assert_eq!(
        colours.iter().map(|f| f.checked).collect::<Vec<_>>(),
        [false, true, false]
    );
    assert!(
        colours
            .iter()
            .all(|f| f.kind == FieldKind::Radio && !f.can_uncheck)
    );

    let country = field(&page1, "country");
    assert_eq!(country.kind, FieldKind::Combo);
    assert_eq!(country.selected, ["fr"]);
    assert_eq!(country.options[1].label, "Germany");
    assert!(field(&page1, "langs").multi_select);

    // Page 2 is turned 90 degrees with a CropBox from (36, 36): its fields in view space,
    // and their text turned back against the page.
    let page2 = fields(&doc, 1);
    let city = field(&page2, "city");
    assert!(city.required);
    assert_eq!(city.turn, 270);
    let [x0, y0, x1, y1] = city.rect;
    assert!(
        x0 >= 0.0 && y0 >= 0.0 && x1 <= 744.0 && y1 <= 564.0,
        "{:?}",
        city.rect
    );
    assert!((x1 - x0 - 22.0).abs() < 0.01 && (y1 - y0 - 300.0).abs() < 0.01);
    assert_ne!(
        field(&page2, "address").id,
        field(&page1, "address").id,
        "each page has a widget of its own"
    );
}

#[test]
fn text_fill_writes_value_and_appearance_and_round_trips() {
    let dir = out_dir("forms-text");
    let path = form_file(&dir, "form.pdf");
    let mut doc = open(&path);
    fill(&mut doc, 0, "name", text("Ada Lovelace")).unwrap();
    fill(
        &mut doc,
        0,
        "notes",
        text("First line\nSecond line, which is long enough to wrap in the field"),
    )
    .unwrap();
    fill(&mut doc, 0, "code", text("12345678")).unwrap();
    fill(&mut doc, 0, "pin", text("secret")).unwrap();
    fill(&mut doc, 0, "turned", text("Turned")).unwrap();
    let out = dir.join("filled.pdf");
    writing(|| save_atomic(&doc, SaveKind::Incremental, Some(&path), &out)).unwrap();
    qpdf_check(&out);

    let doc = open(&out);
    let page = fields(&doc, 0);
    assert_eq!(field(&page, "name").text, "Ada Lovelace");
    assert!(field(&page, "notes").text.starts_with("First line\nSecond"));
    // Comb: cut to MaxLen.
    assert_eq!(field(&page, "code").text, "123456");
    let notes = field_object(&doc, "notes");
    let v = notes.get_dict("V").unwrap().unwrap();
    assert!(
        v.as_string().unwrap().contains('\r'),
        "line breaks as Acrobat writes them"
    );

    let name = field_object(&doc, "name");
    let ap = appearance(&name);
    assert!(
        ap.contains("/Tx BMC") && ap.contains("(Ada Lovelace) Tj"),
        "{ap}"
    );
    // A password shows stars.
    let pin = appearance(&field_object(&doc, "pin"));
    assert!(
        pin.contains("(******) Tj") && !pin.contains("secret"),
        "{pin}"
    );
    // MK /R 90 turns the appearance with its matrix.
    let turned = field_object(&doc, "turned");
    let n = turned
        .get_dict("AP")
        .unwrap()
        .unwrap()
        .get_dict("N")
        .unwrap()
        .unwrap();
    let matrix = objects::numbers(&n.get_dict("Matrix").unwrap().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(matrix, [0.0, 1.0, -1.0, 0.0, 0.0, 0.0]);
}

#[test]
fn text_in_other_scripts_is_written_with_fonts_that_have_it() {
    let dir = out_dir("forms-scripts");
    let path = form_file(&dir, "form.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let id = |page: usize, name: &str| {
        let (fields, _) = session.page_fields(page).unwrap();
        field(&fields, name).id
    };
    let values = [
        ("name", "Иванов Пётр"),
        ("notes", "Łódź żółć Řeřicha Tiếng Việt €"),
        ("address", "東京都千代田区"),
    ];
    let mut cjk = true;
    for (name, value) in values {
        let filled = session.apply(Operation::SetFieldValue {
            page: 0,
            id: id(0, name),
            value: text(value),
        });
        match filled {
            // No CJK font installed (a minimal CI image): then only that fill is refused.
            Err(Error::UnwritableText(chars)) if name == "address" => {
                assert_eq!(chars, value);
                cjk = false;
            }
            filled => {
                filled.unwrap();
            }
        }
    }
    // The page's text, appearances included, reads back as typed: the fonts map to
    // Unicode.
    let (page_text, _) = session.page_text(0).unwrap();
    let plain = page_text.plain_text();
    for (name, value) in values {
        if name == "address" && !cjk {
            continue;
        }
        assert!(plain.contains(value), "{value} in {plain}");
    }
    // The address shows on page 2 too, from the same value.
    if cjk {
        let (page2, _) = session.page_fields(1).unwrap();
        assert_eq!(field(&page2, "address").text, "東京都千代田区");
    }
    let out = dir.join("scripts.pdf");
    writing(|| session.save(SaveKind::Incremental, Some(out.clone()))).unwrap();
    session.close();
    qpdf_check(&out);
}

#[test]
fn text_that_needs_shaping_is_refused() {
    let mut doc = form_document().unwrap();
    let err = fill(&mut doc, 0, "name", text("مرحبا")).unwrap_err();
    assert!(matches!(err, Error::UnwritableText(_)), "{err:?}");
}

#[test]
fn checkboxes_switch_their_state() {
    let mut doc = form_document().unwrap();
    fill(&mut doc, 0, "agree", FieldValue::Checked(true)).unwrap();
    let agree = field_object(&doc, "agree");
    assert_eq!(name_value(&agree, "V").as_deref(), Some("Yes"));
    assert_eq!(name_value(&agree, "AS").as_deref(), Some("Yes"));
    assert!(field(&fields(&doc, 0), "agree").checked);
    fill(&mut doc, 0, "agree", FieldValue::Checked(false)).unwrap();
    let agree = field_object(&doc, "agree");
    assert_eq!(name_value(&agree, "V").as_deref(), Some("Off"));
    assert_eq!(name_value(&agree, "AS").as_deref(), Some("Off"));

    // A checkbox without appearances gets them, so being checked shows everywhere.
    fill(&mut doc, 0, "plain", FieldValue::Checked(true)).unwrap();
    let plain = field_object(&doc, "plain");
    assert_eq!(name_value(&plain, "AS").as_deref(), Some("Yes"));
    let ap = appearance_state(&plain, "Yes");
    assert!(ap.contains("/ZaDb") && ap.contains("(4) Tj"), "{ap}");
    assert!(field(&fields(&doc, 0), "plain").checked);
}

fn appearance_state(widget: &PdfObject, state: &str) -> String {
    let n = widget
        .get_dict("AP")
        .unwrap()
        .unwrap()
        .get_dict("N")
        .unwrap()
        .unwrap();
    let s = n.get_dict(state).unwrap().unwrap();
    String::from_utf8_lossy(&s.read_stream().unwrap()).into_owned()
}

#[test]
fn radio_buttons_turn_on_one_at_a_time() {
    let mut doc = form_document().unwrap();
    let red = fields(&doc, 0)
        .into_iter()
        .find(|f| f.name == "colour")
        .unwrap();
    set_field_value(&mut doc, 0, red.id, &FieldValue::Checked(true)).unwrap();
    let colour = field_object(&doc, "colour");
    assert_eq!(name_value(&colour, "V").as_deref(), Some("Red"));
    let states: Vec<Option<String>> = kids(&colour).iter().map(|k| name_value(k, "AS")).collect();
    assert_eq!(
        states,
        [Some("Red".into()), Some("Off".into()), Some("Off".into())]
    );
    // NoToggleToOff: clicking the one that is on leaves it on.
    set_field_value(&mut doc, 0, red.id, &FieldValue::Checked(false)).unwrap();
    assert_eq!(
        name_value(&field_object(&doc, "colour"), "V").as_deref(),
        Some("Red")
    );
}

#[test]
fn choices_are_checked_against_the_items() {
    let mut doc = form_document().unwrap();
    fill(
        &mut doc,
        0,
        "country",
        FieldValue::Choice(vec!["pl".into()]),
    )
    .unwrap();
    let country = field_object(&doc, "country");
    assert_eq!(
        country.get_dict("V").unwrap().unwrap().as_string().unwrap(),
        "pl"
    );
    // The appearance shows the label, not the value.
    assert!(appearance(&country).contains("(Poland) Tj"));
    let err = fill(
        &mut doc,
        0,
        "country",
        FieldValue::Choice(vec!["xx".into()]),
    )
    .unwrap_err();
    assert!(matches!(err, Error::InvalidArgument(_)));
    let err = fill(
        &mut doc,
        0,
        "country",
        FieldValue::Choice(vec!["fr".into(), "de".into()]),
    )
    .unwrap_err();
    assert!(matches!(err, Error::InvalidArgument(_)));

    fill(
        &mut doc,
        0,
        "langs",
        FieldValue::Choice(vec!["Polish".into(), "French".into()]),
    )
    .unwrap();
    let langs = field_object(&doc, "langs");
    let v = objects::array_items(&langs.get_dict("V").unwrap().unwrap()).unwrap();
    assert_eq!(v.len(), 2);
    let i = objects::numbers(&langs.get_dict("I").unwrap().unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(i, [1.0, 3.0]);
    assert_eq!(
        field(&fields(&doc, 0), "langs").selected,
        ["Polish", "French"]
    );
}

#[test]
fn read_only_fields_are_refused() {
    let mut doc = form_document().unwrap();
    let err = fill(&mut doc, 0, "locked", text("x")).unwrap_err();
    assert!(matches!(err, Error::FieldReadOnly));
}

#[test]
fn a_fill_changes_only_the_value_and_appearance() {
    let dir = out_dir("forms-minimal");
    let path = form_file(&dir, "form.pdf");
    let before = open(&path);
    let keys = |o: &PdfObject| -> Vec<(String, String)> {
        objects::dict_entries(o)
            .unwrap()
            .into_iter()
            .map(|(k, v)| {
                (
                    String::from_utf8_lossy(&k.as_name().unwrap()).into_owned(),
                    v.to_string(),
                )
            })
            .filter(|(k, _)| !matches!(k.as_str(), "V" | "AP" | "AS" | "I"))
            .collect()
    };
    let name_before = keys(&field_object(&before, "name"));
    let agree_before = keys(&field_object(&before, "agree"));
    drop(before);

    let mut doc = open(&path);
    fill(&mut doc, 0, "name", text("Ada")).unwrap();
    fill(&mut doc, 0, "agree", FieldValue::Checked(true)).unwrap();
    let out = dir.join("filled.pdf");
    writing(|| save_atomic(&doc, SaveKind::Incremental, Some(&path), &out)).unwrap();
    qpdf_check(&out);

    let original_len = std::fs::metadata(&path).unwrap().len() as usize;
    let written = objects_written_after(&std::fs::read(&out).unwrap(), original_len);
    let after = open(&out);
    let name = field_object(&after, "name");
    let agree = field_object(&after, "agree");
    assert_eq!(keys(&name), name_before);
    assert_eq!(keys(&agree), agree_before);
    // The two widgets and the name's new appearance stream; nothing else.
    let ap_stream = name
        .get_dict("AP")
        .unwrap()
        .unwrap()
        .get_dict("N")
        .unwrap()
        .unwrap();
    let expected: std::collections::BTreeSet<u32> = [
        name.as_indirect().unwrap() as u32,
        agree.as_indirect().unwrap() as u32,
        ap_stream.as_indirect().unwrap() as u32,
    ]
    .into();
    assert_eq!(written, expected);
}

#[test]
fn clear_form_restores_defaults() {
    let mut doc = form_document().unwrap();
    fill(&mut doc, 0, "name", text("Ada")).unwrap();
    fill(&mut doc, 0, "agree", FieldValue::Checked(true)).unwrap();
    fill(
        &mut doc,
        0,
        "country",
        FieldValue::Choice(vec!["de".into()]),
    )
    .unwrap();
    fill(
        &mut doc,
        0,
        "langs",
        FieldValue::Choice(vec!["English".into(), "German".into()]),
    )
    .unwrap();
    let red = fields(&doc, 0)
        .into_iter()
        .find(|f| f.name == "colour")
        .unwrap();
    set_field_value(&mut doc, 0, red.id, &FieldValue::Checked(true)).unwrap();

    let changed = reset_form(&mut doc, &[], true).unwrap();
    assert_eq!(changed, 5);
    let page = fields(&doc, 0);
    assert_eq!(field(&page, "name").text, "");
    assert!(!field(&page, "agree").checked);
    assert_eq!(field(&page, "country").selected, ["fr"]);
    assert!(field(&page, "langs").selected.is_empty());
    assert!(field_object(&doc, "langs").get_dict("I").unwrap().is_none());
    let colours: Vec<bool> = page
        .iter()
        .filter(|f| f.name == "colour")
        .map(|f| f.checked)
        .collect();
    assert_eq!(colours, [false, true, false]);
    // A read-only field keeps its value: the user could not fill it back in.
    assert_eq!(field(&page, "locked").text, "Fixed value");
    // Clearing again changes nothing (a checkbox without /AS is off already).
    assert_eq!(reset_form(&mut doc, &[], true).unwrap(), 0);
}

#[test]
fn session_fill_is_one_undo_step_and_unchanged_values_are_no_step() {
    let dir = out_dir("forms-session");
    let path = form_file(&dir, "form.pdf");
    let (session, info) = Session::open(&path, None).unwrap();
    assert_eq!(info.xfa, XfaForm::None);
    let (page, _) = session.page_fields(0).unwrap();
    let name = field(&page, "name").id;
    let change = session
        .apply(Operation::SetFieldValue {
            page: 0,
            id: name,
            value: text("Ada"),
        })
        .unwrap();
    assert_eq!(change.state.revision, 1);
    assert_eq!(change.state.undo_name.as_deref(), Some("Fill in field"));
    assert!(!change.xfa_removed);
    let again = session
        .apply(Operation::SetFieldValue {
            page: 0,
            id: name,
            value: text("Ada"),
        })
        .unwrap();
    assert_eq!(again.state.revision, 1, "the same value is no new step");
    session.undo().unwrap();
    let (page, _) = session.page_fields(0).unwrap();
    assert_eq!(field(&page, "name").text, "");
    let change = session
        .apply(Operation::ResetForm {
            names: Vec::new(),
            exclude: true,
        })
        .unwrap();
    assert!(change.state.undo_name.is_none() || change.state.revision >= 1);
    session.close();
}

/// Adds an XFA version to the form; with `dynamic`, takes the fields out too.
fn with_xfa(doc: &mut PdfDocument, dynamic: bool) {
    let packet = doc
        .new_object_from_str("(<xdp:xdp xmlns:xdp=\"http://ns.adobe.com/xdp/\"/>)")
        .unwrap();
    let mut xfa = doc.new_array().unwrap();
    xfa.array_push(PdfObject::new_string("xdp:xdp").unwrap())
        .unwrap();
    xfa.array_push(packet).unwrap();
    let mut form = doc
        .catalog()
        .unwrap()
        .get_dict("AcroForm")
        .unwrap()
        .unwrap();
    form.dict_put("XFA", xfa).unwrap();
    if dynamic {
        form.dict_put("Fields", doc.new_array().unwrap()).unwrap();
        doc.catalog()
            .unwrap()
            .dict_put("NeedsRendering", PdfObject::new_bool(true))
            .unwrap();
    }
}

#[test]
fn filling_a_hybrid_form_takes_its_xfa_out_in_the_same_step() {
    let dir = out_dir("forms-xfa");
    let path = dir.join("hybrid.pdf");
    let mut doc = form_document().unwrap();
    with_xfa(&mut doc, false);
    writing(|| save_atomic(&doc, SaveKind::Full, None, &path)).unwrap();
    drop(doc);

    let (session, info) = Session::open(&path, None).unwrap();
    assert_eq!(info.xfa, XfaForm::Hybrid);
    let (page, _) = session.page_fields(0).unwrap();
    let change = session
        .apply(Operation::SetFieldValue {
            page: 0,
            id: field(&page, "name").id,
            value: text("Ada"),
        })
        .unwrap();
    assert!(change.xfa_removed);
    let out = dir.join("hybrid-filled.pdf");
    writing(|| session.save(SaveKind::Incremental, Some(out.clone()))).unwrap();
    session.close();
    qpdf_check(&out);
    assert_eq!(xfa_form(&open(&out)).unwrap(), XfaForm::None);

    // Undone, the XFA version is back.
    let (session, _) = Session::open(&path, None).unwrap();
    let (page, _) = session.page_fields(0).unwrap();
    session
        .apply(Operation::SetFieldValue {
            page: 0,
            id: field(&page, "name").id,
            value: text("Ada"),
        })
        .unwrap();
    session.undo().unwrap();
    let out = dir.join("hybrid-undone.pdf");
    writing(|| session.save(SaveKind::Full, Some(out.clone()))).unwrap();
    session.close();
    assert_eq!(xfa_form(&open(&out)).unwrap(), XfaForm::Hybrid);
}

#[test]
fn a_dynamic_xfa_form_is_told_apart() {
    let mut doc = form_document().unwrap();
    with_xfa(&mut doc, true);
    assert_eq!(xfa_form(&doc).unwrap(), XfaForm::Dynamic);
    assert!(!pdf_core::forms::xfa::remove_from_hybrid(&mut doc).unwrap());
}

/// Every field filled in, saved for a look (and for the interop harness's eyes).
#[test]
fn fills_every_field() {
    let dir = out_dir("forms-all");
    let path = form_file(&dir, "form.pdf");
    let mut doc = open(&path);
    fill(&mut doc, 0, "name", text("Ada Lovelace")).unwrap();
    fill(
        &mut doc,
        0,
        "notes",
        text("Łódź, Иванов Пётр, Αθήνα.\nA second line that is long enough to wrap."),
    )
    .unwrap();
    fill(&mut doc, 0, "code", text("AB12CD")).unwrap();
    fill(&mut doc, 0, "agree", FieldValue::Checked(true)).unwrap();
    fill(&mut doc, 0, "plain", FieldValue::Checked(true)).unwrap();
    let blue = fields(&doc, 0)
        .into_iter()
        .filter(|f| f.name == "colour")
        .nth(2)
        .unwrap();
    set_field_value(&mut doc, 0, blue.id, &FieldValue::Checked(true)).unwrap();
    fill(
        &mut doc,
        0,
        "country",
        FieldValue::Choice(vec!["de".into()]),
    )
    .unwrap();
    fill(
        &mut doc,
        0,
        "langs",
        FieldValue::Choice(vec!["French".into(), "Polish".into()]),
    )
    .unwrap();
    fill(&mut doc, 0, "turned", text("Turned text")).unwrap();
    fill(&mut doc, 0, "address", text("10 Downing Street")).unwrap();
    fill(&mut doc, 0, "pin", text("1234")).unwrap();
    fill(&mut doc, 1, "city", text("London")).unwrap();
    let out = dir.join("filled.pdf");
    writing(|| save_atomic(&doc, SaveKind::Incremental, Some(&path), &out)).unwrap();
    qpdf_check(&out);
    let doc = open(&out);
    assert_eq!(field(&fields(&doc, 1), "address").text, "10 Downing Street");
    assert_eq!(field(&fields(&doc, 1), "city").text, "London");
}
