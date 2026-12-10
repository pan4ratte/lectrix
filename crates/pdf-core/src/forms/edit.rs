//! Changing fields (Prepare form, ADR 0040): one function per property, touching only its
//! keys, and the appearances it changes drawn anew by Lectrix's writer (AGENTS.md section
//! 5.1, rule 10: another app's field keeps everything else).

use mupdf::pdf::{PdfDocument, PdfObject};

use super::create::{self, NewField, NewKind};
use super::design::{
    BorderStyle, ButtonHighlight, CheckStyle, FieldAction, FieldProps, TabOrder, Visibility,
    find_widget,
};
use super::find::Found;
use super::format::{self, FieldCalculation, FieldFormat, FieldValidation};
use super::tree::{self, Names};
use super::{
    ChoiceOption, FieldKind, TextAlign, acro_form, default_appearance, ff, field_of, flags,
    full_name, kind, name_of, object_number, on_states, widgets_of,
};
use crate::annot::Rgb;
use crate::error::{Error, Result};
use crate::geometry::{PageGeometry, Point, Rect, read_page_boxes};
use crate::objects;

/// One property of a field changed (Prepare form's panel).
#[derive(Debug, Clone, PartialEq)]
pub enum FieldEdit {
    /// The field's full name; another field's name of the same kind joins the two (one
    /// value, several widgets).
    Name(String),
    Tooltip(String),
    Visibility(Visibility),
    ReadOnly(bool),
    Required(bool),
    Orientation(i32),
    BorderColor(Option<Rgb>),
    BorderWidth(f32),
    BorderStyle(BorderStyle),
    FillColor(Option<Rgb>),
    /// A font's resource name ("Helv"), added to the form's `/DR` if it is a standard one.
    Font(String),
    FontSize(f32),
    TextColor(Rgb),
    Align(TextAlign),
    DefaultText(String),
    Multiline(bool),
    Scrolls(bool),
    Password(bool),
    Comb(bool),
    SpellCheck(bool),
    MaxLen(Option<u32>),
    CheckStyle(CheckStyle),
    ExportValue(String),
    CheckedByDefault(bool),
    Options(Vec<ChoiceOption>),
    Sort(bool),
    Editable(bool),
    MultiSelect(bool),
    CommitOnChange(bool),
    DefaultChoice(Vec<String>),
    Caption(String),
    Highlight(ButtonHighlight),
    /// How a text field or dropdown shows its value (its format and keystroke scripts, as
    /// Acrobat's `AF…` calls): a date field is a text field with a date format.
    Format(FieldFormat),
    /// What it checks a value against (its validate script).
    Validation(FieldValidation),
    /// How its value is calculated (its calculate script, and its place in the form's
    /// calculation order); the fields it names must be the form's.
    Calculation(FieldCalculation),
    /// A copied field's calculation, written as it was, whether the fields it names are
    /// there or not (a field pasted into another document).
    CopiedCalculation(FieldCalculation),
    Action(FieldAction),
}

impl FieldEdit {
    /// Whether the edit changes how the field looks, so its appearances are drawn anew.
    fn visual(&self) -> bool {
        matches!(
            self,
            FieldEdit::Orientation(_)
                | FieldEdit::BorderColor(_)
                | FieldEdit::BorderWidth(_)
                | FieldEdit::BorderStyle(_)
                | FieldEdit::FillColor(_)
                | FieldEdit::Font(_)
                | FieldEdit::FontSize(_)
                | FieldEdit::TextColor(_)
                | FieldEdit::Align(_)
                | FieldEdit::Multiline(_)
                | FieldEdit::Password(_)
                | FieldEdit::Comb(_)
                | FieldEdit::MaxLen(_)
                | FieldEdit::CheckStyle(_)
                | FieldEdit::ExportValue(_)
                | FieldEdit::Options(_)
                | FieldEdit::Sort(_)
                | FieldEdit::Caption(_)
                | FieldEdit::Format(_)
        )
    }
}

/// Why rectangles change, for the undo step's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RectChange {
    Move,
    Resize,
    Align,
    Center,
    Distribute,
    MatchSize,
}

/// A change Prepare form makes to a document's form: one undo step.
#[derive(Debug, Clone, PartialEq)]
pub enum FormEdit {
    /// Makes fields.
    AddFields(Vec<NewField>),
    /// Makes the fields Find fields proposed: each with its name, tooltip and options, and
    /// radio buttons with the same group on a page in one group.
    AddFound(Vec<Found>),
    /// Gives widgets (page, id) new rectangles, in view space at zoom 1.
    SetRects {
        rects: Vec<(usize, u32, [f64; 4])>,
        change: RectChange,
    },
    /// Changes properties of the fields of widgets (page, id).
    SetProperties {
        targets: Vec<(usize, u32)>,
        edits: Vec<FieldEdit>,
    },
    /// Deletes widgets (page, id), and fields left without any.
    Delete(Vec<(usize, u32)>),
    /// Gives the field of widget `id` on `page` a widget on each of `pages` too, in the
    /// same place: one field, its value shown on every page.
    DuplicateOnPages {
        page: usize,
        id: u32,
        pages: Vec<usize>,
    },
    /// Sets how Tab goes through the fields of every page that has fields.
    SetTabOrder(TabOrder),
    /// Puts the fields of `page` in this order (widget ids; the rest keep their places)
    /// for Tab, by hand.
    SetPageOrder { page: usize, ids: Vec<u32> },
    /// Puts these fields (object numbers) of the form's calculation order in this order,
    /// in the places they held.
    SetCalculationOrder(Vec<u32>),
}

