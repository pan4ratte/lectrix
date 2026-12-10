//! Formats, checks and calculations made in Prepare form (ADR 0041): what they write (the
//! `AF…` calls Acrobat writes, the calculation order), that they read back, that renaming a
//! field follows into the calculations that name it, and that a form made this way
//! formats, checks and calculates once its scripts are on, as in Acrobat.

mod common;

use std::sync::{Arc, Mutex};

use common::{open, out_dir, qpdf_check, writing};
use mupdf::pdf::{PdfDocument, PdfObject};
use pdf_core::Error;
use pdf_core::forms::create::{NewField, NewKind};
use pdf_core::forms::design::{DesignWidget, form_design};
use pdf_core::forms::edit::{FieldEdit, FormEdit};
use pdf_core::forms::format::{
    CalcOp, CurrencyPlace, FieldCalculation, FieldFormat, FieldValidation, NumberFormat,
    SpecialFormat,
};
use pdf_core::forms::script::{AlertAnswer, RefusedAction, ScriptAlert, ScriptHost};
use pdf_core::forms::{FieldValue, FormField};
use pdf_core::ops::Operation;
use pdf_core::save::{SaveKind, save_atomic};
use pdf_core::session::Session;
use pdf_core::testgen::SampleSpec;

fn blank() -> PdfDocument {
    pdf_core::testgen::sample_document(&SampleSpec {
        pages: 1,
        ..SampleSpec::default()
    })
    .unwrap()
}

/// Makes a text field named `name` in row `row`.
fn text(doc: &mut PdfDocument, name: &str, row: usize) -> (usize, u32) {
    let y = 72.0 + 30.0 * row as f64;
    let made = FormEdit::AddFields(vec![NewField {
        page: 0,
        kind: NewKind::Text,
        rect: [72.0, y, 272.0, y + 22.0],
        name: Some(name.into()),
        join: None,
        props: None,
    }])
    .apply(doc)
    .unwrap();
    made[0]
}

