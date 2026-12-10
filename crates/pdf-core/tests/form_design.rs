//! Prepare form (ADR 0040): making fields of every type, changing their properties, moving,
//! renaming, duplicating and deleting them, and the tab order; what each writes, and that
//! the fields fill in.

mod common;

use common::{open, out_dir, qpdf_check, sample_file, writing};
use mupdf::pdf::{PdfDocument, PdfObject};
use pdf_core::Error;
use pdf_core::annot::Rgb;
use pdf_core::forms::create::{NewField, NewKind};
use pdf_core::forms::design::{
    BorderStyle, CheckStyle, DesignWidget, FieldAction, TabOrder, Visibility, form_design,
};
use pdf_core::forms::edit::{FieldEdit, FormEdit, RectChange};
use pdf_core::forms::{ChoiceOption, FieldKind, FieldValue, page_fields, set_field_value};
use pdf_core::objects;
use pdf_core::ops::Operation;
use pdf_core::save::{SaveKind, save_atomic};
use pdf_core::session::Session;
use pdf_core::testgen::{SampleSpec, form_document};

fn blank(pages: usize, rotate: i32) -> PdfDocument {
    pdf_core::testgen::sample_document(&SampleSpec {
        pages,
        rotate,
        ..SampleSpec::default()
    })
    .unwrap()
}

fn new(page: usize, kind: NewKind, rect: [f64; 4], name: Option<&str>) -> NewField {
    NewField {
        page,
        kind,
        rect,
        name: name.map(str::to_owned),
        join: None,
        props: None,
    }
}

fn add(doc: &mut PdfDocument, field: NewField) -> (usize, u32) {
    let made = FormEdit::AddFields(vec![field]).apply(doc).unwrap();
    made[0]
}

fn design(doc: &PdfDocument) -> Vec<DesignWidget> {
    form_design(doc).unwrap().widgets
}

fn widget<'a>(widgets: &'a [DesignWidget], name: &str) -> &'a DesignWidget {
    widgets
        .iter()
        .find(|w| w.name == name)
        .unwrap_or_else(|| panic!("no field {name}"))
}

fn object(doc: &PdfDocument, id: u32) -> PdfObject {
    doc.new_indirect(id as i32, 0).unwrap()
}

fn name_value(obj: &PdfObject, key: &str) -> Option<String> {
    obj.get_dict(key)
        .unwrap()
        .filter(|v| v.is_name().unwrap())
        .map(|v| String::from_utf8_lossy(&v.as_name().unwrap()).into_owned())
}

fn top_names(doc: &PdfDocument) -> Vec<String> {
    let form = doc
        .catalog()
        .unwrap()
        .get_dict("AcroForm")
        .unwrap()
        .unwrap();
    objects::array_items(&form.get_dict("Fields").unwrap().unwrap())
        .unwrap()
        .iter()
        .map(|f| f.get_dict("T").unwrap().unwrap().as_string_lossy().unwrap())
        .collect()
}

fn set(doc: &mut PdfDocument, target: (usize, u32), edits: Vec<FieldEdit>) -> pdf_core::Result<()> {
    FormEdit::SetProperties {
        targets: vec![target],
        edits,
    }
    .apply(doc)
    .map(drop)
}