impl FormEdit {
    /// The undo step's name.
    pub fn name(&self) -> String {
        let fields = |n: usize, verb: &str| {
            if n == 1 {
                format!("{verb} field")
            } else {
                format!("{verb} {n} fields")
            }
        };
        match self {
            FormEdit::AddFields(f) if f.len() == 1 => format!("Add {}", f[0].kind.label()),
            FormEdit::AddFields(f) => fields(f.len(), "Add"),
            FormEdit::AddFound(_) => "Find fields".into(),
            FormEdit::SetRects { rects, change } => match change {
                RectChange::Move => fields(rects.len(), "Move"),
                RectChange::Resize => fields(rects.len(), "Resize"),
                RectChange::Align => "Align fields".into(),
                RectChange::Center => fields(rects.len(), "Center"),
                RectChange::Distribute => "Distribute fields".into(),
                RectChange::MatchSize => "Match field sizes".into(),
            },
            FormEdit::SetProperties { edits, .. }
                if matches!(edits.as_slice(), [FieldEdit::Name(_)]) =>
            {
                "Rename field".into()
            }
            FormEdit::SetProperties { targets, .. } => {
                if targets.len() == 1 {
                    "Change field properties".into()
                } else {
                    format!("Change properties of {} fields", targets.len())
                }
            }
            FormEdit::Delete(w) => fields(w.len(), "Delete"),
            FormEdit::DuplicateOnPages { .. } => "Duplicate field".into(),
            FormEdit::SetTabOrder(_) | FormEdit::SetPageOrder { .. } => "Change tab order".into(),
            FormEdit::SetCalculationOrder(_) => "Change calculation order".into(),
        }
    }

    /// The pages it names, for checking against the document.
    pub fn pages(&self) -> Vec<usize> {
        match self {
            FormEdit::AddFields(f) => f.iter().map(|f| f.page).collect(),
            FormEdit::AddFound(f) => f.iter().map(|f| f.page).collect(),
            FormEdit::SetRects { rects, .. } => rects.iter().map(|r| r.0).collect(),
            FormEdit::SetProperties { targets, .. } | FormEdit::Delete(targets) => {
                targets.iter().map(|t| t.0).collect()
            }
            FormEdit::DuplicateOnPages { page, pages, .. } => {
                let mut all = pages.clone();
                all.push(*page);
                all
            }
            FormEdit::SetTabOrder(_) | FormEdit::SetCalculationOrder(_) => Vec::new(),
            FormEdit::SetPageOrder { page, .. } => vec![*page],
        }
    }

    /// Checks what can be checked without the document.
    pub fn validate(&self) -> Result<()> {
        let empty = match self {
            FormEdit::AddFields(f) => f.is_empty(),
            FormEdit::AddFound(f) => f.is_empty(),
            FormEdit::SetRects { rects, .. } => rects.is_empty(),
            FormEdit::SetProperties { targets, edits } => targets.is_empty() || edits.is_empty(),
            FormEdit::Delete(w) => w.is_empty(),
            FormEdit::DuplicateOnPages { pages, .. } => pages.is_empty(),
            FormEdit::SetTabOrder(_) | FormEdit::SetPageOrder { .. } => false,
            FormEdit::SetCalculationOrder(ids) => ids.is_empty(),
        };
        if empty {
            return Err(Error::InvalidArgument(
                "nothing to change in the form".into(),
            ));
        }
        if let FormEdit::SetRects { rects, .. } = self
            && rects.iter().any(|(_, _, r)| {
                !r.iter().all(|v| v.is_finite())
                    || (r[2] - r[0]).abs() < 1.0
                    || (r[3] - r[1]).abs() < 1.0
            })
        {
            return Err(Error::InvalidArgument(
                "a field needs a size of at least a point".into(),
            ));
        }
        if let FormEdit::SetProperties { targets, edits } = self
            && targets.len() > 1
            && edits.iter().any(|e| matches!(e, FieldEdit::Name(_)))
        {
            return Err(Error::InvalidArgument(
                "only one field at a time can be renamed".into(),
            ));
        }
        Ok(())
    }

    /// Applies the edit; returns the widgets it made (page, id).
    pub fn apply(&self, doc: &mut PdfDocument) -> Result<Vec<(usize, u32)>> {
        match self {
            FormEdit::AddFields(fields) => {
                let mut made = Vec::new();
                for f in fields {
                    made.push((f.page, create::create(doc, f)?));
                }
                Ok(made)
            }
            FormEdit::AddFound(found) => add_found(doc, found),
            FormEdit::SetRects { rects, .. } => {
                for (page, id, rect) in rects {
                    set_rect(doc, *page, *id, *rect)?;
                }
                Ok(Vec::new())
            }
            FormEdit::SetProperties { targets, edits } => {
                for (page, id) in targets {
                    apply_edits(doc, *page, *id, edits)?;
                }
                Ok(Vec::new())
            }
            FormEdit::Delete(widgets) => {
                delete(doc, widgets)?;
                Ok(Vec::new())
            }
            FormEdit::DuplicateOnPages { page, id, pages } => duplicate(doc, *page, *id, pages),
            FormEdit::SetTabOrder(order) => {
                set_tab_order(doc, *order)?;
                Ok(Vec::new())
            }
            FormEdit::SetPageOrder { page, ids } => {
                set_page_order(doc, *page, ids)?;
                Ok(Vec::new())
            }
            FormEdit::SetCalculationOrder(ids) => {
                format::set_calculation_order(doc, ids)?;
                Ok(Vec::new())
            }
        }
    }
}

