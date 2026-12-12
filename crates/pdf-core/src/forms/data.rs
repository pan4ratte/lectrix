//! Form data in and out (section 6.15): every field's value written as FDF or XFDF, as
//! Acrobat's Export Data writes them, and such a file's values filled in, as its Import
//! Data does.
//!
//! An FDF file is PDF syntax (`%FDF-1.2`, a catalog with `/FDF /Fields`), read through
//! MuPDF, which opens it as a document; XFDF is its XML form, read with `quick-xml`. Both
//! are written by Lectrix: MuPDF has no FDF writer. A field's place in the hierarchy is
//! written as Acrobat writes it, nested by the parts of its name (`/Kids` in FDF, `<field>`
//! inside `<field>` in XFDF); a file that gives full names flat reads the same.
//!
//! Importing writes values as filling in does (`fill.rs`, appearances drawn by Lectrix,
//! ADR 0038), into read-only fields too, as Acrobat's import does (the user's decision,
//! 2026-12-12): only typing can't change them. The form's calculations run once after.

use std::borrow::Cow;

use mupdf::pdf::{PdfDocument, PdfObject};
use quick_xml::XmlVersion;
use quick_xml::events::Event;
use quick_xml::reader::Reader;

use super::read::{read_options, read_selected};
use super::{
    FieldKind, FieldValue, acro_form, field_of, full_name, has_state, kind, name_of, object_number,
    script, text_of, widgets_of,
};
use crate::error::{Error, Result};
use crate::objects;

/// Most values read from one file (a guard against runaway files).
const MAX_VALUES: usize = 100_000;

/// Most levels of fields inside fields read from a file.
const MAX_LEVELS: usize = 32;

/// A field's value as form data carries it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataValue {
    /// Text: a text field's, a dropdown's, one item of a list box (FDF: a string).
    Text(String),
    /// A checkbox's or radio button's state (`Off`, or the state that is on), as FDF writes
    /// it (a name). XFDF has no names: its values read as text.
    Name(String),
    /// The items chosen in a list box that allows several (FDF: an array).
    Items(Vec<String>),
}

/// A field's full name ("address.city") and its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldData {
    pub name: String,
    pub value: DataValue,
}

/// The two kinds of form data file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataFormat {
    Fdf,
    Xfdf,
}

impl DataFormat {
    pub fn extension(self) -> &'static str {
        match self {
            DataFormat::Fdf => "fdf",
            DataFormat::Xfdf => "xfdf",
        }
    }
}

/// What importing did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    /// Fields whose value changed.
    pub filled: usize,
    /// Fields the file named that had its value already.
    pub unchanged: usize,
    /// Names in the file that no field of the form has.
    pub unknown: Vec<String>,
    /// Fields that couldn't take the file's value: an item a dropdown or list doesn't
    /// have, several items for a field that takes one, characters Lectrix can't write yet.
    pub refused: Vec<String>,
}

/// A field of the form with a value: its object, name, kind and widgets.
struct Field {
    obj: PdfObject,
    name: String,
    kind: FieldKind,
    widgets: Vec<PdfObject>,
}

/// Every field of the form that has widgets, once, in the order of the form's tree.
fn form_fields(doc: &PdfDocument) -> Result<Vec<Field>> {
    let Some(form) = acro_form(doc)? else {
        return Ok(Vec::new());
    };
    let Some(top) = form.get_dict("Fields")? else {
        return Ok(Vec::new());
    };
    let mut out: Vec<Field> = Vec::new();
    let mut seen: Vec<u32> = Vec::new();
    for root in objects::array_items(&top)? {
        for widget in widgets_of(&root)? {
            let obj = field_of(&widget)?;
            if let Some(n) = object_number(&obj)? {
                if seen.contains(&n) {
                    continue;
                }
                seen.push(n);
            }
            let Some(kind) = kind(&widget)? else {
                continue;
            };
            let widgets = widgets_of(&obj)?;
            out.push(Field {
                name: full_name(&obj)?,
                obj,
                kind,
                widgets,
            });
        }
    }
    Ok(out)
}

