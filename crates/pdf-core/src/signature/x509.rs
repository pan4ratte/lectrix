//! Certificates (X.509), read for what checking a signature needs.

use super::asn1::{self, Reader, Tlv};
use super::crypto::{self, Algorithm, Hash, Outcome, PublicKey, oid};
use super::der;

/// Bits of `keyUsage`, from its first byte.
const DIGITAL_SIGNATURE: u8 = 0x80;
const NON_REPUDIATION: u8 = 0x40;
const KEY_CERT_SIGN: u8 = 0x04;
const CRL_SIGN: u8 = 0x02;

/// Uses a certificate can be limited to (`extKeyUsage`), as the bytes of their identifiers.
mod usage {
    pub const ANY: &[u8] = &[0x55, 0x1d, 0x25, 0x00];
    pub const EMAIL: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x04];
    pub const TIME_STAMPING: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x08];
    pub const OCSP_SIGNING: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x03, 0x09];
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
    /// Where its issuer says whether it was withdrawn: servers to ask (OCSP), and lists of
    /// those withdrawn (CRL). Web addresses, as the certificate has them.
    pub ocsp: Vec<String>,
    pub crls: Vec<String>,
    /// The time server its issuer gives its owner to sign with (Adobe's extension), if it
    /// takes requests from anyone.
    pub time_server: Option<String>,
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
            ocsp: Vec::new(),
            crls: Vec::new(),
            time_server: None,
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
                // Addresses: one that can't be read is one that isn't there.
                [0x55, 0x1d, 0x1f] => self.crls = crl_points(value).unwrap_or_default(),
                AUTHORITY_ACCESS => self.ocsp = ocsp_servers(value).unwrap_or_default(),
                TIME_SERVER => self.time_server = time_server(value),
                // Names and policies that change nothing for a signature: alternative
                // names, certificate policies, authority key id.
                [0x55, 0x1d, 0x11 | 0x12 | 0x20 | 0x23] => {}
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

    /// Whether it may issue certificates.
    pub fn is_authority(&self) -> bool {
        self.authority
    }

    /// Whether it signs lists of withdrawn certificates.
    pub(super) fn may_sign_lists(&self) -> bool {
        self.key_usage.is_none_or(|u| u & CRL_SIGN != 0)
    }

    /// Whether its issuer had it made to say which certificates are withdrawn.
    pub(super) fn may_answer_for_issuer(&self) -> bool {
        !self.unknown_critical
            && self
                .uses
                .as_ref()
                .is_some_and(|uses| uses.iter().any(|u| u == usage::OCSP_SIGNING))
    }

    /// Its SHA-256 fingerprint.
    pub fn fingerprint(&self) -> Vec<u8> {
        Hash::Sha256.of(&self.der)
    }
}

/// `1.3.6.1.5.5.7.1.1`: where the issuer can be asked, and its own certificate be had.
const AUTHORITY_ACCESS: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x01, 0x01];
const OCSP: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01];
/// Adobe's `1.2.840.113583.1.1.9.1`: the time server to sign with.
const TIME_SERVER: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x2f, 0x01, 0x01, 0x09, 0x01];

/// A web address in a `GeneralName`.
fn web_address(name: Tlv<'_>) -> Option<String> {
    let text = std::str::from_utf8(name.body).ok()?;
    let known = ["http://", "https://"].iter().any(|scheme| {
        text.get(..scheme.len())
            .is_some_and(|t| t.eq_ignore_ascii_case(scheme))
    });
    (name.tag == asn1::context_primitive(6) && known).then(|| text.to_owned())
}

fn ocsp_servers(value: &[u8]) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for access in Tlv::parse(value)?.children().all()? {
        let mut access = access.children();
        if access.expect(asn1::OID)?.body == OCSP {
            out.extend(access.next()?.and_then(web_address));
        }
    }
    Some(out)
}

/// The addresses of a distribution point's name (`DistributionPointName`, in its `[0]`).
pub(super) fn point_addresses(point: Tlv<'_>) -> Option<Vec<String>> {
    // (`[1]` would be a name relative to the issuer's: no address.)
    let names = match point.children().take(asn1::context(0)) {
        Some(full) => full.children().all()?,
        None => Vec::new(),
    };
    Some(names.into_iter().filter_map(web_address).collect())
}

