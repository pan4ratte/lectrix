//! Signing (section 6.17, ADR 0052): the signature's field and its look, and the signature
//! itself, filled into the file while it is being saved.
//!
//! The file is written with room for the signature: a `/Contents` of zeros, and a
//! `/ByteRange` that says nothing yet. Before that file replaces anything, the range is
//! worked out and written, everything around the room is hashed, and the signature of the
//! hash goes into the room. What was made is then checked as any signature is.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use mupdf::pdf::{PdfDocument, PdfObject};

use super::identity::{Problem, SigningIdentity};
use super::trust::{Identity, TrustStore};
use super::x509::{self, Certificate};
use super::{ChangeKind, DocumentState, check_file_at, unlocked};
use crate::annot::{Rgb, meta};
use crate::docinfo::{self, PdfA};
use crate::error::{Error, Result};
use crate::fillsign::{SignatureInk, signature_form};
use crate::forms::{self, FieldKind, appearance, design::find_widget, tree};
use crate::geometry::{PageGeometry, Rect, read_page_boxes};
use crate::render::{self, RgbaImage};
use crate::save::{Encrypt, SaveKind, SaveOutcome, save_atomic_finished};
use crate::{ffi, objects};

/// Where a signature goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    /// An empty signature field: a widget of it (object number) and its page.
    Field { page: usize, id: u32 },
    /// A field made for it, over this box in view space at zoom 1.
    Box { page: usize, rect: Rect },
    /// A field that shows nowhere.
    Invisible,
}

impl Place {
    /// What a signature there is among the changes others may allow.
    pub(crate) fn change(self) -> ChangeKind {
        match self {
            Place::Box { .. } => ChangeKind::SignatureAdded,
            Place::Field { .. } | Place::Invisible => ChangeKind::Signed,
        }
    }
}

/// What a signature shows on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    /// A signature drawn, typed or from a picture, in place of the name in large type.
    pub ink: Option<SignatureInk>,
    /// The name, the date, the reason and the place, in small type.
    pub details: bool,
}

/// A signature to make.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub place: Place,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub look: Look,
    /// When, in seconds since the Unix epoch, and how far the signer's clock is ahead of
    /// UTC, in minutes.
    pub at: i64,
    pub offset: i32,
    /// Certifies the document (ISO 32000-2, 12.8.2.2), allowing after it: 1 nothing, 2
    /// filling in and signing, 3 annotations too. Only for the first signature of a document.
    pub certify: Option<u8>,
    /// Sign even where a signature that is there doesn't allow another one.
    pub anyway: bool,
    /// The address of the server that confirms when it was signed (a time stamp), which is
    /// sent a hash of the signature. If it fails, so does signing
    /// ([`Error::TimeServer`]).
    pub time_server: Option<String>,
}

/// The most characters of a reason or a place.
const MAX_TEXT: usize = 500;

/// Room for what a signature's length can vary by.
const SPARE: usize = 64;

/// Stands for a number of the byte range that is not known yet: as long as any can be.
const UNKNOWN: i32 = i32::MAX;

/// The largest file signed: its byte range must be one readers take (and Lectrix checks).
const MAX_FILE: u64 = i32::MAX as u64;

impl Request {
    pub fn validate(&self) -> Result<()> {
        if let Place::Box { rect, .. } = self.place {
            let all = [rect.x0, rect.y0, rect.x1, rect.y1];
            if !all.iter().all(|v| v.is_finite())
                || rect.width().abs() < 1.0
                || rect.height().abs() < 1.0
            {
                return Err(Error::InvalidArgument(
                    "a signature needs a box of at least a point".into(),
                ));
            }
        }
        let long = |t: &Option<String>| t.as_ref().is_some_and(|t| t.chars().count() > MAX_TEXT);
        if long(&self.reason) || long(&self.location) || self.offset.abs() > 24 * 60 {
            return Err(Error::InvalidArgument("the reason is too long".into()));
        }
        if self.certify.is_some_and(|p| !(1..=3).contains(&p)) {
            return Err(Error::InvalidArgument("not a limit to certify with".into()));
        }
        Ok(())
    }

