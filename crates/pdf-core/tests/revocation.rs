//! Looking up whether certificates were withdrawn (section 6.17, ADR 0054), with answers
//! made by another implementation (`signatures/make_revocation.py`). Nothing here goes
//! online.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use pdf_core::signature::revocation::{Off, Online, Revocations};
use pdf_core::signature::trust::{Identity, TrustStore};
use pdf_core::signature::web::{NoAnswer, Request, Web};
use pdf_core::signature::x509::Certificate;
use pdf_core::signature::{DocumentState, Judge, Lookup, Signature, TimeSource, check_file_by};

/// 1 December 2026, when the answers were given.
const NOW: i64 = 1_796_083_200;
const DAY: i64 = 86_400;
/// 1 May and 1 July 2026; the time server's stamps are of 1 June.
const BEFORE: i64 = 1_777_593_600;
const AFTER: i64 = 1_782_864_000;

const OCSP: &str = "http://ocsp.example.test/";
const CLOCK: &str = "http://clock.example.test/";
const CRL: &str = "http://crl.example.test/issuer.crl";
const ROOT_CRL: &str = "http://crl.example.test/root.crl";

fn file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/signatures/revocation")
        .join(name)
}

fn certificate(name: &str) -> Certificate {
    Certificate::parse(&std::fs::read(file(name)).unwrap()).unwrap()
}

/// A system that trusts nobody, so that only the list given counts.
struct Nobody;

impl TrustStore for Nobody {
    fn judge(&self, _: &Certificate, _: &[Certificate], _: i64) -> Identity {
        Identity::Unknown
    }
}

