//! Whether a certificate was withdrawn (revoked) by its issuer (section 6.17, ADR 0054):
//! asked of the issuer's server (OCSP, RFC 6960), else looked up in its list of withdrawn
//! certificates (CRL, RFC 5280). An answer counts only if the issuer signed it, or somebody
//! it had certified to answer, and if it is not out of date.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::asn1::{self, Reader, Tlv};
use super::crypto::{self, Algorithm, Hash, Outcome};
use super::der;
use super::web::{Request, Web};
use super::x509::{self, Certificate};

/// What is known of a certificate's withdrawal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Good,
    /// Withdrawn, and when (seconds since the Unix epoch).
    Withdrawn(i64),
    /// It has to be asked, which wasn't done.
    Pending,
    /// Nobody answered, or not with an answer that counts.
    NoAnswer,
    /// It has expired since, and its issuer says nothing of expired certificates.
    TooLate,
    /// The certificate names nobody to ask.
    NotOffered,
    /// The user doesn't want certificates looked up.
    Off,
}

/// Where [`Answer`]s come from.
pub trait Revocations {
    /// Whether `issuer` has withdrawn `certificate`, as known at `now`.
    fn answer(&self, certificate: &Certificate, issuer: &Certificate, now: i64) -> Answer;
}

/// Nothing is looked up.
pub struct Off;

impl Revocations for Off {
    fn answer(&self, _: &Certificate, _: &Certificate, _: i64) -> Answer {
        Answer::Off
    }
}

const MOST_OCSP: usize = 256 << 10;
/// Lists of large authorities have several megabytes.
const MOST_CRL: usize = 32 << 20;
/// The most addresses of a kind asked for one certificate.
const MOST_ADDRESSES: usize = 2;
/// How long looking up all the certificates of a document may take.
const LONGEST: Duration = Duration::from_secs(25);

/// How far clocks may differ.
const SKEW: i64 = 5 * 60;
/// How long an answer is kept at most, and one that doesn't say how long it holds.
const KEEP: i64 = 24 * 3600;
const KEEP_UNSAID: i64 = 3600;
/// How long not to ask again by itself after nobody answered.
const KEEP_NONE: i64 = 60;

/// The answers of issuers, asked for online and kept in memory until they are out of date.
/// Never on disk, where they would tell which documents were opened.
pub struct Online {
    web: Box<dyn Web>,
    known: Mutex<HashMap<Vec<u8>, (Answer, i64)>>,
}

impl Online {
    pub fn new(web: impl Web + 'static) -> Online {
        Online {
            web: Box::new(web),
            known: Mutex::default(),
        }
    }

    /// The answers that are known; for the rest [`Answer::Pending`].
    pub fn known(&self) -> impl Revocations + '_ {
        Known(self)
    }

    /// The answers, asked for where they aren't known.
    pub fn asking(&self) -> impl Revocations + '_ {
        Asking {
            online: self,
            until: Instant::now() + LONGEST,
            failed: Mutex::default(),
        }
    }

    fn kept(&self, key: &[u8], now: i64) -> Option<Answer> {
        let known = locked(&self.known);
        let (answer, until) = known.get(key)?;
        // (A clock set back would keep an answer for longer than it holds.)
        (now < *until && *until <= now + KEEP).then_some(*answer)
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn key(certificate: &Certificate, issuer: &Certificate) -> Vec<u8> {
    [certificate.fingerprint(), issuer.fingerprint()].concat()
}

fn offers_none(certificate: &Certificate) -> bool {
    certificate.ocsp.is_empty() && certificate.crls.is_empty()
}

struct Known<'a>(&'a Online);

impl Revocations for Known<'_> {
    fn answer(&self, certificate: &Certificate, issuer: &Certificate, now: i64) -> Answer {
        if offers_none(certificate) {
            return Answer::NotOffered;
        }
        self.0
            .kept(&key(certificate, issuer), now)
            .unwrap_or(Answer::Pending)
    }
}

struct Asking<'a> {
    online: &'a Online,
    until: Instant,
    /// Those nobody answered for, not asked for again in this check.
    failed: Mutex<HashSet<Vec<u8>>>,
}