fn crl_points(value: &[u8]) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for point in Tlv::parse(value)?.children().all()? {
        let mut parts = point.children();
        let name = parts.take(asn1::context(0));
        // One for some reasons only, or signed by somebody else than the issuer.
        if parts.next()?.is_some() {
            continue;
        }
        if let Some(name) = name {
            out.extend(point_addresses(name)?);
        }
    }
    Some(out)
}

fn time_server(value: &[u8]) -> Option<String> {
    let mut parts = Tlv::parse(value)?.children();
    parts.expect(asn1::INTEGER)?;
    let address = web_address(parts.next()??)?;
    let wants_login = parts
        .take(asn1::BOOLEAN)
        .is_some_and(|b| b.body.first().is_some_and(|&b| b != 0));
    (!wants_login).then_some(address)
}

/// Whom a certificate made here is for.
pub struct Subject {
    pub name: String,
    pub organization: Option<String>,
    pub email: Option<String>,
}

/// The part of a self-signed certificate that is signed: for signing documents and nothing
/// else, with the P-256 key `public`. Times are seconds since the Unix epoch.
pub fn self_signed(
    subject: &Subject,
    public: &[u8],
    serial: &[u8],
    not_before: i64,
    not_after: i64,
) -> Vec<u8> {
    const UTF8: u8 = 0x0c;
    const IA5: u8 = 0x16;
    const EMAIL: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x01];
    let part = |id: &[u8], tag: u8, text: &str| {
        der::tlv(
            asn1::SET,
            &der::sequence(&[&der::oid(id), &der::tlv(tag, text.as_bytes())]),
        )
    };
    let email = subject.email.as_deref().filter(|e| e.is_ascii());
    let mut name = Vec::new();
    if let Some(organization) = &subject.organization {
        name.extend(part(&[0x55, 0x04, 0x0a], UTF8, organization));
    }
    name.extend(part(&[0x55, 0x04, 0x03], UTF8, &subject.name));
    if let Some(email) = email {
        name.extend(part(EMAIL, IA5, email));
    }
    let name = der::tlv(asn1::SEQUENCE, &name);

    let extension = |id: u8, critical: bool, value: &[u8]| {
        let critical: &[u8] = if critical { &[0x01, 0x01, 0xff] } else { &[] };
        der::sequence(&[&der::oid(&[0x55, 0x1d, id]), critical, &der::octets(value)])
    };
    // A name for the key: the hash of it, as RFC 5280 suggests.
    let key_id = &Hash::Sha256.of(public)[..20];
    let uses: Vec<Vec<u8>> = usage::DOCUMENTS.iter().map(|u| der::oid(u)).collect();
    let mut extensions = vec![
        // It issues no certificates.
        extension(0x13, true, &der::sequence(&[])),
        extension(
            0x0f,
            true,
            // (The last 6 of the 8 bits are unused.)
            &der::tlv(asn1::BIT_STRING, &[6, DIGITAL_SIGNATURE | NON_REPUDIATION]),
        ),
        extension(0x25, false, &der::tlv(asn1::SEQUENCE, &uses.concat())),
        extension(0x0e, false, &der::octets(key_id)),
        extension(
            0x23,
            false,
            &der::sequence(&[&der::tlv(asn1::context_primitive(0), key_id)]),
        ),
    ];
    if let Some(email) = email {
        extensions.push(extension(
            0x11,
            false,
            &der::sequence(&[&der::tlv(asn1::context_primitive(1), email.as_bytes())]),
        ));
    }
    der::sequence(&[
        &der::tlv(asn1::context(0), &der::integer(2)),
        &der::unsigned(serial),
        &signature_method(),
        &name,
        &der::sequence(&[&der::time(not_before), &der::time(not_after)]),
        &name,
        &der::sequence(&[
            &der::algorithm(oid::EC_KEY, &der::oid(oid::P256)),
            &der::bits(public),
        ]),
        &der::tlv(asn1::context(3), &der::sequence(&[&extensions.concat()])),
    ])
}

/// ECDSA with SHA-256.
fn signature_method() -> Vec<u8> {
    der::algorithm(&[oid::ECDSA_SHA2, &[2]].concat(), &[])
}

/// The certificate of `signed` ([`self_signed`]) with its signature.
pub fn with_signature(signed: &[u8], signature: &[u8]) -> Vec<u8> {
    der::sequence(&[signed, &signature_method(), &der::bits(signature)])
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
