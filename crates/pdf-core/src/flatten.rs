//! A flattened copy (section 6.15): the form's fields, and if asked its annotations, drawn
//! into the pages as they print, and taken out, so the copy shows and prints the same in
//! every app and can't be changed as a form any more.
//!
//! The work is done on a copy of the document (the session's [`flatten_copy`]), never on
//! the document open in Lectrix. Each field or annotation that prints (the Print flag set,
//! not Hidden: the user's decision, 2026-12-12, so that buttons set not to print stay out)
//! has its normal appearance drawn at the end of its page's contents, as a form XObject
//! placed as readers place an appearance (PDF 32000-1, 12.5.5), inside its optional
//! content if it has one; what doesn't print is just taken out. Links stay.
//!
//! MuPDF's own `pdf_bake_document` is not used (ADR 0044): it draws appearances with
//! MuPDF's code for fields that have none (against ADR 0038), ignores the Print flag and
//! drops an annotation's optional content. Lectrix draws a missing text or choice field
//! appearance with its own writer and a missing annotation appearance as Repair
//! annotations does.
//!
//! [`flatten_copy`]: crate::session::Session::flatten_copy

use mupdf::Buffer;
use mupdf::pdf::{PdfDocument, PdfObject};

use crate::annot;
use crate::error::{Error, Result};
use crate::forms::{self, FieldKind};
use crate::geometry::Rect;
use crate::objects;

/// Annotation flags (PDF 32000-1, table 165).
const HIDDEN: i32 = 1 << 1;
const PRINT: i32 = 1 << 2;

/// What flattening took out of the pages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flattened {
    /// Form field widgets (drawn, or left out because they don't print).
    pub fields: usize,
    /// Annotations other than links and pop-ups.
    pub annotations: usize,
}

/// What a page has to flatten: its form fields, and with `annotations` its annotations
/// (links stay, and pop-ups go with their annotations).
pub fn count(doc: &PdfDocument) -> Result<Flattened> {
    let mut out = Flattened::default();
    for page in 0..doc.page_count()? {
        let page_obj = doc.find_page(page)?;
        let Some(annots) = page_obj.get_dict("Annots")? else {
            continue;
        };
        for item in objects::array_items(&annots)? {
            match forms::name_of(&item, "Subtype")?.as_deref() {
                Some(b"Widget") => out.fields += 1,
                Some(b"Link" | b"Popup") => {}
                _ => out.annotations += 1,
            }
        }
    }
    Ok(out)
}

/// Draws the form's fields, and with `annotations` the annotations, into the pages of
/// `doc` (a copy) and takes them out, with the form itself (`/AcroForm`, and `/Perms`,
/// whose signatures the copy no longer has).
pub fn flatten(doc: &mut PdfDocument, annotations: bool) -> Result<Flattened> {
    let mut out = Flattened::default();
    let pages = usize::try_from(doc.page_count()?).unwrap_or(0);
    for page in 0..pages {
        flatten_page(doc, page, annotations, &mut out)?;
    }
    let mut catalog = doc.catalog()?;
    for key in ["AcroForm", "Perms", "NeedsRendering"] {
        if catalog.get_dict(key)?.is_some() {
            catalog.dict_delete(key)?;
        }
    }
    Ok(out)
}

/// What becomes of one of a page's annotations.
enum Fate {
    Keep,
    /// Taken out; drawn first if it prints.
    Flatten {
        field: bool,
    },
    /// Taken out, not drawn (a pop-up).
    Drop,
}

