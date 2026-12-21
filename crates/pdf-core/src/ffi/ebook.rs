//! The calls into MuPDF behind making e-books into pages (`ebook.c`; Create PDF, section
//! 6.16, ADR 0048): the zip an EPUB is, text in old encodings, and a book laid out and drawn
//! into a new PDF page by page.

use std::ffi::{CStr, CString, c_char, c_float, c_int, c_uchar, c_void};
use std::path::Path;

use mupdf::Context;
use mupdf::pdf::PdfDocument;
use mupdf_sys::{fz_archive, fz_buffer, fz_context, fz_document, pdf_document};

use super::{LectrixError, check};
use crate::error::{Error, Result};

type LinkFn = extern "C" fn(*mut c_void, c_float, c_float, c_float, c_float, *const c_char);

unsafe extern "C" {
    fn lectrix_zip_open(
        ctx: *mut fz_context,
        path: *const c_char,
        out: *mut *mut fz_archive,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_zip_drop(ctx: *mut fz_context, zip: *mut fz_archive);
    fn lectrix_zip_count(
        ctx: *mut fz_context,
        zip: *mut fz_archive,
        count: *mut c_int,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_zip_name(
        ctx: *mut fz_context,
        zip: *mut fz_archive,
        index: c_int,
        name: *mut *const c_char,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_zip_read(
        ctx: *mut fz_context,
        zip: *mut fz_archive,
        name: *const c_char,
        out: *mut *mut fz_buffer,
        data: *mut *mut c_uchar,
        len: *mut usize,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_buffer_drop(ctx: *mut fz_context, buffer: *mut fz_buffer);
    fn lectrix_text_decode(
        ctx: *mut fz_context,
        encoding: *const c_char,
        text: *const c_uchar,
        len: c_int,
        out: *mut *mut fz_buffer,
        data: *mut *mut c_uchar,
        size: *mut usize,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_ebook_open(
        ctx: *mut fz_context,
        zip: *mut fz_archive,
        count: c_int,
        names: *const *const c_char,
        data: *const *const c_uchar,
        lens: *const usize,
        out: *mut *mut fz_document,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_ebook_drop(ctx: *mut fz_context, book: *mut fz_document);
    fn lectrix_ebook_layout(
        ctx: *mut fz_context,
        book: *mut fz_document,
        w: c_float,
        h: c_float,
        em: c_float,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_ebook_count_pages(
        ctx: *mut fz_context,
        book: *mut fz_document,
        chapter: c_int,
        pages: *mut c_int,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_ebook_add_page(
        ctx: *mut fz_context,
        book: *mut fz_document,
        chapter: c_int,
        number: c_int,
        margin: c_float,
        pdf: *mut pdf_document,
        link: LinkFn,
        arg: *mut c_void,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_ebook_find(
        ctx: *mut fz_context,
        book: *mut fz_document,
        uri: *const c_char,
        chapter: *mut c_int,
        page: *mut c_int,
        y: *mut c_float,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_plain_image_colours(
        ctx: *mut fz_context,
        pdf: *mut pdf_document,
        err: *mut LectrixError,
    ) -> c_int;
}

fn c_string(s: &str) -> Result<CString> {
    CString::new(s).map_err(|_| Error::InvalidArgument("NUL in a name".into()))
}

/// Copies what a buffer of the shim's holds, and lets the buffer go.
fn take_buffer(buffer: *mut fz_buffer, data: *const c_uchar, len: usize) -> Vec<u8> {
    let bytes = if data.is_null() || len == 0 {
        Vec::new()
    } else {
        // SAFETY: the shim gave `data` and `len` as the contents of `buffer`, still alive.
        unsafe { std::slice::from_raw_parts(data, len) }.to_vec()
    };
    // SAFETY: `buffer` came from the shim with one reference, dropped once, here.
    unsafe { lectrix_buffer_drop(Context::get().as_raw_ptr(), buffer) };
    bytes
}

/// A zip file, read by MuPDF.
pub struct Zip {
    ptr: *mut fz_archive,
}

impl Zip {
    pub fn open(path: &Path) -> Result<Zip> {
        let name = path.to_str().ok_or_else(|| {
            Error::InvalidArgument(format!("path is not valid Unicode: {}", path.display()))
        })?;
        let name = c_string(name)?;
        let mut ptr = std::ptr::null_mut();
        let mut err = LectrixError::new();
        // SAFETY: `ctx` is this thread's context, `name` a live NUL-terminated string, the
        // outputs live locals.
        let rc = unsafe {
            lectrix_zip_open(
                Context::get().as_raw_ptr(),
                name.as_ptr(),
                &mut ptr,
                &mut err,
            )
        };
        check(rc, err)?;
        Ok(Zip { ptr })
    }

    /// The names of the files in it.
    pub fn names(&self) -> Result<Vec<String>> {
        let ctx = Context::get().as_raw_ptr();
        let mut count = 0;
        let mut err = LectrixError::new();
        // SAFETY: the archive is alive while `self` is; the outputs are live locals.
        let rc = unsafe { lectrix_zip_count(ctx, self.ptr, &mut count, &mut err) };
        check(rc, err)?;
        let mut names = Vec::new();
        for index in 0..count {
            let mut name = std::ptr::null();
            let mut err = LectrixError::new();
            // SAFETY: as above.
            let rc = unsafe { lectrix_zip_name(ctx, self.ptr, index, &mut name, &mut err) };
            check(rc, err)?;
            if !name.is_null() {
                // SAFETY: a NUL-terminated string of the archive's, copied at once.
                names.push(
                    unsafe { CStr::from_ptr(name) }
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
        Ok(names)
    }

    /// What the file `name` holds; `None` if there is none.
    pub fn read(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let name = c_string(name)?;
        let (mut buffer, mut data, mut len) = (std::ptr::null_mut(), std::ptr::null_mut(), 0);
        let mut err = LectrixError::new();
        // SAFETY: the archive is alive while `self` is, `name` a live NUL-terminated string,
        // the outputs live locals.
        let rc = unsafe {
            lectrix_zip_read(
                Context::get().as_raw_ptr(),
                self.ptr,
                name.as_ptr(),
                &mut buffer,
                &mut data,
                &mut len,
                &mut err,
            )
        };
        check(rc, err)?;
        Ok((!buffer.is_null()).then(|| take_buffer(buffer, data, len)))
    }
}

impl Drop for Zip {
    fn drop(&mut self) {
        // SAFETY: the archive `lectrix_zip_open` gave this wrapper, dropped once.
        unsafe { lectrix_zip_drop(Context::get().as_raw_ptr(), self.ptr) }
    }
}

/// `text` in `encoding` (an IANA name) as UTF-8; an error for an encoding MuPDF does not
/// know.
pub fn decode_text(encoding: &str, text: &[u8]) -> Result<String> {
    let encoding = c_string(encoding)?;
    let len = c_int::try_from(text.len())
        .map_err(|_| Error::InvalidArgument("the text is too long".into()))?;
    let (mut buffer, mut data, mut size) = (std::ptr::null_mut(), std::ptr::null_mut(), 0);
    let mut err = LectrixError::new();
    // SAFETY: `text` is a live slice of `len` bytes, only read; the outputs are live locals.
    let rc = unsafe {
        lectrix_text_decode(
            Context::get().as_raw_ptr(),
            encoding.as_ptr(),
            text.as_ptr(),
            len,
            &mut buffer,
            &mut data,
            &mut size,
            &mut err,
        )
    };
    check(rc, err)?;
    let bytes = take_buffer(buffer, data, size);
    Ok(String::from_utf8(bytes)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

/// A link on a page of a book: its rectangle from the page's top left corner, and where it
/// leads, a place in the book ("chapter.xhtml#id") or an address.
#[derive(Debug, Clone, PartialEq)]
pub struct BookLink {
    pub rect: [f32; 4],
    pub uri: String,
}

extern "C" fn collect_link(
    arg: *mut c_void,
    x0: c_float,
    y0: c_float,
    x1: c_float,
    y1: c_float,
    uri: *const c_char,
) {
    if arg.is_null() || uri.is_null() {
        return;
    }
    // SAFETY: `arg` is the vector `add_page` passes for the call it waits for, and nothing
    // else refers to it meanwhile; `uri` is a NUL-terminated string, copied at once.
    let (links, uri) = unsafe { (&mut *arg.cast::<Vec<BookLink>>(), CStr::from_ptr(uri)) };
    links.push(BookLink {
        rect: [x0, y0, x1, y1],
        uri: uri.to_string_lossy().into_owned(),
    });
}

/// A place in a book laid out: a page of a chapter, and how far down its text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub chapter: usize,
    pub page: usize,
    pub y: f32,
}

/// A book open in MuPDF, laid out chapter by chapter as its pages are asked for.
pub struct OpenBook {
    ptr: *mut fz_document,
}

impl OpenBook {
    /// Opens the book of `files` (names and contents), over those of `zip` if it came as one.
    pub fn open(zip: Option<&Zip>, files: &[(String, Vec<u8>)]) -> Result<OpenBook> {
        let names = files
            .iter()
            .map(|(name, _)| c_string(name))
            .collect::<Result<Vec<_>>>()?;
        let names: Vec<*const c_char> = names.iter().map(|n| n.as_ptr()).collect();
        let data: Vec<*const c_uchar> = files.iter().map(|(_, d)| d.as_ptr()).collect();
        let lens: Vec<usize> = files.iter().map(|(_, d)| d.len()).collect();
        let count = c_int::try_from(files.len())
            .map_err(|_| Error::InvalidArgument("too many files".into()))?;
        let mut ptr = std::ptr::null_mut();
        let mut err = LectrixError::new();
        // SAFETY: the three arrays have `count` items, of live strings and slices the shim
        // copies; the zip, if any, is alive and MuPDF keeps its own reference.
        let rc = unsafe {
            lectrix_ebook_open(
                Context::get().as_raw_ptr(),
                zip.map_or(std::ptr::null_mut(), |z| z.ptr),
                count,
                names.as_ptr(),
                data.as_ptr(),
                lens.as_ptr(),
                &mut ptr,
                &mut err,
            )
        };
        check(rc, err)?;
        Ok(OpenBook { ptr })
    }

    /// Says how its pages are to be: `width` × `height` points, text of `em` points.
    pub fn lay_out(&self, width: f32, height: f32, em: f32) -> Result<()> {
        let mut err = LectrixError::new();
        // SAFETY: the document is alive while `self` is.
        let rc = unsafe {
            lectrix_ebook_layout(
                Context::get().as_raw_ptr(),
                self.ptr,
                width,
                height,
                em,
                &mut err,
            )
        };
        check(rc, err)
    }

    /// How many pages the chapter has, laid out.
    pub fn count_pages(&self, chapter: usize) -> Result<usize> {
        let mut pages = 0;
        let mut err = LectrixError::new();
        // SAFETY: as above; the output is a live local.
        let rc = unsafe {
            lectrix_ebook_count_pages(
                Context::get().as_raw_ptr(),
                self.ptr,
                index(chapter)?,
                &mut pages,
                &mut err,
            )
        };
        check(rc, err)?;
        Ok(usize::try_from(pages).unwrap_or(0))
    }

    /// Draws page `page` of `chapter` on a new page at the end of `pdf`, nothing in the
    /// `margin` at the top and the bottom; returns its links.
    pub fn add_page(
        &self,
        chapter: usize,
        page: usize,
        margin: f32,
        pdf: &mut PdfDocument,
    ) -> Result<Vec<BookLink>> {
        let mut links: Vec<BookLink> = Vec::new();
        let mut err = LectrixError::new();
        // SAFETY: both documents belong to this thread; `links` outlives the call, the only
        // one `collect_link` is passed to.
        let rc = unsafe {
            lectrix_ebook_add_page(
                Context::get().as_raw_ptr(),
                self.ptr,
                index(chapter)?,
                index(page)?,
                margin,
                pdf.as_raw_pdf_ptr(),
                collect_link,
                (&raw mut links).cast(),
                &mut err,
            )
        };
        check(rc, err)?;
        // (MuPDF lists them last first; as annotations they are tabbed through in order.)
        links.reverse();
        Ok(links)
    }

    /// Where `uri`, a place in the book, is; `None` if it has no such place.
    pub fn find(&self, uri: &str) -> Result<Option<Place>> {
        let uri = c_string(uri)?;
        let (mut chapter, mut page, mut y) = (-1, -1, 0.0);
        let mut err = LectrixError::new();
        // SAFETY: as above; `uri` is a live NUL-terminated string.
        let rc = unsafe {
            lectrix_ebook_find(
                Context::get().as_raw_ptr(),
                self.ptr,
                uri.as_ptr(),
                &mut chapter,
                &mut page,
                &mut y,
                &mut err,
            )
        };
        check(rc, err)?;
        Ok(match (usize::try_from(chapter), usize::try_from(page)) {
            (Ok(chapter), Ok(page)) => Some(Place { chapter, page, y }),
            _ => None,
        })
    }
}

impl Drop for OpenBook {
    fn drop(&mut self) {
        // SAFETY: the document `lectrix_ebook_open` gave this wrapper, dropped once.
        unsafe { lectrix_ebook_drop(Context::get().as_raw_ptr(), self.ptr) }
    }
}

fn index(i: usize) -> Result<c_int> {
    c_int::try_from(i).map_err(|_| Error::InvalidArgument("no such page in the book".into()))
}

/// Gives the images of `pdf` that MuPDF wrote with one of its device profiles, having none
/// of their own, the device colour space instead.
pub fn plain_image_colours(pdf: &mut PdfDocument) -> Result<()> {
    let mut err = LectrixError::new();
    // SAFETY: the document belongs to this thread.
    let rc = unsafe {
        lectrix_plain_image_colours(Context::get().as_raw_ptr(), pdf.as_raw_pdf_ptr(), &mut err)
    };
    check(rc, err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_decoded_from_old_encodings() {
        let russian = [0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2]; // "Привет" in windows-1251
        assert_eq!(decode_text("windows-1251", &russian).unwrap(), "Привет");
        assert_eq!(decode_text("koi8-r", &[0xF0]).unwrap(), "П");
        assert!(decode_text("no-such-encoding", b"a").is_err());
    }

    #[test]
    fn a_book_is_laid_out_and_its_places_found() {
        let files = vec![
            (
                "META-INF/container.xml".to_owned(),
                br#"<container><rootfiles><rootfile full-path="book.opf"/></rootfiles></container>"#
                    .to_vec(),
            ),
            (
                "book.opf".to_owned(),
                br#"<package version="2.0"><manifest><item id="a" href="a.xhtml"/><item id="b" href="b.xhtml"/></manifest><spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#
                    .to_vec(),
            ),
            (
                "a.xhtml".to_owned(),
                br##"<html><body><p>One, with <a href="b.xhtml#two">a link</a></p></body></html>"##
                    .to_vec(),
            ),
            (
                "b.xhtml".to_owned(),
                br#"<html><body><p>Two</p><p id="two">Here</p></body></html>"#.to_vec(),
            ),
        ];
        let book = OpenBook::open(None, &files).unwrap();
        book.lay_out(300.0, 400.0, 12.0).unwrap();
        assert_eq!(book.count_pages(0).unwrap(), 1);
        let mut pdf = PdfDocument::new();
        let links = book.add_page(0, 0, 0.0, &mut pdf).unwrap();
        assert_eq!(pdf.page_count().unwrap(), 1);
        assert_eq!(links.len(), 1);
        let place = book.find(&links[0].uri).unwrap().unwrap();
        assert_eq!((place.chapter, place.page), (1, 0));
        assert!(place.y > 0.0);
        assert_eq!(book.find("c.xhtml").unwrap(), None);
    }
}
