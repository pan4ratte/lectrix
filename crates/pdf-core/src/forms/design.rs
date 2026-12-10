//! A form as Prepare form shows it (section 6.15, ADR 0040): every widget of every field,
//! push buttons, signatures and hidden ones included, with the properties its panel edits.
//! Changing them is `edit.rs`; making them `create.rs`.

use mupdf::pdf::{PdfDocument, PdfObject};

use super::format::{self, FieldCalculation, FieldFormat, FieldValidation};
use super::read::read_options;
use super::{
    ChoiceOption, FieldKind, TextAlign, acro_form, alignment, default_appearance, ff, field_of,
    flags, full_name, kind, mk_color, name_of, object_number, on_states, text_of,
};
use crate::annot::Rgb;
use crate::error::{Error, Result};
use crate::geometry::{PageGeometry, normalize_rotation, read_page_boxes};
use crate::objects;

/// Annotation flags (`/F`) a field's visibility is made of.
pub(crate) mod af {
    pub const HIDDEN: i32 = 1 << 1;
    pub const PRINT: i32 = 1 << 2;
    pub const NO_VIEW: i32 = 1 << 5;
}

/// Most widgets read from one form (a guard against runaway files).
const MAX_WIDGETS: usize = 20_000;

/// Whether a field shows on screen and in print (Acrobat's four choices).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    #[default]
    Visible,
    Hidden,
    /// On screen, not printed.
    NoPrint,
    /// Printed, not on screen.
    HiddenPrintable,
}

impl Visibility {
    pub(crate) fn of(f: i32) -> Visibility {
        if f & af::HIDDEN != 0 {
            Visibility::Hidden
        } else if f & af::NO_VIEW != 0 {
            if f & af::PRINT != 0 {
                Visibility::HiddenPrintable
            } else {
                Visibility::Hidden
            }
        } else if f & af::PRINT != 0 {
            Visibility::Visible
        } else {
            Visibility::NoPrint
        }
    }

    /// `f` with this visibility's bits, the others kept.
    pub(crate) fn apply(self, f: i32) -> i32 {
        let rest = f & !(af::HIDDEN | af::PRINT | af::NO_VIEW);
        rest | match self {
            Visibility::Visible => af::PRINT,
            Visibility::Hidden => af::HIDDEN,
            Visibility::NoPrint => 0,
            Visibility::HiddenPrintable => af::PRINT | af::NO_VIEW,
        }
    }
}

/// A border's style (`/BS /S`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BorderStyle {
    #[default]
    Solid,
    Dashed,
    Beveled,
    Inset,
    Underline,
}

impl BorderStyle {
    pub(crate) fn of(name: &[u8]) -> BorderStyle {
        match name {
            b"D" => BorderStyle::Dashed,
            b"B" => BorderStyle::Beveled,
            b"I" => BorderStyle::Inset,
            b"U" => BorderStyle::Underline,
            _ => BorderStyle::Solid,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            BorderStyle::Solid => "S",
            BorderStyle::Dashed => "D",
            BorderStyle::Beveled => "B",
            BorderStyle::Inset => "I",
            BorderStyle::Underline => "U",
        }
    }
}

/// The mark of a checkbox or radio button (`/MK /CA`, a ZapfDingbats character).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CheckStyle {
    #[default]
    Check,
    Circle,
    Cross,
    Diamond,
    Square,
    Star,
}

impl CheckStyle {
    pub(crate) fn of(c: u8) -> CheckStyle {
        match c {
            b'l' => CheckStyle::Circle,
            b'8' => CheckStyle::Cross,
            b'u' => CheckStyle::Diamond,
            b'n' => CheckStyle::Square,
            b'H' => CheckStyle::Star,
            _ => CheckStyle::Check,
        }
    }

    pub(crate) fn char(self) -> &'static str {
        match self {
            CheckStyle::Check => "4",
            CheckStyle::Circle => "l",
            CheckStyle::Cross => "8",
            CheckStyle::Diamond => "u",
            CheckStyle::Square => "n",
            CheckStyle::Star => "H",
        }
    }
}

/// How a push button looks while pressed (`/H`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonHighlight {
    None,
    #[default]
    Invert,
    Outline,
    Push,
}