#[test]
fn every_type_is_made_as_acrobat_writes_it_and_fills_in() {
    let dir = out_dir("form_design");
    let mut doc = blank(1, 0);
    let text = add(
        &mut doc,
        new(0, NewKind::Text, [72.0, 72.0, 272.0, 94.0], None),
    );
    add(
        &mut doc,
        new(0, NewKind::Date, [72.0, 100.0, 200.0, 122.0], None),
    );
    let check = add(
        &mut doc,
        new(0, NewKind::Checkbox, [72.0, 130.0, 86.0, 144.0], None),
    );
    let radio = add(
        &mut doc,
        new(0, NewKind::Radio, [72.0, 150.0, 86.0, 164.0], None),
    );
    let mut second = new(0, NewKind::Radio, [100.0, 150.0, 114.0, 164.0], None);
    second.join = Some(radio);
    add(&mut doc, second);
    let combo = add(
        &mut doc,
        new(0, NewKind::Combo, [72.0, 170.0, 222.0, 192.0], None),
    );
    let list = add(
        &mut doc,
        new(0, NewKind::List, [72.0, 200.0, 222.0, 260.0], None),
    );
    add(
        &mut doc,
        new(0, NewKind::Button, [72.0, 270.0, 144.0, 292.0], None),
    );
    add(
        &mut doc,
        new(0, NewKind::Signature, [300.0, 300.0, 480.0, 336.0], None),
    );

    let widgets = design(&doc);
    let names: Vec<&str> = widgets.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Text1",
            "Date1",
            "Check Box1",
            "Group1",
            "Group1",
            "Dropdown1",
            "List Box1",
            "Button1",
            "Signature1"
        ]
    );
    assert_eq!(
        widget(&widgets, "Date1").props.format,
        pdf_core::forms::format::FieldFormat::Date("mm/dd/yyyy".into())
    );
    assert_eq!(widget(&widgets, "Group1").widgets, 2);
    let rect = widget(&widgets, "Text1").rect;
    assert_eq!(rect, [72.0, 72.0, 272.0, 94.0]);

    // The form's resources and default appearance.
    let form = doc
        .catalog()
        .unwrap()
        .get_dict("AcroForm")
        .unwrap()
        .unwrap();
    assert_eq!(
        form.get_dict("DA").unwrap().unwrap().as_string().unwrap(),
        "/Helv 0 Tf 0 g"
    );
    let fonts = form
        .get_dict("DR")
        .unwrap()
        .unwrap()
        .get_dict("Font")
        .unwrap()
        .unwrap();
    assert!(fonts.get_dict("Helv").unwrap().is_some());
    assert!(fonts.get_dict("ZaDb").unwrap().is_some());

    // A text field: field and widget merged, with what the profile lists.
    let t = object(&doc, text.1);
    for key in ["Rect", "P", "F", "MK", "BS", "DA", "Q", "FT", "T", "AP"] {
        assert!(
            t.get_dict(key).unwrap().is_some(),
            "text field lacks /{key}"
        );
    }
    assert_eq!(t.get_dict("F").unwrap().unwrap().as_int().unwrap(), 4);
    // A checkbox: on and off states in its normal and down appearances.
    let c = object(&doc, check.1);
    let ap = c.get_dict("AP").unwrap().unwrap();
    for key in ["N", "D"] {
        let states = ap.get_dict(key).unwrap().unwrap();
        assert!(states.get_dict("Yes").unwrap().is_some());
        assert!(states.get_dict("Off").unwrap().is_some());
    }
    assert_eq!(name_value(&c, "AS").as_deref(), Some("Off"));
    // Radio buttons: a group field with the buttons as kids, each its own choice.
    let r = object(&doc, radio.1);
    assert!(r.get_dict("T").unwrap().is_none());
    let group = r.get_dict("Parent").unwrap().unwrap();
    assert_eq!(group.get_dict("Kids").unwrap().unwrap().len().unwrap(), 2);
    assert_eq!(
        group.get_dict("Ff").unwrap().unwrap().as_int().unwrap(),
        (1 << 15) | (1 << 14)
    );

    // Items for the choice fields, then everything fills in.
    let items = |v: &[&str]| -> Vec<ChoiceOption> {
        v.iter()
            .map(|s| ChoiceOption {
                value: (*s).into(),
                label: (*s).into(),
            })
            .collect()
    };
    set(
        &mut doc,
        combo,
        vec![FieldEdit::Options(items(&["Red", "Green"]))],
    )
    .unwrap();
    set(
        &mut doc,
        list,
        vec![FieldEdit::Options(items(&["One", "Two"]))],
    )
    .unwrap();
    set_field_value(&mut doc, 0, text.1, &FieldValue::Text("Ada".into())).unwrap();
    set_field_value(&mut doc, 0, check.1, &FieldValue::Checked(true)).unwrap();
    set_field_value(&mut doc, 0, radio.1, &FieldValue::Checked(true)).unwrap();
    set_field_value(
        &mut doc,
        0,
        combo.1,
        &FieldValue::Choice(vec!["Green".into()]),
    )
    .unwrap();
    set_field_value(&mut doc, 0, list.1, &FieldValue::Choice(vec!["Two".into()])).unwrap();
    let fields = page_fields(&doc, 0).unwrap();
    let get = |name: &str| fields.iter().find(|f| f.name == name).unwrap();
    assert_eq!(get("Text1").text, "Ada");
    assert!(get("Check Box1").checked);
    assert_eq!(get("Dropdown1").selected, ["Green"]);
    assert_eq!(get("List Box1").selected, ["Two"]);
    assert_eq!(name_value(&group, "V").as_deref(), Some("Choice1"));

    let path = dir.join("every-type.pdf");
    writing(|| save_atomic(&doc, SaveKind::Full, None, &path)).unwrap();
    qpdf_check(&path);
    let reread = open(&path);
    assert_eq!(design(&reread).len(), 9);
}

