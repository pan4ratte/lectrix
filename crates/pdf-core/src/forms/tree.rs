//! The form's field tree, as Prepare form changes it (ADR 0040): names, unique among
//! siblings, with dots making the hierarchy ("address.city" is field "city" under
//! "address"); a field with one widget written merged with it, `/Kids` once it has more.

use std::collections::HashMap;

use mupdf::pdf::{PdfDocument, PdfObject};

use super::{FieldKind, MAX_DEPTH, acro_form, field_of, full_name, kind, object_number, text_of};
use crate::error::{Error, Result};
use crate::objects;

/// Keys of a field (as against its widget's) that a merged field and widget hold, moved to
/// the field when it gets a second widget. `/DA` and `/Q` stay on the widget too: both may
/// be on either.
const FIELD_KEYS: [&str; 11] = [
    "FT", "Ff", "T", "TU", "TM", "V", "DV", "Opt", "MaxLen", "TI", "I",
];

/// Additional-action triggers of a field (keystroke, format, validate, calculate); the
/// rest are its widget's.
const FIELD_TRIGGERS: [&str; 4] = ["K", "F", "V", "C"];

/// The names of every field in the form: each terminal field's full name with its kind
/// and object number, and the names of the nodes above them.
pub(crate) struct Names {
    pub terminal: HashMap<String, (Option<FieldKind>, Option<u32>)>,
    pub groups: std::collections::HashSet<String>,
}

impl Names {
    pub(crate) fn read(doc: &PdfDocument) -> Result<Names> {
        let mut out = Names {
            terminal: HashMap::new(),
            groups: Default::default(),
        };
        let Some(top) = acro_form(doc)?.and_then(|f| f.get_dict("Fields").ok().flatten()) else {
            return Ok(out);
        };
        for root in objects::array_items(&top)? {
            for widget in super::widgets_of(&root)? {
                let field = field_of(&widget)?;
                let name = full_name(&field)?;
                if name.is_empty() {
                    continue;
                }
                let mut prefix = String::new();
                for part in name.split('.').take(name.split('.').count() - 1) {
                    if !prefix.is_empty() {
                        prefix.push('.');
                    }
                    prefix.push_str(part);
                    out.groups.insert(prefix.clone());
                }
                out.terminal
                    .entry(name)
                    .or_insert((kind(&widget)?, object_number(&field)?));
            }
        }
        Ok(out)
    }

    /// Whether `name` is taken, by a field or as a group of fields.
    pub(crate) fn taken(&self, name: &str) -> bool {
        self.terminal.contains_key(name) || self.groups.contains(name)
    }

    /// `name` if it is free and no field sits above it; else the same name with the
    /// next free number at its end ("Text1" taken gives "Text2").
    pub(crate) fn free(&self, name: &str) -> String {
        if self.blocked(name) {
            // A field sits above it: the name stays one part.
            return self.free(&name.replace('.', "_"));
        }
        if !self.taken(name) {
            return name.to_owned();
        }
        let base = name.trim_end_matches(|c: char| c.is_ascii_digit());
        // "Name" taken gives "Name2"; "Text1" taken, "Text2".
        let start: u64 = name[base.len()..].parse().map_or(2, |n: u64| n + 1);
        let base = if base.is_empty() { "Field" } else { base };
        let mut n = start.max(1);
        loop {
            let candidate = format!("{base}{n}");
            if !self.taken(&candidate) {
                return candidate;
            }
            n += 1;
        }
    }

    /// The first free name `prefix` + a number, from 1 ("Text1").
    pub(crate) fn numbered(&self, prefix: &str) -> String {
        let mut n = 1;
        loop {
            let candidate = format!("{prefix}{n}");
            if !self.taken(&candidate) {
                return candidate;
            }
            n += 1;
        }
    }

    /// Whether a field sits above `name` ("Text1" above "Text1.a"), so that it can't be
    /// a name.
    pub(crate) fn blocked(&self, name: &str) -> bool {
        let mut prefix = String::new();
        let parts: Vec<&str> = name.split('.').collect();
        for part in &parts[..parts.len().saturating_sub(1)] {
            if !prefix.is_empty() {
                prefix.push('.');
            }
            prefix.push_str(part);
            if self.terminal.contains_key(&prefix) {
                return true;
            }
        }
        false
    }
}

