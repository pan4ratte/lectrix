//! Certificate files (PFX or P12, PKCS #12): a certificate with its private key, behind a
//! password. Read as every program of the last decades wrote them, and written with
//! today's encryption (ADR 0052).

use ring::rand::{SecureRandom, SystemRandom};
use ring::{hmac, pbkdf2};
use zeroize::Zeroizing;

use super::asn1::{self, Tlv};
use super::crypto::{Algorithm, Hash, oid as hashes};
use super::der;
use super::identity::Problem;
use super::x509::Certificate;
use crate::ffi::aes_cbc;

mod oid {
    /// PKCS #7: plain and encrypted content.
    pub const DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x01];
    pub const ENCRYPTED_DATA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x06];
    /// The kinds of bag: `1.2.840.113549.1.12.10.1`, then 1 a key, 2 an encrypted key, 3 a
    /// certificate, 6 more bags.
    pub const BAG: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x0c, 0x0a, 0x01];
    /// `1.2.840.113549.1.9`: 20 a name for people, 21 what pairs a key and a certificate,
    /// 22.1 an X.509 certificate.
    pub const PKCS9: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09];
    pub const X509: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x16, 0x01];
    /// PKCS #12's own encryption: `1.2.840.113549.1.12.1`, then 3 and 4 triple DES with
    /// three and two keys, 5 and 6 RC2 with 128 and 40 bits.
    pub const OLD_PBE: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x0c, 0x01];
    /// PKCS #5: 12 PBKDF2, 13 PBES2.
    pub const PBKDF2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0c];
    pub const PBES2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0d];
    /// `1.2.840.113549.2`: 7 HMAC with SHA-1, 9 to 11 with SHA-256, SHA-384 and SHA-512.
    pub const HMAC: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x02];
    pub const TRIPLE_DES: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x03, 0x07];
    /// AES in CBC mode: `2.16.840.1.101.3.4.1`, then 2, 22 and 42 for 128, 192 and 256 bits.
    pub const AES: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x01];
}

/// The most rounds a file may ask for when its key is made from the password. More would
/// only keep Lectrix busy: the strictest programs write under a million.
const MAX_ROUNDS: u32 = 10_000_000;

/// The rounds Lectrix writes. .NET refuses a file with more than 300,000 at a time, or a
/// million in all.
const ROUNDS: u32 = 200_000;

/// What a certificate file holds.
pub struct Contents {
    /// Private keys, as PKCS #8 writes them.
    pub keys: Vec<Zeroizing<Vec<u8>>>,
    pub certificates: Vec<Certificate>,
}

/// Whether `data` looks like a certificate file, whatever its password.
pub fn is_one(data: &[u8]) -> bool {
    parse(data).is_some()
}

struct File<'a> {
    safe: std::borrow::Cow<'a, [u8]>,
    mac: Option<Mac<'a>>,
}

struct Mac<'a> {
    /// `None` for a method Lectrix doesn't know: then only the encryption tells whether the
    /// password is right.
    hash: Option<Hash>,
    digest: &'a [u8],
    salt: &'a [u8],
    rounds: u32,
}

fn parse(data: &[u8]) -> Option<File<'_>> {
    let mut parts = Tlv::parse(data)
        .filter(|v| v.tag == asn1::SEQUENCE)?
        .children();
    if parts.expect(asn1::INTEGER)?.small()? != 3 {
        return None;
    }
    let mut info = parts.expect(asn1::SEQUENCE)?.children();
    // (A file signed with a key in place of a password is not one people have.)
    if info.expect(asn1::OID)?.body != oid::DATA {
        return None;
    }
    let safe = info
        .expect(asn1::context(0))?
        .children()
        .next()??
        .octets()?;
    let mac = match parts.take(asn1::SEQUENCE) {
        Some(mac) => {
            let mut mac = mac.children();
            let mut info = mac.expect(asn1::SEQUENCE)?.children();
            let hash = Algorithm::read(info.expect(asn1::SEQUENCE)?)?;
            Some(Mac {
                hash: Hash::from_oid(&hash.oid),
                digest: info.expect(asn1::OCTET_STRING)?.body,
                salt: mac.expect(asn1::OCTET_STRING)?.body,
                rounds: mac
                    .take(asn1::INTEGER)
                    .map_or(Some(1), |rounds| rounds.small())?,
            })
        }
        None => None,
    };
    Some(File { safe, mac })
}

