//! Fill & Sign (section 6.15, ADR 0045): text, marks and signatures placed anywhere on a
//! page, for forms without fields, written as Acrobat's Fill & Sign writes them.
//!
//! **Where they are.** Not annotations: each item is a form XObject drawn into the page's
//! content, so every reader shows and prints it as part of the page, and Acrobat reads it
//! back as its own Fill & Sign item, which it can change again. The page's content ends
//! with `/ADBE_FillSign BMC q 1 w /Fm0 Do Q EMC`, drawn from the page's initial graphics
//! state; `/Fm0` is a container (its `/ADBE_FillSign /Subtype /page`) drawing containers
//! of items (`/excludedFields`, `/fields`), which draw the items: new items go to
//! `/fields`, in Acrobat's optional content group, until a signature moves them all to
//! `/excludedFields` ([`seal`]). Each XObject carries
//! Acrobat's private `/ADBE_FillSign << /Type /FillSignData /Subtype … >>`: `/text`,
//! `/check`, `/x`, `/dot`, `/line`, `/roundrect` or `/signature`, with `/FieldColor`, and
//! for text `/AutoWidth`, `/Size` (its box), `/Text` (a hash of the text, `text::hash`) and
//! `/CharSpacing` for comb text. A container's `/BBox` holds everything it draws (it
//! clips). The catalog gets `/ADBE_FillSignInfo << /Version 100 >>`.
//!
//! **What Lectrix writes** is read from a file Acrobat DC made (2026-12-13), with these
//! differences: text in the standard Helvetica (Courier for comb text) where Windows-1252
//! has it, else in installed fonts embedded as subsets, as form fields are written (ADR
//! 0038), where Acrobat embeds Arial; a drawn signature as vector strokes, where Acrobat
//! keeps a picture; a signature without Acrobat's `/AssetID` and `/FieldOwner`, which name
//! the Adobe account it belongs to.
//!
//! **Changes** keep what Acrobat wrote: an item moved or scaled gets a new `/Matrix` and
//! nothing else; an item whose text, size or colour changes is drawn anew in its place,
//! with its `/ADBE_FillSign` keys updated and the others kept.

mod draw;
pub mod image;
mod text;

use mupdf::Buffer;
use mupdf::pdf::{PdfDocument, PdfObject};

use crate::annot::Rgb;
use crate::error::{Error, Result};
use crate::fonts::fallback::{self, Look};
use crate::forms::appearance::text_run;
use crate::forms::{name_of, object_number};
use crate::geometry::{Affine, PageGeometry, Point, Rect, read_page_boxes};
use crate::objects;

pub use draw::{ASCENT, DESCENT, LINE_BOX, LINE_HEIGHT};

/// Acrobat's hash of a Fill & Sign text (its `/Text`): Java's `String.hashCode`.
pub fn acrobat_hash(text: &str) -> i32 {
    text::hash(text)
}

/// What a Fill & Sign item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Text,
    Check,
    Cross,
    Dot,
    Line,
    /// An oval round an answer (Acrobat's rounded rectangle).
    Oval,
    /// A signature or initials, drawn, typed or from a picture.
    Signature,
}

impl ItemKind {
    /// Acrobat's `/ADBE_FillSign /Subtype`.
    pub fn subtype(self) -> &'static str {
        match self {
            ItemKind::Text => "text",
            ItemKind::Check => "check",
            ItemKind::Cross => "x",
            ItemKind::Dot => "dot",
            ItemKind::Line => "line",
            ItemKind::Oval => "roundrect",
            ItemKind::Signature => "signature",
        }
    }

    pub fn from_subtype(s: &[u8]) -> Option<ItemKind> {
        Some(match s {
            b"text" => ItemKind::Text,
            b"check" => ItemKind::Check,
            b"x" => ItemKind::Cross,
            b"dot" => ItemKind::Dot,
            b"line" => ItemKind::Line,
            b"roundrect" => ItemKind::Oval,
            b"signature" => ItemKind::Signature,
            _ => return None,
        })
    }

    /// A check, cross or dot: a square that scales as a whole.
    pub fn is_mark(self) -> bool {
        matches!(self, ItemKind::Check | ItemKind::Cross | ItemKind::Dot)
    }

    /// Its name in undo steps.
    pub fn label(self) -> &'static str {
        match self {
            ItemKind::Text => "text",
            ItemKind::Check => "check mark",
            ItemKind::Cross => "cross",
            ItemKind::Dot => "dot",
            ItemKind::Line => "line",
            ItemKind::Oval => "oval",
            ItemKind::Signature => "signature",
        }
    }
}

/// A Fill & Sign item of a page, Lectrix's or Acrobat's.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub page: usize,
    /// The object number of its XObject.
    pub id: u32,
    pub kind: ItemKind,
    /// Where it is, in view space.
    pub rect: Rect,
    /// A text item's text, lines joined by `\n`; `None` for other kinds, and for text that
    /// can't be read back (it can be moved and deleted, not changed).
    pub text: Option<String>,
    /// A text item's font size; a mark's side; a line's or oval's stroke; 0 for a
    /// signature. In points of the page as shown.
    pub size: f64,
    pub color: Rgb,
    /// A comb text's spacing between characters, in points.
    pub char_spacing: f64,
    /// A text item's font, as [`crate::fonts::fallback::text_families`] names it, or
    /// "Helvetica", "Times" or "Courier" for a standard font; `None` for other kinds.
    pub font: Option<String>,
    /// It stands upright on the page as shown (items Lectrix and Acrobat make do, until
    /// turned).
    pub upright: bool,
    /// How far it is turned on the page as shown, in degrees clockwise, in (-180, 180].
    pub angle: f64,
    /// Its box before it was turned, round the same centre, in view space: `rect` for an
    /// item not turned.
    pub frame: Rect,
    /// It is drawn without skew or mirroring, so it can be turned, and resized in its own
    /// frame; an item that isn't can be moved, scaled and deleted.
    pub turnable: bool,
    /// It was put on a field found on the page (Acrobat's `/DetectedField`).
    pub detected: bool,
}

/// A drawn signature: strokes in the drawing's own units, y down, in a box `width` by
/// `height` (the strokes and their pen inside it), with a pen `pen` wide.
#[derive(Debug, Clone, PartialEq)]
pub struct Strokes {
    pub width: f64,
    pub height: f64,
    pub pen: f64,
    pub lines: Vec<Vec<[f64; 2]>>,
}

/// A signature's picture, its paper made transparent (`image::from_file`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignatureImage {
    pub width: u32,
    pub height: u32,
    /// Rows of RGBA pixels, not premultiplied.
    pub rgba: Vec<u8>,
}

/// What a signature or initials show.
#[derive(Debug, Clone, PartialEq)]
pub enum SignatureInk {
    Strokes(Strokes),
    /// A name in an installed font (`fallback::handwriting_families`).
    Typed {
        text: String,
        font: String,
    },
    Image(SignatureImage),
}

/// An item to place.
#[derive(Debug, Clone, PartialEq)]
pub struct NewItem {
    pub page: usize,
    pub kind: ItemKind,
    /// In view space. Text: its top-left corner (the size comes from `size`). Marks: the
    /// square, of side `size`, at its top-left corner. Lines and ovals: the box. Signature:
    /// its top-left corner and height (the width follows from the signature).
    pub rect: Rect,
    pub text: String,
    /// Text: the font size; marks: the side; lines and ovals: the stroke.
    pub size: f64,
    pub color: Rgb,
    /// Comb text: the spacing between characters (written in Courier).
    pub char_spacing: f64,
    /// Text: its font ([`Item::font`]); `None` for Helvetica.
    pub font: Option<String>,
    /// It was put on a field Lectrix found on the page (Acrobat's `/DetectedField`).
    pub detected: bool,
    pub ink: Option<SignatureInk>,
}

/// A change of Fill & Sign items, one undo step.
#[derive(Debug, Clone, PartialEq)]
pub enum FillSignEdit {
    Add {
        item: NewItem,
        /// Initials rather than a signature (for the step's name).
        initials: bool,
    },
    /// A text item's text, and its font size if that changes with it (text shrunk to fit
    /// its line); empty text deletes it.
    SetText {
        page: usize,
        id: u32,
        text: String,
        size: Option<f64>,
    },
    /// Items moved (`resize` false) or one resized, to these view rectangles: each its
    /// box before it was turned ([`Item::frame`]), which turns with it round its centre.
    SetRects {
        rects: Vec<(usize, u32, Rect)>,
        resize: bool,
    },
    /// Items turned round their centres, to these angles (degrees clockwise, as
    /// [`Item::angle`]).
    Rotate {
        items: Vec<(usize, u32, f64)>,
    },
    /// The items of a clip ([`copy_items`]) put on `page`, moved by (`dx`, `dy`) view
    /// points from where they were on theirs.
    Paste {
        page: usize,
        clip: Vec<u8>,
        dx: f64,
        dy: f64,
    },
    /// Items' size (see [`Item::size`]), colour or font (text alone).
    SetStyle {
        items: Vec<(usize, u32)>,
        size: Option<f64>,
        color: Option<Rgb>,
        font: Option<String>,
    },
    Delete {
        items: Vec<(usize, u32)>,
    },
}

