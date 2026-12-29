//! Opening documents from a file handle that still lets the file be replaced (ADR 0003).
//!
//! MuPDF's own `fz_open_file` keeps the file open without `FILE_SHARE_DELETE` on Windows,
//! so an atomic save cannot rename a new file over the open one. Here the file is opened
//! by Rust with read and delete sharing (no write sharing, so nobody can change the bytes
//! under MuPDF in place), and the shim reads through that handle. After a replace, the
//! handle keeps reading the old file's data until the document is dropped.

use std::ffi::c_int;
use std::fs::{File, OpenOptions};
use std::path::Path;

use mupdf::Context;
use mupdf::pdf::PdfDocument;
use mupdf_sys::{fz_context, pdf_document};

use super::{LectrixError, check};
use crate::error::Result;

unsafe extern "C" {
    fn lectrix_pdf_open_os_handle(
        ctx: *mut fz_context,
        handle: isize,
        limit: i64,
        out: *mut *mut pdf_document,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_pdf_repair(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_pdf_was_repaired(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        repaired: *mut c_int,
        err: *mut LectrixError,
    ) -> c_int;
}

/// Opens `path` for reading so that other programs (and Lectrix's own atomic save) can still
/// rename or delete it, but not write into it.
pub fn open_shared(path: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_DELETE: u32 = 0x4;
        options.share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE);
    }
    options.open(path)
}

/// Releases ownership of the OS handle (Windows `HANDLE` or POSIX file descriptor).
fn into_raw(file: File) -> isize {
    #[cfg(windows)]
    {
        use std::os::windows::io::IntoRawHandle;
        file.into_raw_handle() as isize
    }
    #[cfg(unix)]
    {
        use std::os::unix::io::IntoRawFd;
        file.into_raw_fd() as isize
    }
}

/// Opens a PDF through a share-delete file handle.
pub fn open_pdf_shared(path: &Path) -> Result<PdfDocument> {
    open_limited(path, None)
}

/// Opens the PDF as it was when the file ended at `end`: an incrementally saved file up to
/// an earlier save, such as the one a signature is over. An `end` past the file's reads all
/// of it.
pub fn open_pdf_revision(path: &Path, end: u64) -> Result<PdfDocument> {
    let end = i64::try_from(end)
        .map_err(|_| crate::Error::InvalidArgument("a revision's end past any file's".into()))?;
    open_limited(path, Some(end))
}

fn open_limited(path: &Path, end: Option<i64>) -> Result<PdfDocument> {
    let file = open_shared(path)?;
    // MuPDF seeks to the end it is given, and Linux refuses a seek beyond what its file
    // system can hold, so the end is never past the file's own.
    let limit = match end {
        Some(end) => i64::try_from(file.metadata()?.len()).map_or(end, |len| end.min(len)),
        None => -1,
    };
    let handle = into_raw(file);
    let ctx = Context::get().as_raw_ptr();
    let mut raw: *mut pdf_document = std::ptr::null_mut();
    let mut err = LectrixError::new();
    // SAFETY: `ctx` is this thread's context; `handle` is an owned, open, readable handle
    // whose ownership passes to the shim (it closes it on failure or when the document is
    // dropped); `raw` and `err` are live locals.
    let rc = unsafe { lectrix_pdf_open_os_handle(ctx, handle, limit, &mut raw, &mut err) };
    check(rc, err)?;
    if raw.is_null() {
        return Err(crate::Error::NotPdf);
    }
    // SAFETY: the shim returned a document carrying one reference that we now own, opened
    // with this thread's context.
    Ok(unsafe { PdfDocument::from_raw_owned(raw) })
}

/// Rebuilds `doc`'s cross-reference table from the objects in its file, as MuPDF does by
/// itself when it cannot read the table. For a table that reads without an error but leads
/// nowhere (see `lectrix_pdf_repair` in the shim). Afterwards [`was_repaired`] is true.
pub fn repair(doc: &mut PdfDocument) -> Result<()> {
    let ctx = Context::get().as_raw_ptr();
    let mut err = LectrixError::new();
    // SAFETY: `ctx` is this thread's context; `doc` is mutably borrowed for the call
    // (PdfDocument is not Send, so this is its owning thread), and nothing else holds
    // objects of it yet where this is called (right after opening); `err` is a live local.
    let rc = unsafe { lectrix_pdf_repair(ctx, doc.as_raw_pdf_ptr(), &mut err) };
    check(rc, err)
}