/// The servers there are, each with the file it answers with, and what was asked.
#[derive(Clone, Default)]
struct Servers {
    answers: Arc<Mutex<HashMap<String, String>>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Servers {
    fn new(answers: &[(&str, &str)]) -> Servers {
        let servers = Servers::default();
        servers.set(answers);
        servers
    }

    fn set(&self, answers: &[(&str, &str)]) {
        *self.answers.lock().unwrap() = answers
            .iter()
            .map(|(url, name)| ((*url).to_owned(), (*name).to_owned()))
            .collect();
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

impl Web for Servers {
    fn fetch(&self, request: &Request<'_>) -> Result<Vec<u8>, NoAnswer> {
        self.asked.lock().unwrap().push(request.url.to_owned());
        let ocsp = request.body.is_some();
        assert_eq!(ocsp, !request.url.ends_with(".crl"), "{}", request.url);
        match self.answers.lock().unwrap().get(request.url) {
            Some(name) => Ok(std::fs::read(file(name)).unwrap()),
            None => Err(NoAnswer("offline".into())),
        }
    }
}

fn check(name: &str, revocations: &dyn Revocations, now: i64) -> Signature {
    let own = [certificate("root.der")];
    let by = Judge {
        own: &own,
        system: &Nobody,
        revocations,
        now,
    };
    let mut all = check_file_by(&file(name), None, by).unwrap();
    assert_eq!(all.len(), 1);
    let s = all.remove(0);
    assert_eq!(s.document, DocumentState::Unchanged);
    s
}

/// What is known of the signer of `name` once these servers answered.
fn asked(name: &str, answers: &[(&str, &str)]) -> Signature {
    let online = Online::new(Servers::new(answers));
    let s = check(name, &online.asking(), NOW);
    assert!(!s.pending);
    s
}

const TRUSTED: Option<Identity> = Some(Identity::Trusted);
const REVOKED: Option<Identity> = Some(Identity::Revoked);
const ROOT_GOOD: (&str, &str) = (ROOT_CRL, "root.crl");

#[test]
fn an_issuer_says_a_certificate_was_not_withdrawn() {
    for answers in [
        (OCSP, "good.ocsp"),
        (OCSP, "good-sha256.ocsp"),
        (OCSP, "helper.ocsp"),
        // Where the server fails, the list tells.
        (CRL, "good.crl"),
        (CRL, "part.crl"),
        (CRL, "users.crl"),
    ] {
        let s = asked("signed.pdf", &[answers, ROOT_GOOD]);
        assert_eq!(
            (s.identity, s.lookup, s.withdrawn),
            (TRUSTED, Some(Lookup::Good), None),
            "{answers:?}"
        );
    }
}

#[test]
fn an_answer_that_doesnt_count_is_none() {
    for answers in [
        (OCSP, "stranger.ocsp"),
        (OCSP, "other.ocsp"),
        (OCSP, "unknown.ocsp"),
        (OCSP, "old.ocsp"),
        (OCSP, "busy.ocsp"),
        // An answer of the wrong kind.
        (OCSP, "good.crl"),
        (CRL, "other-part.crl"),
        (CRL, "authorities.crl"),
        (CRL, "indirect.crl"),
        (CRL, "stranger.crl"),
        (CRL, "old.crl"),
        (CRL, "changes.crl"),
        (CRL, "root.crl"),
    ] {
        let s = asked("signed.pdf", &[answers, ROOT_GOOD]);
        assert_eq!(
            (s.identity, s.lookup),
            (TRUSTED, Some(Lookup::NoAnswer)),
            "{answers:?}"
        );
    }
    // Nor is one that was changed on its way.
    let bytes = std::fs::read(file("good.ocsp")).unwrap();
    struct Changed(Vec<u8>);
    impl Web for Changed {
        fn fetch(&self, _: &Request<'_>) -> Result<Vec<u8>, NoAnswer> {
            Ok(self.0.clone())
        }
    }
    for at in (0..bytes.len()).step_by(37) {
        let mut changed = bytes.clone();
        changed[at] ^= 1;
        let online = Online::new(Changed(changed));
        let s = check("signed.pdf", &online.asking(), NOW);
        assert_eq!(s.lookup, Some(Lookup::NoAnswer), "byte {at}");
    }
}

#[test]
fn a_withdrawn_certificate_is_revoked() {
    for (answers, when) in [
        ((OCSP, "withdrawn-before.ocsp"), BEFORE),
        // Without a time server's word, when it was signed isn't known.
        ((OCSP, "withdrawn-after.ocsp"), AFTER),
        ((CRL, "withdrawn.crl"), BEFORE),
    ] {
        let s = asked("signed.pdf", &[answers, ROOT_GOOD]);
        assert_eq!(
            (s.identity, s.withdrawn),
            (REVOKED, Some(when)),
            "{answers:?}"
        );
    }
    // So is one whose issuer was withdrawn; the date is not its own.
    let s = asked(
        "signed.pdf",
        &[(OCSP, "good.ocsp"), (ROOT_CRL, "root-withdrawn.crl")],
    );
    assert_eq!((s.identity, s.withdrawn), (REVOKED, None));
}

#[test]
fn a_time_stamp_tells_what_came_first() {
    let clock = (CLOCK, "clock-good.ocsp");
    let s = asked(
        "stamped.pdf",
        &[(OCSP, "withdrawn-after.ocsp"), ROOT_GOOD, clock],
    );
    assert_eq!(
        (s.identity, s.lookup, s.withdrawn),
        (TRUSTED, Some(Lookup::Good), Some(AFTER))
    );
    let s = asked(
        "stamped.pdf",
        &[(OCSP, "withdrawn-before.ocsp"), ROOT_GOOD, clock],
    );
    assert_eq!((s.identity, s.withdrawn), (REVOKED, Some(BEFORE)));

    // The stamp of a server whose certificate was withdrawn says nothing.
    let s = asked(
        "stamped.pdf",
        &[
            (OCSP, "withdrawn-after.ocsp"),
            ROOT_GOOD,
            (CLOCK, "clock-withdrawn.ocsp"),
        ],
    );
    assert_eq!(s.identity, REVOKED);
    let server = s.time.map(|(_, source)| source);
    assert_eq!(server, Some(TimeSource::Server(Identity::Revoked)));

    // One nobody answers for still counts.
    let s = asked("stamped.pdf", &[(OCSP, "good.ocsp"), ROOT_GOOD]);
    assert_eq!((s.identity, s.lookup), (TRUSTED, Some(Lookup::Good)));
}

#[test]
fn issuers_say_little_of_expired_certificates() {
    let clock = (CLOCK, "clock-good.ocsp");
    // "Good" today, of a certificate that expired in July: nothing is known by it.
    let s = asked(
        "short-stamped.pdf",
        &[(OCSP, "short.ocsp"), ROOT_GOOD, clock],
    );
    assert_eq!((s.identity, s.lookup), (TRUSTED, Some(Lookup::TooLate)));
    let s = asked("short-stamped.pdf", &[(CRL, "good.crl"), ROOT_GOOD, clock]);
    assert_eq!(s.lookup, Some(Lookup::TooLate));
    // A list that says it keeps them.
    let s = asked(
        "short-stamped.pdf",
        &[(CRL, "short-covered.crl"), ROOT_GOOD, clock],
    );
    assert_eq!(s.lookup, Some(Lookup::Good));
    let s = asked("short-stamped.pdf", &[]);
    assert_eq!(s.lookup, Some(Lookup::NoAnswer));
}

#[test]
fn answers_are_kept_and_nobody_is_asked_twice() {
    let servers = Servers::new(&[(OCSP, "good.ocsp"), ROOT_GOOD]);
    let online = Online::new(servers.clone());
    let known = check("signed.pdf", &online.known(), NOW);
    assert_eq!((known.identity, known.lookup), (TRUSTED, None));
    assert!(known.pending);
    assert!(servers.asked().is_empty());

    let s = check("signed.pdf", &online.asking(), NOW);
    assert_eq!(s.lookup, Some(Lookup::Good));
    assert_eq!(servers.asked(), [OCSP, ROOT_CRL]);
    // From now on it is known, until the answers are out of date.
    let again = check("signed.pdf", &online.known(), NOW);
    assert_eq!((again.lookup, again.pending), (Some(Lookup::Good), false));
    check("signed.pdf", &online.asking(), NOW + DAY / 2);
    assert!(servers.asked().is_empty());
    assert!(check("signed.pdf", &online.known(), NOW + 2 * DAY).pending);
    // Nor is an answer known before it was given.
    assert!(check("signed.pdf", &online.known(), NOW - 2 * DAY).pending);

    // No answer is not one to keep, though it isn't asked for again by itself at once.
    let servers = Servers::default();
    let online = Online::new(servers.clone());
    check("signed.pdf", &online.asking(), NOW);
    assert_eq!(servers.asked(), [OCSP, CRL, ROOT_CRL]);
    let known = check("signed.pdf", &online.known(), NOW);
    assert_eq!(
        (known.lookup, known.pending),
        (Some(Lookup::NoAnswer), false)
    );
    assert!(check("signed.pdf", &online.known(), NOW + 120).pending);
    servers.set(&[(OCSP, "good.ocsp"), ROOT_GOOD]);
    let s = check("signed.pdf", &online.asking(), NOW);
    assert_eq!(s.lookup, Some(Lookup::Good));
}

/// A document must not choose whom Lectrix contacts.
#[test]
fn nobody_is_asked_of_a_signer_nothing_confirms() {
    let servers = Servers::new(&[(OCSP, "good.ocsp"), ROOT_GOOD, (CLOCK, "clock-good.ocsp")]);
    let online = Online::new(servers.clone());
    for (name, own, now) in [
        ("signed.pdf", vec![], NOW),
        ("stamped.pdf", vec![], NOW),
        // Trusted, but expired.
        (
            "signed.pdf",
            vec![certificate("root.der")],
            NOW + 9000 * DAY,
        ),
    ] {
        let by = Judge {
            own: &own,
            system: &Nobody,
            revocations: &online.asking(),
            now,
        };
        let s = check_file_by(&file(name), None, by).unwrap().remove(0);
        assert_ne!(s.identity, TRUSTED);
        assert_eq!((s.lookup, s.pending), (None, false));
    }
    assert!(servers.asked().is_empty());

    // Nor of one the user trusts by itself.
    let ada = check("signed.pdf", &Off, NOW).certificate.unwrap();
    let by = Judge {
        own: &[ada],
        system: &Nobody,
        revocations: &online.asking(),
        now: NOW,
    };
    let s = check_file_by(&file("signed.pdf"), None, by)
        .unwrap()
        .remove(0);
    assert_eq!((s.identity, s.lookup), (TRUSTED, None));
    assert!(servers.asked().is_empty());
}

#[test]
fn turned_off_it_says_so() {
    let s = check("signed.pdf", &Off, NOW);
    assert_eq!((s.identity, s.lookup), (TRUSTED, Some(Lookup::Off)));
    assert!(!s.pending);
}

#[test]
fn certificates_say_where_to_ask() {
    let ada = check("signed.pdf", &Off, NOW).certificate.unwrap();
    // (An address of a directory is none Lectrix asks at.)
    assert_eq!(ada.ocsp, [OCSP]);
    assert_eq!(ada.crls, [CRL]);
    assert_eq!(ada.time_server, None);
    let names = certificate("time-server.der").time_server;
    assert_eq!(names.as_deref(), Some("http://time.example.test/"));
    assert_eq!(certificate("time-server-login.der").time_server, None);
}