impl ButtonHighlight {
    pub(crate) fn of(name: &[u8]) -> ButtonHighlight {
        match name {
            b"N" => ButtonHighlight::None,
            b"O" => ButtonHighlight::Outline,
            b"P" => ButtonHighlight::Push,
            _ => ButtonHighlight::Invert,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            ButtonHighlight::None => "N",
            ButtonHighlight::Invert => "I",
            ButtonHighlight::Outline => "O",
            ButtonHighlight::Push => "P",
        }
    }
}

/// What a field does when it is clicked (its `/A`, the mouse-up action).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum FieldAction {
    #[default]
    None,
    /// Go to a page (0-based), its top at the top of the window.
    GoToPage(usize),
    /// Open a web page.
    OpenLink(String),
    /// Clear the fields named (with those under them), or every field.
    ResetForm(Vec<String>),
    /// Show or hide the fields named.
    ShowHide { fields: Vec<String>, hide: bool },
    /// Run JavaScript.
    JavaScript(String),
    /// Something Prepare form doesn't edit (sending the form, several actions in a row, a
    /// named destination…), kept as it is: what it is, in words.
    Other(String),
}

/// What Prepare form shows and edits of a field and its widget.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FieldProps {
    // ----- General -----
    pub tooltip: String,
    pub visibility: Visibility,
    pub read_only: bool,
    pub required: bool,
    /// The widget's turn (`/MK /R`): 0, 90, 180 or 270.
    pub orientation: i32,
    // ----- Appearance -----
    pub border_color: Option<Rgb>,
    pub border_width: f32,
    pub border_style: BorderStyle,
    pub fill_color: Option<Rgb>,
    /// The font's resource name in the form's `/DR` ("Helv").
    pub font: String,
    /// 0 sizes the text to fit.
    pub font_size: f32,
    pub text_color: Rgb,
    // ----- Options -----
    pub align: TextAlign,
    /// A text field's default value (`/DV`).
    pub default_text: String,
    pub multiline: bool,
    pub scrolls: bool,
    pub password: bool,
    pub comb: bool,
    pub spell_check: bool,
    pub max_len: Option<u32>,
    pub check_style: CheckStyle,
    /// A checkbox's or radio button's on state, its value when on.
    pub export_value: String,
    pub checked_by_default: bool,
    pub options: Vec<ChoiceOption>,
    pub sort: bool,
    pub editable: bool,
    pub multi_select: bool,
    pub commit_on_change: bool,
    /// The items a choice field starts with (`/DV`).
    pub default_choice: Vec<String>,
    /// A push button's caption (`/MK /CA`).
    pub caption: String,
    pub highlight: ButtonHighlight,
    // ----- Format, Validate, Calculate (text fields and dropdowns) -----
    pub format: FieldFormat,
    pub validation: FieldValidation,
    pub calculation: FieldCalculation,
    // ----- Actions -----
    pub action: FieldAction,
}

/// One widget of a field, as Prepare form shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignWidget {
    pub page: usize,
    /// The widget's object number.
    pub id: u32,
    /// The field's object number: widgets of one field share it (and its value).
    pub field: u32,
    /// The field's full name ("address.city").
    pub name: String,
    pub kind: FieldKind,
    /// `[x0, y0, x1, y1]` in view space at zoom 1.
    pub rect: [f32; 4],
    /// How many widgets the field has.
    pub widgets: usize,
    /// A signature field that holds a signature.
    pub signed: bool,
    pub props: FieldProps,
}

/// How Tab goes through a page's fields (`/Tabs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabOrder {
    /// Row by row (`/R`).
    Rows,
    /// Column by column (`/C`).
    Columns,
    /// The document's structure (`/S`).
    Structure,
    /// The order of the page's annotations (no `/Tabs`), set by hand.
    #[default]
    Manual,
}

impl TabOrder {
    pub(crate) fn of(page: &PdfObject) -> Result<TabOrder> {
        Ok(match name_of(page, "Tabs")?.as_deref() {
            Some(b"R") => TabOrder::Rows,
            Some(b"C") => TabOrder::Columns,
            Some(b"S") => TabOrder::Structure,
            _ => TabOrder::Manual,
        })
    }
}