impl Revocations for Asking<'_> {
    fn answer(&self, certificate: &Certificate, issuer: &Certificate, now: i64) -> Answer {
        if offers_none(certificate) {
            return Answer::NotOffered;
        }
        let key = key(certificate, issuer);
        if locked(&self.failed).contains(&key) {
            return Answer::NoAnswer;
        }
        // One nobody answered is asked for anew: the user may have come online.
        if let Some(answer) = self
            .online
            .kept(&key, now)
            .filter(|a| *a != Answer::NoAnswer)
        {
            return answer;
        }
        let (answer, until) = look_up(&*self.online.web, certificate, issuer, now, self.until);
        if answer == Answer::NoAnswer {
            locked(&self.failed).insert(key.clone());
        }
        locked(&self.online.known).insert(key, (answer, until));
        answer
    }
}

/// An answer that counts, and until when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Found {
    withdrawn: Option<i64>,
    until: i64,
    /// It tells of the certificate though that has expired.
    past_expiry: bool,
}

fn look_up(
    web: &dyn Web,
    certificate: &Certificate,
    issuer: &Certificate,
    now: i64,
    until: Instant,
) -> (Answer, i64) {
    let question = ocsp_request(certificate, issuer);
    let mut answered = false;
    let mut tries: Vec<(&str, bool)> = Vec::new();
    tries.extend(
        certificate
            .ocsp
            .iter()
            .take(MOST_ADDRESSES)
            .map(|u| (&**u, true)),
    );
    tries.extend(
        certificate
            .crls
            .iter()
            .take(MOST_ADDRESSES)
            .map(|u| (&**u, false)),
    );
    for (url, ocsp) in tries {
        if Instant::now() >= until {
            break;
        }
        let request = Request {
            url,
            body: ocsp.then_some(("application/ocsp-request", &question)),
            most: if ocsp { MOST_OCSP } else { MOST_CRL },
            until,
        };
        // (Why there is none is of no use to anyone but the log, which has no place here.)
        let Ok(bytes) = web.fetch(&request) else {
            continue;
        };
        answered = true;
        let found = if ocsp {
            read_ocsp(&bytes, certificate, issuer, now)
        } else {
            read_crl(&bytes, certificate, issuer, now)
        };
        match found {
            Some(found) if found.withdrawn.is_some() || found.past_expiry => {
                let answer = found.withdrawn.map_or(Answer::Good, Answer::Withdrawn);
                return (answer, found.until.min(now + KEEP));
            }
            // It says nothing of an expired certificate, though it seems to.
            _ => {}
        }
    }
    if answered && now > certificate.not_after {
        (Answer::TooLate, now + KEEP_UNSAID)
    } else {
        (Answer::NoAnswer, now + KEEP_NONE)
    }
}

/// `OCSPRequest` for one certificate. SHA-1 only names the issuer here, in the one way
/// every server knows.
fn ocsp_request(certificate: &Certificate, issuer: &Certificate) -> Vec<u8> {
    let id = der::sequence(&[
        &der::algorithm(crypto::oid::SHA1, &der::null()),
        &der::octets(&Hash::Sha1.of(&issuer.subject)),
        &der::octets(&Hash::Sha1.of(&issuer.key.bits)),
        &der::tlv(asn1::INTEGER, &certificate.serial),
    ]);
    // The request, in the list of them, in what could be signed, in the whole.
    der::sequence(&[&der::sequence(&[&der::sequence(&[&der::sequence(&[&id])])])])
}

/// `1.3.6.1.5.5.7.48.1`: 1 is the basic response, 6 the archive cutoff.
const OCSP_BASIC: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01, 0x01];
const ARCHIVE_CUTOFF: &[u8] = &[0x2b, 0x06, 0x01, 0x05, 0x05, 0x07, 0x30, 0x01, 0x06];
const ENUMERATED: u8 = 0x0a;

/// Whether an answer from `this` until `next` holds at `now`; until when it does.
fn holds(this: i64, next: Option<i64>, now: i64) -> Option<i64> {
    let until = next.unwrap_or(now + KEEP_UNSAID);
    let fresh = next.is_some() || now - this <= KEEP;
    (this <= now + SKEW && now <= until + SKEW && fresh).then_some(until)
}

