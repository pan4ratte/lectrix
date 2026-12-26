//! The fields on a page, as the viewer shows and fills them (section 6.15).

use mupdf::pdf::{PdfDocument, PdfObject};

use super::script::KeyFilter;
use super::{
    ChoiceOption, FieldKind, FormField, acro_form, alignment, default_appearance, ff, field_of,
    flags, full_name, kind, mk_color, name_of, object_number, on_states, text_of,
};
use crate::error::{Error, Result};
use crate::geometry::{PageGeometry, normalize_rotation, read_page_boxes};
use crate::objects;

/// Most fields read on one page (a guard against runaway files; the busiest real form in
/// the local corpus has 1,356 widgets in all).
const MAX_FIELDS: usize = 10_000;

/// Annotation flags of a widget that is not shown on screen: Hidden (bit 2) and NoView
/// (bit 6).
const NOT_SHOWN: i32 = 2 | 32;

/// The widgets of form fields on `page`, in the order Tab goes through them: the page's
/// `/Tabs` (rows or columns), else the order of its `/Annots`. Push buttons are left out:
/// they are followed as links (`links.rs`).
pub fn page_fields(doc: &PdfDocument, page: usize) -> Result<Vec<FormField>> {
    let page_no = i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?;
    if page_no >= doc.page_count()? {
        return Err(Error::PageOutOfRange(page));
    }
    let page_obj = doc.find_page(page_no)?;
    let Some(annots) = page_obj.get_dict("Annots")? else {
        return Ok(Vec::new());
    };
    let items = objects::array_items(&annots)?;
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let form = acro_form(doc)?;
    let geometry = PageGeometry::new(&read_page_boxes(&page_obj)?);
    let scripts = super::script::scripts_on(doc);
    let mut out = Vec::new();
    for item in items {
        if out.len() >= MAX_FIELDS {
            break;
        }
        if let Some(field) = read_widget(&item, &geometry, form.as_ref(), scripts)? {
            out.push(field);
        }
    }
    match name_of(&page_obj, "Tabs")?.as_deref() {
        Some(b"R") => out.sort_by(|a, b| row_key(a).total_cmp(&row_key(b))),
        Some(b"C") => out.sort_by(|a, b| column_key(a).total_cmp(&column_key(b))),
        _ => {}
    }
    Ok(out)
}

/// Rows: top to bottom, then left to right (tops within a point are one row).
fn row_key(f: &FormField) -> f64 {
    f64::from(f.rect[1]).round() * 1e5 + f64::from(f.rect[0])
}

/// Columns: left to right, then top to bottom.
fn column_key(f: &FormField) -> f64 {
    f64::from(f.rect[0]).round() * 1e5 + f64::from(f.rect[1])
}