#[test]
fn fields_on_a_turned_page_read_upright() {
    let mut doc = blank(1, 90);
    let id = add(
        &mut doc,
        new(0, NewKind::Text, [100.0, 100.0, 300.0, 124.0], None),
    );
    let w = object(&doc, id.1);
    let r = w
        .get_dict("MK")
        .unwrap()
        .unwrap()
        .get_dict("R")
        .unwrap()
        .unwrap();
    assert_eq!(r.as_int().unwrap(), 90);
    // It reads back where it was put, and as text that reads upright.
    let f = &page_fields(&doc, 0).unwrap()[0];
    assert_eq!(f.rect, [100.0, 100.0, 300.0, 124.0]);
    assert_eq!(f.turn, 0);
}

#[test]
fn names_are_unique_and_make_a_hierarchy() {
    let mut doc = blank(1, 0);
    let a = add(
        &mut doc,
        new(0, NewKind::Text, [72.0, 72.0, 200.0, 90.0], Some("Name")),
    );
    let b = add(
        &mut doc,
        new(0, NewKind::Text, [72.0, 100.0, 200.0, 118.0], Some("Name")),
    );
    assert_eq!(widget(&design(&doc), "Name2").id, b.1);

    // Into a hierarchy, and out again.
    set(&mut doc, a, vec![FieldEdit::Name("address.city".into())]).unwrap();
    set(&mut doc, b, vec![FieldEdit::Name("address.zip".into())]).unwrap();
    let widgets = design(&doc);
    assert_eq!(widget(&widgets, "address.city").id, a.1);
    assert_eq!(top_names(&doc), ["address"]);
    set(&mut doc, a, vec![FieldEdit::Name("City".into())]).unwrap();
    set(&mut doc, b, vec![FieldEdit::Name("Zip".into())]).unwrap();
    // The group left empty goes.
    assert_eq!(top_names(&doc), ["City", "Zip"]);

    // Names that can't be.
    let refused = |doc: &mut PdfDocument, name: &str| {
        matches!(
            set(doc, a, vec![FieldEdit::Name(name.into())]),
            Err(Error::FieldName(_))
        )
    };
    assert!(refused(&mut doc, "Zip.inner"));
    assert!(refused(&mut doc, "a..b"));
    let check = add(
        &mut doc,
        new(
            0,
            NewKind::Checkbox,
            [72.0, 130.0, 86.0, 144.0],
            Some("Box"),
        ),
    );
    assert!(refused(&mut doc, "Box"));
    let _ = check;
}

#[test]
fn a_name_of_the_same_kind_joins_the_fields() {
    let mut doc = blank(2, 0);
    let a = add(
        &mut doc,
        new(0, NewKind::Text, [72.0, 72.0, 200.0, 90.0], Some("Total")),
    );
    let b = add(
        &mut doc,
        new(1, NewKind::Text, [72.0, 72.0, 200.0, 90.0], Some("Copy")),
    );
    set_field_value(&mut doc, 0, a.1, &FieldValue::Text("42".into())).unwrap();
    set(&mut doc, b, vec![FieldEdit::Name("Total".into())]).unwrap();
    let widgets = design(&doc);
    let total: Vec<&DesignWidget> = widgets.iter().filter(|w| w.name == "Total").collect();
    assert_eq!(total.len(), 2);
    assert!(
        total
            .iter()
            .all(|w| w.widgets == 2 && w.field == total[0].field)
    );
    // One value, shown on both pages.
    assert_eq!(page_fields(&doc, 1).unwrap()[0].text, "42");
    assert_eq!(top_names(&doc), ["Total"]);
}

