//! Digital signatures: which a file has, whether the document is what was signed, and who
//! signed it (section 6.17, ADR 0051). Checking reads the file and goes nowhere else, unless
//! it is given a way to look up whether certificates were withdrawn (ADR 0054).
//!
//! Two questions are kept apart, as the interface keeps them: [`DocumentState`] is about the
//! document, [`Identity`] about the signer.

mod asn1;
pub mod changes;
mod cms;
mod crypto;
mod der;
pub mod identity;
pub mod limits;
pub mod pkcs12;
pub mod revocation;
pub mod timestamp;
pub mod trust;
pub mod web;
pub mod write;
pub mod x509;

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use mupdf::pdf::{PdfDocument, PdfObject};

pub use changes::{Change, ChangeKind, Limits, Locked};
pub use cms::Problem;
use cms::{Content, SignedData, Timestamp};
pub use crypto::{Hash, KeyKind};
use revocation::{Answer, Revocations};
pub use trust::Identity;
use trust::{Purpose, TrustStore};
use x509::Certificate;

use crate::error::{Error, Result};
use crate::geometry::{PageGeometry, Rect, read_page_boxes};
use crate::{ffi, forms, objects};

/// What kind of signature it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureKind {
    Approval,
    /// The document's first, which says what may change after it (`/DocMDP`).
    Certification,
    /// No person's: a time server's, over the whole document.
    Timestamp,
}

/// Whether the document is what was signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentState {
    Unchanged,
    /// Changed since, only as the signature allows.
    ChangedAsAllowed,
    /// Changed since in ways it does not allow, or that can't be told.
    ChangedAgainst,
    /// The signed bytes are not the ones signed, or the signature is not one over them.
    Invalid(Fault),
    /// Lectrix can't tell.
    Unchecked(Fault),
}

/// Why a signature is invalid, or can't be checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// The signature can't be read.
    Malformed,
    /// A method Lectrix doesn't know.
    UnknownMethod,
    /// The signed part of the file was changed.
    Altered,
    /// The signature doesn't fit its certificate.
    BadSignature,
    /// The signer's certificate isn't in the file.
    NoCertificate,
    /// It says it covers a part of the file it can't (how signatures are forged).
    BadRange,
    /// The file is damaged: Lectrix rebuilt it to open it.
    Damaged,
}

/// Where a signature's time is from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeSource {
    /// The signer's computer.
    Signer,
    /// A time server, whose identity is as told.
    Server(Identity),
}

/// What looking up whether the certificate of a trusted signer (and those above it) was
/// withdrawn gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup {
    /// It was not, or only after the time it is judged at.
    Good,
    /// Nobody answered.
    NoAnswer,
    /// It has expired since, and its issuer no longer says.
    TooLate,
    /// Its issuer offers no way to look it up.
    NotOffered,
    /// The user doesn't want it looked up.
    Off,
}

/// A signature of a file, checked.
#[derive(Debug, Clone)]
pub struct Signature {
    /// The field's object number (0 for one without), and its name.
    pub field: u32,
    pub name: String,
    pub kind: SignatureKind,
    /// Where it shows: the page (0-based) and the box in page points, `None` for an
    /// invisible signature's box.
    pub page: Option<usize>,
    pub rect: Option<Rect>,
    /// The signer's certificate, if there is one to read.
    pub certificate: Option<Certificate>,
    /// The name the signature states, for when there is no certificate.
    pub stated_name: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    /// Seconds since the Unix epoch, and by whose clock.
    pub time: Option<(i64, TimeSource)>,
    pub document: DocumentState,
    /// `None` where the signature is invalid or can't be checked: then nobody is known to
    /// have signed.
    pub identity: Option<Identity>,
    /// Of a trusted signer: whether the certificate was withdrawn. `None` while that has
    /// still to be asked, and for one the user trusts by itself.
    pub lookup: Option<Lookup>,
    /// When the signer's certificate was withdrawn (seconds since the Unix epoch), if its
    /// issuer said so: with a trusted signer, after it was signed.
    pub withdrawn: Option<i64>,
    /// Something of it, or of its time stamp, has still to be asked online.
    pub pending: bool,
    /// Signed with SHA-1, through which signatures can be forged.
    pub weak: bool,
    pub limits: Limits,
    pub changes: Vec<Change>,
    /// Where the signed revision ends in the file, and whether the file goes on after it.
    pub end: u64,
    pub later: bool,
}

