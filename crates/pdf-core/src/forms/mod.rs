//! Form fields (AcroForm, section 6.15): read for the viewer, filled in and cleared, with
//! their scripts (`script.rs`, ADR 0039); their values written out and read in as form
//! data (`data.rs`).
//!
//! A field's value lives on the field (`/V`); what readers show is each widget's
//! appearance. Filling writes the value, and for text and choice fields Lectrix draws the
//! appearances itself (`appearance.rs`, ADR 0038); checkboxes and radio buttons switch the
//! appearance state (`/AS`) of the appearances they have. Nothing else of a field changes
//! (AGENTS.md section 5.5).
//!
//! Reading is lenient (section 5.2): a widget whose field type can't be told is left out.

pub mod appearance;
pub mod create;
pub mod data;
pub mod design;
pub mod edit;
pub mod fill;
pub mod find;
pub mod format;
pub mod read;
pub mod script;
pub(crate) mod tree;
pub mod xfa;

use mupdf::pdf::PdfObject;

use crate::annot::Rgb;
use crate::error::Result;

pub use fill::{press_button, reset_form, set_field_value};
pub use read::page_fields;

/// Field flags (`/Ff`, PDF 32000-1 tables 221, 226, 228, 230).
pub(crate) mod ff {
    pub const READ_ONLY: i32 = 1;
    pub const REQUIRED: i32 = 1 << 1;
    pub const MULTILINE: i32 = 1 << 12;
    pub const PASSWORD: i32 = 1 << 13;
    pub const NO_TOGGLE_TO_OFF: i32 = 1 << 14;
    pub const RADIO: i32 = 1 << 15;
    pub const PUSH_BUTTON: i32 = 1 << 16;
    pub const COMBO: i32 = 1 << 17;
    pub const EDIT: i32 = 1 << 18;
    pub const SORT: i32 = 1 << 19;
    pub const FILE_SELECT: i32 = 1 << 20;
    pub const MULTI_SELECT: i32 = 1 << 21;
    pub const DO_NOT_SPELL_CHECK: i32 = 1 << 22;
    pub const DO_NOT_SCROLL: i32 = 1 << 23;
    pub const COMB: i32 = 1 << 24;
    pub const COMMIT_ON_SEL_CHANGE: i32 = 1 << 26;
}

/// Most levels followed up `/Parent` or down `/Kids` (a guard against looping files).
pub(crate) const MAX_DEPTH: usize = 32;

/// What kind of field a widget belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Checkbox,
    Radio,
    /// A dropdown (combo box), editable or not.
    Combo,
    List,
    /// A push button: it has no value; its action is followed as a link's (`links.rs`).
    Button,
    Signature,
}

/// How a text field's text is aligned (`/Q`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// An item of a choice field: the value written when it is chosen, and the text shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChoiceOption {
    pub value: String,
    pub label: String,
}

/// One widget of a field on a page, as the viewer needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct FormField {
    /// The widget's object number: fields with several widgets show once per widget.
    pub id: u32,
    /// The field's full name ("address.city").
    pub name: String,
    pub kind: FieldKind,
    /// `[x0, y0, x1, y1]` in view space at zoom 1, as links and text are.
    pub rect: [f32; 4],
    /// How far the field's text is turned from the page as shown, clockwise (0, 90, 180
    /// or 270): its `/MK /R` against the page's rotation.
    pub turn: i32,
    /// `/TU`: what the field is for, in the form's words.
    pub tooltip: Option<String>,
    pub read_only: bool,
    pub required: bool,
    /// A text field's value (line breaks as `\n`), or an editable dropdown's.
    pub text: String,
    /// A checkbox or radio button that is on.
    pub checked: bool,
    /// A signature field that holds a signature.
    pub signed: bool,
    /// A radio button that is on can be turned off by clicking it (no NoToggleToOff).
    pub can_uncheck: bool,
    /// A choice field's items, in their order.
    pub options: Vec<ChoiceOption>,
    /// The values of a choice field's chosen items.
    pub selected: Vec<String>,
    pub multiline: bool,
    pub password: bool,
    /// Comb: `max_len` cells, one character each.
    pub comb: bool,
    /// More text than fits may be typed (no DoNotScroll).
    pub scrolls: bool,
    /// A dropdown whose value can be typed.
    pub editable: bool,
    pub multi_select: bool,
    pub max_len: Option<u32>,
    /// A list box's first item shown (`/TI`), as its appearance draws it.
    pub top_index: u32,
    pub align: TextAlign,
    /// The text's size in points; 0 sizes it to fit.
    pub font_size: f32,
    pub color: Option<Rgb>,
    pub background: Option<Rgb>,
    /// What a text field accepts as it is typed in (its keystroke script, ADR 0039).
    pub keys: script::KeyFilter,
    /// A date field's format (`AFDate_FormatEx`), for the date picker.
    pub date_format: Option<String>,
}

