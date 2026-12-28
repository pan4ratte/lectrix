//! Windows: the certificates the user can sign with (section 6.17, ADR 0053), from their
//! personal store, where the certificates of smart cards and tokens register too. The
//! private key stays with Windows, or on the card: Windows is given a hash and gives back
//! its signature, asking for a PIN or permission itself where the key wants one.

use windows::Win32::Foundation::{
    ERROR_CANCELLED, HWND, NTE_USER_CANCELLED, SCARD_E_CANCELLED, SCARD_W_CANCELLED_BY_USER,
};
use windows::Win32::Security::Cryptography::{
    ALG_ID, BCRYPT_PKCS1_PADDING_INFO, CALG_SHA_256, CALG_SHA_384, CERT_CONTEXT,
    CERT_KEY_PROV_INFO_PROP_ID, CERT_KEY_SPEC, CERT_NCRYPT_KEY_SPEC, CERT_OPEN_STORE_FLAGS,
    CERT_STORE_OPEN_EXISTING_FLAG, CERT_STORE_PROV_SYSTEM_W, CERT_STORE_READONLY_FLAG,
    CERT_SYSTEM_STORE_CURRENT_USER, CRYPT_ACQUIRE_ALLOW_NCRYPT_KEY_FLAG, CRYPT_ACQUIRE_FLAGS,
    CRYPT_ACQUIRE_PREFER_NCRYPT_KEY_FLAG, CRYPT_ACQUIRE_WINDOW_HANDLE_FLAG,
    CertDuplicateCertificateContext, CertEnumCertificatesInStore,
    CertGetCertificateContextProperty, CertOpenStore, CryptAcquireCertificatePrivateKey,
    CryptCreateHash, CryptDestroyHash, CryptReleaseContext, CryptSetHashParam, CryptSignHashW,
    HCRYPTPROV_OR_NCRYPT_KEY_HANDLE, HP_HASHVAL, NCRYPT_FLAGS, NCRYPT_HANDLE, NCRYPT_KEY_HANDLE,
    NCRYPT_PAD_PKCS1_FLAG, NCryptFreeObject, NCryptSignHash,
};
use windows::core::{BOOL, HRESULT, PCWSTR, w};

use super::KeyStore;
use super::windows_trust::{Context, Store, issuers};
use crate::error::{Error, Result};
use crate::signature::identity::Problem;
use crate::signature::x509::Certificate;
use crate::signature::{Hash, KeyKind};

pub struct WindowsKeys;

/// The user's personal certificates.
fn personal() -> windows::core::Result<Store> {
    let flags = CERT_SYSTEM_STORE_CURRENT_USER
        | CERT_STORE_READONLY_FLAG.0
        | CERT_STORE_OPEN_EXISTING_FLAG.0;
    let name = w!("MY");
    // SAFETY: the parameter of a system store is its name, a string that ends in a zero.
    let store = unsafe {
        CertOpenStore(
            CERT_STORE_PROV_SYSTEM_W,
            Default::default(),
            None,
            CERT_OPEN_STORE_FLAGS(flags),
            Some(name.as_ptr().cast()),
        )
    }?;
    Ok(Store(store))
}

/// Gives `each` the certificates of `store` that have a private key, until it says to stop
/// by returning false. The key itself is not touched: that could ask for a card or a PIN.
fn with_keys(store: &Store, mut each: impl FnMut(Certificate, Context) -> bool) {
    let mut at: *mut CERT_CONTEXT = std::ptr::null_mut();
    loop {
        let previous = (!at.is_null()).then_some(at.cast_const());
        // SAFETY: the store is open; the call frees the context given and returns the next,
        // null after the last.
        at = unsafe { CertEnumCertificatesInStore(store.0, previous) };
        if at.is_null() {
            return;
        }
        let mut size = 0;
        // SAFETY: `at` is a live context; only the property's size is asked for.
        let has_key = unsafe {
            CertGetCertificateContextProperty(at, CERT_KEY_PROV_INFO_PROP_ID, None, &mut size)
        }
        .is_ok();
        if !has_key {
            continue;
        }
        // SAFETY: a context holds this many bytes for as long as it lives.
        let der = unsafe {
            std::slice::from_raw_parts((*at).pbCertEncoded, (*at).cbCertEncoded as usize)
        };
        let Some(certificate) = Certificate::parse(der) else {
            continue;
        };
        // SAFETY: counts one more owner of the context, which `Context` gives up.
        let own = Context(unsafe { CertDuplicateCertificateContext(Some(at)) });
        if !each(certificate, own) {
            // SAFETY: the context the loop would have gone on from, freed once here.
            drop(Context(at));
            return;
        }
    }
}