fn flatten_page(
    doc: &mut PdfDocument,
    page: usize,
    annotations: bool,
    out: &mut Flattened,
) -> Result<()> {
    let page_no = i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?;
    let mut page_obj = doc.find_page(page_no)?;
    let Some(annots) = page_obj.get_dict("Annots")? else {
        return Ok(());
    };
    let items = objects::array_items(&annots)?;
    let total = items.len();
    let mut kept = Vec::new();
    let mut drawn = Vec::new();
    for item in items {
        let fate = match forms::name_of(&item, "Subtype")?.as_deref() {
            Some(b"Link") => Fate::Keep,
            Some(b"Widget") => Fate::Flatten { field: true },
            Some(b"Popup") if annotations => Fate::Drop,
            _ if annotations => Fate::Flatten { field: false },
            _ => Fate::Keep,
        };
        match fate {
            Fate::Keep => kept.push(item),
            Fate::Drop => {}
            Fate::Flatten { field } => {
                if field {
                    out.fields += 1;
                } else {
                    out.annotations += 1;
                }
                let flags = item
                    .get_dict("F")?
                    .map(|f| f.as_int())
                    .transpose()?
                    .unwrap_or(0);
                if flags & PRINT != 0
                    && flags & HIDDEN == 0
                    && ensure_appearance(doc, page, &item, field)?
                {
                    drawn.push(item);
                }
            }
        }
    }
    if kept.len() == total {
        return Ok(());
    }

    if !drawn.is_empty() {
        draw_into_page(doc, &mut page_obj, &drawn)?;
    }
    if kept.is_empty() {
        page_obj.dict_delete("Annots")?;
    } else {
        // A new array: the old one may be shared with other pages.
        let mut array = doc.new_array()?;
        for item in kept {
            array.array_push(item)?;
        }
        page_obj.dict_put("Annots", array)?;
    }
    Ok(())
}

/// Gives a field or annotation that prints an appearance if it has none, as Lectrix draws
/// one when it is filled in (ADR 0038): a text or choice field's, an empty signature
/// field's, a checkbox's or radio button's (in the state its value names); an annotation's
/// as Repair annotations draws it. A push button without one gets none. Returns whether it
/// has one to draw.
fn ensure_appearance(
    doc: &mut PdfDocument,
    page: usize,
    item: &PdfObject,
    field: bool,
) -> Result<bool> {
    if annot::read::has_appearance(item)? {
        return Ok(true);
    }
    if !field {
        let Some(id) = forms::object_number(item)? else {
            return Ok(false);
        };
        return annot::draw_missing_appearance(doc, page, id);
    }
    let mut widget = item.clone();
    let drawn = match forms::kind(item)? {
        Some(FieldKind::Text | FieldKind::Combo | FieldKind::List) => {
            forms::appearance::write(doc, &mut widget)
        }
        Some(FieldKind::Signature) => forms::appearance::write_signature(doc, &mut widget),
        Some(kind @ (FieldKind::Checkbox | FieldKind::Radio)) => {
            let field = forms::field_of(item)?;
            forms::fill::draw_missing_buttons(doc, &field, kind)?;
            // The state its value names, where it has it; else off.
            let state = match forms::name_of(&field, "V")? {
                Some(v) if forms::has_state(item, &v)? => v,
                _ => b"Off".to_vec(),
            };
            widget
                .dict_put("AS", PdfObject::new_name(&String::from_utf8_lossy(&state))?)
                .map_err(Error::from)
        }
        _ => return Ok(false),
    };
    // A value Lectrix can't write yet (text that needs shaping) leaves the field undrawn,
    // as it shows in readers now.
    Ok(drawn.is_ok() && annot::read::has_appearance(item)?)
}

/// The normal appearance an annotation shows: `/AP /N`, or its state `/AS` names.
fn normal_appearance(item: &PdfObject) -> Result<Option<PdfObject>> {
    let Some(n) = item
        .get_dict("AP")?
        .and_then(|ap| ap.get_dict("N").ok().flatten())
    else {
        return Ok(None);
    };
    if n.is_stream()? {
        return Ok(Some(n));
    }
    let Some(state) = forms::name_of(item, "AS")? else {
        return Ok(None);
    };
    let state = String::from_utf8_lossy(&state).into_owned();
    Ok(n.get_dict(state.as_str())?
        .filter(|s| s.is_stream().unwrap_or(false)))
}