/// Makes the fields Find fields proposed; returns their widgets (page, id).
fn add_found(doc: &mut PdfDocument, found: &[Found]) -> Result<Vec<(usize, u32)>> {
    let mut made = Vec::new();
    // Each group's first button (page, id), by (page, group).
    let mut groups: Vec<((usize, u32), (usize, u32))> = Vec::new();
    for f in found {
        let join = match (f.kind, f.group) {
            (NewKind::Radio, Some(g)) => groups
                .iter()
                .find(|(key, _)| *key == (f.page, g))
                .map(|(_, first)| *first),
            _ => None,
        };
        let id = create::create(
            doc,
            &NewField {
                page: f.page,
                kind: f.kind,
                rect: f.rect,
                name: if join.is_some() { None } else { f.name.clone() },
                join,
                props: None,
            },
        )?;
        if let (NewKind::Radio, Some(g), None) = (f.kind, f.group, join) {
            groups.push(((f.page, g), (f.page, id)));
        }
        let mut edits = Vec::new();
        if join.is_none() && !f.tooltip.is_empty() {
            edits.push(FieldEdit::Tooltip(f.tooltip.clone()));
        }
        if let Some(cells) = f.comb {
            edits.push(FieldEdit::MaxLen(Some(cells)));
            edits.push(FieldEdit::Comb(true));
        }
        if f.multiline {
            edits.push(FieldEdit::Multiline(true));
        }
        if let Some(choice) = &f.choice {
            edits.push(FieldEdit::ExportValue(choice.clone()));
        }
        if !edits.is_empty() {
            apply_edits(doc, f.page, id, &edits)?;
        }
        made.push((f.page, id));
    }
    Ok(made)
}

/// The edits that give a field of `kind` the properties `props` (a copy of a field).
pub fn edits_of(props: &FieldProps, kind: FieldKind) -> Vec<FieldEdit> {
    let mut out = vec![
        FieldEdit::Tooltip(props.tooltip.clone()),
        FieldEdit::Visibility(props.visibility),
        FieldEdit::ReadOnly(props.read_only),
        FieldEdit::Required(props.required),
        FieldEdit::Orientation(props.orientation),
        FieldEdit::BorderColor(props.border_color),
        FieldEdit::BorderWidth(props.border_width),
        FieldEdit::BorderStyle(props.border_style),
        FieldEdit::FillColor(props.fill_color),
        FieldEdit::Font(props.font.clone()),
        FieldEdit::FontSize(props.font_size),
        FieldEdit::TextColor(props.text_color),
    ];
    match kind {
        FieldKind::Text => out.extend([
            FieldEdit::Align(props.align),
            FieldEdit::DefaultText(props.default_text.clone()),
            FieldEdit::MaxLen(props.max_len),
            FieldEdit::Multiline(props.multiline),
            FieldEdit::Scrolls(props.scrolls),
            FieldEdit::Password(props.password),
            FieldEdit::Comb(props.comb),
            FieldEdit::SpellCheck(props.spell_check),
        ]),
        FieldKind::Checkbox | FieldKind::Radio => out.extend([
            FieldEdit::CheckStyle(props.check_style),
            FieldEdit::ExportValue(props.export_value.clone()),
            FieldEdit::CheckedByDefault(props.checked_by_default),
        ]),
        FieldKind::Combo | FieldKind::List => out.extend([
            FieldEdit::Align(props.align),
            FieldEdit::Options(props.options.clone()),
            FieldEdit::Sort(props.sort),
            FieldEdit::Editable(props.editable),
            FieldEdit::MultiSelect(props.multi_select),
            FieldEdit::CommitOnChange(props.commit_on_change),
            FieldEdit::SpellCheck(props.spell_check),
            FieldEdit::DefaultChoice(props.default_choice.clone()),
        ]),
        FieldKind::Button => out.extend([
            FieldEdit::Caption(props.caption.clone()),
            FieldEdit::Highlight(props.highlight),
        ]),
        FieldKind::Signature => {}
    }
    if matches!(kind, FieldKind::Text | FieldKind::Combo) {
        out.extend([
            FieldEdit::Format(props.format.clone()),
            FieldEdit::Validation(props.validation.clone()),
            FieldEdit::CopiedCalculation(props.calculation.clone()),
        ]);
    }
    if !matches!(props.action, FieldAction::Other(_)) {
        out.push(FieldEdit::Action(props.action.clone()));
    }
    out
}

/// Applies `edits` to the field of widget `id` on `page`, then draws what they changed.
pub fn apply_edits(doc: &mut PdfDocument, page: usize, id: u32, edits: &[FieldEdit]) -> Result<()> {
    let mut redraw = false;
    for edit in edits {
        let widget = find_widget(doc, page, id)?;
        apply_one(doc, &widget, edit)?;
        redraw |= edit.visual();
    }
    if redraw {
        redraw_widgets(doc, page, id)?;
    }
    Ok(())
}

/// Draws the appearances of the field of widget `id` on `page` anew: every widget of a
/// text or choice field (they show one value), this one of a checkbox, radio button, push
/// button or signature field that holds no signature.
pub fn redraw_widgets(doc: &mut PdfDocument, page: usize, id: u32) -> Result<()> {
    let mut widget = find_widget(doc, page, id)?;
    let field = field_of(&widget)?;
    match kind(&widget)? {
        Some(FieldKind::Text | FieldKind::Combo | FieldKind::List) => {
            super::script::redraw(doc, &field)?;
        }
        Some(FieldKind::Checkbox | FieldKind::Radio) => {
            let on = on_states(&widget)?
                .into_iter()
                .next()
                .unwrap_or_else(|| b"Yes".to_vec());
            super::appearance::write_button(doc, &mut widget, &on)?;
        }
        Some(FieldKind::Button) => super::appearance::write_shown(doc, &mut widget, None)?,
        Some(FieldKind::Signature) if field.get_dict("V")?.is_none() => {
            super::appearance::write_signature(doc, &mut widget)?;
        }
        _ => {}
    }
    Ok(())
}