/// Every field's value, as Export Data writes them: text, checkbox, radio button, dropdown
/// and list box fields, empty ones too (so that importing the file gives the form back as
/// it was); push buttons and signature fields have none.
pub fn read_values(doc: &PdfDocument) -> Result<Vec<FieldData>> {
    let mut out = Vec::new();
    for field in form_fields(doc)? {
        let value = field.obj.get_dict_inheritable("V")?;
        let text = match &value {
            Some(v) => text_of(v)?,
            None => None,
        };
        let value = match field.kind {
            FieldKind::Text => DataValue::Text(text.unwrap_or_default()),
            FieldKind::Checkbox | FieldKind::Radio => {
                let state = match &value {
                    Some(v) if v.is_name()? => String::from_utf8_lossy(&v.as_name()?).into_owned(),
                    _ => text.unwrap_or_default(),
                };
                DataValue::Name(if state.is_empty() {
                    "Off".to_owned()
                } else {
                    state
                })
            }
            FieldKind::Combo | FieldKind::List => {
                let Some(first) = field.widgets.first() else {
                    continue;
                };
                let options = read_options(first)?;
                let mut chosen = read_selected(first, value.as_ref(), &options)?;
                if chosen.len() > 1 {
                    DataValue::Items(chosen)
                } else {
                    DataValue::Text(chosen.pop().unwrap_or_default())
                }
            }
            FieldKind::Button | FieldKind::Signature => continue,
        };
        out.push(FieldData {
            name: field.name,
            value,
        });
    }
    Ok(out)
}

// ----- writing -----

/// Values nested by the parts of their names, as Acrobat writes them.
#[derive(Default)]
struct Node<'a> {
    part: String,
    value: Option<&'a DataValue>,
    kids: Vec<Node<'a>>,
}

fn tree(values: &[FieldData]) -> Vec<Node<'_>> {
    let mut root = Node::default();
    for item in values {
        let mut node = &mut root;
        for part in item.name.split('.') {
            let at = match node.kids.iter().position(|k| k.part == part) {
                Some(i) => i,
                None => {
                    node.kids.push(Node {
                        part: part.to_owned(),
                        ..Node::default()
                    });
                    node.kids.len() - 1
                }
            };
            node = &mut node.kids[at];
        }
        node.value = Some(&item.value);
    }
    root.kids
}

/// The values as an FDF file, which names `file` (the PDF they are for) as Acrobat does.
pub fn write_fdf(values: &[FieldData], file: Option<&str>) -> Vec<u8> {
    let mut fields = String::new();
    for node in tree(values) {
        fdf_field(&node, &mut fields);
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"%FDF-1.2\n%\xE2\xE3\xCF\xD3\n1 0 obj\n<</FDF<<");
    if let Some(file) = file {
        out.extend_from_slice(format!("/F{}", pdf_string(file)).as_bytes());
    }
    out.extend_from_slice(format!("/Fields[{fields}]>>/Type/Catalog>>\nendobj\n").as_bytes());
    out.extend_from_slice(b"trailer\n<</Root 1 0 R>>\n%%EOF\n");
    out
}

fn fdf_field(node: &Node<'_>, out: &mut String) {
    out.push_str("<<");
    if !node.kids.is_empty() {
        out.push_str("/Kids[");
        for kid in &node.kids {
            fdf_field(kid, out);
        }
        out.push(']');
    }
    out.push_str("/T");
    out.push_str(&pdf_string(&node.part));
    match node.value {
        Some(DataValue::Text(t)) => {
            out.push_str("/V");
            out.push_str(&pdf_string(t));
        }
        Some(DataValue::Name(n)) => {
            out.push_str("/V");
            out.push_str(&pdf_name(n));
        }
        Some(DataValue::Items(items)) => {
            out.push_str("/V[");
            for item in items {
                out.push_str(&pdf_string(item));
            }
            out.push(']');
        }
        None => {}
    }
    out.push_str(">>");
}

