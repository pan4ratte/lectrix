//! Signing with a certificate (section 6.17, ADR 0052): certificate files as other programs
//! write them, what a signed file holds, and that nothing is lost when signing fails.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use mupdf::pdf::{PdfDocument, PdfObject};
use pdf_core::docinfo::PdfA;
use pdf_core::error::Error;
use pdf_core::fillsign::{SignatureInk, Strokes};
use pdf_core::forms::create::{NewField, NewKind, create};
use pdf_core::forms::{FieldKind, FieldValue};
use pdf_core::geometry::Rect;
use pdf_core::ops::Operation;
use pdf_core::platform::KeyStore;
use pdf_core::protection::{Changes, Printing, ProtectionSettings, Restrict, Restrictions};
use pdf_core::save::{SaveKind, save_atomic};
use pdf_core::session::{OpenOptions, ProtectionChange, Session};
use pdf_core::signature::identity::{NewCertificate, Problem, SigningIdentity, offered};
use pdf_core::signature::trust::{Identity, TrustStore};
use pdf_core::signature::write::{Look, Place, Request, preview, sign_file};
use pdf_core::signature::x509::Certificate;
use pdf_core::signature::{
    ChangeKind, DocumentState, KeyKind, Signature, TimeSource, check_file_at,
};
use pdf_core::testgen::{SampleSpec, form_document, sample_document, servers};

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
        .join("../../target/test-output/pdf-core/signing")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn pfx(name: &str) -> Vec<u8> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/signatures/pfx");
    std::fs::read(dir.join(format!("{name}.p12"))).unwrap()
}

fn ada() -> Arc<SigningIdentity> {
    let new = NewCertificate {
        name: "Ada Example".into(),
        organization: Some("Example Works".into()),
        email: Some("ada@example.com".into()),
        years: 5,
    };
    Arc::new(SigningIdentity::create(&new, "secret", NOW).unwrap().0)
}

fn request(place: Place) -> Request {
    Request {
        place,
        reason: Some("I agree".into()),
        location: Some("Łódź".into()),
        look: Look {
            ink: None,
            details: true,
        },
        at: NOW,
        offset: 60,
        certify: None,
        anyway: false,
        time_server: None,
    }
}

fn in_box(page: usize) -> Place {
    Place::Box {
        page,
        rect: Rect::new(40.0, 40.0, 240.0, 100.0),
    }
}

fn write(doc: &PdfDocument, path: &Path) {
    save_atomic(doc, SaveKind::Full, None, path).unwrap();
}

fn sample(path: &Path, spec: SampleSpec) {
    write(&sample_document(&spec).unwrap(), path);
}

fn check(path: &Path, password: Option<&str>) -> Vec<Signature> {
    check_file_at(path, password, &[], &Nobody, NOW).unwrap()
}

fn qpdf(path: &Path, password: Option<&str>) {
    let mut command =
        std::process::Command::new(std::env::var("QPDF").unwrap_or_else(|_| "qpdf".into()));
    if let Some(password) = password {
        command.arg(format!("--password={password}"));
    }
    // Not installed everywhere; the interop suite needs it.
    if let Ok(result) = command.arg("--check").arg(path).output() {
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
    }
}

/// The only files left in a folder.
fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    all.sort();
    all
}

#[test]
fn certificate_files_of_other_programs_open() {
    for name in [
        "3des",
        "aes128-sha1",
        "ec",
        "ec384",
        "legacy-rc2-3des",
        "new",
        "nomac",
        "windows",
    ] {
        let data = pfx(name);
        let identity = SigningIdentity::read(&data, "secret", NOW).unwrap();
        assert!(!identity.certificate.name().is_empty(), "{name}");
        let wrong = SigningIdentity::read(&data, "Secret", NOW).unwrap_err();
        assert!(
            matches!(wrong, Error::SigningCertificate(Problem::WrongPassword)),
            "{name}: {wrong}"
        );
        // What it signs holds.
        let dir = out(&format!("pfx-{name}"));
        let (source, target) = (dir.join("a.pdf"), dir.join("b.pdf"));
        sample(&source, SampleSpec::default());
        sign_file(
            &source,
            None,
            &identity,
            &request(Place::Invisible),
            &target,
        )
        .unwrap();
        let all = check(&target, None);
        assert_eq!(all[0].document, DocumentState::Unchanged, "{name}");
        assert!(!all[0].weak, "{name}");
    }
    for name in ["empty", "empty-legacy"] {
        SigningIdentity::read(&pfx(name), "", NOW).unwrap();
        assert!(SigningIdentity::read(&pfx(name), "x", NOW).is_err());
    }
}