/// A colour as a `/MK` array: one grey, else RGB.
fn color_array(doc: &PdfDocument, c: Rgb) -> Result<PdfObject> {
    let (r, g, b) = (f64::from(c.r), f64::from(c.g), f64::from(c.b));
    if (r - g).abs() < 1e-6 && (g - b).abs() < 1e-6 {
        objects::real_array(doc, &[r])
    } else {
        objects::real_array(doc, &[r, g, b])
    }
}

/// A number as content streams write it.
fn num(v: f64) -> String {
    let s = format!("{:.4}", if v.abs() < 5e-5 { 0.0 } else { v });
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// A default appearance string: font, size, colour.
fn da_string(font: &str, size: f64, color: Rgb) -> String {
    let (r, g, b) = (f64::from(color.r), f64::from(color.g), f64::from(color.b));
    let color = if (r - g).abs() < 1e-6 && (g - b).abs() < 1e-6 {
        format!("{} g", num(r))
    } else {
        format!("{} {} {} rg", num(r), num(g), num(b))
    };
    format!("/{font} {} Tf {color}", num(size))
}

/// Sets or clears bit `bit` of the field's flags (`/Ff`, written on the field).
fn set_flag(widget: &PdfObject, bit: i32, on: bool) -> Result<()> {
    let mut field = field_of(widget)?;
    let current = flags(widget)?;
    let next = if on { current | bit } else { current & !bit };
    if next != current || field.get_dict("Ff")?.is_none() && next != 0 {
        field.dict_put("Ff", PdfObject::new_int(next)?)?;
    }
    Ok(())
}

/// `dict[key]` set to `value`, or taken out for `None`.
fn put_or_delete(dict: &mut PdfObject, key: &str, value: Option<PdfObject>) -> Result<()> {
    match value {
        Some(v) => dict.dict_put(key, v)?,
        None => {
            if dict.get_dict(key)?.is_some() {
                dict.dict_delete(key)?;
            }
        }
    }
    Ok(())
}

/// A name as an appearance state: what PDF names can't hold left out.
fn state_name(value: &str) -> Result<String> {
    let clean: String = value
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && !c.is_whitespace() || *c == ' ')
        .collect::<String>()
        .trim()
        .to_owned();
    if clean.is_empty() || clean == "Off" {
        return Err(Error::FieldName(
            "A checkbox or radio button needs an export value other than “Off”.".into(),
        ));
    }
    Ok(clean)
}

