//! What signatures allow, held against every operation (section 6.17, ADR 0053): the session
//! refuses exactly what the check of the saved file would then call a broken signature.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mupdf::pdf::PdfDocument;
use pdf_core::annot::{AnnotationEdit, Body, NewAnnotation, Rgb};
use pdf_core::crop::Margins;
use pdf_core::docinfo::PdfA;
use pdf_core::error::Error;
use pdf_core::fillsign::{FillSignEdit, ItemKind, NewItem};
use pdf_core::forms::create::{NewField, NewKind};
use pdf_core::forms::data::{DataValue, FieldData};
use pdf_core::forms::edit::FormEdit;
use pdf_core::forms::script::{AlertAnswer, RefusedAction, ScriptAlert, ScriptHost};
use pdf_core::forms::{FieldKind, FieldValue, FormField};
use pdf_core::geometry::{Point, Rect};
use pdf_core::labels::LabelRule;
use pdf_core::merge::InsertOptions;
use pdf_core::ops::{AnnotationUpdate, InsertSource, Operation};
use pdf_core::outline::ViewDest;
use pdf_core::properties::Description;
use pdf_core::save::{SaveKind, save_atomic};
use pdf_core::session::{OpenOptions, Session};
use pdf_core::signature::identity::{NewCertificate, SigningIdentity};
use pdf_core::signature::trust::{Identity, TrustStore};
use pdf_core::signature::write::{Look, Place, Request};
use pdf_core::signature::x509::Certificate;
use pdf_core::signature::{DocumentState, Signature, SignatureKind, check_file_at};
use pdf_core::testgen::{SampleSpec, form_document, form_scripts_document, sample_document};

/// 27 December 2026, 08:00 UTC.
const NOW: i64 = 1_798_358_400;

struct Nobody;

impl TrustStore for Nobody {
    fn judge(&self, _: &Certificate, _: &[Certificate], _: i64) -> Identity {
        Identity::Unknown
    }
}

fn out(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-output/pdf-core/signature-limits")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn ada() -> Arc<SigningIdentity> {
    let new = NewCertificate {
        name: "Ada Example".into(),
        organization: None,
        email: None,
        years: 5,
    };
    Arc::new(SigningIdentity::create(&new, "secret", NOW).unwrap().0)
}

fn request(place: Place, certify: Option<u8>) -> Request {
    Request {
        place,
        reason: None,
        location: None,
        look: Look {
            ink: None,
            details: true,
        },
        at: NOW,
        offset: 0,
        certify,
        anyway: false,
        time_server: None,
    }
}

const BOX: Place = Place::Box {
    page: 0,
    rect: Rect {
        x0: 40.0,
        y0: 40.0,
        x1: 200.0,
        y1: 90.0,
    },
};

fn check(path: &Path) -> Vec<Signature> {
    check_file_at(path, None, &[], &Nobody, NOW).unwrap()
}

fn qpdf(path: &Path) {
    let qpdf = std::env::var("QPDF").unwrap_or_else(|_| "qpdf".into());
    // Not installed everywhere; the interop suite needs it.
    if let Ok(result) = std::process::Command::new(qpdf)
        .arg("--check")
        .arg(path)
        .output()
    {
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
    }
}

fn note(page: usize, text: &str) -> NewAnnotation {
    NewAnnotation {
        page,
        body: Body::Note {
            at: Point { x: 300.0, y: 60.0 },
            text: text.into(),
        },
        color: Rgb::BLACK,
        opacity: 1.0,
        author: "Bo".into(),
    }
}

fn blank(count: usize) -> Operation {
    Operation::InsertBlankPages {
        at: 1,
        count,
        width: 300.0,
        height: 300.0,
    }
}

fn top(page: usize) -> ViewDest {
    ViewDest {
        page,
        x: 0.0,
        y: 10.0,
    }
}