/// A font a field can be given: a resource of the form's `/DR`, or a standard font that
/// is added there when chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormFont {
    /// The resource name ("Helv").
    pub resource: String,
    /// The font's name ("Helvetica-Bold").
    pub name: String,
}

/// The standard fonts a field can always be given, by the resource names Acrobat uses.
pub const STANDARD_FONTS: [(&str, &str); 6] = [
    ("Helv", "Helvetica"),
    ("HeBo", "Helvetica-Bold"),
    ("TiRo", "Times-Roman"),
    ("TiBo", "Times-Bold"),
    ("Cour", "Courier"),
    ("CoBo", "Courier-Bold"),
];

/// Everything Prepare form shows of a document's form.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormDesign {
    /// Every widget, page by page, each page's in the order Tab goes through them.
    pub widgets: Vec<DesignWidget>,
    /// The tab order of each page that has widgets.
    pub tab_orders: Vec<(usize, TabOrder)>,
    /// The fonts fields can be given: the standard ones, then the form's own.
    pub fonts: Vec<FormFont>,
    /// The form's calculation order (`/AcroForm /CO`): fields by object number.
    pub calculation_order: Vec<u32>,
}

/// The form as Prepare form shows it.
pub fn form_design(doc: &PdfDocument) -> Result<FormDesign> {
    let form = acro_form(doc)?;
    let mut out = FormDesign {
        fonts: form_fonts(form.as_ref())?,
        calculation_order: format::calculation_order(doc)?,
        ..FormDesign::default()
    };
    let mut widget_counts: std::collections::HashMap<u32, usize> = Default::default();
    for page in 0..usize::try_from(doc.page_count()?).unwrap_or(0) {
        let page_obj = doc.find_page(page as i32)?;
        let Some(annots) = page_obj.get_dict("Annots")? else {
            continue;
        };
        let geometry = PageGeometry::new(&read_page_boxes(&page_obj)?);
        let mut on_page = Vec::new();
        for item in objects::array_items(&annots)? {
            if out.widgets.len() + on_page.len() >= MAX_WIDGETS {
                break;
            }
            if let Some(w) = read_widget(doc, &item, page, &geometry, form.as_ref())? {
                on_page.push(w);
            }
        }
        if on_page.is_empty() {
            continue;
        }
        let order = TabOrder::of(&page_obj)?;
        match order {
            TabOrder::Rows => on_page.sort_by(|a, b| row_key(a).total_cmp(&row_key(b))),
            TabOrder::Columns => on_page.sort_by(|a, b| column_key(a).total_cmp(&column_key(b))),
            _ => {}
        }
        for w in &on_page {
            *widget_counts.entry(w.field).or_default() += 1;
        }
        out.tab_orders.push((page, order));
        out.widgets.extend(on_page);
    }
    for w in &mut out.widgets {
        w.widgets = widget_counts.get(&w.field).copied().unwrap_or(1);
    }
    Ok(out)
}

fn row_key(w: &DesignWidget) -> f64 {
    f64::from(w.rect[1]).round() * 1e5 + f64::from(w.rect[0])
}

fn column_key(w: &DesignWidget) -> f64 {
    f64::from(w.rect[0]).round() * 1e5 + f64::from(w.rect[1])
}

/// The standard fonts, then the form's own (`/DR /Font`) that are not among them.
fn form_fonts(form: Option<&PdfObject>) -> Result<Vec<FormFont>> {
    let mut out: Vec<FormFont> = STANDARD_FONTS
        .iter()
        .map(|(r, n)| FormFont {
            resource: (*r).into(),
            name: (*n).into(),
        })
        .collect();
    let Some(fonts) = form
        .and_then(|f| f.get_dict("DR").ok().flatten())
        .and_then(|dr| dr.get_dict("Font").ok().flatten())
    else {
        return Ok(out);
    };
    for (key, font) in objects::dict_entries(&fonts)? {
        let Ok(resource) = key.as_name() else {
            continue;
        };
        let resource = String::from_utf8_lossy(&resource).into_owned();
        if out.iter().any(|f| f.resource == resource) || resource == "ZaDb" {
            continue;
        }
        let name = match name_of(&font, "BaseFont")? {
            Some(b) => {
                let b = String::from_utf8_lossy(&b).into_owned();
                // A subset's tag is no part of its name.
                match b.split_once('+') {
                    Some((tag, rest)) if tag.len() == 6 => rest.to_owned(),
                    _ => b,
                }
            }
            None => resource.clone(),
        };
        out.push(FormFont { resource, name });
    }
    Ok(out)
}