/// A private key's handle, of either of Windows' two interfaces: CNG, or CryptoAPI, which
/// the drivers of some older tokens still are.
struct Key {
    handle: HCRYPTPROV_OR_NCRYPT_KEY_HANDLE,
    spec: CERT_KEY_SPEC,
    /// Windows says who lets go of it.
    ours: bool,
}

impl Drop for Key {
    fn drop(&mut self) {
        if !self.ours {
            return;
        }
        // SAFETY: the handle is of the interface `spec` says, is ours, and is freed once.
        let _ = unsafe {
            if self.spec == CERT_NCRYPT_KEY_SPEC {
                NCryptFreeObject(NCRYPT_HANDLE(self.handle.0))
            } else {
                CryptReleaseContext(self.handle.0, 0)
            }
        };
    }
}

impl Key {
    fn of(
        context: &Context,
        flags: CRYPT_ACQUIRE_FLAGS,
        window: Option<isize>,
    ) -> windows::core::Result<Key> {
        let mut key = Key {
            handle: HCRYPTPROV_OR_NCRYPT_KEY_HANDLE(0),
            spec: CERT_KEY_SPEC(0),
            ours: false,
        };
        let mut ours = BOOL(0);
        let window = window.map(|w| HWND(w as *mut _));
        let (flags, parameters) = match &window {
            Some(window) => (
                flags | CRYPT_ACQUIRE_WINDOW_HANDLE_FLAG,
                Some(std::ptr::from_ref(window).cast()),
            ),
            None => (flags, None),
        };
        // SAFETY: the context is alive; the parameter is a pointer to a window handle, as
        // the flag says, and the rest point to live locals.
        unsafe {
            CryptAcquireCertificatePrivateKey(
                context.0,
                flags,
                parameters,
                &mut key.handle,
                Some(&mut key.spec),
                Some(&mut ours),
            )
        }?;
        key.ours = ours.as_bool();
        Ok(key)
    }

    fn sign(&self, kind: KeyKind, digest: &[u8]) -> windows::core::Result<Vec<u8>> {
        if self.spec == CERT_NCRYPT_KEY_SPEC {
            self.sign_cng(kind, digest)
        } else {
            self.sign_capi(kind, digest)
        }
    }

    fn sign_cng(&self, kind: KeyKind, digest: &[u8]) -> windows::core::Result<Vec<u8>> {
        let key = NCRYPT_KEY_HANDLE(self.handle.0);
        let padding = BCRYPT_PKCS1_PADDING_INFO {
            pszAlgId: match kind.hash() {
                Hash::Sha384 => w!("SHA384"),
                _ => w!("SHA256"),
            },
        };
        let (padding, flags): (Option<*const _>, NCRYPT_FLAGS) = match kind {
            KeyKind::Rsa { .. } => (
                Some(std::ptr::from_ref(&padding).cast()),
                NCRYPT_PAD_PKCS1_FLAG,
            ),
            _ => (None, NCRYPT_FLAGS(0)),
        };
        // The length is known from the key, so nothing is asked for twice.
        let mut out = vec![0; kind.raw_len()];
        let mut len = 0;
        // SAFETY: the key is alive, `padding` is what the flag says and outlives the call,
        // and the buffer is as long as its slice.
        unsafe { NCryptSignHash(key, padding, digest, Some(&mut out), &mut len, flags) }?;
        out.truncate(len as usize);
        Ok(out)
    }