impl Lookup {
    fn worse(self, other: Lookup) -> Lookup {
        let rank = |l| match l {
            Lookup::Good => 0,
            Lookup::NotOffered => 1,
            Lookup::Off => 2,
            Lookup::TooLate => 3,
            Lookup::NoAnswer => 4,
        };
        if rank(other) > rank(self) {
            other
        } else {
            self
        }
    }
}

/// By what signatures are judged.
#[derive(Clone, Copy)]
pub struct Judge<'a> {
    /// The certificates the user trusts.
    pub own: &'a [Certificate],
    /// Those the system trusts.
    pub system: &'a dyn TrustStore,
    /// Whether certificates were withdrawn.
    pub revocations: &'a dyn Revocations,
    /// Seconds since the Unix epoch.
    pub now: i64,
}

/// Checks every signature of the file at `path`, in the order they were made, offline. `own`
/// are the certificates the user trusts.
pub fn check_file(
    path: &Path,
    password: Option<&str>,
    own: &[Certificate],
) -> Result<Vec<Signature>> {
    check_file_with(path, password, own, &revocation::Off)
}

/// [`check_file`], with whether certificates were withdrawn from `revocations`.
pub fn check_file_with(
    path: &Path,
    password: Option<&str>,
    own: &[Certificate],
    revocations: &dyn Revocations,
) -> Result<Vec<Signature>> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0);
    let by = Judge {
        own,
        system: crate::platform::trust_store(),
        revocations,
        now,
    };
    check_file_by(path, password, by)
}

/// [`check_file`] with the system's certificates and the time given, for tests.
pub fn check_file_at(
    path: &Path,
    password: Option<&str>,
    own: &[Certificate],
    system: &dyn TrustStore,
    now: i64,
) -> Result<Vec<Signature>> {
    let by = Judge {
        own,
        system,
        revocations: &revocation::Off,
        now,
    };
    check_file_by(path, password, by)
}

pub fn check_file_by(path: &Path, password: Option<&str>, by: Judge<'_>) -> Result<Vec<Signature>> {
    let doc = unlocked(ffi::open_pdf_shared(path)?, password)?;
    let file = ffi::open_shared(path)?;
    let len = file.metadata()?.len();
    let check = Check {
        path,
        password,
        doc,
        file: Mutex::new(file),
        len,
        by,
    };
    let mut out = Vec::new();
    for (field, value) in signed_fields(&check.doc)? {
        out.push(check.signature(&field, &value)?);
    }
    out.sort_by_key(|s| s.end);
    Ok(out)
}

/// Writes the document as it was signed, up to `end` ([`Signature::end`]), to `target`.
pub fn write_revision(path: &Path, end: u64, target: &Path) -> Result<()> {
    let mut from = ffi::open_shared(path)?.take(end);
    let mut to = File::create(target)?;
    if std::io::copy(&mut from, &mut to)? != end {
        return Err(Error::InvalidArgument(
            "the file is shorter than its signed revision".into(),
        ));
    }
    to.sync_all()?;
    Ok(())
}

fn unlocked(mut doc: PdfDocument, password: Option<&str>) -> Result<PdfDocument> {
    if doc.needs_password()? {
        let password = password.ok_or(Error::PasswordRequired)?;
        if !doc.authenticate(password)? {
            return Err(Error::WrongPassword);
        }
    }
    Ok(doc)
}

/// The fields that hold a signature, each once, with it.
fn signed_fields(doc: &PdfDocument) -> Result<Vec<(PdfObject, PdfObject)>> {
    let mut out: Vec<(PdfObject, PdfObject)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let Some(fields) = forms::acro_form(doc)?
        .map(|f| f.get_dict("Fields"))
        .transpose()?
        .flatten()
    else {
        return Ok(out);
    };
    for root in objects::array_items(&fields)? {
        for widget in forms::widgets_of(&root)? {
            if forms::kind(&widget)? != Some(forms::FieldKind::Signature) {
                continue;
            }
            let Some(value) = widget.get_dict_inheritable("V")? else {
                continue;
            };
            if !value.is_dict()? {
                continue;
            }
            // (By name: a field's widgets share its signature.)
            if seen.insert((
                forms::full_name(&widget)?,
                forms::object_number(&value)?.unwrap_or(0),
            )) {
                out.push((widget, value));
            }
        }
    }
    Ok(out)
}

/// The two parts of the file a signature covers, around the signature itself.
#[derive(Debug, Clone, Copy)]
struct Range {
    first: u64,
    second: u64,
    end: u64,
}

