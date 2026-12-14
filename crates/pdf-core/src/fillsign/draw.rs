//! What Fill & Sign items draw, in their own space: points of the page as shown, x to the
//! right and y up, the origin at a text item's first baseline (its left end) and at the
//! bottom-left corner of every other item. Marks, lines and ovals are drawn as Acrobat draws
//! them (strokes with round caps, a dot filled), in proportions read from its files.

use std::fmt::Write as _;

use mupdf::Buffer;
use mupdf::pdf::{PdfDocument, PdfObject};

use super::{ItemKind, SignatureImage, Strokes};
use crate::annot::Rgb;
use crate::annot::ink::simplify;
use crate::error::Result;
use crate::forms::appearance::{circle, color_op, num};
use crate::geometry::{Point, Rect};
use crate::objects;

/// A text line's box above its baseline and below it, in ems (Acrobat's).
pub const ASCENT: f64 = 1.04;
pub const DESCENT: f64 = 0.325;
/// The height Acrobat gives a line in `/Size`, in ems.
pub const LINE_BOX: f64 = 1.365;
/// A check's or cross's stroke, as a part of its side.
const MARK_STROKE: f64 = 0.1;
/// A line item's height, in strokes.
pub const LINE_HEIGHT: f64 = 5.1;

/// A check, cross or dot filling a square of side `s`.
pub(crate) fn mark(kind: ItemKind, s: f64, color: Rgb) -> String {
    let t = s * MARK_STROKE;
    let p = |x: f64, y: f64| format!("{} {}", num(x * s), num(y * s));
    match kind {
        ItemKind::Dot => format!(
            "q\n{}{}f\nQ\n",
            color_op(color, false),
            circle(s / 2.0, s / 2.0, s * 0.3)
        ),
        ItemKind::Cross => format!(
            "q\n{}{} w 1 J 1 j\n{} m\n{} l\n{} m\n{} l\nS\nQ\n",
            color_op(color, true),
            num(t),
            p(0.1, 0.1),
            p(0.9, 0.9),
            p(0.9, 0.1),
            p(0.1, 0.9)
        ),
        _ => format!(
            "q\n{}{} w 1 J 1 j\n{} m\n{} l\n{} l\nS\nQ\n",
            color_op(color, true),
            num(t),
            p(0.1, 0.5),
            p(1.0 / 3.0, 0.1),
            p(0.9, 0.9)
        ),
    }
}

/// A line across a box `w` wide, `t` thick, in the middle of its height `h`.
pub(crate) fn line(w: f64, h: f64, t: f64, color: Rgb) -> String {
    format!(
        "q\n{}{} w 1 J\n{} {y} m\n{} {y} l\nS\nQ\n",
        color_op(color, true),
        num(t),
        num(t),
        num((w - t).max(t)),
        y = num(h / 2.0)
    )
}

/// An oval round an answer: a box `w` by `h` with round ends, its stroke `t` inside it
/// (Acrobat's rounded rectangle).
pub(crate) fn oval(w: f64, h: f64, t: f64, color: Rgb) -> String {
    let (x0, y0, x1, y1) = (t, t, (w - t).max(t), (h - t).max(t));
    let r = ((y1 - y0) / 2.0).min((x1 - x0) / 2.0).max(0.0);
    let k = r * (1.0 - 0.552_284_75);
    let mut out = format!("q\n{}{} w 1 J 1 j\n", color_op(color, true), num(t));
    let _ = writeln!(out, "{} {} m", num(x0 + r), num(y0));
    let _ = writeln!(out, "{} {} l", num(x1 - r), num(y0));
    let _ = writeln!(
        out,
        "{} {} {} {} {} {} c",
        num(x1 - k),
        num(y0),
        num(x1),
        num(y0 + k),
        num(x1),
        num(y0 + r)
    );
    let _ = writeln!(out, "{} {} l", num(x1), num(y1 - r));
    let _ = writeln!(
        out,
        "{} {} {} {} {} {} c",
        num(x1),
        num(y1 - k),
        num(x1 - k),
        num(y1),
        num(x1 - r),
        num(y1)
    );
    let _ = writeln!(out, "{} {} l", num(x0 + r), num(y1));
    let _ = writeln!(
        out,
        "{} {} {} {} {} {} c",
        num(x0 + k),
        num(y1),
        num(x0),
        num(y1 - k),
        num(x0),
        num(y1 - r)
    );
    let _ = writeln!(out, "{} {} l", num(x0), num(y0 + r));
    let _ = writeln!(
        out,
        "{} {} {} {} {} {} c",
        num(x0),
        num(y0 + k),
        num(x0 + k),
        num(y0),
        num(x0 + r),
        num(y0)
    );
    out += "h\nS\nQ\n";
    out
}

