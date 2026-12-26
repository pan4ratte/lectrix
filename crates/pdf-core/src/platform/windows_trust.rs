//! Windows: whether the system trusts a certificate, asked of its own chain building
//! (`CertGetCertificateChain`), so what an administrator or Windows Update distrusts is
//! distrusted here too. Nothing is fetched: not issuers, not revocation, not roots.

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Security::Cryptography::{
    CERT_CHAIN_CACHE_ONLY_URL_RETRIEVAL, CERT_CHAIN_CONTEXT, CERT_CHAIN_DISABLE_AIA,
    CERT_CHAIN_DISABLE_AUTH_ROOT_AUTO_UPDATE, CERT_CHAIN_PARA, CERT_CONTEXT, CERT_OPEN_STORE_FLAGS,
    CERT_STORE_ADD_ALWAYS, CERT_STORE_PROV_MEMORY, CERT_TRUST_HAS_WEAK_SIGNATURE,
    CERT_TRUST_IS_EXPLICIT_DISTRUST, CERT_TRUST_IS_NOT_TIME_NESTED, CERT_TRUST_IS_NOT_TIME_VALID,
    CERT_TRUST_IS_REVOKED, CertAddEncodedCertificateToStore, CertCloseStore,
    CertCreateCertificateContext, CertFreeCertificateChain, CertFreeCertificateContext,
    CertGetCertificateChain, CertOpenStore, HCERTSTORE, X509_ASN_ENCODING,
};

use crate::signature::trust::{Identity, TrustStore};
use crate::signature::x509::Certificate;

pub struct WindowsStore;

/// A store in memory with the certificates a file brought.
struct Store(HCERTSTORE);

impl Drop for Store {
    fn drop(&mut self) {
        // SAFETY: the store was opened by `Store::with` and is closed once.
        let _ = unsafe { CertCloseStore(Some(self.0), 0) };
    }
}

impl Store {
    fn with(certificates: &[Certificate]) -> Option<Store> {
        // SAFETY: a memory store takes no parameters.
        let store = unsafe {
            CertOpenStore(
                CERT_STORE_PROV_MEMORY,
                Default::default(),
                None,
                CERT_OPEN_STORE_FLAGS(0),
                None,
            )
        }
        .ok()?;
        let store = Store(store);
        for c in certificates {
            // SAFETY: the store is open; the bytes are copied. One Windows can't read is
            // left out.
            let _ = unsafe {
                CertAddEncodedCertificateToStore(
                    Some(store.0),
                    X509_ASN_ENCODING,
                    &c.der,
                    CERT_STORE_ADD_ALWAYS,
                    None,
                )
            };
        }
        Some(store)
    }
}

/// A certificate as Windows holds it.
struct Context(*mut CERT_CONTEXT);

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: made by `CertCreateCertificateContext`, not null, and freed once.
        let _ = unsafe { CertFreeCertificateContext(Some(self.0)) };
    }
}

impl TrustStore for WindowsStore {
    fn judge(&self, leaf: &Certificate, others: &[Certificate], at: i64) -> Identity {
        let Some(errors) = chain_errors(leaf, others, at) else {
            return Identity::Unknown;
        };
        if errors & (CERT_TRUST_IS_REVOKED | CERT_TRUST_IS_EXPLICIT_DISTRUST) != 0 {
            return Identity::Revoked;
        }
        let time = CERT_TRUST_IS_NOT_TIME_VALID | CERT_TRUST_IS_NOT_TIME_NESTED;
        // A weak signature in a chain Windows still trusts (an old root's) is its call.
        match errors & !(time | CERT_TRUST_HAS_WEAK_SIGNATURE) {
            0 if errors & CERT_TRUST_IS_NOT_TIME_VALID != 0 => Identity::Expired,
            0 => Identity::Trusted,
            _ => Identity::Unknown,
        }
    }
}

/// The errors Windows finds in the best chain it can build, `None` if it can build none.
fn chain_errors(leaf: &Certificate, others: &[Certificate], at: i64) -> Option<u32> {
    let store = Store::with(others)?;
    // SAFETY: the bytes are copied; a null return (bytes Windows can't read) is checked.
    let context = unsafe { CertCreateCertificateContext(X509_ASN_ENCODING, &leaf.der) };
    if context.is_null() {
        return None;
    }
    let context = Context(context);
    let time = filetime(at);
    let para = CERT_CHAIN_PARA {
        cbSize: size_of::<CERT_CHAIN_PARA>() as u32,
        ..Default::default()
    };
    let mut chain: *mut CERT_CHAIN_CONTEXT = std::ptr::null_mut();
    // SAFETY: every pointer is to a live local or to a context or store alive to the end
    // of this function; `chain` is freed below.
    unsafe {
        CertGetCertificateChain(
            None,
            context.0,
            Some(&time),
            Some(store.0),
            &para,
            CERT_CHAIN_CACHE_ONLY_URL_RETRIEVAL
                | CERT_CHAIN_DISABLE_AIA
                | CERT_CHAIN_DISABLE_AUTH_ROOT_AUTO_UPDATE,
            None,
            &mut chain,
        )
    }
    .ok()?;
    if chain.is_null() {
        return None;
    }
    // SAFETY: the call succeeded, so `chain` points to a chain context, freed once here.
    unsafe {
        let errors = (*chain).TrustStatus.dwErrorStatus;
        CertFreeCertificateChain(chain);
        Some(errors)
    }
}

/// Seconds since the Unix epoch as Windows counts time: 100 ns since 1601.
fn filetime(at: i64) -> FILETIME {
    let ticks = u64::try_from(at.saturating_add(11_644_473_600))
        .unwrap_or(0)
        .saturating_mul(10_000_000);
    FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    }
}