/// True if MuPDF had to repair the file's cross-reference table (such files cannot be
/// saved incrementally; AGENTS.md section 5.4).
pub fn was_repaired(doc: &PdfDocument) -> Result<bool> {
    let ctx = Context::get().as_raw_ptr();
    let mut repaired: c_int = 0;
    let mut err = LectrixError::new();
    // SAFETY: `ctx` is this thread's context; `doc` is alive for the call (PdfDocument is
    // not Send, so this is its owning thread); out-pointers are live locals.
    let rc =
        unsafe { lectrix_pdf_was_repaired(ctx, doc.as_raw_pdf_ptr(), &mut repaired, &mut err) };
    check(rc, err)?;
    Ok(repaired != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save::{SaveKind, save_atomic};
    use crate::testgen::{SampleSpec, sample_document};

    fn out_dir() -> std::path::PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-output/pdf-core/ffi-stream");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn an_earlier_revision_opens_as_it_was_and_shares_its_objects_places() {
        use crate::ffi::object_place;

        let path = out_dir().join("revisions.pdf");
        let doc = sample_document(&SampleSpec::default()).unwrap();
        save_atomic(&doc, SaveKind::Full, None, &path).unwrap();
        let end = std::fs::metadata(&path).unwrap().len();
        let mut doc = open_pdf_shared(&path).unwrap();
        let page = doc.find_page(0).unwrap();
        let num = page.as_indirect().unwrap();
        let mut value = page.resolve().unwrap().unwrap();
        value
            .dict_put("Rotate", mupdf::pdf::PdfObject::new_int(90).unwrap())
            .unwrap();
        let added = doc.add_object(&doc.new_dict().unwrap()).unwrap();
        let added = added.as_indirect().unwrap();
        doc.catalog()
            .unwrap()
            .dict_put("LectrixTest", doc.new_indirect(added, 0).unwrap())
            .unwrap();
        save_atomic(&doc, SaveKind::Incremental, Some(&path), &path).unwrap();
        assert!(std::fs::metadata(&path).unwrap().len() > end);

        let old = open_pdf_revision(&path, end).unwrap();
        let new = open_pdf_shared(&path).unwrap();
        let rotation = |doc: &PdfDocument| {
            let rotate = doc.find_page(0).unwrap().get_dict("Rotate").unwrap();
            rotate.map_or(0, |r| r.as_int().unwrap())
        };
        assert_eq!((rotation(&old), rotation(&new)), (0, 90));
        assert!(!was_repaired(&old).unwrap());

        // What was changed is at another place, and what wasn't at the same one.
        let same = |num| object_place(&old, num).unwrap() == object_place(&new, num).unwrap();
        assert!(!same(num));
        let content = page
            .get_dict("Contents")
            .unwrap()
            .unwrap()
            .as_indirect()
            .unwrap();
        assert!(same(content));
        assert!(!same(added), "not in the earlier revision");
        assert!(object_place(&new, content).unwrap().container().is_none());
        // A number no object has is no error, however large.
        object_place(&new, i32::MAX).unwrap();
        object_place(&new, -1).unwrap();

        // An end past the file's reads all of it; one in the middle of it is no document.
        assert_eq!(
            rotation(&open_pdf_revision(&path, u64::MAX / 4).unwrap()),
            90
        );
        assert!(open_pdf_revision(&path, 0).is_err());
        assert!(open_pdf_revision(&path, u64::MAX).is_err());
    }

    #[test]
    fn opens_and_reads_pages() {
        let path = out_dir().join("open.pdf");
        let doc = sample_document(&SampleSpec {
            pages: 4,
            ..SampleSpec::default()
        })
        .unwrap();
        save_atomic(&doc, SaveKind::Full, None, &path).unwrap();

        let opened = open_pdf_shared(&path).unwrap();
        assert_eq!(opened.page_count().unwrap(), 4);
        assert!(!was_repaired(&opened).unwrap());
        let text = opened
            .load_page(3)
            .unwrap()
            .to_text_page(mupdf::TextPageFlags::empty())
            .unwrap()
            .to_text()
            .unwrap();
        assert!(text.contains("Page 4"), "{text}");
    }

    #[test]
    fn open_file_can_be_replaced_and_still_read() {
        let dir = out_dir();
        let path = dir.join("replace.pdf");
        let first = sample_document(&SampleSpec {
            pages: 2,
            ..SampleSpec::default()
        })
        .unwrap();
        save_atomic(&first, SaveKind::Full, None, &path).unwrap();
        let opened = open_pdf_shared(&path).unwrap();

        // Replace the open file by rename, as an atomic save does.
        let second = sample_document(&SampleSpec {
            pages: 5,
            ..SampleSpec::default()
        })
        .unwrap();
        save_atomic(&second, SaveKind::Full, None, &path).unwrap();

        // The open document still reads the old bytes; the file on disk is the new one.
        assert_eq!(opened.page_count().unwrap(), 2);
        assert!(opened.load_page(1).is_ok());
        drop(opened);
        assert_eq!(open_pdf_shared(&path).unwrap().page_count().unwrap(), 5);
    }

    #[test]
    fn rejects_non_pdf_and_missing_files() {
        let dir = out_dir();
        let junk = dir.join("junk.pdf");
        std::fs::write(&junk, b"this is not a pdf").unwrap();
        assert!(open_pdf_shared(&junk).is_err());
        assert!(open_pdf_shared(&dir.join("missing.pdf")).is_err());
    }
}
