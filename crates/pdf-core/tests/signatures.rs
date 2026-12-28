//! Checking digital signatures (section 6.17, ADR 0051) on files signed by another
//! implementation (`signatures/make.py`): good, changed after signing in every way that
//! matters, damaged and forged.

use std::path::{Path, PathBuf};

use pdf_core::signature::trust::{self, Identity, TrustStore};
use pdf_core::signature::x509::Certificate;
use pdf_core::signature::{
    ChangeKind, DocumentState, Fault, Signature, SignatureKind, TimeSource, check_file_at,
    write_revision,
};

/// 1 December 2026: the certificates are valid, but the one made for 200 days.
const NOW: i64 = 1_796_083_200;
/// 1 June 2026, 12:00 UTC: when the time server's stamps say it was.
const STAMPED: i64 = 1_780_315_200;

/// A system that trusts nobody, so that only the list given counts.
struct Nobody;

impl TrustStore for Nobody {
    fn judge(&self, _: &Certificate, _: &[Certificate], _: i64) -> Identity {
        Identity::Unknown
    }
}

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/signatures")
        .join(name)
}

fn certificate(name: &str) -> Certificate {
    Certificate::parse(&std::fs::read(file(name)).unwrap()).unwrap()
}

fn check(name: &str) -> Vec<Signature> {
    let path = file(&format!("{name}.pdf"));
    check_file_at(&path, Some("open"), &[certificate("ca.der")], &Nobody, NOW).unwrap()
}

fn one(name: &str) -> Signature {
    let mut all = check(name);
    assert_eq!(all.len(), 1, "{name}");
    all.remove(0)
}

/// The changes found, but the dates and producer pyHanko writes anew with every save.
fn kinds(s: &Signature) -> Vec<(ChangeKind, bool)> {
    s.changes
        .iter()
        .filter(|c| c.kind != ChangeKind::Details)
        .map(|c| (c.kind.clone(), c.allowed))
        .collect()
}

#[test]
fn good_signatures_of_every_method() {
    for name in ["plain", "pkcs7", "pss-sha384", "p256", "encrypted", "sha1"] {
        let s = one(name);
        assert_eq!(s.document, DocumentState::Unchanged, "{name}");
        assert_eq!(s.identity, Some(Identity::Trusted), "{name}");
        assert_eq!(s.weak, name == "sha1", "{name}");
        assert_eq!(s.kind, SignatureKind::Approval, "{name}");
        assert!(!s.later, "{name}");
        assert_eq!(s.certificate.unwrap().name(), "Ada Example", "{name}");
    }
}

#[test]
fn what_a_signature_says() {
    let s = one("plain");
    assert_eq!(s.name, "Signature1");
    assert_eq!(s.reason.as_deref(), Some("I agree"));
    assert_eq!(s.location.as_deref(), Some("Lodz"));
    assert_eq!(s.page, Some(0));
    // Page points, from the top: the box is (150, 20) to (280, 60) on a page 200 high.
    let r = s.rect.unwrap();
    assert_eq!((r.x0, r.y0, r.x1, r.y1), (150.0, 140.0, 280.0, 180.0));
    assert!(matches!(s.time, Some((_, TimeSource::Signer))));
    let c = s.certificate.unwrap();
    assert_eq!(c.issuer_name(), "Lectrix Test Issuer");
    assert_eq!(c.organization(), Some("Example"));
    assert_eq!(c.key.describe(), "RSA 2048");

    let s = one("invisible");
    assert_eq!(s.document, DocumentState::Unchanged);
    assert_eq!(s.rect, None);
}

#[test]
fn an_unknown_method_is_not_called_invalid() {
    for name in ["p521", "pss-long-salt"] {
        let s = one(name);
        assert_eq!(s.document, DocumentState::Unchecked(Fault::UnknownMethod));
        assert_eq!(s.identity, None);
    }
    let s = one("p521");
    // Whose certificate it is can still be shown.
    assert_eq!(s.certificate.unwrap().name(), "Ada Example");
}

#[test]
fn who_signed_is_told_apart_from_what() {
    let website = one("website");
    assert_eq!(website.document, DocumentState::Unchanged);
    assert_eq!(website.identity, Some(Identity::NotForSigning));

    let alone = one("self-signed");
    assert_eq!(alone.document, DocumentState::Unchanged);
    assert_eq!(alone.identity, Some(Identity::Unknown));
    // Trusted once the user says so, and no one else with it.
    let own = [certificate("self.der")];
    let judge = |name: &str| {
        let path = file(&format!("{name}.pdf"));
        check_file_at(&path, None, &own, &Nobody, NOW).unwrap()[0].identity
    };
    assert_eq!(judge("self-signed"), Some(Identity::Trusted));
    assert_eq!(judge("plain"), Some(Identity::Unknown));
}