    /// Whether it can be seen on a page.
    pub fn visible(&self) -> bool {
        self.place != Place::Invisible
    }

    fn reason(&self) -> Option<String> {
        stated(&self.reason)
    }

    fn location(&self) -> Option<String> {
        stated(&self.location)
    }
}

/// A text as it is written: without control characters, and none if nothing is left.
fn stated(text: &Option<String>) -> Option<String> {
    text.as_deref().map(x509::plain).filter(|t| !t.is_empty())
}

/// Whether a file that claims `level` still complies with an invisible signature in it: its
/// field, its container and the appended save were checked against PDF/A-1 to PDF/A-3
/// (ADR 0052). Level A also wants every field in the document's structure, where Lectrix
/// doesn't put it, and PDF/A-4 was not checked.
pub(crate) fn keeps_claim(level: PdfA) -> bool {
    matches!(level.part, 1..=3) && matches!(level.conformance, Some('B' | 'U'))
}

/// What signing did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    pub save: SaveOutcome,
    /// The field's name.
    pub field: String,
    /// A hybrid form's XFA version was taken out (`forms::xfa`).
    pub xfa_removed: bool,
}

/// Signs the document in `source`, a file as it was last saved, as `target`, which may be
/// the same file. `source` stays as it was, and so does `target` if anything fails.
pub fn sign_file(
    source: &Path,
    password: Option<&str>,
    identity: &SigningIdentity,
    request: &Request,
    target: &Path,
) -> Result<Signed> {
    request.validate()?;
    if !identity.certificate.valid_at(request.at) {
        return Err(Problem::NotValidNow.into());
    }
    let mut doc = unlocked(ffi::open_pdf_shared(source)?, password)?;
    if forms::xfa::xfa_form(&doc)? == forms::xfa::XfaForm::Dynamic {
        // Its pages are a placeholder: nobody would see what is signed.
        return Err(Error::FieldNotToSign);
    }
    if request.certify.is_some() && docinfo::is_signed(&doc)? {
        return Err(Error::InvalidArgument(
            "only the first signature of a document can certify it".into(),
        ));
    }
    let room = identity.container_len(request.time_server.is_some()) + SPARE;
    let xfa_removed = forms::xfa::remove_from_hybrid(&mut doc)?;
    let (field, value) = write_field(&mut doc, identity, request, room)?;
    let save = save_atomic_finished(
        &doc,
        SaveKind::Incremental,
        Some(source),
        target,
        Encrypt::Keep,
        &mut |file| {
            let server = request.time_server.as_deref();
            fill_in(file, password, identity, value, room, server)?;
            check(file, password, request.at, &field)
        },
    )?;
    Ok(Signed {
        save,
        field,
        xfa_removed,
    })
}