fn apply_one(doc: &mut PdfDocument, widget: &PdfObject, edit: &FieldEdit) -> Result<()> {
    let mut w = widget.clone();
    let mut field = field_of(widget)?;
    let form = acro_form(doc)?;
    match edit {
        FieldEdit::Name(name) => {
            let old = full_name(&field)?;
            rename(doc, widget, name.trim())?;
            format::rename_in_calculations(doc, &old, name.trim())?;
        }
        FieldEdit::Tooltip(t) => {
            let v = if t.trim().is_empty() {
                None
            } else {
                Some(objects::text_string(doc, t)?)
            };
            put_or_delete(&mut field, "TU", v)?;
        }
        FieldEdit::Visibility(v) => {
            let f = match w.get_dict("F")? {
                Some(f) if f.is_int()? => f.as_int()?,
                _ => 0,
            };
            w.dict_put("F", PdfObject::new_int(v.apply(f))?)?;
        }
        FieldEdit::ReadOnly(on) => set_flag(widget, ff::READ_ONLY, *on)?,
        FieldEdit::Required(on) => set_flag(widget, ff::REQUIRED, *on)?,
        FieldEdit::Orientation(r) => {
            let r = crate::geometry::normalize_rotation(*r);
            let mut mk = objects::child_dict(doc, &mut w, "MK")?;
            put_or_delete(
                &mut mk,
                "R",
                (r != 0).then(|| PdfObject::new_int(r)).transpose()?,
            )?;
        }
        FieldEdit::BorderColor(c) => {
            let mut mk = objects::child_dict(doc, &mut w, "MK")?;
            let v = c.map(|c| color_array(doc, c)).transpose()?;
            put_or_delete(&mut mk, "BC", v)?;
        }
        FieldEdit::BorderWidth(width) => {
            let width = f64::from(width.clamp(0.0, 12.0));
            let mut bs = objects::child_dict(doc, &mut w, "BS")?;
            bs.dict_put("W", PdfObject::new_real(width as f32)?)?;
            if w.get_dict("Border")?.is_some() {
                w.dict_delete("Border")?;
            }
        }
        FieldEdit::BorderStyle(style) => {
            let mut bs = objects::child_dict(doc, &mut w, "BS")?;
            bs.dict_put("S", PdfObject::new_name(style.name())?)?;
            if *style == BorderStyle::Dashed {
                if bs.get_dict("D")?.is_none() {
                    bs.dict_put("D", objects::real_array(doc, &[3.0])?)?;
                }
            } else if bs.get_dict("D")?.is_some() {
                bs.dict_delete("D")?;
            }
        }
        FieldEdit::FillColor(c) => {
            let mut mk = objects::child_dict(doc, &mut w, "MK")?;
            let v = c.map(|c| color_array(doc, c)).transpose()?;
            put_or_delete(&mut mk, "BG", v)?;
        }
        FieldEdit::Font(_) | FieldEdit::FontSize(_) | FieldEdit::TextColor(_) => {
            let da = default_appearance(widget, form.as_ref())?;
            let mut font = da.font.unwrap_or_else(|| "Helv".into());
            let mut size = da.size.unwrap_or(0.0);
            let mut color = da.color.unwrap_or(Rgb::BLACK);
            match edit {
                FieldEdit::Font(f) => {
                    let mut form = tree::ensure_form(doc)?;
                    tree::ensure_font(doc, &mut form, f)?;
                    font = f.clone();
                }
                FieldEdit::FontSize(s) => size = f64::from(s.clamp(0.0, 300.0)),
                FieldEdit::TextColor(c) => color = *c,
                _ => {}
            }
            // Checkboxes and radio buttons draw their mark in ZapfDingbats.
            if matches!(kind(widget)?, Some(FieldKind::Checkbox | FieldKind::Radio)) {
                font = "ZaDb".into();
            }
            w.dict_put("DA", PdfObject::new_string(&da_string(&font, size, color))?)?;
        }
        FieldEdit::Align(a) => {
            let q = match a {
                TextAlign::Left => 0,
                TextAlign::Center => 1,
                TextAlign::Right => 2,
            };
            w.dict_put("Q", PdfObject::new_int(q)?)?;
        }
        FieldEdit::DefaultText(t) => {
            let v = if t.is_empty() {
                None
            } else {
                Some(objects::text_string(
                    doc,
                    &t.replace("\r\n", "\r").replace('\n', "\r"),
                )?)
            };
            put_or_delete(&mut field, "DV", v)?;
        }
        FieldEdit::Multiline(on) => set_flag(widget, ff::MULTILINE, *on)?,
        FieldEdit::Scrolls(on) => set_flag(widget, ff::DO_NOT_SCROLL, !*on)?,
        FieldEdit::Password(on) => set_flag(widget, ff::PASSWORD, *on)?,
        FieldEdit::Comb(on) => set_flag(widget, ff::COMB, *on)?,
        FieldEdit::SpellCheck(on) => set_flag(widget, ff::DO_NOT_SPELL_CHECK, !*on)?,
        FieldEdit::MaxLen(n) => {
            let v = n
                .filter(|n| *n > 0)
                .map(|n| PdfObject::new_int(i32::try_from(n).unwrap_or(i32::MAX)))
                .transpose()?;
            put_or_delete(&mut field, "MaxLen", v)?;
        }
        FieldEdit::CheckStyle(c) => {
            let mut mk = objects::child_dict(doc, &mut w, "MK")?;
            mk.dict_put("CA", PdfObject::new_string(c.char())?)?;
        }
        FieldEdit::ExportValue(v) => set_export_value(doc, &mut w, &mut field, v)?,
        FieldEdit::CheckedByDefault(on) => {
            let state = on_states(widget)?.into_iter().next();
            let current = name_of(&field, "DV")?;
            match (on, state) {
                (true, Some(s)) => {
                    field.dict_put("DV", PdfObject::new_name(&String::from_utf8_lossy(&s))?)?;
                }
                (false, Some(s)) if current.as_deref() == Some(s.as_slice()) => {
                    field.dict_delete("DV")?;
                }
                _ => {}
            }
        }
        FieldEdit::Options(items) => write_options(doc, &mut field, items)?,
        FieldEdit::Sort(on) => {
            set_flag(widget, ff::SORT, *on)?;
            if *on {
                let mut items = super::read::read_options(widget)?;
                items.sort_by_key(|o| o.label.to_lowercase());
                write_options(doc, &mut field, &items)?;
            }
        }
        FieldEdit::Editable(on) => set_flag(widget, ff::EDIT, *on)?,
        FieldEdit::MultiSelect(on) => set_flag(widget, ff::MULTI_SELECT, *on)?,
        FieldEdit::CommitOnChange(on) => set_flag(widget, ff::COMMIT_ON_SEL_CHANGE, *on)?,
        FieldEdit::DefaultChoice(values) => {
            let v = match values.as_slice() {
                [] => None,
                [one] => Some(objects::text_string(doc, one)?),
                many => {
                    let mut array = doc.new_array()?;
                    for v in many {
                        array.array_push(objects::text_string(doc, v)?)?;
                    }
                    Some(array)
                }
            };
            put_or_delete(&mut field, "DV", v)?;
        }
        FieldEdit::Caption(c) => {
            let mut mk = objects::child_dict(doc, &mut w, "MK")?;
            mk.dict_put("CA", objects::text_string(doc, c)?)?;
        }
        FieldEdit::Highlight(h) => w.dict_put("H", PdfObject::new_name(h.name())?)?,
        FieldEdit::Format(f) => format::write_format(doc, widget, f)?,
        FieldEdit::Validation(v) => format::write_validation(doc, widget, v)?,
        FieldEdit::Calculation(c) => format::write_calculation(doc, widget, c, true)?,
        FieldEdit::CopiedCalculation(c) => format::write_calculation(doc, widget, c, false)?,
        FieldEdit::Action(a) => write_action(doc, &mut w, a)?,
    }
    Ok(())
}

/// Writes a choice field's items (`/Opt`): a string where the value is the label, else a
/// pair.
fn write_options(doc: &PdfDocument, field: &mut PdfObject, items: &[ChoiceOption]) -> Result<()> {
    let mut array = doc.new_array()?;
    for item in items {
        if item.value == item.label {
            array.array_push(objects::text_string(doc, &item.label)?)?;
        } else {
            let mut pair = doc.new_array()?;
            pair.array_push(objects::text_string(doc, &item.value)?)?;
            pair.array_push(objects::text_string(doc, &item.label)?)?;
            array.array_push(pair)?;
        }
    }
    field.dict_put("Opt", array)?;
    // A list's chosen items by index no longer mean the same items.
    if field.get_dict("I")?.is_some() {
        field.dict_delete("I")?;
    }
    Ok(())
}