    fn sign_capi(&self, kind: KeyKind, digest: &[u8]) -> windows::core::Result<Vec<u8>> {
        struct Digest(usize);
        impl Drop for Digest {
            fn drop(&mut self) {
                // SAFETY: made by `CryptCreateHash` below, and freed once.
                let _ = unsafe { CryptDestroyHash(self.0) };
            }
        }
        let method: ALG_ID = match kind.hash() {
            Hash::Sha384 => CALG_SHA_384,
            _ => CALG_SHA_256,
        };
        let mut hash = 0;
        // SAFETY: the provider is alive, and `hash` a live local.
        unsafe { CryptCreateHash(self.handle.0, method, 0, 0, &mut hash) }?;
        let hash = Digest(hash);
        let mut out = vec![0; kind.raw_len()];
        let mut len = out.len() as u32;
        // SAFETY: the digest is as long as its method's, which `KeyStore::sign` checks; the
        // buffer is as long as `len` says.
        unsafe {
            CryptSetHashParam(hash.0, HP_HASHVAL, digest.as_ptr(), 0)?;
            CryptSignHashW(
                hash.0,
                self.spec.0,
                PCWSTR::null(),
                0,
                Some(out.as_mut_ptr()),
                &mut len,
            )?;
        }
        out.truncate(len as usize);
        // CryptoAPI writes numbers from their last byte.
        out.reverse();
        Ok(out)
    }
}

/// What went wrong with a key, in Lectrix's words: the user said no, or it can't be had.
fn failed(e: windows::core::Error) -> Error {
    let cancelled = [
        ERROR_CANCELLED.to_hresult(),
        NTE_USER_CANCELLED,
        SCARD_W_CANCELLED_BY_USER,
        SCARD_E_CANCELLED,
    ];
    if cancelled.contains(&e.code()) {
        return Error::Cancelled;
    }
    let HRESULT(code) = e.code();
    Problem::KeyUnavailable(format!("{code:#010x} {}", e.message())).into()
}

pub(super) fn through_cryptoapi(
    certificate: &Certificate,
    kind: KeyKind,
    digest: &[u8],
) -> Result<Vec<u8>> {
    sign_with(certificate, kind, digest, CRYPT_ACQUIRE_FLAGS(0), None)
}

fn sign_with(
    certificate: &Certificate,
    kind: KeyKind,
    digest: &[u8],
    flags: CRYPT_ACQUIRE_FLAGS,
    window: Option<isize>,
) -> Result<Vec<u8>> {
    if digest.len() != kind.hash().algorithm().output_len() {
        return Err(Error::InvalidArgument("not the hash of this key".into()));
    }
    let store = personal().map_err(failed)?;
    let mut found = None;
    with_keys(&store, |c, context| {
        if c.der == certificate.der {
            found = Some(context);
        }
        found.is_none()
    });
    let context = found.ok_or_else(|| {
        Problem::KeyUnavailable("the certificate is not in the store any more".into())
    })?;
    Key::of(&context, flags, window)
        .and_then(|key| key.sign(kind, digest))
        .map_err(failed)
}

impl KeyStore for WindowsKeys {
    fn list(&self) -> Vec<Certificate> {
        let mut out: Vec<Certificate> = Vec::new();
        // A user without the store has no certificates.
        if let Ok(store) = personal() {
            with_keys(&store, |c, _| {
                if !out.iter().any(|known| known.der == c.der) {
                    out.push(c);
                }
                true
            });
        }
        out
    }

    fn issuers(&self, certificate: &Certificate, at: i64) -> Vec<Certificate> {
        issuers(certificate, at)
    }

    fn sign(
        &self,
        certificate: &Certificate,
        kind: KeyKind,
        digest: &[u8],
        window: Option<isize>,
    ) -> Result<Vec<u8>> {
        let flags = CRYPT_ACQUIRE_ALLOW_NCRYPT_KEY_FLAG | CRYPT_ACQUIRE_PREFER_NCRYPT_KEY_FLAG;
        sign_with(certificate, kind, digest, flags, window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Signing with certificates of the store: `tests/windows_keys.rs`.

    #[test]
    fn saying_no_is_not_a_failure() {
        for code in [0x8010_006e_u32, 0x8009_0036, 0x8007_04c7] {
            let e = windows::core::Error::from_hresult(HRESULT(code as i32));
            assert!(matches!(failed(e), Error::Cancelled), "{code:x}");
        }
    }
}