/// Checks a full name: parts without dots at their ends, none empty.
pub(crate) fn check_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(Error::InvalidArgument("a field needs a name".into()));
    }
    if name.split('.').any(|p| p.is_empty()) {
        return Err(Error::InvalidArgument(
            "a field's name can't start or end with a dot, or have two in a row".into(),
        ));
    }
    Ok(())
}

/// The form dictionary, made if the document has none, with what fields Lectrix makes
/// need: `/Fields`, `/DA` (Helvetica, sized to fit, black) and `/DR` with Helvetica and
/// ZapfDingbats (an existing `/DR` kept, those two added if missing).
pub(crate) fn ensure_form(doc: &mut PdfDocument) -> Result<PdfObject> {
    let mut form = ensure_fields(doc)?;
    if form.get_dict("DA")?.is_none() {
        form.dict_put("DA", PdfObject::new_string("/Helv 0 Tf 0 g")?)?;
    }
    ensure_font(doc, &mut form, "Helv")?;
    ensure_font(doc, &mut form, "ZaDb")?;
    Ok(form)
}

/// The form dictionary, made if the document has none, with `/Fields` and nothing else (a
/// signature needs no fonts of the form's).
pub(crate) fn ensure_fields(doc: &mut PdfDocument) -> Result<PdfObject> {
    let mut catalog = doc.catalog()?;
    let mut form = match acro_form(doc)? {
        Some(f) => f,
        None => {
            let f = doc.add_object(&doc.new_dict()?)?;
            catalog.dict_put("AcroForm", f)?;
            catalog
                .get_dict("AcroForm")?
                .ok_or_else(|| Error::InvalidArgument("could not make the form".into()))?
        }
    };
    objects::child_array(doc, &mut form, "Fields")?;
    Ok(form)
}

/// Adds font `resource` to the form's `/DR /Font` if it is not there: one of the standard
/// fonts by the names Acrobat gives them. A name that is neither there nor standard is an
/// error.
pub(crate) fn ensure_font(
    doc: &mut PdfDocument,
    form: &mut PdfObject,
    resource: &str,
) -> Result<()> {
    let mut dr = objects::child_dict(doc, form, "DR")?;
    let mut fonts = objects::child_dict(doc, &mut dr, "Font")?;
    if fonts.get_dict(resource)?.is_some() {
        return Ok(());
    }
    let base = if resource == "ZaDb" {
        "ZapfDingbats"
    } else {
        super::design::STANDARD_FONTS
            .iter()
            .find(|(r, _)| *r == resource)
            .map(|(_, n)| *n)
            .ok_or_else(|| Error::InvalidArgument(format!("the form has no font {resource}")))?
    };
    let mut font = doc.new_dict()?;
    font.dict_put("Type", PdfObject::new_name("Font")?)?;
    font.dict_put("Subtype", PdfObject::new_name("Type1")?)?;
    font.dict_put("BaseFont", PdfObject::new_name(base)?)?;
    if resource != "ZaDb" {
        font.dict_put("Encoding", PdfObject::new_name("WinAnsiEncoding")?)?;
    }
    let font = doc.add_object(&font)?;
    fonts.dict_put(resource, font)?;
    Ok(())
}

/// The array that holds `node`: its parent's `/Kids`, or the form's `/Fields`.
fn holder(doc: &PdfDocument, node: &PdfObject) -> Result<Option<PdfObject>> {
    match node.get_dict("Parent")? {
        Some(p) if p.is_dict()? => Ok(p.get_dict("Kids")?),
        _ => Ok(acro_form(doc)?.and_then(|f| f.get_dict("Fields").ok().flatten())),
    }
}

/// Removes the references to object `num` from `array`.
pub(crate) fn remove_ref(array: &mut PdfObject, num: u32) -> Result<()> {
    if !array.is_array()? {
        return Ok(());
    }
    let mut i = i32::try_from(array.len()?).unwrap_or(i32::MAX);
    while i > 0 {
        i -= 1;
        if let Some(item) = array.get_array(i)?
            && object_number(&item)? == Some(num)
        {
            array.array_delete(i)?;
        }
    }
    Ok(())
}

/// Replaces the references to object `from` in `array` with `to`.
fn replace_ref(array: &mut PdfObject, from: u32, to: &PdfObject) -> Result<()> {
    if !array.is_array()? {
        return Ok(());
    }
    for i in 0..i32::try_from(array.len()?).unwrap_or(i32::MAX) {
        if let Some(item) = array.get_array(i)?
            && object_number(&item)? == Some(from)
        {
            array.array_put(i, to.clone())?;
        }
    }
    Ok(())
}