/// A PDF text string: printable ASCII as a literal string (line breaks escaped), anything
/// else as UTF-16BE with a byte-order mark.
fn pdf_string(s: &str) -> String {
    if !s
        .chars()
        .all(|c| c == '\r' || c == '\n' || c == '\t' || (' '..='~').contains(&c))
    {
        return objects::utf16be_hex_literal(s);
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('(');
    for c in s.chars() {
        match c {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out.push(')');
    out
}

/// A PDF name: regular characters as they are, the rest (UTF-8 bytes) as `#xx`.
fn pdf_name(s: &str) -> String {
    let mut out = String::from("/");
    for b in s.bytes() {
        if (0x21..=0x7E).contains(&b) && !b"#()<>[]{}/%".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("#{b:02X}"));
        }
    }
    out
}

/// The values as an XFDF file, which names `file` (the PDF they are for) as Acrobat does.
pub fn write_xfdf(values: &[FieldData], file: Option<&str>) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <xfdf xmlns=\"http://ns.adobe.com/xfdf/\" xml:space=\"preserve\">\n",
    );
    if let Some(file) = file {
        out.push_str(&format!("<f href=\"{}\"/>\n", xml_escape(file)));
    }
    out.push_str("<fields>\n");
    for node in tree(values) {
        xfdf_field(&node, &mut out);
    }
    out.push_str("</fields>\n</xfdf>\n");
    out
}

fn xfdf_field(node: &Node<'_>, out: &mut String) {
    out.push_str(&format!("<field name=\"{}\">", xml_escape(&node.part)));
    match node.value {
        Some(DataValue::Text(t) | DataValue::Name(t)) => {
            out.push_str(&format!("<value>{}</value>", xml_escape(t)));
        }
        Some(DataValue::Items(items)) => {
            for item in items {
                out.push_str(&format!("<value>{}</value>", xml_escape(item)));
            }
        }
        None => {}
    }
    if !node.kids.is_empty() {
        out.push('\n');
        for kid in &node.kids {
            xfdf_field(kid, out);
        }
    }
    out.push_str("</field>\n");
}

/// Text for XML: markup characters as entities, a carriage return (a line break as forms
/// keep it) as `&#13;`, so that XML's line-end handling keeps it; characters XML 1.0 can't
/// hold left out.
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#13;"),
            '\n' => out.push_str("&#10;"),
            '\t' => out.push_str("&#9;"),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => out.push(c),
        }
    }
    out
}

// ----- reading -----

/// The values in a form data file, FDF or XFDF, told apart by what it starts with (not by
/// its name). Refused with [`Error::FormData`] if it is neither or holds no values.
pub fn read_file(bytes: &[u8]) -> Result<Vec<FieldData>> {
    let head = &bytes[..bytes.len().min(1024)];
    let values = if head.windows(5).any(|w| w == b"%FDF-") {
        read_fdf(bytes)?
    } else if let Some(text) = xml_text(bytes) {
        read_xfdf(&text)?
    } else {
        return Err(not_form_data());
    };
    if values.is_empty() {
        return Err(Error::FormData(
            "This file has no values for form fields.".into(),
        ));
    }
    Ok(values)
}

fn not_form_data() -> Error {
    Error::FormData("This file isn’t form data (FDF or XFDF), or it is damaged.".into())
}

/// The text of an XML file: UTF-8 (a byte-order mark taken off) or UTF-16 with one;
/// `None` if it doesn't start as XML does.
fn xml_text(bytes: &[u8]) -> Option<String> {
    let text = if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        String::from_utf8_lossy(rest).into_owned()
    } else if let Some(rest) = bytes.strip_prefix(b"\xFF\xFE") {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    } else if let Some(rest) = bytes.strip_prefix(b"\xFE\xFF") {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_be_bytes(*c))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    text.trim_start().starts_with('<').then_some(text)
}

