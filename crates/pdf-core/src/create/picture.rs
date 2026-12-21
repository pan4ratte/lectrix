//! Pictures made into pages (Create PDF, section 6.16, ADR 0047): one page for each picture,
//! or for each page of a TIFF, PNM, BMP or JBIG2 file that has several.
//!
//! A picture's own size is its pixels at its resolution, as Acrobat makes it: a picture
//! that states none is taken at 72 dpi, one pixel to a point (MuPDF would take PNG, JPEG,
//! GIF and PSD files that state none at 96). Its orientation (a photo's EXIF) is applied by
//! drawing it turned on an upright page, as Acrobat does, not with `/Rotate`. On paper, the
//! page is turned to the picture's shape and the picture fills the room within the margins,
//! centred, never cropped.
//!
//! The picture's data goes in as MuPDF's `pdf_add_image` writes it: JPEG, JPEG 2000 and fax
//! data as the file has it, the rest decoded and compressed losslessly when the file is
//! saved.

use mupdf::pdf::PdfDocument;

use crate::error::{Error, Result};
use crate::ffi::create::{Picture, PictureFormat, picture_count};

/// The largest page PDF readers take (Acrobat's limit, 200 inches); a picture larger than
/// that at its resolution is made smaller to fit.
pub const MAX_PAGE: f32 = 14400.0;
/// The resolution of a picture that states none, as Acrobat takes it.
const UNSTATED_DPI: u32 = 72;

/// What size a picture's page is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PageSize {
    /// The picture at its resolution.
    Picture,
    /// A paper size (portrait, in points), turned to the picture's shape, with `margin`
    /// points on every side.
    Paper {
        width: f32,
        height: f32,
        margin: f32,
    },
}

/// The smallest custom paper side, in points (an inch).
pub const MIN_PAPER: f32 = 72.0;

impl PageSize {
    /// A paper of `width` × `height` points (either way round), each side kept between an
    /// inch and the largest page a PDF allows, with `margin` points on every side.
    pub fn custom(width: f32, height: f32, margin: f32) -> PageSize {
        let side = |v: f32| {
            if v.is_finite() {
                v.clamp(MIN_PAPER, MAX_PAGE)
            } else {
                MIN_PAPER
            }
        };
        PageSize::Paper {
            width: side(width),
            height: side(height),
            margin,
        }
    }
}

/// Kinds of picture that people have but Lectrix can't read, named for the message.
pub fn unreadable_kind(data: &[u8]) -> Option<&'static str> {
    if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        return Some("WebP");
    }
    if data.len() >= 12 && &data[4..8] == b"ftyp" {
        return match &data[8..12] {
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"mif1" | b"msf1" => {
                Some("HEIC")
            }
            b"avif" | b"avis" => Some("AVIF"),
            _ => None,
        };
    }
    if data.len() >= 4 && data[0] == b'I' && data[1] == b'I' && data[2] == 0xBC {
        return Some("JPEG XR");
    }
    None
}

/// How many pages the picture in `data` makes; `None` if it is not a picture Lectrix reads.
pub fn page_count(data: &[u8]) -> Result<Option<usize>> {
    if unreadable_kind(data).is_some() {
        return Ok(None);
    }
    Ok(picture_count(data)?.map(|(_, n)| n).filter(|&n| n > 0))
}

/// A new document with a page for each picture in `data` (a file's bytes).
pub fn document(data: &[u8], size: PageSize) -> Result<PdfDocument> {
    let mut doc = PdfDocument::new();
    add_pages(&mut doc, data, size)?;
    Ok(doc)
}