struct Check<'a> {
    path: &'a Path,
    password: Option<&'a str>,
    doc: PdfDocument,
    file: Mutex<File>,
    len: u64,
    by: Judge<'a>,
}

/// Who a certificate names, and whether it was withdrawn.
struct Judged {
    identity: Identity,
    lookup: Option<Lookup>,
    withdrawn: Option<i64>,
    pending: bool,
}

/// The signed parts of the file.
struct Parts<'a> {
    file: &'a Mutex<File>,
    range: Range,
}

impl Parts<'_> {
    fn read(&self, each: &mut dyn FnMut(&[u8])) -> std::io::Result<()> {
        let mut file = self
            .file
            .lock()
            .map_err(|_| std::io::Error::other("the file's reader stopped"))?;
        let mut buffer = vec![0; 1 << 16];
        for (start, end) in [(0, self.range.first), (self.range.second, self.range.end)] {
            file.seek(SeekFrom::Start(start))?;
            let mut left = end - start;
            while left > 0 {
                let most = buffer
                    .len()
                    .min(usize::try_from(left).unwrap_or(usize::MAX));
                file.read_exact(&mut buffer[..most])?;
                each(&buffer[..most]);
                left -= most as u64;
            }
        }
        Ok(())
    }
}

impl Content for Parts<'_> {
    fn digest(&self, hash: Hash) -> std::io::Result<Vec<u8>> {
        let mut context = ring::digest::Context::new(hash.algorithm());
        self.read(&mut |bytes| context.update(bytes))?;
        Ok(context.finish().as_ref().to_vec())
    }

    fn bytes(&self) -> std::io::Result<Vec<u8>> {
        let mut out = Vec::new();
        self.read(&mut |bytes| out.extend_from_slice(bytes))?;
        Ok(out)
    }
}

/// What checking a signature's own bytes gave.
struct Verdict {
    certificate: Certificate,
    others: Vec<Certificate>,
    weak: bool,
    /// When, by the signer's clock, if the signature says so itself.
    signing_time: Option<i64>,
    /// A time server's word, for a timestamp of the document or of the signature.
    stamp: Option<Timestamp>,
}