/// A value to fill a field with.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    /// A text field's text, or the text typed in an editable dropdown.
    Text(String),
    /// A checkbox or radio button turned on or off (the widget's own on-state).
    Checked(bool),
    /// The values of the items chosen in a dropdown or list.
    Choice(Vec<String>),
}

/// Whether the document has an AcroForm with fields.
pub fn has_fields(doc: &mupdf::pdf::PdfDocument) -> Result<bool> {
    let Some(form) = acro_form(doc)? else {
        return Ok(false);
    };
    Ok(match form.get_dict("Fields")? {
        Some(f) if f.is_array()? => !crate::objects::array_items(&f)?.is_empty(),
        _ => false,
    })
}

/// A name value of a dictionary key.
pub(crate) fn name_of(obj: &PdfObject, key: &str) -> Result<Option<Vec<u8>>> {
    Ok(match obj.get_dict(key)? {
        Some(v) if v.is_name()? => Some(v.as_name()?),
        _ => None,
    })
}

/// An integer value, inherited from the field's ancestors where the format allows.
pub(crate) fn inherited_int(obj: &PdfObject, key: &str) -> Result<Option<i32>> {
    Ok(match obj.get_dict_inheritable(key)? {
        Some(v) if v.is_number()? => Some(v.as_int()?),
        _ => None,
    })
}

/// A text string value of a dictionary key (a stream's text is read too: `/V` may be one).
pub(crate) fn text_of(obj: &PdfObject) -> Result<Option<String>> {
    if obj.is_string()? {
        return Ok(Some(obj.as_string_lossy()?));
    }
    if obj.is_stream()? {
        return Ok(Some(
            String::from_utf8_lossy(&obj.read_stream()?).into_owned(),
        ));
    }
    Ok(None)
}

/// The field flags of a widget's field (`/Ff`, inherited).
pub(crate) fn flags(widget: &PdfObject) -> Result<i32> {
    Ok(inherited_int(widget, "Ff")?.unwrap_or(0))
}

/// The kind of field a widget belongs to, from its (inherited) `/FT` and flags.
pub(crate) fn kind(widget: &PdfObject) -> Result<Option<FieldKind>> {
    let ft = match widget.get_dict_inheritable("FT")? {
        Some(v) if v.is_name()? => v.as_name()?,
        _ => return Ok(None),
    };
    let f = flags(widget)?;
    Ok(Some(match ft.as_slice() {
        b"Tx" => FieldKind::Text,
        b"Btn" if f & ff::PUSH_BUTTON != 0 => FieldKind::Button,
        b"Btn" if f & ff::RADIO != 0 => FieldKind::Radio,
        b"Btn" => FieldKind::Checkbox,
        b"Ch" if f & ff::COMBO != 0 => FieldKind::Combo,
        b"Ch" => FieldKind::List,
        b"Sig" => FieldKind::Signature,
        _ => return Ok(None),
    }))
}

/// The field a widget belongs to: the nearest of the widget and its ancestors with a name
/// (`/T`), as MuPDF and Acrobat take it; the widget itself if none has one. Its `/V` is the
/// value of every widget under it.
pub(crate) fn field_of(widget: &PdfObject) -> Result<PdfObject> {
    let mut node = widget.clone();
    for _ in 0..MAX_DEPTH {
        if node.get_dict("T")?.is_some() {
            return Ok(node);
        }
        match node.get_dict("Parent")? {
            Some(p) if p.is_dict()? => node = p,
            _ => break,
        }
    }
    Ok(widget.clone())
}

/// The field's full name: the names of it and its ancestors, joined with dots.
pub(crate) fn full_name(obj: &PdfObject) -> Result<String> {
    let mut parts = Vec::new();
    let mut node = Some(obj.clone());
    for _ in 0..MAX_DEPTH {
        let Some(n) = node else { break };
        if let Some(t) = n.get_dict("T")?
            && let Some(t) = text_of(&t)?
        {
            parts.push(t);
        }
        node = match n.get_dict("Parent")? {
            Some(p) if p.is_dict()? => Some(p),
            _ => None,
        };
    }
    parts.reverse();
    Ok(parts.join("."))
}

/// The widgets of a field: the leaves under it, or the field itself if it has no kids.
pub(crate) fn widgets_of(field: &PdfObject) -> Result<Vec<PdfObject>> {
    let mut out = Vec::new();
    collect_widgets(field, 0, &mut out)?;
    Ok(out)
}

