//! XFA forms (section 6.15). A hybrid form has AcroForm fields and an XFA version of the
//! same form (`/AcroForm /XFA`); Acrobat shows the XFA version, so values filled into the
//! fields would not show there. Lectrix takes the XFA version out at the first change of a
//! field, in the same undo step, and says so once (the user's decision, ADR 0038). A
//! dynamic form has only the XFA version (its pages are a placeholder): Lectrix can't show
//! or fill it, and says so in a banner.

use mupdf::pdf::PdfDocument;

use super::acro_form;
use crate::error::Result;
use crate::objects;

/// Whether, and how, a document is an XFA form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum XfaForm {
    #[default]
    None,
    /// AcroForm fields beside the XFA version.
    Hybrid,
    /// The XFA version alone: no fields, or the document asks to be laid out from XFA
    /// (`/NeedsRendering`).
    Dynamic,
}

/// What kind of XFA form `doc` is.
pub fn xfa_form(doc: &PdfDocument) -> Result<XfaForm> {
    let Some(form) = acro_form(doc)? else {
        return Ok(XfaForm::None);
    };
    match form.get_dict("XFA")? {
        Some(x) if x.is_array()? || x.is_stream()? => {}
        _ => return Ok(XfaForm::None),
    }
    let needs_rendering = match doc.catalog()?.get_dict("NeedsRendering")? {
        Some(v) if v.is_bool()? => v.as_bool()?,
        _ => false,
    };
    let has_fields = match form.get_dict("Fields")? {
        Some(f) if f.is_array()? => !objects::array_items(&f)?.is_empty(),
        _ => false,
    };
    Ok(if needs_rendering || !has_fields {
        XfaForm::Dynamic
    } else {
        XfaForm::Hybrid
    })
}

/// Takes the XFA version out of a hybrid form, so every reader shows the AcroForm fields.
/// Returns true if there was one to take out. A dynamic form is left as it is.
pub fn remove_from_hybrid(doc: &mut PdfDocument) -> Result<bool> {
    if xfa_form(doc)? != XfaForm::Hybrid {
        return Ok(false);
    }
    if let Some(mut form) = acro_form(doc)? {
        form.dict_delete("XFA")?;
        return Ok(true);
    }
    Ok(false)
}
