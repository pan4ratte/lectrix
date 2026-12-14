//! A signature from a picture (Fill & Sign): a scan or photo of a signature on paper, or a
//! picture with its own transparency. The paper is made transparent, so the signature lies
//! on the page as ink does, and the picture is cropped to the signature and made no larger
//! than it needs to be.

use mupdf::Image;

use super::SignatureImage;
use crate::error::{Error, Result};
use crate::export::embedded::{Layout, Pixels, encode_png};

/// The longest side a signature's picture keeps, in pixels: about 600 dpi at the size a
/// signature is placed.
const MAX_SIDE: u32 = 1400;
/// The room left round the signature when the picture is cropped, in pixels.
const MARGIN: u32 = 4;

/// A picture file's bytes (PNG, JPEG, BMP, GIF, TIFF…) made a signature: see the module's
/// comment. Refused: a file that is no picture, or one with nothing on it.
pub fn from_file(bytes: &[u8]) -> Result<SignatureImage> {
    let image = Image::from_bytes(bytes)
        .map_err(|_| Error::InvalidArgument("the file is not a picture Lectrix can read".into()))?;
    let pixmap = image.to_pixmap()?;
    let (w, h) = (pixmap.width(), pixmap.height());
    let n = usize::from(pixmap.n());
    let alpha = pixmap.alpha();
    // Colour components: grey, RGB or CMYK (MuPDF's pictures have no other kind).
    let colors = n - usize::from(alpha);
    if !matches!(colors, 1 | 3 | 4) {
        return Err(Error::InvalidArgument(
            "the picture's colours can't be read".into(),
        ));
    }
    let stride = usize::try_from(pixmap.stride()).unwrap_or(0);
    let samples = pixmap.samples();
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as usize {
        let row = &samples[y * stride..];
        for x in 0..w as usize {
            let p = &row[x * n..x * n + n];
            let a = if alpha { p[colors] } else { 255 };
            // MuPDF's pixels with alpha are premultiplied.
            let un = |c: u8| {
                if !alpha || a == 255 {
                    c
                } else if a == 0 {
                    0
                } else {
                    ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                }
            };
            let [r, g, b] = match colors {
                1 => [un(p[0]); 3],
                3 => [un(p[0]), un(p[1]), un(p[2])],
                _ => {
                    let k = 255 - u32::from(un(p[3]));
                    let c = |v: u8| ((255 - u32::from(un(v))) * k / 255) as u8;
                    [c(p[0]), c(p[1]), c(p[2])]
                }
            };
            rgba.extend_from_slice(&[r, g, b, a]);
        }
    }
    clean(SignatureImage {
        width: w,
        height: h,
        rgba,
    })
}

/// The paper made transparent (unless the picture has transparency of its own), cropped
/// and scaled down.
pub fn clean(mut image: SignatureImage) -> Result<SignatureImage> {
    let has_alpha = image.rgba.as_chunks::<4>().0.iter().any(|p| p[3] < 250);
    if !has_alpha {
        clear_paper(&mut image);
    }
    let image = crop(image)
        .ok_or_else(|| Error::InvalidArgument("the picture has no signature on it".into()))?;
    Ok(shrink(image, MAX_SIDE))
}

/// Luminance, 0 to 255.
fn luma(p: &[u8]) -> f64 {
    0.299 * f64::from(p[0]) + 0.587 * f64::from(p[1]) + 0.114 * f64::from(p[2])
}

/// Makes what is as light as the paper transparent and the ink opaque, in between in
/// proportion, the ink's colour taken out of its blend with the paper.
fn clear_paper(image: &mut SignatureImage) {
    let (w, h) = (image.width as usize, image.height as usize);
    // The paper: the lightness of the picture's edges, the median (a signature crosses
    // the edge rarely, and a shadow in a corner doesn't decide it).
    let mut edge: Vec<f64> = Vec::new();
    for x in 0..w {
        for y in [0, h.saturating_sub(1)] {
            edge.push(luma(&image.rgba[(y * w + x) * 4..]));
        }
    }
    for y in 0..h {
        for x in [0, w.saturating_sub(1)] {
            edge.push(luma(&image.rgba[(y * w + x) * 4..]));
        }
    }
    edge.sort_by(f64::total_cmp);
    let paper = edge.get(edge.len() / 2).copied().unwrap_or(255.0).max(64.0);
    // Within 12 % of the paper is paper; 45 % darker than it is ink.
    let (clear, solid) = (paper * 0.88, paper * 0.55);
    for p in image.rgba.as_chunks_mut::<4>().0 {
        let l = luma(p);
        let a = ((clear - l) / (clear - solid)).clamp(0.0, 1.0);
        if a <= 0.0 {
            p.copy_from_slice(&[0, 0, 0, 0]);
            continue;
        }
        // c = a·ink + (1 − a)·paper, so ink = (c − (1 − a)·paper) / a, per channel, with
        // the paper as white scaled to its lightness.
        for c in &mut p[..3] {
            let v = (f64::from(*c) - (1.0 - a) * paper) / a;
            *c = v.clamp(0.0, 255.0) as u8;
        }
        p[3] = (a * 255.0).round() as u8;
    }
}

