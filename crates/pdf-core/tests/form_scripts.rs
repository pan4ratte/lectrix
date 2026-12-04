//! Scripts in forms (section 6.15, ADR 0039): formats, keystroke and validation checks,
//! calculations across pages, push buttons, page actions and the document-level script,
//! each change one undo step, and what scripts ask of the app.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{open, out_dir, qpdf_check, writing};
use mupdf::pdf::{PdfDocument, PdfObject};
use pdf_core::Error;
use pdf_core::forms::script::{AlertAnswer, RefusedAction, ScriptAlert, ScriptHost};
use pdf_core::forms::{FieldValue, FormField};
use pdf_core::objects;
use pdf_core::ops::Operation;
use pdf_core::save::{SaveKind, save_atomic};
use pdf_core::session::Session;
use pdf_core::testgen::form_scripts_document;

/// What the scripts asked, in order.
#[derive(Default)]
struct Recorder {
    asked: Mutex<Vec<String>>,
}

impl Recorder {
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }

    fn note(&self, what: String) {
        self.asked.lock().unwrap().push(what);
    }
}

struct Host(Arc<Recorder>);

impl ScriptHost for Host {
    fn alert(&self, alert: &ScriptAlert) -> AlertAnswer {
        self.0.note(format!("alert: {}", alert.message));
        AlertAnswer {
            button: alert.buttons.closed(),
            checked: false,
        }
    }
    fn launch_url(&self, url: &str) {
        self.0.note(format!("open: {url}"));
    }
    fn print(&self) {
        self.0.note("print".into());
    }
    fn refused(&self, action: &RefusedAction) {
        self.0.note(format!("refused: {action:?}"));
    }
    fn log(&self, line: &str) {
        self.0.note(format!("log: {line}"));
    }
}

fn scripts_file(dir: &Path) -> PathBuf {
    let path = dir.join("scripts.pdf");
    let doc = form_scripts_document().unwrap();
    writing(|| save_atomic(&doc, SaveKind::Full, None, &path)).unwrap();
    path
}

/// The sample open in a session with its scripts on, and what they ask.
fn session_with_scripts(dir: &Path) -> (Session, Arc<Recorder>) {
    let (session, info) = Session::open(&scripts_file(dir), None).unwrap();
    assert!(info.has_form && info.page_scripts);
    let recorder = Arc::new(Recorder::default());
    let started = session
        .set_scripts(Some(Arc::new(Host(recorder.clone()))))
        .unwrap();
    assert!(
        started.is_none(),
        "the sample's document-level script only defines a function"
    );
    (session, recorder)
}

fn fields(session: &Session, page: usize) -> Vec<FormField> {
    session.page_fields(page).unwrap().0
}

fn field(session: &Session, page: usize, name: &str) -> FormField {
    fields(session, page)
        .into_iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no field {name}"))
}

fn fill(session: &Session, page: usize, name: &str, value: &str) -> pdf_core::Result<u64> {
    let id = field(session, page, name).id;
    session
        .apply(Operation::SetFieldValue {
            page,
            id,
            value: FieldValue::Text(value.into()),
        })
        .map(|c| c.state.revision)
}

/// The push button of the sample whose index (in `testgen`'s order) is `i`.
fn button(session: &Session, i: usize) -> u32 {
    let x = 72.0 + 80.0 * i as f32;
    session
        .page_links(0)
        .unwrap()
        .0
        .into_iter()
        .find(|l| l.button.is_some() && (l.rect[0] - x).abs() < 1.0)
        .and_then(|l| l.button)
        .unwrap_or_else(|| panic!("no button {i}"))
}

fn press(session: &Session, i: usize) -> u64 {
    session
        .apply(Operation::PressButton {
            page: 0,
            id: button(session, i),
        })
        .unwrap()
        .state
        .revision
}

fn save(session: &Session, dir: &Path, name: &str) -> PdfDocument {
    let path = dir.join(name);
    session.save(SaveKind::Full, Some(path.clone())).unwrap();
    qpdf_check(&path);
    open(&path)
}

fn widget(doc: &PdfDocument, name: &str) -> PdfObject {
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
        .unwrap_or_else(|| panic!("no field {name}"))
}

fn appearance(widget: &PdfObject) -> String {
    let n = widget.get_dict("AP").unwrap().unwrap();
    let n = n.get_dict("N").unwrap().unwrap();
    String::from_utf8_lossy(&n.read_stream().unwrap()).into_owned()
}