#[test]
fn a_certificate_made_here_reads_back() {
    let new = NewCertificate {
        name: "Żaneta Example".into(),
        organization: None,
        email: Some("z@example.com".into()),
        years: 1,
    };
    let (made, file) = SigningIdentity::create(&new, "pässword", NOW).unwrap();
    let read = SigningIdentity::read(&file, "pässword", NOW).unwrap();
    assert_eq!(read.certificate.der, made.certificate.der);
    assert_eq!(read.certificate.name(), "Żaneta Example");
    assert_eq!(read.certificate.email(), Some("z@example.com"));
    assert!(read.certificate.self_issued() && read.certificate.may_sign_documents());
    assert!(read.certificate.valid_at(NOW));
    assert!(read.certificate.valid_at(NOW + 364 * 86_400));
    assert!(!read.certificate.valid_at(NOW + 367 * 86_400));
    std::fs::write(out("made").join("made.p12"), file).unwrap();

    for (name, password, years) in [("", "x", 1), ("A", "", 1), ("A", "x", 0)] {
        let new = NewCertificate {
            name: name.into(),
            years,
            ..new.clone()
        };
        assert!(SigningIdentity::create(&new, password, NOW).is_err());
    }
}

#[test]
fn a_document_is_signed_with_its_unsaved_changes() {
    let dir = out("session");
    let (source, target) = (dir.join("contract.pdf"), dir.join("contract-signed.pdf"));
    sample(&source, SampleSpec::default());
    let before = std::fs::read(&source).unwrap();
    let (session, _) = Session::open(&source, None).unwrap();
    let revision = session
        .apply(Operation::DeletePages { pages: vec![1] })
        .unwrap()
        .state
        .revision;

    let signed = session
        .sign(ada(), request(in_box(0)), target.clone())
        .unwrap();
    // The page is drawn anew, with the signature.
    assert!(signed.save.state.revision > revision);
    assert_eq!(signed.field, "Signature1");
    assert_eq!(signed.save.path, target);
    assert!(!signed.save.state.dirty && signed.save.flags.signed);
    assert_eq!(signed.save.state.undo_name, None);
    assert_eq!(std::fs::read(&source).unwrap(), before);
    assert_eq!(names(&dir), ["contract-signed.pdf", "contract.pdf"]);

    let all = check(&target, None);
    let s = &all[0];
    assert_eq!(s.document, DocumentState::Unchanged);
    assert!(!s.later);
    assert_eq!(s.reason.as_deref(), Some("I agree"));
    assert_eq!(s.location.as_deref(), Some("Łódź"));
    assert_eq!(s.certificate.as_ref().unwrap().name(), "Ada Example");
    assert_eq!(s.page, Some(0));
    qpdf(&target, None);

    // A second signature, in place: the first still holds, and says what came later.
    let second = session
        .sign(ada(), request(Place::Invisible), target.clone())
        .unwrap();
    assert_eq!(second.field, "Signature2");
    let all = check(&target, None);
    assert_eq!(all.len(), 2);
    let first = all.iter().find(|s| s.name == "Signature1").unwrap();
    assert!(
        first.changes.iter().all(|c| c.allowed),
        "{:?}",
        first.changes
    );
    assert!(matches!(
        first.document,
        DocumentState::Unchanged | DocumentState::ChangedAsAllowed
    ));
    assert!(
        first
            .changes
            .iter()
            .any(|c| matches!(c.kind, ChangeKind::SignatureAdded | ChangeKind::Signed))
    );
    qpdf(&target, None);
}