/// Takes `node` out of the tree (its parent's `/Kids` or `/Fields`), and the nodes above
/// it that are left with nothing below them. Returns the object numbers of the nodes taken
/// out (for the calculation order).
pub(crate) fn detach(doc: &PdfDocument, node: &PdfObject) -> Result<Vec<u32>> {
    let mut removed = Vec::new();
    let Some(mut num) = object_number(node)? else {
        return Ok(removed);
    };
    let mut node = node.clone();
    for _ in 0..MAX_DEPTH {
        removed.push(num);
        let Some(mut array) = holder(doc, &node)? else {
            break;
        };
        remove_ref(&mut array, num)?;
        let emptied = array.is_array()? && array.len()? == 0;
        let parent = node
            .get_dict("Parent")?
            .filter(|p| p.is_dict().unwrap_or(false));
        match parent {
            Some(p) if emptied => {
                let Some(n) = object_number(&p)? else { break };
                node = p;
                num = n;
            }
            _ => break,
        }
    }
    Ok(removed)
}

/// Puts `node` (a field or a merged field and widget) into the tree at `name`: its `/T`
/// set to the last part, under the nodes the parts before name, made where missing.
pub(crate) fn attach(doc: &mut PdfDocument, node: &PdfObject, name: &str) -> Result<()> {
    check_name(name)?;
    let form = ensure_fields(doc)?;
    let parts: Vec<&str> = name.split('.').collect();
    let (last, groups) = parts
        .split_last()
        .ok_or_else(|| Error::InvalidArgument("a field needs a name".into()))?;
    let mut parent: Option<PdfObject> = None;
    for part in groups {
        let siblings = match &parent {
            Some(p) => p.get_dict("Kids")?,
            None => form.get_dict("Fields")?,
        };
        let mut found = None;
        if let Some(s) = &siblings {
            for kid in objects::array_items(s)? {
                if let Some(t) = kid.get_dict("T")?
                    && text_of(&t)?.as_deref() == Some(part)
                {
                    found = Some(kid);
                    break;
                }
            }
        }
        let next = match found {
            Some(n) => n,
            None => {
                let mut group = doc.new_dict()?;
                group.dict_put("T", objects::text_string(doc, part)?)?;
                group.dict_put("Kids", doc.new_array()?)?;
                if let Some(p) = &parent {
                    group.dict_put("Parent", p.clone())?;
                }
                let group = doc.add_object(&group)?;
                push_child(doc, parent.as_ref(), &group)?;
                group
            }
        };
        parent = Some(next);
    }
    let mut node = node.clone();
    node.dict_put("T", objects::text_string(doc, last)?)?;
    match &parent {
        Some(p) => node.dict_put("Parent", p.clone())?,
        None => {
            if node.get_dict("Parent")?.is_some() {
                node.dict_delete("Parent")?;
            }
        }
    }
    push_child(doc, parent.as_ref(), &node)
}

/// Appends `node` to `parent`'s `/Kids`, or to the form's `/Fields`.
fn push_child(doc: &mut PdfDocument, parent: Option<&PdfObject>, node: &PdfObject) -> Result<()> {
    let mut array = match parent {
        Some(p) => {
            let mut p = p.clone();
            objects::child_array(doc, &mut p, "Kids")?
        }
        None => {
            let mut form = ensure_fields(doc)?;
            objects::child_array(doc, &mut form, "Fields")?
        }
    };
    array.array_push(node.clone())?;
    Ok(())
}

