//! Cropping pages (Organize pages, section 6.7): a page's CropBox set as margins inside
//! its MediaBox, measured as the page shows them, as Acrobat's Set Page Boxes measures
//! them; the whole MediaBox drawn, to show what a crop leaves out; and the margins that
//! take away the white around what a page shows.

use mupdf::pdf::PdfDocument;

use crate::error::{Error, Result};
use crate::geometry::{PageBoxes, PageGeometry, Rect, read_page_boxes};
use crate::merge;
use crate::objects::rect_array;
use crate::organize::MIN_SIDE;
use crate::render::{self, RgbaImage};

/// The longest side, in pixels, of the page drawn to find its white margins: about a
/// third of a point a pixel on an A4 page.
const WHITE_MARGIN_SIDE: f64 = 2400.0;
/// A pixel darker than this in any channel is ink: lighter ones are paper, or the faint
/// noise of a scan.
const INK_BELOW: u8 = 230;
/// The widest preview drawn, in pixels.
pub const MAX_PREVIEW_WIDTH: u32 = 2000;

/// Distances in points from the edges of a page's MediaBox to the edges of its CropBox,
/// as the page shows them: `top` is the edge at the top of the page as its `/Rotate`
/// turns it. All zero: the page is not cropped.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Margins {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Margins {
    fn sides(&self) -> [f32; 4] {
        [self.top, self.right, self.bottom, self.left]
    }

    /// No crop at all: every margin under a hundredth of a point.
    pub fn is_zero(&self) -> bool {
        self.sides().iter().all(|v| v.abs() < 0.01)
    }
}

/// A page drawn for the crop dialog: its whole MediaBox, as it shows, and its margins now.
#[derive(Debug, Clone, PartialEq)]
pub struct CropView {
    pub image: RgbaImage,
    /// The MediaBox's size as the page shows it, in points.
    pub width: f32,
    pub height: f32,
    pub margins: Margins,
}

/// Checks margins before anything is changed: pages to crop, in the document, and margins
/// that are numbers and not negative. Whether they leave enough of each page is checked
/// as they are applied ([`crop_pages`]), page by page.
pub(crate) fn check_crop(pages: &[usize], margins: &Margins, page_count: usize) -> Result<()> {
    if pages.is_empty() {
        return Err(Error::InvalidArgument("no pages to crop".into()));
    }
    if let Some(&bad) = pages.iter().find(|&&p| p >= page_count) {
        return Err(Error::PageOutOfRange(bad));
    }
    if margins.sides().iter().any(|v| !v.is_finite() || *v < 0.0) {
        return Err(Error::InvalidArgument(format!(
            "crop margins must be numbers of points from 0, not {margins:?}"
        )));
    }
    Ok(())
}

fn page_no(page: usize) -> Result<i32> {
    i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))
}

/// The page's MediaBox as it shows: its geometry without its CropBox.
fn media_geometry(boxes: &PageBoxes) -> PageGeometry {
    PageGeometry::new(&PageBoxes {
        crop_box: None,
        ..*boxes
    })
}

/// The margins of a page now, and its MediaBox's size as it shows (width, height).
pub fn page_margins(doc: &PdfDocument, page: usize) -> Result<(Margins, f32, f32)> {
    let boxes = read_page_boxes(&doc.find_page(page_no(page)?)?)?;
    let media = media_geometry(&boxes);
    let visible = media
        .user_rect_to_view(PageGeometry::new(&boxes).visible_box)
        .normalized();
    let margins = Margins {
        top: visible.y0.max(0.0) as f32,
        right: (media.width - visible.x1).max(0.0) as f32,
        bottom: (media.height - visible.y1).max(0.0) as f32,
        left: visible.x0.max(0.0) as f32,
    };
    Ok((margins, media.width as f32, media.height as f32))
}