fn read_widget(
    doc: &PdfDocument,
    obj: &PdfObject,
    page: usize,
    geometry: &PageGeometry,
    form: Option<&PdfObject>,
) -> Result<Option<DesignWidget>> {
    if !obj.is_dict()? || name_of(obj, "Subtype")?.as_deref() != Some(b"Widget") {
        return Ok(None);
    }
    let Some(id) = object_number(obj)? else {
        return Ok(None);
    };
    let Some(kind) = kind(obj)? else {
        return Ok(None);
    };
    let Some(rect) = (match obj.get_dict("Rect")? {
        Some(r) => objects::rect(&r)?,
        None => None,
    }) else {
        return Ok(None);
    };
    let view = geometry.user_rect_to_view(rect).normalized();
    let field = field_of(obj)?;
    let field_id = object_number(&field)?.unwrap_or(id);
    let signed = kind == FieldKind::Signature && field.get_dict("V")?.is_some();
    Ok(Some(DesignWidget {
        page,
        id,
        field: field_id,
        name: full_name(&field)?,
        kind,
        rect: [
            view.x0 as f32,
            view.y0 as f32,
            view.x1 as f32,
            view.y1 as f32,
        ],
        widgets: 1,
        signed,
        props: read_props(doc, obj, &field, kind, form)?,
    }))
}

/// A widget's border width: `/BS /W`, else `/Border`'s third number, else 1.
pub(crate) fn border_width(widget: &PdfObject) -> Result<f64> {
    if let Some(bs) = widget.get_dict("BS")?
        && let Some(w) = bs.get_dict("W")?
        && let Some(w) = objects::number(&w)?
    {
        return Ok(w.max(0.0));
    }
    if let Some(border) = widget.get_dict("Border")?
        && let Some(v) = objects::numbers(&border)?
        && let Some(w) = v.get(2)
    {
        return Ok(w.max(0.0));
    }
    Ok(1.0)
}

/// The text of `/MK` key `key` ("CA"), if any.
pub(crate) fn mk_text(widget: &PdfObject, key: &str) -> Result<Option<String>> {
    match widget
        .get_dict("MK")?
        .map(|mk| mk.get_dict(key))
        .transpose()?
    {
        Some(Some(v)) => text_of(&v),
        _ => Ok(None),
    }
}

/// A widget's turn (`/MK /R`), normalized.
pub(crate) fn orientation(widget: &PdfObject) -> Result<i32> {
    Ok(match widget.get_dict("MK")? {
        Some(mk) => match mk.get_dict("R")? {
            Some(r) => normalize_rotation(objects::number(&r)?.map_or(0, |v| v.round() as i32)),
            None => 0,
        },
        None => 0,
    })
}