/// A form with more pages, two bookmarks and a note that lacks its name, not signed.
fn document(dir: &Path) -> PathBuf {
    let path = dir.join("document.pdf");
    let doc = form_scripts_document().unwrap();
    save_atomic(&doc, SaveKind::Full, None, &path).unwrap();
    let (session, _) = Session::open(&path, None).unwrap();
    session.apply(blank(2)).unwrap();
    for (index, title) in ["One", "Two"].into_iter().enumerate() {
        session
            .apply(Operation::AddBookmark {
                parent: None,
                index,
                title: title.into(),
                dest: top(index),
            })
            .unwrap();
    }
    session
        .apply(Operation::AddAnnotation {
            annotation: note(1, "before"),
        })
        .unwrap();
    session.save(SaveKind::Full, None).unwrap();
    session.close();
    // Something to repair.
    let doc = PdfDocument::open(path.to_str().unwrap()).unwrap();
    let annots = doc.find_page(1).unwrap().get_dict("Annots").unwrap();
    let mut note = annots.unwrap().get_array(0).unwrap().unwrap();
    note.dict_delete("NM").unwrap();
    let broken = dir.join("to-sign.pdf");
    save_atomic(&doc, SaveKind::Full, None, &broken).unwrap();
    broken
}

fn text_field(session: &Session) -> FormField {
    let (fields, _) = session.page_fields(0).unwrap();
    fields
        .into_iter()
        .find(|f| f.kind == FieldKind::Text && !f.read_only)
        .unwrap()
}

fn fill(session: &Session, value: &str) -> Operation {
    Operation::SetFieldValue {
        page: 0,
        id: text_field(session).id,
        value: FieldValue::Text(value.into()),
    }
}

/// One of every operation, on the document above.
fn operations(session: &Session, other: &Path) -> Vec<Operation> {
    let info = session.info().unwrap();
    let bookmark = |i: usize| info.outline.items[i].id;
    let annotation = info.annotations[1][0].id;
    let edit = |contents: &str| AnnotationEdit {
        contents: Some(contents.into()),
        ..AnnotationEdit::default()
    };
    let source = |pages: Vec<usize>| InsertSource {
        path: other.to_path_buf(),
        password: None,
        pages,
        picture: false,
    };
    let field = text_field(session);
    let widgets = session.form_design().unwrap().0.widgets;
    let button = widgets.iter().find(|w| w.name == "reset").unwrap().id;
    vec![
        Operation::RotatePages {
            pages: vec![0],
            degrees: 90,
        },
        Operation::CropPages {
            pages: vec![0],
            margins: Margins {
                top: 10.0,
                right: 10.0,
                bottom: 10.0,
                left: 10.0,
            },
        },
        Operation::MovePages {
            pages: vec![0],
            to: 2,
        },
        Operation::DeletePages { pages: vec![2] },
        Operation::AddBookmark {
            parent: None,
            index: 0,
            title: "Zero".into(),
            dest: top(0),
        },
        Operation::RenameBookmark {
            id: bookmark(0),
            title: "Uno".into(),
        },
        Operation::MoveBookmark {
            id: bookmark(1),
            parent: None,
            index: 0,
        },
        Operation::DeleteBookmark { id: bookmark(0) },
        Operation::SetBookmarkDestination {
            id: bookmark(0),
            dest: top(2),
        },
        Operation::SetBookmarkColor {
            id: bookmark(0),
            color: Some([1.0, 0.0, 0.0]),
        },
        Operation::SetPageLabels {
            rules: vec![LabelRule {
                prefix: "A-".into(),
                ..LabelRule::decimal_from_one(0)
            }],
        },
        Operation::InsertPages {
            sources: vec![source(vec![])],
            at: 1,
            options: InsertOptions::default(),
        },
        blank(1),
        Operation::ReplacePages {
            pages: vec![1],
            source: source(vec![0]),
        },
        Operation::AddAnnotation {
            annotation: note(0, "new"),
        },
        Operation::AddAnnotations {
            annotations: vec![note(0, "a"), note(1, "b")],
        },
        Operation::UpdateAnnotation {
            page: 1,
            id: annotation,
            edit: edit("after"),
        },
        Operation::DeleteAnnotation {
            page: 1,
            id: annotation,
        },
        Operation::UpdateAnnotations {
            updates: vec![AnnotationUpdate {
                page: 1,
                id: annotation,
                edit: edit("after"),
            }],
        },
        Operation::DeleteAnnotations {
            annotations: vec![(1, annotation)],
        },
        Operation::AddReply {
            page: 1,
            parent: annotation,
            text: "yes".into(),
            author: "Bo".into(),
        },
        Operation::RepairAnnotations,
        Operation::SetDescription {
            description: Description {
                title: "Title".into(),
                author: String::new(),
                subject: String::new(),
                keywords: String::new(),
            },
        },
        fill(session, "Ada"),
        Operation::ResetForm {
            names: Vec::new(),
            exclude: true,
        },
        Operation::PressButton {
            page: 0,
            id: button,
        },
        Operation::EditForm {
            edit: FormEdit::AddFields(vec![NewField {
                page: 0,
                kind: NewKind::Text,
                rect: [300.0, 300.0, 400.0, 320.0],
                name: None,
                join: None,
                props: None,
            }]),
        },
        Operation::EditForm {
            edit: FormEdit::Delete(vec![(0, field.id)]),
        },
        Operation::ImportFormData {
            values: vec![FieldData {
                name: field.name,
                value: DataValue::Text("Bo".into()),
            }],
        },
        Operation::FillSign {
            edit: FillSignEdit::Add {
                item: NewItem {
                    page: 0,
                    kind: ItemKind::Check,
                    rect: Rect::new(300.0, 60.0, 312.0, 72.0),
                    text: String::new(),
                    size: 12.0,
                    color: Rgb::BLACK,
                    char_spacing: 0.0,
                    font: None,
                    detected: false,
                    ink: None,
                },
                initials: false,
            },
        },
    ]
}

