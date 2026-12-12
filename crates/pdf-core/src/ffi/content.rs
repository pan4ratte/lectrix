//! A page's content stream, looked at as MuPDF interprets it.

use std::ffi::c_int;

use mupdf::Context;
use mupdf::pdf::{PdfDocument, PdfObject};
use mupdf_sys::{fz_context, pdf_document, pdf_obj};

use super::{LectrixError, check};
use crate::error::Result;

unsafe extern "C" {
    fn lectrix_pdf_count_q_balance(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        res: *mut pdf_obj,
        contents: *mut pdf_obj,
        prepend: *mut c_int,
        append: *mut c_int,
        err: *mut LectrixError,
    ) -> c_int;
}

/// How many `q` must come before `contents` (a page's `/Contents`: a stream or an array of
/// them, drawn with `resources`) and how many `Q` after, so that what is drawn after them
/// starts from the page's initial graphics state: MuPDF's `pdf_count_q_balance`. Contents
/// that leave no state changed outside a `q … Q` need none.
pub fn q_balance(
    doc: &PdfDocument,
    resources: &PdfObject,
    contents: &PdfObject,
) -> Result<(usize, usize)> {
    let ctx = Context::get().as_raw_ptr();
    let mut prepend: c_int = 0;
    let mut append: c_int = 0;
    let mut err = LectrixError::new();
    // SAFETY: `ctx` is this thread's context; `doc`, `resources` and `contents` are live
    // objects of a document owned by this thread (PdfDocument is not Send), only read;
    // `prepend`, `append` and `err` are live locals.
    let rc = unsafe {
        lectrix_pdf_count_q_balance(
            ctx,
            doc.as_raw_pdf_ptr(),
            resources.as_raw_ptr(),
            contents.as_raw_ptr(),
            &mut prepend,
            &mut append,
            &mut err,
        )
    };
    check(rc, err)?;
    Ok((
        usize::try_from(prepend).unwrap_or(0),
        usize::try_from(append).unwrap_or(0),
    ))
}

#[cfg(test)]
mod tests {
    use mupdf::Buffer;

    use super::*;

    fn balance(content: &[u8]) -> (usize, usize) {
        let mut doc = PdfDocument::new();
        let resources = doc.new_dict().unwrap();
        let stream = doc
            .add_stream(&Buffer::from_copied_bytes(content).unwrap(), None, false)
            .unwrap();
        q_balance(&doc, &resources, &stream).unwrap()
    }

    #[test]
    fn counts_what_a_page_leaves_open_or_closes_too_often() {
        // Balanced, every change inside q … Q: nothing needed.
        assert_eq!(balance(b"q 1 0 0 1 5 5 cm Q"), (0, 0));
        // A q left open: one Q after it (and the cm outside any q asks for one more level).
        let (pre, post) = balance(b"q 2 0 0 2 0 0 cm");
        assert_eq!(post, pre + 1);
        // A change outside any q: one level around everything.
        assert_eq!(balance(b"1 0 0 RG"), (1, 1));
        // A Q too many: a q before it.
        let (pre, _) = balance(b"Q");
        assert!(pre >= 1);
    }
}