/// A matrix `[a b c d e f]` of a dictionary, the identity if missing or malformed.
fn matrix_of(obj: &PdfObject) -> Result<[f64; 6]> {
    Ok(match obj.get_dict("Matrix")? {
        Some(m) => match objects::numbers(&m)? {
            Some(v) if v.len() == 6 => [v[0], v[1], v[2], v[3], v[4], v[5]],
            _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        },
        None => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    })
}

/// `r` transformed by `m`: the box around its four corners.
fn transform_rect(r: Rect, m: [f64; 6]) -> Rect {
    let corners = [(r.x0, r.y0), (r.x1, r.y0), (r.x0, r.y1), (r.x1, r.y1)];
    let mut out = Rect::new(f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in corners {
        let tx = m[0] * x + m[2] * y + m[4];
        let ty = m[1] * x + m[3] * y + m[5];
        out.x0 = out.x0.min(tx);
        out.y0 = out.y0.min(ty);
        out.x1 = out.x1.max(tx);
        out.y1 = out.y1.max(ty);
    }
    out
}

/// Where an appearance is placed on the page: the matrix that maps its bounding box, as
/// its own `/Matrix` transforms it, onto the annotation's `/Rect` (PDF 32000-1, 12.5.5).
/// `None` for an empty box or rectangle.
fn placement(item: &PdfObject, ap: &PdfObject) -> Result<Option<[f64; 6]>> {
    let Some(rect) = annot::repair::rect_of(item)? else {
        return Ok(None);
    };
    let Some(bbox) = ap
        .get_dict("BBox")?
        .map(|b| objects::rect(&b))
        .transpose()?
        .flatten()
    else {
        return Ok(None);
    };
    let shown = transform_rect(bbox, matrix_of(ap)?);
    let (bw, bh) = (shown.x1 - shown.x0, shown.y1 - shown.y0);
    let (rw, rh) = (rect.x1 - rect.x0, rect.y1 - rect.y0);
    if bw.abs() < 1e-9 || bh.abs() < 1e-9 || rw.abs() < 1e-9 || rh.abs() < 1e-9 {
        return Ok(None);
    }
    let (sx, sy) = (rw / bw, rh / bh);
    Ok(Some([
        sx,
        0.0,
        0.0,
        sy,
        rect.x0 - shown.x0 * sx,
        rect.y0 - shown.y0 * sy,
    ]))
}

/// A number as content streams write it: at most 6 decimals, no trailing zeros.
fn num(v: f64) -> String {
    let s = format!("{:.6}", if v.abs() < 5e-7 { 0.0 } else { v });
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// A name for `prefix` + number not yet in `dict`.
fn free_name(dict: &PdfObject, prefix: &str, number: u32) -> Result<String> {
    let mut name = format!("{prefix}{number}");
    let mut n = 1;
    while dict.get_dict(name.as_str())?.is_some() {
        name = format!("{prefix}{number}_{n}");
        n += 1;
    }
    Ok(name)
}

/// A dictionary under `key` in `parent`, made if missing.
fn sub_dict(doc: &PdfDocument, parent: &mut PdfObject, key: &str) -> Result<PdfObject> {
    if let Some(d) = parent.get_dict(key)?
        && d.is_dict()?
    {
        return Ok(d);
    }
    let d = doc.new_dict()?;
    parent.dict_put(key, d)?;
    parent
        .get_dict(key)?
        .ok_or_else(|| Error::InvalidArgument(format!("/{key} could not be made")))
}

/// Draws `items`' appearances after the page's contents, from the page's initial
/// graphics state, as MuPDF's baking does (with `pdf_count_q_balance`).
fn draw_into_page(doc: &mut PdfDocument, page: &mut PdfObject, items: &[PdfObject]) -> Result<()> {
    // The page's own resources: inherited ones are put on the page (a dictionary of its
    // parent's that is not an object of its own is copied, not shared).
    let mut resources = match page.get_dict("Resources")? {
        Some(r) if r.is_dict()? => r,
        _ => {
            let inherited = page.get_dict_inheritable("Resources")?;
            let own = match inherited {
                Some(r) if r.is_indirect()? => r,
                Some(r) if r.is_dict()? => r.try_clone()?,
                _ => doc.new_dict()?,
            };
            page.dict_put("Resources", own)?;
            page.get_dict("Resources")?
                .ok_or_else(|| Error::InvalidArgument("the page has no resources".into()))?
        }
    };
    let contents = page.get_dict("Contents")?;
    let (prepend, append) = match &contents {
        Some(c) => crate::ffi::q_balance(doc, &resources, c)?,
        None => (0, 0),
    };
    let mut xobjects = sub_dict(doc, &mut resources, "XObject")?;

    let mut drawing = "Q\n".repeat(append);
    for item in items {
        let Some(mut ap) = normal_appearance(item)? else {
            continue;
        };
        let Some(m) = placement(item, &ap)? else {
            continue;
        };
        if forms::name_of(&ap, "Subtype")?.as_deref() != Some(b"Form") {
            ap.dict_put("Subtype", PdfObject::new_name("Form")?)?;
        }
        if forms::name_of(&ap, "Type")?.is_none() {
            ap.dict_put("Type", PdfObject::new_name("XObject")?)?;
        }
        let number = forms::object_number(item)?.unwrap_or(0);
        let name = free_name(&xobjects, "LxFlat", number)?;
        xobjects.dict_put(name.as_str(), ap)?;
        // Optional content stays optional: the appearance is marked with it.
        let oc = match item.get_dict("OC")? {
            Some(oc) if oc.is_dict()? => {
                let mut properties = sub_dict(doc, &mut resources, "Properties")?;
                let tag = free_name(&properties, "LxOC", number)?;
                properties.dict_put(tag.as_str(), oc)?;
                Some(tag)
            }
            _ => None,
        };
        if let Some(tag) = &oc {
            drawing.push_str(&format!("/OC /{tag} BDC\n"));
        }
        drawing.push_str(&format!(
            "q\n{} {} {} {} {} {} cm\n/{name} Do\nQ\n",
            num(m[0]),
            num(m[1]),
            num(m[2]),
            num(m[3]),
            num(m[4]),
            num(m[5])
        ));
        if oc.is_some() {
            drawing.push_str("EMC\n");
        }
    }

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
    page.dict_put("Contents", array)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_an_appearance_on_its_rect() {
        let doc = PdfDocument::new();
        let mut item = doc.new_dict().unwrap();
        item.dict_put(
            "Rect",
            objects::real_array(&doc, &[100.0, 200.0, 150.0, 220.0]).unwrap(),
        )
        .unwrap();
        let mut ap = doc.new_dict().unwrap();
        ap.dict_put(
            "BBox",
            objects::real_array(&doc, &[0.0, 0.0, 50.0, 20.0]).unwrap(),
        )
        .unwrap();
        assert_eq!(
            placement(&item, &ap).unwrap(),
            Some([1.0, 0.0, 0.0, 1.0, 100.0, 200.0])
        );
        // Turned a quarter (a field's /MK /R 90): its 20 × 50 box fills the 50 × 20 rect.
        ap.dict_put(
            "BBox",
            objects::real_array(&doc, &[0.0, 0.0, 20.0, 50.0]).unwrap(),
        )
        .unwrap();
        ap.dict_put(
            "Matrix",
            objects::real_array(&doc, &[0.0, 1.0, -1.0, 0.0, 0.0, 0.0]).unwrap(),
        )
        .unwrap();
        assert_eq!(
            placement(&item, &ap).unwrap(),
            Some([1.0, 0.0, 0.0, 1.0, 150.0, 200.0])
        );
    }

    #[test]
    fn writes_numbers_briefly() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(-0.0000001), "0");
        assert_eq!(num(0.123456789), "0.123457");
    }
}