/// Sizes allowed, in points.
const MIN_TEXT: f64 = 4.0;
const MAX_TEXT: f64 = 144.0;
const MIN_SIDE: f64 = 2.0;
const MAX_SIDE: f64 = 2000.0;

impl FillSignEdit {
    /// The undo step's name.
    pub fn name(&self) -> String {
        match self {
            FillSignEdit::Add { initials: true, .. } => "Add initials".into(),
            FillSignEdit::Add { item, .. } => format!("Add {}", item.kind.label()),
            FillSignEdit::SetText { text, .. } if text.trim().is_empty() => "Delete text".into(),
            FillSignEdit::SetText { .. } => "Edit text".into(),
            FillSignEdit::SetRects { resize: true, .. } => "Resize".into(),
            FillSignEdit::SetRects { rects, .. } if rects.len() > 1 => {
                format!("Move {} items", rects.len())
            }
            FillSignEdit::SetRects { .. } => "Move".into(),
            FillSignEdit::Rotate { items } if items.len() > 1 => {
                format!("Rotate {} items", items.len())
            }
            FillSignEdit::Rotate { .. } => "Rotate".into(),
            FillSignEdit::Paste { clip, .. } => match read_clip(clip).map(|c| c.len()) {
                Ok(n) if n > 1 => format!("Paste {n} items"),
                _ => "Paste".into(),
            },
            FillSignEdit::SetStyle { color: Some(_), .. } => "Change colour".into(),
            FillSignEdit::SetStyle { font: Some(_), .. } => "Change font".into(),
            FillSignEdit::SetStyle { .. } => "Change size".into(),
            FillSignEdit::Delete { items } if items.len() > 1 => {
                format!("Delete {} items", items.len())
            }
            FillSignEdit::Delete { .. } => "Delete".into(),
        }
    }

    /// The step's name with what the document knows: "Move check mark".
    pub(crate) fn step_name(&self, doc: &PdfDocument) -> String {
        let single = match self {
            FillSignEdit::SetRects { rects, .. } if rects.len() == 1 => {
                Some((rects[0].0, rects[0].1))
            }
            FillSignEdit::Rotate { items } if items.len() == 1 => Some((items[0].0, items[0].1)),
            FillSignEdit::Delete { items } | FillSignEdit::SetStyle { items, .. }
                if items.len() == 1 =>
            {
                Some(items[0])
            }
            _ => None,
        };
        let name = self.name();
        let Some((page, id)) = single else {
            return name;
        };
        match kind_of(doc, page, id) {
            Some(kind) => match self {
                FillSignEdit::SetStyle { .. } => format!("{name} of {}", kind.label()),
                _ => format!("{name} {}", kind.label()),
            },
            None => name,
        }
    }

    /// The pages it touches.
    pub fn pages(&self) -> Vec<usize> {
        match self {
            FillSignEdit::Add { item, .. } => vec![item.page],
            FillSignEdit::SetText { page, .. } => vec![*page],
            FillSignEdit::SetRects { rects, .. } => rects.iter().map(|r| r.0).collect(),
            FillSignEdit::Rotate { items } => items.iter().map(|r| r.0).collect(),
            FillSignEdit::Paste { page, .. } => vec![*page],
            FillSignEdit::SetStyle { items, .. } | FillSignEdit::Delete { items } => {
                items.iter().map(|i| i.0).collect()
            }
        }
    }

    pub fn validate(&self) -> Result<()> {
        let finite = |r: &Rect| [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite());
        match self {
            FillSignEdit::Add { item, .. } => {
                if !finite(&item.rect) || !item.size.is_finite() || !item.char_spacing.is_finite() {
                    return Err(Error::InvalidArgument(
                        "the item's place is not a number".into(),
                    ));
                }
                match item.kind {
                    ItemKind::Text if item.text.trim().is_empty() => {
                        Err(Error::InvalidArgument("a text item needs some text".into()))
                    }
                    ItemKind::Text if !(MIN_TEXT..=MAX_TEXT).contains(&item.size) => {
                        Err(Error::InvalidArgument(format!(
                            "a font size of {} is out of range",
                            item.size
                        )))
                    }
                    ItemKind::Signature if item.ink.is_none() => Err(Error::InvalidArgument(
                        "a signature needs what it shows".into(),
                    )),
                    ItemKind::Signature if item.rect.height() < MIN_SIDE => {
                        Err(Error::InvalidArgument("the signature is too small".into()))
                    }
                    _ if !item.kind.is_mark() || (MIN_SIDE..=MAX_SIDE).contains(&item.size) => {
                        Ok(())
                    }
                    _ => Err(Error::InvalidArgument(format!(
                        "a size of {} is out of range",
                        item.size
                    ))),
                }
            }
            FillSignEdit::SetRects { rects, .. } if rects.iter().any(|r| !finite(&r.2)) => Err(
                Error::InvalidArgument("an item's place is not a number".into()),
            ),
            FillSignEdit::SetStyle { size: Some(s), .. }
                if !s.is_finite() || *s <= 0.0 || *s > MAX_SIDE =>
            {
                Err(Error::InvalidArgument(format!(
                    "a size of {s} is out of range"
                )))
            }
            FillSignEdit::SetRects { rects, .. } if rects.is_empty() => {
                Err(Error::InvalidArgument("no items to move".into()))
            }
            FillSignEdit::Rotate { items } if items.is_empty() => {
                Err(Error::InvalidArgument("no items to turn".into()))
            }
            FillSignEdit::Rotate { items } if items.iter().any(|i| !i.2.is_finite()) => Err(
                Error::InvalidArgument("an item's angle is not a number".into()),
            ),
            FillSignEdit::Paste { dx, dy, .. } if !dx.is_finite() || !dy.is_finite() => Err(
                Error::InvalidArgument("where to paste is not a number".into()),
            ),
            FillSignEdit::Paste { clip, .. } => match read_clip(clip) {
                Ok(items) if !items.is_empty() => Ok(()),
                _ => Err(Error::InvalidArgument(
                    "the clipboard holds no Fill & Sign items".into(),
                )),
            },
            FillSignEdit::SetStyle { items, .. } | FillSignEdit::Delete { items }
                if items.is_empty() =>
            {
                Err(Error::InvalidArgument("no items picked".into()))
            }
            _ => Ok(()),
        }
    }

    /// Applies the change; returns the items it made (page, object number) and whether it
    /// placed a signature. With `sealed`, a signature was placed since the document was
    /// opened or saved, so new items go into `/excludedFields` ([`seal`]).
    pub(crate) fn apply(
        &self,
        doc: &mut PdfDocument,
        sealed: bool,
    ) -> Result<(Vec<(usize, u32)>, bool)> {
        self.apply_edit(doc, sealed).map_err(|e| match e {
            Error::UnwritableText(chars) => Error::UnwritableItemText(chars),
            e => e,
        })
    }

    fn apply_edit(&self, doc: &mut PdfDocument, sealed: bool) -> Result<(Vec<(usize, u32)>, bool)> {
        let made: Result<Vec<(usize, u32)>> = match self {
            FillSignEdit::Add { item, .. } => {
                let signs = item.kind == ItemKind::Signature;
                if signs {
                    seal(doc)?;
                }
                let id = add(doc, item, sealed || signs)?;
                return Ok((vec![(item.page, id)], signs));
            }
            FillSignEdit::Paste { page, clip, dx, dy } => {
                let (ids, signs) = paste(doc, *page, clip, *dx, *dy, sealed)?;
                return Ok((ids.into_iter().map(|id| (*page, id)).collect(), signs));
            }
            FillSignEdit::SetText {
                page,
                id,
                text,
                size,
            } => {
                let found = locate(doc, *page, *id)?;
                if text.trim().is_empty() {
                    remove(doc, &found)?;
                } else {
                    let item = read_item(doc, *page, &found, &geometry_of(doc, *page)?)?
                        .ok_or_else(not_found)?;
                    if item.kind != ItemKind::Text {
                        return Err(Error::InvalidArgument("only a text item has text".into()));
                    }
                    let mut new = item.clone();
                    new.text = Some(text.clone());
                    if let Some(size) = size {
                        new.size = size.clamp(MIN_TEXT, MAX_TEXT);
                    }
                    // Its first line starts where it did.
                    redraw(doc, &found, &item, &new, corner(&item.frame, item.angle))?;
                }
                refresh_boxes(doc, *page)?;
                Ok(Vec::new())
            }
            FillSignEdit::SetRects { rects, resize } => {
                for &(page, id, rect) in rects {
                    set_rect(doc, page, id, rect.normalized(), *resize)?;
                }
                for page in self.pages() {
                    refresh_boxes(doc, page)?;
                }
                Ok(Vec::new())
            }
            FillSignEdit::Rotate { items } => {
                for &(page, id, angle) in items {
                    let found = locate(doc, page, id)?;
                    let geometry = geometry_of(doc, page)?;
                    let item = read_item(doc, page, &found, &geometry)?.ok_or_else(not_found)?;
                    if !item.turnable {
                        return Err(Error::InvalidArgument(
                            "the item is drawn slanted or mirrored, so it can't be turned".into(),
                        ));
                    }
                    let delta = normal_angle(angle - item.angle);
                    let (cx, cy) = centre(&item.frame);
                    let turned = Affine::translate(-cx, -cy)
                        .then(&turn(delta))
                        .then(&Affine::translate(cx, cy));
                    retransform(doc, &found, &geometry, &turned)?;
                }
                for page in self.pages() {
                    refresh_boxes(doc, page)?;
                }
                Ok(Vec::new())
            }
            FillSignEdit::SetStyle {
                items,
                size,
                color,
                font,
            } => {
                for &(page, id) in items {
                    let found = locate(doc, page, id)?;
                    let geometry = geometry_of(doc, page)?;
                    let item = read_item(doc, page, &found, &geometry)?.ok_or_else(not_found)?;
                    if let Some(new) = restyled(&item, *size, *color, font.as_deref()) {
                        // Text keeps where its first line starts; the rest their centres.
                        let anchor = if item.kind == ItemKind::Text {
                            corner(&item.frame, item.angle)
                        } else {
                            corner(&new.frame, new.angle)
                        };
                        redraw(doc, &found, &item, &new, anchor)?;
                    } else if let (Some(size), ItemKind::Signature) = (size, item.kind) {
                        // A signature's size is its height, its top-left corner kept.
                        let r = item.frame;
                        let k = size / r.height().max(1e-6);
                        let to = Rect::new(r.x0, r.y0, r.x0 + r.width() * k, r.y0 + r.height() * k);
                        reframe(doc, &found, &geometry, &item, to)?;
                    }
                }
                for page in self.pages() {
                    refresh_boxes(doc, page)?;
                }
                Ok(Vec::new())
            }
            FillSignEdit::Delete { items } => {
                for &(page, id) in items {
                    let found = locate(doc, page, id)?;
                    remove(doc, &found)?;
                }
                for page in self.pages() {
                    refresh_boxes(doc, page)?;
                }
                Ok(Vec::new())
            }
        };
        made.map(|m| (m, false))
    }
}

