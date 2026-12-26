//! Thin safe wrappers over MuPDF APIs the `mupdf` crate does not cover.
//!
//! Each call goes through the C shim in `shim.c`, which catches MuPDF's longjmp-based
//! errors before they can reach Rust frames.

mod aes;
mod annot;
pub mod compress;
mod content;
pub mod create;
mod crypt;
pub mod ebook;
pub mod forms;
pub mod images;
mod journal;
mod objects;
pub mod scripts;
mod snapshot;
mod story;
mod stream;
mod xref;

pub use aes::aes_cbc;
pub use annot::{request_appearance, run_annotation, run_page_for_print, run_page_skipping};
pub use content::q_balance;
pub use crypt::{CryptInfo, crypt_info, file_facts};
pub use journal::{Journal, JournalState};
pub use objects::{is_incremental, set_new_stream};
pub use snapshot::{has_unsaved_changes, save_incremental, save_snapshot};
pub use story::write_html_pdf;
pub use stream::{open_pdf_revision, open_pdf_shared, open_shared, repair, was_repaired};
pub use xref::{ObjectPlace, object_place, trim_unused_objects};

use std::ffi::{CStr, c_char};

use crate::error::{Error, Result};

#[repr(C)]
pub(crate) struct LectrixError {
    code: i32,
    message: [c_char; 256],
}

impl LectrixError {
    pub(crate) fn new() -> Self {
        Self {
            code: 0,
            message: [0; 256],
        }
    }

    pub(crate) fn into_error(self) -> Error {
        // SAFETY: the shim always NUL-terminates `message` (fz_strlcpy), and `new` zeroes it.
        let message = unsafe { CStr::from_ptr(self.message.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        Error::Ffi {
            code: self.code,
            message,
        }
    }
}

unsafe extern "C" {
    fn lectrix_mupdf_version() -> *const c_char;
    fn lectrix_mupdf_headers_match_library() -> std::ffi::c_int;
}

/// MuPDF version the shim was compiled against (the vendored headers).
pub fn shim_mupdf_version() -> String {
    // SAFETY: returns a pointer to the static string literal FZ_VERSION.
    unsafe { CStr::from_ptr(lectrix_mupdf_version()) }
        .to_string_lossy()
        .into_owned()
}

/// Fails if the vendored headers do not match the linked MuPDF (from `mupdf-sys`).
pub fn check_version() -> Result<()> {
    // SAFETY: creates and drops a standalone context; no preconditions.
    if unsafe { lectrix_mupdf_headers_match_library() } == 1 {
        Ok(())
    } else {
        Err(Error::VersionMismatch {
            headers: shim_mupdf_version(),
            library: "a different version (see MuPDF's stderr message)".to_owned(),
        })
    }
}

/// Turns a shim return code into a `Result`.
pub(crate) fn check(rc: i32, err: LectrixError) -> Result<()> {
    if rc == 0 {
        Ok(())
    } else {
        Err(err.into_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers_match_linked_library() {
        check_version().unwrap();
        assert_eq!(shim_mupdf_version(), "1.27.2");
    }

    /// A font as MuPDF loads a PDF's own, with its cache of glyph boxes, which
    /// `mupdf::Font` leaves off. Each call gives a font whose caches are empty.
    struct CachedFont(*mut mupdf_sys::fz_font);

    // SAFETY: MuPDF's fonts are shared by the threads that draw a document's pages; what
    // they fill in as they go is what the test below checks.
    unsafe impl Sync for CachedFont {}

    impl CachedFont {
        fn helvetica() -> Self {
            let ctx = mupdf::Context::get().as_raw_ptr();
            let mut len = 0;
            // SAFETY: the context is this thread's; the font data is a static of MuPDF's,
            // and loading a built-in font from it does not throw.
            unsafe {
                let data = mupdf_sys::fz_lookup_base14_font(ctx, c"Helvetica".as_ptr(), &mut len);
                assert!(!data.is_null());
                let font =
                    mupdf_sys::fz_new_font_from_memory(ctx, c"Helvetica".as_ptr(), data, len, 0, 1);
                Self(font)
            }
        }

        fn glyphs(&self) -> i32 {
            // SAFETY: the font is alive, and its glyph count never changes.
            unsafe { (*self.0).glyph_count }
        }

        fn bounds(&self, glyph: i32) -> [u32; 4] {
            let ctx = mupdf::Context::get().as_raw_ptr();
            // SAFETY: the context is this thread's, a clone of the one the font is from.
            let r =
                unsafe { mupdf_sys::fz_bound_glyph(ctx, self.0, glyph, mupdf_sys::fz_identity) };
            [r.x0, r.y0, r.x1, r.y1].map(f32::to_bits)
        }

        fn digest(&self) -> [u8; 16] {
            let ctx = mupdf::Context::get().as_raw_ptr();
            let mut digest = [0; 16];
            // SAFETY: as in `bounds`; the font has its file, and `digest` has 16 bytes.
            unsafe { mupdf_sys::fz_font_digest(ctx, self.0, digest.as_mut_ptr()) };
            digest
        }
    }

    impl Drop for CachedFont {
        fn drop(&mut self) {
            // SAFETY: this holds the font's one reference, and no thread uses it any more.
            unsafe { mupdf_sys::fz_drop_font(mupdf::Context::get().as_raw_ptr(), self.0) };
        }
    }

    /// Pages drawn on several threads share their document's fonts, which fill in their
    /// glyphs' boxes and their digest as they are asked for (ADR 0050).
    #[test]
    fn threads_sharing_a_font_read_whole_glyph_boxes() {
        const THREADS: usize = 8;
        let font = CachedFont::helvetica();
        // A few glyphs of each part of the cache: it is making the parts that threads race for.
        let boxes: Vec<_> = (0..font.glyphs())
            .step_by(50)
            .map(|glyph| (glyph, font.bounds(glyph)))
            .collect();
        let digest = font.digest();

        for _ in 0..2000 {
            let font = CachedFont::helvetica();
            let start = std::sync::Barrier::new(THREADS);
            std::thread::scope(|scope| {
                for _ in 0..THREADS {
                    scope.spawn(|| {
                        start.wait();
                        for (glyph, expected) in &boxes {
                            assert_eq!(font.bounds(*glyph), *expected, "glyph {glyph}");
                        }
                        assert_eq!(font.digest(), digest);
                    });
                }
            });
        }
    }
}