/// Renames a checkbox's or radio button's on state, in its appearances, its state and the
/// field's value and default where they name it.
fn set_export_value(
    doc: &mut PdfDocument,
    widget: &mut PdfObject,
    field: &mut PdfObject,
    value: &str,
) -> Result<()> {
    let new = state_name(value)?;
    let old = on_states(widget)?.into_iter().next();
    if old.as_deref() == Some(new.as_bytes()) {
        return Ok(());
    }
    let on_now = matches!(name_of(widget, "AS")?, Some(s) if s != b"Off");
    super::appearance::write_button(doc, widget, new.as_bytes())?;
    if on_now {
        widget.dict_put("AS", PdfObject::new_name(&new)?)?;
    }
    if let Some(old) = old {
        for key in ["V", "DV"] {
            if name_of(field, key)?.as_deref() == Some(old.as_slice()) {
                field.dict_put(key, PdfObject::new_name(&new)?)?;
            }
        }
    }
    Ok(())
}

/// Writes the widget's mouse-up action; "other" actions stay as they are.
fn write_action(doc: &mut PdfDocument, widget: &mut PdfObject, action: &FieldAction) -> Result<()> {
    let mut a = doc.new_dict()?;
    match action {
        FieldAction::None => return put_or_delete(widget, "A", None),
        FieldAction::Other(_) => return Ok(()),
        FieldAction::GoToPage(n) => {
            let index = i32::try_from(*n).map_err(|_| Error::PageOutOfRange(*n))?;
            if index >= doc.page_count()? {
                return Err(Error::PageOutOfRange(*n));
            }
            let page = doc.find_page(index)?;
            let geometry = PageGeometry::new(&read_page_boxes(&page)?);
            let top = geometry.view_to_user(Point::new(0.0, 0.0));
            let mut dest = doc.new_array()?;
            dest.array_push(page)?;
            dest.array_push(PdfObject::new_name("XYZ")?)?;
            dest.array_push(PdfObject::new_real(top.x as f32)?)?;
            dest.array_push(PdfObject::new_real(top.y as f32)?)?;
            dest.array_push(PdfObject::new_null())?;
            a.dict_put("S", PdfObject::new_name("GoTo")?)?;
            a.dict_put("D", dest)?;
        }
        FieldAction::OpenLink(url) => {
            a.dict_put("S", PdfObject::new_name("URI")?)?;
            a.dict_put("URI", PdfObject::new_string(url.trim())?)?;
        }
        FieldAction::ResetForm(fields) => {
            a.dict_put("S", PdfObject::new_name("ResetForm")?)?;
            if !fields.is_empty() {
                let mut list = doc.new_array()?;
                for f in fields {
                    list.array_push(objects::text_string(doc, f)?)?;
                }
                a.dict_put("Fields", list)?;
            }
        }
        FieldAction::ShowHide { fields, hide } => {
            a.dict_put("S", PdfObject::new_name("Hide")?)?;
            match fields.as_slice() {
                [one] => a.dict_put("T", objects::text_string(doc, one)?)?,
                many => {
                    let mut list = doc.new_array()?;
                    for f in many {
                        list.array_push(objects::text_string(doc, f)?)?;
                    }
                    a.dict_put("T", list)?;
                }
            }
            if !hide {
                a.dict_put("H", PdfObject::new_bool(false))?;
            }
        }
        FieldAction::JavaScript(code) => {
            a.dict_put("S", PdfObject::new_name("JavaScript")?)?;
            a.dict_put("JS", objects::text_string(doc, code)?)?;
        }
    }
    widget.dict_put("A", a)?;
    Ok(())
}

/// Keys a field may inherit from the nodes above it, written on it before it moves in the
/// tree so that it stays what it was.
const INHERITED: [&str; 7] = ["FT", "Ff", "V", "DV", "DA", "Q", "MaxLen"];

/// Gives the field of `widget` the full name `name`: moved in the tree, or, where a field
/// of the same kind has that name, joined to it as more of its widgets.
fn rename(doc: &mut PdfDocument, widget: &PdfObject, name: &str) -> Result<()> {
    tree::check_name(name).map_err(|_| {
        Error::FieldName("A field’s name needs some text, and dots only between its parts.".into())
    })?;
    let field = field_of(widget)?;
    if full_name(&field)? == name {
        return Ok(());
    }
    let names = Names::read(doc)?;
    if names.groups.contains(name) {
        return Err(Error::FieldName(format!(
            "“{name}” is the name of a group of fields."
        )));
    }
    if names.blocked(name) {
        let field_above = name.rsplit_once('.').map_or(name, |(p, _)| p);
        return Err(Error::FieldName(format!(
            "“{field_above}” is a field, so no field can be named under it."
        )));
    }
    let this_kind = kind(widget)?;
    if let Some((other_kind, _)) = names.terminal.get(name) {
        if *other_kind != this_kind {
            return Err(Error::FieldName(format!(
                "Another field, of another type, is named “{name}”."
            )));
        }
        return join(doc, widget, name);
    }
    for key in INHERITED {
        if field.get_dict(key)?.is_none()
            && let Some(v) = field.get_dict_inheritable(key)?
        {
            let mut f = field.clone();
            f.dict_put(key, v)?;
        }
    }
    tree::detach(doc, &field)?;
    tree::attach(doc, &field, name)
}