/// A drawn signature scaled by `k` (its drawing's units to points): each stroke a smooth
/// curve through its points, with round ends. Returns the drawing and its box.
pub(crate) fn strokes(ink: &Strokes, k: f64, color: Rgb) -> (String, Rect) {
    let t = (ink.pen * k).max(0.2);
    let h = ink.height * k;
    let mut out = format!("q\n{}{} w 1 J 1 j\n", color_op(color, true), num(t));
    let mut bounds = Rect::new(0.0, 0.0, ink.width * k, h);
    for stroke in &ink.lines {
        let points: Vec<Point> = stroke
            .iter()
            .map(|[x, y]| Point::new(x * k, h - y * k))
            .collect();
        // Points closer to the curve than a fifth of a point add nothing.
        let points = if points.len() > 2 {
            simplify(&points, 0.2)
        } else {
            points
        };
        let Some(first) = points.first() else {
            continue;
        };
        for p in &points {
            bounds = bounds.union(&Rect::new(p.x, p.y, p.x, p.y).expand(t / 2.0));
        }
        let _ = writeln!(out, "{} {} m", num(first.x), num(first.y));
        if points.len() == 1 {
            // A dot: a stroke of no length, drawn by its round ends.
            let _ = writeln!(out, "{} {} l", num(first.x), num(first.y));
            continue;
        }
        // Through the midpoints, each point a quadratic curve's control point, written as a
        // cubic one.
        let mut from = *first;
        for i in 1..points.len() - 1 {
            let c = points[i];
            let next = points[i + 1];
            let to = Point::new((c.x + next.x) / 2.0, (c.y + next.y) / 2.0);
            let c1 = Point::new(
                from.x + (c.x - from.x) * 2.0 / 3.0,
                from.y + (c.y - from.y) * 2.0 / 3.0,
            );
            let c2 = Point::new(
                to.x + (c.x - to.x) * 2.0 / 3.0,
                to.y + (c.y - to.y) * 2.0 / 3.0,
            );
            let _ = writeln!(
                out,
                "{} {} {} {} {} {} c",
                num(c1.x),
                num(c1.y),
                num(c2.x),
                num(c2.y),
                num(to.x),
                num(to.y)
            );
            from = to;
        }
        let last = points[points.len() - 1];
        let _ = writeln!(out, "{} {} l", num(last.x), num(last.y));
    }
    out += "S\nQ\n";
    (out, bounds)
}

/// A signature's picture as an image XObject: its colours, and its transparency as a soft
/// mask, both compressed.
pub(crate) fn image_xobject(doc: &mut PdfDocument, image: &SignatureImage) -> Result<PdfObject> {
    let pixels = (image.width as usize) * (image.height as usize);
    let mut rgb = Vec::with_capacity(pixels * 3);
    let mut alpha = Vec::with_capacity(pixels);
    for px in image.rgba.as_chunks::<4>().0.iter().take(pixels) {
        rgb.extend_from_slice(&px[..3]);
        alpha.push(px[3]);
    }
    let width = i32::try_from(image.width).unwrap_or(i32::MAX);
    let height = i32::try_from(image.height).unwrap_or(i32::MAX);
    let stream = |doc: &mut PdfDocument, data: &[u8], space: &str| -> Result<PdfObject> {
        let mut dict = doc.new_dict()?;
        dict.dict_put("Type", PdfObject::new_name("XObject")?)?;
        dict.dict_put("Subtype", PdfObject::new_name("Image")?)?;
        dict.dict_put("Width", PdfObject::new_int(width)?)?;
        dict.dict_put("Height", PdfObject::new_int(height)?)?;
        dict.dict_put("ColorSpace", PdfObject::new_name(space)?)?;
        dict.dict_put("BitsPerComponent", PdfObject::new_int(8)?)?;
        dict.dict_put("Filter", PdfObject::new_name("FlateDecode")?)?;
        let data = crate::ffi::compress::deflate(data, 9)?;
        Ok(doc.add_stream(&Buffer::from_copied_bytes(&data)?, Some(&dict), true)?)
    };
    let mask = stream(doc, &alpha, "DeviceGray")?;
    let mut picture = stream(doc, &rgb, "DeviceRGB")?;
    picture.dict_put("SMask", mask)?;
    Ok(picture)
}

