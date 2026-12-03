//! Font calls for the appearances of form fields (ADR 0038) that the crate does not wrap.

use std::ffi::{c_float, c_int, c_ushort};

use mupdf::Context;
use mupdf::pdf::{PdfDocument, PdfObject};
use mupdf_sys::{fz_context, pdf_document, pdf_obj};

use super::{LectrixError, check};
use crate::error::Result;

unsafe extern "C" {
    fn lectrix_pdf_simple_font_map(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        font: *mut pdf_obj,
        simple: *mut c_int,
        ucs: *mut c_ushort,
        widths: *mut c_float,
        err: *mut LectrixError,
    ) -> c_int;
}

/// What a simple font draws for each one-byte code, as MuPDF reads (and renders) it.
#[derive(Debug, Clone)]
pub struct SimpleFontMap {
    /// The character of each code; `None` where the font has none (or an embedded font
    /// lacks the glyph).
    pub chars: Vec<Option<char>>,
    /// The advance of each code, in ems.
    pub widths: Vec<f64>,
}

/// The map of `font`, a font dictionary of `doc`; `None` for a font that is not a simple
/// one (Type0, Type3).
pub fn simple_font_map(doc: &PdfDocument, font: &PdfObject) -> Result<Option<SimpleFontMap>> {
    let ctx = Context::get().as_raw_ptr();
    let mut simple: c_int = 0;
    let mut ucs = [0 as c_ushort; 256];
    let mut widths = [0 as c_float; 256];
    let mut err = LectrixError::new();
    // SAFETY: `ctx` is this thread's context; `doc` and `font` are live and belong to
    // this thread (neither is Send) and are only read; `ucs` and `widths` hold 256
    // elements, as the shim writes; `simple` and `err` are live locals.
    let rc = unsafe {
        lectrix_pdf_simple_font_map(
            ctx,
            doc.as_raw_pdf_ptr(),
            font.as_raw_ptr(),
            &mut simple,
            ucs.as_mut_ptr(),
            widths.as_mut_ptr(),
            &mut err,
        )
    };
    check(rc, err)?;
    if simple == 0 {
        return Ok(None);
    }
    Ok(Some(SimpleFontMap {
        chars: ucs
            .iter()
            .map(|&u| char::from_u32(u32::from(u)).filter(|_| u != 0))
            .collect(),
        widths: widths.iter().map(|&w| f64::from(w) / 1000.0).collect(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helvetica_maps_win_ansi_codes() {
        let doc = PdfDocument::new();
        let mut font = doc.new_dict().unwrap();
        font.dict_put("Type", PdfObject::new_name("Font").unwrap())
            .unwrap();
        font.dict_put("Subtype", PdfObject::new_name("Type1").unwrap())
            .unwrap();
        font.dict_put("BaseFont", PdfObject::new_name("Helvetica").unwrap())
            .unwrap();
        font.dict_put("Encoding", PdfObject::new_name("WinAnsiEncoding").unwrap())
            .unwrap();
        let map = simple_font_map(&doc, &font).unwrap().unwrap();
        assert_eq!(map.chars[b'A' as usize], Some('A'));
        assert_eq!(map.chars[0x80], Some('€'));
        assert_eq!(map.chars[0xE9], Some('é'));
        // Helvetica's A is 667/1000 em wide.
        assert!((map.widths[b'A' as usize] - 0.667).abs() < 1e-6);

        let mut type0 = doc.new_dict().unwrap();
        type0
            .dict_put("Subtype", PdfObject::new_name("Type0").unwrap())
            .unwrap();
        assert!(simple_font_map(&doc, &type0).unwrap().is_none());
    }
}