/// The values of an FDF file, read through MuPDF: `/Root /FDF /Fields`, nested by `/Kids`.
pub fn read_fdf(bytes: &[u8]) -> Result<Vec<FieldData>> {
    let doc = PdfDocument::from_copied_bytes(bytes).map_err(|_| not_form_data())?;
    let fields = doc
        .trailer()
        .ok()
        .and_then(|t| t.get_dict("Root").ok().flatten())
        .and_then(|r| r.get_dict("FDF").ok().flatten())
        .and_then(|f| f.get_dict("Fields").ok().flatten())
        .ok_or_else(not_form_data)?;
    let mut out = Vec::new();
    for item in objects::array_items(&fields)? {
        fdf_values(&item, "", 0, &mut out)?;
    }
    Ok(out)
}

fn fdf_values(
    node: &PdfObject,
    prefix: &str,
    depth: usize,
    out: &mut Vec<FieldData>,
) -> Result<()> {
    if depth > MAX_LEVELS || out.len() >= MAX_VALUES || !node.is_dict()? {
        return Ok(());
    }
    let part = match node.get_dict("T")? {
        Some(t) => text_of(&t)?,
        None => None,
    };
    let name = match (prefix.is_empty(), part) {
        (_, None) => prefix.to_owned(),
        (true, Some(p)) => p,
        (false, Some(p)) => format!("{prefix}.{p}"),
    };
    if !name.is_empty()
        && let Some(v) = node.get_dict("V")?
    {
        let value = if v.is_name()? {
            Some(DataValue::Name(
                String::from_utf8_lossy(&v.as_name()?).into_owned(),
            ))
        } else if v.is_array()? {
            let mut items = Vec::new();
            for item in objects::array_items(&v)? {
                if let Some(t) = text_of(&item)? {
                    items.push(t);
                }
            }
            Some(DataValue::Items(items))
        } else {
            text_of(&v)?.map(DataValue::Text)
        };
        if let Some(value) = value {
            out.push(FieldData {
                name: name.clone(),
                value,
            });
        }
    }
    if let Some(kids) = node.get_dict("Kids")? {
        for kid in objects::array_items(&kids)? {
            fdf_values(&kid, &name, depth + 1, out)?;
        }
    }
    Ok(())
}

