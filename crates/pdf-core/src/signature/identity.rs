//! Who signs: a private key with its certificate, from a certificate file, made here (section
//! 6.17, ADR 0052) or kept by the system (ADR 0053), and the signature container (CMS) it
//! makes.

use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{self as sig, EcdsaKeyPair, KeyPair, RsaKeyPair};
use zeroize::Zeroizing;

use super::asn1::{self, Tlv};
use super::cms::{self, Signed};
use super::crypto::{Algorithm, Hash, KeyKind, oid};
use super::der;
use super::pkcs12;
use super::timestamp;
use super::x509::{self, Certificate};
use crate::error::{Error, Result};
use crate::platform::KeyStore;

/// Why a certificate can't be signed with.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    #[error("the file is not a certificate file")]
    NotCertificateFile,
    #[error("the password does not open the certificate file")]
    WrongPassword,
    /// A certificate alone can check signatures, not make them.
    #[error("the file has no certificate with its private key")]
    NoKey,
    /// The kind of key, such as "RSA 1024".
    #[error("Lectrix can't sign with a key of this kind: {0}")]
    UnsupportedKey(String),
    #[error("the certificate file is protected in a way Lectrix does not know")]
    UnsupportedProtection,
    #[error("the certificate is not valid now")]
    NotValidNow,
    /// The system can't use the key now: its card is not there, or its certificate is gone.
    /// The detail is for the log.
    #[error("the system can't use the certificate's private key: {0}")]
    KeyUnavailable(String),
}

impl From<Problem> for Error {
    fn from(problem: Problem) -> Error {
        Error::SigningCertificate(problem)
    }
}

enum Key {
    Rsa(Box<RsaKeyPair>),
    P256(EcdsaKeyPair),
    P384(EcdsaKeyPair),
    /// Kept by the system, which may ask the user before it signs, over this window.
    System(&'static dyn KeyStore, Option<isize>),
}

/// The certificates of `store` to offer: those valid at `now`, meant for signing documents,
/// with a key Lectrix can sign with, and a person's or an organization's.
pub fn offered(store: &dyn KeyStore, now: i64) -> Vec<Certificate> {
    let mut out = store.list();
    out.retain(|c| {
        c.valid_at(now)
            && c.may_sign_documents()
            && KeyKind::of(&c.key).is_some()
            && !names_a_machine(&c.name())
    });
    // Those somebody vouches for first.
    out.sort_by_key(|c| (c.self_issued(), c.name().to_lowercase()));
    out
}

/// Whether a name ends in a GUID: Windows and apps give themselves such certificates, to
/// know a computer or an account by.
fn names_a_machine(name: &str) -> bool {
    let groups: Vec<&str> = name.rsplitn(5, '-').collect();
    let hex =
        |text: &str, len: usize| text.len() == len && text.bytes().all(|b| b.is_ascii_hexdigit());
    let [e, d, c, b, a] = groups[..] else {
        return false;
    };
    let first = a.len().checked_sub(8).and_then(|start| a.get(start..));
    hex(e, 12) && hex(d, 4) && hex(c, 4) && hex(b, 4) && first.is_some_and(|a| hex(a, 8))
}

/// A certificate with its private key.
pub struct SigningIdentity {
    key: Key,
    kind: KeyKind,
    pub certificate: Certificate,
    /// The certificates between it and the one at the top, as far as they are known.
    chain: Vec<Certificate>,
}

impl std::fmt::Debug for SigningIdentity {
    /// Never the key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SigningIdentity")
            .field("certificate", &self.certificate.name())
            .finish_non_exhaustive()
    }
}

/// What a self-signed certificate says of its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCertificate {
    pub name: String,
    pub organization: Option<String>,
    pub email: Option<String>,
    /// From now, in years of 365.25 days.
    pub years: u32,
}