/// Reads a certificate file with its password.
pub fn read(data: &[u8], password: &str) -> Result<Contents, Problem> {
    let file = parse(data).ok_or(Problem::NotCertificateFile)?;
    // An empty password is written as an empty text, or as none at all.
    let mut forms = vec![bmp(password)];
    if password.is_empty() {
        forms.push(Zeroizing::new(Vec::new()));
    }
    let mut proven = false;
    if let Some(mac) = &file.mac
        && let Some(hash) = mac.hash
    {
        if mac.rounds > MAX_ROUNDS {
            return Err(Problem::UnsupportedProtection);
        }
        forms.retain(|form| {
            let key = derive(hash, 3, form, mac.salt, mac.rounds, mac.digest.len());
            hmac::verify(&hmac_key(hash, &key), &file.safe, mac.digest).is_ok()
        });
        if forms.is_empty() {
            return Err(Problem::WrongPassword);
        }
        proven = true;
    }
    let mut problem = Problem::WrongPassword;
    for form in &forms {
        let password = Password {
            text: password,
            bmp: form,
        };
        let mut out = Contents {
            keys: Vec::new(),
            certificates: Vec::new(),
        };
        match read_safe(&file.safe, &password, &mut out) {
            Ok(()) => return Ok(out),
            // With the password known to be right, what doesn't decrypt is damaged.
            Err(Problem::WrongPassword) if proven => problem = Problem::NotCertificateFile,
            Err(e) => problem = e,
        }
    }
    Err(problem)
}

struct Password<'a> {
    text: &'a str,
    bmp: &'a [u8],
}

fn read_safe(safe: &[u8], password: &Password<'_>, out: &mut Contents) -> Result<(), Problem> {
    const BAD: Problem = Problem::NotCertificateFile;
    for info in Tlv::parse(safe)
        .and_then(|s| s.children().all())
        .ok_or(BAD)?
    {
        let mut info = info.children();
        let kind = info.expect(asn1::OID).ok_or(BAD)?.body;
        let content = info
            .expect(asn1::context(0))
            .and_then(|c| c.children().next()?)
            .ok_or(BAD)?;
        match kind {
            oid::DATA => {
                let bags = Zeroizing::new(content.octets().ok_or(BAD)?.into_owned());
                read_bags(&bags, password, out, 0)?;
            }
            oid::ENCRYPTED_DATA => {
                let mut fields = content.children();
                fields.expect(asn1::INTEGER).ok_or(BAD)?;
                let mut inside = fields.expect(asn1::SEQUENCE).ok_or(BAD)?.children();
                inside.expect(asn1::OID).ok_or(BAD)?;
                let method = inside
                    .expect(asn1::SEQUENCE)
                    .and_then(Algorithm::read)
                    .ok_or(BAD)?;
                let data = inside
                    .next()
                    .flatten()
                    .and_then(|c| c.octets())
                    .ok_or(BAD)?;
                let bags = decrypt(&method, password, &data)?;
                read_bags(&bags, password, out, 0)?;
            }
            // (Content encrypted for a key in place of a password.)
            _ => return Err(Problem::UnsupportedProtection),
        }
    }
    Ok(())
}