#[test]
fn an_empty_signature_field_is_signed_once() {
    let dir = out("field");
    let (source, target) = (dir.join("a.pdf"), dir.join("b.pdf"));
    let mut doc = form_document().unwrap();
    let id = create(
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
    write(&doc, &source);
    let (session, _) = Session::open(&source, None).unwrap();
    let place = Place::Field { page: 0, id };
    session.sign(ada(), request(place), target.clone()).unwrap();
    assert_eq!(check(&target, None)[0].document, DocumentState::Unchanged);
    qpdf(&target, None);
    let again = session.sign(ada(), request(place), target.clone());
    assert!(matches!(again, Err(Error::FieldNotToSign)));
}

/// The signature field locks the others: once it is signed, filling one in is not allowed.
#[test]
fn a_field_that_locks_others_locks_them_when_signed() {
    let dir = out("locks");
    let (source, target) = (dir.join("a.pdf"), dir.join("b.pdf"));
    let mut doc = form_document().unwrap();
    let field = NewField {
        page: 0,
        kind: NewKind::Signature,
        rect: [300.0, 300.0, 480.0, 336.0],
        name: None,
        join: None,
        props: None,
    };
    let id = create(&mut doc, &field).unwrap();
    let mut widget = doc.new_indirect(id as i32, 0).unwrap();
    let lock = "<</Type/SigFieldLock/Action/All>>";
    widget
        .dict_put("Lock", doc.new_object_from_str(lock).unwrap())
        .unwrap();
    write(&doc, &source);
    let (session, _) = Session::open(&source, None).unwrap();
    session
        .sign(ada(), request(Place::Field { page: 0, id }), target.clone())
        .unwrap();
    assert_eq!(check(&target, None)[0].document, DocumentState::Unchanged);

    let (fields, _) = session.page_fields(0).unwrap();
    assert!(fields.iter().any(|f| f.id == id && f.signed));
    let text = fields
        .iter()
        .find(|f| f.kind == FieldKind::Text && !f.read_only)
        .unwrap();
    let fill = Operation::SetFieldValue {
        page: 0,
        id: text.id,
        value: FieldValue::Text("later".into()),
    };
    // The lock holds from the moment of signing, without the file being opened again.
    assert!(matches!(
        session.apply(fill.clone()),
        Err(Error::SignatureLimits { field: Some(name) }) if name == text.name
    ));
    session.break_signatures().unwrap();
    session.apply(fill).unwrap();
    session.save(SaveKind::Incremental, None).unwrap();
    assert_eq!(
        check(&target, None)[0].document,
        DocumentState::ChangedAgainst
    );
}

/// Restrictions that allow filling in allow signing in a field, and no new field.
#[test]
fn restrictions_decide_where_to_sign() {
    let dir = out("restricted");
    let (source, target) = (dir.join("a.pdf"), dir.join("b.pdf"));
    let mut doc = form_document().unwrap();
    let field = NewField {
        page: 0,
        kind: NewKind::Signature,
        rect: [300.0, 300.0, 480.0, 336.0],
        name: None,
        join: None,
        props: None,
    };
    let id = create(&mut doc, &field).unwrap();
    write(&doc, &dir.join("open.pdf"));
    let settings = ProtectionSettings {
        open_password: None,
        restrict: Some(Restrict {
            password: "owner".into(),
            restrictions: Restrictions {
                printing: Printing::HighResolution,
                changes: Changes::FormsAndSigning,
                copying: true,
            },
        }),
    };
    let (session, _) = Session::open(&dir.join("open.pdf"), None).unwrap();
    session
        .set_protection(Some(ProtectionChange::Set(settings)))
        .unwrap();
    session.save(SaveKind::Full, Some(source.clone())).unwrap();

    let (session, _) = Session::open(&source, None).unwrap();
    for place in [in_box(0), Place::Invisible] {
        let refused = session.sign(ada(), request(place), target.clone());
        assert!(matches!(refused, Err(Error::NotPermitted)));
    }
    session
        .sign(ada(), request(Place::Field { page: 0, id }), target.clone())
        .unwrap();
    assert_eq!(check(&target, None)[0].document, DocumentState::Unchanged);
    assert!(session.protection().unwrap().is_some());
}

#[test]
fn an_encrypted_file_stays_encrypted_and_takes_a_new_protection_along() {
    let dir = out("encrypted");
    let (source, target) = (dir.join("a.pdf"), dir.join("b.pdf"));
    sample(&source, SampleSpec::default());
    let (session, _) = Session::open(&source, None).unwrap();
    let settings = ProtectionSettings {
        open_password: Some("open".into()),
        restrict: None,
    };
    session
        .set_protection(Some(ProtectionChange::Set(settings)))
        .unwrap();
    session
        .sign(ada(), request(in_box(0)), target.clone())
        .unwrap();
    assert!(check_file_at(&target, None, &[], &Nobody, NOW).is_err());
    assert_eq!(
        check(&target, Some("open"))[0].document,
        DocumentState::Unchanged
    );
    qpdf(&target, Some("open"));
    session
        .sign(ada(), request(Place::Invisible), target.clone())
        .unwrap();
    let all = check(&target, Some("open"));
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|s| s.changes.iter().all(|c| c.allowed)));
}