/// Which operation it is. A new one doesn't compile here until it is in the list above.
fn number(op: &Operation) -> usize {
    match op {
        Operation::RotatePages { .. } => 0,
        Operation::CropPages { .. } => 1,
        Operation::MovePages { .. } => 2,
        Operation::DeletePages { .. } => 3,
        Operation::AddBookmark { .. } => 4,
        Operation::RenameBookmark { .. } => 5,
        Operation::MoveBookmark { .. } => 6,
        Operation::DeleteBookmark { .. } => 7,
        Operation::SetBookmarkDestination { .. } => 8,
        Operation::SetBookmarkColor { .. } => 9,
        Operation::SetPageLabels { .. } => 10,
        Operation::InsertPages { .. } => 11,
        Operation::InsertBlankPages { .. } => 12,
        Operation::ReplacePages { .. } => 13,
        Operation::AddAnnotation { .. } => 14,
        Operation::AddAnnotations { .. } => 15,
        Operation::UpdateAnnotation { .. } => 16,
        Operation::DeleteAnnotation { .. } => 17,
        Operation::UpdateAnnotations { .. } => 18,
        Operation::DeleteAnnotations { .. } => 19,
        Operation::AddReply { .. } => 20,
        Operation::RepairAnnotations => 21,
        Operation::SetDescription { .. } => 22,
        Operation::SetFieldValue { .. } => 23,
        Operation::ResetForm { .. } => 24,
        Operation::PressButton { .. } => 25,
        Operation::EditForm { .. } => 26,
        Operation::ImportFormData { .. } => 27,
        Operation::FillSign { .. } => 28,
    }
}
const OPERATIONS: usize = 29;

#[test]
fn every_operation_is_refused_exactly_where_it_breaks_the_certification() {
    let dir = out("operations");
    let unsigned = document(&dir);
    let other = dir.join("other.pdf");
    let spec = SampleSpec::default();
    save_atomic(
        &sample_document(&spec).unwrap(),
        SaveKind::Full,
        None,
        &other,
    )
    .unwrap();
    for permission in 1..=3 {
        let certified = dir.join(format!("certified-{permission}.pdf"));
        let (session, _) = Session::open(&unsigned, None).unwrap();
        // Something for Clear form and the button to do.
        session.apply(fill(&session, "typed")).unwrap();
        let signed = session
            .sign(ada(), request(BOX, Some(permission)), certified.clone())
            .unwrap();
        assert_eq!(signed.save.flags.edit_limit, Some(permission));
        assert_eq!(signed.save.read_only, permission == 1);
        qpdf(&certified);
        let found = check(&certified);
        assert_eq!(found[0].kind, SignatureKind::Certification);
        assert_eq!(found[0].document, DocumentState::Unchanged);
        assert_eq!(found[0].limits.permission, Some(permission));

        let mut seen = BTreeSet::new();
        let count = operations(&Session::open(&certified, None).unwrap().0, &other).len();
        for i in 0..count {
            // A file for each: Windows may hold the last one for a moment after it is closed.
            let edited = dir.join(format!("edited-{permission}-{i}.pdf"));
            std::fs::copy(&certified, &edited).unwrap();
            let (session, info) = Session::open(&edited, None).unwrap();
            assert_eq!(info.read_only, permission == 1);
            let op = operations(&session, &other).swap_remove(i);
            seen.insert(number(&op));
            let what = format!("{permission}: {}", op.name());

            let refused = match session.check_limits(op.clone()) {
                Ok(()) => false,
                Err(Error::SignatureLimits { field: None }) => true,
                Err(e) => panic!("{what}: {e}"),
            };
            let applied = session.apply(op.clone());
            match (permission, refused) {
                (1, _) => assert!(matches!(applied, Err(Error::ReadOnly)), "{what}"),
                (_, true) => assert!(
                    matches!(applied, Err(Error::SignatureLimits { .. })),
                    "{what}: {applied:?}"
                ),
                (_, false) => drop(applied.unwrap_or_else(|e| panic!("{what}: {e}"))),
            }
            if refused || permission == 1 {
                assert!(!session.info().unwrap().state.dirty, "{what}");
                // Edit anyway.
                if permission == 1 {
                    session.enable_editing().unwrap();
                } else {
                    session.break_signatures().unwrap();
                }
                session.apply(op).unwrap_or_else(|e| panic!("{what}: {e}"));
            }
            let saved = session.save(SaveKind::Incremental, None).unwrap();
            // Still being edited, whatever the file says.
            assert!(!saved.read_only, "{what}");
            let after = check(&edited).remove(0);
            let broken = match after.document {
                DocumentState::ChangedAgainst => true,
                DocumentState::ChangedAsAllowed | DocumentState::Unchanged => false,
                state => panic!("{what}: {state:?}"),
            };
            assert_eq!(refused, broken, "{what}: {:?}", after.changes);
            session.close();
        }
        assert_eq!(seen.len(), OPERATIONS);
    }
}