fn read_bags(
    data: &[u8],
    password: &Password<'_>,
    out: &mut Contents,
    depth: usize,
) -> Result<(), Problem> {
    // Decrypted with a wrong password, it is hardly ever a sequence.
    let bags = Tlv::parse(data)
        .filter(|v| v.tag == asn1::SEQUENCE)
        .and_then(|v| v.children().all())
        .ok_or(Problem::WrongPassword)?;
    for bag in bags {
        const BAD: Problem = Problem::NotCertificateFile;
        let mut parts = bag.children();
        let kind = parts.expect(asn1::OID).ok_or(BAD)?.body;
        let value = parts
            .expect(asn1::context(0))
            .and_then(|c| c.children().next()?)
            .ok_or(BAD)?;
        match kind.strip_prefix(oid::BAG) {
            Some([1]) => out.keys.push(Zeroizing::new(value.raw.to_vec())),
            Some([2]) => {
                let mut parts = value.children();
                let method = parts
                    .expect(asn1::SEQUENCE)
                    .and_then(Algorithm::read)
                    .ok_or(BAD)?;
                let data = parts.next().flatten().and_then(|d| d.octets()).ok_or(BAD)?;
                out.keys.push(decrypt(&method, password, &data)?);
            }
            Some([3]) => {
                let mut parts = value.children();
                let kind = parts.expect(asn1::OID).ok_or(BAD)?.body;
                let der = parts
                    .expect(asn1::context(0))
                    .and_then(|c| c.children().next()?)
                    .and_then(|c| c.octets())
                    .ok_or(BAD)?;
                if kind == oid::X509 {
                    // One that can't be read is left out: it may be one nothing needs.
                    out.certificates.extend(Certificate::parse(&der));
                }
            }
            Some([6]) if depth < 8 => read_bags(value.raw, password, out, depth + 1)?,
            _ => {}
        }
    }
    Ok(())
}