#[test]
fn a_signing_that_fails_changes_nothing() {
    let dir = out("fails");
    let source = dir.join("a.pdf");
    sample(&source, SampleSpec::default());
    let before = std::fs::read(&source).unwrap();
    let (session, _) = Session::open(&source, None).unwrap();
    let state = session
        .apply(Operation::DeletePages { pages: vec![1] })
        .unwrap()
        .state;

    let expired = Request {
        at: NOW + 40 * 31_557_600,
        ..request(in_box(0))
    };
    let attempts = [
        (expired, source.clone()),
        (request(in_box(99)), source.clone()),
        (request(Place::Field { page: 0, id: 1 }), source.clone()),
        // Nothing can be written there.
        (request(in_box(0)), dir.join("missing/b.pdf")),
    ];
    for (request, target) in attempts {
        assert!(session.sign(ada(), request, target).is_err());
        // Its undo history too.
        session.undo().unwrap();
        assert_eq!(session.redo().unwrap().state, state);
        assert_eq!(std::fs::read(&source).unwrap(), before);
        assert_eq!(names(&dir), ["a.pdf"]);
    }
    // Another program keeps the target open: the signature is made, and thrown away.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&source)
            .unwrap();
        let locked = session.sign(ada(), request(in_box(0)), source.clone());
        assert!(matches!(locked, Err(Error::TargetLocked(_))), "{locked:?}");
        drop(held);
        assert_eq!(std::fs::read(&source).unwrap(), before);
        assert_eq!(names(&dir), ["a.pdf"]);
    }
    // And after all that it still works.
    session
        .sign(ada(), request(in_box(0)), source.clone())
        .unwrap();
    assert_eq!(check(&source, None)[0].document, DocumentState::Unchanged);
}

/// Of the certificates the system has, those that can sign a document in somebody's name:
/// not one a computer made for itself, nor one that isn't valid now.
#[test]
fn only_certificates_that_can_sign_are_offered() {
    struct Has(Vec<Certificate>);
    impl KeyStore for Has {
        fn list(&self) -> Vec<Certificate> {
            self.0.clone()
        }
        fn issuers(&self, _: &Certificate, _: i64) -> Vec<Certificate> {
            Vec::new()
        }
        fn sign(
            &self,
            _: &Certificate,
            _: KeyKind,
            _: &[u8],
            _: Option<isize>,
        ) -> Result<Vec<u8>, Error> {
            Err(Error::Cancelled)
        }
    }
    // One an authority issued, for signing documents.
    let signed = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/signatures/plain.pdf");
    let issued = pdf_core::signature::check_file(&signed, None, &[])
        .unwrap()
        .remove(0)
        .certificate
        .unwrap();
    assert!(!issued.self_issued());
    let at = issued.not_before + 3600;
    let made = |name: &str| {
        let new = NewCertificate {
            name: name.into(),
            organization: None,
            email: None,
            years: 1,
        };
        let (identity, _) = SigningIdentity::create(&new, "secret", at).unwrap();
        identity.certificate.clone()
    };
    let mut has = [
        "cy",
        "Bo",
        "3f2a9c10-1b2c-4d5e-8f90-a1b2c3d4e5f6",
        "Device 3F2A9C10-1B2C-4D5E-8F90-A1B2C3D4E5F6",
        "Ann-Marie Smith-Jones-Lee-Fox",
    ]
    .map(made)
    .to_vec();
    has.push(issued.clone());
    let names = |at: i64| -> Vec<String> {
        let found = offered(&Has(has.clone()), at);
        found.iter().map(Certificate::name).collect()
    };
    // Those somebody vouches for come first.
    let expected = [&issued.name(), "Ann-Marie Smith-Jones-Lee-Fox", "Bo", "cy"];
    assert_eq!(names(at), expected);
    assert_eq!(names(at + 100 * 366 * 86_400), Vec::<String>::new());
}

