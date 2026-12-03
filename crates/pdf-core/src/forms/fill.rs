//! Filling fields in and clearing them (section 6.15). The caller wraps each call in a
//! journal operation.

use mupdf::pdf::{PdfDocument, PdfObject};

use super::read::{read_options, read_selected};
use super::{
    FieldKind, FieldValue, acro_form, ff, field_of, flags, full_name, has_state, kind, name_of,
    object_number, on_states, widgets_of,
};
use crate::error::{Error, Result};
use crate::objects;

/// The widget with object number `id` on `page`.
fn find_widget(doc: &PdfDocument, page: usize, id: u32) -> Result<PdfObject> {
    let page_no = i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?;
    if page_no >= doc.page_count()? {
        return Err(Error::PageOutOfRange(page));
    }
    if let Some(annots) = doc.find_page(page_no)?.get_dict("Annots")? {
        for item in objects::array_items(&annots)? {
            if object_number(&item)? == Some(id)
                && name_of(&item, "Subtype")?.as_deref() == Some(b"Widget")
            {
                return Ok(item);
            }
        }
    }
    Err(Error::InvalidArgument(format!(
        "page {page} has no form field {id}"
    )))
}

/// Fills in the field of widget `id` on `page` with `value`, and draws its widgets anew
/// (text and choice fields) or switches their states (checkboxes and radio buttons).
pub fn set_field_value(
    doc: &mut PdfDocument,
    page: usize,
    id: u32,
    value: &FieldValue,
) -> Result<()> {
    let widget = find_widget(doc, page, id)?;
    let Some(kind) = kind(&widget)? else {
        return Err(Error::InvalidArgument(
            "the widget belongs to no field".into(),
        ));
    };
    let f = flags(&widget)?;
    if f & (ff::READ_ONLY | ff::FILE_SELECT) != 0 {
        return Err(Error::FieldReadOnly);
    }
    let mut field = field_of(&widget)?;
    match (kind, value) {
        (FieldKind::Text, FieldValue::Text(text)) => {
            let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
            if f & ff::MULTILINE == 0 {
                text = text.replace('\n', " ");
            }
            if let Some(max) = super::inherited_int(&widget, "MaxLen")?.filter(|m| *m > 0) {
                text = text.chars().take(max as usize).collect();
            }
            // Line breaks as Acrobat writes them.
            let stored = text.replace('\n', "\r");
            if same_text(&field, &stored)? {
                return Ok(());
            }
            field.dict_put("V", objects::text_string(doc, &stored)?)?;
            redraw(doc, &field)
        }
        (FieldKind::Combo, FieldValue::Text(text)) if f & ff::EDIT != 0 => {
            let text = text.replace(['\r', '\n'], " ");
            if same_text(&field, &text)? && field.get_dict("I")?.is_none() {
                return Ok(());
            }
            field.dict_put("V", objects::text_string(doc, &text)?)?;
            if field.get_dict("I")?.is_some() {
                field.dict_delete("I")?;
            }
            redraw(doc, &field)
        }
        (FieldKind::Combo | FieldKind::List, FieldValue::Choice(values)) => {
            let options = read_options(&widget)?;
            let multi = kind == FieldKind::List && f & ff::MULTI_SELECT != 0;
            let editable = kind == FieldKind::Combo && f & ff::EDIT != 0;
            if values.len() > 1 && !multi {
                return Err(Error::InvalidArgument(
                    "only one item of this field can be chosen".into(),
                ));
            }
            let mut indices = Vec::new();
            for v in values {
                match options.iter().position(|o| &o.value == v) {
                    Some(i) => indices.push(i),
                    None if editable => {}
                    None => {
                        return Err(Error::InvalidArgument(format!(
                            "the field has no item {v:?}"
                        )));
                    }
                }
            }
            let current = read_selected(&widget, field.get_dict("V")?.as_ref(), &options)?;
            if current == *values && (multi || field.get_dict("I")?.is_none()) {
                return Ok(());
            }
            match values.as_slice() {
                [] => field.dict_delete("V")?,
                [one] => field.dict_put("V", objects::text_string(doc, one)?)?,
                many => {
                    let mut array = doc.new_array()?;
                    for v in many {
                        array.array_push(objects::text_string(doc, v)?)?;
                    }
                    field.dict_put("V", array)?;
                }
            }
            // `/I` names the chosen items for a list that allows several; elsewhere one
            // left from before would contradict `/V`.
            if multi && !indices.is_empty() {
                indices.sort_unstable();
                indices.dedup();
                let mut array = doc.new_array()?;
                for i in indices {
                    array.array_push(PdfObject::new_int(i32::try_from(i).unwrap_or(0))?)?;
                }
                field.dict_put("I", array)?;
            } else if field.get_dict("I")?.is_some() {
                field.dict_delete("I")?;
            }
            redraw(doc, &field)
        }
        (FieldKind::Checkbox | FieldKind::Radio, FieldValue::Checked(on)) => {
            if !*on && kind == FieldKind::Radio && f & ff::NO_TOGGLE_TO_OFF != 0 {
                return Ok(());
            }
            draw_missing_buttons(doc, &field, kind)?;
            let widget = find_widget(doc, page, id)?;
            let state = if *on {
                on_states(&widget)?
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| b"Yes".to_vec())
            } else {
                b"Off".to_vec()
            };
            set_button_state(&mut field, &state, true)
        }
        _ => Err(Error::InvalidArgument(format!(
            "a {kind:?} field can't take {value:?}"
        ))),
    }
}