/// Decrypts `data`, as `method` says it was encrypted.
fn decrypt(
    method: &Algorithm,
    password: &Password<'_>,
    data: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Problem> {
    let out = if method.oid == oid::PBES2 {
        decrypt_pbes2(&method.params, password, data)?
    } else {
        decrypt_old(method, password, data)?
    };
    // The last bytes say how many were added to fill a block: each holds their number.
    let mut out = Zeroizing::new(out.ok_or(Problem::NotCertificateFile)?);
    let added = usize::from(out.last().copied().unwrap_or(0));
    let ok = (1..=16).contains(&added)
        && added <= out.len()
        && out[out.len() - added..]
            .iter()
            .all(|&b| usize::from(b) == added);
    if !ok {
        return Err(Problem::WrongPassword);
    }
    let len = out.len() - added;
    out.truncate(len);
    Ok(out)
}

/// PKCS #12's own methods (RFC 7292, appendix C): all of them with SHA-1.
fn decrypt_old(
    method: &Algorithm,
    password: &Password<'_>,
    data: &[u8],
) -> Result<Option<Vec<u8>>, Problem> {
    use Cipher::{Rc2, TripleDes};
    let (cipher, key) = match method.oid.strip_prefix(oid::OLD_PBE) {
        Some([3]) => (TripleDes, 24),
        Some([4]) => (TripleDes, 16),
        Some([5]) => (Rc2, 16),
        Some([6]) => (Rc2, 5),
        _ => return Err(Problem::UnsupportedProtection),
    };
    let (salt, rounds) = (|| {
        let mut params = Tlv::parse(&method.params)?.children();
        Some((
            params.expect(asn1::OCTET_STRING)?.body,
            params.expect(asn1::INTEGER)?.small()?,
        ))
    })()
    .ok_or(Problem::NotCertificateFile)?;
    if rounds > MAX_ROUNDS {
        return Err(Problem::UnsupportedProtection);
    }
    let mut key = derive(Hash::Sha1, 1, password.bmp, salt, rounds, key);
    if key.len() == 16 && matches!(cipher, TripleDes) {
        // Two keys: the first is used again as the third.
        let again = key[..8].to_vec();
        key.extend_from_slice(&again);
    }
    let iv = derive(Hash::Sha1, 2, password.bmp, salt, rounds, 8);
    Ok(old_cbc(cipher, &key, &iv, data))
}

/// PBES2 (RFC 8018): a key made by PBKDF2, then AES or triple DES.
fn decrypt_pbes2(
    params: &[u8],
    password: &Password<'_>,
    data: &[u8],
) -> Result<Option<Vec<u8>>, Problem> {
    const BAD: Problem = Problem::NotCertificateFile;
    let mut parts = Tlv::parse(params).ok_or(BAD)?.children();
    let mut read = || parts.expect(asn1::SEQUENCE).and_then(Algorithm::read);
    let (kdf, cipher) = (read().ok_or(BAD)?, read().ok_or(BAD)?);
    if kdf.oid != oid::PBKDF2 {
        return Err(Problem::UnsupportedProtection);
    }
    let mut fields = Tlv::parse(&kdf.params).ok_or(BAD)?.children();
    let salt = fields.expect(asn1::OCTET_STRING).ok_or(BAD)?.body;
    let rounds = fields
        .expect(asn1::INTEGER)
        .and_then(|n| n.small())
        .and_then(std::num::NonZeroU32::new)
        .ok_or(BAD)?;
    let _key_length = fields.take(asn1::INTEGER);
    let method = match fields.take(asn1::SEQUENCE).map(Algorithm::read) {
        None => pbkdf2::PBKDF2_HMAC_SHA1,
        Some(prf) => match prf.ok_or(BAD)?.oid.strip_prefix(oid::HMAC) {
            Some([7]) => pbkdf2::PBKDF2_HMAC_SHA1,
            Some([9]) => pbkdf2::PBKDF2_HMAC_SHA256,
            Some([10]) => pbkdf2::PBKDF2_HMAC_SHA384,
            Some([11]) => pbkdf2::PBKDF2_HMAC_SHA512,
            _ => return Err(Problem::UnsupportedProtection),
        },
    };
    if rounds.get() > MAX_ROUNDS {
        return Err(Problem::UnsupportedProtection);
    }
    let derived = |len: usize| {
        let mut key = Zeroizing::new(vec![0; len]);
        pbkdf2::derive(method, rounds, salt, password.text.as_bytes(), &mut key);
        key
    };
    let iv = Tlv::parse(&cipher.params)
        .filter(|v| v.tag == asn1::OCTET_STRING)
        .ok_or(BAD)?
        .body;
    if cipher.oid == oid::TRIPLE_DES {
        return Ok(old_cbc(Cipher::TripleDes, &derived(24), iv, data));
    }
    let len = match cipher.oid.strip_prefix(oid::AES) {
        Some([2]) => 16,
        Some([22]) => 24,
        Some([42]) => 32,
        _ => return Err(Problem::UnsupportedProtection),
    };
    let iv: &[u8; 16] = iv.try_into().map_err(|_| BAD)?;
    Ok(aes_cbc(&derived(len), iv, data, false))
}

#[derive(Clone, Copy)]
enum Cipher {
    TripleDes,
    Rc2,
}

/// Decrypts one block in place.
type OpenBlock = Box<dyn Fn(&mut [u8; 8])>;

/// CBC with a cipher of 8-byte blocks. `None` if a length doesn't fit.
fn old_cbc(cipher: Cipher, key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    use des::cipher::{BlockDecrypt, KeyInit};
    if !data.len().is_multiple_of(8) || iv.len() != 8 {
        return None;
    }
    let open: OpenBlock = match cipher {
        Cipher::TripleDes => {
            let des = des::TdesEde3::new_from_slice(key).ok()?;
            Box::new(move |block| des.decrypt_block(block.into()))
        }
        Cipher::Rc2 => {
            let rc2 = rc2::Rc2::new_with_eff_key_len(key, key.len() * 8);
            Box::new(move |block| rc2.decrypt_block(block.into()))
        }
    };
    let mut before: [u8; 8] = iv.try_into().ok()?;
    let mut out = Vec::with_capacity(data.len());
    for coded in data.as_chunks::<8>().0 {
        let mut block = *coded;
        open(&mut block);
        for (b, p) in block.iter_mut().zip(before) {
            *b ^= p;
        }
        out.extend_from_slice(&block);
        before = *coded;
    }
    Some(out)
}

/// The password as PKCS #12 hashes it: UTF-16, the higher byte first, a zero at the end.
fn bmp(password: &str) -> Zeroizing<Vec<u8>> {
    let mut out = Zeroizing::new(Vec::with_capacity(password.len() * 2 + 2));
    for unit in password.encode_utf16().chain([0]) {
        out.extend_from_slice(&unit.to_be_bytes());
    }
    out
}

/// PKCS #12's way from a password to a key (RFC 7292, appendix B.2). `purpose` is 1 for a
/// key, 2 for an initial vector, 3 for a check of the whole file.
fn derive(
    hash: Hash,
    purpose: u8,
    password: &[u8],
    salt: &[u8],
    rounds: u32,
    len: usize,
) -> Zeroizing<Vec<u8>> {
    let block = hash.algorithm().block_len();
    // Repeated to whole blocks.
    let filled = |data: &[u8]| -> Vec<u8> {
        let len = data.len().div_ceil(block) * block;
        data.iter().copied().cycle().take(len).collect()
    };
    let mut state = Zeroizing::new([filled(salt), filled(password)].concat());
    let first = vec![purpose; block];
    let mut out = Zeroizing::new(Vec::with_capacity(len + 64));
    while out.len() < len {
        let mut a = Zeroizing::new(hash.of(&[&first, state.as_slice()].concat()));
        for _ in 1..rounds.max(1) {
            a = Zeroizing::new(hash.of(&a));
        }
        out.extend_from_slice(&a);
        // Each block of the state plus the hash, repeated, plus one.
        for part in state.chunks_mut(block) {
            let mut carry = 1u16;
            for (i, byte) in part.iter_mut().enumerate().rev() {
                carry += u16::from(*byte) + u16::from(a[i % a.len()]);
                *byte = carry as u8;
                carry >>= 8;
            }
        }
    }
    out.truncate(len);
    out
}

fn hmac_key(hash: Hash, key: &[u8]) -> hmac::Key {
    let algorithm = match hash {
        Hash::Sha1 => hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
        Hash::Sha256 => hmac::HMAC_SHA256,
        Hash::Sha384 => hmac::HMAC_SHA384,
        Hash::Sha512 => hmac::HMAC_SHA512,
    };
    hmac::Key::new(algorithm, key)
}

/// Writes a certificate file with one key (PKCS #8) and its certificate, encrypted with
/// `password` as OpenSSL 3 and Windows encrypt theirs: AES-256, keys made by PBKDF2 with
/// SHA-256. `None` if the system gives no random numbers.
pub fn write(key: &[u8], certificate: &Certificate, password: &str) -> Option<Vec<u8>> {
    let random = SystemRandom::new();
    // What pairs the two: any value both have.
    let attributes = der::set_of(
        asn1::SET,
        vec![
            der::sequence(&[
                &der::oid(&[oid::PKCS9, &[21]].concat()),
                &der::tlv(asn1::SET, &der::octets(&certificate.fingerprint()[..20])),
            ]),
            der::sequence(&[
                &der::oid(&[oid::PKCS9, &[20]].concat()),
                &der::tlv(asn1::SET, &{
                    let name = bmp(&certificate.name());
                    der::tlv(0x1e, &name[..name.len() - 2])
                }),
            ]),
        ],
    );
    let bag = |kind: u8, value: &[u8]| {
        der::sequence(&[
            &der::oid(&[oid::BAG, &[kind]].concat()),
            &der::tlv(asn1::context(0), value),
            &attributes,
        ])
    };
    let (method, coded) = encrypt(&random, password, key)?;
    let keys = der::sequence(&[&bag(2, &der::sequence(&[&method, &der::octets(&coded)]))]);
    let certificates = der::sequence(&[&bag(
        3,
        &der::sequence(&[
            &der::oid(oid::X509),
            &der::tlv(asn1::context(0), &der::octets(&certificate.der)),
        ]),
    )]);
    let (method, coded) = encrypt(&random, password, &certificates)?;
    let encrypted = der::sequence(&[
        &der::integer(0),
        &der::sequence(&[
            &der::oid(oid::DATA),
            &method,
            &der::tlv(asn1::context_primitive(0), &coded),
        ]),
    ]);
    let info = |kind: &[u8], content: &[u8]| {
        der::sequence(&[&der::oid(kind), &der::tlv(asn1::context(0), content)])
    };
    let safe = der::sequence(&[
        &info(oid::ENCRYPTED_DATA, &encrypted),
        &info(oid::DATA, &der::octets(&keys)),
    ]);
    let mut salt = [0; 16];
    random.fill(&mut salt).ok()?;
    let mac_key = derive(Hash::Sha256, 3, &bmp(password), &salt, ROUNDS, 32);
    let mac = hmac::sign(&hmac_key(Hash::Sha256, &mac_key), &safe);
    Some(der::sequence(&[
        &der::integer(3),
        &info(oid::DATA, &der::octets(&safe)),
        &der::sequence(&[
            &der::sequence(&[
                &der::algorithm(hashes::SHA256, &der::null()),
                &der::octets(mac.as_ref()),
            ]),
            &der::octets(&salt),
            &der::integer(ROUNDS),
        ]),
    ]))
}

/// `data` encrypted, and the method with its parameters.
fn encrypt(random: &SystemRandom, password: &str, data: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let (mut salt, mut iv) = ([0; 16], [0; 16]);
    random.fill(&mut salt).ok()?;
    random.fill(&mut iv).ok()?;
    let mut key = Zeroizing::new([0; 32]);
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        std::num::NonZeroU32::new(ROUNDS)?,
        &salt,
        password.as_bytes(),
        &mut key[..],
    );
    let added = 16 - data.len() % 16;
    let mut plain = Zeroizing::new(data.to_vec());
    plain.extend(std::iter::repeat_n(added as u8, added));
    let coded = aes_cbc(&key[..], &iv, &plain, true)?;
    let method = der::algorithm(
        oid::PBES2,
        &der::sequence(&[
            &der::algorithm(
                oid::PBKDF2,
                &der::sequence(&[
                    &der::octets(&salt),
                    &der::integer(ROUNDS),
                    &der::algorithm(&[oid::HMAC, &[9]].concat(), &der::null()),
                ]),
            ),
            &der::algorithm(&[oid::AES, &[42]].concat(), &der::octets(&iv)),
        ]),
    );
    Some((method, coded))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example of OpenSSL's and other programs' own tests for this way to make keys.
    #[test]
    fn keys_are_made_from_passwords_as_others_make_them() {
        let salt = [0x0a, 0x58, 0xcf, 0x64, 0x53, 0x0d, 0x82, 0x3f];
        let key = derive(Hash::Sha1, 1, &bmp("smeg"), &salt, 1, 24);
        assert_eq!(
            key[..],
            [
                0x8a, 0xaa, 0xe6, 0x29, 0x7b, 0x6c, 0xb0, 0x46, 0x42, 0xab, 0x5b, 0x07, 0x78, 0x51,
                0x28, 0x4e, 0xb7, 0x12, 0x8f, 0x1a, 0x2a, 0x7f, 0xbc, 0xa3
            ]
        );
        let iv = derive(Hash::Sha1, 2, &bmp("smeg"), &salt, 1, 8);
        assert_eq!(iv[..], [0x79, 0x99, 0x3d, 0xfe, 0x04, 0x8d, 0x3b, 0x76]);
    }

    #[test]
    fn what_is_no_certificate_file_is_told_from_a_wrong_password() {
        for data in [&b""[..], b"%PDF-1.7", &[0x30, 0x03, 0x02, 0x01, 0x03]] {
            assert!(!is_one(data));
            assert!(matches!(read(data, "x"), Err(Problem::NotCertificateFile)));
        }
    }
}