/// Gives a field written merged with its widget a dictionary of its own, with the widget
/// as its one kid, so that it can take more widgets; returns the field. A field with
/// kids already is returned as it is. References to the old object as a field (its place
/// in the tree, the calculation order) go to the new one.
pub(crate) fn split_field(doc: &mut PdfDocument, field: &PdfObject) -> Result<PdfObject> {
    if field.get_dict("Kids")?.is_some() {
        return Ok(field.clone());
    }
    let mut widget = field.clone();
    let Some(widget_num) = object_number(&widget)? else {
        return Err(Error::InvalidArgument("the field is not an object".into()));
    };
    let mut new_field = doc.new_dict()?;
    for key in FIELD_KEYS {
        if let Some(v) = widget.get_dict(key)? {
            new_field.dict_put(key, v)?;
            widget.dict_delete(key)?;
        }
    }
    if let Some(p) = widget.get_dict("Parent")? {
        new_field.dict_put("Parent", p)?;
    }
    // A widget's additional actions that belong to the field go with it.
    if let Some(mut aa) = widget.get_dict("AA")? {
        let mut field_aa = doc.new_dict()?;
        for key in FIELD_TRIGGERS {
            if let Some(v) = aa.get_dict(key)? {
                field_aa.dict_put(key, v)?;
                aa.dict_delete(key)?;
            }
        }
        if field_aa.dict_len()? > 0 {
            new_field.dict_put("AA", field_aa)?;
        }
        if aa.dict_len()? == 0 {
            widget.dict_delete("AA")?;
        }
    }
    let mut kids = doc.new_array()?;
    kids.array_push(widget.clone())?;
    new_field.dict_put("Kids", kids)?;
    let new_field = doc.add_object(&new_field)?;
    if let Some(mut array) = holder(doc, &new_field)? {
        replace_ref(&mut array, widget_num, &new_field)?;
    }
    if let Some(form) = acro_form(doc)?
        && let Some(mut order) = form.get_dict("CO")?
    {
        replace_ref(&mut order, widget_num, &new_field)?;
    }
    widget.dict_put("Parent", new_field.clone())?;
    Ok(new_field)
}

/// Turns a field with one widget back into a merged field and widget, as Acrobat writes
/// it, when it was split and is left with one widget (after the others were deleted).
/// Only a field with nothing of its own but field keys is merged.
pub(crate) fn merge_single(doc: &mut PdfDocument, field: &PdfObject) -> Result<()> {
    let Some(kids) = field.get_dict("Kids")? else {
        return Ok(());
    };
    let items = objects::array_items(&kids)?;
    let [widget] = items.as_slice() else {
        return Ok(());
    };
    // A radio group stays a parent with kids, as Acrobat writes radio buttons.
    if kind(widget)? == Some(FieldKind::Radio) || widget.get_dict("T")?.is_some() {
        return Ok(());
    }
    let (Some(field_num), Some(_)) = (object_number(field)?, object_number(widget)?) else {
        return Ok(());
    };
    let mut widget = widget.clone();
    for (key, value) in objects::dict_entries(field)? {
        let Ok(name) = key.as_name() else { continue };
        let name = String::from_utf8_lossy(&name).into_owned();
        match name.as_str() {
            "Kids" => {}
            "AA" => {
                let mut aa = objects::child_dict(doc, &mut widget, "AA")?;
                for (k, v) in objects::dict_entries(&value)? {
                    if let Ok(k) = k.as_name() {
                        aa.dict_put(String::from_utf8_lossy(&k).as_ref(), v)?;
                    }
                }
            }
            "Parent" => widget.dict_put("Parent", value)?,
            _ => widget.dict_put(name.as_str(), value)?,
        }
    }
    if field.get_dict("Parent")?.is_none() && widget.get_dict("Parent")?.is_some() {
        widget.dict_delete("Parent")?;
    }
    if let Some(mut array) = holder(doc, field)? {
        replace_ref(&mut array, field_num, &widget)?;
    }
    if let Some(form) = acro_form(doc)?
        && let Some(mut order) = form.get_dict("CO")?
    {
        replace_ref(&mut order, field_num, &widget)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(terminal: &[&str]) -> Names {
        let mut n = Names {
            terminal: HashMap::new(),
            groups: Default::default(),
        };
        for t in terminal {
            n.terminal.insert((*t).into(), (None, None));
            let parts: Vec<&str> = t.split('.').collect();
            for i in 1..parts.len() {
                n.groups.insert(parts[..i].join("."));
            }
        }
        n
    }

    #[test]
    fn free_names_count_up() {
        let n = names(&["Text1", "Text2", "address.city"]);
        assert_eq!(n.numbered("Text"), "Text3");
        assert_eq!(n.numbered("Check Box"), "Check Box1");
        assert_eq!(n.free("Text1"), "Text3");
        assert_eq!(n.free("Name"), "Name");
        assert_eq!(n.free("address"), "address2");
        assert_eq!(n.free("address.city"), "address.city2");
        assert_eq!(n.free("Text1.a"), "Text1_a");
        assert!(n.blocked("Text1.a"));
        assert!(!n.blocked("address.zip"));
    }

    #[test]
    fn names_are_checked() {
        assert!(check_name("a.b").is_ok());
        assert!(check_name("").is_err());
        assert!(check_name(".a").is_err());
        assert!(check_name("a..b").is_err());
    }
}