/// Puts the signature's dictionary, with room for the signature, into its field, made if it
/// has none yet. Returns the field's name and the dictionary's object number.
fn write_field(
    doc: &mut PdfDocument,
    identity: &SigningIdentity,
    request: &Request,
    room: usize,
) -> Result<(String, i32)> {
    let mut form = tree::ensure_fields(doc)?;
    let mut widget = match request.place {
        Place::Field { page, id } => {
            let widget = find_widget(doc, page, id)?;
            let empty = forms::kind(&widget)? == Some(FieldKind::Signature)
                && forms::flags(&widget)? & forms::ff::READ_ONLY == 0
                && widget
                    .get_dict_inheritable("V")?
                    .is_none_or(|v| v.is_null().unwrap_or(false));
            if !empty {
                return Err(Error::FieldNotToSign);
            }
            widget
        }
        Place::Box { page, rect } => new_widget(doc, page, Some(rect))?,
        Place::Invisible => new_widget(doc, 0, None)?,
    };
    if request.visible() {
        write_look(doc, &mut widget, &identity.certificate, request)?;
    }

    let mut value = doc.new_dict()?;
    value.dict_put("Type", PdfObject::new_name("Sig")?)?;
    value.dict_put("Filter", PdfObject::new_name("Adobe.PPKLite")?)?;
    value.dict_put("SubFilter", PdfObject::new_name("ETSI.CAdES.detached")?)?;
    let mut range = doc.new_array()?;
    range.array_push(PdfObject::new_int(0)?)?;
    for _ in 0..3 {
        range.array_push(PdfObject::new_int(UNKNOWN)?)?;
    }
    value.dict_put("ByteRange", range)?;
    let zeros = format!("<{}>", "00".repeat(room));
    value.dict_put("Contents", doc.new_object_from_str(&zeros)?)?;
    let date = meta::pdf_date_at(request.at, request.offset);
    value.dict_put("M", PdfObject::new_string(&date)?)?;
    let name = identity.certificate.name();
    value.dict_put("Name", objects::text_string(doc, &name)?)?;
    if let Some(reason) = request.reason() {
        value.dict_put("Reason", objects::text_string(doc, &reason)?)?;
    }
    if let Some(location) = request.location() {
        value.dict_put("Location", objects::text_string(doc, &location)?)?;
    }
    let mut field = forms::field_of(&widget)?;
    let references = [certifies(doc, request)?, locks(doc, &field)?];
    if references.iter().any(Option::is_some) {
        let mut list = doc.new_array()?;
        for reference in references.into_iter().flatten() {
            list.array_push(reference)?;
        }
        value.dict_put("Reference", list)?;
    }
    let value = doc.add_object(&value)?;
    if request.certify.is_some() {
        // Usage rights (`/UR3`) are the only other thing there, and stay.
        let mut catalog = doc.catalog()?;
        let mut perms = match catalog.get_dict("Perms")? {
            Some(p) if p.is_dict()? => p,
            _ => {
                catalog.dict_put("Perms", doc.new_dict()?)?;
                catalog
                    .get_dict("Perms")?
                    .ok_or_else(|| Error::InvalidArgument("no permissions made".into()))?
            }
        };
        perms.dict_put("DocMDP", value.clone())?;
    }
    let num = value.as_indirect()?;
    field.dict_put("V", value)?;

    // 1: there are signatures; 2: save by appending only.
    let flags = match form.get_dict("SigFlags")? {
        Some(f) if f.is_int()? => f.as_int()?,
        _ => 0,
    };
    if flags & 3 != 3 {
        form.dict_put("SigFlags", PdfObject::new_int(flags | 3)?)?;
    }
    Ok((forms::full_name(&field)?, num))
}

/// A field for a signature, over `rect` (view space) on `page`, or one of no size.
fn new_widget(doc: &mut PdfDocument, page: usize, rect: Option<Rect>) -> Result<PdfObject> {
    let index = i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?;
    if index >= doc.page_count()? {
        return Err(Error::PageOutOfRange(page));
    }
    let mut page = doc.find_page(index)?;
    let geometry = PageGeometry::new(&read_page_boxes(&page)?);
    let mut widget = doc.new_dict()?;
    widget.dict_put("Type", PdfObject::new_name("Annot")?)?;
    widget.dict_put("Subtype", PdfObject::new_name("Widget")?)?;
    widget.dict_put("FT", PdfObject::new_name("Sig")?)?;
    // Printed, and locked in its place, as Acrobat writes them.
    widget.dict_put("F", PdfObject::new_int(4 | 128)?)?;
    widget.dict_put("P", page.clone())?;
    let on_page = match rect {
        Some(rect) => geometry.view_rect_to_user(rect.normalized()).normalized(),
        None => Rect::new(0.0, 0.0, 0.0, 0.0),
    };
    widget.dict_put("Rect", objects::rect_array(doc, on_page)?)?;
    if rect.is_some() {
        let mut border = doc.new_dict()?;
        border.dict_put("W", PdfObject::new_int(0)?)?;
        widget.dict_put("BS", border)?;
        // Upright on a turned page.
        if geometry.rotation != 0 {
            let mut look = doc.new_dict()?;
            look.dict_put("R", PdfObject::new_int(geometry.rotation)?)?;
            widget.dict_put("MK", look)?;
        }
    } else {
        // PDF/A wants an appearance even of what doesn't show.
        let mut form = doc.new_dict()?;
        form.dict_put("Type", PdfObject::new_name("XObject")?)?;
        form.dict_put("Subtype", PdfObject::new_name("Form")?)?;
        form.dict_put("BBox", objects::real_array(doc, &[0.0; 4])?)?;
        form.dict_put("Resources", doc.new_dict()?)?;
        let form = doc.add_stream(
            &mupdf::Buffer::from_copied_bytes(b"\n")?,
            Some(&form),
            false,
        )?;
        let mut ap = doc.new_dict()?;
        ap.dict_put("N", form)?;
        widget.dict_put("AP", ap)?;
    }
    let widget = doc.add_object(&widget)?;
    let mut annots = objects::child_array(doc, &mut page, "Annots")?;
    annots.array_push(widget.clone())?;
    let name = tree::Names::read(doc)?.numbered("Signature");
    tree::attach(doc, &widget, &name)?;
    Ok(widget)
}