fn read_widget(
    obj: &PdfObject,
    geometry: &PageGeometry,
    form: Option<&PdfObject>,
    scripts: bool,
) -> Result<Option<FormField>> {
    if !obj.is_dict()? || name_of(obj, "Subtype")?.as_deref() != Some(b"Widget") {
        return Ok(None);
    }
    let shown = match obj.get_dict("F")? {
        Some(f) if f.is_int()? => f.as_int()? & NOT_SHOWN == 0,
        _ => true,
    };
    let Some(id) = object_number(obj)? else {
        return Ok(None);
    };
    let Some(kind) = kind(obj)? else {
        return Ok(None);
    };
    if !shown || kind == FieldKind::Button {
        return Ok(None);
    }
    let Some(rect) = (match obj.get_dict("Rect")? {
        Some(r) => objects::rect(&r)?,
        None => None,
    }) else {
        return Ok(None);
    };
    let view = geometry.user_rect_to_view(rect).normalized();
    if view.is_empty() {
        return Ok(None);
    }
    let field = field_of(obj)?;
    let f = flags(obj)?;
    let rotate = match obj.get_dict("MK")? {
        Some(mk) => match mk.get_dict("R")? {
            Some(r) => objects::number(&r)?.map_or(0, |v| v.round() as i32),
            None => 0,
        },
        None => 0,
    };
    let da = default_appearance(obj, form)?;
    let tooltip = match obj.get_dict_inheritable("TU")? {
        Some(t) => text_of(&t)?.filter(|t| !t.trim().is_empty()),
        None => None,
    };
    let value = obj.get_dict_inheritable("V")?;
    let options = if matches!(kind, FieldKind::Combo | FieldKind::List) {
        read_options(obj)?
    } else {
        Vec::new()
    };
    let selected = if options.is_empty() && kind != FieldKind::Combo {
        Vec::new()
    } else {
        read_selected(obj, value.as_ref(), &options)?
    };
    let text = match (&value, kind) {
        (Some(v), FieldKind::Text | FieldKind::Combo) => {
            text_of(v)?.map(|t| t.replace("\r\n", "\n").replace('\r', "\n"))
        }
        _ => None,
    }
    .unwrap_or_default();
    let checked = match kind {
        FieldKind::Checkbox | FieldKind::Radio => match name_of(obj, "AS")? {
            Some(state) => state != b"Off",
            None => match &value {
                Some(v) if v.is_name()? => {
                    let v = v.as_name()?;
                    v != b"Off" && on_states(obj)?.contains(&v)
                }
                _ => false,
            },
        },
        _ => false,
    };
    // What typing accepts and the date picker's format come from the field's scripts,
    // when they run.
    let (keys, date_format) = if scripts && kind == FieldKind::Text && f & ff::PASSWORD == 0 {
        super::script::text_format(obj)?
    } else {
        (KeyFilter::Any, None)
    };
    let max_len = match super::inherited_int(obj, "MaxLen")? {
        Some(n) if n > 0 => u32::try_from(n).ok(),
        _ => None,
    };
    let signed = kind == FieldKind::Signature
        && match &value {
            Some(v) => !v.is_null()?,
            None => false,
        };
    Ok(Some(FormField {
        id,
        name: full_name(&field)?,
        kind,
        rect: [
            view.x0 as f32,
            view.y0 as f32,
            view.x1 as f32,
            view.y1 as f32,
        ],
        turn: normalize_rotation(rotate - geometry.rotation),
        tooltip,
        read_only: f & (ff::READ_ONLY | ff::FILE_SELECT) != 0,
        required: f & ff::REQUIRED != 0,
        text,
        checked,
        signed,
        can_uncheck: kind != FieldKind::Radio || f & ff::NO_TOGGLE_TO_OFF == 0,
        options,
        selected,
        multiline: kind == FieldKind::Text && f & ff::MULTILINE != 0,
        password: kind == FieldKind::Text && f & ff::PASSWORD != 0,
        comb: kind == FieldKind::Text
            && f & (ff::COMB | ff::MULTILINE | ff::PASSWORD | ff::FILE_SELECT) == ff::COMB
            && max_len.is_some(),
        scrolls: f & ff::DO_NOT_SCROLL == 0,
        editable: kind == FieldKind::Combo && f & ff::EDIT != 0,
        multi_select: kind == FieldKind::List && f & ff::MULTI_SELECT != 0,
        max_len: if kind == FieldKind::Text {
            max_len
        } else {
            None
        },
        top_index: match super::inherited_int(obj, "TI")? {
            Some(t) if kind == FieldKind::List && t > 0 => t as u32,
            _ => 0,
        },
        align: alignment(obj, form)?,
        font_size: da.size.unwrap_or(0.0) as f32,
        color: da.color,
        background: mk_color(obj, "BG")?,
        keys,
        date_format,
    }))
}

/// A choice field's items (`/Opt`, inherited): a string is both value and label; a pair is
/// `[value label]`.
pub(crate) fn read_options(widget: &PdfObject) -> Result<Vec<ChoiceOption>> {
    let Some(opt) = widget.get_dict_inheritable("Opt")? else {
        return Ok(Vec::new());
    };
    if !opt.is_array()? {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for item in objects::array_items(&opt)? {
        if let Some(text) = text_of(&item)? {
            out.push(ChoiceOption {
                value: text.clone(),
                label: text,
            });
        } else if item.is_array()? {
            let part = |i: i32| -> Result<Option<String>> {
                match item.get_array(i)? {
                    Some(p) => text_of(&p),
                    None => Ok(None),
                }
            };
            if let Some(value) = part(0)? {
                let label = part(1)?.unwrap_or_else(|| value.clone());
                out.push(ChoiceOption { value, label });
            }
        }
    }
    Ok(out)
}

/// The values of a choice field's chosen items: `/V` (a string or an array of them), else
/// the items `/I` points at.
pub(crate) fn read_selected(
    widget: &PdfObject,
    value: Option<&PdfObject>,
    options: &[ChoiceOption],
) -> Result<Vec<String>> {
    if let Some(v) = value {
        if let Some(t) = text_of(v)? {
            return Ok(if t.is_empty() { Vec::new() } else { vec![t] });
        }
        if v.is_array()? {
            let mut out = Vec::new();
            for item in objects::array_items(v)? {
                if let Some(t) = text_of(&item)? {
                    out.push(t);
                }
            }
            return Ok(out);
        }
    }
    let Some(indices) = widget.get_dict_inheritable("I")? else {
        return Ok(Vec::new());
    };
    Ok(objects::numbers(&indices)?
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| options.get(i as usize).map(|o| o.value.clone()))
        .collect())
}
