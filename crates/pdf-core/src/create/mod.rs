//! Create PDF (section 6.16, ADR 0047): files that are not PDFs made into PDFs, which the
//! Create view then combines as Combine does (`merge`). Each file is converted into a PDF of
//! its own first, so everything after it (the grid, the order, the options, the copying)
//! is Combine's.
//!
//! - [`picture`]: pictures, a page for each.
//! - [`ebook`]: e-books, laid out on pages (ADR 0048).

pub mod ebook;
pub mod picture;

use std::path::Path;

pub use ebook::{Layout, write_ebook_pdf};
pub use picture::PageSize;

use mupdf::pdf::{PdfDocument, PdfObject};

use crate::compress::{self, CompressOptions, Preset, Removals};
use crate::error::Result;
use crate::objects::text_string;
use crate::save::{SaveKind, save_atomic};

/// The paper sizes a picture can be fitted on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    A3,
    A4,
    A5,
    Letter,
    Legal,
}

impl Paper {
    /// Its size, portrait, in points.
    pub fn size(self) -> (f32, f32) {
        let mm = |w: f32, h: f32| (w * 72.0 / 25.4, h * 72.0 / 25.4);
        match self {
            Paper::A3 => mm(297.0, 420.0),
            Paper::A4 => mm(210.0, 297.0),
            Paper::A5 => mm(148.0, 210.0),
            Paper::Letter => (612.0, 792.0),
            Paper::Legal => (612.0, 1008.0),
        }
    }

    /// A picture fitted on this paper with `margin` points on every side.
    pub fn page_size(self, margin: f32) -> PageSize {
        let (width, height) = self.size();
        PageSize::Paper {
            width,
            height,
            margin,
        }
    }
}

/// How pictures' images are stored in the new PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quality {
    /// As the files have them: JPEG, JPEG 2000 and fax data byte for byte, the rest
    /// lossless.
    #[default]
    Original,
    /// Compress's Balanced preset: 150 dpi, JPEG quality 75.
    Balanced,
    /// Compress's Smallest preset: 96 dpi, JPEG quality 50.
    Compact,
}

impl Quality {
    /// Compress's options for the pictures' images alone: no fonts subset, nothing
    /// removed. `None` for [`Quality::Original`].
    fn options(self) -> Option<CompressOptions> {
        let preset = match self {
            Quality::Original => return None,
            Quality::Balanced => Preset::Balanced,
            Quality::Compact => Preset::Smallest,
        };
        Some(CompressOptions {
            subset_fonts: false,
            object_streams: false,
            remove: Removals::default(),
            ..preset.options()
        })
    }
}

/// Writes the PDF made from pictures at `path` again at `target` with its images stored
/// at `quality`, by Compress's pipeline (ADR 0027): each image is replaced only by
/// something smaller. False, writing nothing, for [`Quality::Original`]. `progress`
/// returning false stops with [`crate::Error::Cancelled`].
pub fn apply_quality(
    path: &Path,
    quality: Quality,
    target: &Path,
    progress: &mut dyn FnMut() -> bool,
) -> Result<bool> {
    let Some(options) = quality.options() else {
        return Ok(false);
    };
    compress::compress_file(path, None, &options, target, &mut |_| progress())?;
    Ok(true)
}

