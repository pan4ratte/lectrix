//! The hashes and signature methods Lectrix can check, through `ring`. What it can't is
//! told apart from what is wrong: an unknown method never makes a signature invalid.

use ring::digest;
use ring::signature::{self as sig, UnparsedPublicKey, VerificationAlgorithm};

use super::asn1::{self, Tlv};

/// An algorithm's object identifier, as its bytes.
pub mod oid {
    pub const SHA1: &[u8] = &[0x2b, 0x0e, 0x03, 0x02, 0x1a];
    pub const SHA256: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];
    pub const SHA384: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02];
    pub const SHA512: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03];

    /// PKCS #1: 1 is RSA itself, 5 and 11 to 13 with a hash, 10 with PSS padding, 8 MGF1.
    pub const PKCS1: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01];
    pub const EC_KEY: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
    pub const P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
    pub const P384: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x22];
    pub const ECDSA_SHA1: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x01];
    /// ECDSA with SHA-2: 2 is SHA-256, 3 SHA-384, 4 SHA-512.
    pub const ECDSA_SHA2: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03];
    pub const ED25519: &[u8] = &[0x2b, 0x65, 0x70];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hash {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    pub fn from_oid(oid: &[u8]) -> Option<Hash> {
        Some(match oid {
            oid::SHA1 => Hash::Sha1,
            oid::SHA256 => Hash::Sha256,
            oid::SHA384 => Hash::Sha384,
            oid::SHA512 => Hash::Sha512,
            _ => return None,
        })
    }

    pub fn oid(self) -> &'static [u8] {
        match self {
            Hash::Sha1 => oid::SHA1,
            Hash::Sha256 => oid::SHA256,
            Hash::Sha384 => oid::SHA384,
            Hash::Sha512 => oid::SHA512,
        }
    }

    pub fn algorithm(self) -> &'static digest::Algorithm {
        match self {
            Hash::Sha1 => &digest::SHA1_FOR_LEGACY_USE_ONLY,
            Hash::Sha256 => &digest::SHA256,
            Hash::Sha384 => &digest::SHA384,
            Hash::Sha512 => &digest::SHA512,
        }
    }

    pub fn of(self, data: &[u8]) -> Vec<u8> {
        digest::digest(self.algorithm(), data).as_ref().to_vec()
    }
}

/// An algorithm with its parameters, as `AlgorithmIdentifier` gives them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Algorithm {
    pub oid: Vec<u8>,
    /// The parameters, whole; empty if there are none.
    pub params: Vec<u8>,
}

impl Algorithm {
    pub fn read(value: Tlv<'_>) -> Option<Algorithm> {
        let mut inside = value.children();
        let oid = inside.expect(asn1::OID)?.body.to_vec();
        let params = inside.next()?.map(|p| p.raw.to_vec()).unwrap_or_default();
        Some(Algorithm { oid, params })
    }
}

/// A public key as a certificate holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKey {
    pub algorithm: Algorithm,
    pub bits: Vec<u8>,
}

impl PublicKey {
    /// The key's kind and size, as people name them ("RSA 2048", "ECDSA P-256").
    pub fn describe(&self) -> String {
        match self.algorithm.oid.as_slice() {
            o if is_rsa(o) => match self.rsa_bits() {
                Some(bits) => format!("RSA {bits}"),
                None => "RSA".into(),
            },
            oid::EC_KEY => match self.curve() {
                Some(oid::P256) => "ECDSA P-256".into(),
                Some(oid::P384) => "ECDSA P-384".into(),
                _ => "ECDSA".into(),
            },
            oid::ED25519 => "Ed25519".into(),
            _ => "an algorithm Lectrix does not know".into(),
        }
    }

    fn curve(&self) -> Option<&[u8]> {
        Tlv::parse(&self.algorithm.params)
            .filter(|p| p.tag == asn1::OID)
            .map(|p| p.body)
    }

    fn rsa_bits(&self) -> Option<usize> {
        let modulus = Tlv::parse(&self.bits)?
            .children()
            .expect(asn1::INTEGER)?
            .body;
        let first = modulus.iter().position(|&b| b != 0)?;
        Some((modulus.len() - first) * 8 - modulus[first].leading_zeros() as usize)
    }
}

fn is_rsa(oid: &[u8]) -> bool {
    oid.strip_prefix(oid::PKCS1)
        .is_some_and(|rest| matches!(rest, [1 | 10]))
}

/// A key Lectrix signs with: its kind, which settles the hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// With a modulus of so many bytes.
    Rsa {
        bytes: usize,
    },
    P256,
    P384,
}

impl KeyKind {
    /// The kind of `key`, `None` for one Lectrix can't sign with (and check after).
    pub fn of(key: &PublicKey) -> Option<KeyKind> {
        if key.algorithm.oid == [oid::PKCS1, &[1]].concat() {
            let bits = key.rsa_bits()?;
            return (2048..=8192).contains(&bits).then(|| KeyKind::Rsa {
                bytes: bits.div_ceil(8),
            });
        }
        if key.algorithm.oid != oid::EC_KEY {
            return None;
        }
        match key.curve()? {
            oid::P256 => Some(KeyKind::P256),
            oid::P384 => Some(KeyKind::P384),
            _ => None,
        }
    }

    pub fn hash(self) -> Hash {
        match self {
            // ECDSA wants a hash as long as its key.
            KeyKind::P384 => Hash::Sha384,
            _ => Hash::Sha256,
        }
    }

    /// How long its signatures are, in bytes, as the bare numbers.
    pub fn raw_len(self) -> usize {
        match self {
            KeyKind::Rsa { bytes } => bytes,
            KeyKind::P256 => 64,
            KeyKind::P384 => 96,
        }
    }