/// The reference that makes a signature a certification.
fn certifies(doc: &PdfDocument, request: &Request) -> Result<Option<PdfObject>> {
    let Some(permission) = request.certify else {
        return Ok(None);
    };
    let mut params = doc.new_dict()?;
    params.dict_put("Type", PdfObject::new_name("TransformParams")?)?;
    params.dict_put("P", PdfObject::new_int(i32::from(permission))?)?;
    params.dict_put("V", PdfObject::new_name("1.2")?)?;
    let mut reference = doc.new_dict()?;
    reference.dict_put("Type", PdfObject::new_name("SigRef")?)?;
    reference.dict_put("TransformMethod", PdfObject::new_name("DocMDP")?)?;
    reference.dict_put("TransformParams", params)?;
    Ok(Some(reference))
}

/// The reference of a signature in a field whose `/Lock` names fields that may not be
/// filled in once it is signed.
fn locks(doc: &PdfDocument, field: &PdfObject) -> Result<Option<PdfObject>> {
    let Some(lock) = field.get_dict("Lock")? else {
        return Ok(None);
    };
    let Some(action) = lock.get_dict("Action")? else {
        return Ok(None);
    };
    let mut params = doc.new_dict()?;
    params.dict_put("Type", PdfObject::new_name("TransformParams")?)?;
    params.dict_put("Action", action)?;
    if let Some(fields) = lock.get_dict("Fields")? {
        params.dict_put("Fields", fields)?;
    }
    params.dict_put("V", PdfObject::new_name("1.2")?)?;
    let mut reference = doc.new_dict()?;
    reference.dict_put("Type", PdfObject::new_name("SigRef")?)?;
    reference.dict_put("TransformMethod", PdfObject::new_name("FieldMDP")?)?;
    reference.dict_put("TransformParams", params)?;
    reference.dict_put("Data", doc.catalog()?)?;
    Ok(Some(reference))
}

/// The small type of a signature: one line for each thing it says.
fn details(certificate: &Certificate, request: &Request) -> Vec<String> {
    let mut out = vec![format!("Digitally signed by {}", certificate.name())];
    // `D:YYYYMMDDHHmmSS+HH'mm'`, written to be read.
    let date = meta::pdf_date_at(request.at, request.offset);
    let part = |range| date.get(range).unwrap_or_default();
    out.push(format!(
        "Date: {}-{}-{} {}:{}:{} {}:{}",
        part(2..6),
        part(6..8),
        part(8..10),
        part(10..12),
        part(12..14),
        part(14..16),
        part(16..19),
        part(20..22),
    ));
    if let Some(reason) = request.reason() {
        out.push(format!("Reason: {reason}"));
    }
    if let Some(location) = request.location() {
        out.push(format!("Location: {location}"));
    }
    out
}

