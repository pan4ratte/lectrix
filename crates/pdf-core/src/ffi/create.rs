//! The calls into MuPDF behind making pictures into pages (`create.c`; Create PDF, section
//! 6.16, ADR 0047): what kind of picture a file is and how many pages it has, a page of it
//! loaded with its size, resolution and orientation, and a new page that draws it.

use std::ffi::{c_float, c_int, c_uchar};

use mupdf::Context;
use mupdf::pdf::PdfDocument;
use mupdf_sys::{fz_context, fz_image, pdf_document};

use super::{LectrixError, check};
use crate::error::{Error, Result};

#[repr(C)]
#[derive(Default)]
struct RawFacts {
    w: c_int,
    h: c_int,
    xres: c_int,
    yres: c_int,
    orientation: c_int,
    orient: [c_float; 6],
}

unsafe extern "C" {
    fn lectrix_picture_count(
        ctx: *mut fz_context,
        data: *const c_uchar,
        len: usize,
        format: *mut c_int,
        count: *mut c_int,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_picture_load(
        ctx: *mut fz_context,
        data: *const c_uchar,
        len: usize,
        index: c_int,
        out: *mut *mut fz_image,
        facts: *mut RawFacts,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_picture_add_page(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        image: *mut fz_image,
        w: c_float,
        h: c_float,
        m: *const c_float,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_image_drop(ctx: *mut fz_context, image: *mut fz_image);
}

/// MuPDF's kinds of picture (`enum fz_image_type`), as far as files are concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureFormat {
    Bmp,
    Gif,
    Jbig2,
    Jpeg,
    Jpeg2000,
    JpegXr,
    Png,
    Pnm,
    Psd,
    Tiff,
}

impl PictureFormat {
    fn of(raw: c_int) -> Option<PictureFormat> {
        // The values of `enum fz_image_type` (fitz/compressed-buffer.h).
        use mupdf_sys::*;
        let raw = raw as u32;
        Some(match raw {
            r if r == FZ_IMAGE_BMP as u32 => PictureFormat::Bmp,
            r if r == FZ_IMAGE_GIF as u32 => PictureFormat::Gif,
            r if r == FZ_IMAGE_JBIG2 as u32 => PictureFormat::Jbig2,
            r if r == FZ_IMAGE_JPEG as u32 => PictureFormat::Jpeg,
            r if r == FZ_IMAGE_JPX as u32 => PictureFormat::Jpeg2000,
            r if r == FZ_IMAGE_JXR as u32 => PictureFormat::JpegXr,
            r if r == FZ_IMAGE_PNG as u32 => PictureFormat::Png,
            r if r == FZ_IMAGE_PNM as u32 => PictureFormat::Pnm,
            r if r == FZ_IMAGE_PSD as u32 => PictureFormat::Psd,
            r if r == FZ_IMAGE_TIFF as u32 => PictureFormat::Tiff,
            _ => return None,
        })
    }
}

/// The kind of picture `data` is and how many pages it has; `None` for a file MuPDF does
/// not take for a picture.
pub fn picture_count(data: &[u8]) -> Result<Option<(PictureFormat, usize)>> {
    let ctx = Context::get().as_raw_ptr();
    let (mut format, mut count) = (0, 0);
    let mut err = LectrixError::new();
    // SAFETY: `ctx` is this thread's context; `data` is a live slice of `data.len()` bytes,
    // only read; the outputs are live locals.
    let rc = unsafe {
        lectrix_picture_count(
            ctx,
            data.as_ptr(),
            data.len(),
            &mut format,
            &mut count,
            &mut err,
        )
    };
    check(rc, err)?;
    Ok(PictureFormat::of(format).map(|f| (f, usize::try_from(count).unwrap_or(0))))
}

/// What a picture's page is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PictureFacts {
    pub width: u32,
    pub height: u32,
    /// The resolution MuPDF gives it, dots per inch: its own, or MuPDF's default.
    pub xres: u32,
    pub yres: u32,
    /// Turned a quarter (its width and height swap when it is shown upright).
    pub quarter_turned: bool,
    /// MuPDF's matrix that shows it upright, on the unit square with y down.
    pub orient: [f32; 6],
}

/// A page of a picture file, loaded by MuPDF.
pub struct Picture {
    ptr: *mut fz_image,
    pub facts: PictureFacts,
}

impl Picture {
    /// Loads page `index` (0-based) of the picture in `data`.
    pub fn load(data: &[u8], index: usize) -> Result<Picture> {
        let ctx = Context::get().as_raw_ptr();
        let index = c_int::try_from(index)
            .map_err(|_| Error::InvalidArgument("no such page in the picture".into()))?;
        let mut out = std::ptr::null_mut();
        let mut raw = RawFacts::default();
        let mut err = LectrixError::new();
        // SAFETY: `ctx` is this thread's context; `data` is only read, and copied by MuPDF
        // where the image keeps it; the outputs are live locals.
        let rc = unsafe {
            lectrix_picture_load(
                ctx,
                data.as_ptr(),
                data.len(),
                index,
                &mut out,
                &mut raw,
                &mut err,
            )
        };
        check(rc, err)?;
        if out.is_null() {
            return Err(Error::InvalidArgument(
                "the picture could not be read".into(),
            ));
        }
        let positive = |v: c_int| u32::try_from(v).unwrap_or(0);
        Ok(Picture {
            ptr: out,
            facts: PictureFacts {
                width: positive(raw.w),
                height: positive(raw.h),
                xres: positive(raw.xres).max(1),
                yres: positive(raw.yres).max(1),
                // MuPDF's 2, 4, 6 and 8 turn a quarter (fz_image_orientation).
                quarter_turned: raw.orientation >= 2 && raw.orientation % 2 == 0,
                orient: raw.orient,
            },
        })
    }

    /// Adds a page of `width` x `height` points at the end of `doc` that draws the picture
    /// with `matrix` (PDF user space, from the image's unit square).
    pub fn add_page(
        &self,
        doc: &mut PdfDocument,
        width: f32,
        height: f32,
        matrix: [f32; 6],
    ) -> Result<()> {
        let ctx = Context::get().as_raw_ptr();
        let mut err = LectrixError::new();
        // SAFETY: `ctx` is this thread's context and `doc` belongs to this thread; the
        // image is alive while `self` is; `matrix` has the six numbers the shim reads.
        let rc = unsafe {
            lectrix_picture_add_page(
                ctx,
                doc.as_raw_pdf_ptr(),
                self.ptr,
                width,
                height,
                matrix.as_ptr(),
                &mut err,
            )
        };
        check(rc, err)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: `ptr` is the image `lectrix_picture_load` gave this wrapper, dropped
        // once, with this thread's context.
        unsafe { lectrix_image_drop(Context::get().as_raw_ptr(), self.ptr) }
    }
}