#[test]
fn a_time_server_keeps_an_expired_certificate_good() {
    assert_eq!(one("short").identity, Some(Identity::Expired));
    let s = one("short-stamped");
    assert_eq!(s.identity, Some(Identity::Trusted));
    assert_eq!(
        s.time,
        Some((STAMPED, TimeSource::Server(Identity::Trusted)))
    );
    // A server nobody trusts proves nothing.
    let s = &check_file_at(&file("short-stamped.pdf"), None, &[], &Nobody, NOW).unwrap()[0];
    assert_eq!(
        s.time,
        Some((STAMPED, TimeSource::Server(Identity::Unknown)))
    );
}

#[test]
fn a_document_timestamp_is_a_signature_of_its_own() {
    let all = check("document-stamp");
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].document, DocumentState::ChangedAsAllowed);
    assert_eq!(all[1].kind, SignatureKind::Timestamp);
    assert_eq!(all[1].document, DocumentState::Unchanged);
    assert_eq!(all[1].identity, Some(Identity::Trusted));
    assert_eq!(all[1].time.unwrap().0, STAMPED);
}

#[test]
fn a_second_signature_leaves_the_first_good() {
    let all = check("twice");
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].document, DocumentState::ChangedAsAllowed);
    assert_eq!(kinds(&all[0]), [(ChangeKind::SignatureAdded, true)]);
    assert_eq!(all[0].changes[0].field.as_deref(), Some("Signature2"));
    assert_eq!(all[1].document, DocumentState::Unchanged);
    assert_eq!(all[1].certificate.as_ref().unwrap().name(), "Ben Example");
}

#[test]
fn allowed_changes() {
    let filled = one("filled");
    assert_eq!(filled.document, DocumentState::ChangedAsAllowed);
    assert_eq!(kinds(&filled), [(ChangeKind::FieldFilled, true)]);
    assert_eq!(filled.changes[0].field.as_deref(), Some("Name"));
    assert_eq!(filled.changes[0].page, Some(0));

    let annotated = one("annotated");
    assert_eq!(annotated.document, DocumentState::ChangedAsAllowed);
    assert_eq!(kinds(&annotated), [(ChangeKind::AnnotationAdded, true)]);

    // Objects written again as they were are no change.
    let touched = one("touched");
    assert!(
        touched
            .changes
            .iter()
            .all(|c| c.kind == ChangeKind::Details)
    );
    assert_ne!(touched.document, DocumentState::ChangedAgainst);
}

#[test]
fn changes_no_signature_allows() {
    for (name, kind) in [
        ("page-replaced", ChangeKind::PageContent),
        ("stream-replaced", ChangeKind::PageContent),
        ("font-replaced", ChangeKind::PageContent),
        ("font-p-replaced", ChangeKind::PageContent),
        ("font-parent-replaced", ChangeKind::PageContent),
        ("bookmarked", ChangeKind::Bookmarks),
        ("field-moved", ChangeKind::FieldChanged),
        ("script-added", ChangeKind::Other),
    ] {
        let s = one(name);
        assert_eq!(s.document, DocumentState::ChangedAgainst, "{name}");
        assert!(
            s.changes.iter().any(|c| c.kind == kind && !c.allowed),
            "{name}: {:?}",
            s.changes
        );
    }
    // A signature taken out again shows as one: the first covers a file without it, so
    // nothing is left of it but the field.
    let s = one("unsigned-again");
    assert_eq!(s.document, DocumentState::ChangedAgainst);
}

#[test]
fn a_signed_version_is_for_reading_only_until_it_is_saved_and_keeps_its_signature() {
    use pdf_core::save::SaveKind;
    use pdf_core::session::Session;

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-output/pdf-core/signed-version");
    std::fs::create_dir_all(&dir).unwrap();
    let source = file("filled.pdf");
    let signed = one("filled");
    let version = dir.join("version.pdf");
    pdf_core::signature::write_revision(&source, signed.end, &version).unwrap();

    let (session, info) = Session::open_version(&version, None).unwrap();
    assert!(info.read_only && !info.state.dirty);
    assert_eq!(session.source().unwrap(), (version.clone(), None));
    assert!(matches!(
        session.apply(pdf_core::ops::Operation::SetPageLabels { rules: Vec::new() }),
        Err(pdf_core::Error::ReadOnly)
    ));
    let copy = dir.join("copy.pdf");
    session
        .save(SaveKind::Incremental, Some(copy.clone()))
        .unwrap();
    assert!(!session.info().unwrap().read_only);
    let own = [certificate("ca.der")];
    let saved = check_file_at(&copy, None, &own, &Nobody, NOW)
        .unwrap()
        .remove(0);
    assert_eq!(saved.document, DocumentState::Unchanged);
}