#[test]
fn signing_respects_the_certification() {
    let dir = out("signing");
    let unsigned = document(&dir);
    for (permission, place, allowed) in [
        (2, Place::Invisible, true),
        (2, BOX, false),
        (3, BOX, true),
        (3, Place::Invisible, true),
    ] {
        let target = dir.join("signed.pdf");
        let (session, _) = Session::open(&unsigned, None).unwrap();
        session
            .sign(
                ada(),
                request(Place::Invisible, Some(permission)),
                target.clone(),
            )
            .unwrap();
        assert_eq!(session.check_signing(place).is_ok(), allowed);
        let again = session.sign(ada(), request(place, None), target.clone());
        assert_eq!(
            matches!(again, Err(Error::SignatureLimits { .. })),
            !allowed
        );
        if !allowed {
            let anyway = Request {
                anyway: true,
                ..request(place, None)
            };
            session.sign(ada(), anyway, target.clone()).unwrap();
        }
        let first = check(&target).remove(0);
        assert_eq!(first.document != DocumentState::ChangedAgainst, allowed);
        // Only the first signature certifies.
        let late = session.sign(ada(), request(Place::Invisible, Some(3)), target.clone());
        assert!(matches!(late, Err(Error::InvalidArgument(_))), "{late:?}");
    }
    // One that allows nothing is for reading only, signing included, also after it was
    // signed anyway: that signature may be broken no more than the first.
    let target = dir.join("nothing.pdf");
    let (session, _) = Session::open(&unsigned, None).unwrap();
    session
        .sign(ada(), request(BOX, Some(1)), target.clone())
        .unwrap();
    let again = session.sign(ada(), request(Place::Invisible, None), target.clone());
    assert!(matches!(again, Err(Error::ReadOnly)));
    session.enable_editing().unwrap();
    let again = session
        .sign(ada(), request(Place::Invisible, None), target.clone())
        .unwrap();
    assert!(again.save.read_only);
}