/// A key the system keeps: it is asked once, since each time can ask for a PIN, and where the
/// user says no, or what it gives is wrong, nothing is written.
#[test]
fn a_system_that_does_not_sign_changes_nothing() {
    struct Keeps {
        asked: AtomicUsize,
        answer: fn() -> Result<Vec<u8>, Error>,
    }
    impl KeyStore for Keeps {
        fn list(&self) -> Vec<Certificate> {
            Vec::new()
        }
        fn issuers(&self, _: &Certificate, _: i64) -> Vec<Certificate> {
            Vec::new()
        }
        fn sign(
            &self,
            _: &Certificate,
            _: KeyKind,
            digest: &[u8],
            window: Option<isize>,
        ) -> Result<Vec<u8>, Error> {
            assert_eq!((digest.len(), window), (32, Some(7)));
            self.asked.fetch_add(1, Ordering::Relaxed);
            (self.answer)()
        }
    }
    type Answer = fn() -> Result<Vec<u8>, Error>;
    let answers: [Answer; 3] = [
        || Err(Error::Cancelled),
        || Ok(vec![1; 64]),
        || Ok(vec![1; 10]),
    ];
    for (i, answer) in answers.into_iter().enumerate() {
        let store: &'static Keeps = Box::leak(Box::new(Keeps {
            asked: AtomicUsize::new(0),
            answer,
        }));
        let dir = out(&format!("system-{i}"));
        let source = dir.join("a.pdf");
        sample(&source, SampleSpec::default());
        let before = std::fs::read(&source).unwrap();
        let identity =
            SigningIdentity::of_system(ada().certificate.clone(), store, NOW, Some(7)).unwrap();
        let (session, _) = Session::open(&source, None).unwrap();
        let failed = session
            .sign(Arc::new(identity), request(in_box(0)), source.clone())
            .unwrap_err();
        assert_eq!(matches!(failed, Error::Cancelled), i == 0, "{failed}");
        assert_eq!(store.asked.load(Ordering::Relaxed), 1);
        assert_eq!(std::fs::read(&source).unwrap(), before);
        assert_eq!(names(&dir), ["a.pdf"]);
    }
}

#[test]
fn an_invisible_signature_keeps_a_pdfa_claim_where_it_complies() {
    let level = |part, conformance| Some(PdfA { part, conformance });
    let cases = [
        (level(1, Some('B')), Place::Invisible, true),
        (level(2, Some('U')), Place::Invisible, true),
        (level(3, Some('B')), Place::Invisible, true),
        (level(2, Some('A')), Place::Invisible, false),
        (level(4, None), Place::Invisible, false),
        (level(2, Some('B')), in_box(0), false),
    ];
    for (i, (pdfa, place, kept)) in cases.into_iter().enumerate() {
        let dir = out(&format!("pdfa-{i}"));
        let (source, target) = (dir.join("a.pdf"), dir.join("b.pdf"));
        sample(
            &source,
            SampleSpec {
                pdfa,
                ..SampleSpec::default()
            },
        );
        // Opened for reading only, nothing is signed.
        let options = OpenOptions {
            pdfa_read_only: true,
            ..OpenOptions::default()
        };
        let (reading, _) = Session::open_with(&source, None, options).unwrap();
        assert!(matches!(
            reading.sign(ada(), request(place), target.clone()),
            Err(Error::ReadOnly)
        ));
        let (session, _) = Session::open(&source, None).unwrap();
        let signed = session.sign(ada(), request(place), target.clone()).unwrap();
        assert_eq!(signed.save.pdfa_removed, if kept { None } else { pdfa });
        assert_eq!(signed.save.flags.pdfa, if kept { pdfa } else { None });
        assert_eq!(check(&target, None)[0].document, DocumentState::Unchanged);
        if kept {
            // What the standard asks of a field and of what is appended.
            let doc = PdfDocument::open(target.to_str().unwrap()).unwrap();
            let form = doc
                .catalog()
                .unwrap()
                .get_dict("AcroForm")
                .unwrap()
                .unwrap();
            for key in ["NeedAppearances", "XFA", "DR", "DA"] {
                assert!(form.get_dict(key).unwrap().is_none(), "{key}");
            }
            let widget = form
                .get_dict("Fields")
                .unwrap()
                .unwrap()
                .get_array(0)
                .unwrap()
                .unwrap();
            let entry = |key: &str| widget.get_dict(key).unwrap();
            // Printed; not hidden, invisible or kept off the screen.
            assert_eq!(entry("F").unwrap().as_int().unwrap() & 0b10_0111, 4);
            assert!(entry("A").is_none() && entry("AA").is_none());
            let ap = entry("AP").unwrap();
            assert_eq!(ap.dict_len().unwrap(), 1);
            assert!(ap.get_dict("N").unwrap().unwrap().is_stream().unwrap());
        }
    }
}