/// Crops `pages` to `margins` inside each one's MediaBox, as each shows it: their
/// `/CropBox` is written on the page (where a page could inherit one, too). Margins of
/// zero take the crop away. Nothing is changed if the margins leave less than
/// [`MIN_SIDE`] of any of the pages ([`Error::CropLeavesNothing`]). The other boxes
/// (`/TrimBox`, `/BleedBox`, `/ArtBox`) stay, as Acrobat leaves them.
pub fn crop_pages(doc: &mut PdfDocument, pages: &[usize], margins: &Margins) -> Result<()> {
    let mut pages = pages.to_vec();
    pages.sort_unstable();
    pages.dedup();
    let mut crops = Vec::with_capacity(pages.len());
    for page in pages {
        let obj = doc.find_page(page_no(page)?)?;
        let boxes = read_page_boxes(&obj)?;
        let media = media_geometry(&boxes);
        let view = Rect::new(
            f64::from(margins.left),
            f64::from(margins.top),
            media.width - f64::from(margins.right),
            media.height - f64::from(margins.bottom),
        );
        if view.width() < f64::from(MIN_SIDE) || view.height() < f64::from(MIN_SIDE) {
            return Err(Error::CropLeavesNothing(page));
        }
        let crop = (!margins.is_zero()).then(|| media.view_rect_to_user(view).normalized());
        crops.push((obj, boxes.media_box.normalized(), crop));
    }
    for (mut obj, media, crop) in crops {
        match crop {
            Some(rect) => obj.dict_put("CropBox", rect_array(doc, rect)?)?,
            None => {
                obj.dict_delete("CropBox")?;
                // One from the page tree would still crop it.
                if obj.get_dict_inheritable("CropBox")?.is_some() {
                    obj.dict_put("CropBox", rect_array(doc, media)?)?;
                }
            }
        }
    }
    Ok(())
}

/// Page `page` drawn whole, MediaBox and all, as it shows, `width` pixels wide (at most
/// [`MAX_PREVIEW_WIDTH`]), with its margins now: what the crop dialog shows.
pub fn crop_view(doc: &PdfDocument, page: usize, width: u32) -> Result<CropView> {
    let width = width.clamp(1, MAX_PREVIEW_WIDTH);
    let (margins, media_w, media_h) = page_margins(doc, page)?;
    let scale = width as f32 / media_w;
    let image = draw_media(doc, page, scale)?;
    Ok(CropView {
        image,
        width: media_w,
        height: media_h,
        margins,
    })
}

/// The page's MediaBox drawn at `scale`, as it shows. MuPDF clips what it draws of a
/// page to its CropBox, so a cropped page is drawn from a copy of it without one; the
/// document is not changed.
fn draw_media(doc: &PdfDocument, page: usize, scale: f32) -> Result<RgbaImage> {
    let boxes = read_page_boxes(&doc.find_page(page_no(page)?)?)?;
    if PageGeometry::new(&boxes).visible_box == boxes.media_box.normalized() {
        return render::render_rgba(&render::display_list(doc, page)?, scale, None);
    }
    let (copy, _) = merge::extract(doc, &[page], &mut |_, _| true)?;
    let mut obj = copy.find_page(0)?;
    obj.dict_delete("CropBox")?;
    if obj.get_dict_inheritable("CropBox")?.is_some() {
        obj.dict_put("CropBox", rect_array(&copy, boxes.media_box.normalized())?)?;
    }
    render::render_rgba(&render::display_list(&copy, 0)?, scale, None)
}