/// Draws the signature into its widget: the signature's picture, or the name in large type,
/// beside the details, or above them where the box is tall.
fn write_look(
    doc: &mut PdfDocument,
    widget: &mut PdfObject,
    certificate: &Certificate,
    request: &Request,
) -> Result<()> {
    let ink = request.look.ink.as_ref();
    let details = request.look.details.then(|| details(certificate, request));
    appearance::write_drawn(doc, widget, |doc, w, h| {
        let mut resources = doc.new_dict()?;
        let mut out = String::new();
        // The large part's box, and the details': beside each other, or one above the other.
        let gap = (w.min(h) * 0.06).clamp(1.0, 6.0);
        let (large, small) = if details.is_none() {
            ((0.0, 0.0, w, h), None)
        } else if w >= h * 1.6 {
            let half = (w - gap) / 2.0;
            ((0.0, 0.0, half, h), Some((half + gap, 0.0, half, h)))
        } else {
            let half = (h - gap) / 2.0;
            ((0.0, half + gap, w, half), Some((0.0, 0.0, w, half)))
        };
        let name = certificate.name();
        let mut text = Vec::new();
        if ink.is_none() {
            text.push(name);
        }
        let first = text.len();
        text.extend(details.iter().flatten().cloned());
        if let Some(ink) = ink {
            let (form, bbox) = signature_form(doc, ink)?;
            let mut xobjects = doc.new_dict()?;
            xobjects.dict_put("Ink", form)?;
            resources.dict_put("XObject", xobjects)?;
            let (x, y, w, h) = large;
            let scale = (w / bbox.width()).min(h / bbox.height());
            let num = appearance::num;
            out += &format!(
                "q\n{0} 0 0 {0} {1} {2} cm\n/Ink Do\nQ\n",
                num(scale),
                num(x + (w - bbox.width() * scale) / 2.0 - bbox.x0 * scale),
                num(y + (h - bbox.height() * scale) / 2.0 - bbox.y0 * scale),
            );
        }
        if !text.is_empty() {
            let set = appearance::FittedText::new(doc, &text.join("\n"))?;
            let mut put = |from, to, (x, y, w, h): (f64, f64, f64, f64), most| {
                let fitted = set.fit(from, to, w, h, most);
                let top = y + h - (h - fitted.height()).max(0.0) / 2.0;
                out += &set.draw(fitted, x, top, Rgb::BLACK);
            };
            if first == 1 {
                put(0, 1, large, 48.0);
            }
            if let Some(small) = small {
                put(first, text.len(), small, 12.0);
            }
            resources.dict_put("Font", set.fonts.clone())?;
        }
        Ok((out, resources))
    })
}

/// The look of a signature by `certificate`, `width` by `height` points, drawn at `scale`:
/// what `request` would show, for the dialog.
pub fn preview(
    certificate: &Certificate,
    request: &Request,
    width: f64,
    height: f64,
    scale: f32,
) -> Result<RgbaImage> {
    let size = Rect::new(0.0, 0.0, width, height);
    let ok = |v: f64| v.is_finite() && (1.0..=14_400.0).contains(&v);
    if !ok(width) || !ok(height) {
        return Err(Error::InvalidArgument("the box has no usable size".into()));
    }
    let mut doc = PdfDocument::new();
    doc.new_page(mupdf::Size::new(width as f32, height as f32))?;
    let mut widget = new_widget(&mut doc, 0, Some(size))?;
    // MuPDF draws its own mark over a signature field without a signature.
    let mut value = doc.new_dict()?;
    value.dict_put("Type", PdfObject::new_name("Sig")?)?;
    widget.dict_put("V", value)?;
    write_look(&mut doc, &mut widget, certificate, request)?;
    render::render_rgba(&render::display_list_hiding(&doc, 0, &[])?, scale, None)
}