/// Adds a page for each picture in `data` at the end of `doc`; returns how many.
pub fn add_pages(doc: &mut PdfDocument, data: &[u8], size: PageSize) -> Result<usize> {
    if let Some(kind) = unreadable_kind(data) {
        return Err(Error::InvalidArgument(format!(
            "{kind} pictures can't be read"
        )));
    }
    let Some((format, count)) = picture_count(data)?.filter(|&(_, n)| n > 0) else {
        return Err(Error::InvalidArgument(
            "the file is not a picture Lectrix can read".into(),
        ));
    };
    let stated = stated_resolution(format, data);
    for index in 0..count {
        let picture = Picture::load(data, index)?;
        let facts = picture.facts;
        let (xres, yres) = if stated {
            (facts.xres, facts.yres)
        } else {
            (UNSTATED_DPI, UNSTATED_DPI)
        };
        let natural = (
            facts.width as f32 * 72.0 / xres as f32,
            facts.height as f32 * 72.0 / yres as f32,
        );
        let placed = place(natural, facts.quarter_turned, size);
        let matrix = pdf_matrix(facts.orient, placed);
        picture.add_page(doc, placed.page.0, placed.page.1, matrix)?;
    }
    Ok(count)
}

/// Adds a page of `width` × `height` points at the end of `doc` with the first picture in
/// `data` as large as fits on it, centred: a book's cover.
pub fn add_filling(doc: &mut PdfDocument, data: &[u8], width: f32, height: f32) -> Result<()> {
    let picture = Picture::load(data, 0)?;
    let facts = picture.facts;
    let natural = (
        facts.width as f32 / facts.xres.max(1) as f32,
        facts.height as f32 / facts.yres.max(1) as f32,
    );
    let (w, h) = if facts.quarter_turned {
        (natural.1, natural.0)
    } else {
        natural
    };
    let scale = (width / w).min(height / h);
    let placed = Placed {
        page: (width, height),
        left: (width - w * scale) / 2.0,
        top: (height - h * scale) / 2.0,
        width: w * scale,
        height: h * scale,
    };
    picture.add_page(doc, width, height, pdf_matrix(facts.orient, placed))?;
    Ok(())
}

/// Where a picture goes on its page: the page's size, and the box the picture fills
/// (upright), from the page's top left corner, all in points.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Placed {
    page: (f32, f32),
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

/// Places a picture of `natural` size (its pixels at its resolution, as stored) on its
/// page.
fn place(natural: (f32, f32), quarter_turned: bool, size: PageSize) -> Placed {
    let (w, h) = if quarter_turned {
        (natural.1, natural.0)
    } else {
        natural
    };
    let (w, h) = (w.max(1.0), h.max(1.0));
    match size {
        PageSize::Picture => {
            let scale = (MAX_PAGE / w).min(MAX_PAGE / h).min(1.0);
            let (w, h) = (w * scale, h * scale);
            Placed {
                page: (w, h),
                left: 0.0,
                top: 0.0,
                width: w,
                height: h,
            }
        }
        PageSize::Paper {
            width,
            height,
            margin,
        } => {
            let (short, long) = (width.min(height), width.max(height));
            let page = if w > h { (long, short) } else { (short, long) };
            // Margins never take more than a third of the page each way.
            let margin = margin.clamp(0.0, short / 3.0);
            let room = (page.0 - 2.0 * margin, page.1 - 2.0 * margin);
            let scale = (room.0 / w).min(room.1 / h);
            let (bw, bh) = (w * scale, h * scale);
            Placed {
                page,
                left: (page.0 - bw) / 2.0,
                top: (page.1 - bh) / 2.0,
                width: bw,
                height: bh,
            }
        }
    }
}

type Matrix = [f32; 6];

