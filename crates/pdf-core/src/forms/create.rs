//! Making fields (Prepare form, ADR 0040), written as Acrobat writes them: field and widget
//! merged when there is one widget, a radio button group a field with its buttons as
//! `/Kids`; each widget with `/Rect`, `/P`, `/F 4`, `/MK`, `/BS`, `/DA`, and an appearance
//! from Lectrix's writer.

use mupdf::pdf::{PdfDocument, PdfObject};

use super::design::{FieldProps, find_widget};
use super::edit::{FieldEdit, apply_edits, redraw_widgets};
use super::format::FieldFormat;
use super::tree::{self, Names};
use super::{FieldKind, ff, field_of, object_number};
use crate::error::{Error, Result};
use crate::geometry::{PageGeometry, Rect, read_page_boxes};
use crate::objects;

/// What kind of field to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewKind {
    Text,
    /// A text field with a date format.
    Date,
    Checkbox,
    Radio,
    Combo,
    List,
    Button,
    Signature,
}

impl NewKind {
    /// The name new fields of this kind are numbered from, as Acrobat names them.
    pub fn base_name(self) -> &'static str {
        match self {
            NewKind::Text => "Text",
            NewKind::Date => "Date",
            NewKind::Checkbox => "Check Box",
            NewKind::Radio => "Group",
            NewKind::Combo => "Dropdown",
            NewKind::List => "List Box",
            NewKind::Button => "Button",
            NewKind::Signature => "Signature",
        }
    }

    /// The words for an undo step ("Add text field").
    pub fn label(self) -> &'static str {
        match self {
            NewKind::Text => "text field",
            NewKind::Date => "date field",
            NewKind::Checkbox => "checkbox",
            NewKind::Radio => "radio button",
            NewKind::Combo => "dropdown",
            NewKind::List => "list box",
            NewKind::Button => "button",
            NewKind::Signature => "signature field",
        }
    }

    /// The kind a field of this kind is read back as.
    pub fn kind(self) -> FieldKind {
        match self {
            NewKind::Text | NewKind::Date => FieldKind::Text,
            NewKind::Checkbox => FieldKind::Checkbox,
            NewKind::Radio => FieldKind::Radio,
            NewKind::Combo => FieldKind::Combo,
            NewKind::List => FieldKind::List,
            NewKind::Button => FieldKind::Button,
            NewKind::Signature => FieldKind::Signature,
        }
    }

    /// The kind to make a copy of a field of `kind` as.
    pub fn of(kind: FieldKind, date: bool) -> NewKind {
        match kind {
            FieldKind::Text if date => NewKind::Date,
            FieldKind::Text => NewKind::Text,
            FieldKind::Checkbox => NewKind::Checkbox,
            FieldKind::Radio => NewKind::Radio,
            FieldKind::Combo => NewKind::Combo,
            FieldKind::List => NewKind::List,
            FieldKind::Button => NewKind::Button,
            FieldKind::Signature => NewKind::Signature,
        }
    }
}

/// The date format a new date field has.
pub const DEFAULT_DATE_FORMAT: &str = "mm/dd/yyyy";

/// A field to make.
#[derive(Debug, Clone, PartialEq)]
pub struct NewField {
    pub page: usize,
    pub kind: NewKind,
    /// `[x0, y0, x1, y1]` in view space at zoom 1.
    pub rect: [f64; 4],
    /// Its name; taken already, the next free one ("Text1" gives "Text2"). `None`: the
    /// kind's next ("Text3"). A radio button joining a group takes the group's.
    pub name: Option<String>,
    /// A radio button: the group (a widget of it, page and id) it joins.
    pub join: Option<(usize, u32)>,
    /// Properties copied from another field (paste, copies); `None`: the kind's defaults.
    pub props: Option<FieldProps>,
}