/// The margins that crop page `page` to what it shows, leaving out the white around it
/// (lighter than [`INK_BELOW`] in every channel), and never less than it is cropped now:
/// Acrobat's Remove White Margins. None for a page that shows nothing.
pub fn white_margins(doc: &PdfDocument, page: usize) -> Result<Option<Margins>> {
    let (now, media_w, media_h) = page_margins(doc, page)?;
    let scale = (WHITE_MARGIN_SIDE / f64::from(media_w.max(media_h))) as f32;
    let image = draw_media(doc, page, scale)?;
    let (w, h) = (image.width as usize, image.height as usize);
    // Only what is visible now is looked at.
    let px = |v: f32| (v * scale).round().max(0.0) as usize;
    let (x0, y0) = (px(now.left).min(w), px(now.top).min(h));
    let (x1, y1) = (
        w.saturating_sub(px(now.right)).max(x0),
        h.saturating_sub(px(now.bottom)).max(y0),
    );
    let mut ink: Option<(usize, usize, usize, usize)> = None;
    for y in y0..y1 {
        let row = &image.data[y * w * 4..(y + 1) * w * 4];
        for x in x0..x1 {
            let p = &row[x * 4..x * 4 + 3];
            if p.iter().any(|&c| c < INK_BELOW) {
                ink = Some(match ink {
                    None => (x, y, x + 1, y + 1),
                    Some((a, b, c, d)) => (a.min(x), b.min(y), c.max(x + 1), d.max(y + 1)),
                });
            }
        }
    }
    let Some((ix0, iy0, ix1, iy1)) = ink else {
        return Ok(None);
    };
    // A pixel of white kept on each side, so that nothing drawn is cut.
    let pt = |pixels: usize| pixels.saturating_sub(1) as f32 / scale;
    Ok(Some(Margins {
        top: pt(iy0).max(now.top),
        right: pt(w - ix1).max(now.right),
        bottom: pt(h - iy1).max(now.bottom),
        left: pt(ix0).max(now.left),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testgen::{SampleSpec, sample_document};

    fn crop_box(doc: &PdfDocument, page: i32) -> Option<Rect> {
        read_page_boxes(&doc.find_page(page).unwrap())
            .unwrap()
            .crop_box
    }

    #[test]
    fn margins_are_measured_as_the_page_shows() {
        for rotate in [0, 90, 180, 270] {
            let mut doc = sample_document(&SampleSpec {
                pages: 1,
                rotate,
                ..SampleSpec::default()
            })
            .unwrap();
            let margins = Margins {
                top: 10.0,
                right: 20.0,
                bottom: 30.0,
                left: 40.0,
            };
            crop_pages(&mut doc, &[0], &margins).unwrap();
            let (now, _, _) = page_margins(&doc, 0).unwrap();
            for (a, b) in now.sides().iter().zip(margins.sides()) {
                assert!((a - b).abs() < 0.01, "rotate {rotate}: {now:?}");
            }
            crop_pages(&mut doc, &[0], &Margins::default()).unwrap();
            assert_eq!(crop_box(&doc, 0), None, "rotate {rotate}");
        }
    }

    #[test]
    fn margins_that_leave_too_little_change_nothing() {
        let mut doc = sample_document(&SampleSpec {
            pages: 2,
            ..SampleSpec::default()
        })
        .unwrap();
        let margins = Margins {
            left: 300.0,
            right: 310.0,
            ..Margins::default()
        };
        let err = crop_pages(&mut doc, &[0, 1], &margins).unwrap_err();
        assert!(matches!(err, Error::CropLeavesNothing(0)), "{err}");
        assert_eq!(crop_box(&doc, 0), None);
    }

    #[test]
    fn the_preview_shows_the_whole_media_box() {
        let mut doc = sample_document(&SampleSpec {
            pages: 1,
            ..SampleSpec::default()
        })
        .unwrap();
        let before = crop_view(&doc, 0, 300).unwrap();
        let margins = Margins {
            top: 100.0,
            right: 50.0,
            bottom: 100.0,
            left: 50.0,
        };
        crop_pages(&mut doc, &[0], &margins).unwrap();
        let after = crop_view(&doc, 0, 300).unwrap();
        assert_eq!(after.margins.top.round(), 100.0);
        assert_eq!((after.width, after.height), (before.width, before.height));
        // The same pixels but for anti-aliasing: the page is drawn shifted by a part of a
        // pixel.
        let ink = |img: &RgbaImage| img.data.iter().filter(|&&c| c < 128).count();
        let differ = (before.image.data.iter())
            .zip(&after.image.data)
            .filter(|(a, b)| a.abs_diff(**b) > 96)
            .count();
        assert!(ink(&before.image) > 1000);
        assert!(
            differ * 20 < ink(&before.image),
            "{differ} of {}",
            ink(&before.image)
        );
    }

    #[test]
    fn white_margins_hug_what_the_page_shows() {
        let doc = sample_document(&SampleSpec {
            pages: 1,
            ..SampleSpec::default()
        })
        .unwrap();
        let white = white_margins(&doc, 0)
            .unwrap()
            .expect("the sample has text");
        let (_, w, h) = page_margins(&doc, 0).unwrap();
        assert!(white.top > 1.0 && white.left > 1.0 && white.right > 1.0 && white.bottom > 1.0);
        assert!(white.left + white.right < w && white.top + white.bottom < h);
    }
}