/// What a file given to Create PDF is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Pdf,
    /// A picture Lectrix reads, with the pages it makes.
    Picture {
        pages: usize,
    },
    /// A picture of a kind Lectrix can't read (WebP, HEIC…), named.
    UnreadablePicture(&'static str),
    /// An e-book Lectrix reads.
    Ebook,
    /// An e-book that can be read only with its shop's key.
    ProtectedEbook,
    /// An e-book of a kind Lectrix can't read (AZW3…), named.
    UnreadableEbook(&'static str),
    /// Anything else.
    Other,
}

/// What the file at `path` is, from its first bytes (and, for a picture, from MuPDF's
/// reading of it; for an e-book, from its lists of what is in it).
pub fn source_kind(path: &Path) -> Result<SourceKind> {
    let data = std::fs::read(path)?;
    let kind = kind_of(&data);
    Ok(match kind {
        SourceKind::Other => ebook::kind(path, &data).unwrap_or(kind),
        kind => kind,
    })
}

/// What `data` is, an e-book aside.
fn kind_of(data: &[u8]) -> SourceKind {
    // A PDF may have bytes before its header (readers look in the first kilobyte).
    if data.windows(5).take(1024).any(|w| w == b"%PDF-") {
        return SourceKind::Pdf;
    }
    if let Some(kind) = picture::unreadable_kind(data) {
        return SourceKind::UnreadablePicture(kind);
    }
    match picture::page_count(data) {
        Ok(Some(pages)) => SourceKind::Picture { pages },
        _ => SourceKind::Other,
    }
}

/// Marks `doc` as a document `creator` made just now, as Acrobat marks the PDFs it
/// creates: `/Creator`, `/CreationDate` and `/ModDate` in its `/Info` (made if it has
/// none). No `/Title`: the document is known by its file's name.
pub fn stamp_new(doc: &mut PdfDocument, creator: &str) -> Result<()> {
    let mut trailer = doc.trailer()?;
    let mut info = match trailer
        .get_dict("Info")?
        .and_then(|i| i.resolve().ok().flatten())
    {
        Some(info) if info.is_dict()? => info,
        _ => {
            let info = doc.add_object(&doc.new_dict()?)?;
            trailer.dict_put("Info", info.clone())?;
            info
        }
    };
    let now = crate::annot::meta::pdf_date_now();
    info.dict_put("Creator", PdfObject::new_string(creator)?)?;
    info.dict_put("CreationDate", PdfObject::new_string(&now)?)?;
    info.dict_put("ModDate", PdfObject::new_string(&now)?)?;
    Ok(())
}

/// Gives `doc`, made of one e-book alone, what `book`, that book's own PDF, says about it:
/// its title, its authors and its language.
pub fn describe_as(doc: &mut PdfDocument, book: &PdfDocument) -> Result<()> {
    let text = |dict: Option<PdfObject>, key: &str| -> Result<Option<String>> {
        let value = match dict {
            Some(dict) => dict.get_dict(key)?,
            None => None,
        };
        Ok(match value {
            Some(v) if v.is_string()? => Some(v.as_string_lossy()?),
            _ => None,
        })
    };
    let mut trailer = doc.trailer()?;
    for key in ["Title", "Author"] {
        if let Some(value) = text(book.trailer()?.get_dict("Info")?, key)? {
            let mut info = match trailer.get_dict("Info")? {
                Some(info) if info.is_dict()? => info,
                _ => {
                    let info = doc.add_object(&doc.new_dict()?)?;
                    trailer.dict_put("Info", info.clone())?;
                    info
                }
            };
            info.dict_put(key, text_string(doc, &value)?)?;
        }
    }
    if let Some(language) = text(Some(book.catalog()?), "Lang")? {
        doc.catalog()?
            .dict_put("Lang", text_string(doc, &language)?)?;
    }
    Ok(())
}

/// Makes the picture file at `path` into a PDF at `target`, a page for each picture;
/// returns how many pages.
pub fn write_picture_pdf(path: &Path, size: PageSize, target: &Path) -> Result<usize> {
    let data = std::fs::read(path)?;
    let mut doc = PdfDocument::new();
    let pages = picture::add_pages(&mut doc, &data, size)?;
    // Image data stored uncompressed (PNG, BMP and TIFF pictures, decoded) is compressed
    // as the file is written.
    save_atomic(&doc, SaveKind::Collected, None, target)?;
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_told_apart_by_their_bytes() {
        assert_eq!(kind_of(b"%PDF-1.7\n"), SourceKind::Pdf);
        assert_eq!(kind_of(b"\xEF\xBB\xBF junk %PDF-1.4"), SourceKind::Pdf);
        assert_eq!(
            kind_of(b"RIFF\0\0\0\0WEBPVP8 "),
            SourceKind::UnreadablePicture("WebP")
        );
        assert_eq!(kind_of(b"hello, world"), SourceKind::Other);
    }
}