impl SigningIdentity {
    /// A certificate whose key `store` keeps. If the user has to be asked, it is over
    /// `window` (a raw window handle).
    pub fn of_system(
        certificate: Certificate,
        store: &'static dyn KeyStore,
        now: i64,
        window: Option<isize>,
    ) -> Result<SigningIdentity> {
        let kind = KeyKind::of(&certificate.key)
            .ok_or_else(|| Problem::UnsupportedKey(certificate.key.describe()))?;
        Ok(SigningIdentity {
            key: Key::System(store, window),
            kind,
            chain: store.issuers(&certificate, now),
            certificate,
        })
    }

    /// Reads a certificate file (PFX or P12). Of several certificates with keys, the first
    /// that may sign documents and is valid at `now` is taken.
    pub fn read(data: &[u8], password: &str, now: i64) -> Result<SigningIdentity> {
        let contents = pkcs12::read(data, password)?;
        let mut best: Option<SigningIdentity> = None;
        let mut problem = Problem::NoKey;
        for key in &contents.keys {
            for certificate in &contents.certificates {
                let key = match Key::of(key, certificate) {
                    Ok(Some(key)) => key,
                    Ok(None) => continue,
                    Err(e) => {
                        problem = e;
                        continue;
                    }
                };
                let Some(kind) = KeyKind::of(&certificate.key) else {
                    problem = Problem::UnsupportedKey(certificate.key.describe());
                    continue;
                };
                let good = certificate.may_sign_documents() && certificate.valid_at(now);
                if good || best.is_none() {
                    best = Some(SigningIdentity {
                        key,
                        kind,
                        chain: chain_of(certificate, &contents.certificates),
                        certificate: certificate.clone(),
                    });
                }
                if good {
                    break;
                }
            }
        }
        best.ok_or(problem.into())
    }

    /// Makes a certificate its owner vouches for, with a new key (ECDSA on P-256), valid
    /// from `now`; returns it as a certificate file protected by `password`.
    pub fn create(
        new: &NewCertificate,
        password: &str,
        now: i64,
    ) -> Result<(SigningIdentity, Vec<u8>)> {
        let failed = |_| Error::InvalidArgument("the key could not be made".into());
        let name = x509::plain(&new.name);
        if name.is_empty() || password.is_empty() || !(1..=30).contains(&new.years) {
            return Err(Error::InvalidArgument(
                "a certificate needs a name, a password and 1 to 30 years".into(),
            ));
        }
        let random = SystemRandom::new();
        let method = &sig::ECDSA_P256_SHA256_ASN1_SIGNING;
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(method, &random).map_err(failed)?;
        let pair = EcdsaKeyPair::from_pkcs8(method, pkcs8.as_ref(), &random)
            .map_err(|_| Error::InvalidArgument("the key could not be read".into()))?;
        let optional =
            |value: &Option<String>| value.as_deref().map(x509::plain).filter(|v| !v.is_empty());
        let mut serial = [0; 16];
        random.fill(&mut serial).map_err(failed)?;
        // Not negative, and never zero.
        serial[0] = serial[0] & 0x7f | 0x40;
        let subject = x509::Subject {
            name,
            organization: optional(&new.organization),
            email: optional(&new.email),
        };
        let signed = x509::self_signed(
            &subject,
            pair.public_key().as_ref(),
            &serial,
            // Clocks are not all alike: from an hour ago.
            now - 3600,
            now + i64::from(new.years) * 31_557_600,
        );
        let signature = pair.sign(&random, &signed).map_err(failed)?;
        let certificate = Certificate::parse(&x509::with_signature(&signed, signature.as_ref()))
            .ok_or_else(|| Error::InvalidArgument("the certificate is malformed".into()))?;
        let file = pkcs12::write(pkcs8.as_ref(), &certificate, password)
            .ok_or_else(|| Error::InvalidArgument("the file could not be made".into()))?;
        Ok((
            SigningIdentity {
                key: Key::P256(pair),
                kind: KeyKind::P256,
                certificate,
                chain: Vec::new(),
            },
            file,
        ))
    }

    /// The hash that goes with the key.
    pub(super) fn hash(&self) -> Hash {
        self.kind.hash()
    }