/// A signature that locks a field keeps it from changing, by hand and through scripts.
#[test]
fn locked_fields_are_not_filled_in() {
    let dir = out("locked");
    let path = dir.join("a.pdf");
    let mut doc = form_document().unwrap();
    let id = pdf_core::forms::create::create(
        &mut doc,
        &NewField {
            page: 0,
            kind: NewKind::Signature,
            rect: [300.0, 300.0, 480.0, 336.0],
            name: None,
            join: None,
            props: None,
        },
    )
    .unwrap();
    let plain = dir.join("plain.pdf");
    save_atomic(&doc, SaveKind::Full, None, &plain).unwrap();
    let locked = text_field(&Session::open(&plain, None).unwrap().0).name;
    let mut widget = doc.new_indirect(id as i32, 0).unwrap();
    let lock = format!("<</Type/SigFieldLock/Action/Include/Fields[({locked})]>>");
    widget
        .dict_put("Lock", doc.new_object_from_str(&lock).unwrap())
        .unwrap();
    save_atomic(&doc, SaveKind::Full, None, &path).unwrap();

    let (session, _) = Session::open(&path, None).unwrap();
    // Not signed yet, nothing is locked.
    session.apply(fill(&session, "before")).unwrap();
    let signed = session
        .sign(
            ada(),
            request(Place::Field { page: 0, id }, None),
            path.clone(),
        )
        .unwrap();
    assert_eq!(signed.save.flags.edit_limit, None);
    let whole = |e: Error| match e {
        Error::SignatureLimits { field } => field.unwrap(),
        e => panic!("{e}"),
    };
    let import = Operation::ImportFormData {
        values: vec![FieldData {
            name: locked.clone(),
            value: DataValue::Text("later".into()),
        }],
    };
    let clear = Operation::ResetForm {
        names: Vec::new(),
        exclude: true,
    };
    for op in [fill(&session, "later"), import, clear] {
        assert_eq!(whole(session.apply(op).unwrap_err()), locked);
        let state = session.info().unwrap().state;
        assert!(!state.dirty && state.undo_name.is_none());
    }
    // Another field can be filled in, and the pages of a document nobody certified change.
    let (fields, _) = session.page_fields(0).unwrap();
    let check_box = fields
        .iter()
        .find(|f| f.kind == FieldKind::Checkbox && !f.read_only)
        .unwrap();
    session
        .apply(Operation::SetFieldValue {
            page: 0,
            id: check_box.id,
            value: FieldValue::Checked(true),
        })
        .unwrap();
    session.save(SaveKind::Incremental, None).unwrap();
    assert_eq!(check(&path)[0].document, DocumentState::ChangedAsAllowed);
    session.break_signatures().unwrap();
    session.apply(fill(&session, "later")).unwrap();
}

/// A form's own calculations reach fields the user didn't fill in.
#[test]
fn a_script_does_not_change_a_locked_field() {
    struct Quiet;
    impl ScriptHost for Quiet {
        fn alert(&self, alert: &ScriptAlert) -> AlertAnswer {
            AlertAnswer {
                button: alert.buttons.closed(),
                checked: false,
            }
        }
        fn launch_url(&self, _: &str) {}
        fn print(&self) {}
        fn refused(&self, _: &RefusedAction) {}
        fn log(&self, _: &str) {}
    }
    let dir = out("scripts");
    let path = dir.join("a.pdf");
    let mut doc = form_scripts_document().unwrap();
    let id = pdf_core::forms::create::create(
        &mut doc,
        &NewField {
            page: 0,
            kind: NewKind::Signature,
            rect: [300.0, 600.0, 480.0, 636.0],
            name: None,
            join: None,
            props: None,
        },
    )
    .unwrap();
    let mut widget = doc.new_indirect(id as i32, 0).unwrap();
    widget
        .dict_put(
            "Lock",
            doc.new_object_from_str("<</Type/SigFieldLock/Action/Include/Fields[(total)]>>")
                .unwrap(),
        )
        .unwrap();
    save_atomic(&doc, SaveKind::Full, None, &path).unwrap();
    let (session, _) = Session::open(&path, None).unwrap();
    session.set_scripts(Some(Arc::new(Quiet))).unwrap();
    session
        .sign(
            ada(),
            request(Place::Field { page: 0, id }, None),
            path.clone(),
        )
        .unwrap();
    let (fields, _) = session.page_fields(0).unwrap();
    let a = fields.iter().find(|f| f.name == "a").unwrap().id;
    let op = Operation::SetFieldValue {
        page: 0,
        id: a,
        value: FieldValue::Text("7".into()),
    };
    session.check_limits(op.clone()).unwrap();
    let refused = session.apply(op.clone());
    assert!(
        matches!(&refused, Err(Error::SignatureLimits { field: Some(f) }) if f == "total"),
        "{refused:?}"
    );
    assert!(!session.info().unwrap().state.dirty);
    session.break_signatures().unwrap();
    session.apply(op).unwrap();

    // Of a certified form, a script may fill fields in, and not show or hide one.
    let certified = dir.join("certified.pdf");
    let plain = dir.join("plain.pdf");
    let doc = form_scripts_document().unwrap();
    save_atomic(&doc, SaveKind::Full, None, &plain).unwrap();
    let (session, _) = Session::open(&plain, None).unwrap();
    session.set_scripts(Some(Arc::new(Quiet))).unwrap();
    session
        .sign(ada(), request(Place::Invisible, Some(2)), certified.clone())
        .unwrap();
    let (fields, _) = session.page_fields(0).unwrap();
    let id = |name: &str| fields.iter().find(|f| f.name == name).unwrap().id;
    session
        .apply(Operation::SetFieldValue {
            page: 0,
            id: id("a"),
            value: FieldValue::Text("7".into()),
        })
        .unwrap();
    session.save(SaveKind::Incremental, None).unwrap();
    assert_eq!(
        check(&certified)[0].document,
        DocumentState::ChangedAsAllowed
    );
    let shows = Operation::SetFieldValue {
        page: 0,
        id: id("show"),
        value: FieldValue::Checked(true),
    };
    let refused = session.apply(shows.clone());
    assert!(
        matches!(refused, Err(Error::SignatureLimits { field: None })),
        "{refused:?}"
    );
    session.break_signatures().unwrap();
    session.apply(shows).unwrap();
    session.save(SaveKind::Incremental, None).unwrap();
    assert_eq!(check(&certified)[0].document, DocumentState::ChangedAgainst);
}