#[test]
fn properties_change_only_their_keys() {
    let mut doc = blank(1, 0);
    let t = add(
        &mut doc,
        new(0, NewKind::Text, [72.0, 72.0, 272.0, 94.0], None),
    );
    set(
        &mut doc,
        t,
        vec![
            FieldEdit::Tooltip("Your name".into()),
            FieldEdit::Required(true),
            FieldEdit::Visibility(Visibility::NoPrint),
            FieldEdit::BorderColor(Some(Rgb {
                r: 1.0,
                g: 0.0,
                b: 0.0,
            })),
            FieldEdit::BorderWidth(2.0),
            FieldEdit::BorderStyle(BorderStyle::Dashed),
            FieldEdit::FillColor(Some(Rgb {
                r: 0.9,
                g: 0.9,
                b: 0.9,
            })),
            FieldEdit::Font("HeBo".into()),
            FieldEdit::FontSize(11.0),
            FieldEdit::MaxLen(Some(5)),
            FieldEdit::Comb(true),
            FieldEdit::DefaultText("Jane".into()),
            FieldEdit::Action(FieldAction::OpenLink("https://example.com".into())),
        ],
    )
    .unwrap();
    let widgets = design(&doc);
    let p = &widget(&widgets, "Text1").props;
    assert_eq!(p.tooltip, "Your name");
    assert!(p.required);
    assert_eq!(p.visibility, Visibility::NoPrint);
    assert_eq!(p.border_style, BorderStyle::Dashed);
    assert_eq!(p.border_width, 2.0);
    assert_eq!(p.font, "HeBo");
    assert_eq!(p.font_size, 11.0);
    assert_eq!(p.max_len, Some(5));
    assert!(p.comb);
    assert_eq!(p.default_text, "Jane");
    assert_eq!(
        p.action,
        FieldAction::OpenLink("https://example.com".into())
    );
    let w = object(&doc, t.1);
    assert_eq!(
        w.get_dict("DA").unwrap().unwrap().as_string().unwrap(),
        "/HeBo 11 Tf 0 g"
    );
    let form = doc
        .catalog()
        .unwrap()
        .get_dict("AcroForm")
        .unwrap()
        .unwrap();
    let fonts = form
        .get_dict("DR")
        .unwrap()
        .unwrap()
        .get_dict("Font")
        .unwrap()
        .unwrap();
    assert!(fonts.get_dict("HeBo").unwrap().is_some());

    // A checkbox's export value names its on state everywhere.
    let c = add(
        &mut doc,
        new(0, NewKind::Checkbox, [72.0, 130.0, 86.0, 144.0], None),
    );
    set_field_value(&mut doc, 0, c.1, &FieldValue::Checked(true)).unwrap();
    set(
        &mut doc,
        c,
        vec![
            FieldEdit::ExportValue("Agree".into()),
            FieldEdit::CheckStyle(CheckStyle::Cross),
            FieldEdit::CheckedByDefault(true),
        ],
    )
    .unwrap();
    let w = object(&doc, c.1);
    assert_eq!(name_value(&w, "AS").as_deref(), Some("Agree"));
    assert_eq!(name_value(&w, "V").as_deref(), Some("Agree"));
    assert_eq!(name_value(&w, "DV").as_deref(), Some("Agree"));
    assert!(matches!(
        set(&mut doc, c, vec![FieldEdit::ExportValue("Off".into())]),
        Err(Error::FieldName(_))
    ));
}

#[test]
fn another_apps_field_keeps_what_was_not_edited() {
    let mut doc = form_document().unwrap();
    let widgets = design(&doc);
    let check = widgets
        .iter()
        .find(|w| w.kind == FieldKind::Checkbox)
        .unwrap();
    let w = object(&doc, check.id);
    let ap_before = w.get_dict("AP").unwrap().unwrap().to_string();
    let keys_before: Vec<String> = objects::dict_entries(&w)
        .unwrap()
        .iter()
        .map(|(k, _)| String::from_utf8_lossy(&k.as_name().unwrap()).into_owned())
        .collect();
    set(
        &mut doc,
        (check.page, check.id),
        vec![FieldEdit::Tooltip("Agree?".into())],
    )
    .unwrap();
    let w = object(&doc, check.id);
    // Its appearance is its own still, and nothing else went.
    assert_eq!(w.get_dict("AP").unwrap().unwrap().to_string(), ap_before);
    for key in keys_before {
        assert!(w.get_dict(key.as_str()).unwrap().is_some(), "/{key} went");
    }
}

