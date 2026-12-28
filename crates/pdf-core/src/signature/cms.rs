//! The container a signature is kept in: `SignedData` (CMS, formerly PKCS #7), and the
//! timestamps (RFC 3161) that come in the same container.

use std::borrow::Cow;

use super::asn1::{self, Tlv};
use super::crypto::{self, Algorithm, Hash, Outcome};
use super::der;
use super::x509::Certificate;

mod oid {
    /// PKCS #7 and #9: `1.2.840.113549.1.7` and `.9`.
    pub const DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x01];
    pub const SIGNED_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
    pub const CONTENT_TYPE: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x03];
    pub const MESSAGE_DIGEST: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04];
    pub const SIGNING_TIME: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x05];
    /// `1.2.840.113549.1.9.16`: 2.12 and 2.47 name the certificate, 2.14 is the
    /// signature's timestamp, 1.4 a timestamp's content.
    pub const SIGNING_CERTIFICATE: &[u8] = &[
        0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x0c,
    ];
    pub const SIGNING_CERTIFICATE_V2: &[u8] = &[
        0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x2f,
    ];
    pub const TIMESTAMP: &[u8] = &[
        0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x02, 0x0e,
    ];
    pub const TIMESTAMP_CONTENT: &[u8] = &[
        0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x01, 0x04,
    ];
}

/// What is signed: bytes a container goes with (a document's), or what it holds itself.
#[derive(Debug, Clone, Copy)]
pub enum Signed<'a> {
    Document,
    /// What a time server says (`TSTInfo`).
    Timestamp(&'a [u8]),
}

impl Signed<'_> {
    fn kind(self) -> &'static [u8] {
        match self {
            Signed::Document => oid::DATA,
            Signed::Timestamp(_) => oid::TIMESTAMP_CONTENT,
        }
    }
}

/// Why a container can't be checked, or says something is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// It can't be read.
    Malformed,
    /// It uses a method Lectrix doesn't know.
    UnknownMethod,
    /// What was signed is not what is there.
    Altered,
    /// The signature value doesn't fit what it signs or the certificate.
    BadSignature,
    /// The signer's certificate isn't in it.
    NoCertificate,
}

/// What a signature is over.
pub trait Content {
    fn digest(&self, hash: Hash) -> std::io::Result<Vec<u8>>;
    fn bytes(&self) -> std::io::Result<Vec<u8>>;
}

impl Content for [u8] {
    fn digest(&self, hash: Hash) -> std::io::Result<Vec<u8>> {
        Ok(hash.of(self))
    }

    fn bytes(&self) -> std::io::Result<Vec<u8>> {
        Ok(self.to_vec())
    }
}

/// A `SignedData` and its first signer (signatures in PDF have one).
pub struct SignedData {
    content_type: Vec<u8>,
    /// What it holds itself, if it does.
    pub content: Option<Vec<u8>>,
    pub certificates: Vec<Certificate>,
    signer: SignerId,
    digest: Algorithm,
    /// The signed attributes as they are signed: a SET.
    attributes: Option<Vec<u8>>,
    algorithm: Algorithm,
    signature: Vec<u8>,
    timestamp: Option<Vec<u8>>,
}

enum SignerId {
    Issued { issuer: Vec<u8>, serial: Vec<u8> },
    Key(Vec<u8>),
}

/// A signature that is what it says.
pub struct Checked<'a> {
    pub signer: &'a Certificate,
    /// The hash is one signatures can be forged through (SHA-1).
    pub weak: bool,
    /// When it was signed, by the signer's own clock.
    pub signing_time: Option<i64>,
}

impl SignedData {
    /// Reads the container at the start of `data` (a PDF pads it with zeros).
    pub fn parse(data: &[u8]) -> Result<SignedData, Problem> {
        read(data).ok_or(Problem::Malformed)?
    }

