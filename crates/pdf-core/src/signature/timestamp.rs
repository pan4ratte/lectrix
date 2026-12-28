//! Time stamps (RFC 3161, section 6.17, ADR 0054): a time server's word for when a signature
//! was made. It is sent a hash of the signature and nothing else.

use std::time::{Duration, Instant};

use ring::rand::{SecureRandom, SystemRandom};

use super::asn1::{self, Tlv};
use super::cms::{Problem, Timestamp};
use super::crypto::Hash;
use super::der;
use super::identity::SigningIdentity;
use super::web::{Http, Reach, Request, Web};
use crate::error::{Error, Result};

/// The most bytes a stamp may take in a document. Most have 3000 to 7000, with the server's
/// certificates.
pub(super) const ROOM: usize = 16 << 10;

/// How long to wait for the server.
const LONGEST: Duration = Duration::from_secs(10);

/// Has the server at `url` stamp `signature`, and checks the stamp.
pub(super) fn ask(url: &str, signature: &[u8]) -> Result<Vec<u8>> {
    let failed = |why: String| Error::TimeServer(why);
    let mut number = [0; 8];
    SystemRandom::new()
        .fill(&mut number)
        .map_err(|_| failed("no random number".into()))?;
    let answer = Http(Reach::Anywhere)
        .fetch(&Request {
            url,
            body: Some(("application/timestamp-query", &query(signature, &number))),
            most: 2 * ROOM,
            until: Instant::now() + LONGEST,
        })
        .map_err(|e| failed(e.0))?;
    let token = read(&answer).map_err(failed)?;
    let stamp = Timestamp::check(token, signature)
        .map_err(|e: Problem| failed(format!("its stamp doesn't hold: {e:?}")))?;
    let asked = der::unsigned(&number);
    let same = stamp.nonce.as_deref() == Tlv::parse(&asked).map(|n| n.body);
    if !same || stamp.weak || !stamp.authority.may_stamp_time() {
        return Err(failed("its stamp isn't one for this signature".into()));
    }
    if token.len() > ROOM {
        return Err(failed(format!("a stamp of {} bytes", token.len())));
    }
    Ok(token.to_vec())
}

/// `TimeStampReq`: the hash, a number of its own, and that the server's certificate is
/// wanted with the stamp.
fn query(signature: &[u8], number: &[u8]) -> Vec<u8> {
    der::sequence(&[
        &der::integer(1),
        &der::sequence(&[
            &der::algorithm(Hash::Sha256.oid(), &der::null()),
            &der::octets(&Hash::Sha256.of(signature)),
        ]),
        &der::unsigned(number),
        &der::tlv(asn1::BOOLEAN, &[0xff]),
    ])
}

/// The stamp in a `TimeStampResp`, or why there is none.
fn read(answer: &[u8]) -> std::result::Result<&[u8], String> {
    let parts = || {
        let mut parts = Tlv::parse(answer)
            .filter(|v| v.tag == asn1::SEQUENCE)?
            .children();
        let status = parts
            .expect(asn1::SEQUENCE)?
            .children()
            .expect(asn1::INTEGER)?
            .small()?;
        Some((status, parts.next()?))
    };
    match parts() {
        // 1: granted, with changes to what was asked for.
        Some((0 | 1, Some(token))) => Ok(token.raw),
        Some((status, _)) => Err(format!("it refused, with status {status}")),
        None => Err("its answer can't be read".into()),
    }
}

/// What a time server of `identity` answers `query` at `at`: for tests, which ask no real
/// one (`testgen::time_server`).
pub(crate) fn answer(query: &[u8], identity: &SigningIdentity, at: i64) -> Option<Vec<u8>> {
    let mut parts = Tlv::parse(query)?.children();
    parts.expect(asn1::INTEGER)?;
    let imprint = parts.expect(asn1::SEQUENCE)?.raw;
    let number = parts.take(asn1::INTEGER).map(|n| n.raw).unwrap_or_default();
    let info = der::sequence(&[
        &der::integer(1),
        // A policy of nobody's (2.25.1).
        &der::oid(&[0x69, 0x01]),
        imprint,
        &der::integer(1),
        &der::generalized_time(at),
        number,
    ]);
    let token = identity.time_stamp(&info).ok()?;
    Some(der::sequence(&[
        &der::sequence(&[&der::integer(0)]),
        &token,
    ]))
}