/// The picture cut to what is not transparent, with a small margin; `None` if it all is.
fn crop(image: SignatureImage) -> Option<SignatureImage> {
    let (w, h) = (image.width as usize, image.height as usize);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if image.rgba[(y * w + x) * 4 + 3] > 16 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    let m = MARGIN as usize;
    let (x0, y0) = (x0.saturating_sub(m), y0.saturating_sub(m));
    let (x1, y1) = ((x1 + m).min(w), (y1 + m).min(h));
    let mut rgba = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        rgba.extend_from_slice(&image.rgba[(y * w + x0) * 4..(y * w + x1) * 4]);
    }
    Some(SignatureImage {
        width: (x1 - x0) as u32,
        height: (y1 - y0) as u32,
        rgba,
    })
}

/// The picture no larger than `max` pixels a side, each new pixel the average of those it
/// covers (weighted by their opacity, so that the paper's colour doesn't fringe the ink).
fn shrink(image: SignatureImage, max: u32) -> SignatureImage {
    let (w, h) = (image.width, image.height);
    if w <= max && h <= max {
        return image;
    }
    let scale = f64::from(max) / f64::from(w.max(h));
    let nw = ((f64::from(w) * scale).round() as u32).max(1);
    let nh = ((f64::from(h) * scale).round() as u32).max(1);
    let mut rgba = Vec::with_capacity((nw * nh * 4) as usize);
    for ny in 0..nh {
        let sy0 = (f64::from(ny) / scale) as u32;
        let sy1 = ((f64::from(ny + 1) / scale).ceil() as u32).clamp(sy0 + 1, h);
        for nx in 0..nw {
            let sx0 = (f64::from(nx) / scale) as u32;
            let sx1 = ((f64::from(nx + 1) / scale).ceil() as u32).clamp(sx0 + 1, w);
            let mut sum = [0f64; 4];
            let mut count = 0f64;
            for y in sy0..sy1 {
                for x in sx0..sx1 {
                    let p = &image.rgba[((y * w + x) * 4) as usize..];
                    let a = f64::from(p[3]);
                    sum[0] += f64::from(p[0]) * a;
                    sum[1] += f64::from(p[1]) * a;
                    sum[2] += f64::from(p[2]) * a;
                    sum[3] += a;
                    count += 1.0;
                }
            }
            let a = sum[3];
            let c = |s: f64| if a > 0.0 { (s / a).round() as u8 } else { 0 };
            rgba.extend_from_slice(&[c(sum[0]), c(sum[1]), c(sum[2]), (a / count).round() as u8]);
        }
    }
    SignatureImage {
        width: nw,
        height: nh,
        rgba,
    }
}

/// The picture as PNG (to keep it, and to show it in the app).
pub fn to_png(image: &SignatureImage) -> Result<Vec<u8>> {
    encode_png(
        &Pixels {
            width: image.width,
            height: image.height,
            layout: Layout::Rgba,
            data: image.rgba.clone(),
            icc: None,
        },
        png::Compression::High,
    )
}

/// A signature's picture kept as PNG (by [`to_png`]), read back.
pub fn from_png(bytes: &[u8]) -> Result<SignatureImage> {
    let bad = |e: png::DecodingError| {
        Error::InvalidArgument(format!("the signature's picture can't be read: {e}"))
    };
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(bad)?;
    let mut data = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader.next_frame(&mut data).map_err(bad)?;
    data.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => data,
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        png::ColorType::Indexed => {
            return Err(Error::InvalidArgument(
                "the signature's picture can't be read".into(),
            ));
        }
    };
    if rgba.len() != (info.width * info.height * 4) as usize {
        return Err(Error::InvalidArgument(
            "the signature's picture can't be read".into(),
        ));
    }
    Ok(SignatureImage {
        width: info.width,
        height: info.height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper_with_ink() -> SignatureImage {
        // 40 × 20 light grey paper, a dark blue stroke across the middle.
        let (w, h) = (40u32, 20u32);
        let mut rgba = Vec::new();
        for y in 0..h {
            for x in 0..w {
                if (9..=10).contains(&y) && (10..30).contains(&x) {
                    rgba.extend_from_slice(&[20, 30, 120, 255]);
                } else {
                    rgba.extend_from_slice(&[235, 235, 230, 255]);
                }
            }
        }
        SignatureImage {
            width: w,
            height: h,
            rgba,
        }
    }

    #[test]
    fn the_paper_goes_and_the_ink_stays() {
        let cleaned = clean(paper_with_ink()).unwrap();
        // Cropped to the stroke, with the margin.
        assert_eq!(
            (cleaned.width, cleaned.height),
            (20 + 2 * MARGIN, 2 + 2 * MARGIN)
        );
        let at = |x: u32, y: u32| &cleaned.rgba[((y * cleaned.width + x) * 4) as usize..][..4];
        assert_eq!(at(0, 0)[3], 0);
        let ink = at(MARGIN + 5, MARGIN);
        assert_eq!(ink[3], 255);
        assert!(ink[2] > ink[0], "{ink:?}");
    }

    #[test]
    fn a_blank_picture_is_refused() {
        let blank = SignatureImage {
            width: 4,
            height: 4,
            rgba: [250u8, 250, 250, 255].repeat(16),
        };
        assert!(clean(blank).is_err());
    }

    #[test]
    fn large_pictures_are_shrunk_and_kept_as_png() {
        let big = SignatureImage {
            width: 3000,
            height: 10,
            rgba: [0u8, 0, 0, 255].repeat(30_000),
        };
        let small = shrink(big, MAX_SIDE);
        assert_eq!((small.width, small.height), (MAX_SIDE, 5));
        let back = from_png(&to_png(&small).unwrap()).unwrap();
        assert_eq!(back, small);
    }
}