/// What an `OCSPResponse` says of `certificate`, if it counts.
fn read_ocsp(
    response: &[u8],
    certificate: &Certificate,
    issuer: &Certificate,
    now: i64,
) -> Option<Found> {
    let mut parts = Tlv::parse(response)
        .filter(|v| v.tag == asn1::SEQUENCE)?
        .children();
    // 0: successful; anything else has no answer in it.
    if parts.expect(ENUMERATED)?.body != [0] {
        return None;
    }
    let mut inside = parts
        .expect(asn1::context(0))?
        .children()
        .expect(asn1::SEQUENCE)?
        .children();
    if inside.expect(asn1::OID)?.body != OCSP_BASIC {
        return None;
    }
    let basic = inside.expect(asn1::OCTET_STRING)?.body;
    let mut basic = Tlv::parse(basic)?.children();
    let data = basic.expect(asn1::SEQUENCE)?;
    let algorithm = Algorithm::read(basic.expect(asn1::SEQUENCE)?)?;
    let signature = basic.expect(asn1::BIT_STRING)?.bits()?;
    let mut answerers = vec![issuer.clone()];
    if let Some(list) = basic.take(asn1::context(0)) {
        let list = list.children().expect(asn1::SEQUENCE)?.children().all()?;
        answerers.extend(
            list.iter()
                .take(8)
                .filter_map(|c| Certificate::parse(c.raw))
                .filter(|c| c.may_answer_for_issuer() && c.valid_at(now) && c.issued_by(issuer, 0)),
        );
    }
    if !answerers
        .iter()
        .any(|c| signed_by(c, &algorithm, data.raw, signature))
    {
        return None;
    }

    let mut fields = data.children();
    let _version = fields.take(asn1::context(0));
    let _who = fields.next()??;
    fields.expect(asn1::GENERALIZED_TIME)?;
    for single in fields.expect(asn1::SEQUENCE)?.children().all()? {
        let mut single = single.children();
        if !names(single.expect(asn1::SEQUENCE)?, certificate, issuer)? {
            continue;
        }
        let status = single.next()??;
        let this = single.expect(asn1::GENERALIZED_TIME)?.time()?;
        let next = match single.take(asn1::context(0)) {
            Some(next) => Some(next.children().next()??.time()?),
            None => None,
        };
        let until = holds(this, next, now)?;
        let withdrawn = match status.tag {
            t if t == asn1::context_primitive(0) => None,
            t if t == asn1::context(1) => {
                Some(status.children().expect(asn1::GENERALIZED_TIME)?.time()?)
            }
            // The server doesn't know the certificate.
            _ => return None,
        };
        let mut cutoff = None;
        if let Some(extensions) = single.take(asn1::context(1)) {
            each_extension(extensions, |id, _, value| {
                if id == ARCHIVE_CUTOFF {
                    cutoff = Tlv::parse(value).and_then(|t| t.time());
                }
                Some(())
            })?;
        }
        return Some(Found {
            withdrawn,
            until,
            past_expiry: now <= certificate.not_after
                || cutoff.unwrap_or(this) <= certificate.not_after,
        });
    }
    None
}

/// Whether a `CertID` is `certificate`'s.
fn names(id: Tlv<'_>, certificate: &Certificate, issuer: &Certificate) -> Option<bool> {
    let mut id = id.children();
    let Some(hash) = Hash::from_oid(&Algorithm::read(id.expect(asn1::SEQUENCE)?)?.oid) else {
        return Some(false);
    };
    let name = id.expect(asn1::OCTET_STRING)?.body;
    let key = id.expect(asn1::OCTET_STRING)?.body;
    let serial = id.expect(asn1::INTEGER)?.body;
    Some(
        serial == certificate.serial
            && name == hash.of(&issuer.subject)
            && key == hash.of(&issuer.key.bits),
    )
}

/// Whether `by` signed `data`, not through SHA-1, with which signatures can be forged.
fn signed_by(by: &Certificate, algorithm: &Algorithm, data: &[u8], signature: &[u8]) -> bool {
    crypto::hash_of(algorithm, None) != Some(Hash::Sha1)
        && crypto::verify(algorithm, None, &by.key, data, signature) == Outcome::Good
}