/// The values of an XFDF file: each `<field>`'s `<value>` elements (one is text, several
/// are a list's items), its name joined to the names of the fields it is in.
pub fn read_xfdf(text: &str) -> Result<Vec<FieldData>> {
    let mut reader = Reader::from_str(text);
    // Open fields: the full name and the values found so far.
    let mut open: Vec<(String, Vec<String>)> = Vec::new();
    // The text of a `<value>` being read.
    let mut value: Option<String> = None;
    let mut out = Vec::new();
    let mut root_seen = false;
    loop {
        let event = reader.read_event().map_err(|_| not_form_data())?;
        match event {
            Event::Start(e) => match e.local_name().as_ref() {
                "xfdf" => root_seen = true,
                "field" if open.len() < MAX_LEVELS => {
                    let name = field_name(&e, open.last().map(|o| o.0.as_str()))?;
                    open.push((name, Vec::new()));
                }
                "field" => return Err(not_form_data()),
                "value" if !open.is_empty() => value = Some(String::new()),
                _ => {}
            },
            Event::Empty(e) => match e.local_name().as_ref() {
                "xfdf" => root_seen = true,
                "value" => {
                    if let Some(field) = open.last_mut() {
                        field.1.push(String::new());
                    }
                }
                _ => {}
            },
            Event::Text(t) => {
                if let Some(v) = value.as_mut() {
                    v.push_str(&t.xml_content(XmlVersion::Implicit1_0));
                }
            }
            Event::CData(c) => {
                if let Some(v) = value.as_mut() {
                    v.push_str(&c);
                }
            }
            Event::GeneralRef(r) => {
                if let Some(v) = value.as_mut() {
                    if let Ok(Some(ch)) = r.resolve_char_ref() {
                        v.push(ch);
                    } else if let Some(s) = quick_xml::escape::resolve_predefined_entity(&r) {
                        v.push_str(s);
                    }
                }
            }
            Event::End(e) => match e.local_name().as_ref() {
                "value" => {
                    if let (Some(v), Some(field)) = (value.take(), open.last_mut()) {
                        field.1.push(v);
                    }
                }
                "field" => {
                    if let Some((name, mut values)) = open.pop()
                        && !values.is_empty()
                        && out.len() < MAX_VALUES
                    {
                        let value = if values.len() == 1 {
                            DataValue::Text(values.pop().unwrap_or_default())
                        } else {
                            DataValue::Items(values)
                        };
                        out.push(FieldData { name, value });
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    if !root_seen {
        return Err(not_form_data());
    }
    Ok(out)
}

/// A `<field>`'s full name: its `name` attribute after the name of the field it is in.
fn field_name(e: &quick_xml::events::BytesStart<'_>, parent: Option<&str>) -> Result<String> {
    let mut own: Option<String> = None;
    for attr in e.attributes() {
        let attr = attr.map_err(|_| not_form_data())?;
        if attr.key.local_name().as_ref() == "name" {
            let v: Cow<'_, str> = attr
                .normalized_value(XmlVersion::Implicit1_0)
                .map_err(|_| not_form_data())?;
            own = Some(v.into_owned());
        }
    }
    Ok(match (parent, own) {
        (Some(p), Some(o)) if !p.is_empty() => format!("{p}.{o}"),
        (_, Some(o)) => o,
        (Some(p), None) => p.to_owned(),
        (None, None) => String::new(),
    })
}

// ----- importing -----

/// Fills the form's fields in with `values` by name, as one change the caller wraps in a
/// journal step. Read-only fields are filled too (Acrobat's import does); push buttons and
/// signature fields have no value and are passed over. Scripts don't check the values; the
/// form's calculations run once after, when scripts are on.
pub fn import(doc: &mut PdfDocument, values: &[FieldData]) -> Result<ImportReport> {
    let fields = form_fields(doc)?;
    let before = script::snapshot(doc)?;
    let mut report = ImportReport::default();
    for item in values {
        let Some(field) = fields.iter().find(|f| f.name == item.name) else {
            if !report.unknown.contains(&item.name) {
                report.unknown.push(item.name.clone());
            }
            continue;
        };
        if matches!(field.kind, FieldKind::Button | FieldKind::Signature) {
            continue;
        }
        match import_one(doc, field, &item.value) {
            Ok(true) => report.filled += 1,
            Ok(false) => report.unchanged += 1,
            Err(Error::UnwritableText(_) | Error::InvalidArgument(_)) => {
                if !report.refused.contains(&item.name) {
                    report.refused.push(item.name.clone());
                }
            }
            Err(e) => return Err(e),
        }
    }
    if report.filled > 0 && script::scripts_on(doc) {
        script::calculate_and_redraw(doc, &before)?;
    }
    Ok(report)
}

/// What a field holds now, to tell whether importing changed it.
fn state_of(field: &Field) -> Result<Vec<Option<String>>> {
    let mut out = vec![
        field.obj.get_dict("V")?.map(|v| v.to_string()),
        field.obj.get_dict("I")?.map(|v| v.to_string()),
    ];
    for w in &field.widgets {
        out.push(name_of(w, "AS")?.map(|n| String::from_utf8_lossy(&n).into_owned()));
    }
    Ok(out)
}

/// Writes one value into `field`. Returns whether the field changed; a value it can't take
/// is refused with the field as it was.
fn import_one(doc: &mut PdfDocument, field: &Field, value: &DataValue) -> Result<bool> {
    let Some(first) = field.widgets.first() else {
        return Ok(false);
    };
    let before = state_of(field)?;
    let one = |value: &DataValue| -> Option<String> {
        match value {
            DataValue::Text(t) | DataValue::Name(t) => Some(t.clone()),
            DataValue::Items(items) if items.len() <= 1 => {
                Some(items.first().cloned().unwrap_or_default())
            }
            DataValue::Items(_) => None,
        }
    };
    let refused = || Error::InvalidArgument("the field can't take the value".into());
    match field.kind {
        FieldKind::Checkbox | FieldKind::Radio => {
            let wanted = one(value).ok_or_else(refused)?;
            let state = button_state(doc, field, &wanted)?.ok_or_else(refused)?;
            let mut obj = field.obj.clone();
            super::fill::set_button_state(&mut obj, state.as_bytes(), true)?;
        }
        FieldKind::Text => {
            let text = one(value).ok_or_else(refused)?;
            write_restoring(doc, field, first, &FieldValue::Text(text))?;
        }
        FieldKind::Combo | FieldKind::List => {
            let options = read_options(first)?;
            let editable =
                field.kind == FieldKind::Combo && super::flags(first)? & super::ff::EDIT != 0;
            let items: Vec<String> = match value {
                DataValue::Text(t) | DataValue::Name(t) if t.is_empty() => Vec::new(),
                DataValue::Text(t) | DataValue::Name(t) => vec![t.clone()],
                DataValue::Items(items) => items.clone(),
            };
            // An item is named by its value, or else by the text it shows.
            let mut chosen = Vec::new();
            let mut other = None;
            for item in &items {
                match options
                    .iter()
                    .find(|o| &o.value == item)
                    .or_else(|| options.iter().find(|o| &o.label == item))
                {
                    Some(o) => chosen.push(o.value.clone()),
                    None => other = Some(item.clone()),
                }
            }
            let fill = match other {
                Some(text) if editable && items.len() == 1 => FieldValue::Text(text),
                Some(_) => return Err(refused()),
                None => FieldValue::Choice(chosen),
            };
            write_restoring(doc, field, first, &fill)?;
        }
        FieldKind::Button | FieldKind::Signature => return Ok(false),
    }
    Ok(state_of(field)? != before)
}

/// Writes `value` as filling in does (read-only or not), and puts the field's value back
/// if its appearance can't be drawn, so a refused value leaves the field as it was.
fn write_restoring(
    doc: &mut PdfDocument,
    field: &Field,
    widget: &PdfObject,
    value: &FieldValue,
) -> Result<()> {
    let v = field
        .obj
        .get_dict("V")?
        .map(|v| v.try_clone())
        .transpose()?;
    let i = field
        .obj
        .get_dict("I")?
        .map(|v| v.try_clone())
        .transpose()?;
    let result = super::fill::write_widget(doc, widget, value);
    if let Err(e) = result {
        let mut obj = field.obj.clone();
        match v {
            Some(v) => obj.dict_put("V", v)?,
            None if obj.get_dict("V")?.is_some() => obj.dict_delete("V")?,
            None => {}
        }
        match i {
            Some(i) => obj.dict_put("I", i)?,
            None if obj.get_dict("I")?.is_some() => obj.dict_delete("I")?,
            None => {}
        }
        return Err(e);
    }
    Ok(())
}

/// The appearance state a checkbox or radio button field is set to for `wanted`: `Off`
/// (or empty) turns it off; else a state one of its widgets has, or the state of the
/// widget whose export value (`/Opt`) it is. Widgets without appearances get Lectrix's
/// first, as when they are clicked. `None` if no widget has it.
fn button_state(doc: &mut PdfDocument, field: &Field, wanted: &str) -> Result<Option<String>> {
    if wanted.is_empty() || wanted == "Off" {
        return Ok(Some("Off".to_owned()));
    }
    super::fill::draw_missing_buttons(doc, &field.obj, field.kind)?;
    for w in &field.widgets {
        if has_state(w, wanted.as_bytes())? {
            return Ok(Some(wanted.to_owned()));
        }
    }
    // `/Opt` gives each widget's export value, in the order of the widgets.
    if let Some(opt) = field.obj.get_dict_inheritable("Opt")? {
        for (i, item) in objects::array_items(&opt)?.iter().enumerate() {
            if text_of(item)?.as_deref() == Some(wanted)
                && let Some(w) = field.widgets.get(i)
                && let Some(state) = super::on_states(w)?.into_iter().next()
            {
                return Ok(Some(String::from_utf8_lossy(&state).into_owned()));
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(name: &str, value: DataValue) -> FieldData {
        FieldData {
            name: name.into(),
            value,
        }
    }

    #[test]
    fn fdf_round_trips_names_hierarchy_and_text() {
        let values = vec![
            data("name", DataValue::Text("Anna (Ann) \\ Smith".into())),
            data("address.city", DataValue::Text("Zürich".into())),
            data("address.zip", DataValue::Text("8001".into())),
            data("agree", DataValue::Name("Yes".into())),
            data(
                "colors",
                DataValue::Items(vec!["Red".into(), "Blue".into()]),
            ),
            data("notes", DataValue::Text("one\rtwo".into())),
            data("odd name", DataValue::Name("On #1".into())),
        ];
        let bytes = write_fdf(&values, Some("form.pdf"));
        assert!(bytes.starts_with(b"%FDF-1.2"));
        assert_eq!(read_file(&bytes).unwrap(), values);
    }

    #[test]
    fn xfdf_round_trips_names_hierarchy_and_text() {
        let values = vec![
            data("name", DataValue::Text("<Anna> & \"Ann\"".into())),
            data("address.city", DataValue::Text("Москва".into())),
            data(
                "colors",
                DataValue::Items(vec!["Red".into(), "Blue".into()]),
            ),
            data("notes", DataValue::Text("one\rtwo\nthree".into())),
            data("empty", DataValue::Text(String::new())),
        ];
        let text = write_xfdf(&values, Some("form & co.pdf"));
        assert!(text.contains("<field name=\"address\">"));
        assert_eq!(read_file(text.as_bytes()).unwrap(), values);
    }

    #[test]
    fn xfdf_reads_buttons_as_text_and_flat_full_names() {
        let text = r#"<?xml version="1.0" encoding="UTF-8"?>
<xfdf xmlns="http://ns.adobe.com/xfdf/" xml:space="preserve"><fields>
<field name="a.b"><value>Yes</value></field>
<field name="c"><value/></field>
<field name="d"><![CDATA[ignored]]><value><![CDATA[x<y]]></value></field>
<field name="group"></field>
</fields></xfdf>"#;
        assert_eq!(
            read_file(text.as_bytes()).unwrap(),
            vec![
                data("a.b", DataValue::Text("Yes".into())),
                data("c", DataValue::Text(String::new())),
                data("d", DataValue::Text("x<y".into())),
            ]
        );
    }

    #[test]
    fn refuses_what_is_not_form_data() {
        assert!(matches!(read_file(b"hello"), Err(Error::FormData(_))));
        assert!(matches!(
            read_file(b"<html><body/></html>"),
            Err(Error::FormData(_))
        ));
        assert!(matches!(
            read_file(b"<xfdf><fields></fields></xfdf>"),
            Err(Error::FormData(_))
        ));
        assert!(matches!(
            read_file(b"%FDF-1.2\ngarbage"),
            Err(Error::FormData(_))
        ));
    }

    #[test]
    fn writes_names_and_strings_as_pdf_syntax() {
        assert_eq!(pdf_name("On #1"), "/On#20#231");
        assert_eq!(pdf_string("a(b)"), "(a\\(b\\))");
        assert_eq!(pdf_string("é"), "<FEFF00E9>");
    }
}