fn not_found() -> Error {
    Error::InvalidArgument("the item is no longer on its page".into())
}

// ----- Reading -----

/// Where an item is in the page's containers.
struct Located {
    /// The container that draws it.
    group: PdfObject,
    /// Its name in the container's `/Resources /XObject`.
    name: String,
    obj: PdfObject,
    /// From the container's space to the page's user space.
    parent: Affine,
}

/// Acrobat's `/ADBE_FillSign /Subtype` of an XObject.
fn fill_sign_subtype(obj: &PdfObject) -> Result<Option<Vec<u8>>> {
    if !obj.is_dict()? {
        return Ok(None);
    }
    match obj.get_dict("ADBE_FillSign")? {
        Some(info) if info.is_dict()? => name_of(&info, "Subtype"),
        _ => Ok(None),
    }
}

fn is_container(subtype: &[u8]) -> bool {
    matches!(subtype, b"page" | b"excludedFields" | b"fields")
}

/// The `/XObject` entries of a resource-holding object, by name.
fn xobjects(obj: &PdfObject) -> Result<Vec<(String, PdfObject)>> {
    let Some(dict) = obj
        .get_dict("Resources")?
        .and_then(|r| r.get_dict("XObject").ok().flatten())
    else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for (key, value) in objects::dict_entries(&dict)? {
        if key.is_name()? {
            out.push((String::from_utf8_lossy(&key.as_name()?).into_owned(), value));
        }
    }
    Ok(out)
}

fn matrix_of(obj: &PdfObject) -> Result<Affine> {
    Ok(
        match obj
            .get_dict("Matrix")?
            .map(|m| objects::numbers(&m))
            .transpose()?
            .flatten()
        {
            Some(v) if v.len() == 6 => Affine {
                a: v[0],
                b: v[1],
                c: v[2],
                d: v[3],
                e: v[4],
                f: v[5],
            },
            _ => Affine::IDENTITY,
        },
    )
}

fn matrix_array(doc: &PdfDocument, m: &Affine) -> Result<PdfObject> {
    draw::reals(doc, &[m.a, m.b, m.c, m.d, m.e, m.f])
}

fn bbox_of(obj: &PdfObject) -> Result<Option<Rect>> {
    Ok(obj
        .get_dict("BBox")?
        .map(|b| objects::rect(&b))
        .transpose()?
        .flatten()
        .map(Rect::normalized))
}

/// The page's own Fill & Sign container: its name in the page's resources, and itself.
fn page_container(page: &PdfObject) -> Result<Option<(String, PdfObject)>> {
    for (name, obj) in xobjects(page)? {
        if fill_sign_subtype(&obj)?.as_deref() == Some(b"page") {
            return Ok(Some((name, obj)));
        }
    }
    Ok(None)
}

/// Every item under `group` (whose space `parent` maps to user space), in drawing order of
/// the resources.
fn walk(group: &PdfObject, parent: Affine, depth: usize, out: &mut Vec<Located>) -> Result<()> {
    if depth > 8 {
        return Ok(());
    }
    for (name, child) in xobjects(group)? {
        let Some(subtype) = fill_sign_subtype(&child)? else {
            continue;
        };
        if is_container(&subtype) {
            let inner = matrix_of(&child)?.then(&parent);
            walk(&child, inner, depth + 1, out)?;
        } else if ItemKind::from_subtype(&subtype).is_some() && child.is_indirect()? {
            out.push(Located {
                group: group.clone(),
                name,
                obj: child,
                parent,
            });
        }
    }
    Ok(())
}

fn located_items(doc: &PdfDocument, page: usize) -> Result<Vec<Located>> {
    let page_no = i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?;
    let page_obj = doc.find_page(page_no)?;
    let mut out = Vec::new();
    if let Some((_, container)) = page_container(&page_obj)? {
        // Drawn from the page's initial state (Lectrix's and Acrobat's wrapping).
        walk(&container, matrix_of(&container)?, 0, &mut out)?;
    }
    Ok(out)
}

/// What draws the items `ids` of `page` alone (`render::Part::FillSignAlone`): the page's
/// Fill & Sign container, and the page's other items, to leave out. `None` if the page has
/// no container.
pub fn drawn_alone(
    doc: &PdfDocument,
    page: usize,
    ids: &[u32],
) -> Result<Option<(PdfObject, Vec<u32>)>> {
    let page_no = i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?;
    let Some((_, container)) = page_container(&doc.find_page(page_no)?)? else {
        return Ok(None);
    };
    let mut others = Vec::new();
    for found in located_items(doc, page)? {
        if let Some(n) = object_number(&found.obj)?
            && !ids.contains(&n)
        {
            others.push(n);
        }
    }
    Ok(Some((container, others)))
}

fn locate(doc: &PdfDocument, page: usize, id: u32) -> Result<Located> {
    for found in located_items(doc, page)? {
        if object_number(&found.obj)? == Some(id) {
            return Ok(found);
        }
    }
    Err(not_found())
}

fn kind_of(doc: &PdfDocument, page: usize, id: u32) -> Option<ItemKind> {
    let found = locate(doc, page, id).ok()?;
    ItemKind::from_subtype(&fill_sign_subtype(&found.obj).ok()??)
}

fn geometry_of(doc: &PdfDocument, page: usize) -> Result<PageGeometry> {
    let page_no = i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?;
    Ok(PageGeometry::new(&read_page_boxes(
        &doc.find_page(page_no)?,
    )?))
}

/// The Fill & Sign items of `page`.
pub fn page_items(doc: &PdfDocument, page: usize) -> Result<Vec<Item>> {
    let geometry = geometry_of(doc, page)?;
    let mut out = Vec::new();
    for found in located_items(doc, page)? {
        if let Some(item) = read_item(doc, page, &found, &geometry)? {
            out.push(item);
        }
    }
    Ok(out)
}

/// The Fill & Sign items of every page.
pub fn items(doc: &PdfDocument) -> Result<Vec<Item>> {
    let mut out = Vec::new();
    for page in 0..usize::try_from(doc.page_count()?).unwrap_or(0) {
        out.extend(page_items(doc, page)?);
    }
    Ok(out)
}