    /// Checks the signature: over `content`, or over what the container holds if `None`.
    pub fn check(&self, content: Option<&dyn Content>) -> Result<Checked<'_>, Problem> {
        let own = self.content.as_deref().map(|c| c as &[u8]);
        let hash = Hash::from_oid(&self.digest.oid);
        let signer = self.signer().ok_or(Problem::NoCertificate)?;
        let used = crypto::hash_of(&self.algorithm, hash);
        let digest = |hash: Hash| match (content, own) {
            (Some(c), _) => c.digest(hash).map_err(|_| Problem::Malformed),
            (None, Some(own)) => Ok(hash.of(own)),
            (None, None) => Err(Problem::Malformed),
        };
        let mut signing_time = None;
        let message: Cow<'_, [u8]> = match &self.attributes {
            Some(attributes) => {
                let a = Attributes::read(attributes).ok_or(Problem::Malformed)?;
                // What is signed, and over which kind of content, is in the attributes.
                let stated = a.digest.ok_or(Problem::Malformed)?;
                if a.content_type != Some(self.content_type.as_slice()) {
                    return Err(Problem::BadSignature);
                }
                if digest(hash.ok_or(Problem::UnknownMethod)?)? != stated {
                    return Err(Problem::Altered);
                }
                if !a.names_certificate(signer) {
                    return Err(Problem::BadSignature);
                }
                signing_time = a.signing_time;
                Cow::Borrowed(attributes)
            }
            None => match (content, own) {
                (Some(c), _) => Cow::Owned(c.bytes().map_err(|_| Problem::Malformed)?),
                (None, Some(own)) => Cow::Borrowed(own),
                (None, None) => return Err(Problem::Malformed),
            },
        };
        match crypto::verify(
            &self.algorithm,
            hash,
            &signer.key,
            &message,
            &self.signature,
        ) {
            Outcome::Good => Ok(Checked {
                signer,
                weak: used == Some(Hash::Sha1) || hash == Some(Hash::Sha1),
                signing_time,
            }),
            // Without attributes a changed content shows only here.
            Outcome::Bad if self.attributes.is_none() => Err(Problem::Altered),
            Outcome::Bad => Err(Problem::BadSignature),
            Outcome::Unknown => Err(Problem::UnknownMethod),
        }
    }

    pub fn signer(&self) -> Option<&Certificate> {
        self.certificates.iter().find(|c| match &self.signer {
            SignerId::Issued { issuer, serial } => c.issuer == *issuer && c.serial == *serial,
            SignerId::Key(id) => c.key_id.as_ref() == Some(id),
        })
    }

    /// The timestamp over the signature, if it has one.
    pub fn timestamp(&self) -> Option<Result<Timestamp, Problem>> {
        self.timestamp
            .as_deref()
            .map(|t| Timestamp::check(t, self.signature.as_slice()))
    }
}

/// A timestamp whose own signature is good.
pub struct Timestamp {
    /// Seconds since the Unix epoch.
    pub time: i64,
    pub authority: Certificate,
    pub certificates: Vec<Certificate>,
    pub weak: bool,
    /// The number the request for it had.
    pub nonce: Option<Vec<u8>>,
}

impl Timestamp {
    /// Checks the timestamp `token`, made over `content`.
    pub fn check(token: &[u8], content: impl AsContent) -> Result<Timestamp, Problem> {
        let data = SignedData::parse(token)?;
        if data.content_type != oid::TIMESTAMP_CONTENT {
            return Err(Problem::Malformed);
        }
        let info = data.content.as_deref().ok_or(Problem::Malformed)?;
        let info = read_timestamp(info).ok_or(Problem::Malformed)?;
        let hash = Hash::from_oid(&info.algorithm.oid).ok_or(Problem::UnknownMethod)?;
        let actual = content
            .as_content()
            .digest(hash)
            .map_err(|_| Problem::Malformed)?;
        if actual != info.hash {
            return Err(Problem::Altered);
        }
        let checked = data.check(None)?;
        Ok(Timestamp {
            time: info.time,
            authority: checked.signer.clone(),
            weak: checked.weak || hash == Hash::Sha1,
            certificates: data.certificates.clone(),
            nonce: info.nonce,
        })
    }
}

/// What [`Timestamp::check`] takes: bytes, or the parts of a file.
pub trait AsContent {
    fn as_content(&self) -> &dyn Content;
}

impl AsContent for &dyn Content {
    fn as_content(&self) -> &dyn Content {
        *self
    }
}

impl AsContent for &[u8] {
    fn as_content(&self) -> &dyn Content {
        self
    }
}

impl Content for &[u8] {
    fn digest(&self, hash: Hash) -> std::io::Result<Vec<u8>> {
        Ok(hash.of(self))
    }

    fn bytes(&self) -> std::io::Result<Vec<u8>> {
        Ok(self.to_vec())
    }
}

