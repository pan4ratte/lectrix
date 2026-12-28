//! A small writer of DER: what signatures, certificates and certificate files are made of.
//! `asn1.rs` reads it back.

use super::asn1;

/// A value of `tag` holding `body`.
pub fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 6);
    out.push(tag);
    if body.len() < 0x80 {
        out.push(body.len() as u8);
    } else {
        let len = body.len().to_be_bytes();
        let first = len.iter().position(|&b| b != 0).unwrap_or(len.len() - 1);
        out.push(0x80 | (len.len() - first) as u8);
        out.extend_from_slice(&len[first..]);
    }
    out.extend_from_slice(body);
    out
}

pub fn sequence(parts: &[&[u8]]) -> Vec<u8> {
    tlv(asn1::SEQUENCE, &parts.concat())
}

/// The values of a `SET OF`, in the order DER gives them, under `tag` (a SET, or the
/// `[n]` it is written under).
pub fn set_of(tag: u8, mut parts: Vec<Vec<u8>>) -> Vec<u8> {
    parts.sort();
    tlv(tag, &parts.concat())
}

pub fn oid(body: &[u8]) -> Vec<u8> {
    tlv(asn1::OID, body)
}

pub fn octets(body: &[u8]) -> Vec<u8> {
    tlv(asn1::OCTET_STRING, body)
}

/// A bit string of whole bytes.
pub fn bits(body: &[u8]) -> Vec<u8> {
    tlv(asn1::BIT_STRING, &[&[0], body].concat())
}

pub fn null() -> Vec<u8> {
    vec![0x05, 0x00]
}

/// A number that is not negative.
pub fn integer(value: u32) -> Vec<u8> {
    unsigned(&value.to_be_bytes())
}

/// A number that is not negative, from its bytes.
pub fn unsigned(bytes: &[u8]) -> Vec<u8> {
    let first = bytes
        .iter()
        .position(|&b| b != 0)
        .unwrap_or(bytes.len().saturating_sub(1));
    let digits = &bytes[first..];
    if digits.first().is_none_or(|b| b & 0x80 != 0) {
        tlv(asn1::INTEGER, &[&[0], digits].concat())
    } else {
        tlv(asn1::INTEGER, digits)
    }
}

/// `AlgorithmIdentifier`: `params` whole, empty for none.
pub fn algorithm(id: &[u8], params: &[u8]) -> Vec<u8> {
    sequence(&[&oid(id), params])
}

/// A moment (seconds since the Unix epoch) as certificates write it: `UTCTime` up to 2049,
/// `GeneralizedTime` after it (RFC 5280, 4.1.2.5).
pub fn time(at: i64) -> Vec<u8> {
    let digits = digits(at);
    if ("1950".."2050").contains(&&digits[..4]) {
        tlv(asn1::UTC_TIME, format!("{}Z", &digits[2..]).as_bytes())
    } else {
        generalized_time(at)
    }
}

/// A moment as `GeneralizedTime`, whenever it is.
pub fn generalized_time(at: i64) -> Vec<u8> {
    tlv(
        asn1::GENERALIZED_TIME,
        format!("{}Z", digits(at)).as_bytes(),
    )
}

/// `YYYYMMDDHHmmSS`, in UTC.
fn digits(at: i64) -> String {
    // `D:YYYYMMDDHHmmSS+00'00'`
    let date = crate::annot::meta::pdf_date_at(at, 0);
    date.get(2..16).unwrap_or("19700101000000").to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signature::asn1::Tlv;

    #[test]
    fn lengths_and_numbers_read_back() {
        for len in [0, 1, 0x7f, 0x80, 0xff, 0x100, 70_000] {
            let value = octets(&vec![7; len]);
            let read = Tlv::parse(&value).unwrap();
            assert_eq!((read.body.len(), read.raw.len()), (len, value.len()));
        }
        for n in [0, 1, 0x7f, 0x80, 0xffff, u32::MAX] {
            assert_eq!(Tlv::parse(&integer(n)).unwrap().small(), Some(n));
        }
        assert_eq!(integer(0), [2, 1, 0]);
        assert_eq!(integer(0x80), [2, 2, 0, 0x80]);
        assert_eq!(unsigned(&[0, 0, 5]), [2, 1, 5]);
    }

    #[test]
    fn times_read_back() {
        for at in [
            0,
            1_798_286_400,
            2_524_607_999,
            2_524_608_000,
            4_102_444_800,
        ] {
            assert_eq!(Tlv::parse(&time(at)).unwrap().time(), Some(at));
        }
        assert_eq!(time(2_524_607_999)[0], asn1::UTC_TIME);
        assert_eq!(time(2_524_608_000)[0], asn1::GENERALIZED_TIME);
    }

    #[test]
    fn sets_are_in_order() {
        let set = set_of(asn1::SET, vec![integer(300), integer(2), integer(1)]);
        assert_eq!(set, [0x31, 10, 2, 1, 1, 2, 1, 2, 2, 2, 1, 44]);
    }
}