#[test]
fn moving_keeps_the_appearance_and_resizing_draws_it_anew() {
    let mut doc = blank(1, 0);
    let t = add(
        &mut doc,
        new(0, NewKind::Text, [72.0, 72.0, 272.0, 94.0], None),
    );
    let ap = |doc: &PdfDocument| {
        object(doc, t.1)
            .get_dict("AP")
            .unwrap()
            .unwrap()
            .get_dict("N")
            .unwrap()
            .unwrap()
            .as_indirect()
            .unwrap()
    };
    let before = ap(&doc);
    FormEdit::SetRects {
        rects: vec![(0, t.1, [82.0, 82.0, 282.0, 104.0])],
        change: RectChange::Move,
    }
    .apply(&mut doc)
    .unwrap();
    assert_eq!(ap(&doc), before);
    assert_eq!(
        widget(&design(&doc), "Text1").rect,
        [82.0, 82.0, 282.0, 104.0]
    );
    FormEdit::SetRects {
        rects: vec![(0, t.1, [82.0, 82.0, 382.0, 104.0])],
        change: RectChange::Resize,
    }
    .apply(&mut doc)
    .unwrap();
    assert_ne!(ap(&doc), before);
}

#[test]
fn duplicates_on_pages_are_one_field_and_deleting_cleans_up() {
    let dir = out_dir("form_design");
    let mut doc = blank(3, 0);
    let t = add(
        &mut doc,
        new(0, NewKind::Text, [72.0, 72.0, 272.0, 94.0], Some("Header")),
    );
    let made = FormEdit::DuplicateOnPages {
        page: 0,
        id: t.1,
        pages: vec![0, 1, 2],
    }
    .apply(&mut doc)
    .unwrap();
    assert_eq!(made.len(), 2);
    set_field_value(&mut doc, 0, t.1, &FieldValue::Text("Report".into())).unwrap();
    for page in 1..3 {
        let f = &page_fields(&doc, page).unwrap()[0];
        assert_eq!((f.name.as_str(), f.text.as_str()), ("Header", "Report"));
        assert_eq!(f.rect, [72.0, 72.0, 272.0, 94.0]);
    }
    let path = dir.join("duplicated.pdf");
    writing(|| save_atomic(&doc, SaveKind::Full, None, &path)).unwrap();
    qpdf_check(&path);

    // Deleting two of them leaves a field merged with its one widget again.
    FormEdit::Delete(made.clone()).apply(&mut doc).unwrap();
    let widgets = design(&doc);
    assert_eq!(widgets.len(), 1);
    let w = object(&doc, t.1);
    assert!(w.get_dict("T").unwrap().is_some());
    assert!(w.get_dict("Kids").unwrap().is_none());
    assert_eq!(top_names(&doc), ["Header"]);
    // And the last one, with the field.
    FormEdit::Delete(vec![t]).apply(&mut doc).unwrap();
    assert!(design(&doc).is_empty());
    assert!(top_names(&doc).is_empty());
    assert!(
        doc.find_page(0)
            .unwrap()
            .get_dict("Annots")
            .unwrap()
            .is_none()
    );
}

#[test]
fn tab_order_is_written_per_page() {
    let mut doc = blank(1, 0);
    let a = add(
        &mut doc,
        new(0, NewKind::Text, [300.0, 72.0, 400.0, 90.0], Some("Right")),
    );
    let b = add(
        &mut doc,
        new(0, NewKind::Text, [72.0, 72.0, 172.0, 90.0], Some("Left")),
    );
    FormEdit::SetTabOrder(TabOrder::Rows)
        .apply(&mut doc)
        .unwrap();
    let d = form_design(&doc).unwrap();
    assert_eq!(d.tab_orders, [(0, TabOrder::Rows)]);
    assert_eq!(d.widgets[0].name, "Left");
    FormEdit::SetPageOrder {
        page: 0,
        ids: vec![a.1, b.1],
    }
    .apply(&mut doc)
    .unwrap();
    let d = form_design(&doc).unwrap();
    assert_eq!(d.tab_orders, [(0, TabOrder::Manual)]);
    assert_eq!(d.widgets[0].name, "Right");
    let fields = page_fields(&doc, 0).unwrap();
    assert_eq!(fields[0].name, "Right");
}