    fn sign(&self, message: &[u8]) -> Result<Vec<u8>> {
        let failed = |_| Error::InvalidArgument("the key could not sign".into());
        let random = SystemRandom::new();
        match &self.key {
            Key::Rsa(key) => {
                let mut out = vec![0; key.public().modulus_len()];
                key.sign(&sig::RSA_PKCS1_SHA256, &random, message, &mut out)
                    .map_err(failed)?;
                Ok(out)
            }
            Key::P256(key) | Key::P384(key) => Ok(key
                .sign(&random, message)
                .map_err(failed)?
                .as_ref()
                .to_vec()),
            Key::System(store, window) => {
                let digest = self.hash().of(message);
                let raw = store.sign(&self.certificate, self.kind, &digest, *window)?;
                if raw.len() != self.kind.raw_len() {
                    return Err(Problem::KeyUnavailable(format!(
                        "a signature of {} bytes",
                        raw.len()
                    ))
                    .into());
                }
                Ok(match self.kind {
                    KeyKind::Rsa { .. } => raw,
                    _ => {
                        let (r, s) = raw.split_at(raw.len() / 2);
                        der::sequence(&[&der::unsigned(r), &der::unsigned(s)])
                    }
                })
            }
        }
    }

    /// The signature of a content whose hash (by [`Self::hash`]) is `digest`: a CMS
    /// container as PAdES asks for it (ETSI EN 319 142-1, level B-B): the certificate named
    /// in what is signed, and no signing time, which the signature's `/M` gives. With the
    /// address of a time server, its stamp over the signature too (level B-T).
    pub(super) fn container(&self, digest: &[u8], time_server: Option<&str>) -> Result<Vec<u8>> {
        let attributes = self.attributes(Signed::Document, digest);
        let signature = self.sign(&der::set_of(asn1::SET, attributes.clone()))?;
        let stamp = time_server
            .map(|url| timestamp::ask(url, &signature))
            .transpose()?;
        Ok(self.wrap(Signed::Document, attributes, &signature, stamp.as_deref()))
    }

    /// The most bytes [`Self::container`] takes. Nothing is signed to know it: a key can
    /// ask for a PIN each time.
    pub(super) fn container_len(&self, stamped: bool) -> usize {
        let digest = vec![0; self.hash().algorithm().output_len()];
        let stamp = stamped.then(|| vec![0; timestamp::ROOM]);
        self.wrap(
            Signed::Document,
            self.attributes(Signed::Document, &digest),
            &vec![0; self.kind.max_len()],
            stamp.as_deref(),
        )
        .len()
    }

    /// What a time server says (`info`), signed: a time stamp.
    pub(super) fn time_stamp(&self, info: &[u8]) -> Result<Vec<u8>> {
        let signed = Signed::Timestamp(info);
        let attributes = self.attributes(signed, &self.hash().of(info));
        let signature = self.sign(&der::set_of(asn1::SET, attributes.clone()))?;
        Ok(self.wrap(signed, attributes, &signature, None))
    }

    fn attributes(&self, signed: Signed<'_>, digest: &[u8]) -> Vec<Vec<u8>> {
        cms::attributes(signed, digest, &self.certificate.fingerprint())
    }

    fn wrap(
        &self,
        signed: Signed<'_>,
        attributes: Vec<Vec<u8>>,
        signature: &[u8],
        stamp: Option<&[u8]>,
    ) -> Vec<u8> {
        let hash = der::algorithm(self.hash().oid(), &[]);
        let method = match self.kind {
            KeyKind::Rsa { .. } => der::algorithm(&[oid::PKCS1, &[11]].concat(), &der::null()),
            KeyKind::P256 => der::algorithm(&[oid::ECDSA_SHA2, &[2]].concat(), &[]),
            KeyKind::P384 => der::algorithm(&[oid::ECDSA_SHA2, &[3]].concat(), &[]),
        };
        let certificates = std::iter::once(&self.certificate)
            .chain(&self.chain)
            .map(|c| c.der.clone())
            .collect();
        // Not signed: it is over the signature.
        let stamp = stamp.map(|token| der::tlv(asn1::context(1), &cms::timestamp_attribute(token)));
        cms::signed_data(
            signed,
            &hash,
            certificates,
            &der::sequence(&[
                &der::integer(1),
                &der::sequence(&[
                    &self.certificate.issuer,
                    &der::tlv(asn1::INTEGER, &self.certificate.serial),
                ]),
                &hash,
                &der::set_of(asn1::context(0), attributes),
                &method,
                &der::octets(signature),
                stamp.as_deref().unwrap_or_default(),
            ]),
        )
    }
}