fn set(doc: &mut PdfDocument, target: (usize, u32), edit: FieldEdit) -> pdf_core::Result<()> {
    FormEdit::SetProperties {
        targets: vec![target],
        edits: vec![edit],
    }
    .apply(doc)
    .map(drop)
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

/// The JavaScript of a field's trigger `key`.
fn script(doc: &PdfDocument, id: u32, key: &str) -> Option<String> {
    let aa = object(doc, id).get_dict("AA").unwrap()?;
    let action = aa.get_dict(key).unwrap()?;
    Some(
        action
            .get_dict("JS")
            .unwrap()
            .unwrap()
            .as_string_lossy()
            .unwrap(),
    )
}

/// The form's calculation order, by object number.
fn order(doc: &PdfDocument) -> Vec<u32> {
    pdf_core::forms::format::calculation_order(doc).unwrap()
}

fn number(decimals: u8, separator: u8, currency: &str, place: CurrencyPlace) -> FieldFormat {
    FieldFormat::Number(NumberFormat {
        decimals,
        separator,
        currency: currency.into(),
        currency_place: place,
        ..NumberFormat::default()
    })
}

/// A form with every kind of format, a range, a notation and a sum, as Prepare form makes
/// it.
fn make_form() -> (PdfDocument, Vec<(usize, u32)>) {
    let mut doc = blank();
    let names = [
        "Price", "Qty", "Total", "Sum", "Code", "Rate", "Rate2", "Rates", "Pct",
    ];
    let ids: Vec<(usize, u32)> = names
        .iter()
        .enumerate()
        .map(|(row, name)| text(&mut doc, name, row))
        .collect();
    let [price, qty, total, sum, code, rate, rate2, rates, pct] = ids[..] else {
        unreachable!()
    };
    set(
        &mut doc,
        price,
        FieldEdit::Format(number(2, 4, "€", CurrencyPlace::AfterSpace)),
    )
    .unwrap();
    set(
        &mut doc,
        qty,
        FieldEdit::Format(number(0, 0, "", CurrencyPlace::Before)),
    )
    .unwrap();
    set(
        &mut doc,
        qty,
        FieldEdit::Validation(FieldValidation::Range {
            min: Some(1.0),
            max: Some(100.0),
        }),
    )
    .unwrap();
    set(
        &mut doc,
        total,
        FieldEdit::Format(number(2, 0, "$", CurrencyPlace::Before)),
    )
    .unwrap();
    set(
        &mut doc,
        total,
        FieldEdit::Calculation(FieldCalculation::Notation("Price * Qty".into())),
    )
    .unwrap();
    set(
        &mut doc,
        sum,
        FieldEdit::Calculation(FieldCalculation::Simple {
            op: CalcOp::Sum,
            fields: vec!["Price".into(), "Qty".into()],
        }),
    )
    .unwrap();
    set(
        &mut doc,
        code,
        FieldEdit::Format(FieldFormat::Special(SpecialFormat::Mask("999-AAA".into()))),
    )
    .unwrap();
    for f in [rate, rate2, rates] {
        set(
            &mut doc,
            f,
            FieldEdit::Format(number(2, 2, "", CurrencyPlace::Before)),
        )
        .unwrap();
    }
    set(
        &mut doc,
        rates,
        FieldEdit::Calculation(FieldCalculation::Simple {
            op: CalcOp::Sum,
            fields: vec!["Rate".into(), "Rate2".into()],
        }),
    )
    .unwrap();
    set(
        &mut doc,
        pct,
        FieldEdit::Format(FieldFormat::Percent {
            decimals: 1,
            separator: 0,
        }),
    )
    .unwrap();
    (doc, ids)
}

#[test]
fn formats_checks_and_calculations_are_written_as_acrobat_writes_them() {
    let (doc, ids) = make_form();
    let [price, qty, total, sum, code, ..] = ids[..] else {
        unreachable!()
    };
    assert_eq!(
        script(&doc, price.1, "F").as_deref(),
        Some("AFNumber_Format(2, 4, 0, 0, \" \\u20ac\", false);")
    );
    assert_eq!(
        script(&doc, price.1, "K").as_deref(),
        Some("AFNumber_Keystroke(2, 4, 0, 0, \" \\u20ac\", false);")
    );
    assert_eq!(
        script(&doc, qty.1, "V").as_deref(),
        Some("AFRange_Validate(true, 1, true, 100);")
    );
    let calc = script(&doc, total.1, "C").unwrap();
    assert!(
        calc.starts_with("/** BVCALC Price * Qty EVCALC **/"),
        "{calc}"
    );
    assert!(
        calc.contains("AFMakeNumber(getField(\"Qty\").value)"),
        "{calc}"
    );
    assert_eq!(
        script(&doc, sum.1, "C").as_deref(),
        Some("AFSimple_Calculate(\"SUM\", new Array (\"Price\", \"Qty\"));")
    );
    assert_eq!(script(&doc, code.1, "F"), None);
    assert_eq!(
        script(&doc, code.1, "K").as_deref(),
        Some("AFSpecial_KeystrokeEx(\"999-AAA\");")
    );
    // Fields that calculate are in the calculation order, in the order they were given
    // their calculations.
    assert_eq!(order(&doc), vec![total.1, sum.1, ids[7].1]);

    // Prepare form reads them back.
    let design = form_design(&doc).unwrap();
    assert_eq!(design.calculation_order, order(&doc));
    let w = &design.widgets;
    assert_eq!(
        widget(w, "Price").props.format,
        number(2, 4, "€", CurrencyPlace::AfterSpace)
    );
    assert_eq!(
        widget(w, "Qty").props.validation,
        FieldValidation::Range {
            min: Some(1.0),
            max: Some(100.0)
        }
    );
    assert_eq!(
        widget(w, "Total").props.calculation,
        FieldCalculation::Notation("Price * Qty".into())
    );
    assert_eq!(
        widget(w, "Code").props.format,
        FieldFormat::Special(SpecialFormat::Mask("999-AAA".into()))
    );
}

#[test]
fn calculations_naming_fields_the_form_lacks_are_refused() {
    let (mut doc, ids) = make_form();
    let total = ids[2];
    for calc in [
        FieldCalculation::Notation("Price * Nothing".into()),
        FieldCalculation::Notation("Price * (Qty".into()),
        FieldCalculation::Notation("Total + 1".into()),
        FieldCalculation::Simple {
            op: CalcOp::Max,
            fields: vec!["Gone".into()],
        },
    ] {
        let err = set(&mut doc, total, FieldEdit::Calculation(calc.clone())).unwrap_err();
        assert!(matches!(err, Error::Calculation(_)), "{calc:?}: {err:?}");
    }
    let err = set(
        &mut doc,
        ids[1],
        FieldEdit::Validation(FieldValidation::Range {
            min: Some(5.0),
            max: Some(1.0),
        }),
    )
    .unwrap_err();
    assert!(matches!(err, Error::Calculation(_)));
}

#[test]
fn the_calculation_order_changes_and_follows_removed_calculations() {
    let (mut doc, ids) = make_form();
    let (total, sum, rates) = (ids[2].1, ids[3].1, ids[7].1);
    FormEdit::SetCalculationOrder(vec![rates, total, sum])
        .apply(&mut doc)
        .unwrap();
    assert_eq!(order(&doc), vec![rates, total, sum]);
    set(
        &mut doc,
        ids[2],
        FieldEdit::Calculation(FieldCalculation::None),
    )
    .unwrap();
    assert_eq!(order(&doc), vec![rates, sum]);
    assert_eq!(script(&doc, total, "C"), None);
    // Deleting a field takes it out of the order too.
    FormEdit::Delete(vec![ids[3]]).apply(&mut doc).unwrap();
    assert_eq!(order(&doc), vec![rates]);
}

#[test]
fn renaming_a_field_follows_into_the_calculations_that_name_it() {
    let (mut doc, ids) = make_form();
    set(&mut doc, ids[1], FieldEdit::Name("Unit count".into())).unwrap();
    let design = form_design(&doc).unwrap();
    let w = &design.widgets;
    assert_eq!(
        widget(w, "Total").props.calculation,
        FieldCalculation::Notation("Price * Unit\\ count".into())
    );
    assert_eq!(
        widget(w, "Sum").props.calculation,
        FieldCalculation::Simple {
            op: CalcOp::Sum,
            fields: vec!["Price".into(), "Unit count".into()]
        }
    );
}

#[test]
fn a_date_field_is_a_text_field_with_a_date_format() {
    let mut doc = blank();
    let made = FormEdit::AddFields(vec![NewField {
        page: 0,
        kind: NewKind::Date,
        rect: [72.0, 72.0, 172.0, 94.0],
        name: None,
        join: None,
        props: None,
    }])
    .apply(&mut doc)
    .unwrap()[0];
    assert_eq!(
        script(&doc, made.1, "F").as_deref(),
        Some("AFDate_FormatEx(\"mm/dd/yyyy\");")
    );
    set(
        &mut doc,
        made,
        FieldEdit::Format(FieldFormat::Time("h:MM tt".into())),
    )
    .unwrap();
    assert_eq!(
        script(&doc, made.1, "K").as_deref(),
        Some("AFTime_Keystroke(1);")
    );
    set(&mut doc, made, FieldEdit::Format(FieldFormat::None)).unwrap();
    assert!(object(&doc, made.1).get_dict("AA").unwrap().is_none());
}

#[derive(Default)]
struct Alerts(Mutex<Vec<String>>);

struct Host(Arc<Alerts>);

impl ScriptHost for Host {
    fn alert(&self, alert: &ScriptAlert) -> AlertAnswer {
        self.0.0.lock().unwrap().push(alert.message.clone());
        AlertAnswer {
            button: alert.buttons.closed(),
            checked: false,
        }
    }
    fn launch_url(&self, _: &str) {}
    fn print(&self) {}
    fn refused(&self, _: &RefusedAction) {}
    fn log(&self, line: &str) {
        eprintln!("{line}");
    }
}

fn field(session: &Session, name: &str) -> FormField {
    session
        .page_fields(0)
        .unwrap()
        .0
        .into_iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no field {name}"))
}

fn fill(session: &Session, name: &str, value: &str) -> pdf_core::Result<()> {
    let id = field(session, name).id;
    session
        .apply(Operation::SetFieldValue {
            page: 0,
            id,
            value: FieldValue::Text(value.into()),
        })
        .map(drop)
}

fn appearance(doc: &PdfDocument, id: u32) -> String {
    let n = object(doc, id)
        .get_dict("AP")
        .unwrap()
        .unwrap()
        .get_dict("N")
        .unwrap()
        .unwrap();
    String::from_utf8_lossy(&n.read_stream().unwrap()).into_owned()
}

#[test]
fn a_form_made_here_formats_checks_and_calculates_as_in_acrobat() {
    let dir = out_dir("form-formats");
    let (doc, ids) = make_form();
    let path = dir.join("made.pdf");
    writing(|| save_atomic(&doc, SaveKind::Full, None, &path)).unwrap();
    qpdf_check(&path);
    drop(doc);

    let (session, _) = Session::open(&path, None).unwrap();
    let alerts = Arc::new(Alerts::default());
    session
        .set_scripts(Some(Arc::new(Host(alerts.clone()))))
        .unwrap();
    fill(&session, "Price", "1234.5").unwrap();
    fill(&session, "Qty", "3").unwrap();
    assert_eq!(field(&session, "Total").text, "3703.5");
    assert_eq!(field(&session, "Sum").text, "1237.5");
    // Out of the range: refused, with the script's message.
    assert!(matches!(
        fill(&session, "Qty", "500"),
        Err(Error::ScriptRefused)
    ));
    assert_eq!(alerts.0.lock().unwrap().len(), 1);
    assert_eq!(field(&session, "Qty").text, "3");
    // A mask puts in what wasn't typed, and checks the rest.
    fill(&session, "Code", "123abc").unwrap();
    assert_eq!(field(&session, "Code").text, "123-abc");
    assert!(matches!(
        fill(&session, "Code", "12x"),
        Err(Error::ScriptRefused)
    ));
    // Numbers typed with a decimal comma are kept as numbers, so the sum reads them.
    fill(&session, "Rate", "1,5").unwrap();
    fill(&session, "Rate2", "2,25").unwrap();
    assert_eq!(field(&session, "Rate").text, "1.5");
    assert_eq!(field(&session, "Rates").text, "3.75");
    fill(&session, "Pct", "0.125").unwrap();

    let out = dir.join("filled.pdf");
    writing(|| session.save(SaveKind::Full, Some(out.clone()))).unwrap();
    session.close();
    qpdf_check(&out);
    let doc = open(&out);
    let [price, _, total, _, _, _, _, rates, pct] = ids[..] else {
        unreachable!()
    };
    // Separator style 4, the currency after with a space (the euro sign in WinAnsi).
    let shown = appearance(&doc, price.1);
    assert!(shown.contains("(1'234.50 \\200)"), "{shown}");
    assert!(appearance(&doc, total.1).contains("($3,703.50)"));
    assert!(appearance(&doc, rates.1).contains("(3,75)"));
    assert!(appearance(&doc, pct.1).contains("(12.5%)"));
}