/// Joins the widgets of `widget`'s field to the field named `name`, whose value they then
/// show.
fn join(doc: &mut PdfDocument, widget: &PdfObject, name: &str) -> Result<()> {
    let field = field_of(widget)?;
    let Some(target) = find_field(doc, name)? else {
        return Err(Error::FieldName(format!("No field is named “{name}”.")));
    };
    let target = tree::split_field(doc, &target)?;
    let widgets = widgets_of(&field)?;
    let removed = tree::detach(doc, &field)?;
    if let Some(form) = acro_form(doc)?
        && let Some(mut order) = form.get_dict("CO")?
    {
        for n in removed {
            tree::remove_ref(&mut order, n)?;
        }
    }
    let mut kids = {
        let mut t = target.clone();
        objects::child_array(doc, &mut t, "Kids")?
    };
    for w in widgets {
        let mut w = w.clone();
        // What the field holds is the target's now.
        for key in [
            "T", "FT", "Ff", "TU", "TM", "V", "DV", "Opt", "MaxLen", "TI", "I",
        ] {
            if w.get_dict(key)?.is_some() {
                w.dict_delete(key)?;
            }
        }
        w.dict_put("Parent", target.clone())?;
        kids.array_push(w)?;
    }
    redraw_field(doc, &target)
}

/// Shows a field's value in all its widgets: text and choice fields drawn anew, checkboxes
/// and radio buttons switched to it.
fn redraw_field(doc: &mut PdfDocument, field: &PdfObject) -> Result<()> {
    let first = widgets_of(field)?.into_iter().next();
    let field_kind = match &first {
        Some(w) => kind(w)?,
        None => None,
    };
    match field_kind {
        Some(FieldKind::Text | FieldKind::Combo | FieldKind::List) => {
            super::script::redraw(doc, field)
        }
        Some(FieldKind::Checkbox | FieldKind::Radio) => {
            let mut f = field.clone();
            match name_of(field, "V")? {
                Some(s) if s != b"Off" => super::fill::set_button_state(&mut f, &s, true),
                _ => super::fill::set_button_state(&mut f, b"Off", false),
            }
        }
        _ => Ok(()),
    }
}

/// The field whose full name is `name`.
fn find_field(doc: &PdfDocument, name: &str) -> Result<Option<PdfObject>> {
    let Some(top) = acro_form(doc)?.and_then(|f| f.get_dict("Fields").ok().flatten()) else {
        return Ok(None);
    };
    for root in objects::array_items(&top)? {
        for widget in widgets_of(&root)? {
            let field = field_of(&widget)?;
            if full_name(&field)? == name {
                return Ok(Some(field));
            }
        }
    }
    Ok(None)
}

/// Gives widget `id` on `page` the rectangle `rect` (view space at zoom 1); a new size
/// draws its appearance anew, a move keeps it.
fn set_rect(doc: &mut PdfDocument, page: usize, id: u32, rect: [f64; 4]) -> Result<()> {
    let mut widget = find_widget(doc, page, id)?;
    let page_obj = doc.find_page(i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?)?;
    let geometry = PageGeometry::new(&read_page_boxes(&page_obj)?);
    let [x0, y0, x1, y1] = rect;
    let user = geometry
        .view_rect_to_user(Rect::new(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)))
        .normalized();
    let old = widget
        .get_dict("Rect")?
        .map(|r| objects::rect(&r))
        .transpose()?
        .flatten()
        .map(Rect::normalized);
    widget.dict_put("Rect", objects::rect_array(doc, user)?)?;
    let resized = match old {
        Some(o) => {
            (o.width() - user.width()).abs() > 0.01 || (o.height() - user.height()).abs() > 0.01
        }
        None => true,
    };
    if resized {
        redraw_widgets(doc, page, id)?;
    }
    Ok(())
}

/// Deletes widgets, and the fields (and groups above them) left without any; a field left
/// with one widget is written merged with it again.
fn delete(doc: &mut PdfDocument, widgets: &[(usize, u32)]) -> Result<()> {
    let mut parents = Vec::new();
    for (page, id) in widgets {
        let Ok(widget) = find_widget(doc, *page, *id) else {
            // Gone with another already (listed twice).
            continue;
        };
        if let Some(p) = widget.get_dict("Parent")?
            && widget.get_dict("T")?.is_none()
        {
            parents.push(p);
        }
        let mut page_obj =
            doc.find_page(i32::try_from(*page).map_err(|_| Error::PageOutOfRange(*page))?)?;
        if let Some(mut annots) = page_obj.get_dict("Annots")? {
            tree::remove_ref(&mut annots, *id)?;
            if annots.len()? == 0 {
                page_obj.dict_delete("Annots")?;
            }
        }
        let removed = tree::detach(doc, &widget)?;
        if let Some(form) = acro_form(doc)?
            && let Some(mut order) = form.get_dict("CO")?
        {
            for n in removed {
                tree::remove_ref(&mut order, n)?;
            }
        }
    }
    for p in parents {
        if p.get_dict("Kids")?
            .is_some_and(|k| k.len().unwrap_or(0) == 1)
        {
            tree::merge_single(doc, &p)?;
        }
    }
    Ok(())
}

/// Widget-level keys a duplicate doesn't copy: where it is and what it was drawn as.
const NOT_COPIED: [&str; 6] = ["P", "Parent", "AP", "Rect", "Popup", "StructParent"];

