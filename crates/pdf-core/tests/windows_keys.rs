//! Signing with the certificates Windows keeps (section 6.17, ADR 0053), with some made for
//! this in the user's store and removed with their keys at the end. A test of its own, since
//! PowerShell, which makes them, would hold on to files other tests have open meanwhile.

#![cfg(windows)]

use std::process::Command;

use pdf_core::error::Error;
use pdf_core::platform;
use pdf_core::save::{SaveKind, save_atomic};
use pdf_core::signature::identity::{Problem, SigningIdentity, offered};
use pdf_core::signature::write::{Look, Place, Request, sign_file};
use pdf_core::signature::x509::Certificate;
use pdf_core::signature::{DocumentState, Hash, KeyKind, check_file};
use pdf_core::testgen::{SampleSpec, sample_document};

/// Nobody's certificates but this test's are named so.
const SUBJECT: &str = "Lectrix test of signing";

fn powershell(script: &str) {
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        // PowerShell 7's modules, if a run comes from there, don't load in this one.
        .env_remove("PSModulePath")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Certificates in the user's store for as long as this lives, with their keys.
struct Made;

impl Made {
    fn new() -> Made {
        Made::remove();
        let made = Made;
        let common = "-CertStoreLocation Cert:\\CurrentUser\\My -NotAfter (Get-Date).AddDays(1) \
                      -KeyExportPolicy NonExportable";
        let documents = "-Type Custom -KeyUsage DigitalSignature \
                         -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.36'";
        let website = "-Type Custom -KeyUsage DigitalSignature \
                       -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.1'";
        let old = "-Provider 'Microsoft Enhanced RSA and AES Cryptographic Provider' \
                   -KeySpec Signature";
        powershell(&format!(
            "$ErrorActionPreference = 'Stop'
            New-SelfSignedCertificate -Subject 'CN={SUBJECT} RSA' {common} {documents} | Out-Null
            New-SelfSignedCertificate -Subject 'CN={SUBJECT} old' {common} {documents} {old} | Out-Null
            New-SelfSignedCertificate -Subject 'CN={SUBJECT} P-256' {common} {documents} -KeyAlgorithm ECDSA_nistP256 | Out-Null
            New-SelfSignedCertificate -Subject 'CN={SUBJECT} P-384' {common} {documents} -KeyAlgorithm ECDSA_nistP384 | Out-Null
            New-SelfSignedCertificate -Subject 'CN={SUBJECT} website' {common} {website} | Out-Null"
        ));
        made
    }

    fn remove() {
        powershell(&format!(
            "$ErrorActionPreference = 'Stop'; Get-ChildItem Cert:\\CurrentUser\\My | Where-Object {{ $_.Subject -like 'CN={SUBJECT}*' }} | ForEach-Object {{ Remove-Item -LiteralPath $_.PSPath -DeleteKey }}"
        ));
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        Made::remove();
    }
}

#[test]
fn windows_signs_with_the_certificates_it_keeps() {
    let now = pdf_core::annot::meta::now();
    let store = platform::key_store();
    let made = Made::new();
    let mine: Vec<Certificate> = offered(store, now)
        .into_iter()
        .filter(|c| c.name().starts_with(SUBJECT))
        .collect();
    let names: Vec<String> = mine.iter().map(|c| c.name()).collect();
    // Not the website's.
    assert_eq!(
        names,
        ["old", "P-256", "P-384", "RSA"].map(|n| format!("{SUBJECT} {n}"))
    );

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-output/pdf-core/windows-keys");
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("a.pdf");
    let doc = sample_document(&SampleSpec::default()).unwrap();
    save_atomic(&doc, SaveKind::Full, None, &source).unwrap();
    let request = Request {
        place: Place::Invisible,
        reason: None,
        location: None,
        look: Look {
            ink: None,
            details: false,
        },
        at: now,
        offset: 0,
        certify: None,
        anyway: false,
        time_server: None,
    };
    for certificate in &mine {
        let name = certificate.name();
        let identity = SigningIdentity::of_system(certificate.clone(), store, now, None).unwrap();
        let target = dir.join(format!("{name}.pdf"));
        sign_file(&source, None, &identity, &request, &target).unwrap();
        let found = check_file(&target, None, &[]).unwrap();
        assert_eq!(found[0].document, DocumentState::Unchanged, "{name}");
        assert_eq!(found[0].certificate.as_ref(), Some(certificate));
    }

    // Through CryptoAPI, as an older token's driver signs: the same signature.
    let old = &mine[0];
    let kind = KeyKind::of(&old.key).unwrap();
    let digest = Hash::Sha256.of(b"signed");
    let through = platform::sign_through_cryptoapi(old, kind, &digest).unwrap();
    assert_eq!(through, store.sign(old, kind, &digest, None).unwrap());

    drop(made);
    let gone = store.sign(old, kind, &digest, None).unwrap_err();
    assert!(matches!(
        gone,
        Error::SigningCertificate(Problem::KeyUnavailable(_))
    ));
    assert!(!store.list().iter().any(|c| c.name().starts_with(SUBJECT)));
}
