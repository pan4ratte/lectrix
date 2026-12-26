//! Certificates (X.509), read for what checking a signature needs.

use super::asn1::{self, Reader, Tlv};
use super::crypto::{self, Algorithm, Hash, Outcome, PublicKey};

/// Bits of `keyUsage`, from its first byte.
const DIGITAL_SIGNATURE: u8 = 0x80;
const NON_REPUDIATION: u8 = 0x40;
const KEY_CERT_SIGN: u8 = 0x04;

/// Uses a certificate can be limited to (`extKeyUsage`), as the bytes of their identifiers.
mod usage {
    pub const ANY: &[u8] = &[0x55, 0x1d, 0x25, 0x00];
    pub const EMAIL: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x04];
    pub const TIME_STAMPING: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x08];
    /// Document signing: RFC 9336, Microsoft's and Adobe's.
    pub const DOCUMENTS: [&[u8]; 3] = [
        &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x24],
        &[0x2b, 0x06, 0x01, 0x04, 0x01, 0x82, 0x37, 0x0a, 0x03, 0x0c],
        &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x2f, 0x01, 0x01, 0x05],
    ];
}

/// One part of a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamePart {
    /// The last arc of its `2.5.4` identifier (3 the common name, 10 the organization),
    /// or 0 for an email address; other parts are left out.
    kind: u8,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certificate {
    /// The certificate itself (DER).
    pub der: Vec<u8>,
    /// Where the part its issuer signed is in `der`.
    signed: (usize, usize),
    algorithm: Algorithm,
    signature: Vec<u8>,
    pub serial: Vec<u8>,
    /// Names as they are written, to compare.
    pub issuer: Vec<u8>,
    pub subject: Vec<u8>,
    pub issuer_parts: Vec<NamePart>,
    pub subject_parts: Vec<NamePart>,
    /// Seconds since the Unix epoch.
    pub not_before: i64,
    pub not_after: i64,
    pub key: PublicKey,
    /// It may issue certificates (`basicConstraints`), with at most this many more between
    /// it and the last one.
    authority: bool,
    path_len: Option<u32>,
    key_usage: Option<u8>,
    uses: Option<Vec<Vec<u8>>>,
    pub key_id: Option<Vec<u8>>,
    /// An extension marked critical that Lectrix doesn't know: it must not be relied on.
    unknown_critical: bool,
}

impl Certificate {
    pub fn parse(der: &[u8]) -> Option<Certificate> {
        let whole = Tlv::parse(der).filter(|v| v.tag == asn1::SEQUENCE)?;
        let mut parts = whole.children();
        let tbs = parts.expect(asn1::SEQUENCE)?;
        let algorithm = Algorithm::read(parts.expect(asn1::SEQUENCE)?)?;
        let signature = parts.expect(asn1::BIT_STRING)?.bits()?.to_vec();
        let start = tbs.raw.as_ptr() as usize - whole.raw.as_ptr() as usize;

        let mut fields = tbs.children();
        let _version = fields.take(asn1::context(0));
        let serial = fields.expect(asn1::INTEGER)?.body.to_vec();
        let _algorithm = fields.expect(asn1::SEQUENCE)?;
        let issuer = fields.expect(asn1::SEQUENCE)?;
        let mut validity = fields.expect(asn1::SEQUENCE)?.children();
        let not_before = validity.next()??.time()?;
        let not_after = validity.next()??.time()?;
        let subject = fields.expect(asn1::SEQUENCE)?;
        let mut key = fields.expect(asn1::SEQUENCE)?.children();
        let key = PublicKey {
            algorithm: Algorithm::read(key.expect(asn1::SEQUENCE)?)?,
            bits: key.expect(asn1::BIT_STRING)?.bits()?.to_vec(),
        };
        let mut out = Certificate {
            der: whole.raw.to_vec(),
            signed: (start, start + tbs.raw.len()),
            algorithm,
            signature,
            serial,
            issuer: issuer.raw.to_vec(),
            subject: subject.raw.to_vec(),
            issuer_parts: name_parts(issuer)?,
            subject_parts: name_parts(subject)?,
            not_before,
            not_after,
            key,
            authority: false,
            path_len: None,
            key_usage: None,
            uses: None,
            key_id: None,
            unknown_critical: false,
        };
        while let Some(field) = fields.next()? {
            if field.tag == asn1::context(3) {
                out.read_extensions(field.children().expect(asn1::SEQUENCE)?.children())?;
            }
        }
        Some(out)
    }

    fn read_extensions(&mut self, mut extensions: Reader<'_>) -> Option<()> {
        while let Some(extension) = extensions.next()? {
            let mut parts = extension.children();
            let id = parts.expect(asn1::OID)?.body;
            let critical = parts
                .take(asn1::BOOLEAN)
                .is_some_and(|b| b.body.first().is_some_and(|&b| b != 0));
            let value = parts.expect(asn1::OCTET_STRING)?.body;
            match id {
                // Basic constraints.
                [0x55, 0x1d, 0x13] => {
                    let mut c = Tlv::parse(value)?.children();
                    self.authority = c
                        .take(asn1::BOOLEAN)
                        .is_some_and(|b| b.body.first().is_some_and(|&b| b != 0));
                    self.path_len = c.take(asn1::INTEGER).and_then(|n| n.small());
                }
                // Key usage: a bit string whose last bits may be unused.
                [0x55, 0x1d, 0x0f] => {
                    let bits = Tlv::parse(value).filter(|v| v.tag == asn1::BIT_STRING)?;
                    self.key_usage = Some(bits.body.get(1).copied().unwrap_or(0));
                }
                // Extended key usage.
                [0x55, 0x1d, 0x25] => {
                    self.uses = Some(
                        Tlv::parse(value)?
                            .children()
                            .all()?
                            .iter()
                            .map(|u| u.body.to_vec())
                            .collect(),
                    );
                }
                // Subject key identifier.
                [0x55, 0x1d, 0x0e] => self.key_id = Some(Tlv::parse(value)?.body.to_vec()),
                // Names and policies that change nothing for a signature: alternative
                // names, certificate policies, authority key id, CRL points.
                [0x55, 0x1d, 0x11 | 0x12 | 0x20 | 0x23 | 0x1f] => {}
                _ => self.unknown_critical |= critical,
            }
        }
        Some(())
    }