/// `TSTInfo`: the hash of what is stamped, the time, and the request's number.
struct TimestampInfo {
    algorithm: Algorithm,
    hash: Vec<u8>,
    time: i64,
    nonce: Option<Vec<u8>>,
}

fn read_timestamp(info: &[u8]) -> Option<TimestampInfo> {
    let mut fields = Tlv::parse(info)?.children();
    fields.expect(asn1::INTEGER)?;
    fields.expect(asn1::OID)?;
    let mut imprint = fields.expect(asn1::SEQUENCE)?.children();
    let algorithm = Algorithm::read(imprint.expect(asn1::SEQUENCE)?)?;
    let hash = imprint.expect(asn1::OCTET_STRING)?.octets()?.into_owned();
    fields.expect(asn1::INTEGER)?;
    let time = fields.expect(asn1::GENERALIZED_TIME)?.time()?;
    // How exact it is, and whether stamps are in order.
    let _ = (fields.take(asn1::SEQUENCE), fields.take(asn1::BOOLEAN));
    let nonce = fields.take(asn1::INTEGER).map(|n| n.body.to_vec());
    Some(TimestampInfo {
        algorithm,
        hash,
        time,
        nonce,
    })
}

fn attribute(id: &[u8], value: &[u8]) -> Vec<u8> {
    der::sequence(&[&der::oid(id), &der::tlv(asn1::SET, value)])
}

/// The time stamp `token` over a signature, as it goes with the signature.
pub fn timestamp_attribute(token: &[u8]) -> Vec<u8> {
    attribute(oid::TIMESTAMP, token)
}

/// The attributes signed for `signed`, whose hash is `digest`, by the certificate whose
/// SHA-256 is `certificate`.
pub fn attributes(signed: Signed<'_>, digest: &[u8], certificate: &[u8]) -> Vec<Vec<u8>> {
    // (SHA-256 is what `SigningCertificateV2` means when it names no hash.)
    let named = der::sequence(&[&der::sequence(&[&der::sequence(&[&der::octets(
        certificate,
    )])])]);
    vec![
        attribute(oid::CONTENT_TYPE, &der::oid(signed.kind())),
        attribute(oid::MESSAGE_DIGEST, &der::octets(digest)),
        attribute(oid::SIGNING_CERTIFICATE_V2, &named),
    ]
}

/// A `SignedData` with one `signer` (a `SignerInfo`) over `signed`. `hash` is the signer's
/// hash algorithm.
pub fn signed_data(
    signed: Signed<'_>,
    hash: &[u8],
    certificates: Vec<Vec<u8>>,
    signer: &[u8],
) -> Vec<u8> {
    let (version, held) = match signed {
        Signed::Document => (1, Vec::new()),
        Signed::Timestamp(info) => (3, der::tlv(asn1::context(0), &der::octets(info))),
    };
    der::sequence(&[
        &der::oid(oid::SIGNED_DATA),
        &der::tlv(
            asn1::context(0),
            &der::sequence(&[
                &der::integer(version),
                &der::tlv(asn1::SET, hash),
                &der::sequence(&[&der::oid(signed.kind()), &held]),
                &der::set_of(asn1::context(0), certificates),
                &der::tlv(asn1::SET, signer),
            ]),
        ),
    ])
}