impl Key {
    /// The key of `pkcs8`, if it is the one of `certificate` (`None` if it is another's).
    fn of(pkcs8: &[u8], certificate: &Certificate) -> std::result::Result<Option<Key>, Problem> {
        const BAD: Problem = Problem::NotCertificateFile;
        // Read here, since `ring` refuses the attributes Windows adds after the key.
        let mut parts = Tlv::parse(pkcs8)
            .filter(|v| v.tag == asn1::SEQUENCE)
            .ok_or(BAD)?
            .children();
        parts.expect(asn1::INTEGER).ok_or(BAD)?;
        let method = parts
            .expect(asn1::SEQUENCE)
            .and_then(Algorithm::read)
            .ok_or(BAD)?;
        let key = parts.expect(asn1::OCTET_STRING).ok_or(BAD)?.body;
        let public = &certificate.key;
        let unsupported = || Problem::UnsupportedKey(public.describe());
        if method.oid == [oid::PKCS1, &[1]].concat() {
            // The key begins with its public part: a version, the modulus and the exponent.
            let mut own = Tlv::parse(key).ok_or(BAD)?.children();
            own.expect(asn1::INTEGER).ok_or(BAD)?;
            let (n, e) = (own.expect(asn1::INTEGER), own.expect(asn1::INTEGER));
            let (n, e) = (n.ok_or(BAD)?.raw, e.ok_or(BAD)?.raw);
            if der::sequence(&[n, e]) != public.bits {
                return Ok(None);
            }
            return match RsaKeyPair::from_der(key) {
                Ok(pair) => Ok(Some(Key::Rsa(Box::new(pair)))),
                Err(_) => Err(unsupported()),
            };
        }
        if method.oid != oid::EC_KEY {
            return Err(Problem::UnsupportedKey("not RSA or ECDSA".into()));
        }
        if public.algorithm.oid != oid::EC_KEY {
            return Ok(None);
        }
        let curve = Tlv::parse(&method.params).map(|p| p.body);
        let (signing, len) = match curve {
            Some(oid::P256) => (&sig::ECDSA_P256_SHA256_ASN1_SIGNING, 32),
            Some(oid::P384) => (&sig::ECDSA_P384_SHA384_ASN1_SIGNING, 48),
            _ => return Err(unsupported()),
        };
        let mut own = Tlv::parse(key).ok_or(BAD)?.children();
        own.expect(asn1::INTEGER).ok_or(BAD)?;
        let secret = own.expect(asn1::OCTET_STRING).ok_or(BAD)?.body;
        // Some programs leave zeros out at the start of the number, some add one.
        let digits = &secret[secret.len().saturating_sub(len)..];
        let mut number = Zeroizing::new(vec![0; len]);
        number[len - digits.len()..].copy_from_slice(digits);
        // Checks that the two belong together.
        let random = SystemRandom::new();
        let pair =
            EcdsaKeyPair::from_private_key_and_public_key(signing, &number, &public.bits, &random);
        Ok(pair.ok().map(if len == 32 { Key::P256 } else { Key::P384 }))
    }
}

/// The issuers of `leaf` among `others`, one after another.
fn chain_of(leaf: &Certificate, others: &[Certificate]) -> Vec<Certificate> {
    let mut chain: Vec<Certificate> = Vec::new();
    loop {
        let last = chain.last().unwrap_or(leaf);
        let next = others.iter().find(|c| {
            c.der != leaf.der
                && !chain.iter().any(|known| known.der == c.der)
                && last.issued_by(c, chain.len())
        });
        match next {
            Some(next) => chain.push(next.clone()),
            None => return chain,
        }
    }
}