    /// The part of the subject's (or issuer's) name people know them by.
    fn best_name(parts: &[NamePart]) -> Option<&str> {
        // The common name, the organization, its unit, an email address.
        [3, 10, 11, 0]
            .iter()
            .find_map(|k| parts.iter().find(|p| p.kind == *k))
            .map(|p| p.value.as_str())
    }

    pub fn name(&self) -> String {
        Self::best_name(&self.subject_parts)
            .unwrap_or("a certificate without a name")
            .to_owned()
    }

    pub fn issuer_name(&self) -> String {
        Self::best_name(&self.issuer_parts)
            .unwrap_or("an issuer without a name")
            .to_owned()
    }

    pub fn organization(&self) -> Option<&str> {
        self.part(10)
    }

    pub fn email(&self) -> Option<&str> {
        self.part(0)
    }

    fn part(&self, kind: u8) -> Option<&str> {
        self.subject_parts
            .iter()
            .find(|p| p.kind == kind)
            .map(|p| p.value.as_str())
    }

    pub fn self_issued(&self) -> bool {
        self.issuer == self.subject
    }

    pub fn valid_at(&self, at: i64) -> bool {
        (self.not_before..=self.not_after).contains(&at)
    }

    /// Whether `issuer` made this certificate: the names agree, `issuer` may make
    /// certificates, with `between` others after it, and its key checks the signature.
    /// SHA-1 is refused: certificates have been forged through it.
    pub fn issued_by(&self, issuer: &Certificate, between: usize) -> bool {
        self.issuer == issuer.subject
            && issuer.authority
            && !issuer.unknown_critical
            && issuer.key_usage.is_none_or(|u| u & KEY_CERT_SIGN != 0)
            && issuer.path_len.is_none_or(|most| between <= most as usize)
            && crypto::hash_of(&self.algorithm, None) != Some(Hash::Sha1)
            && crypto::verify(
                &self.algorithm,
                None,
                &issuer.key,
                &self.der[self.signed.0..self.signed.1],
                &self.signature,
            ) == Outcome::Good
    }

    /// Whether it may sign documents. A website's certificate may not, though a system
    /// trusts its issuer: anyone with a domain has one, with a name of their choice.
    pub fn may_sign_documents(&self) -> bool {
        !self.unknown_critical
            && self
                .key_usage
                .is_none_or(|u| u & (DIGITAL_SIGNATURE | NON_REPUDIATION) != 0)
            && self.uses.as_ref().is_none_or(|uses| {
                uses.iter().any(|u| {
                    u == usage::ANY || u == usage::EMAIL || usage::DOCUMENTS.contains(&u.as_slice())
                })
            })
    }

    /// Whether it may sign timestamps.
    pub fn may_stamp_time(&self) -> bool {
        self.uses
            .as_ref()
            .is_some_and(|uses| uses.iter().any(|u| u == usage::TIME_STAMPING))
    }

    /// Its SHA-256 fingerprint.
    pub fn fingerprint(&self) -> Vec<u8> {
        Hash::Sha256.of(&self.der)
    }
}

fn name_parts(name: Tlv<'_>) -> Option<Vec<NamePart>> {
    let mut out = Vec::new();
    for set in name.children().all()? {
        for pair in set.children().all()? {
            let mut pair = pair.children();
            let id = pair.expect(asn1::OID)?.body;
            let kind = match id {
                [0x55, 0x04, kind] => *kind,
                [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x01] => 0,
                _ => continue,
            };
            if let Some(value) = pair.next()?.and_then(text) {
                out.push(NamePart { kind, value });
            }
        }
    }
    Some(out)
}

/// The text of a string in a name, without control characters, which could make one name
/// look like another on screen.
fn text(value: Tlv<'_>) -> Option<String> {
    let text: String = match value.tag {
        // UTF-8, printable, IA5 (ASCII).
        0x0c | 0x13 | 0x16 => String::from_utf8_lossy(value.body).into_owned(),
        // Teletex, in practice Latin-1.
        0x14 => value.body.iter().map(|&b| char::from(b)).collect(),
        // UTF-16BE, and UTF-32BE.
        0x1e => {
            let units: Vec<u16> = value
                .body
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        0x1c => value
            .body
            .as_chunks::<4>()
            .0
            .iter()
            .filter_map(|c| char::from_u32(u32::from_be_bytes([c[0], c[1], c[2], c[3]])))
            .collect(),
        _ => return None,
    };
    Some(plain(&text)).filter(|t| !t.is_empty())
}

/// `text` without control characters and marks that turn the direction of text.
pub fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
        .collect::<String>()
        .trim()
        .to_owned()
}
