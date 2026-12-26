//! A small reader of ASN.1 as signatures and certificates write it: DER, and the parts of
//! BER old signing software used (indefinite lengths, strings in pieces). It hands out
//! slices of the bytes as they are in the file, which is what a signature is made over.
//!
//! Everything it reads comes from files nobody vouches for: a length that doesn't fit, or
//! nesting past [`MAX_DEPTH`], reads as `None`.

use std::borrow::Cow;

pub const BOOLEAN: u8 = 0x01;
pub const INTEGER: u8 = 0x02;
pub const BIT_STRING: u8 = 0x03;
pub const OCTET_STRING: u8 = 0x04;
pub const OID: u8 = 0x06;
pub const UTC_TIME: u8 = 0x17;
pub const GENERALIZED_TIME: u8 = 0x18;
pub const SEQUENCE: u8 = 0x30;
pub const SET: u8 = 0x31;
/// The bit of a tag that says its value is made of other values.
const CONSTRUCTED: u8 = 0x20;

const MAX_DEPTH: usize = 32;

/// `[n]`, holding other values.
pub const fn context(n: u8) -> u8 {
    0xa0 | n
}

/// `[n]`, holding plain bytes.
pub const fn context_primitive(n: u8) -> u8 {
    0x80 | n
}

/// One value.
#[derive(Debug, Clone, Copy)]
pub struct Tlv<'a> {
    pub tag: u8,
    /// All of it: tag, length and value.
    pub raw: &'a [u8],
    /// The value.
    pub body: &'a [u8],
    /// Its length was left open (BER).
    pub indefinite: bool,
}

impl<'a> Tlv<'a> {
    /// The first value of `data`, whatever follows it.
    pub fn parse(data: &'a [u8]) -> Option<Tlv<'a>> {
        parse(data, 0)
    }

    /// The values inside.
    pub fn children(&self) -> Reader<'a> {
        Reader { data: self.body }
    }

    /// The bytes of an octet string, joined if it is written in pieces.
    pub fn octets(&self) -> Option<Cow<'a, [u8]>> {
        self.octets_at(0)
    }

    fn octets_at(&self, depth: usize) -> Option<Cow<'a, [u8]>> {
        if self.tag & CONSTRUCTED == 0 {
            return Some(Cow::Borrowed(self.body));
        }
        if depth > MAX_DEPTH {
            return None;
        }
        let mut out = Vec::new();
        let mut pieces = self.children();
        while let Some(piece) = pieces.next()? {
            if piece.tag & !CONSTRUCTED != OCTET_STRING {
                return None;
            }
            out.extend_from_slice(&piece.octets_at(depth + 1)?);
        }
        Some(Cow::Owned(out))
    }

    /// The bits of a bit string of whole bytes.
    pub fn bits(&self) -> Option<&'a [u8]> {
        match (self.tag, self.body.split_first()?) {
            (BIT_STRING, (0, bits)) => Some(bits),
            _ => None,
        }
    }

    /// A small number that is not negative.
    pub fn small(&self) -> Option<u32> {
        if self.tag != INTEGER || self.body.is_empty() || self.body[0] & 0x80 != 0 {
            return None;
        }
        let digits = match self.body {
            [0, rest @ ..] => rest,
            all => all,
        };
        (digits.len() <= 4).then(|| digits.iter().fold(0, |n, &b| (n << 8) | u32::from(b)))
    }

    /// A time, in seconds since the Unix epoch.
    pub fn time(&self) -> Option<i64> {
        let text = std::str::from_utf8(self.body).ok()?;
        match self.tag {
            UTC_TIME => {
                let year: i64 = text.get(..2)?.parse().ok()?;
                let century = if year < 50 { 2000 } else { 1900 };
                time_after_year(century + year, text.get(2..)?)
            }
            GENERALIZED_TIME => time_after_year(text.get(..4)?.parse().ok()?, text.get(4..)?),
            _ => None,
        }
    }
}

fn parse(data: &[u8], depth: usize) -> Option<Tlv<'_>> {
    if depth > MAX_DEPTH {
        return None;
    }
    let (&tag, rest) = data.split_first()?;
    // Tags of more than one byte are in nothing read here.
    if tag & 0x1f == 0x1f {
        return None;
    }
    let (&first, rest) = rest.split_first()?;
    let (header, len) = match first {
        0x80 => {
            if tag & CONSTRUCTED == 0 {
                return None;
            }
            // Up to the end mark, two zero bytes where a value would start.
            let mut at = 0;
            loop {
                let left = rest.get(at..)?;
                if left.starts_with(&[0, 0]) {
                    return Some(Tlv {
                        tag,
                        raw: &data[..2 + at + 2],
                        body: &rest[..at],
                        indefinite: true,
                    });
                }
                at += parse(left, depth + 1)?.raw.len();
            }
        }
        n if n < 0x80 => (2, usize::from(n)),
        n => {
            let bytes = usize::from(n & 0x7f);
            if bytes > 4 {
                return None;
            }
            let len = rest
                .get(..bytes)?
                .iter()
                .fold(0usize, |n, &b| (n << 8) | usize::from(b));
            (2 + bytes, len)
        }
    };
    let end = header.checked_add(len)?;
    Some(Tlv {
        tag,
        raw: data.get(..end)?,
        body: &data[header..end],
        indefinite: false,
    })
}