/// Bookmarks expanded in the panel are no change anybody made: they are not written into a
/// signed document, whose signature allows no change of its bookmarks.
#[test]
fn expanded_bookmarks_do_not_break_a_signature() {
    let dir = out("bookmarks");
    let path = document(&dir);
    let (session, info) = Session::open(&path, None).unwrap();
    let parent = info.outline.items[0].id;
    session
        .apply(Operation::MoveBookmark {
            id: info.outline.items[1].id,
            parent: Some(parent),
            index: 0,
        })
        .unwrap();
    session
        .sign(ada(), request(BOX, None), path.clone())
        .unwrap();
    let open = session.info().unwrap().outline.items[0].open;
    session.set_bookmark_open(parent, !open).unwrap();
    session
        .apply(Operation::AddAnnotation {
            annotation: note(0, "later"),
        })
        .unwrap();
    session.save(SaveKind::Incremental, None).unwrap();
    assert_eq!(check(&path)[0].document, DocumentState::ChangedAsAllowed);
}

/// The invisible certification of a PDF/A file keeps its claim, and with editing enabled the
/// limits still hold.
#[test]
fn a_certified_pdfa_file_keeps_its_claim_and_its_limits() {
    let dir = out("pdfa");
    let path = dir.join("a.pdf");
    let pdfa = Some(PdfA {
        part: 2,
        conformance: Some('B'),
    });
    let spec = SampleSpec {
        pdfa,
        ..SampleSpec::default()
    };
    save_atomic(
        &sample_document(&spec).unwrap(),
        SaveKind::Full,
        None,
        &path,
    )
    .unwrap();
    let (session, _) = Session::open(&path, None).unwrap();
    let signed = session
        .sign(ada(), request(Place::Invisible, Some(2)), path.clone())
        .unwrap();
    assert_eq!(signed.save.flags.pdfa, pdfa);
    qpdf(&path);
    let options = OpenOptions {
        pdfa_read_only: true,
        ..OpenOptions::default()
    };
    let (session, info) = Session::open_with(&path, None, options).unwrap();
    assert!(info.read_only);
    session.enable_editing().unwrap();
    let refused = session.apply(Operation::AddAnnotation {
        annotation: note(0, "later"),
    });
    assert!(matches!(refused, Err(Error::SignatureLimits { .. })));
}

#[test]
fn a_recovered_document_can_still_be_edited() {
    let dir = out("recovery");
    let path = document(&dir);
    let (session, _) = Session::open(&path, None).unwrap();
    session
        .sign(ada(), request(BOX, Some(1)), path.clone())
        .unwrap();
    session.enable_editing().unwrap();
    session.apply(blank(1)).unwrap();
    let copy = dir.join("copy.pdf");
    session.write_recovery(&copy, None).unwrap();
    session.close();
    let (restored, info) = Session::restore(&copy, &path, None).unwrap();
    assert!(!info.read_only);
    restored.apply(blank(1)).unwrap();
    restored.save(SaveKind::Incremental, None).unwrap();
    assert_eq!(check(&path)[0].document, DocumentState::ChangedAgainst);
}