/// Makes `field` and returns its widget's object number.
pub fn create(doc: &mut PdfDocument, field: &NewField) -> Result<u32> {
    let page_no = i32::try_from(field.page).map_err(|_| Error::PageOutOfRange(field.page))?;
    if page_no >= doc.page_count()? {
        return Err(Error::PageOutOfRange(field.page));
    }
    let [x0, y0, x1, y1] = field.rect;
    if ![x0, y0, x1, y1].iter().all(|v| v.is_finite())
        || (x1 - x0).abs() < 1.0
        || (y1 - y0).abs() < 1.0
    {
        return Err(Error::InvalidArgument(
            "a field needs a size of at least a point".into(),
        ));
    }
    tree::ensure_form(doc)?;
    let mut page = doc.find_page(page_no)?;
    let geometry = PageGeometry::new(&read_page_boxes(&page)?);
    let rect = geometry
        .view_rect_to_user(Rect::new(x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)))
        .normalized();

    let mut widget = doc.new_dict()?;
    widget.dict_put("Type", PdfObject::new_name("Annot")?)?;
    widget.dict_put("Subtype", PdfObject::new_name("Widget")?)?;
    widget.dict_put("Rect", objects::rect_array(doc, rect)?)?;
    widget.dict_put("P", page.clone())?;
    widget.dict_put("F", PdfObject::new_int(4)?)?;
    let mut bs = doc.new_dict()?;
    bs.dict_put("W", PdfObject::new_int(1)?)?;
    bs.dict_put("S", PdfObject::new_name("S")?)?;
    widget.dict_put("BS", bs)?;
    let mut mk = doc.new_dict()?;
    // Text reads upright on a turned page, as Acrobat makes fields there.
    if geometry.rotation != 0 {
        mk.dict_put("R", PdfObject::new_int(geometry.rotation)?)?;
    }
    let black = || objects::real_array(doc, &[0.0]);
    let da = match field.kind {
        NewKind::Checkbox | NewKind::Radio => "/ZaDb 0 Tf 0 g",
        _ => "/Helv 0 Tf 0 g",
    };
    widget.dict_put("DA", PdfObject::new_string(da)?)?;
    let (ft, ff_bits) = match field.kind {
        NewKind::Text | NewKind::Date => ("Tx", 0),
        NewKind::Checkbox => ("Btn", 0),
        NewKind::Radio => ("Btn", ff::RADIO | ff::NO_TOGGLE_TO_OFF),
        NewKind::Combo => ("Ch", ff::COMBO),
        NewKind::List => ("Ch", 0),
        NewKind::Button => ("Btn", ff::PUSH_BUTTON),
        NewKind::Signature => ("Sig", 0),
    };
    match field.kind {
        NewKind::Checkbox => {
            mk.dict_put("BC", black()?)?;
            mk.dict_put("CA", PdfObject::new_string("4")?)?;
        }
        NewKind::Radio => {
            mk.dict_put("BC", black()?)?;
            mk.dict_put("CA", PdfObject::new_string("l")?)?;
        }
        NewKind::Button => {
            mk.dict_put("BC", black()?)?;
            mk.dict_put("BG", objects::real_array(doc, &[0.75293])?)?;
            mk.dict_put("CA", PdfObject::new_string("")?)?;
            if let Some(mut bs) = widget.get_dict("BS")? {
                bs.dict_put("S", PdfObject::new_name("B")?)?;
            }
            widget.dict_put("H", PdfObject::new_name("P")?)?;
        }
        _ => {}
    }
    widget.dict_put("MK", mk)?;
    if matches!(
        field.kind,
        NewKind::Text | NewKind::Date | NewKind::Combo | NewKind::List
    ) {
        widget.dict_put("Q", PdfObject::new_int(0)?)?;
    }
    if matches!(field.kind, NewKind::Combo | NewKind::List) {
        widget.dict_put("Opt", doc.new_array()?)?;
    }
    if matches!(field.kind, NewKind::Checkbox | NewKind::Radio) {
        widget.dict_put("AS", PdfObject::new_name("Off")?)?;
    }
    let widget = doc.add_object(&widget)?;
    let id = object_number(&widget)?
        .ok_or_else(|| Error::InvalidArgument("the new field is not an object".into()))?;
    let mut annots = objects::child_array(doc, &mut page, "Annots")?;
    annots.array_push(widget.clone())?;

    let names = Names::read(doc)?;
    // A radio button joins its group, or starts one as the group's first button.
    if field.kind == NewKind::Radio {
        let group = match field.join {
            Some((p, w)) => {
                let other = find_widget(doc, p, w)?;
                if super::kind(&other)? != Some(FieldKind::Radio) {
                    return Err(Error::InvalidArgument(
                        "a radio button joins only a group of radio buttons".into(),
                    ));
                }
                field_of(&other)?
            }
            None => {
                let name = match field
                    .name
                    .as_deref()
                    .or_else(|| field.props.as_ref().map(|_| NewKind::Radio.base_name()))
                {
                    Some(n) => {
                        tree::check_name(n)?;
                        names.free(n)
                    }
                    None => names.numbered(NewKind::Radio.base_name()),
                };
                let mut group = doc.new_dict()?;
                group.dict_put("FT", PdfObject::new_name("Btn")?)?;
                group.dict_put("Ff", PdfObject::new_int(ff_bits)?)?;
                group.dict_put("Kids", doc.new_array()?)?;
                let group = doc.add_object(&group)?;
                tree::attach(doc, &group, &name)?;
                group
            }
        };
        let mut kids = {
            let mut g = group.clone();
            objects::child_array(doc, &mut g, "Kids")?
        };
        kids.array_push(widget.clone())?;
        let mut w = widget.clone();
        w.dict_put("Parent", group.clone())?;
        // Each button its own choice: "Choice1", "Choice2"… within the group.
        let taken: Vec<String> = super::widgets_of(&group)?
            .iter()
            .filter(|k| object_number(k).ok().flatten() != Some(id))
            .flat_map(|k| super::on_states(k).unwrap_or_default())
            .map(|s| String::from_utf8_lossy(&s).into_owned())
            .collect();
        let mut n = taken.len() + 1;
        let choice = loop {
            let c = format!("Choice{n}");
            if !taken.contains(&c) {
                break c;
            }
            n += 1;
        };
        super::appearance::write_button(doc, &mut w, choice.as_bytes())?;
    } else {
        let name = match &field.name {
            Some(n) => {
                tree::check_name(n)?;
                names.free(n)
            }
            None => names.numbered(field.kind.base_name()),
        };
        let mut w = widget.clone();
        w.dict_put("FT", PdfObject::new_name(ft)?)?;
        if ff_bits != 0 {
            w.dict_put("Ff", PdfObject::new_int(ff_bits)?)?;
        }
        tree::attach(doc, &widget, &name)?;
        if field.kind == NewKind::Checkbox {
            super::appearance::write_button(doc, &mut w, b"Yes")?;
        }
        if field.kind == NewKind::Date {
            apply_edits(
                doc,
                field.page,
                id,
                &[FieldEdit::Format(FieldFormat::Date(
                    DEFAULT_DATE_FORMAT.into(),
                ))],
            )?;
        }
    }
    match &field.props {
        Some(props) => {
            let edits = super::edit::edits_of(props, field.kind.kind());
            apply_edits(doc, field.page, id, &edits)?;
        }
        None => redraw_widgets(doc, field.page, id)?,
    }
    Ok(id)
}
