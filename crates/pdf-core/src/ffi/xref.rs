//! Keeping the trailer's /Size true after undo (see `lectrix_pdf_trim_unused_objects` in
//! the shim).

use std::ffi::c_int;

use mupdf::Context;
use mupdf::pdf::PdfDocument;
use mupdf_sys::{fz_context, pdf_document};

use super::{LectrixError, check};
use crate::error::Result;

unsafe extern "C" {
    fn lectrix_pdf_object_place(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        num: c_int,
        kind: *mut c_int,
        r#gen: *mut c_int,
        offset: *mut i64,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_pdf_trim_unused_objects(doc: *mut pdf_document) -> c_int;
}

/// Drops the never-used object numbers an undone step left at the end of `doc`'s edit
/// section, so an incremental save writes a /Size that matches the file. Changes nothing
/// in the document's content or history. Returns how many were dropped.
pub fn trim_unused_objects(doc: &PdfDocument) -> usize {
    // SAFETY: `doc` is a live document owned by this thread (PdfDocument is not Send), and
    // no MuPDF call is in progress on it. The shim calls no MuPDF function (nothing can
    // throw); it only shortens the edit section's length over entries that hold nothing,
    // which MuPDF regrows on demand. It takes a mutable pointer, as the crate's own
    // `save_with_options` does from `&self`.
    let dropped = unsafe { lectrix_pdf_trim_unused_objects(doc.as_raw_pdf_ptr()) };
    usize::try_from(dropped).unwrap_or(0)
}

/// Where an object is in the file, as its cross-reference entry says. Two revisions of a
/// file with the same place for an object have the same object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectPlace {
    /// `n` in the file itself, `o` in an object stream, `f` free, 0 without an entry.
    kind: i32,
    generation: i32,
    /// The offset in the file, or the object stream's number.
    pub offset: i64,
}

impl ObjectPlace {
    /// The object stream that holds the object, if one does.
    pub fn container(&self) -> Option<i32> {
        (self.kind == i32::from(b'o'))
            .then(|| i32::try_from(self.offset).ok())
            .flatten()
    }
}

/// Where object `num` of `doc` is.
pub fn object_place(doc: &PdfDocument, num: i32) -> Result<ObjectPlace> {
    let ctx = Context::get().as_raw_ptr();
    let mut place = ObjectPlace {
        kind: 0,
        generation: 0,
        offset: 0,
    };
    let mut err = LectrixError::new();
    // SAFETY: `ctx` is this thread's context; `doc` is alive for the call and owned by this
    // thread (PdfDocument is not Send); the out-pointers are live locals. The shim checks
    // that `num` is within the table and changes nothing.
    let rc = unsafe {
        lectrix_pdf_object_place(
            ctx,
            doc.as_raw_pdf_ptr(),
            num,
            &mut place.kind,
            &mut place.generation,
            &mut place.offset,
            &mut err,
        )
    };
    check(rc, err)?;
    Ok(place)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::Journal;
    use crate::testgen::{SampleSpec, sample_document};
    use mupdf::pdf::PdfObject;

    fn add_objects(doc: &mut PdfDocument, n: usize) -> Vec<i32> {
        doc.begin_operation("Add objects").unwrap();
        let mut nums = Vec::new();
        for i in 0..n {
            let obj = doc
                .add_object(&PdfObject::new_int(i32::try_from(i).unwrap()).unwrap())
                .unwrap();
            nums.push(obj.as_indirect().unwrap());
        }
        // Referenced from the catalog, so the objects are part of the document.
        let mut list = doc.new_array().unwrap();
        for &num in &nums {
            list.array_push(doc.new_indirect(num, 0).unwrap()).unwrap();
        }
        doc.catalog()
            .unwrap()
            .dict_put("LectrixTest", list)
            .unwrap();
        doc.end_operation().unwrap();
        nums
    }

    #[test]
    fn trims_what_undo_left_and_redo_still_works() {
        let mut doc = sample_document(&SampleSpec::default()).unwrap();
        Journal::new(&mut doc).enable().unwrap();
        assert_eq!(trim_unused_objects(&doc), 0, "no edits, nothing to trim");

        let before = doc.count_objects().unwrap();
        let nums = add_objects(&mut doc, 3);
        assert_eq!(trim_unused_objects(&doc), 0, "the new objects are in use");
        Journal::new(&mut doc).undo().unwrap();
        assert_eq!(trim_unused_objects(&doc), 3);
        assert_eq!(doc.count_objects().unwrap(), before);
        assert_eq!(trim_unused_objects(&doc), 0);

        // Redo brings the objects back under their own numbers.
        Journal::new(&mut doc).redo().unwrap();
        for (i, &num) in nums.iter().enumerate() {
            let obj = doc
                .new_indirect(num, 0)
                .unwrap()
                .resolve()
                .unwrap()
                .unwrap();
            assert_eq!(obj.as_int().unwrap(), i32::try_from(i).unwrap());
        }

        // A new step after an undo and a trim numbers its objects from the trimmed end.
        Journal::new(&mut doc).undo().unwrap();
        trim_unused_objects(&doc);
        let again = add_objects(&mut doc, 1);
        assert_eq!(u32::try_from(again[0]).unwrap(), before);
    }
}