impl Check<'_> {
    fn signature(&self, field: &PdfObject, value: &PdfObject) -> Result<Signature> {
        let format = forms::name_of(value, "SubFilter")?.unwrap_or_default();
        let is_stamp = format == b"ETSI.RFC3161"
            || forms::name_of(value, "Type")?.as_deref() == Some(b"DocTimeStamp");
        let mut limits = changes::limits_of(value, &forms::field_of(field)?)?;
        let certifies = self.certifies(value)?;
        if !certifies {
            // The certification's limits hold after every later signature too.
            if let Some(all) = self.certified_limit()? {
                limits.permission = Some(limits.permission.map_or(all, |p| p.min(all)));
            }
        }
        let (page, rect) = self.place(field)?;
        let text = |key: &str| -> Result<Option<String>> {
            Ok(match value.get_dict(key)? {
                Some(t) => forms::text_of(&t)?
                    .map(|t| x509::plain(&t))
                    .filter(|t| !t.is_empty()),
                None => None,
            })
        };
        let mut out = Signature {
            field: forms::object_number(field)?.unwrap_or(0),
            name: forms::full_name(field)?,
            kind: if is_stamp {
                SignatureKind::Timestamp
            } else if certifies {
                SignatureKind::Certification
            } else {
                SignatureKind::Approval
            },
            page,
            rect,
            certificate: None,
            stated_name: text("Name")?,
            reason: text("Reason")?,
            location: text("Location")?,
            time: text("M")?
                .and_then(|m| crate::annot::meta::parse_pdf_date(&m))
                .map(|ms| (ms.div_euclid(1000), TimeSource::Signer)),
            document: DocumentState::Unchecked(Fault::Malformed),
            identity: None,
            lookup: None,
            withdrawn: None,
            pending: false,
            weak: false,
            limits,
            changes: Vec::new(),
            end: 0,
            later: false,
        };
        let contents = match value.get_dict("Contents")? {
            Some(c) if c.is_string()? => c.as_bytes()?,
            _ => return Ok(out),
        };
        // Whose certificate it is can be read even where nothing can be checked.
        out.certificate = SignedData::parse(&contents)
            .ok()
            .and_then(|d| d.signer().cloned());
        let range = match self.range(value, &contents)? {
            Ok(range) => range,
            Err(state) => {
                out.document = state;
                return Ok(out);
            }
        };
        out.end = range.end;
        out.later = !self.only_padding_after(range.end)?;
        let parts = Parts {
            file: &self.file,
            range,
        };
        let verdict = match verify(&format, is_stamp, &contents, value, &parts)? {
            Ok(verdict) => verdict,
            Err(problem) => {
                out.document = match problem {
                    Problem::Malformed => DocumentState::Unchecked(Fault::Malformed),
                    Problem::UnknownMethod => DocumentState::Unchecked(Fault::UnknownMethod),
                    Problem::NoCertificate => DocumentState::Unchecked(Fault::NoCertificate),
                    Problem::Altered => DocumentState::Invalid(Fault::Altered),
                    Problem::BadSignature => DocumentState::Invalid(Fault::BadSignature),
                };
                return Ok(out);
            }
        };
        out.weak = verdict.weak;
        if let Some(t) = verdict.signing_time {
            out.time = Some((t, TimeSource::Signer));
        }
        // The time the signer's certificate is judged at: a time server's, if it is one to
        // believe, else today, since the signer can set their own clock to any time.
        let mut at = self.by.now;
        if let Some(stamp) = &verdict.stamp {
            let judged = self.judge(
                &stamp.authority,
                &stamp.certificates,
                stamp.time,
                Purpose::Time,
            );
            // (One nobody answers for still counts: its time says when, not who.)
            let server = judged.identity;
            out.pending = judged.pending;
            out.time = Some((stamp.time, TimeSource::Server(server)));
            if server == Identity::Trusted && !stamp.weak {
                at = stamp.time;
            }
        }
        let purpose = if is_stamp {
            Purpose::Time
        } else {
            Purpose::Document
        };
        let judged = self.judge(&verdict.certificate, &verdict.others, at, purpose);
        out.identity = Some(judged.identity);
        out.lookup = judged.lookup;
        out.withdrawn = judged.withdrawn;
        out.pending |= judged.pending;
        out.certificate = Some(verdict.certificate);
        out.document = self.compare(&mut out, value)?;
        Ok(out)
    }

    /// Who `leaf` names at `at`, and, if it leads to a trusted certificate, whether it or
    /// one above it was withdrawn by then. Of any other nobody is asked: a document could
    /// have Lectrix tell whoever made it that it was opened.
    fn judge(
        &self,
        leaf: &Certificate,
        others: &[Certificate],
        at: i64,
        purpose: Purpose,
    ) -> Judged {
        let by = &self.by;
        let found = trust::judge(leaf, others, at, purpose, by.own, by.system);
        let mut out = Judged {
            identity: found.identity,
            lookup: None,
            withdrawn: None,
            pending: false,
        };
        if found.identity != Identity::Trusted || found.path.is_empty() {
            return out;
        }
        let mut certificate = leaf;
        let mut worst = Lookup::Good;
        // (The one at the top is trusted, not vouched for.)
        for (i, issuer) in found.path.iter().enumerate() {
            let own = i == 0;
            let lookup = match by.revocations.answer(certificate, issuer, by.now) {
                Answer::Withdrawn(when) => {
                    if own {
                        out.withdrawn = Some(when);
                    }
                    if when <= at {
                        out.identity = Identity::Revoked;
                        out.pending = false;
                        return out;
                    }
                    Lookup::Good
                }
                Answer::Pending => {
                    out.pending = true;
                    Lookup::Good
                }
                Answer::NoAnswer => Lookup::NoAnswer,
                Answer::TooLate => Lookup::TooLate,
                Answer::Off => Lookup::Off,
                Answer::NotOffered if own => Lookup::NotOffered,
                Answer::Good | Answer::NotOffered => Lookup::Good,
            };
            worst = worst.worse(lookup);
            certificate = issuer;
        }
        out.lookup = (!out.pending).then_some(worst);
        out
    }

    /// Whether `value` is the document's certification (`/Perms /DocMDP`).
    fn certifies(&self, value: &PdfObject) -> Result<bool> {
        Ok(match self.certification()? {
            Some(c) => {
                c.is_indirect()?
                    && value.is_indirect()?
                    && c.as_indirect()? == value.as_indirect()?
            }
            None => false,
        })
    }

    fn certification(&self) -> Result<Option<PdfObject>> {
        Ok(match self.doc.catalog()?.get_dict("Perms")? {
            Some(p) if p.is_dict()? => p.get_dict("DocMDP")?,
            _ => None,
        })
    }

    fn certified_limit(&self) -> Result<Option<u8>> {
        Ok(match self.certification()? {
            Some(c) if c.is_dict()? => changes::limits_of(&c, &c)?.permission,
            _ => None,
        })
    }

    /// The page a field shows on, and its box there.
    fn place(&self, field: &PdfObject) -> Result<(Option<usize>, Option<Rect>)> {
        let Some(num) = forms::object_number(field)? else {
            return Ok((None, None));
        };
        for i in 0..self.doc.page_count()? {
            let page = self.doc.find_page(i)?;
            let Some(annots) = page.get_dict("Annots")? else {
                continue;
            };
            for a in objects::array_items(&annots)? {
                if forms::object_number(&a)? != Some(num) {
                    continue;
                }
                let geometry = PageGeometry::new(&read_page_boxes(&page)?);
                let rect = match field.get_dict("Rect")? {
                    Some(r) => objects::rect(&r)?,
                    None => None,
                }
                .map(|r| geometry.user_rect_to_view(r).normalized())
                .filter(|r| r.width() >= 1.0 && r.height() >= 1.0);
                return Ok((usize::try_from(i).ok(), rect));
            }
        }
        Ok((None, None))
    }

    /// The part of the file the signature covers, checked strictly: all of a revision but
    /// the signature's own value. Anything else leaves room to add what isn't signed.
    fn range(
        &self,
        value: &PdfObject,
        contents: &[u8],
    ) -> Result<std::result::Result<Range, DocumentState>> {
        const BAD: std::result::Result<Range, DocumentState> =
            Err(DocumentState::Invalid(Fault::BadRange));
        let mut numbers = Vec::new();
        if let Some(range) = value.get_dict("ByteRange")? {
            for n in objects::array_items(&range)? {
                match n.is_int()?.then(|| n.as_int()).transpose()? {
                    Some(n) if n >= 0 => numbers.push(n as u64),
                    _ => return Ok(BAD),
                }
            }
        }
        let [start, first, second, length] = numbers[..] else {
            return Ok(BAD);
        };
        let end = second + length;
        if start != 0 || first == 0 || second <= first + 1 || end > self.len {
            return Ok(BAD);
        }
        let gap = self.bytes(first, second)?;
        let Some(hex) = gap.strip_prefix(b"<").and_then(|g| g.strip_suffix(b">")) else {
            return Ok(BAD);
        };
        // Exactly this signature's value, as hexadecimal digits, and nothing else.
        if unhex(hex).as_deref() != Some(contents) {
            return Ok(BAD);
        }
        // To the end of the file, or of an earlier save.
        let tail = self.bytes(end.saturating_sub(32), end)?;
        let ends = tail.trim_ascii_end().ends_with(b"%%EOF");
        if !ends && !self.only_padding_after(end)? {
            return Ok(BAD);
        }
        Ok(Ok(Range { first, second, end }))
    }

    fn bytes(&self, from: u64, to: u64) -> Result<Vec<u8>> {
        let mut file = self
            .file
            .lock()
            .map_err(|_| Error::InvalidArgument("the file's reader stopped".into()))?;
        file.seek(SeekFrom::Start(from))?;
        let mut out = Vec::new();
        Read::by_ref(&mut *file)
            .take(to - from)
            .read_to_end(&mut out)?;
        Ok(out)
    }

    /// Whether nothing but blank space follows `end`.
    fn only_padding_after(&self, end: u64) -> Result<bool> {
        // More than a little is not looked through: no writer pads that much.
        let rest = self.bytes(end, self.len.min(end + 4096))?;
        Ok(self.len <= end + 4096 && rest.iter().all(|b| b.is_ascii_whitespace() || *b == 0))
    }

    /// Compares the document with the one signed, for a signature that is good.
    fn compare(&self, out: &mut Signature, value: &PdfObject) -> Result<DocumentState> {
        if ffi::was_repaired(&self.doc)? {
            return Ok(DocumentState::Unchecked(Fault::Damaged));
        }
        if !out.later {
            return Ok(DocumentState::Unchanged);
        }
        let signed =
            ffi::open_pdf_revision(self.path, out.end).and_then(|doc| unlocked(doc, self.password));
        let signed = match signed {
            Ok(doc) if !ffi::was_repaired(&doc)? => doc,
            // What was signed can't be read by itself, so nobody can say what changed.
            _ => return Ok(DocumentState::Unchecked(Fault::Damaged)),
        };
        // The signature must be in what it signs, as it is now.
        let own = value
            .is_indirect()?
            .then(|| value.as_indirect())
            .transpose()?;
        if let Some(num) = own
            && ffi::object_place(&signed, num)? != ffi::object_place(&self.doc, num)?
        {
            return Ok(DocumentState::Invalid(Fault::BadRange));
        }
        out.changes = changes::between(&signed, &self.doc, &out.limits)?;
        Ok(if out.changes.is_empty() {
            DocumentState::Unchanged
        } else if out.changes.iter().all(|c| c.allowed) {
            DocumentState::ChangedAsAllowed
        } else {
            DocumentState::ChangedAgainst
        })
    }
}