/// Gives the field of widget `id` on `page` a widget on each of `pages`, at the same place
/// on the page as shown.
fn duplicate(
    doc: &mut PdfDocument,
    page: usize,
    id: u32,
    pages: &[usize],
) -> Result<Vec<(usize, u32)>> {
    let widget = find_widget(doc, page, id)?;
    let field = tree::split_field(doc, &field_of(&widget)?)?;
    let widget = find_widget(doc, page, id)?;
    let source_page =
        doc.find_page(i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?)?;
    let source_geometry = PageGeometry::new(&read_page_boxes(&source_page)?);
    let rect = widget
        .get_dict("Rect")?
        .map(|r| objects::rect(&r))
        .transpose()?
        .flatten()
        .ok_or_else(|| Error::InvalidArgument("the field has no rectangle".into()))?;
    let view = source_geometry
        .user_rect_to_view(rect.normalized())
        .normalized();
    let state = name_of(&widget, "AS")?;
    let on = on_states(&widget)?.into_iter().next();
    let widget_kind = kind(&widget)?;
    let mut made = Vec::new();
    let mut targets: Vec<usize> = pages.iter().copied().filter(|p| *p != page).collect();
    targets.sort_unstable();
    targets.dedup();
    for target in targets {
        let index = i32::try_from(target).map_err(|_| Error::PageOutOfRange(target))?;
        if index >= doc.page_count()? {
            return Err(Error::PageOutOfRange(target));
        }
        let mut target_page = doc.find_page(index)?;
        let geometry = PageGeometry::new(&read_page_boxes(&target_page)?);
        let mut copy = doc.new_dict()?;
        for (key, value) in objects::dict_entries(&widget)? {
            let Ok(k) = key.as_name() else { continue };
            let k = String::from_utf8_lossy(&k).into_owned();
            if NOT_COPIED.contains(&k.as_str()) {
                continue;
            }
            copy.dict_put(k.as_str(), value.try_clone()?)?;
        }
        copy.dict_put(
            "Rect",
            objects::rect_array(doc, geometry.view_rect_to_user(view).normalized())?,
        )?;
        copy.dict_put("P", target_page.clone())?;
        copy.dict_put("Parent", field.clone())?;
        let copy = doc.add_object(&copy)?;
        let copy_id = object_number(&copy)?
            .ok_or_else(|| Error::InvalidArgument("the copy is not an object".into()))?;
        let mut annots = objects::child_array(doc, &mut target_page, "Annots")?;
        annots.array_push(copy.clone())?;
        let mut kids = {
            let mut f = field.clone();
            objects::child_array(doc, &mut f, "Kids")?
        };
        kids.array_push(copy.clone())?;
        let mut c = copy.clone();
        match widget_kind {
            Some(FieldKind::Checkbox | FieldKind::Radio) => {
                let on = on.clone().unwrap_or_else(|| b"Yes".to_vec());
                super::appearance::write_button(doc, &mut c, &on)?;
                if let Some(s) = &state {
                    c.dict_put("AS", PdfObject::new_name(&String::from_utf8_lossy(s))?)?;
                }
            }
            Some(FieldKind::Button) => super::appearance::write_shown(doc, &mut c, None)?,
            Some(FieldKind::Signature) if field.get_dict("V")?.is_none() => {
                super::appearance::write_signature(doc, &mut c)?;
            }
            _ => {}
        }
        made.push((target, copy_id));
    }
    if matches!(
        widget_kind,
        Some(FieldKind::Text | FieldKind::Combo | FieldKind::List)
    ) {
        super::script::redraw(doc, &field)?;
    }
    Ok(made)
}

/// Sets `/Tabs` on every page that has widgets (taken out for the order by hand, which is
/// the order of the page's annotations).
fn set_tab_order(doc: &mut PdfDocument, order: TabOrder) -> Result<()> {
    for i in 0..doc.page_count()? {
        let mut page = doc.find_page(i)?;
        let Some(annots) = page.get_dict("Annots")? else {
            continue;
        };
        let has_widgets = objects::array_items(&annots)?
            .iter()
            .any(|a| name_of(a, "Subtype").ok().flatten().as_deref() == Some(b"Widget"));
        if !has_widgets {
            continue;
        }
        let tabs = match order {
            TabOrder::Rows => Some("R"),
            TabOrder::Columns => Some("C"),
            TabOrder::Structure => Some("S"),
            TabOrder::Manual => None,
        };
        let v = tabs.map(PdfObject::new_name).transpose()?;
        put_or_delete(&mut page, "Tabs", v)?;
    }
    Ok(())
}

/// Puts the widgets `ids` of `page` in this order among its annotations, in the places
/// they held, and takes `/Tabs` out so that Tab follows that order.
fn set_page_order(doc: &mut PdfDocument, page: usize, ids: &[u32]) -> Result<()> {
    let mut page_obj =
        doc.find_page(i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))?)?;
    let Some(mut annots) = page_obj.get_dict("Annots")? else {
        return Ok(());
    };
    let items = objects::array_items(&annots)?;
    let numbers: Vec<Option<u32>> = items
        .iter()
        .map(|i| object_number(i).ok().flatten())
        .collect();
    let places: Vec<usize> = numbers
        .iter()
        .enumerate()
        .filter(|(_, n)| n.is_some_and(|n| ids.contains(&n)))
        .map(|(i, _)| i)
        .collect();
    let ordered: Vec<PdfObject> = ids
        .iter()
        .filter_map(|id| {
            numbers
                .iter()
                .position(|n| *n == Some(*id))
                .map(|i| items[i].clone())
        })
        .collect();
    if ordered.len() != places.len() {
        return Err(Error::InvalidArgument(
            "the order names fields that are not on the page".into(),
        ));
    }
    for (place, item) in places.into_iter().zip(ordered) {
        annots.array_put(i32::try_from(place).unwrap_or(0), item)?;
    }
    put_or_delete(&mut page_obj, "Tabs", None)?;
    Ok(())
}