fn string(obj: &PdfObject, key: &str) -> Option<String> {
    obj.get_dict(key)
        .unwrap()
        .map(|v| v.as_string().unwrap().to_owned())
}

#[test]
fn formats_and_calculates_across_pages_in_one_undo_step() {
    let dir = out_dir("form-scripts-calculate");
    let (session, _) = session_with_scripts(&dir);
    assert_eq!(fill(&session, 0, "a", "1234.5").unwrap(), 1);
    assert_eq!(fill(&session, 0, "b", "10").unwrap(), 2);
    assert_eq!(field(&session, 1, "total").text, "1244.5");
    assert_eq!(
        field(&session, 1, "twice").text,
        "2469",
        "a function of the document-level script"
    );
    let state = session.info().unwrap().state;
    assert_eq!(state.undo_name.as_deref(), Some("Fill in field"));

    let doc = save(&session, &dir, "calculated.pdf");
    let a = widget(&doc, "a");
    assert_eq!(
        string(&a, "V").as_deref(),
        Some("1234.5"),
        "the value is as typed"
    );
    assert!(
        appearance(&a).contains("(1,234.50) Tj"),
        "drawn as the format script shows it: {}",
        appearance(&a)
    );
    assert_eq!(
        string(&a, "DA").as_deref(),
        Some("/Helv 12 Tf 0 g"),
        "formatting leaves the field's /DA alone"
    );
    let total = widget(&doc, "total");
    assert_eq!(string(&total, "V").as_deref(), Some("1244.5"));
    assert!(appearance(&total).contains("(1,244.50) Tj"));
    drop(doc);

    // Saving reopened the document with its scripts still on.
    fill(&session, 0, "b", "20").unwrap();
    assert_eq!(field(&session, 1, "total").text, "1254.5");
    session.undo().unwrap();
    assert_eq!(
        field(&session, 1, "total").text,
        "1244.5",
        "the calculation is undone with the fill"
    );
    session.close();
}

#[test]
fn values_the_scripts_refuse_are_not_filled_in() {
    let dir = out_dir("form-scripts-refuse");
    let (session, asked) = session_with_scripts(&dir);
    assert!(matches!(
        fill(&session, 0, "v", "150"),
        Err(Error::ScriptRefused)
    ));
    assert!(matches!(
        fill(&session, 0, "date", "31/02/2026"),
        Err(Error::ScriptRefused)
    ));
    assert!(matches!(
        fill(&session, 0, "a", "abc"),
        Err(Error::ScriptRefused)
    ));
    let asked = asked.asked();
    assert_eq!(asked.len(), 3, "each refusal says why: {asked:?}");
    assert!(asked[0].contains("less than or equal to 100"), "{asked:?}");
    assert!(asked[1].contains("does not match the format"), "{asked:?}");
    assert_eq!(session.info().unwrap().state.revision, 0, "nothing changed");

    assert_eq!(fill(&session, 0, "v", "50").unwrap(), 1);
    assert_eq!(fill(&session, 0, "date", "05/11/2026").unwrap(), 2);
    assert_eq!(fill(&session, 0, "a", "7").unwrap(), 3);
    // Clearing a number field is allowed, as in Acrobat.
    assert_eq!(fill(&session, 0, "a", "").unwrap(), 4);
    assert_eq!(field(&session, 0, "a").text, "");
    save(&session, &dir, "filled.pdf");
    session.close();
}

#[test]
fn number_and_date_fields_say_how_they_are_typed() {
    let dir = out_dir("form-scripts-keys");
    let (session, _) = session_with_scripts(&dir);
    let a = field(&session, 0, "a");
    assert_eq!(a.keys, pdf_core::forms::script::KeyFilter::Number);
    let date = field(&session, 0, "date");
    assert_eq!(date.date_format.as_deref(), Some("dd/mm/yyyy"));
    assert_eq!(
        field(&session, 0, "note").keys,
        pdf_core::forms::script::KeyFilter::Any
    );
    session.close();

    // With scripts off, nothing is said about them.
    let (session, _) = Session::open(&scripts_file(&dir), None).unwrap();
    let a = field(&session, 0, "a");
    assert_eq!(a.keys, pdf_core::forms::script::KeyFilter::Any);
    assert!(a.date_format.is_none());
    session.close();
}