fn user_rect(widget: &PdfObject) -> Vec<f64> {
    let rect = widget.get_dict("Rect").unwrap().unwrap();
    (0..4)
        .map(|i| f64::from(rect.get_array(i).unwrap().unwrap().as_float().unwrap()))
        .collect()
}

#[test]
fn a_signature_stands_upright_where_it_was_put_on_every_kind_of_page() {
    for (rotate, crop, unit) in [
        (0, None, None),
        (90, None, None),
        (180, Some(Rect::new(20.0, 30.0, 500.0, 700.0)), None),
        (270, None, Some(2.0)),
    ] {
        let dir = out(&format!("turned-{rotate}"));
        let (source, target) = (dir.join("a.pdf"), dir.join("b.pdf"));
        sample(
            &source,
            SampleSpec {
                rotate,
                crop_box: crop,
                user_unit: unit,
                ..SampleSpec::default()
            },
        );
        sign_file(&source, None, &ada(), &request(in_box(0)), &target).unwrap();
        let s = check(&target, None).remove(0);
        let r = s.rect.unwrap();
        for (found, asked) in [(r.x0, 40.0), (r.y0, 40.0), (r.x1, 240.0), (r.y1, 100.0)] {
            assert!((found - asked).abs() < 0.01, "{rotate}: {r:?}");
        }
        let doc = PdfDocument::open(target.to_str().unwrap()).unwrap();
        let widget = doc
            .catalog()
            .unwrap()
            .get_dict("AcroForm")
            .unwrap()
            .unwrap()
            .get_dict("Fields")
            .unwrap()
            .unwrap()
            .get_array(0)
            .unwrap()
            .unwrap();
        assert_eq!(user_rect(&widget).len(), 4);
        // Drawn on the page as the preview shows it: dark in the box, the same way round.
        let (session, _) = Session::open(&target, None).unwrap();
        let image = session.render_rgba(0, 1.0, None, &[]).unwrap().0;
        let dark = |x0: u32, x1: u32| {
            (45..95)
                .flat_map(|y| (x0..x1).map(move |x| (x, y)))
                .filter(|(x, y)| image.data[((y * image.width + x) * 4) as usize] < 128)
                .count()
        };
        assert!(dark(42, 138) > 20 && dark(142, 238) > 20, "{rotate}");
    }
}

#[test]
fn a_preview_shows_every_look() {
    let ada = ada();
    let dir = out("preview");
    let ink = Some(SignatureInk::Strokes(Strokes {
        width: 64.0,
        height: 24.0,
        pen: 2.0,
        lines: vec![vec![[2.0, 20.0], [30.0, 2.0], [40.0, 22.0], [62.0, 4.0]]],
    }));
    for (i, (w, h, ink, details)) in [
        (200.0, 60.0, None, true),
        (200.0, 60.0, None, false),
        (200.0, 60.0, ink.clone(), true),
        (80.0, 140.0, ink.clone(), true),
        (80.0, 140.0, None, true),
        (30.0, 10.0, None, true),
        (400.0, 200.0, None, true),
    ]
    .into_iter()
    .enumerate()
    {
        let request = Request {
            look: Look { ink, details },
            ..request(Place::Invisible)
        };
        let image = preview(&ada.certificate, &request, w, h, 3.0).unwrap();
        std::fs::write(
            dir.join(format!("{i}.ppm")),
            [
                format!("P6 {} {} 255\n", image.width, image.height).into_bytes(),
                image.data.chunks(4).flat_map(|p| p[..3].to_vec()).collect(),
            ]
            .concat(),
        )
        .unwrap();
        assert!(image.data.chunks(4).any(|p| p[0] < 128), "{i}");
    }
}