/// Fills the signature into `file`, which has room for it: `value` is its dictionary's
/// object number, `room` how many bytes it may take, with the stamp of `time_server`.
fn fill_in(
    file: &Path,
    password: Option<&str>,
    identity: &SigningIdentity,
    value: i32,
    room: usize,
    time_server: Option<&str>,
) -> Result<()> {
    let missing = || Error::InvalidArgument("the signature's place is not in the file".into());
    let start = {
        let doc = unlocked(ffi::open_pdf_shared(file)?, password)?;
        let place = ffi::object_place(&doc, value)?;
        if place.container().is_some() {
            return Err(missing());
        }
        u64::try_from(place.offset).map_err(|_| missing())?
    };
    let mut file = OpenOptions::new().read(true).write(true).open(file)?;
    let len = file.metadata()?.len();
    if len > MAX_FILE {
        return Err(Error::TooLargeToSign);
    }
    file.seek(SeekFrom::Start(start))?;
    let mut object = Vec::new();
    // The dictionary begins with both; what else it says is short.
    Read::by_ref(&mut file)
        .take(room as u64 * 2 + 4096)
        .read_to_end(&mut object)?;
    let find = |what: &[u8]| object.windows(what.len()).position(|w| w == what);

    let contents = find(format!("<{}>", "00".repeat(room)).as_bytes()).ok_or_else(missing)?;
    let digits = UNKNOWN.to_string();
    let first = find(digits.as_bytes()).ok_or_else(missing)?;
    let end = first
        + object[first..]
            .iter()
            .position(|&b| b == b']')
            .ok_or_else(missing)?;
    if String::from_utf8_lossy(&object[first..end])
        .split_ascii_whitespace()
        .ne([&digits; 3])
    {
        return Err(missing());
    }

    let before = start + contents as u64;
    let after = before + room as u64 * 2 + 2;
    let range = format!("{before} {after} {}", len - after);
    let width = end - first;
    file.seek(SeekFrom::Start(start + first as u64))?;
    file.write_all(format!("{range:<width$}").as_bytes())?;

    let mut hash = ring::digest::Context::new(identity.hash().algorithm());
    digest(&mut file, 0, before, &mut hash)?;
    digest(&mut file, after, len, &mut hash)?;
    let signature = identity.container(hash.finish().as_ref(), time_server)?;
    if signature.len() > room {
        return Err(Error::InvalidArgument(
            "the signature is longer than its place".into(),
        ));
    }
    let hex: String = signature.iter().map(|b| format!("{b:02X}")).collect();
    file.seek(SeekFrom::Start(before + 1))?;
    file.write_all(hex.as_bytes())?;
    file.sync_all()?;
    Ok(())
}

/// Hashes the bytes of `file` from `from` up to `to`.
fn digest(file: &mut File, from: u64, to: u64, hash: &mut ring::digest::Context) -> Result<()> {
    file.seek(SeekFrom::Start(from))?;
    let mut buffer = vec![0; 1 << 16];
    let mut left = to - from;
    while left > 0 {
        let most = buffer
            .len()
            .min(usize::try_from(left).unwrap_or(usize::MAX));
        file.read_exact(&mut buffer[..most])?;
        hash.update(&buffer[..most]);
        left -= most as u64;
    }
    Ok(())
}

/// Checks the file as any signed file is checked: the new signature must hold, and be over
/// all of the file.
fn check(file: &Path, password: Option<&str>, at: i64, field: &str) -> Result<()> {
    struct Nobody;
    impl TrustStore for Nobody {
        fn judge(&self, _: &Certificate, _: &[Certificate], _: i64) -> Identity {
            Identity::Unknown
        }
    }
    let holds = check_file_at(file, password, &[], &Nobody, at)?
        .iter()
        .any(|s| s.name == field && s.document == DocumentState::Unchanged && !s.later);
    if holds {
        Ok(())
    } else {
        Err(Error::InvalidArgument(
            "the signature made does not check out".into(),
        ))
    }
}