/// Gives `each` the extensions in `holder` (an `[n]` around their list): identifier,
/// whether it is critical, and value. `None` from it ends the reading.
fn each_extension(
    holder: Tlv<'_>,
    mut each: impl FnMut(&[u8], bool, &[u8]) -> Option<()>,
) -> Option<()> {
    for extension in holder.children().expect(asn1::SEQUENCE)?.children().all()? {
        let mut parts = extension.children();
        let id = parts.expect(asn1::OID)?.body;
        let critical = parts.take(asn1::BOOLEAN).is_some_and(|b| b.body != [0]);
        each(id, critical, parts.expect(asn1::OCTET_STRING)?.body)?;
    }
    Some(())
}

/// What a `CertificateList` says of `certificate`, if it counts.
fn read_crl(
    list: &[u8],
    certificate: &Certificate,
    issuer: &Certificate,
    now: i64,
) -> Option<Found> {
    let mut parts = Tlv::parse(list)
        .filter(|v| v.tag == asn1::SEQUENCE)?
        .children();
    let data = parts.expect(asn1::SEQUENCE)?;
    let algorithm = Algorithm::read(parts.expect(asn1::SEQUENCE)?)?;
    let signature = parts.expect(asn1::BIT_STRING)?.bits()?;
    let mut fields = data.children();
    let _version = fields.take(asn1::INTEGER);
    let _algorithm = fields.expect(asn1::SEQUENCE)?;
    if fields.expect(asn1::SEQUENCE)?.raw != issuer.subject || !issuer.may_sign_lists() {
        return None;
    }
    let this = fields.next()??.time()?;
    let mut next = None;
    let mut entries: Option<Reader<'_>> = None;
    let mut covers = None;
    while let Some(field) = fields.next()? {
        match field.tag {
            asn1::UTC_TIME | asn1::GENERALIZED_TIME => next = Some(field.time()?),
            asn1::SEQUENCE => entries = Some(field.children()),
            t if t == asn1::context(0) => each_extension(field, |id, critical, value| {
                match id {
                    // What the list is about: it must be about this certificate.
                    [0x55, 0x1d, 0x1c] => about(value, certificate)?,
                    // It lists expired certificates too, those that expired after this.
                    [0x55, 0x1d, 0x3c] => covers = Tlv::parse(value).and_then(|t| t.time()),
                    // Only the changes to another list (2.5.29.27), or something unknown.
                    _ if critical => return None,
                    _ => {}
                }
                Some(())
            })?,
            _ => return None,
        }
    }
    let until = holds(this, next, now)?;
    if !signed_by(issuer, &algorithm, data.raw, signature) {
        return None;
    }
    let mut withdrawn = None;
    if let Some(mut entries) = entries {
        while let Some(entry) = entries.next()? {
            let mut entry = entry.children();
            if entry.expect(asn1::INTEGER)?.body == certificate.serial {
                withdrawn = Some(entry.next()??.time()?);
                break;
            }
        }
    }
    Some(Found {
        withdrawn,
        until,
        past_expiry: now <= certificate.not_after
            || covers.unwrap_or(this) <= certificate.not_after,
    })
}

/// Reads `IssuingDistributionPoint`; `None` if the list isn't one that would have
/// `certificate` on it. It came over an open connection: an issuer's list of other
/// certificates, put in its place, would seem to clear this one.
fn about(value: &[u8], certificate: &Certificate) -> Option<()> {
    for part in Tlv::parse(value)?.children().all()? {
        let set = part.body != [0];
        match part.tag & 0x1f {
            0 => {
                let addresses = x509::point_addresses(part)?;
                if !addresses.iter().any(|a| certificate.crls.contains(a)) {
                    return None;
                }
            }
            // Only of certificates that issue none, or only of those that do.
            1 if set && certificate.is_authority() => return None,
            2 if set && !certificate.is_authority() => return None,
            1 | 2 => {}
            // For some reasons only; of other issuers; of attributes.
            _ if set => return None,
            _ => {}
        }
    }
    Some(())
}