fn read_props(
    doc: &PdfDocument,
    widget: &PdfObject,
    field: &PdfObject,
    kind: FieldKind,
    form: Option<&PdfObject>,
) -> Result<FieldProps> {
    let f = flags(widget)?;
    let annot_flags = match widget.get_dict("F")? {
        Some(v) if v.is_int()? => v.as_int()?,
        _ => 0,
    };
    let da = default_appearance(widget, form)?;
    let style = match widget.get_dict("BS")? {
        Some(bs) => name_of(&bs, "S")?.unwrap_or_else(|| b"S".to_vec()),
        None => b"S".to_vec(),
    };
    let default = field.get_dict_inheritable("DV")?;
    let export_value = match kind {
        FieldKind::Checkbox | FieldKind::Radio => on_states(widget)?
            .into_iter()
            .next()
            .map(|s| String::from_utf8_lossy(&s).into_owned())
            .unwrap_or_default(),
        _ => String::new(),
    };
    let checked_by_default = match &default {
        Some(d) if d.is_name()? && !export_value.is_empty() => {
            d.as_name()? == export_value.as_bytes()
        }
        _ => false,
    };
    let options = match kind {
        FieldKind::Combo | FieldKind::List => read_options(widget)?,
        _ => Vec::new(),
    };
    let default_choice = match (&default, kind) {
        (Some(d), FieldKind::Combo | FieldKind::List) => {
            super::read::read_selected(widget, Some(d), &[])?
        }
        _ => Vec::new(),
    };
    let max_len = match super::inherited_int(widget, "MaxLen")? {
        Some(n) if n > 0 => u32::try_from(n).ok(),
        _ => None,
    };
    let (format, validation, calculation) = match kind {
        FieldKind::Text | FieldKind::Combo => format::read(widget)?,
        _ => Default::default(),
    };
    let check_style = match mk_text(widget, "CA")? {
        Some(t) => CheckStyle::of(t.bytes().next().unwrap_or(b'4')),
        None if kind == FieldKind::Radio => CheckStyle::Circle,
        None => CheckStyle::Check,
    };
    Ok(FieldProps {
        tooltip: match widget.get_dict_inheritable("TU")? {
            Some(t) => text_of(&t)?.unwrap_or_default(),
            None => String::new(),
        },
        visibility: Visibility::of(annot_flags),
        read_only: f & ff::READ_ONLY != 0,
        required: f & ff::REQUIRED != 0,
        orientation: orientation(widget)?,
        border_color: mk_color(widget, "BC")?,
        border_width: border_width(widget)? as f32,
        border_style: BorderStyle::of(&style),
        fill_color: mk_color(widget, "BG")?,
        font: da.font.clone().unwrap_or_else(|| "Helv".into()),
        font_size: da.size.unwrap_or(0.0) as f32,
        text_color: da.color.unwrap_or(Rgb::BLACK),
        align: alignment(widget, form)?,
        default_text: match (&default, kind) {
            (Some(d), FieldKind::Text) => text_of(d)?.unwrap_or_default().replace('\r', "\n"),
            _ => String::new(),
        },
        multiline: f & ff::MULTILINE != 0,
        scrolls: f & ff::DO_NOT_SCROLL == 0,
        password: f & ff::PASSWORD != 0,
        comb: f & ff::COMB != 0,
        spell_check: f & ff::DO_NOT_SPELL_CHECK == 0,
        max_len,
        check_style,
        export_value,
        checked_by_default,
        options,
        sort: f & ff::SORT != 0,
        editable: f & ff::EDIT != 0,
        multi_select: f & ff::MULTI_SELECT != 0,
        commit_on_change: f & ff::COMMIT_ON_SEL_CHANGE != 0,
        default_choice,
        caption: if kind == FieldKind::Button {
            mk_text(widget, "CA")?.unwrap_or_default()
        } else {
            String::new()
        },
        highlight: match name_of(widget, "H")? {
            Some(h) => ButtonHighlight::of(&h),
            None => ButtonHighlight::Invert,
        },
        format,
        validation,
        calculation,
        action: read_action(doc, widget)?,
    })
}