    /// The most bytes its signatures take as they are written.
    pub fn max_len(self) -> usize {
        match self {
            KeyKind::Rsa { bytes } => bytes,
            // Two numbers, each with a head and perhaps a zero, in a sequence.
            _ => self.raw_len() + 2 * 3 + 3,
        }
    }
}

/// What checking a signature value gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Good,
    Bad,
    /// A method Lectrix can't check.
    Unknown,
}

/// Checks `signature` over `message` by `key`. `algorithm` is how it was signed; where it
/// names only the key's kind, as PKCS #7 often does, `hash` is the hash.
pub fn verify(
    algorithm: &Algorithm,
    hash: Option<Hash>,
    key: &PublicKey,
    message: &[u8],
    signature: &[u8],
) -> Outcome {
    match method(algorithm, hash, key) {
        Some(method) => {
            match UnparsedPublicKey::new(method, &key.bits).verify(message, signature) {
                Ok(()) => Outcome::Good,
                Err(_) => Outcome::Bad,
            }
        }
        None => Outcome::Unknown,
    }
}

/// The hash a signature algorithm names, else `hash`.
pub fn hash_of(algorithm: &Algorithm, hash: Option<Hash>) -> Option<Hash> {
    let o = algorithm.oid.as_slice();
    if let Some(rest) = o.strip_prefix(oid::PKCS1) {
        return match rest {
            [1] => hash,
            [5] => Some(Hash::Sha1),
            [10] => pss_hash(&algorithm.params),
            [11] => Some(Hash::Sha256),
            [12] => Some(Hash::Sha384),
            [13] => Some(Hash::Sha512),
            _ => None,
        };
    }
    if let Some(rest) = o.strip_prefix(oid::ECDSA_SHA2) {
        return match rest {
            [2] => Some(Hash::Sha256),
            [3] => Some(Hash::Sha384),
            [4] => Some(Hash::Sha512),
            _ => None,
        };
    }
    match o {
        oid::ECDSA_SHA1 => Some(Hash::Sha1),
        oid::EC_KEY => hash,
        _ => None,
    }
}

fn method(
    algorithm: &Algorithm,
    hash: Option<Hash>,
    key: &PublicKey,
) -> Option<&'static dyn VerificationAlgorithm> {
    let named = algorithm.oid.as_slice();
    if key.algorithm.oid == oid::ED25519 {
        return (named == oid::ED25519).then_some(&sig::ED25519 as _);
    }
    let hash = hash_of(algorithm, hash)?;
    if is_rsa(&key.algorithm.oid) && named.starts_with(oid::PKCS1) {
        let bits = key.rsa_bits()?;
        let pss = named.ends_with(&[10]);
        // The sizes `ring` takes for each; a smaller or larger key is not checked rather
        // than called invalid.
        let least = match hash {
            Hash::Sha384 => 2048,
            _ if pss => 2048,
            _ => 1024,
        };
        if !(least..=8192).contains(&bits) {
            return None;
        }
        return Some(match (pss, hash) {
            (false, Hash::Sha1) => &sig::RSA_PKCS1_1024_8192_SHA1_FOR_LEGACY_USE_ONLY,
            (false, Hash::Sha256) => &sig::RSA_PKCS1_1024_8192_SHA256_FOR_LEGACY_USE_ONLY,
            (false, Hash::Sha384) => &sig::RSA_PKCS1_2048_8192_SHA384,
            (false, Hash::Sha512) => &sig::RSA_PKCS1_1024_8192_SHA512_FOR_LEGACY_USE_ONLY,
            (true, Hash::Sha256) => &sig::RSA_PSS_2048_8192_SHA256,
            (true, Hash::Sha384) => &sig::RSA_PSS_2048_8192_SHA384,
            (true, Hash::Sha512) => &sig::RSA_PSS_2048_8192_SHA512,
            (true, Hash::Sha1) => return None,
        });
    }
    if key.algorithm.oid == oid::EC_KEY && !named.starts_with(oid::PKCS1) {
        return Some(match (key.curve()?, hash) {
            (oid::P256, Hash::Sha256) => &sig::ECDSA_P256_SHA256_ASN1,
            (oid::P256, Hash::Sha384) => &sig::ECDSA_P256_SHA384_ASN1,
            (oid::P384, Hash::Sha256) => &sig::ECDSA_P384_SHA256_ASN1,
            (oid::P384, Hash::Sha384) => &sig::ECDSA_P384_SHA384_ASN1,
            _ => return None,
        });
    }
    None
}

/// The hash of `RSASSA-PSS-params`, if they are the usual ones: the same hash in the mask
/// (MGF1), and a salt as long as it.
fn pss_hash(params: &[u8]) -> Option<Hash> {
    let mut inside = Tlv::parse(params)?.children();
    let hash = Algorithm::read(Tlv::parse(inside.take(asn1::context(0))?.body)?)?;
    let hash = Hash::from_oid(&hash.oid)?;
    let mask = Algorithm::read(Tlv::parse(inside.take(asn1::context(1))?.body)?)?;
    let mask_hash = Algorithm::read(Tlv::parse(&mask.params)?)?;
    let salt = Tlv::parse(inside.take(asn1::context(2))?.body)?.small()?;
    let usual = mask.oid.strip_prefix(oid::PKCS1) == Some(&[8])
        && Hash::from_oid(&mask_hash.oid) == Some(hash)
        && salt as usize == hash.algorithm().output_len();
    usual.then_some(hash)
}