/// `None`: malformed.
fn read(data: &[u8]) -> Option<Result<SignedData, Problem>> {
    let mut info = Tlv::parse(data)
        .filter(|v| v.tag == asn1::SEQUENCE)?
        .children();
    if info.expect(asn1::OID)?.body != oid::SIGNED_DATA {
        return None;
    }
    let mut fields = info
        .expect(asn1::context(0))?
        .children()
        .expect(asn1::SEQUENCE)?
        .children();
    fields.expect(asn1::INTEGER)?;
    fields.expect(asn1::SET)?;
    let mut inside = fields.expect(asn1::SEQUENCE)?.children();
    let content_type = inside.expect(asn1::OID)?.body.to_vec();
    let content = match inside.take(asn1::context(0)) {
        Some(holder) => Some(holder.children().next()??.octets()?.into_owned()),
        None => None,
    };
    let mut certificates = Vec::new();
    if let Some(set) = fields.take(asn1::context(0)) {
        for c in set.children().all()? {
            // One that can't be read is left out: it may be one nothing needs.
            certificates.extend(Certificate::parse(c.raw));
        }
    }
    let _revocations = fields.take(asn1::context(1));
    let mut signer = fields
        .expect(asn1::SET)?
        .children()
        .expect(asn1::SEQUENCE)?
        .children();
    signer.expect(asn1::INTEGER)?;
    let id = signer.next()??;
    let id = if id.tag == asn1::SEQUENCE {
        let mut id = id.children();
        SignerId::Issued {
            issuer: id.expect(asn1::SEQUENCE)?.raw.to_vec(),
            serial: id.expect(asn1::INTEGER)?.body.to_vec(),
        }
    } else if id.tag == asn1::context_primitive(0) {
        SignerId::Key(id.body.to_vec())
    } else {
        return None;
    };
    let digest = Algorithm::read(signer.expect(asn1::SEQUENCE)?)?;
    let attributes = match signer.take(asn1::context(0)) {
        // They are signed as DER writes them, which open lengths are not.
        Some(a) if a.indefinite => return Some(Err(Problem::UnknownMethod)),
        // Signed as the SET they are, not under the tag they have here.
        Some(a) => {
            let mut set = a.raw.to_vec();
            set[0] = asn1::SET;
            Some(set)
        }
        None => None,
    };
    let algorithm = Algorithm::read(signer.expect(asn1::SEQUENCE)?)?;
    let signature = signer.expect(asn1::OCTET_STRING)?.octets()?.into_owned();
    let mut timestamp = None;
    if let Some(unsigned) = signer.take(asn1::context(1)) {
        for a in unsigned.children().all()? {
            let mut a = a.children();
            if a.expect(asn1::OID)?.body == oid::TIMESTAMP {
                timestamp = a
                    .expect(asn1::SET)?
                    .children()
                    .next()?
                    .map(|t| t.raw.to_vec());
            }
        }
    }
    Some(Ok(SignedData {
        content_type,
        content,
        certificates,
        signer: id,
        digest,
        attributes,
        algorithm,
        signature,
        timestamp,
    }))
}

#[derive(Default)]
struct Attributes<'a> {
    content_type: Option<&'a [u8]>,
    digest: Option<&'a [u8]>,
    signing_time: Option<i64>,
    /// The hash of the signer's certificate, and with what.
    certificate: Option<(Option<Hash>, &'a [u8])>,
}

impl<'a> Attributes<'a> {
    fn read(set: &'a [u8]) -> Option<Attributes<'a>> {
        let mut out = Attributes::default();
        for a in Tlv::parse(set)?.children().all()? {
            let mut a = a.children();
            let id = a.expect(asn1::OID)?.body;
            let mut values = a.expect(asn1::SET)?.children();
            let Some(value) = values.next()? else {
                continue;
            };
            // Written twice, an attribute could mean one thing here and another elsewhere.
            match id {
                oid::CONTENT_TYPE if out.content_type.is_none() => {
                    out.content_type = Some(value.body);
                }
                oid::MESSAGE_DIGEST if out.digest.is_none() => out.digest = Some(value.body),
                oid::CONTENT_TYPE | oid::MESSAGE_DIGEST => return None,
                oid::SIGNING_TIME => out.signing_time = value.time(),
                oid::SIGNING_CERTIFICATE | oid::SIGNING_CERTIFICATE_V2 => {
                    // The first certificate named is the signer's.
                    let mut first = value
                        .children()
                        .expect(asn1::SEQUENCE)?
                        .children()
                        .expect(asn1::SEQUENCE)?
                        .children();
                    let hash = if id == oid::SIGNING_CERTIFICATE {
                        Some(Hash::Sha1)
                    } else {
                        match first.take(asn1::SEQUENCE) {
                            Some(a) => Hash::from_oid(&Algorithm::read(a)?.oid),
                            None => Some(Hash::Sha256),
                        }
                    };
                    out.certificate = Some((hash, first.expect(asn1::OCTET_STRING)?.body));
                }
                _ => {}
            }
        }
        Some(out)
    }

    /// Whether `signer` is the certificate the attributes name, if they name one.
    fn names_certificate(&self, signer: &Certificate) -> bool {
        match self.certificate {
            Some((Some(hash), stated)) => hash.of(&signer.der) == stated,
            _ => true,
        }
    }
}