/// `a`, then `b` (row vectors, as MuPDF and PDF write matrices).
fn concat(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

/// The `cm` matrix that draws the picture in its box, upright, in PDF user space. MuPDF's
/// orientation matrix and the box are in its own space (y down, the image's first row at
/// the top); PDF's image space has its first row at the top too but y up, and so has the
/// page.
fn pdf_matrix(orient: Matrix, placed: Placed) -> Matrix {
    // PDF image space (y up) to MuPDF's unit square (y down).
    let from_pdf_image = [1.0, 0.0, 0.0, -1.0, 0.0, 1.0];
    let scale = [placed.width, 0.0, 0.0, placed.height, 0.0, 0.0];
    let shift = [1.0, 0.0, 0.0, 1.0, placed.left, placed.top];
    // MuPDF's page space (y down) to PDF's (y up).
    let to_pdf_page = [1.0, 0.0, 0.0, -1.0, 0.0, placed.page.1];
    [orient, scale, shift, to_pdf_page]
        .into_iter()
        .fold(from_pdf_image, concat)
}

/// Whether the picture states its resolution. MuPDF reads it where it is, but puts a
/// default of its own in its place where it isn't, for PNG and JPEG files; GIF files
/// never state one.
fn stated_resolution(format: PictureFormat, data: &[u8]) -> bool {
    match format {
        PictureFormat::Png => png_states_resolution(data),
        PictureFormat::Jpeg => jpeg_states_resolution(data),
        PictureFormat::Gif => false,
        _ => true,
    }
}

/// A PNG's `pHYs` chunk, in pixels per metre (unit 1), before its image data.
fn png_states_resolution(data: &[u8]) -> bool {
    let mut at = 8;
    while at + 8 <= data.len() {
        let len = u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
        let kind = &data[at + 4..at + 8];
        let body = at + 8;
        if kind == b"IDAT" || kind == b"IEND" {
            return false;
        }
        if kind == b"pHYs" && len >= 9 && body + 9 <= data.len() {
            let x =
                u32::from_be_bytes([data[body], data[body + 1], data[body + 2], data[body + 3]]);
            return data[body + 8] == 1 && x > 0;
        }
        at = body.saturating_add(len).saturating_add(4);
    }
    false
}

/// A JPEG's JFIF density in dots per inch or centimetre, or its EXIF `XResolution`, before
/// its image data.
fn jpeg_states_resolution(data: &[u8]) -> bool {
    let mut at = 2;
    while at + 4 <= data.len() {
        if data[at] != 0xFF {
            return false;
        }
        let marker = data[at + 1];
        // Fill bytes, and markers without a length.
        if marker == 0xFF {
            at += 1;
            continue;
        }
        if marker == 0xD8 || (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            at += 2;
            continue;
        }
        // Start of scan: the image data follows.
        if marker == 0xDA || marker == 0xD9 {
            return false;
        }
        let len = usize::from(u16::from_be_bytes([data[at + 2], data[at + 3]]));
        let body = &data[(at + 4).min(data.len())..(at + 2 + len).min(data.len())];
        if marker == 0xE0 && body.len() >= 12 && body.starts_with(b"JFIF\0") {
            let units = body[7];
            let x = u16::from_be_bytes([body[8], body[9]]);
            if (units == 1 || units == 2) && x > 0 {
                return true;
            }
        }
        if marker == 0xE1 && body.starts_with(b"Exif\0\0") && exif_states_resolution(&body[6..]) {
            return true;
        }
        at += 2 + len;
    }
    false
}

/// An EXIF block's (a TIFF header's) first directory has `XResolution`.
fn exif_states_resolution(tiff: &[u8]) -> bool {
    if tiff.len() < 8 {
        return false;
    }
    let big = match &tiff[0..2] {
        b"MM" => true,
        b"II" => false,
        _ => return false,
    };
    let u16_at = |i: usize| -> Option<u16> {
        let b = tiff.get(i..i + 2)?;
        Some(if big {
            u16::from_be_bytes([b[0], b[1]])
        } else {
            u16::from_le_bytes([b[0], b[1]])
        })
    };
    let u32_at = |i: usize| -> Option<u32> {
        let b = tiff.get(i..i + 4)?;
        Some(if big {
            u32::from_be_bytes([b[0], b[1], b[2], b[3]])
        } else {
            u32::from_le_bytes([b[0], b[1], b[2], b[3]])
        })
    };
    let Some(ifd) = u32_at(4).map(|v| v as usize) else {
        return false;
    };
    let Some(entries) = u16_at(ifd) else {
        return false;
    };
    (0..usize::from(entries)).any(|i| {
        let entry = ifd + 2 + i * 12;
        // XResolution, a RATIONAL whose numerator is not 0.
        u16_at(entry) == Some(0x011A)
            && u32_at(entry + 8)
                .and_then(|offset| u32_at(offset as usize))
                .is_some_and(|n| n > 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(m: Matrix, (u, v): (f32, f32)) -> (f32, f32) {
        (u * m[0] + v * m[2] + m[4], u * m[1] + v * m[3] + m[5])
    }

    fn close(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
    }

    const UPRIGHT: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

    #[test]
    fn an_upright_picture_fills_its_page_with_its_first_row_at_the_top() {
        let placed = place((200.0, 100.0), false, PageSize::Picture);
        assert_eq!(placed.page, (200.0, 100.0));
        let m = pdf_matrix(UPRIGHT, placed);
        // The image's top left corner (PDF image space (0, 1)) at the page's top left.
        assert!(close(apply(m, (0.0, 1.0)), (0.0, 100.0)));
        assert!(close(apply(m, (1.0, 0.0)), (200.0, 0.0)));
    }

    #[test]
    fn a_photo_turned_by_exif_stands_upright() {
        // Stored 400 x 300 (landscape), EXIF 6 (MuPDF 4, 270° ccw): shown 300 x 400.
        let orient = [0.0, 1.0, -1.0, 0.0, 1.0, 0.0];
        let placed = place((400.0, 300.0), true, PageSize::Picture);
        assert_eq!(placed.page, (300.0, 400.0));
        let m = pdf_matrix(orient, placed);
        // EXIF 6: the stored image's top left corner shows at the top right.
        assert!(close(apply(m, (0.0, 1.0)), (300.0, 400.0)));
        // Its bottom left corner at the top left.
        assert!(close(apply(m, (0.0, 0.0)), (0.0, 400.0)));
    }

    #[test]
    fn on_paper_the_page_turns_to_the_picture_and_it_fills_the_room() {
        let a4 = PageSize::Paper {
            width: 595.0,
            height: 842.0,
            margin: 0.0,
        };
        let wide = place((1000.0, 500.0), false, a4);
        assert_eq!(wide.page, (842.0, 595.0));
        assert!((wide.width - 842.0).abs() < 0.01);
        assert!((wide.top - (595.0 - 421.0) / 2.0).abs() < 0.01);
        let tall = place(
            (100.0, 100.0),
            false,
            PageSize::Paper {
                width: 595.0,
                height: 842.0,
                margin: 36.0,
            },
        );
        assert_eq!(tall.page, (595.0, 842.0));
        assert!((tall.width - (595.0 - 72.0)).abs() < 0.01);
        assert!((tall.left - 36.0).abs() < 0.01);
    }

    #[test]
    fn a_custom_paper_is_kept_within_what_a_pdf_allows_and_turns_as_any_paper() {
        assert_eq!(
            PageSize::custom(10.0, 1e9, 5.0),
            PageSize::Paper {
                width: 72.0,
                height: 14400.0,
                margin: 5.0
            }
        );
        assert_eq!(
            PageSize::custom(f32::NAN, 300.0, 0.0),
            PageSize::Paper {
                width: 72.0,
                height: 300.0,
                margin: 0.0
            }
        );
        // Given landscape, a portrait picture still gets a portrait page.
        let placed = place((100.0, 200.0), false, PageSize::custom(400.0, 300.0, 0.0));
        assert_eq!(placed.page, (300.0, 400.0));
        // A square paper stays square.
        let placed = place((200.0, 100.0), false, PageSize::custom(300.0, 300.0, 0.0));
        assert_eq!(placed.page, (300.0, 300.0));
        assert!((placed.height - 150.0).abs() < 0.01);
    }

    #[test]
    fn a_huge_picture_is_made_small_enough_for_readers() {
        let placed = place((30000.0, 15000.0), false, PageSize::Picture);
        assert_eq!(placed.page, (14400.0, 7200.0));
    }

    #[test]
    fn webp_and_heic_are_named() {
        assert_eq!(unreadable_kind(b"RIFF\0\0\0\0WEBPVP8 "), Some("WebP"));
        assert_eq!(unreadable_kind(b"\0\0\0\x18ftypheic\0\0"), Some("HEIC"));
        assert_eq!(unreadable_kind(b"\x89PNG\r\n\x1a\n...."), None);
    }
}