/// Whether the field's value is the text `text` already (no value counts as empty).
fn same_text(field: &PdfObject, text: &str) -> Result<bool> {
    Ok(match field.get_dict("V")? {
        Some(v) => super::text_of(&v)?.as_deref() == Some(text),
        None => text.is_empty(),
    })
}

/// Draws the appearances of every widget of a text or choice field anew.
fn redraw(doc: &mut PdfDocument, field: &PdfObject) -> Result<()> {
    for mut widget in widgets_of(field)? {
        super::appearance::write(doc, &mut widget)?;
    }
    Ok(())
}

/// Gives the widgets of a checkbox or radio button field that have no on state an
/// appearance (`appearance::write_button`), so turning them on shows: a checkbox's on state
/// is `/Yes`; each radio button's its place among the field's widgets (`/0`, `/1`…), so
/// they turn on one at a time, and an `/Opt` array maps them to export values, as the
/// standard says.
fn draw_missing_buttons(doc: &mut PdfDocument, field: &PdfObject, kind: FieldKind) -> Result<()> {
    for (i, mut widget) in widgets_of(field)?.into_iter().enumerate() {
        if on_states(&widget)?.is_empty() {
            let on = if kind == FieldKind::Radio {
                i.to_string()
            } else {
                "Yes".to_owned()
            };
            super::appearance::write_button(doc, &mut widget, on.as_bytes())?;
        }
    }
    Ok(())
}

/// Sets each widget of a button field to appearance state `state` where its appearance
/// has it, `/Off` elsewhere (so a radio button's siblings turn off, and buttons in unison
/// turn on together), and the field's value to `state` (or removes the value when `value`
/// is false). Only what differs is written.
fn set_button_state(field: &mut PdfObject, state: &[u8], value: bool) -> Result<()> {
    if value {
        if name_of(field, "V")?.as_deref() != Some(state) {
            field.dict_put("V", PdfObject::new_name(&String::from_utf8_lossy(state))?)?;
        }
    } else if field.get_dict("V")?.is_some() {
        field.dict_delete("V")?;
    }
    for mut widget in widgets_of(field)? {
        let shown = if state != b"Off" && has_state(&widget, state)? {
            state
        } else {
            b"Off"
        };
        // A widget without `/AS` shows as off.
        let current = name_of(&widget, "AS")?.unwrap_or_else(|| b"Off".to_vec());
        if current != shown {
            widget.dict_put("AS", PdfObject::new_name(&String::from_utf8_lossy(shown))?)?;
        }
    }
    Ok(())
}

/// Clears fields to their default values (`/DV`, or empty), as Acrobat's Clear Form and
/// the Reset Form action do: every field when `names` is empty and `exclude` is true;
/// otherwise the fields named (with the fields under them), or with `exclude`, all but
/// those. Push buttons and signatures have no value and stay as they are, and so do
/// read-only fields, which the user could not fill back in. Returns how many fields
/// changed.
pub fn reset_form(doc: &mut PdfDocument, names: &[String], exclude: bool) -> Result<usize> {
    let Some(form) = acro_form(doc)? else {
        return Ok(0);
    };
    let Some(top) = form.get_dict("Fields")? else {
        return Ok(0);
    };
    // Every field that has widgets, once.
    let mut fields: Vec<PdfObject> = Vec::new();
    let mut seen: Vec<u32> = Vec::new();
    for root in objects::array_items(&top)? {
        for widget in widgets_of(&root)? {
            let field = field_of(&widget)?;
            if let Some(n) = object_number(&field)? {
                if seen.contains(&n) {
                    continue;
                }
                seen.push(n);
            }
            fields.push(field);
        }
    }
    let mut changed = 0;
    for mut field in fields {
        let Some(first) = widgets_of(&field)?.into_iter().next() else {
            continue;
        };
        let Some(kind) = kind(&first)? else {
            continue;
        };
        if matches!(kind, FieldKind::Button | FieldKind::Signature)
            || flags(&first)? & ff::READ_ONLY != 0
        {
            continue;
        }
        let name = full_name(&field)?;
        let listed = names
            .iter()
            .any(|n| name == *n || name.starts_with(&format!("{n}.")));
        if listed == exclude {
            continue;
        }
        let default = field.get_dict_inheritable("DV")?;
        let before = field.get_dict("V")?.map(|v| v.to_string());
        let after = default.as_ref().map(|d| d.to_string());
        let stale_index = field.get_dict("I")?.is_some();
        match kind {
            FieldKind::Checkbox | FieldKind::Radio => {
                let state = match &default {
                    Some(d) if d.is_name()? => d.as_name()?,
                    _ => b"Off".to_vec(),
                };
                let states = |field: &PdfObject| -> Result<Vec<Option<Vec<u8>>>> {
                    widgets_of(field)?
                        .iter()
                        .map(|w| name_of(w, "AS"))
                        .collect()
                };
                let states_before = states(&field)?;
                set_button_state(&mut field, &state, default.is_some())?;
                if before != after || states_before != states(&field)? {
                    changed += 1;
                }
            }
            _ => {
                if before == after && !stale_index {
                    continue;
                }
                match default {
                    Some(d) => field.dict_put("V", d.try_clone()?)?,
                    None => field.dict_delete("V")?,
                }
                if stale_index {
                    field.dict_delete("I")?;
                }
                redraw(doc, &field)?;
                changed += 1;
            }
        }
    }
    Ok(changed)
}