/// A widget's mouse-up action (`/A`), as Prepare form shows it.
pub(crate) fn read_action(doc: &PdfDocument, widget: &PdfObject) -> Result<FieldAction> {
    let Some(action) = widget.get_dict("A")? else {
        return Ok(FieldAction::None);
    };
    if !action.is_dict()? {
        return Ok(FieldAction::None);
    }
    if action.get_dict("Next")?.is_some() {
        return Ok(FieldAction::Other("Several actions".into()));
    }
    let names = |key: &str| -> Result<Vec<String>> {
        let mut out = Vec::new();
        match action.get_dict(key)? {
            Some(v) if v.is_array()? => {
                for item in objects::array_items(&v)? {
                    if let Some(t) = text_of(&item)? {
                        out.push(t);
                    } else if item.is_dict()? {
                        out.push(full_name(&item)?);
                    }
                }
            }
            Some(v) => {
                if let Some(t) = text_of(&v)? {
                    out.push(t);
                } else if v.is_dict()? {
                    out.push(full_name(&v)?);
                }
            }
            None => {}
        }
        Ok(out)
    };
    Ok(match name_of(&action, "S")?.as_deref() {
        Some(b"GoTo") => match action.get_dict("D")? {
            Some(d) if d.is_array()? => match d.get_array(0)? {
                Some(p) if p.is_dict()? => match page_number(doc, &p)? {
                    Some(n) => FieldAction::GoToPage(n),
                    None => FieldAction::Other("Go to a page".into()),
                },
                Some(p) if p.is_int()? => match usize::try_from(p.as_int()?) {
                    Ok(n) => FieldAction::GoToPage(n),
                    Err(_) => FieldAction::Other("Go to a page".into()),
                },
                _ => FieldAction::Other("Go to a page".into()),
            },
            _ => FieldAction::Other("Go to a named place".into()),
        },
        Some(b"URI") => match action.get_dict("URI")? {
            Some(u) => FieldAction::OpenLink(text_of(&u)?.unwrap_or_default()),
            None => FieldAction::OpenLink(String::new()),
        },
        Some(b"ResetForm") => {
            let flags = match action.get_dict("Flags")? {
                Some(f) if f.is_int()? => f.as_int()?,
                _ => 0,
            };
            if flags & 1 != 0 {
                FieldAction::Other("Clear all fields but some".into())
            } else {
                FieldAction::ResetForm(names("Fields")?)
            }
        }
        Some(b"Hide") => FieldAction::ShowHide {
            fields: names("T")?,
            hide: match action.get_dict("H")? {
                Some(h) if h.is_bool()? => h.as_bool()?,
                _ => true,
            },
        },
        Some(b"JavaScript") => match action.get_dict("JS")? {
            Some(js) => FieldAction::JavaScript(text_of(&js)?.unwrap_or_default()),
            None => FieldAction::JavaScript(String::new()),
        },
        Some(b"SubmitForm") => FieldAction::Other("Send the form".into()),
        Some(b"Named") => FieldAction::Other("Run a menu command".into()),
        Some(b"Launch") => FieldAction::Other("Open a file".into()),
        Some(b"GoToR") => FieldAction::Other("Go to another document".into()),
        Some(b"ImportData") => FieldAction::Other("Import form data".into()),
        Some(other) => FieldAction::Other(format!("A “{}” action", String::from_utf8_lossy(other))),
        None => FieldAction::None,
    })
}

/// The index of the page whose object is `page`, if it is one of the document's pages.
pub(crate) fn page_number(doc: &PdfDocument, page: &PdfObject) -> Result<Option<usize>> {
    let Some(num) = object_number(page)? else {
        return Ok(None);
    };
    for i in 0..doc.page_count()? {
        if object_number(&doc.find_page(i)?)? == Some(num) {
            return Ok(usize::try_from(i).ok());
        }
    }
    Ok(None)
}

/// The widget with object number `id` on `page`.
pub(crate) fn find_widget(doc: &PdfDocument, page: usize, id: u32) -> Result<PdfObject> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visibility_round_trips_through_flags() {
        for v in [
            Visibility::Visible,
            Visibility::Hidden,
            Visibility::NoPrint,
            Visibility::HiddenPrintable,
        ] {
            assert_eq!(Visibility::of(v.apply(0)), v);
            // Other flags stay.
            assert_eq!(v.apply(128) & 128, 128);
        }
        assert_eq!(Visibility::of(4), Visibility::Visible);
        assert_eq!(Visibility::of(0), Visibility::NoPrint);
        assert_eq!(Visibility::of(6), Visibility::Hidden);
    }

    #[test]
    fn styles_round_trip() {
        for s in [
            BorderStyle::Solid,
            BorderStyle::Dashed,
            BorderStyle::Beveled,
            BorderStyle::Inset,
            BorderStyle::Underline,
        ] {
            assert_eq!(BorderStyle::of(s.name().as_bytes()), s);
        }
        for c in [
            CheckStyle::Check,
            CheckStyle::Circle,
            CheckStyle::Cross,
            CheckStyle::Diamond,
            CheckStyle::Square,
            CheckStyle::Star,
        ] {
            assert_eq!(CheckStyle::of(c.char().as_bytes()[0]), c);
        }
    }
}