fn collect_widgets(node: &PdfObject, depth: usize, out: &mut Vec<PdfObject>) -> Result<()> {
    if depth > MAX_DEPTH || !node.is_dict()? {
        return Ok(());
    }
    let kids = match node.get_dict("Kids")? {
        Some(k) if k.is_array()? && k.len()? > 0 => Some(k),
        _ => None,
    };
    match kids {
        None => {
            let number = object_number(node)?;
            let seen = match number {
                Some(n) => out
                    .iter()
                    .any(|w| object_number(w).ok().flatten() == Some(n)),
                None => false,
            };
            if !seen {
                out.push(node.clone());
            }
        }
        Some(kids) => {
            for kid in crate::objects::array_items(&kids)? {
                collect_widgets(&kid, depth + 1, out)?;
            }
        }
    }
    Ok(())
}

/// The form dictionary (`/AcroForm`), if the document has one.
pub(crate) fn acro_form(doc: &mupdf::pdf::PdfDocument) -> Result<Option<PdfObject>> {
    Ok(match doc.catalog()?.get_dict("AcroForm")? {
        Some(f) if f.is_dict()? => Some(f),
        _ => None,
    })
}

/// A widget's default appearance (`/DA`, inherited, else the form's), parsed.
pub(crate) fn default_appearance(
    widget: &PdfObject,
    form: Option<&PdfObject>,
) -> Result<crate::annot::read::DefaultAppearance> {
    let mut da = match widget.get_dict_inheritable("DA")? {
        Some(v) => text_of(&v)?,
        None => None,
    };
    if da.is_none()
        && let Some(form) = form
        && let Some(v) = form.get_dict("DA")?
    {
        da = text_of(&v)?;
    }
    Ok(crate::annot::read::parse_da(&da.unwrap_or_default()))
}

/// A widget's quadding (`/Q`, inherited, else the form's).
pub(crate) fn alignment(widget: &PdfObject, form: Option<&PdfObject>) -> Result<TextAlign> {
    let q = match inherited_int(widget, "Q")? {
        Some(q) => Some(q),
        None => match form {
            Some(f) => match f.get_dict("Q")? {
                Some(v) if v.is_number()? => Some(v.as_int()?),
                _ => None,
            },
            None => None,
        },
    };
    Ok(match q {
        Some(1) => TextAlign::Center,
        Some(2) => TextAlign::Right,
        _ => TextAlign::Left,
    })
}

/// A colour array (`/MK /BG`, `/MK /BC`): grey, RGB or CMYK; `None` if empty or missing.
pub(crate) fn mk_color(widget: &PdfObject, key: &str) -> Result<Option<Rgb>> {
    let Some(mk) = widget.get_dict("MK")? else {
        return Ok(None);
    };
    Ok(match mk.get_dict(key)? {
        Some(c) => crate::objects::numbers(&c)?.and_then(|v| Rgb::from_components(&v)),
        None => None,
    })
}

/// The object number of an indirect object (`None` for a direct one).
pub(crate) fn object_number(obj: &PdfObject) -> Result<Option<u32>> {
    Ok(if obj.is_indirect()? {
        u32::try_from(obj.as_indirect()?).ok()
    } else {
        None
    })
}

/// The names of a button widget's appearance states other than `/Off` in its normal
/// appearance (`/AP /N`), or its down appearance if the normal one has none.
pub(crate) fn on_states(widget: &PdfObject) -> Result<Vec<Vec<u8>>> {
    let Some(ap) = widget.get_dict("AP")? else {
        return Ok(Vec::new());
    };
    for key in ["N", "D"] {
        let Some(states) = ap.get_dict(key)? else {
            continue;
        };
        if !states.is_dict()? || states.is_stream()? {
            continue;
        }
        let names: Vec<Vec<u8>> = crate::objects::dict_entries(&states)?
            .into_iter()
            .filter_map(|(k, _)| k.as_name().ok())
            .filter(|n| n != b"Off")
            .collect();
        if !names.is_empty() {
            return Ok(names);
        }
    }
    Ok(Vec::new())
}

/// Whether a button widget's normal appearance has state `name`.
pub(crate) fn has_state(widget: &PdfObject, name: &[u8]) -> Result<bool> {
    let Some(states) = widget
        .get_dict("AP")?
        .and_then(|ap| ap.get_dict("N").ok().flatten())
    else {
        return Ok(false);
    };
    if !states.is_dict()? || states.is_stream()? {
        return Ok(false);
    }
    Ok(crate::objects::dict_entries(&states)?
        .iter()
        .any(|(k, _)| k.as_name().ok().as_deref() == Some(name)))
}