/// A time server on this computer, that answers with `answer`; its address.
fn time_server(answer: impl Fn(&str, &[u8]) -> (u16, Vec<u8>) + Send + 'static) -> String {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || servers::serve(&listener, answer));
    address
}

fn clock() -> SigningIdentity {
    SigningIdentity::read(&pfx("time-server"), "secret", NOW).unwrap()
}

#[test]
fn a_time_server_confirms_when_it_was_signed() {
    let dir = out("time-stamp");
    let source = dir.join("a.pdf");
    sample(&source, SampleSpec::default());
    let clock = clock();
    let own = [clock.certificate.clone()];
    // Its clock is ahead of the signer's; it sends on once, as some do.
    let url = time_server(move |path, query| match path {
        "/moved" => (307, b"/stamp".to_vec()),
        _ => servers::time_server(&clock, query, NOW + 90),
    });
    for (name, identity) in [
        ("p256", ada()),
        (
            "p384",
            Arc::new(SigningIdentity::read(&pfx("ec384"), "secret", NOW).unwrap()),
        ),
    ] {
        let target = dir.join(format!("{name}.pdf"));
        let request = Request {
            time_server: Some(format!("{url}/moved")),
            ..request(in_box(0))
        };
        sign_file(&source, None, &identity, &request, &target).unwrap();
        qpdf(&target, None);
        let s = check_file_at(&target, None, &own, &Nobody, NOW)
            .unwrap()
            .remove(0);
        assert_eq!(s.document, DocumentState::Unchanged, "{name}");
        let server = TimeSource::Server(Identity::Trusted);
        assert_eq!(s.time, Some((NOW + 90, server)), "{name}");
    }
}

#[test]
fn a_time_server_that_fails_leaves_everything_as_it_was() {
    let dir = out("time-stamp-fails");
    let source = dir.join("a.pdf");
    sample(&source, SampleSpec::default());
    let before = std::fs::read(&source).unwrap();
    let kept = Arc::new(Mutex::new(None));
    let ada = ada();
    let person = ada.clone();
    let clock = clock();
    let url = time_server(move |path, query| match path {
        // A stamp made for another signature.
        "/replayed" => kept
            .lock()
            .unwrap()
            .get_or_insert_with(|| servers::time_server(&clock, query, NOW))
            .clone(),
        // One by a certificate that isn't a time server's.
        "/person" => servers::time_server(&person, query, NOW),
        "/refuses" => (200, vec![0x30, 5, 0x30, 3, 2, 1, 2]),
        "/page" => (200, b"<html>Log in to the network</html>".to_vec()),
        "/loop" => (302, b"/loop".to_vec()),
        "/large" => (200, vec![0x30; 200_000]),
        _ => (503, Vec::new()),
    });
    let sign = |address: &str| {
        let request = Request {
            time_server: Some(address.into()),
            ..request(Place::Invisible)
        };
        sign_file(&source, None, &ada, &request, &source)
    };
    // The first stamp is good, and kept.
    let first = dir.join("first.pdf");
    let request = Request {
        time_server: Some(format!("{url}/replayed")),
        ..request(Place::Invisible)
    };
    sign_file(&source, None, &ada, &request, &first).unwrap();
    std::fs::remove_file(&first).unwrap();
    for path in [
        "replayed", "person", "refuses", "page", "loop", "large", "busy",
    ] {
        let e = sign(&format!("{url}/{path}")).unwrap_err();
        assert!(matches!(e, Error::TimeServer(_)), "{path}: {e:?}");
    }
    for address in [
        "not an address",
        "ftp://example.test/",
        "http://127.0.0.1:1/",
    ] {
        let e = sign(address).unwrap_err();
        assert!(matches!(e, Error::TimeServer(_)), "{address}: {e:?}");
    }
    assert_eq!(std::fs::read(&source).unwrap(), before);
    assert_eq!(names(&dir), ["a.pdf"]);
}