/// Values one after another. `None` from its methods means the bytes are malformed.
#[derive(Debug, Clone, Copy)]
pub struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    /// The next value, `Some(None)` at the end.
    #[allow(clippy::should_implement_trait, clippy::option_option)]
    pub fn next(&mut self) -> Option<Option<Tlv<'a>>> {
        if self.data.is_empty() {
            return Some(None);
        }
        let value = Tlv::parse(self.data)?;
        self.data = &self.data[value.raw.len()..];
        Some(Some(value))
    }

    /// The next value, which must have this tag.
    pub fn expect(&mut self, tag: u8) -> Option<Tlv<'a>> {
        self.next()?.filter(|v| v.tag == tag)
    }

    /// The next value if it has this tag; else nothing is taken.
    pub fn take(&mut self, tag: u8) -> Option<Tlv<'a>> {
        (self.data.first() == Some(&tag))
            .then(|| self.expect(tag))
            .flatten()
    }

    /// Every value left.
    pub fn all(mut self) -> Option<Vec<Tlv<'a>>> {
        let mut out = Vec::new();
        while let Some(value) = self.next()? {
            out.push(value);
        }
        Some(out)
    }
}

/// `MMDDhhmm[ss[.fraction]]` with `Z` or an offset.
fn time_after_year(year: i64, text: &str) -> Option<i64> {
    let two = |at: usize| -> Option<i64> {
        let s = text.get(at..at + 2)?;
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse().ok())
            .flatten()
    };
    let (month, day, hour, minute) = (two(0)?, two(2)?, two(4)?, two(6)?);
    let (second, mut rest) = match two(8) {
        Some(s) => (s, text.get(10..)?),
        None => (0, text.get(8..)?),
    };
    if let Some(fraction) = rest.strip_prefix(['.', ',']) {
        rest = fraction.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset = match rest.as_bytes() {
        [] | [b'Z'] => 0,
        [sign @ (b'+' | b'-'), digits @ ..]
            if digits.len() == 4 && digits.iter().all(u8::is_ascii_digit) =>
        {
            let n = |i: usize| i64::from(digits[i] - b'0');
            let seconds = (n(0) * 10 + n(1)) * 3600 + (n(2) * 10 + n(3)) * 60;
            if *sign == b'+' { seconds } else { -seconds }
        }
        _ => return None,
    };
    unix_time(year, month, day, hour, minute, second).map(|t| t - offset)
}

/// Seconds since the Unix epoch of a moment in UTC.
pub fn unix_time(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
) -> Option<i64> {
    let valid = (0..=9999).contains(&year)
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && (0..=23).contains(&hour)
        && (0..=59).contains(&minute)
        && (0..=60).contains(&second);
    if !valid {
        return None;
    }
    // Days from the civil calendar, years counted from March (Howard Hinnant's method).
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = of_era * 365 + of_era / 4 - of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_values_and_refuses_what_does_not_fit() {
        let v = Tlv::parse(&[0x30, 0x03, 0x02, 0x01, 0x05, 0xff]).unwrap();
        assert_eq!((v.tag, v.raw.len()), (SEQUENCE, 5));
        assert_eq!(v.children().expect(INTEGER).unwrap().small(), Some(5));
        // A length past the end, a huge one, a tag of two bytes, nothing at all.
        assert!(Tlv::parse(&[0x30, 0x04, 0x02, 0x01, 0x05]).is_none());
        assert!(Tlv::parse(&[0x04, 0x84, 0xff, 0xff, 0xff, 0xff, 0]).is_none());
        assert!(Tlv::parse(&[0x1f, 0x81, 0x01, 0x00]).is_none());
        assert!(Tlv::parse(&[]).is_none());
    }

    #[test]
    fn reads_open_lengths_and_strings_in_pieces() {
        let data = [
            0x24, 0x80, 0x04, 0x02, 1, 2, 0x04, 0x01, 3, 0, 0, /* after it */ 9,
        ];
        let v = Tlv::parse(&data).unwrap();
        assert!(v.indefinite);
        assert_eq!(v.raw.len(), 11);
        assert_eq!(v.octets().unwrap().as_ref(), &[1, 2, 3]);
        // No end mark.
        assert!(Tlv::parse(&data[..9]).is_none());
    }

    #[test]
    fn deep_nesting_ends() {
        let mut data = [0x30, 0x80].repeat(10_000);
        data.extend([0, 0].repeat(10_000));
        assert!(Tlv::parse(&data).is_none());
    }

    #[test]
    fn reads_times() {
        let time = |tag, s: &str| {
            let mut data = vec![tag, u8::try_from(s.len()).unwrap()];
            data.extend(s.as_bytes());
            Tlv::parse(&data).unwrap().time()
        };
        assert_eq!(time(UTC_TIME, "700101000000Z"), Some(0));
        assert_eq!(time(UTC_TIME, "261226120000Z"), Some(1_798_286_400));
        assert_eq!(time(UTC_TIME, "2612261200Z"), Some(1_798_286_400));
        assert_eq!(time(UTC_TIME, "261226140000+0200"), Some(1_798_286_400));
        assert_eq!(
            time(GENERALIZED_TIME, "20261226120000.25Z"),
            Some(1_798_286_400)
        );
        assert_eq!(time(GENERALIZED_TIME, "20000229000000Z"), Some(951_782_400));
        assert_eq!(time(UTC_TIME, "261326120000Z"), None);
        assert_eq!(time(UTC_TIME, "né"), None);
    }
}