/// Checks the signature `contents` over `parts`, by its format (`/SubFilter`).
fn verify(
    format: &[u8],
    is_stamp: bool,
    contents: &[u8],
    value: &PdfObject,
    parts: &Parts<'_>,
) -> Result<std::result::Result<Verdict, Problem>> {
    if is_stamp {
        return Ok(
            Timestamp::check(contents, parts as &dyn Content).map(|stamp| Verdict {
                certificate: stamp.authority.clone(),
                others: stamp.certificates.clone(),
                weak: stamp.weak,
                signing_time: None,
                stamp: Some(stamp),
            }),
        );
    }
    if format == b"adbe.x509.rsa_sha1" {
        return verify_bare(contents, value, parts);
    }
    let known: [&[u8]; 3] = [
        b"ETSI.CAdES.detached",
        b"adbe.pkcs7.detached",
        b"adbe.pkcs7.sha1",
    ];
    if !known.contains(&format) {
        return Ok(Err(Problem::UnknownMethod));
    }
    let checked = || -> std::result::Result<Verdict, Problem> {
        let data = SignedData::parse(contents)?;
        let checked = if format == b"adbe.pkcs7.sha1" {
            // It signs a hash of the document, which it holds.
            let hash = parts.digest(Hash::Sha1).map_err(|_| Problem::Malformed)?;
            if data.content.as_deref() != Some(&hash) {
                return Err(Problem::Altered);
            }
            let mut checked = data.check(None)?;
            checked.weak = true;
            checked
        } else {
            data.check(Some(parts))?
        };
        Ok(Verdict {
            certificate: checked.signer.clone(),
            others: data.certificates.clone(),
            weak: checked.weak,
            signing_time: checked.signing_time,
            // A timestamp that is wrong tells no time; the signature is what it is.
            stamp: data.timestamp().and_then(std::result::Result::ok),
        })
    };
    Ok(checked())
}