#[test]
fn push_buttons_run_their_scripts_and_ask_the_app() {
    let dir = out_dir("form-scripts-buttons");
    let (session, asked) = session_with_scripts(&dir);
    assert_eq!(press(&session, 0), 1);
    assert_eq!(field(&session, 0, "note").text, "Pressed");
    assert_eq!(
        session.info().unwrap().state.undo_name.as_deref(),
        Some("Press button")
    );

    let started = Instant::now();
    assert_eq!(
        press(&session, 2),
        1,
        "a script that never ends changes nothing"
    );
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "and it is stopped: {:?}",
        started.elapsed()
    );
    assert_eq!(press(&session, 3), 1);
    assert_eq!(press(&session, 4), 1);
    assert_eq!(press(&session, 5), 1);
    let asked = asked.asked();
    assert!(
        asked
            .iter()
            .any(|a| a.starts_with("log:") && a.contains("too long")),
        "{asked:?}"
    );
    assert!(asked.contains(&"refused: Mail".to_owned()), "{asked:?}");
    assert!(
        asked.contains(&"open: https://example.com/".to_owned()),
        "{asked:?}"
    );
    assert!(asked.contains(&"print".to_owned()), "{asked:?}");

    // Reset Form: Lectrix's own, of `a` only.
    fill(&session, 0, "a", "5").unwrap();
    fill(&session, 0, "b", "6").unwrap();
    press(&session, 1);
    assert_eq!(field(&session, 0, "a").text, "");
    assert_eq!(field(&session, 0, "b").text, "6");
    assert_eq!(
        field(&session, 1, "total").text,
        "6",
        "and the calculations follow"
    );
    let doc = save(&session, &dir, "pressed.pdf");
    // What a script set is drawn by Lectrix, and MuPDF doesn't draw it again over that
    // when the page is loaded later or the file saved.
    let note = appearance(&widget(&doc, "note"));
    assert!(note.contains("(Pressed) Tj"), "{note}");
    assert!(!note.contains("/Helv"), "MuPDF's own drawing: {note}");
    session.close();
}

#[test]
fn a_reset_form_button_works_with_scripts_off() {
    let dir = out_dir("form-scripts-reset-off");
    let (session, _) = Session::open(&scripts_file(&dir), None).unwrap();
    fill(&session, 0, "a", "5").unwrap();
    press(&session, 1);
    assert_eq!(field(&session, 0, "a").text, "");
    // A script button does nothing.
    let before = session.info().unwrap().state.revision;
    assert_eq!(press(&session, 0), before);
    assert_eq!(field(&session, 0, "note").text, "");
    session.close();
}

#[test]
fn a_checkbox_script_shows_a_field() {
    let dir = out_dir("form-scripts-checkbox");
    let (session, _) = session_with_scripts(&dir);
    let show = field(&session, 0, "show").id;
    session
        .apply(Operation::SetFieldValue {
            page: 0,
            id: show,
            value: FieldValue::Checked(true),
        })
        .unwrap();
    let doc = save(&session, &dir, "shown.pdf");
    let extra = widget(&doc, "extra");
    assert_eq!(extra.get_dict("F").unwrap().unwrap().as_int().unwrap(), 4);
    session.close();
}

#[test]
fn a_page_open_action_runs_when_the_page_is_shown() {
    let dir = out_dir("form-scripts-page");
    let (session, _) = session_with_scripts(&dir);
    assert!(
        session.page_shown(0).unwrap().is_none(),
        "page 1 has no actions"
    );
    let change = session
        .page_shown(1)
        .unwrap()
        .expect("page 2's open action");
    assert_eq!(change.state.undo_name.as_deref(), Some("Form script"));
    assert_eq!(field(&session, 1, "opened").text, "yes");
    assert!(
        session.page_shown(1).unwrap().is_none(),
        "the same page again"
    );
    session.close();
}

#[test]
fn with_scripts_off_nothing_runs() {
    let dir = out_dir("form-scripts-off");
    let (session, _) = Session::open(&scripts_file(&dir), None).unwrap();
    fill(&session, 0, "a", "abc").unwrap();
    fill(&session, 0, "v", "150").unwrap();
    assert_eq!(field(&session, 1, "total").text, "");
    assert!(session.page_shown(1).unwrap().is_none());
    assert_eq!(field(&session, 1, "opened").text, "");
    session.close();

    // Turned on and off again in a session.
    let (session, _) = session_with_scripts(&dir);
    session.set_scripts(None).unwrap();
    fill(&session, 0, "a", "abc").unwrap();
    assert_eq!(field(&session, 1, "total").text, "");
    session.close();
}