#[test]
fn copies_take_the_properties_and_a_new_name() {
    let mut doc = blank(1, 0);
    let t = add(
        &mut doc,
        new(0, NewKind::Text, [72.0, 72.0, 272.0, 94.0], None),
    );
    set(
        &mut doc,
        t,
        vec![FieldEdit::Tooltip("Name".into()), FieldEdit::FontSize(9.0)],
    )
    .unwrap();
    let props = widget(&design(&doc), "Text1").props.clone();
    let mut copy = new(0, NewKind::Text, [72.0, 100.0, 272.0, 122.0], Some("Text1"));
    copy.props = Some(props);
    add(&mut doc, copy);
    let widgets = design(&doc);
    let p = &widget(&widgets, "Text2").props;
    assert_eq!((p.tooltip.as_str(), p.font_size), ("Name", 9.0));
}

#[test]
fn a_prepare_form_edit_is_one_undo_step_in_a_session() {
    let dir = out_dir("form_design");
    let path = sample_file(&dir, "session-source.pdf", SampleSpec::default());
    let (session, info) = Session::open(&path, None).unwrap();
    let change = session
        .apply(Operation::EditForm {
            edit: FormEdit::AddFields(vec![new(0, NewKind::Text, [72.0, 72.0, 272.0, 94.0], None)]),
        })
        .unwrap();
    assert!(change.state.revision > info.state.revision);
    assert_eq!(change.created_widgets.len(), 1);
    assert_eq!(change.state.undo_name.as_deref(), Some("Add text field"));
    assert_eq!(session.form_design().unwrap().0.widgets.len(), 1);
    session.undo().unwrap();
    assert!(session.form_design().unwrap().0.widgets.is_empty());
    session.close();
}

struct QuietHost;

impl pdf_core::forms::script::ScriptHost for QuietHost {
    fn alert(
        &self,
        alert: &pdf_core::forms::script::ScriptAlert,
    ) -> pdf_core::forms::script::AlertAnswer {
        pdf_core::forms::script::AlertAnswer {
            button: alert.buttons.closed(),
            checked: false,
        }
    }
    fn launch_url(&self, _: &str) {}
    fn print(&self) {}
    fn refused(&self, _: &pdf_core::forms::script::RefusedAction) {}
    fn log(&self, _: &str) {}
}

#[test]
fn a_button_made_here_runs_its_script_and_a_new_caption_is_drawn() {
    let dir = out_dir("form_design");
    let mut doc = blank(1, 0);
    let b = add(
        &mut doc,
        new(0, NewKind::Button, [72.0, 72.0, 172.0, 94.0], Some("Go")),
    );
    set(
        &mut doc,
        b,
        vec![
            FieldEdit::Caption("Start".into()),
            FieldEdit::Action(FieldAction::JavaScript(
                "this.getField(\"Go\").buttonSetCaption(\"Done\");".into(),
            )),
        ],
    )
    .unwrap();
    let path = dir.join("button-script.pdf");
    writing(|| save_atomic(&doc, SaveKind::Full, None, &path)).unwrap();
    let (session, _) = Session::open(&path, None).unwrap();
    session
        .set_scripts(Some(std::sync::Arc::new(QuietHost)))
        .unwrap();
    session
        .apply(Operation::PressButton { page: 0, id: b.1 })
        .unwrap();
    let out = dir.join("button-script-pressed.pdf");
    writing(|| session.save(SaveKind::Full, Some(out.clone()))).unwrap();
    session.close();
    let doc = open(&out);
    let w = object(&doc, b.1);
    let caption = w
        .get_dict("MK")
        .unwrap()
        .unwrap()
        .get_dict("CA")
        .unwrap()
        .unwrap()
        .as_string_lossy()
        .unwrap();
    assert_eq!(caption, "Done");
    let n = w
        .get_dict("AP")
        .unwrap()
        .unwrap()
        .get_dict("N")
        .unwrap()
        .unwrap();
    let stream = String::from_utf8_lossy(&n.read_stream().unwrap()).into_owned();
    assert!(stream.contains("(Done)"), "{stream}");
}