/// A picture drawn over a box `w` by `h`, as image `/Im0`.
pub(crate) fn picture(w: f64, h: f64) -> String {
    format!("q\n{} 0 0 {} 0 0 cm\n/Im0 Do\nQ\n", num(w), num(h))
}

/// A resource dictionary with `/XObject << /Im0 image >>`.
pub(crate) fn picture_resources(doc: &PdfDocument, image: PdfObject) -> Result<PdfObject> {
    let mut xobjects = doc.new_dict()?;
    xobjects.dict_put("Im0", image)?;
    let mut resources = doc.new_dict()?;
    resources.dict_put("XObject", xobjects)?;
    let mut procs = doc.new_array()?;
    procs.array_push(PdfObject::new_name("PDF")?)?;
    procs.array_push(PdfObject::new_name("ImageC")?)?;
    resources.dict_put("ProcSet", procs)?;
    Ok(resources)
}

/// A resource dictionary with `/Font fonts` and the text procedure sets.
pub(crate) fn text_resources(doc: &PdfDocument, fonts: PdfObject) -> Result<PdfObject> {
    let mut resources = doc.new_dict()?;
    resources.dict_put("Font", fonts)?;
    let mut procs = doc.new_array()?;
    procs.array_push(PdfObject::new_name("PDF")?)?;
    procs.array_push(PdfObject::new_name("Text")?)?;
    resources.dict_put("ProcSet", procs)?;
    Ok(resources)
}

/// `values` as a PDF array of reals.
pub(crate) fn reals(doc: &PdfDocument, values: &[f64]) -> Result<PdfObject> {
    objects::real_array(doc, values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_drawn_in_acrobats_proportions() {
        let check = mark(ItemKind::Check, 10.0, Rgb::BLACK);
        assert!(
            check.contains("1 w 1 J 1 j\n1 5 m\n3.3333 1 l\n9 9 l\nS"),
            "{check}"
        );
        let cross = mark(ItemKind::Cross, 10.0, Rgb::BLACK);
        assert!(cross.contains("1 1 m\n9 9 l\n9 1 m\n1 9 l\nS"), "{cross}");
        assert!(mark(ItemKind::Dot, 10.0, Rgb::BLACK).contains("f\n"));
    }

    #[test]
    fn an_oval_has_round_ends_inside_its_box() {
        let o = oval(60.0, 27.0, 3.0, Rgb::BLACK);
        // The ends are half the inner height round: 10.5.
        assert!(o.contains("3 w 1 J 1 j\n13.5 3 m\n46.5 3 l"), "{o}");
        assert!(o.ends_with("h\nS\nQ\n"));
    }

    #[test]
    fn strokes_are_scaled_and_turned_up() {
        let ink = Strokes {
            width: 100.0,
            height: 50.0,
            pen: 2.0,
            lines: vec![
                vec![[0.0, 0.0], [50.0, 25.0], [100.0, 50.0]],
                vec![[10.0, 10.0]],
            ],
        };
        let (s, bounds) = strokes(&ink, 0.5, Rgb::BLACK);
        // y down in the drawing, up in the page: (0, 0) is the top-left corner.
        assert!(s.contains("0 25 m"), "{s}");
        assert!(s.contains("50 0 l"), "{s}");
        // The dot is a stroke of no length.
        assert!(s.contains("5 20 m\n5 20 l"), "{s}");
        assert_eq!((bounds.x1, bounds.y1), (50.5, 25.5));
    }
}