/// The oldest format: the bare signature, its certificates in `/Cert`.
fn verify_bare(
    contents: &[u8],
    value: &PdfObject,
    parts: &Parts<'_>,
) -> Result<std::result::Result<Verdict, Problem>> {
    let mut certificates = Vec::new();
    if let Some(cert) = value.get_dict("Cert")? {
        let list = if cert.is_array()? {
            objects::array_items(&cert)?
        } else {
            vec![cert]
        };
        for c in list {
            if c.is_string()? {
                certificates.extend(Certificate::parse(&c.as_bytes()?));
            }
        }
    }
    let Some(signer) = certificates.first().cloned() else {
        return Ok(Err(Problem::NoCertificate));
    };
    let Some(signature) = asn1::Tlv::parse(contents).and_then(|v| v.octets()) else {
        return Ok(Err(Problem::Malformed));
    };
    let algorithm = crypto::Algorithm {
        oid: [crypto::oid::PKCS1, &[5]].concat(),
        params: Vec::new(),
    };
    let outcome = crypto::verify(&algorithm, None, &signer.key, &parts.bytes()?, &signature);
    Ok(match outcome {
        crypto::Outcome::Good => Ok(Verdict {
            certificate: signer,
            others: certificates,
            weak: true,
            signing_time: None,
            stamp: None,
        }),
        crypto::Outcome::Bad => Err(Problem::Altered),
        crypto::Outcome::Unknown => Err(Problem::UnknownMethod),
    })
}

/// The bytes of hexadecimal digits, blanks between them allowed, as a PDF string is read.
fn unhex(hex: &[u8]) -> Option<Vec<u8>> {
    let mut digits = Vec::with_capacity(hex.len());
    for &b in hex {
        match char::from(b).to_digit(16) {
            Some(d) => digits.push(d as u8),
            None if b.is_ascii_whitespace() => {}
            None => return None,
        }
    }
    if digits.len() % 2 == 1 {
        digits.push(0);
    }
    Some(
        digits
            .as_chunks::<2>()
            .0
            .iter()
            .map(|d| d[0] << 4 | d[1])
            .collect(),
    )
}