/// Whether any page has Fill & Sign items.
pub fn has_items(doc: &PdfDocument) -> Result<bool> {
    for page in 0..usize::try_from(doc.page_count()?).unwrap_or(0) {
        if !located_items(doc, page)?.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// From an item's own space to view space.
fn to_view(found: &Located, geometry: &PageGeometry) -> Result<Affine> {
    Ok(matrix_of(&found.obj)?
        .then(&found.parent)
        .then(&geometry.to_view))
}

/// How much an item's own units are scaled in view space.
fn scale_of(m: &Affine) -> f64 {
    (m.a * m.d - m.b * m.c).abs().sqrt()
}

/// The stroke width a drawing sets (`w`), if any.
fn stroke_of(content: &[u8]) -> Option<f64> {
    let s = String::from_utf8_lossy(content);
    let words: Vec<&str> = s.split_whitespace().collect();
    words
        .windows(2)
        .find(|w| w[1] == "w")
        .and_then(|w| w[0].parse::<f64>().ok())
        .filter(|w| *w > 0.0)
}

fn read_item(
    doc: &PdfDocument,
    page: usize,
    found: &Located,
    geometry: &PageGeometry,
) -> Result<Option<Item>> {
    let Some(kind) = fill_sign_subtype(&found.obj)?.and_then(|s| ItemKind::from_subtype(&s)) else {
        return Ok(None);
    };
    let Some(id) = object_number(&found.obj)? else {
        return Ok(None);
    };
    let Some(bbox) = bbox_of(&found.obj)? else {
        return Ok(None);
    };
    let m = to_view(found, geometry)?;
    let rect = m.apply_rect(bbox).normalized();
    let (angle, frame, turnable) = match decompose(&m) {
        Some((angle, sx, sy)) => {
            let c = m.apply(Point::new(
                (bbox.x0 + bbox.x1) / 2.0,
                (bbox.y0 + bbox.y1) / 2.0,
            ));
            let (w, h) = (bbox.width() * sx, bbox.height() * sy);
            (
                angle,
                Rect::new(c.x - w / 2.0, c.y - h / 2.0, c.x + w / 2.0, c.y + h / 2.0),
                true,
            )
        }
        None => (0.0, rect, false),
    };
    let upright = turnable && angle == 0.0;
    let info = found.obj.get_dict("ADBE_FillSign")?;
    let detected = match info
        .as_ref()
        .and_then(|i| i.get_dict("DetectedField").ok().flatten())
    {
        Some(d) => d.as_bool().unwrap_or(false),
        None => false,
    };
    let color = match info
        .as_ref()
        .and_then(|i| i.get_dict("FieldColor").ok().flatten())
        .map(|c| objects::numbers(&c))
        .transpose()?
        .flatten()
    {
        Some(v) if v.len() == 3 => Rgb {
            r: v[0] as f32,
            g: v[1] as f32,
            b: v[2] as f32,
        },
        Some(v) if v.len() == 1 => Rgb {
            r: v[0] as f32,
            g: v[0] as f32,
            b: v[0] as f32,
        },
        _ => Rgb::BLACK,
    };
    let scale = scale_of(&m);
    let char_spacing = info
        .as_ref()
        .and_then(|i| i.get_dict("CharSpacing").ok().flatten())
        .map(|c| objects::number(&c))
        .transpose()?
        .flatten()
        .unwrap_or(0.0)
        * scale;
    let (text, size) = match kind {
        ItemKind::Text => match text::read(doc, &found.obj)? {
            Some((text, size)) => {
                let hash = info
                    .as_ref()
                    .and_then(|i| i.get_dict("Text").ok().flatten())
                    .map(|t| t.as_int())
                    .transpose()?;
                // Acrobat's hash says whether the text was read right.
                if hash.is_none_or(|h| h == text::hash(&text)) {
                    (Some(text), size * scale)
                } else {
                    (None, size * scale)
                }
            }
            None => (None, 0.0),
        },
        k if k.is_mark() => (None, frame.width().min(frame.height())),
        ItemKind::Line | ItemKind::Oval => (
            None,
            stroke_of(&found.obj.read_stream()?).map_or(1.0, |t| t * scale),
        ),
        _ => (None, 0.0),
    };
    let font = match kind {
        ItemKind::Text => text::font_of(&found.obj)?,
        _ => None,
    };
    Ok(Some(Item {
        page,
        id,
        kind,
        rect,
        text,
        size,
        color,
        char_spacing,
        font,
        upright,
        angle,
        frame,
        turnable,
        detected,
    }))
}

// ----- Writing -----

/// What an item draws: its content stream, box and resources in its own space, and the
/// `/ADBE_FillSign` keys it adds to `/Type` and `/Subtype`.
struct Drawing {
    content: String,
    bbox: Rect,
    resources: Option<PdfObject>,
    /// Text: its `/Size`, `/Text` and `/AutoWidth`.
    text: Option<(f64, f64, i32)>,
}

/// The text as written: tabs as spaces, other control characters out, line breaks `\n`.
fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter_map(|c| match c {
            '\n' => Some('\n'),
            '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

/// The look and the installed face text is written in for `font` ([`Item::font`]): a
/// standard font's look and no face; an installed family's face, if it can be embedded;
/// Helvetica for none, or for a family that isn't installed (any more). Comb text is in
/// Courier.
fn text_font(
    font: Option<&str>,
    char_spacing: f64,
) -> (Look, Option<std::sync::Arc<fallback::Face>>) {
    if char_spacing != 0.0 {
        return (Look::Mono, None);
    }
    match font {
        None | Some("Helvetica") => (Look::Sans, None),
        Some("Times") => (Look::Serif, None),
        Some("Courier") => (Look::Mono, None),
        Some(family) => (Look::Sans, fallback::family_face(family)),
    }
}

fn text_drawing(
    doc: &mut PdfDocument,
    text: &str,
    size: f64,
    color: Rgb,
    char_spacing: f64,
    font: Option<&str>,
) -> Result<Drawing> {
    use crate::forms::appearance::{color_op, num};
    let text = clean(text);
    let (look, face) = text_font(font, char_spacing);
    let (fonts, lines) = text_run(doc, &text, look, face, size, char_spacing)?;
    let mut content = String::from("BT\n");
    for (i, line) in lines.iter().enumerate() {
        content += "/P BMC\n";
        if i == 0 {
            content += &color_op(color, false);
            content += "0 i\n";
            content += &format!(
                "{} Tc 0 Tw 0 Ts 100 Tz 0 Tr 1 0 0 1 0 0 Tm\n",
                num(char_spacing)
            );
        } else {
            content += &format!("0 -{} TD\n", num(size));
        }
        content += &line.ops;
        content += "EMC\n";
    }
    content += "ET\n";
    let n = lines.len().max(1) as f64;
    let width = lines.iter().map(|l| l.width).fold(0.0, f64::max).max(1.0);
    let bbox = Rect::new(
        0.0,
        -DESCENT * size - (n - 1.0) * size,
        width,
        ASCENT * size,
    );
    Ok(Drawing {
        content,
        bbox,
        resources: Some(draw::text_resources(doc, fonts)?),
        text: Some((width, LINE_BOX * size + (n - 1.0) * size, text::hash(&text))),
    })
}

/// A mark's, line's or oval's drawing, `w` by `h`, with `size` its side or stroke.
fn shape_drawing(kind: ItemKind, w: f64, h: f64, size: f64, color: Rgb) -> Drawing {
    let (content, bbox) = match kind {
        ItemKind::Line => (draw::line(w, h, size, color), Rect::new(0.0, 0.0, w, h)),
        ItemKind::Oval => (draw::oval(w, h, size, color), Rect::new(0.0, 0.0, w, h)),
        _ => (
            draw::mark(kind, size, color),
            Rect::new(0.0, 0.0, size, size),
        ),
    };
    Drawing {
        content,
        bbox,
        resources: None,
        text: None,
    }
}

/// A signature as a form XObject of its own, and its box (a digital signature's look).
pub(crate) fn signature_form(
    doc: &mut PdfDocument,
    ink: &SignatureInk,
) -> Result<(PdfObject, Rect)> {
    let drawing = signature_drawing(doc, ink, 100.0, Rgb::BLACK)?;
    let mut dict = doc.new_dict()?;
    dict.dict_put("Type", PdfObject::new_name("XObject")?)?;
    dict.dict_put("Subtype", PdfObject::new_name("Form")?)?;
    dict.dict_put("BBox", objects::rect_array(doc, drawing.bbox)?)?;
    let resources = match drawing.resources {
        Some(resources) => resources,
        None => doc.new_dict()?,
    };
    dict.dict_put("Resources", resources)?;
    let form = doc.add_stream(
        &Buffer::from_copied_bytes(drawing.content.as_bytes())?,
        Some(&dict),
        false,
    )?;
    Ok((form, drawing.bbox))
}

/// A signature's drawing, `height` high.
fn signature_drawing(
    doc: &mut PdfDocument,
    ink: &SignatureInk,
    height: f64,
    color: Rgb,
) -> Result<Drawing> {
    Ok(match ink {
        SignatureInk::Strokes(strokes) => {
            if strokes.height <= 0.0
                || strokes.width <= 0.0
                || strokes.lines.iter().all(Vec::is_empty)
            {
                return Err(Error::InvalidArgument(
                    "the signature has no strokes".into(),
                ));
            }
            let (content, bbox) = draw::strokes(strokes, height / strokes.height, color);
            Drawing {
                content,
                bbox,
                resources: None,
                text: None,
            }
        }
        SignatureInk::Typed { text, font } => {
            use crate::forms::appearance::color_op;
            let text = clean(text).replace('\n', " ");
            if text.trim().is_empty() {
                return Err(Error::InvalidArgument("the signature has no text".into()));
            }
            let face = fallback::family_face(font);
            let (ascent, descent) = face
                .as_ref()
                .and_then(|f| f.sfnt())
                .map(|s| {
                    let m = s.metrics();
                    (m.ascent / 1000.0, m.descent / 1000.0)
                })
                .filter(|(a, d)| a - d > 0.1)
                .unwrap_or((0.9, -0.3));
            let size = height / (ascent - descent);
            let (fonts, lines) = text_run(doc, &text, Look::Serif, face, size, 0.0)?;
            let width = lines.first().map_or(1.0, |l| l.width).max(1.0);
            let ops = lines.first().map(|l| l.ops.as_str()).unwrap_or_default();
            Drawing {
                content: format!("BT\n{}1 0 0 1 0 0 Tm\n{ops}ET\n", color_op(color, false)),
                bbox: Rect::new(0.0, descent * size, width, ascent * size),
                resources: Some(draw::text_resources(doc, fonts)?),
                text: None,
            }
        }
        SignatureInk::Image(image) => {
            if image.width == 0 || image.height == 0 {
                return Err(Error::InvalidArgument(
                    "the signature's picture is empty".into(),
                ));
            }
            let w = height * f64::from(image.width) / f64::from(image.height);
            let picture = draw::image_xobject(doc, image)?;
            Drawing {
                content: draw::picture(w, height),
                bbox: Rect::new(0.0, 0.0, w, height),
                resources: Some(draw::picture_resources(doc, picture)?),
                text: None,
            }
        }
    })
}

/// A turn by `deg` degrees clockwise in view space (y down).
fn turn(deg: f64) -> Affine {
    let (s, c) = deg.to_radians().sin_cos();
    Affine {
        a: c,
        b: s,
        c: -s,
        d: c,
        e: 0.0,
        f: 0.0,
    }
}

/// `deg` in (-180, 180], a whole number of degrees where it is one but for rounding.
fn normal_angle(deg: f64) -> f64 {
    let mut d = deg.rem_euclid(360.0);
    if d > 180.0 {
        d -= 360.0;
    }
    let whole = d.round();
    if (d - whole).abs() < 1e-6 {
        d = whole;
    }
    // Not -0.
    d + 0.0
}

/// How an item's own space is placed in view space by `m`: its turn (degrees clockwise)
/// and its scales across and up, or `None` for a drawing slanted or mirrored.
fn decompose(m: &Affine) -> Option<(f64, f64, f64)> {
    let sx = m.a.hypot(m.b);
    let sy = m.c.hypot(m.d);
    if sx < 1e-9 || sy < 1e-9 {
        return None;
    }
    let t = m.b.atan2(m.a);
    let (s, c) = t.sin_cos();
    // Its y axis (up) is shown a quarter turn before its x axis.
    let tol = 1e-3 * sy;
    if (m.c - sy * s).abs() > tol || (m.d + sy * c).abs() > tol {
        return None;
    }
    let deg = normal_angle(t.to_degrees());
    Some((if deg.abs() < 0.01 { 0.0 } else { deg }, sx, sy))
}

fn centre(r: &Rect) -> (f64, f64) {
    ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0)
}

/// Where the top-left corner of `frame` is once turned by `deg` round its centre.
fn corner(frame: &Rect, deg: f64) -> Point {
    let (cx, cy) = centre(frame);
    turn(deg)
        .then(&Affine::translate(cx, cy))
        .apply(Point::new(-frame.width() / 2.0, -frame.height() / 2.0))
}

/// The matrix that places an item's own space (y up) in view space with its origin at view
/// point `o`, turned by `deg` clockwise, as a matrix to user space.
fn placed(geometry: &PageGeometry, o: Point, deg: f64) -> Affine {
    let (s, c) = deg.to_radians().sin_cos();
    let u = |x: f64, y: f64| geometry.view_to_user(Point::new(x, y));
    let p0 = u(o.x, o.y);
    let px = u(o.x + c, o.y + s);
    let py = u(o.x + s, o.y - c);
    Affine {
        a: px.x - p0.x,
        b: px.y - p0.y,
        c: py.x - p0.x,
        d: py.y - p0.y,
        e: p0.x,
        f: p0.y,
    }
}

/// The origin, in view space, of a drawing turned by `deg` whose box's top-left corner is
/// at view point `top_left`.
fn origin_at(bbox: &Rect, top_left: Point, deg: f64) -> Point {
    let (s, c) = deg.to_radians().sin_cos();
    Point::new(
        top_left.x - bbox.x0 * c - bbox.y1 * s,
        top_left.y - bbox.x0 * s + bbox.y1 * c,
    )
}

/// The `/ADBE_FillSign` keys an item's style sets.
#[derive(Clone, Copy)]
struct Keys {
    color: Rgb,
    char_spacing: f64,
    detected: bool,
}

/// Writes an item's dictionary keys for `drawing` placed by `matrix` (its own space to its
/// container's), keeping the `/ADBE_FillSign` keys it has.
fn write_keys(
    doc: &PdfDocument,
    obj: &mut PdfObject,
    kind: ItemKind,
    drawing: &Drawing,
    matrix: &Affine,
    keys: &Keys,
) -> Result<()> {
    let Keys {
        color,
        char_spacing,
        detected,
    } = *keys;
    obj.dict_put("Type", PdfObject::new_name("XObject")?)?;
    obj.dict_put("Subtype", PdfObject::new_name("Form")?)?;
    obj.dict_put("FormType", PdfObject::new_int(1)?)?;
    obj.dict_put("BBox", objects::rect_array(doc, drawing.bbox)?)?;
    obj.dict_put("Matrix", matrix_array(doc, matrix)?)?;
    match &drawing.resources {
        Some(r) => obj.dict_put("Resources", r.clone())?,
        None => obj.dict_put("Resources", doc.new_dict()?)?,
    }
    let mut info = match obj.get_dict("ADBE_FillSign")? {
        Some(i) if i.is_dict()? => i,
        _ => {
            obj.dict_put("ADBE_FillSign", doc.new_dict()?)?;
            obj.get_dict("ADBE_FillSign")?.ok_or_else(|| {
                Error::InvalidArgument("the item's data could not be written".into())
            })?
        }
    };
    info.dict_put("Type", PdfObject::new_name("FillSignData")?)?;
    info.dict_put("Subtype", PdfObject::new_name(kind.subtype())?)?;
    info.dict_put(
        "FieldColor",
        draw::reals(
            doc,
            &[f64::from(color.r), f64::from(color.g), f64::from(color.b)],
        )?,
    )?;
    if detected {
        info.dict_put("DetectedField", PdfObject::new_bool(true))?;
    }
    if let Some((w, h, hash)) = drawing.text {
        info.dict_put("AutoWidth", PdfObject::new_bool(true))?;
        info.dict_put("Size", draw::reals(doc, &[w, h])?)?;
        info.dict_put("Text", PdfObject::new_int(hash)?)?;
        if char_spacing != 0.0 {
            info.dict_put("CharSpacing", PdfObject::new_real(char_spacing as f32)?)?;
        } else if info.get_dict("CharSpacing")?.is_some() {
            info.dict_delete("CharSpacing")?;
        }
    }
    Ok(())
}

/// Puts the catalog's `/ADBE_FillSignInfo` in, if it isn't.
fn mark_document(doc: &mut PdfDocument) -> Result<()> {
    let mut catalog = doc.catalog()?;
    if catalog.get_dict("ADBE_FillSignInfo")?.is_none() {
        let mut info = doc.new_dict()?;
        info.dict_put("Version", PdfObject::new_int(100)?)?;
        catalog.dict_put("ADBE_FillSignInfo", info)?;
    }
    Ok(())
}

/// A new container of `subtype`, drawing nothing yet.
fn new_container(doc: &mut PdfDocument, subtype: &str, content: &str) -> Result<PdfObject> {
    let mut dict = doc.new_dict()?;
    dict.dict_put("Type", PdfObject::new_name("XObject")?)?;
    dict.dict_put("Subtype", PdfObject::new_name("Form")?)?;
    dict.dict_put("FormType", PdfObject::new_int(1)?)?;
    dict.dict_put("BBox", draw::reals(doc, &[0.0, 0.0, 0.0, 0.0])?)?;
    dict.dict_put("Matrix", matrix_array(doc, &Affine::IDENTITY)?)?;
    let mut resources = doc.new_dict()?;
    resources.dict_put("XObject", doc.new_dict()?)?;
    dict.dict_put("Resources", resources)?;
    let mut info = doc.new_dict()?;
    info.dict_put("Type", PdfObject::new_name("FillSignData")?)?;
    info.dict_put("Subtype", PdfObject::new_name(subtype)?)?;
    dict.dict_put("ADBE_FillSign", info)?;
    Ok(doc.add_stream(
        &Buffer::from_copied_bytes(content.as_bytes())?,
        Some(&dict),
        false,
    )?)
}

/// `obj`'s `/Resources /XObject`, made if missing.
fn xobject_dict(doc: &PdfDocument, obj: &mut PdfObject) -> Result<PdfObject> {
    let mut resources = objects::child_dict(doc, obj, "Resources")?;
    objects::child_dict(doc, &mut resources, "XObject")
}

/// A name `Fm…` not yet in `dict`.
fn free_name(dict: &PdfObject) -> Result<String> {
    let mut n = 0;
    loop {
        let name = format!("Fm{n}");
        if dict.get_dict(name.as_str())?.is_none() {
            return Ok(name);
        }
        n += 1;
    }
}

/// How a container draws `name`, as Acrobat writes it.
fn invocation(name: &str) -> String {
    format!("q\n0 Tc 0 Tw 0 Ts 100 Tz 0 Tr /{name} Do\nQ\n")
}

/// Adds `child` to `container` as a new name, drawn last.
fn attach(doc: &mut PdfDocument, container: &mut PdfObject, child: PdfObject) -> Result<()> {
    let mut xobjects = xobject_dict(doc, container)?;
    let name = free_name(&xobjects)?;
    xobjects.dict_put(name.as_str(), child)?;
    let mut content = container.read_stream()?;
    if !content.is_empty() && !content.ends_with(b"\n") {
        content.push(b'\n');
    }
    content.extend_from_slice(invocation(&name).as_bytes());
    container.write_stream_buffer(&Buffer::from_copied_bytes(&content)?)?;
    Ok(())
}

/// The page's resources, its own (not inherited, not shared with another page), so that
/// its Fill & Sign container is found on it alone.
fn own_resources(doc: &mut PdfDocument, page: &mut PdfObject) -> Result<PdfObject> {
    let current = page.get_dict_inheritable("Resources")?;
    let shared = match &current {
        Some(r) => r.is_indirect()? || page.get_dict("Resources")?.is_none(),
        None => true,
    };
    if !shared && let Some(r) = current {
        return Ok(r);
    }
    // A copy of the dictionary itself; what it names stays shared.
    let mut copy = doc.new_dict()?;
    if let Some(r) = &current
        && r.is_dict()?
    {
        for (key, value) in objects::dict_entries(r)? {
            if key.is_name()? {
                let name = String::from_utf8_lossy(&key.as_name()?).into_owned();
                if name == "XObject" && value.is_dict()? {
                    let mut xobjects = doc.new_dict()?;
                    for (k, v) in objects::dict_entries(&value)? {
                        if k.is_name()? {
                            xobjects
                                .dict_put(String::from_utf8_lossy(&k.as_name()?).as_ref(), v)?;
                        }
                    }
                    copy.dict_put("XObject", xobjects)?;
                } else {
                    copy.dict_put(name.as_str(), value)?;
                }
            }
        }
    }
    page.dict_put("Resources", copy)?;
    page.get_dict("Resources")?
        .ok_or_else(|| Error::InvalidArgument("the page's resources could not be written".into()))
}

/// The name of Acrobat's optional content group, which its `/fields` containers belong to.
const LAYER: &str = "Adobe Fill & Sign";

/// Acrobat's optional content group for Fill & Sign: the document's own, or a new one as
/// Acrobat makes it (on, and out of the list of layers a reader shows).
fn fill_sign_layer(doc: &mut PdfDocument) -> Result<PdfObject> {
    let mut catalog = doc.catalog()?;
    let fresh = catalog.get_dict("OCProperties")?.is_none();
    let mut properties = objects::child_dict(doc, &mut catalog, "OCProperties")?;
    let mut groups = objects::child_array(doc, &mut properties, "OCGs")?;
    for group in objects::array_items(&groups)? {
        if group.is_dict()?
            && let Some(name) = group.get_dict("Name")?
            && crate::forms::text_of(&name)?.as_deref() == Some(LAYER)
        {
            return Ok(group);
        }
    }
    let mut dict = doc.new_dict()?;
    dict.dict_put("Type", PdfObject::new_name("OCG")?)?;
    dict.dict_put("Name", objects::text_string(doc, LAYER)?)?;
    let group = doc.add_object(&dict)?;
    groups.array_push(group.clone())?;
    let mut config = objects::child_dict(doc, &mut properties, "D")?;
    if fresh {
        config.dict_put("Order", doc.new_array()?)?;
        config.dict_put("RBGroups", doc.new_array()?)?;
    }
    let mut on = objects::child_array(doc, &mut config, "ON")?;
    on.array_push(group.clone())?;
    Ok(group)
}

/// `container`'s child container of `subtype` (`/excludedFields` or `/fields`), made if it
/// has none: `/fields` in Acrobat's optional content group, as Acrobat writes it.
fn child_container(
    doc: &mut PdfDocument,
    container: &mut PdfObject,
    subtype: &str,
) -> Result<PdfObject> {
    for (_, child) in xobjects(container)? {
        if fill_sign_subtype(&child)?.as_deref() == Some(subtype.as_bytes()) {
            return Ok(child);
        }
    }
    let mut group = new_container(doc, subtype, "0 TL\n")?;
    if subtype == "fields" {
        let layer = fill_sign_layer(doc)?;
        let mut membership = doc.new_dict()?;
        membership.dict_put("Type", PdfObject::new_name("OCMD")?)?;
        membership.dict_put("OCGs", layer)?;
        group.dict_put("OC", doc.add_object(&membership)?)?;
    }
    attach(doc, container, group.clone())?;
    Ok(group)
}

/// The container items are added to on `page`, made with the page's container if the page
/// has none, and the transform from its space to user space: `/fields`, as Acrobat adds
/// them, or with `sealed` (a signature placed since the document was opened or saved),
/// `/excludedFields` ([`seal`]).
fn item_container(doc: &mut PdfDocument, page: usize, sealed: bool) -> Result<(PdfObject, Affine)> {
    let subtype = if sealed { "excludedFields" } else { "fields" };
    let page_no = i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?;
    let mut page_obj = doc.find_page(page_no)?;
    if let Some((_, mut container)) = page_container(&page_obj)? {
        let to_user = matrix_of(&container)?;
        let group = child_container(doc, &mut container, subtype)?;
        let m = matrix_of(&group)?.then(&to_user);
        return Ok((group, m));
    }

    let mut container = new_container(doc, "page", "")?;
    let group = child_container(doc, &mut container, subtype)?;

    // Drawn after the page's own content, from its initial graphics state.
    let mut resources = own_resources(doc, &mut page_obj)?;
    let contents = page_obj.get_dict("Contents")?;
    let (prepend, append) = match &contents {
        Some(c) => crate::ffi::q_balance(doc, &resources, c)?,
        None => (0, 0),
    };
    let mut xobjects = objects::child_dict(doc, &mut resources, "XObject")?;
    let name = free_name(&xobjects)?;
    xobjects.dict_put(name.as_str(), container)?;
    let drawing = format!(
        "{}/ADBE_FillSign BMC\nq\n1 w\n/{name} Do\nQ\nEMC\n",
        "Q\n".repeat(append)
    );
    // A new array: the old one may be shared with other pages.
    let mut array = doc.new_array()?;
    if prepend > 0 {
        let q = "q\n".repeat(prepend);
        array.array_push(doc.add_stream(
            &Buffer::from_copied_bytes(q.as_bytes())?,
            None,
            false,
        )?)?;
    }
    if let Some(c) = contents {
        if c.is_array()? {
            for part in objects::array_items(&c)? {
                array.array_push(part)?;
            }
        } else {
            array.array_push(c)?;
        }
    }
    array.array_push(doc.add_stream(
        &Buffer::from_copied_bytes(drawing.as_bytes())?,
        None,
        false,
    )?)?;
    page_obj.dict_put("Contents", array)?;
    mark_document(doc)?;
    Ok((group, Affine::IDENTITY))
}

fn add(doc: &mut PdfDocument, item: &NewItem, sealed: bool) -> Result<u32> {
    let geometry = geometry_of(doc, item.page)?;
    let rect = item.rect.normalized();
    let drawing = match item.kind {
        ItemKind::Text => text_drawing(
            doc,
            &item.text,
            item.size,
            item.color,
            item.char_spacing,
            item.font.as_deref(),
        )?,
        ItemKind::Signature => {
            let ink = item
                .ink
                .as_ref()
                .ok_or_else(|| Error::InvalidArgument("a signature needs what it shows".into()))?;
            signature_drawing(doc, ink, rect.height(), item.color)?
        }
        kind if kind.is_mark() => shape_drawing(kind, item.size, item.size, item.size, item.color),
        kind => {
            let t = item.size.max(0.25);
            let h = if kind == ItemKind::Line {
                rect.height().max(t * 2.0)
            } else {
                rect.height().max(t * 3.0)
            };
            shape_drawing(kind, rect.width().max(t * 3.0), h, t, item.color)
        }
    };
    let (mut container, to_user) = item_container(doc, item.page, sealed)?;
    let origin = origin_at(&drawing.bbox, Point::new(rect.x0, rect.y0), 0.0);
    let inverse = to_user.invert().ok_or_else(|| {
        Error::InvalidArgument("the page's Fill & Sign container can't be drawn into".into())
    })?;
    let matrix = placed(&geometry, origin, 0.0).then(&inverse);
    let mut obj = doc.add_stream(
        &Buffer::from_copied_bytes(drawing.content.as_bytes())?,
        Some(&doc.new_dict()?),
        false,
    )?;
    let keys = Keys {
        color: item.color,
        char_spacing: item.char_spacing,
        detected: item.detected,
    };
    write_keys(doc, &mut obj, item.kind, &drawing, &matrix, &keys)?;
    let id = object_number(&obj)?
        .ok_or_else(|| Error::InvalidArgument("the item could not be written".into()))?;
    attach(doc, &mut container, obj)?;
    refresh_boxes(doc, item.page)?;
    mark_document(doc)?;
    Ok(id)
}

// ----- Copy and paste -----

/// The catalog key of a clip's list of items.
const CLIP_KEY: &str = "LectrixFillSignClip";

/// An item copied ([`copy_items`]): what it is and where it was, in view space of its
/// page.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipItem {
    pub kind: ItemKind,
    pub rect: Rect,
    /// A text item's text, for the clipboard's plain text; `None` once read back from a
    /// clip.
    pub text: Option<String>,
}

/// Items copied: a small PDF holding each item's XObject (with all it uses) and where it
/// was drawn, for pasting into any document ([`FillSignEdit::Paste`]), and what they are.
#[derive(Debug, Clone)]
pub struct Clip {
    pub pdf: Vec<u8>,
    pub items: Vec<ClipItem>,
}

/// Copies items of `doc` into a clip, in the order given.
pub fn copy_items(doc: &PdfDocument, items: &[(usize, u32)]) -> Result<Clip> {
    let clip = PdfDocument::new();
    let mut map = clip.new_graft_map()?;
    let mut list = clip.new_array()?;
    let mut out = Vec::new();
    for &(page, id) in items {
        let found = locate(doc, page, id)?;
        let geometry = geometry_of(doc, page)?;
        let item = read_item(doc, page, &found, &geometry)?.ok_or_else(not_found)?;
        let m = to_view(&found, &geometry)?;
        let mut entry = clip.new_dict()?;
        entry.dict_put("XObject", map.graft_object(&found.obj)?)?;
        entry.dict_put("ViewMatrix", matrix_array(&clip, &m)?)?;
        entry.dict_put("Rect", objects::rect_array(&clip, item.rect)?)?;
        list.array_push(entry)?;
        out.push(ClipItem {
            kind: item.kind,
            rect: item.rect,
            text: item.text,
        });
    }
    let mut catalog = clip.catalog()?;
    catalog.dict_put(CLIP_KEY, list)?;
    let mut pdf = Vec::new();
    clip.write_to(&mut pdf)?;
    Ok(Clip { pdf, items: out })
}

/// A clip's items: each one's XObject and its matrix to view space where it was.
fn clip_entries(clip: &PdfDocument) -> Result<Vec<(PdfObject, Affine, ItemKind, Rect)>> {
    let Some(list) = clip.catalog()?.get_dict(CLIP_KEY)? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for entry in objects::array_items(&list)? {
        if !entry.is_dict()? {
            continue;
        }
        let (Some(obj), Some(m), Some(rect)) = (
            entry.get_dict("XObject")?,
            entry.get_dict("ViewMatrix")?,
            entry
                .get_dict("Rect")?
                .map(|r| objects::rect(&r))
                .transpose()?
                .flatten(),
        ) else {
            continue;
        };
        let Some(kind) = fill_sign_subtype(&obj)?.and_then(|s| ItemKind::from_subtype(&s)) else {
            continue;
        };
        let m = match objects::numbers(&m)? {
            Some(v) if v.len() == 6 && v.iter().all(|x| x.is_finite()) => Affine {
                a: v[0],
                b: v[1],
                c: v[2],
                d: v[3],
                e: v[4],
                f: v[5],
            },
            _ => continue,
        };
        if m.invert().is_none() || !obj.is_indirect()? || !obj.is_stream()? {
            continue;
        }
        out.push((obj, m, kind, rect.normalized()));
    }
    Ok(out)
}

/// The items of a clip, as [`copy_items`] made it; none for bytes that are no clip.
pub fn read_clip(pdf: &[u8]) -> Result<Vec<ClipItem>> {
    if !pdf.starts_with(b"%PDF") {
        return Ok(Vec::new());
    }
    let clip = PdfDocument::from_copied_bytes(pdf)?;
    Ok(clip_entries(&clip)?
        .into_iter()
        .map(|(_, _, kind, rect)| ClipItem {
            kind,
            rect,
            text: None,
        })
        .collect())
}

/// Puts a clip's items on `page`, moved by (`dx`, `dy`) view points; returns their ids and
/// whether a signature was among them (which seals, as placing one does).
fn paste(
    doc: &mut PdfDocument,
    page: usize,
    pdf: &[u8],
    dx: f64,
    dy: f64,
    sealed: bool,
) -> Result<(Vec<u32>, bool)> {
    let clip = PdfDocument::from_copied_bytes(pdf)?;
    let entries = clip_entries(&clip)?;
    if entries.is_empty() {
        return Err(Error::InvalidArgument(
            "the clipboard holds no Fill & Sign items".into(),
        ));
    }
    let signs = entries.iter().any(|e| e.2 == ItemKind::Signature);
    if signs {
        seal(doc)?;
    }
    let geometry = geometry_of(doc, page)?;
    let view_to_user = geometry.to_user;
    let (mut container, to_user) = item_container(doc, page, sealed || signs)?;
    let inverse = to_user.invert().ok_or_else(|| {
        Error::InvalidArgument("the page's Fill & Sign container can't be drawn into".into())
    })?;
    let mut map = doc.new_graft_map()?;
    let mut ids = Vec::new();
    for (obj, m, _, _) in entries {
        let mut copy = map.graft_object(&obj)?;
        let matrix = m
            .then(&Affine::translate(dx, dy))
            .then(&view_to_user)
            .then(&inverse);
        copy.dict_put("Matrix", matrix_array(doc, &matrix)?)?;
        ids.push(
            object_number(&copy)?
                .ok_or_else(|| Error::InvalidArgument("the item could not be written".into()))?,
        );
        attach(doc, &mut container, copy)?;
    }
    refresh_boxes(doc, page)?;
    mark_document(doc)?;
    Ok((ids, signs))
}

/// `item` with a new size or colour (its frame changed to match), or `None` if that can't
/// change it (a signature, or text that can't be read back).
fn restyled(
    item: &Item,
    size: Option<f64>,
    color: Option<Rgb>,
    font: Option<&str>,
) -> Option<Item> {
    if item.kind == ItemKind::Signature || (item.kind == ItemKind::Text && item.text.is_none()) {
        return None;
    }
    // A font is text's alone, and comb text stays in Courier, a letter in each box.
    if font.is_some()
        && size.is_none()
        && color.is_none()
        && (item.kind != ItemKind::Text || item.char_spacing != 0.0)
    {
        return None;
    }
    let mut new = item.clone();
    if let Some(c) = color {
        new.color = c;
    }
    if let Some(f) = font
        && item.kind == ItemKind::Text
        && item.char_spacing == 0.0
    {
        new.font = Some(f.to_owned());
    }
    if let Some(s) = size {
        new.size = match item.kind {
            ItemKind::Text => s.clamp(MIN_TEXT, MAX_TEXT),
            k if k.is_mark() => s.clamp(MIN_SIDE, MAX_SIDE),
            _ => s.clamp(0.25, 50.0),
        };
        let r = item.frame;
        let (cx, cy) = centre(&r);
        match item.kind {
            // A mark keeps its centre; a line its middle; an oval its box.
            k if k.is_mark() => {
                let h = new.size / 2.0;
                new.frame = Rect::new(cx - h, cy - h, cx + h, cy + h);
            }
            ItemKind::Line => {
                let h = new.size * LINE_HEIGHT / 2.0;
                new.frame = Rect::new(r.x0, cy - h, r.x1, cy + h);
            }
            _ => {}
        }
    }
    Some(new)
}

/// Draws `item` anew as `new` says (its text, size, colour, frame and angle), in the same
/// XObject, the top-left corner of its box at view point `anchor` (turned with it).
fn redraw(
    doc: &mut PdfDocument,
    found: &Located,
    item: &Item,
    new: &Item,
    anchor: Point,
) -> Result<()> {
    let page = item.page;
    let geometry = geometry_of(doc, page)?;
    let drawing = match new.kind {
        ItemKind::Text => {
            let text = new
                .text
                .as_deref()
                .ok_or_else(|| Error::InvalidArgument("the text can't be read back".into()))?;
            text_drawing(
                doc,
                text,
                new.size,
                new.color,
                new.char_spacing,
                new.font.as_deref(),
            )?
        }
        kind if kind.is_mark() => shape_drawing(kind, new.size, new.size, new.size, new.color),
        kind @ (ItemKind::Line | ItemKind::Oval) => shape_drawing(
            kind,
            new.frame.width(),
            new.frame.height(),
            new.size,
            new.color,
        ),
        _ => {
            return Err(Error::InvalidArgument(
                "a signature can't be drawn anew".into(),
            ));
        }
    };
    let inverse = found
        .parent
        .invert()
        .ok_or_else(|| Error::InvalidArgument("the item's container can't be drawn into".into()))?;
    let origin = origin_at(&drawing.bbox, anchor, new.angle);
    let matrix = placed(&geometry, origin, new.angle).then(&inverse);
    let mut obj = found.obj.clone();
    obj.write_stream_buffer(&Buffer::from_copied_bytes(drawing.content.as_bytes())?)?;
    let keys = Keys {
        color: new.color,
        char_spacing: new.char_spacing,
        // A detected field's mark stays marked as one (the key is kept).
        detected: false,
    };
    write_keys(doc, &mut obj, new.kind, &drawing, &matrix, &keys)?;
    Ok(())
}

/// Moves, turns or scales an item as it is by `a`, a change of view space: only its
/// `/Matrix` changes.
fn retransform(
    doc: &mut PdfDocument,
    found: &Located,
    geometry: &PageGeometry,
    a: &Affine,
) -> Result<()> {
    let p = found.parent.then(&geometry.to_view);
    let p_inv = p
        .invert()
        .ok_or_else(|| Error::InvalidArgument("the item's container can't be drawn into".into()))?;
    let m = matrix_of(&found.obj)?.then(&p).then(a).then(&p_inv);
    let mut obj = found.obj.clone();
    obj.dict_put("Matrix", matrix_array(doc, &m)?)?;
    Ok(())
}

/// Moves or scales an item as it is from its frame to frame `to` (both before its turn,
/// which it keeps): only its `/Matrix` changes.
fn reframe(
    doc: &mut PdfDocument,
    found: &Located,
    geometry: &PageGeometry,
    item: &Item,
    to: Rect,
) -> Result<()> {
    let from = item.frame;
    let (x0, y0) = centre(&from);
    let (x1, y1) = centre(&to);
    let sx = to.width() / from.width().max(1e-9);
    let sy = to.height() / from.height().max(1e-9);
    let a = Affine::translate(-x0, -y0)
        .then(&turn(-item.angle))
        .then(&Affine::scale(sx, sy))
        .then(&turn(item.angle))
        .then(&Affine::translate(x1, y1));
    retransform(doc, found, geometry, &a)
}

/// Gives an item the frame `rect` (before its turn): moved as it is, or resized.
fn set_rect(doc: &mut PdfDocument, page: usize, id: u32, rect: Rect, resize: bool) -> Result<()> {
    let found = locate(doc, page, id)?;
    let geometry = geometry_of(doc, page)?;
    let item = read_item(doc, page, &found, &geometry)?.ok_or_else(not_found)?;
    let from = item.frame;
    let same_size =
        (rect.width() - from.width()).abs() < 0.01 && (rect.height() - from.height()).abs() < 0.01;
    if !resize || same_size {
        let to = Rect::new(
            rect.x0,
            rect.y0,
            rect.x0 + from.width(),
            rect.y0 + from.height(),
        );
        return reframe(doc, &found, &geometry, &item, to);
    }
    let mut new = item.clone();
    new.frame = rect;
    let anchor = corner(&rect, item.angle);
    match item.kind {
        ItemKind::Text if item.turnable && item.text.is_some() && item.size > 0.0 => {
            new.size =
                (item.size * rect.height() / from.height().max(1e-6)).clamp(MIN_TEXT, MAX_TEXT);
            new.char_spacing = item.char_spacing * new.size / item.size;
            redraw(doc, &found, &item, &new, anchor)
        }
        kind if kind.is_mark() && item.turnable => {
            new.size = rect.width().min(rect.height()).clamp(MIN_SIDE, MAX_SIDE);
            redraw(doc, &found, &item, &new, anchor)
        }
        ItemKind::Line | ItemKind::Oval if item.turnable => {
            redraw(doc, &found, &item, &new, anchor)
        }
        _ => reframe(doc, &found, &geometry, &item, rect),
    }
}

/// Moves the items of every page's `/fields` into its `/excludedFields`, and takes the
/// emptied `/fields` out, as Acrobat does when a signature is placed: in the files it made
/// (2026-12-14), a session that placed only text and marks left every item in `/fields`,
/// and one that placed a signature put every item in `/excludedFields`, those placed after
/// the signature too, until the document was saved (ADR 0045).
fn seal(doc: &mut PdfDocument) -> Result<()> {
    for page in 0..doc.page_count()? {
        let page_obj = doc.find_page(page)?;
        let Some((_, mut container)) = page_container(&page_obj)? else {
            continue;
        };
        let mut fields = Vec::new();
        for (name, child) in xobjects(&container)? {
            if fill_sign_subtype(&child)?.as_deref() == Some(b"fields") {
                fields.push((name, child));
            }
        }
        if fields.is_empty() {
            continue;
        }
        let mut excluded = child_container(doc, &mut container, "excludedFields")?;
        let into = matrix_of(&excluded)?.invert().ok_or_else(|| {
            Error::InvalidArgument("the page's Fill & Sign container can't be drawn into".into())
        })?;
        for (name, group) in fields {
            let from = matrix_of(&group)?;
            for (_, mut child) in xobjects(&group)? {
                if fill_sign_subtype(&child)?.is_none() || !child.is_indirect()? {
                    continue;
                }
                let m = matrix_of(&child)?.then(&from).then(&into);
                child.dict_put("Matrix", matrix_array(doc, &m)?)?;
                attach(doc, &mut excluded, child)?;
            }
            let mut names = xobject_dict(doc, &mut container)?;
            names.dict_delete(name.as_str())?;
            let content = container.read_stream()?;
            container.write_stream_buffer(&Buffer::from_copied_bytes(&without_invocation(
                &content, &name,
            ))?)?;
        }
        refresh_boxes(doc, usize::try_from(page).unwrap_or(0))?;
    }
    Ok(())
}

/// Takes an item out of its container.
fn remove(doc: &mut PdfDocument, found: &Located) -> Result<()> {
    let mut group = found.group.clone();
    let mut xobjects = xobject_dict(doc, &mut group)?;
    xobjects.dict_delete(found.name.as_str())?;
    let content = group.read_stream()?;
    group.write_stream_buffer(&Buffer::from_copied_bytes(&without_invocation(
        &content,
        &found.name,
    ))?)?;
    Ok(())
}

/// `content` without its `/name Do`.
fn without_invocation(content: &[u8], name: &str) -> Vec<u8> {
    let needle = format!("/{name}");
    let bytes = needle.as_bytes();
    let mut out = Vec::with_capacity(content.len());
    let mut i = 0;
    while i < content.len() {
        if content[i..].starts_with(bytes) {
            let mut j = i + bytes.len();
            let boundary = content.get(j).is_none_or(|b| b.is_ascii_whitespace());
            while content.get(j).is_some_and(u8::is_ascii_whitespace) {
                j += 1;
            }
            if boundary
                && content[j..].starts_with(b"Do")
                && content
                    .get(j + 2)
                    .is_none_or(|b| !b.is_ascii_alphanumeric())
            {
                i = j + 2;
                continue;
            }
        }
        out.push(content[i]);
        i += 1;
    }
    out
}

/// Gives the page's containers boxes that hold all they draw (a form XObject's box
/// clips).
fn refresh_boxes(doc: &mut PdfDocument, page: usize) -> Result<()> {
    let page_no = i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?;
    let page_obj = doc.find_page(page_no)?;
    if let Some((_, container)) = page_container(&page_obj)? {
        refresh(doc, &container, 0)?;
    }
    Ok(())
}

/// Sets `container`'s box to what it draws, in its own space; returns it.
fn refresh(doc: &PdfDocument, container: &PdfObject, depth: usize) -> Result<Option<Rect>> {
    if depth > 8 {
        return bbox_of(container);
    }
    let mut union: Option<Rect> = None;
    for (_, child) in xobjects(container)? {
        let Some(subtype) = fill_sign_subtype(&child)? else {
            continue;
        };
        let inner = if is_container(&subtype) {
            refresh(doc, &child, depth + 1)?
        } else {
            bbox_of(&child)?
        };
        if let Some(b) = inner {
            let shown = matrix_of(&child)?.apply_rect(b).normalized();
            union = Some(union.map_or(shown, |u| u.union(&shown)));
        }
    }
    if let Some(u) = union {
        let mut c = container.clone();
        c.dict_put("BBox", objects::rect_array(doc, u.expand(1.0))?)?;
        return Ok(Some(u.expand(1.0)));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invocations_are_taken_out_by_whole_name() {
        let content = b"q\n0 Tc /Fm1 Do\nQ\nq\n/Fm10 Do\nQ\n";
        assert_eq!(
            String::from_utf8(without_invocation(content, "Fm1")).unwrap(),
            "q\n0 Tc \nQ\nq\n/Fm10 Do\nQ\n"
        );
    }

    #[test]
    fn subtypes_are_acrobats() {
        for kind in [
            ItemKind::Text,
            ItemKind::Check,
            ItemKind::Cross,
            ItemKind::Dot,
            ItemKind::Line,
            ItemKind::Oval,
            ItemKind::Signature,
        ] {
            assert_eq!(
                ItemKind::from_subtype(kind.subtype().as_bytes()),
                Some(kind)
            );
        }
    }

    #[test]
    fn strokes_are_read_from_drawings() {
        assert_eq!(stroke_of(b"q\n0 G\n3 w 1 J\n0 0 m"), Some(3.0));
        assert_eq!(stroke_of(b"q\n0 g\nf\nQ"), None);
    }
}