#[test]
fn certification_limits() {
    use DocumentState::{ChangedAgainst, ChangedAsAllowed, Unchanged};
    for (level, filled, annotated) in [
        (1, ChangedAgainst, ChangedAgainst),
        (2, ChangedAsAllowed, ChangedAgainst),
        (3, ChangedAsAllowed, ChangedAsAllowed),
    ] {
        let s = one(&format!("certified-{level}"));
        assert_eq!(s.kind, SignatureKind::Certification);
        assert_eq!(s.limits.permission, Some(level));
        assert_eq!(s.document, Unchanged);
        assert_eq!(
            one(&format!("certified-{level}-filled")).document,
            filled,
            "{level} filled"
        );
        assert_eq!(
            one(&format!("certified-{level}-annotated")).document,
            annotated,
            "{level} annotated"
        );
        // A time stamp that shows nothing is always allowed.
        if level > 1 {
            let signed = check(&format!("certified-{level}-signed"));
            // In a new field that shows, which can cover the page as an annotation can.
            assert_eq!(
                kinds(&signed[0]),
                [(ChangeKind::SignatureAdded, level == 3)]
            );
            assert_eq!(signed[0].document, annotated, "{level} signed");
        }
        assert_eq!(
            check(&format!("certified-{level}-stamped"))[0].document,
            ChangedAsAllowed,
            "{level} stamped"
        );
    }
    assert_eq!(one("locked-filled").document, ChangedAgainst);
    let other = one("locked-other-filled");
    assert_eq!(other.document, ChangedAsAllowed, "{:?}", other.changes);
}

#[test]
fn damaged_and_forged() {
    let state = |name: &str| {
        let s = one(name);
        assert_eq!(s.identity, None, "{name}: nobody is vouched for");
        s.document
    };
    assert_eq!(state("altered"), DocumentState::Invalid(Fault::Altered));
    for name in ["short-range", "wrapped", "no-range"] {
        assert_eq!(
            state(name),
            DocumentState::Invalid(Fault::BadRange),
            "{name}"
        );
    }
}

/// Every byte of the file that is signed counts, and none that is read breaks the reader.
#[test]
fn no_changed_byte_goes_unnoticed() {
    let good = std::fs::read(file("plain.pdf")).unwrap();
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-output/pdf-core/signatures");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("byte.pdf");
    // The signature's own value is not under it, and its padding counts for nothing.
    let from = good.windows(11).position(|w| w == b"/Contents <").unwrap();
    let to = from + good[from..].iter().position(|&b| b == b'>').unwrap();
    for at in (0..good.len())
        .step_by(37)
        .filter(|at| !(from..to).contains(at))
    {
        let mut data = good.clone();
        data[at] ^= 0x01;
        std::fs::write(&path, &data).unwrap();
        // (A file too damaged to open says nothing false.)
        let Ok(all) = check_file_at(&path, None, &[certificate("ca.der")], &Nobody, NOW) else {
            continue;
        };
        for s in all {
            let good =
                s.document == DocumentState::Unchanged && s.identity == Some(Identity::Trusted);
            assert!(!good, "byte {at} changed unnoticed");
        }
    }
}

#[test]
fn the_signed_version_is_written_out() {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-output/pdf-core/signatures");
    std::fs::create_dir_all(&dir).unwrap();
    let s = one("page-replaced");
    let target = dir.join("signed-version.pdf");
    write_revision(&file("page-replaced.pdf"), s.end, &target).unwrap();
    assert_eq!(
        std::fs::read(&target).unwrap(),
        std::fs::read(file("page-replaced.pdf")).unwrap()[..s.end as usize]
    );
    let again = check_file_at(&target, None, &[], &Nobody, NOW).unwrap();
    assert_eq!(again[0].document, DocumentState::Unchanged);
}

/// The system's own store knows none of the test certificates, and says so.
#[test]
fn the_system_trusts_no_test_certificate() {
    let system = pdf_core::platform::trust_store();
    let path = file("plain.pdf");
    let s = &check_file_at(&path, None, &[], system, NOW).unwrap()[0];
    assert_eq!(s.document, DocumentState::Unchanged);
    assert_eq!(s.identity, Some(Identity::Unknown));
}

#[test]
fn chains_need_their_issuers() {
    let s = one("plain");
    let leaf = s.certificate.unwrap();
    let ca = certificate("ca.der");
    // Without the certificate between them there is no way to the root.
    assert_eq!(
        trust::reach(&leaf, &[], NOW, std::slice::from_ref(&ca)).identity,
        Identity::Unknown
    );
    // A certificate that may not issue others is no issuer.
    assert!(!ca.issued_by(&leaf, 0));
    assert!(ca.issued_by(&ca, 0));
}
