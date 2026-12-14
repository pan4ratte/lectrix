//! Finding fields (Prepare form's Find fields, section 6.15): the fields a flat form asks
//! for, proposed from what its page draws, as Acrobat's form field recognition does. A
//! page's content (not its annotations) is run through a device that keeps its straight
//! lines, boxes and small circles, and its text is read from the same display list; then:
//!
//! - **Boxes:** closed rectangles, whether drawn as rectangles or made by lines that meet
//!   (a table's grid), are found on a lattice of the lines. An empty box is a text field
//!   (a small square a checkbox; a row of three or more small boxes side by side one comb
//!   field); a box with a label in it gets a field in its empty part, below the label, at
//!   its right or above a caption at the bottom.
//! - **Lines to write on:** a line, a run of underscores or a dot leader is a text field
//!   above it, in each stretch the text on it leaves free; not a box's bottom edge, a
//!   table's rule with three or more texts on it, or a heading's rule.
//! - **Marks:** a box glyph (☐, ❏) is a checkbox; small circles drawn in a row or a column
//!   are a group of radio buttons, a single one a checkbox.
//!
//! Each field is named from its label: the text at its left (a checkbox's: at its right),
//! else under it (a caption), else above; in a table, its column's heading and its row
//! ("QuantityRow1"), as Acrobat names them. A label of a date makes a date field, of a
//! signature a signature field. The tooltip is the label as it stands. Scans have no
//! lines or text to read and wait for OCR. All coordinates are view space at zoom 1.

use std::cell::RefCell;
use std::rc::Rc;

use mupdf::{
    ColorParams, Colorspace, Device, DisplayList, Matrix, NativeDevice, Path, PathWalker,
    StrokeState, Text as Glyphs, TextPageFlags,
};

use super::create::NewKind;
use crate::error::Result;
use crate::geometry::Rect;

/// A field proposed for a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub page: usize,
    pub kind: NewKind,
    /// `[x0, y0, x1, y1]` in view space at zoom 1.
    pub rect: [f64; 4],
    /// From its label; `None` when it has none (the kind's next name).
    pub name: Option<String>,
    /// Its label as the page has it, for its tooltip (`/TU`); empty when it has none.
    pub tooltip: String,
    /// A comb field's number of boxes.
    pub comb: Option<u32>,
    pub multiline: bool,
    /// Radio buttons with the same number on a page are one group.
    pub group: Option<u32>,
    /// A radio button's value when on, from its label.
    pub choice: Option<String>,
}

/// Lines farther apart than this are told apart, in points.
const TOL: f64 = 1.5;
/// A page drawing more lines than this is a drawing, not a form: only its text is used.
const MAX_SEGMENTS: usize = 6000;
/// The most cells the lattice of a page's lines may have.
const MAX_LATTICE: usize = 400_000;
/// Characters drawn as an empty box.
const BOX_GLYPHS: [char; 11] = ['☐', '□', '▢', '❏', '❐', '❑', '❒', '◻', '◽', '⬜', '⬚'];

/// Proposes the fields of page `page` from its content's display list (without its
/// annotations and form fields), leaving out any that would overlap `existing` (the page's
/// widgets, view space). In reading order.
pub fn find_fields(list: &DisplayList, page: usize, existing: &[[f64; 4]]) -> Result<Vec<Found>> {
    let b = list.bounds();
    let bounds = Rect::new(b.x0.into(), b.y0.into(), b.x1.into(), b.y1.into());
    let ink = read_ink(list, &bounds)?;
    let text = read_text(list)?;
    Ok(propose(page, &bounds, &ink, &text, existing))
}

/// A line to write on that a page draws, a run of underscores or a dot leader, from `x0`
/// to `x1` at `y` (view space at zoom 1): where Fill & Sign puts text clicked on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WritingLine {
    pub x0: f64,
    pub x1: f64,
    pub y: f64,
}

/// Every line to write on of a page, from its content's display list, whether or not
/// [`find_fields`] makes a field of it.
pub fn writing_lines(list: &DisplayList) -> Result<Vec<WritingLine>> {
    let b = list.bounds();
    let bounds = Rect::new(b.x0.into(), b.y0.into(), b.x1.into(), b.y1.into());
    let ink = read_ink(list, &bounds)?;
    let text = read_text(list)?;
    let mut rules = text.rules;
    if !ink.full {
        rules.extend(merged_rules(&ink.h));
    }
    Ok(rules
        .into_iter()
        .map(|r| WritingLine {
            x0: r.x0,
            x1: r.x1,
            y: r.y,
        })
        .collect())
}

// ----- What the page draws -----

/// A horizontal (`pos` its y, `a..b` its x) or vertical line.
#[derive(Debug, Clone, Copy)]
struct Seg {
    pos: f64,
    a: f64,
    b: f64,
    /// Its thickness.
    width: f64,
    /// Drawn as a line (a stroke or a thin fill), not the edge of a filled box: it can be a
    /// line to write on.
    rule: bool,
}

#[derive(Default)]
struct Ink {
    h: Vec<Seg>,
    v: Vec<Seg>,
    circles: Vec<Rect>,
    /// Box glyphs of symbol fonts, whose characters can't be trusted: found by their shape.
    glyphs: Vec<Rect>,
    /// Drawing that is no line or box (curves, shapes, dark bars) and images: a field's
    /// space has none, so a figure's or a map's frame is no field.
    marks: Vec<Rect>,
    full: bool,
}

/// The most marks kept.
const MAX_MARKS: usize = 20_000;

/// Fonts of symbols (ZapfDingbats, Wingdings, Webdings): their characters say nothing of
/// what they draw (MuPDF reads ZapfDingbats' box as "J"), and they are no label's.
fn symbolic(font: &str) -> bool {
    let name = font.to_lowercase();
    ["dingbat", "wingding", "webding"]
        .iter()
        .any(|w| name.contains(w))
}

/// Whether a glyph's outline is an empty box: straight lines only, square, with a hole at
/// least half its width.
fn hollow_square(subs: &[Sub]) -> Option<Rect> {
    if subs.len() < 2 || subs.iter().any(|s| s.curves > 0 || s.pts.len() < 3) {
        return None;
    }
    let all: Vec<(f64, f64)> = subs.iter().flat_map(|s| s.pts.iter().copied()).collect();
    let outer = bounds_of(&all);
    if !squarish(&outer, 4.0, 30.0) {
        return None;
    }
    subs.iter()
        .map(|s| bounds_of(&s.pts))
        .any(|r| {
            squarish(&r, 2.0, 30.0)
                && r.width() >= 0.5 * outer.width()
                && r.width() < outer.width() - 0.2
        })
        .then_some(outer)
}

#[derive(Default)]
struct Sub {
    pts: Vec<(f64, f64)>,
    curves: usize,
    closed: bool,
}

/// Collects a path's subpaths in device space.
struct Walker {
    m: Matrix,
    subs: Vec<Sub>,
}

impl Walker {
    fn point(&mut self, x: f32, y: f32) {
        let (x, y) = self.m.transform_xy(x, y);
        let p = (f64::from(x), f64::from(y));
        match self.subs.last_mut() {
            Some(sub) if !sub.closed => sub.pts.push(p),
            _ => self.subs.push(Sub {
                pts: vec![p],
                ..Sub::default()
            }),
        }
    }
}

impl PathWalker for Walker {
    fn move_to(&mut self, x: f32, y: f32) {
        self.subs.push(Sub::default());
        self.point(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.point(x, y);
    }
    fn curve_to(&mut self, _cx1: f32, _cy1: f32, _cx2: f32, _cy2: f32, ex: f32, ey: f32) {
        self.point(ex, ey);
        if let Some(sub) = self.subs.last_mut() {
            sub.curves += 1;
        }
    }
    fn close(&mut self) {
        if let Some(sub) = self.subs.last_mut() {
            sub.closed = true;
        }
    }
}

struct Collector {
    ink: Rc<RefCell<Ink>>,
    /// The page's area: a box of 40% of it or more is a background.
    area: f64,
}

/// How light a colour is, 0 (black) to 1 (white).
fn lightness(cs: &Colorspace, c: &[f32]) -> f64 {
    let v = |i: usize| f64::from(c.get(i).copied().unwrap_or(0.0));
    match cs.n() {
        1 if cs.name().contains("Gray") => v(0),
        // A separation's tint: 1 is full ink.
        1 => 1.0 - v(0),
        3 => (v(0) + v(1) + v(2)) / 3.0,
        4 => 1.0 - ((v(0) + v(1) + v(2)) / 3.0 + v(3)).min(1.0),
        _ => 0.0,
    }
}

fn bounds_of(pts: &[(f64, f64)]) -> Rect {
    let mut r = Rect::new(
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for &(x, y) in pts {
        r.x0 = r.x0.min(x);
        r.y0 = r.y0.min(y);
        r.x1 = r.x1.max(x);
        r.y1 = r.y1.max(y);
    }
    r
}

/// The rectangle a closed subpath of straight lines draws, if it is one.
fn as_rect(pts: &[(f64, f64)]) -> Option<Rect> {
    let mut p: Vec<(f64, f64)> = Vec::with_capacity(5);
    for &q in pts {
        if p.last()
            .is_none_or(|l: &(f64, f64)| (l.0 - q.0).abs() > 0.01 || (l.1 - q.1).abs() > 0.01)
        {
            p.push(q);
        }
    }
    if p.len() == 5 && (p[0].0 - p[4].0).abs() < 0.01 && (p[0].1 - p[4].1).abs() < 0.01 {
        p.pop();
    }
    if p.len() != 4 {
        return None;
    }
    let straight = (0..4).all(|i| {
        let (a, b) = (p[i], p[(i + 1) % 4]);
        (a.0 - b.0).abs() < 0.3 || (a.1 - b.1).abs() < 0.3
    });
    straight.then(|| bounds_of(&p))
}

fn squarish(r: &Rect, min: f64, max: f64) -> bool {
    let (w, h) = (r.width(), r.height());
    w >= min && w <= max && h >= min && h <= max && w / h > 0.8 && w / h < 1.25
}

impl Collector {
    fn add(&self, path: &Path, ctm: Matrix, stroke: Option<f64>, light: f64) {
        let mut walker = Walker {
            m: ctm,
            subs: Vec::new(),
        };
        if path.walk(&mut walker).is_err() {
            return;
        }
        let mut ink = self.ink.borrow_mut();
        if ink.full {
            return;
        }
        for sub in &walker.subs {
            let pts = &sub.pts;
            if pts.len() < 2 {
                continue;
            }
            let bbox = bounds_of(pts);
            let (first, last) = (pts[0], pts[pts.len() - 1]);
            let closed =
                sub.closed || ((first.0 - last.0).abs() < 0.5 && (first.1 - last.1).abs() < 0.5);
            let area = bbox.width() * bbox.height();
            let mark = |ink: &mut Ink| {
                if ink.marks.len() < MAX_MARKS && bbox.width().max(bbox.height()) >= 1.0 {
                    ink.marks.push(bbox);
                }
            };
            if sub.curves > 0 {
                match stroke {
                    Some(_) if closed && sub.curves >= 3 && squarish(&bbox, 5.0, 22.0) => {
                        ink.circles.push(bbox);
                    }
                    // A box with rounded corners.
                    Some(width) if closed && bbox.width() >= 20.0 && bbox.height() >= 10.0 => {
                        box_edges(&mut ink, &bbox, width, true);
                    }
                    None if closed
                        && (0.6..0.98).contains(&light)
                        && bbox.width() >= 20.0
                        && bbox.height() >= 10.0
                        && area < 0.4 * self.area =>
                    {
                        box_edges(&mut ink, &bbox, 0.0, false);
                    }
                    _ => mark(&mut ink),
                }
                continue;
            }
            match stroke {
                Some(width) => {
                    let mut straight = true;
                    for pair in pts.windows(2) {
                        straight &= add_line(&mut ink, pair[0], pair[1], width);
                    }
                    if sub.closed {
                        straight &= add_line(&mut ink, last, first, width);
                    }
                    if !straight {
                        mark(&mut ink);
                    }
                }
                None => {
                    let Some(r) = (if closed { as_rect(pts) } else { None }) else {
                        mark(&mut ink);
                        continue;
                    };
                    let (w, h) = (r.width(), r.height());
                    if h <= 3.0 && w >= 3.0 * h.max(0.3) {
                        if light < 0.9 {
                            ink.h.push(Seg {
                                pos: (r.y0 + r.y1) / 2.0,
                                a: r.x0,
                                b: r.x1,
                                width: h,
                                rule: true,
                            });
                        }
                    } else if w <= 3.0 && h >= 3.0 * w.max(0.3) {
                        if light < 0.9 {
                            ink.v.push(Seg {
                                pos: (r.x0 + r.x1) / 2.0,
                                a: r.y0,
                                b: r.y1,
                                width: w,
                                rule: true,
                            });
                        }
                    } else if area < 0.4 * self.area && (0.6..0.97).contains(&light) {
                        // A tinted box, a field's background. White ones are left out:
                        // some files put one behind every word.
                        box_edges(&mut ink, &r, 0.0, false);
                    } else if light < 0.6 && area < 0.4 * self.area {
                        // A dark bar, a chart's.
                        mark(&mut ink);
                    }
                }
            }
        }
        if ink.h.len() + ink.v.len() > MAX_SEGMENTS {
            ink.full = true;
        }
    }
}

/// Keeps a straight line across or down; returns whether it was one (or a dot).
fn add_line(ink: &mut Ink, p: (f64, f64), q: (f64, f64), width: f64) -> bool {
    let (dx, dy) = ((q.0 - p.0).abs(), (q.1 - p.1).abs());
    if dx < 2.0 && dy < 2.0 {
        return true;
    }
    if dy <= 0.6 && dx >= 2.0 {
        ink.h.push(Seg {
            pos: (p.1 + q.1) / 2.0,
            a: p.0.min(q.0),
            b: p.0.max(q.0),
            width,
            rule: true,
        });
    } else if dx <= 0.6 && dy >= 2.0 {
        ink.v.push(Seg {
            pos: (p.0 + q.0) / 2.0,
            a: p.1.min(q.1),
            b: p.1.max(q.1),
            width,
            rule: true,
        });
    } else {
        return false;
    }
    true
}

fn box_edges(ink: &mut Ink, r: &Rect, width: f64, rule: bool) {
    for (pos, a, b) in [(r.y0, r.x0, r.x1), (r.y1, r.x0, r.x1)] {
        ink.h.push(Seg {
            pos,
            a,
            b,
            width,
            rule,
        });
    }
    for (pos, a, b) in [(r.x0, r.y0, r.y1), (r.x1, r.y0, r.y1)] {
        ink.v.push(Seg {
            pos,
            a,
            b,
            width,
            rule,
        });
    }
}

impl Collector {
    /// An image's place, as a mark.
    fn image(&mut self, cmt: &Matrix, alpha: f32) {
        if alpha < 0.1 {
            return;
        }
        let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(x, y)| {
            let (x, y) = cmt.transform_xy(x, y);
            (f64::from(x), f64::from(y))
        });
        let r = bounds_of(&corners);
        let mut ink = self.ink.borrow_mut();
        // A page's scan (its form's lines in it, its text recognized over it) is no
        // figure.
        if ink.marks.len() < MAX_MARKS && area(&r) < 0.85 * self.area {
            ink.marks.push(r);
        }
    }
}

impl NativeDevice for Collector {
    fn fill_image(&mut self, _img: &mupdf::Image, cmt: Matrix, alpha: f32, _cp: ColorParams) {
        self.image(&cmt, alpha);
    }

    fn fill_image_mask(
        &mut self,
        _img: &mupdf::Image,
        cmt: Matrix,
        _color_space: &Colorspace,
        _color: &[f32],
        alpha: f32,
        _cp: ColorParams,
    ) {
        self.image(&cmt, alpha);
    }

    fn fill_text(
        &mut self,
        text: &Glyphs,
        cmt: Matrix,
        _color_space: &Colorspace,
        _color: &[f32],
        alpha: f32,
        _cp: ColorParams,
    ) {
        if alpha < 0.1 {
            return;
        }
        for span in text.spans() {
            let font = span.font();
            if !symbolic(font.name()) {
                continue;
            }
            let trm = span.trm();
            for item in span.items() {
                if item.gid() < 0 {
                    continue;
                }
                let mut m = trm.clone();
                m.e = item.x();
                m.f = item.y();
                let Ok(Some(outline)) = font.outline_glyph_with_ctm(item.gid(), &(m * &cmt)) else {
                    continue;
                };
                let mut walker = Walker {
                    m: Matrix::IDENTITY,
                    subs: Vec::new(),
                };
                if outline.walk(&mut walker).is_ok()
                    && let Some(r) = hollow_square(&walker.subs)
                {
                    self.ink.borrow_mut().glyphs.push(r);
                }
            }
        }
    }

    fn fill_path(
        &mut self,
        path: &Path,
        _even_odd: bool,
        cmt: Matrix,
        color_space: &Colorspace,
        color: &[f32],
        alpha: f32,
        _cp: ColorParams,
    ) {
        if alpha >= 0.1 {
            self.add(path, cmt, None, lightness(color_space, color));
        }
    }

    fn stroke_path(
        &mut self,
        path: &Path,
        stroke_state: &StrokeState,
        cmt: Matrix,
        color_space: &Colorspace,
        color: &[f32],
        alpha: f32,
        _cp: ColorParams,
    ) {
        let light = lightness(color_space, color);
        // White lines draw nothing on a white page.
        if alpha < 0.1 || light > 0.92 {
            return;
        }
        let scale = f64::from((cmt.a * cmt.d - cmt.b * cmt.c).abs()).sqrt();
        let width = f64::from(stroke_state.line_width()) * scale;
        self.add(path, cmt, Some(width), light);
    }
}

fn read_ink(list: &DisplayList, bounds: &Rect) -> Result<Ink> {
    let ink = Rc::new(RefCell::new(Ink::default()));
    {
        let device = Device::from_native(Collector {
            ink: Rc::clone(&ink),
            area: bounds.width() * bounds.height(),
        })?;
        list.run(&device, &Matrix::IDENTITY, mupdf::Rect::INF)?;
    }
    let ink = ink.take();
    Ok(ink)
}

// ----- The page's text -----

#[derive(Debug, Clone)]
struct Ch {
    c: char,
    r: Rect,
    /// The baseline's y.
    base: f64,
    size: f64,
    bold: bool,
}

/// Words of one line not far apart: a label.
#[derive(Debug, Clone)]
struct Phrase {
    text: String,
    r: Rect,
    size: f64,
    bold: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum RuleKind {
    Line,
    Underscores,
    Leader,
}

/// A line to write on: drawn, or a run of underscores or dots.
#[derive(Debug, Clone, Copy)]
struct Rule {
    x0: f64,
    x1: f64,
    y: f64,
    width: f64,
    /// The size of the text it is part of.
    size: Option<f64>,
    kind: RuleKind,
}

#[derive(Default)]
struct Text {
    phrases: Vec<Phrase>,
    rules: Vec<Rule>,
    /// Box glyphs, as the box each draws.
    glyphs: Vec<Rect>,
}

fn read_text(list: &DisplayList) -> Result<Text> {
    let page = list.to_text_page(TextPageFlags::empty())?;
    let mut text = Text::default();
    for block in page.blocks() {
        for line in block.lines() {
            let mut chars = Vec::new();
            let mut upright = 0usize;
            for ch in line.chars() {
                let Some(c) = ch.char() else { continue };
                let q = ch.quad();
                let (dx, dy) = (q.ur.x - q.ul.x, q.ur.y - q.ul.y);
                if dx > 0.0 && dy.abs() <= 0.1 * dx + 0.01 {
                    upright += 1;
                }
                let xs = [q.ul.x, q.ur.x, q.ll.x, q.lr.x];
                let ys = [q.ul.y, q.ur.y, q.ll.y, q.lr.y];
                let min = |v: [f32; 4]| f64::from(v.iter().copied().fold(f32::INFINITY, f32::min));
                let max =
                    |v: [f32; 4]| f64::from(v.iter().copied().fold(f32::NEG_INFINITY, f32::max));
                let font = ch.font();
                if font.as_ref().is_some_and(|f| symbolic(f.name())) {
                    continue;
                }
                let bold = font.is_some_and(|f| {
                    let n = f.name();
                    ["Bold", "Black", "Heavy", "Semibold", "Demi"]
                        .iter()
                        .any(|w| n.contains(w))
                });
                chars.push(Ch {
                    c,
                    r: Rect::new(min(xs), min(ys), max(xs), max(ys)),
                    base: f64::from(ch.origin().y),
                    size: f64::from(ch.size()),
                    bold,
                });
            }
            // Turned text is not a form's.
            if chars.is_empty() || upright * 2 < chars.len() {
                continue;
            }
            split_line(&chars, &mut text);
        }
    }
    Ok(text)
}

fn is_leader(c: char) -> bool {
    matches!(c, '.' | '…' | '·')
}

/// Splits a line of text into phrases, rules and box glyphs.
fn split_line(chars: &[Ch], text: &mut Text) {
    let n = chars.len();
    let mut cur: Vec<&Ch> = Vec::new();
    let flush = |cur: &mut Vec<&Ch>, text: &mut Text| {
        let solid: Vec<&&Ch> = cur.iter().filter(|c| !c.c.is_whitespace()).collect();
        if !solid.is_empty() {
            let mut r = solid[0].r;
            for c in &solid {
                r = r.union(&c.r);
            }
            let s: String = cur.iter().map(|c| c.c).collect();
            let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
            let size = solid.iter().map(|c| c.size).fold(0.0, f64::max);
            let bold = solid.iter().filter(|c| c.bold).count() * 2 > solid.len();
            text.phrases.push(Phrase {
                text: s,
                r,
                size,
                bold,
            });
        }
        cur.clear();
    };
    let mut i = 0;
    while i < n {
        let ch = &chars[i];
        // A run of underscores or dots (spaces between them allowed).
        let run_of = |pred: &dyn Fn(char) -> bool| {
            let mut j = i;
            let mut last = i;
            let mut count = 0;
            while j < n {
                if pred(chars[j].c) {
                    last = j;
                    count += if chars[j].c == '…' { 3 } else { 1 };
                } else if !(chars[j].c == ' ' && j + 1 < n && pred(chars[j + 1].c)) {
                    break;
                }
                j += 1;
            }
            (last, count)
        };
        if ch.c == '_' {
            let (last, count) = run_of(&|c| c == '_');
            let (x0, x1) = (ch.r.x0, chars[last].r.x1);
            if count >= 3 && x1 - x0 >= 15.0 {
                flush(&mut cur, text);
                text.rules.push(Rule {
                    x0,
                    x1,
                    y: ch.base + 0.15 * ch.size,
                    width: 0.0,
                    size: Some(ch.size),
                    kind: RuleKind::Underscores,
                });
                i = last + 1;
                continue;
            }
        }
        if is_leader(ch.c) {
            let (last, count) = run_of(&is_leader);
            if count >= 8 {
                flush(&mut cur, text);
                // A table of contents' leader ends at a page number.
                let after: String = chars[last + 1..]
                    .iter()
                    .map(|c| c.c)
                    .collect::<String>()
                    .trim()
                    .to_owned();
                let number = !after.is_empty()
                    && after
                        .chars()
                        .all(|c| c.is_ascii_digit() || "ivxlcdmIVXLCDM".contains(c));
                if !number {
                    text.rules.push(Rule {
                        x0: ch.r.x0,
                        x1: chars[last].r.x1,
                        y: ch.base + 0.05 * ch.size,
                        width: 0.0,
                        size: Some(ch.size),
                        kind: RuleKind::Leader,
                    });
                }
                i = last + 1;
                continue;
            }
        }
        if BOX_GLYPHS.contains(&ch.c) {
            flush(&mut cur, text);
            let side = ch.r.width().min(0.75 * ch.size);
            let cx = (ch.r.x0 + ch.r.x1) / 2.0;
            let bottom = ch.base + 0.02 * ch.size;
            text.glyphs.push(Rect::new(
                cx - side / 2.0,
                bottom - side,
                cx + side / 2.0,
                bottom,
            ));
            i += 1;
            continue;
        }
        if !ch.c.is_whitespace()
            && let Some(prev) = cur.iter().rev().find(|c| !c.c.is_whitespace())
            && ch.r.x0 - prev.r.x1 > 0.9 * ch.size.max(prev.size)
        {
            // A wide gap: another phrase.
            flush(&mut cur, text);
        }
        cur.push(ch);
        i += 1;
    }
    flush(&mut cur, text);
}

// ----- Boxes: the lattice of the page's lines -----

/// Groups coordinates closer than [`TOL`]; returns each group's mean, in order.
fn cluster(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    let mut out: Vec<(f64, usize)> = Vec::new();
    for v in values {
        match out.last_mut() {
            Some((sum, n)) if v - *sum / *n as f64 <= TOL => {
                *sum += v;
                *n += 1;
            }
            _ => out.push((v, 1)),
        }
    }
    out.into_iter().map(|(s, n)| s / n as f64).collect()
}

fn nearest(centers: &[f64], v: f64) -> Option<usize> {
    let i = centers.partition_point(|c| *c < v);
    [i.checked_sub(1), Some(i)]
        .into_iter()
        .flatten()
        .filter(|&k| k < centers.len() && (centers[k] - v).abs() <= TOL)
        .min_by(|&a, &b| (centers[a] - v).abs().total_cmp(&(centers[b] - v).abs()))
}

/// Merged spans of the lines at each of `centers`.
fn spans(segs: &[Seg], centers: &[f64]) -> Vec<Vec<(f64, f64)>> {
    let mut out: Vec<Vec<(f64, f64)>> = vec![Vec::new(); centers.len()];
    for s in segs {
        if let Some(k) = nearest(centers, s.pos) {
            out[k].push((s.a, s.b));
        }
    }
    for list in &mut out {
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for &(a, b) in list.iter() {
            match merged.last_mut() {
                Some(m) if a <= m.1 + 2.0 => m.1 = m.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        *list = merged;
    }
    out
}

fn covered(spans: &[(f64, f64)], a: f64, b: f64) -> bool {
    spans.iter().any(|&(s, e)| s <= a + 2.0 && e >= b - 2.0)
}

/// The closed rectangles the lines make: each region of the lattice of the lines that no
/// line crosses, is rectangular and is closed on every side.
fn cells(h: &[Seg], v: &[Seg]) -> Vec<Rect> {
    let xs = cluster(v.iter().map(|s| s.pos).collect());
    let ys = cluster(h.iter().map(|s| s.pos).collect());
    if xs.len() < 2 || ys.len() < 2 || (xs.len() - 1) * (ys.len() - 1) > MAX_LATTICE {
        return Vec::new();
    }
    let hspans = spans(h, &ys);
    let vspans = spans(v, &xs);
    let (nx, ny) = (xs.len() - 1, ys.len() - 1);
    // Whether the edge at ys[j] over cell column i, or at xs[i] beside cell row j, is drawn.
    let hcov = |j: usize, i: usize| covered(&hspans[j], xs[i], xs[i + 1]);
    let vcov = |i: usize, j: usize| covered(&vspans[i], ys[j], ys[j + 1]);
    let mut region = vec![usize::MAX; nx * ny];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..nx * ny {
        if region[start] != usize::MAX {
            continue;
        }
        region[start] = start;
        stack.push(start);
        let (mut i0, mut i1, mut j0, mut j1) = (nx, 0, ny, 0);
        let mut count = 0usize;
        let mut open = false;
        while let Some(c) = stack.pop() {
            let (i, j) = (c % nx, c / nx);
            count += 1;
            i0 = i0.min(i);
            i1 = i1.max(i);
            j0 = j0.min(j);
            j1 = j1.max(j);
            let mut go = |k: usize, stack: &mut Vec<usize>| {
                if region[k] == usize::MAX {
                    region[k] = start;
                    stack.push(k);
                }
            };
            // Left, right, up, down: across an edge that isn't drawn.
            if !vcov(i, j) {
                if i == 0 {
                    open = true
                } else {
                    go(c - 1, &mut stack)
                }
            }
            if !vcov(i + 1, j) {
                if i + 1 == nx {
                    open = true
                } else {
                    go(c + 1, &mut stack)
                }
            }
            if !hcov(j, i) {
                if j == 0 {
                    open = true
                } else {
                    go(c - nx, &mut stack)
                }
            }
            if !hcov(j + 1, i) {
                if j + 1 == ny {
                    open = true
                } else {
                    go(c + nx, &mut stack)
                }
            }
        }
        if !open && count == (i1 - i0 + 1) * (j1 - j0 + 1) {
            out.push(Rect::new(xs[i0], ys[j0], xs[i1 + 1], ys[j1 + 1]));
        }
    }
    out
}

// ----- Proposing fields -----

#[derive(Debug, Clone)]
struct Cand {
    kind: NewKind,
    r: Rect,
    label: Option<String>,
    /// A name made otherwise than from the label (a table's cells).
    name: Option<String>,
    comb: Option<u32>,
    multiline: bool,
    group: Option<u32>,
    choice: Option<String>,
    /// Which wins where two overlap.
    prio: u8,
    /// Found only from a line with a label on it or a box with a label in it, which prose
    /// pages have too (a title's rule, a table's cell): kept on a page of prose only beside
    /// stronger signs of a form.
    weak: bool,
}

impl Cand {
    fn new(kind: NewKind, r: Rect, label: Option<&Phrase>, prio: u8) -> Cand {
        Cand {
            kind,
            r,
            label: label.map(|p| p.text.clone()),
            name: None,
            comb: None,
            multiline: false,
            group: None,
            choice: None,
            prio,
            weak: false,
        }
    }
}

fn center(r: &Rect) -> (f64, f64) {
    ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0)
}

fn area(r: &Rect) -> f64 {
    r.width().max(0.0) * r.height().max(0.0)
}

fn overlap_x(a: &Rect, x0: f64, x1: f64) -> f64 {
    (a.x1.min(x1) - a.x0.max(x0)).max(0.0)
}

/// The text just right of `b`, level with its middle.
fn right_label<'a>(ps: &'a [Phrase], b: &Rect, reach: f64) -> Option<&'a Phrase> {
    let cy = center(b).1;
    ps.iter()
        .filter(|p| {
            p.r.x0 >= b.x1 - 1.0
                && p.r.x0 <= b.x1 + reach
                && p.r.y0 <= cy + 2.0
                && p.r.y1 >= cy - 2.0
        })
        .min_by(|a, b| a.r.x0.total_cmp(&b.r.x0))
}

/// The text just left of `b`, level with its middle.
fn left_label<'a>(ps: &'a [Phrase], b: &Rect, reach: f64) -> Option<&'a Phrase> {
    let cy = center(b).1;
    ps.iter()
        .filter(|p| {
            p.r.x1 <= b.x1.min(b.x0 + 3.0)
                && p.r.x1 >= b.x0 - reach
                && p.r.y0 <= cy + 2.0
                && p.r.y1 >= cy - 2.0
        })
        .max_by(|a, b| a.r.x1.total_cmp(&b.r.x1))
}

/// The text just above `b`, over it.
fn above_label<'a>(ps: &'a [Phrase], b: &Rect, reach: f64) -> Option<&'a Phrase> {
    ps.iter()
        .filter(|p| {
            p.r.y1 <= b.y0 + 1.0 && p.r.y1 >= b.y0 - reach && overlap_x(&p.r, b.x0, b.x1) > 0.0
        })
        .max_by(|a, b| a.r.y1.total_cmp(&b.r.y1))
}

/// The text just under `b`, a caption.
fn below_label<'a>(ps: &'a [Phrase], b: &Rect, reach: f64) -> Option<&'a Phrase> {
    ps.iter()
        .filter(|p| {
            p.r.y0 >= b.y1 - 1.5
                && p.r.y0 <= b.y1 + reach
                && overlap_x(&p.r, b.x0, b.x1) >= 0.5 * p.r.width().min(b.width())
        })
        .min_by(|a, b| a.r.y0.total_cmp(&b.r.y0))
}

fn inside(r: &Rect, x: f64, y: f64) -> bool {
    x > r.x0 && x < r.x1 && y > r.y0 && y < r.y1
}

/// Whether text can name a field: it has a letter (a page number, "39" or ">70", names
/// nothing), is no longer than a label is, and is no piece of a sentence (one starting in
/// lower case, unless in brackets as Russian forms' captions are, or ending in a comma).
fn labelish(text: &str, longest: usize) -> bool {
    let text = text.trim();
    let first = text.chars().find(|c| c.is_alphanumeric() || *c == '(');
    text.chars().any(char::is_alphabetic)
        && text.chars().count() <= longest
        && text.split_whitespace().count() <= 12
        && !first.is_some_and(char::is_lowercase)
        && !text.ends_with([',', ';', '-'])
        // "Accessed: 19/06/2014": a key with its value is filled in already.
        && !text.rsplit_once(':').is_some_and(|(_, value)| value.chars().any(char::is_alphanumeric))
}

/// Whether text is a number, a table's value ("2,410", "15.5%", "$40").
fn number(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit())
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || ",.%$€£+-/ ".contains(c))
}

/// A label a line's field takes from beside, above or under it: short, and over or under
/// the line rather than a paragraph's.
fn short_label(p: &Phrase, x0: f64, x1: f64) -> bool {
    p.text.chars().count() <= 40
        && p.r.width() <= 1.3 * (x1 - x0) + 10.0
        && overlap_x(&p.r, x0, x1) >= 0.7 * p.r.width()
        // A footnote under its rule: "40 Ibid., p. 2."
        && !p.text.starts_with(|c: char| c.is_ascii_digit())
}

fn propose(
    page: usize,
    bounds: &Rect,
    ink: &Ink,
    text: &Text,
    existing: &[[f64; 4]],
) -> Vec<Found> {
    let ps = &text.phrases;
    // The text that can be a label.
    let ls: Vec<Phrase> = ps
        .iter()
        .filter(|p| labelish(&p.text, 80))
        .cloned()
        .collect();
    let median = {
        let mut sizes: Vec<f64> = ps.iter().map(|p| p.size).filter(|s| *s > 0.0).collect();
        sizes.sort_by(f64::total_cmp);
        sizes.get(sizes.len() / 2).copied().unwrap_or(10.0)
    };
    let cells = if ink.full {
        Vec::new()
    } else {
        cells(&ink.h, &ink.v)
    };
    let page_area = area(bounds);
    let mut rules: Vec<Rule> = text.rules.clone();
    if !ink.full {
        rules.extend(merged_rules(&ink.h));
    }
    let mut glyphs = text.glyphs.clone();
    for g in &ink.glyphs {
        if !glyphs.iter().any(|k| area(&k.intersect(g)) > 0.3 * area(g)) {
            glyphs.push(*g);
        }
    }
    let mut cands = Vec::new();
    cell_fields(
        &cells, ps, &ls, &rules, &glyphs, bounds, page_area, &mut cands,
    );
    rule_fields(&rules, ps, &ls, &cells, &ink.h, bounds, median, &mut cands);
    for g in &glyphs {
        let label = right_label(&ls, g, 30.0).or_else(|| left_label(&ls, g, 30.0));
        cands.push(Cand::new(NewKind::Checkbox, *g, label, 5));
    }
    radio_fields(&ink.circles, &ls, &mut cands);

    // Lines to write on under a labelled one (a box for comments drawn as lines) take its
    // label; a field nothing names is left out, as a page's decoration rather than a
    // form's.
    cands.sort_by(|a, b| a.r.y0.total_cmp(&b.r.y0));
    for i in 0..cands.len() {
        if cands[i].prio != 2 || cands[i].label.is_some() {
            continue;
        }
        let c = cands[i].r;
        let over = cands[..i].iter().rev().find(|k| {
            k.prio == 2
                && k.label.is_some()
                && overlap_x(&k.r, c.x0, c.x1) >= 0.8 * c.width().max(k.r.width())
                && c.y0 - k.r.y1 >= -1.0
                && c.y0 - k.r.y1 <= 30.0
        });
        if let Some(label) = over.and_then(|k| k.label.clone()) {
            cands[i].label = Some(label);
        }
    }
    cands.retain(|c| c.label.is_some() || c.name.is_some() || c.kind == NewKind::Radio);

    // A field's space holds no drawing, and a field is not in the midst of one (a map's
    // town beside its name).
    cands.retain(|c| {
        let inner = c.r.expand(-1.0);
        let around = c.r.expand(15.0);
        (c.kind != NewKind::Text || !ink.marks.iter().any(|m| area(&m.intersect(&inner)) > 4.0))
            && ink
                .marks
                .iter()
                .filter(|m| !m.intersect(&around).is_empty())
                .take(3)
                .count()
                < 3
    });

    // A page mostly of prose (lines of forty characters and more) keeps what lines and
    // boxes with labels suggest only beside a form's stronger signs.
    let chars: usize = ps.iter().map(|p| p.text.chars().count()).sum();
    let prose: usize = ps
        .iter()
        .map(|p| p.text.chars().count())
        .filter(|n| *n >= 40)
        .sum();
    if prose * 10 >= chars * 6 && !cands.iter().any(|c| !c.weak) {
        cands.clear();
    }

    // Where two overlap, the likelier stays; none over the page's own fields.
    cands.sort_by_key(|c| std::cmp::Reverse(c.prio));
    let existing: Vec<Rect> = existing
        .iter()
        .map(|r| Rect::new(r[0], r[1], r[2], r[3]).normalized())
        .collect();
    let clash = |a: &Rect, b: &Rect| {
        let shared = area(&a.intersect(b));
        shared > 0.3 * area(a).min(area(b)).max(1.0)
    };
    let mut kept: Vec<Cand> = Vec::new();
    for mut c in cands {
        c.r = c.r.intersect(bounds);
        if c.r.width() < 4.0 || c.r.height() < 4.0 {
            continue;
        }
        if existing.iter().any(|e| clash(&c.r, e)) || kept.iter().any(|k| clash(&c.r, &k.r)) {
            continue;
        }
        // A text field over text is a mistake.
        if c.kind == NewKind::Text
            && ps.iter().any(|p| {
                let (x, y) = center(&p.r);
                inside(&c.r, x, y)
            })
        {
            continue;
        }
        kept.push(c);
    }
    reading_order(&mut kept);
    kept.into_iter().map(|c| to_found(page, c)).collect()
}

/// The drawn horizontal lines thin enough to write on, joined where they meet.
fn merged_rules(h: &[Seg]) -> Vec<Rule> {
    let mut lines: Vec<Seg> = h
        .iter()
        .filter(|s| s.rule && s.width <= 2.5)
        .copied()
        .collect();
    lines.sort_by(|a, b| a.pos.total_cmp(&b.pos).then(a.a.total_cmp(&b.a)));
    let mut out: Vec<Rule> = Vec::new();
    for s in lines {
        match out.last_mut() {
            Some(r) if (r.y - s.pos).abs() <= 1.0 && s.a <= r.x1 + 1.0 => {
                r.x1 = r.x1.max(s.b);
                r.width = r.width.max(s.width);
            }
            _ => out.push(Rule {
                x0: s.a,
                x1: s.b,
                y: s.pos,
                width: s.width,
                size: None,
                kind: RuleKind::Line,
            }),
        }
    }
    out.retain(|r| r.x1 - r.x0 >= 20.0);
    out
}

/// Fields in boxes: empty ones (checkboxes, combs, text fields, named as a table's cells
/// where they make one) and the empty part of a box with a label.
#[allow(clippy::too_many_arguments)]
fn cell_fields(
    cells: &[Rect],
    ps: &[Phrase],
    ls: &[Phrase],
    rules: &[Rule],
    glyphs: &[Rect],
    bounds: &Rect,
    page_area: f64,
    out: &mut Vec<Cand>,
) {
    let usable: Vec<&Rect> = cells
        .iter()
        .filter(|c| {
            c.width() >= 6.0
                && c.height() >= 6.0
                && area(c) <= 0.35 * page_area
                && c.height() <= 0.5 * bounds.height()
        })
        // Lines or boxes to write on inside: those make the fields.
        .filter(|c| {
            !rules.iter().any(|r| {
                r.y > c.y0 + 2.0
                    && r.y < c.y1 - 2.0
                    && overlap_x(c, r.x0, r.x1) > 0.5 * (r.x1 - r.x0)
            }) && !glyphs.iter().any(|g| {
                let (x, y) = center(g);
                inside(c, x, y)
            })
        })
        .collect();
    let within_of = |c: &Rect| -> Vec<&Phrase> {
        ps.iter()
            .filter(|p| {
                let (x, y) = center(&p.r);
                inside(c, x, y)
            })
            .collect()
    };
    // No text in it at all, not even crossing its edge.
    let blank = |c: &Rect| {
        let inner = c.expand(-1.5);
        !ps.iter().any(|p| area(&p.r.intersect(&inner)) > 2.0)
    };
    let empty: Vec<Rect> = usable.iter().filter(|c| blank(c)).map(|c| **c).collect();
    // The label at a box's left: close to it, or in the box beside it (a table's row).
    let left_of = |c: &Rect| -> Option<&Phrase> {
        left_label(ls, c, 40.0).or_else(|| {
            let beside = cells.iter().find(|a| {
                (a.x1 - c.x0).abs() <= TOL && a.y1.min(c.y1) - a.y0.max(c.y0) >= 0.5 * c.height()
            })?;
            ls.iter()
                .filter(|p| {
                    let (x, y) = center(&p.r);
                    inside(beside, x, y) && y > c.y0 - 2.0 && y < c.y1 + 2.0
                })
                .max_by(|a, b| a.r.x1.total_cmp(&b.r.x1))
        })
    };
    // A cell its text fills, leaving no field's space: a table's data.
    let filled = |o: &Rect| {
        let text = within_of(o);
        let Some(first) = text.first() else {
            return false;
        };
        let mut tb = first.r;
        for t in &text {
            tb = tb.union(&t.r);
        }
        o.y1 - tb.y1 < 12.0 && o.x1 - tb.x1 < (0.3 * o.width()).max(36.0) && tb.y0 - o.y0 < 14.0
    };
    for c in &usable {
        let within = within_of(c);
        if within.is_empty() {
            continue;
        }
        // A row of a table of data, or the heading over a column of it.
        let beside_data = usable.iter().any(|o| {
            **o != **c
                && (((o.y0 - c.y0).abs() <= TOL && (o.y1 - c.y1).abs() <= TOL)
                    || ((o.y0 - c.y1).abs() <= TOL && overlap_x(o, c.x0, c.x1) >= 0.5 * c.width()))
                && filled(o)
        });
        if beside_data {
            continue;
        }
        // Text running through it: not a box of a form's.
        let mut through = ps
            .iter()
            .filter(|p| area(&p.r.intersect(&c.expand(-1.5))) > 2.0);
        if through.any(|p| {
            let (x, y) = center(&p.r);
            !inside(c, x, y)
        }) {
            continue;
        }
        // A table's heading, over a column of empty cells.
        if empty.iter().any(|e| {
            (e.x0 - c.x0).abs() <= TOL && (e.x1 - c.x1).abs() <= TOL && (e.y0 - c.y1).abs() <= TOL
        }) {
            continue;
        }
        let lines = cluster(within.iter().map(|p| p.r.y1).collect()).len();
        let chars: usize = within.iter().map(|p| p.text.chars().count()).sum();
        if lines > 3 || chars > 150 {
            continue;
        }
        let mut tb = within[0].r;
        for p in &within {
            tb = tb.union(&p.r);
        }
        let mut sorted = within.clone();
        sorted.sort_by(|a, b| a.r.y0.total_cmp(&b.r.y0).then(a.r.x0.total_cmp(&b.r.x0)));
        let label = sorted
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        // The text of the other cells of its column, or of its row: in a table of data, some
        // runs into the space this one leaves, which is no field.
        let text_of = |same: &dyn Fn(&Rect) -> bool| -> Vec<Rect> {
            usable
                .iter()
                .filter(|o| **o != *c && same(o))
                .flat_map(|o| within_of(o).into_iter().map(|p| p.r))
                .collect()
        };
        let column = text_of(&|o: &Rect| (o.x0 - c.x0).abs() <= TOL && (o.x1 - c.x1).abs() <= TOL);
        let row = text_of(&|o: &Rect| (o.y0 - c.y0).abs() <= TOL && (o.y1 - c.y1).abs() <= TOL);
        // The cell under it holds data, filling it: this one is the column's heading.
        let over_data = usable.iter().any(|o| {
            (o.x0 - c.x0).abs() <= TOL
                && (o.x1 - c.x1).abs() <= TOL
                && (o.y0 - c.y1).abs() <= TOL
                && {
                    let text = within_of(o);
                    !text.is_empty() && text.iter().all(|t| o.y1 - t.r.y1 < 12.0)
                }
        });
        let field = if c.y1 - tb.y1 >= 12.0 && !over_data && !row.iter().any(|t| t.y1 > tb.y1 + 6.0)
        {
            Some(Rect::new(c.x0 + 1.0, tb.y1 + 1.0, c.x1 - 1.0, c.y1 - 1.0))
        } else if lines == 1
            && c.x1 - tb.x1 >= (0.3 * c.width()).max(36.0)
            && tb.x0 - c.x0 < 0.5 * c.width()
            && !column.iter().any(|t| t.x1 > tb.x1 + 6.0)
        {
            Some(Rect::new(tb.x1 + 3.0, c.y0 + 1.0, c.x1 - 1.0, c.y1 - 1.0))
        } else if tb.y0 - c.y0 >= 14.0 && !row.iter().any(|t| t.y0 < tb.y0 - 6.0) {
            Some(Rect::new(c.x0 + 1.0, c.y0 + 1.0, c.x1 - 1.0, tb.y0 - 1.0))
        } else {
            None
        };
        // Text set close against its sides, level with the space: the next columns of a
        // table whose rules don't box them.
        let field = field.filter(|r| {
            !ps.iter().any(|p| {
                let level = p.r.y1 > r.y0 && p.r.y0 < r.y1;
                let close = (p.r.x0 >= c.x1 - 1.0 && p.r.x0 <= c.x1 + 8.0)
                    || (p.r.x1 <= c.x0 + 1.0 && p.r.x1 >= c.x0 - 8.0);
                level && close
            })
        });
        if let Some(r) = field {
            let mut cand = Cand::new(NewKind::Text, r, None, 3);
            cand.label = labelish(&label, 150).then_some(label);
            cand.weak = true;
            cand.multiline = r.height() >= 30.0;
            out.push(cand);
        }
    }

    // A row of three or more small boxes side by side: a comb.
    let small = |r: &Rect| r.width() <= 30.0 && r.height() >= 8.0 && r.height() <= 36.0;
    let mut row_sorted: Vec<Rect> = empty.iter().filter(|r| small(r)).copied().collect();
    row_sorted.sort_by(|a, b| a.y0.total_cmp(&b.y0).then(a.x0.total_cmp(&b.x0)));
    let mut in_comb: Vec<Rect> = Vec::new();
    let mut i = 0;
    while i < row_sorted.len() {
        let mut j = i + 1;
        while j < row_sorted.len() {
            let (p, q) = (&row_sorted[j - 1], &row_sorted[j]);
            let ratio = q.width() / p.width();
            if (q.y0 - p.y0).abs() <= 1.0
                && (q.y1 - p.y1).abs() <= 1.0
                && (q.x0 - p.x1).abs() <= TOL
                && (0.7..1.43).contains(&ratio)
            {
                j += 1;
            } else {
                break;
            }
        }
        if j - i >= 3 {
            let run = &row_sorted[i..j];
            let r = Rect::new(
                run[0].x0 + 1.0,
                run[0].y0 + 1.0,
                run[run.len() - 1].x1 - 1.0,
                run[0].y1 - 1.0,
            );
            let label = left_of(&r).or_else(|| above_label(ls, &r, 20.0));
            let mut cand = Cand::new(NewKind::Text, r, label, 4);
            cand.comb = u32::try_from(run.len()).ok();
            out.push(cand);
            in_comb.extend_from_slice(run);
        }
        i = j;
    }

    let mut text_cells: Vec<Rect> = Vec::new();
    for c in empty.iter().filter(|c| !in_comb.contains(c)) {
        if squarish(c, 5.0, 24.0) {
            let r = c.expand(-0.5);
            let label = right_label(ls, &r, 30.0).or_else(|| left_label(ls, &r, 30.0));
            out.push(Cand::new(NewKind::Checkbox, r, label, 5));
        } else if c.height() >= 8.0 && c.width() >= 12.0 {
            text_cells.push(*c);
        }
    }

    // Empty cells stacked in a column under a heading: a table's, named by the heading and
    // the row, unless each has a label of its own at its left.
    text_cells.sort_by(|a, b| a.x0.total_cmp(&b.x0).then(a.y0.total_cmp(&b.y0)));
    let mut done = vec![false; text_cells.len()];
    for i in 0..text_cells.len() {
        if done[i] {
            continue;
        }
        let mut column = vec![i];
        for k in i + 1..text_cells.len() {
            let (p, q) = (&text_cells[*column.last().unwrap_or(&i)], &text_cells[k]);
            if (q.x0 - p.x0).abs() <= TOL
                && (q.x1 - p.x1).abs() <= TOL
                && (q.y0 - p.y1).abs() <= TOL
            {
                column.push(k);
            }
        }
        for &k in &column {
            done[k] = true;
        }
        let lefts: Vec<Option<&Phrase>> = column.iter().map(|&k| left_of(&text_cells[k])).collect();
        let own_labels = lefts.iter().all(Option::is_some);
        // A blank cell among cells of data (a table's corner): its row's other cells hold
        // text, and it has no label of its own.
        let data_row = |c: &Rect| {
            usable.iter().any(|o| {
                **o != *c
                    && (o.y0 - c.y0).abs() <= TOL
                    && (o.y1 - c.y1).abs() <= TOL
                    && !within_of(o).is_empty()
            })
        };
        let header = (column.len() >= 2 && !own_labels)
            .then(|| above_label(ls, &text_cells[column[0]], 40.0))
            .flatten();
        for (row, &k) in column.iter().enumerate() {
            let c = &text_cells[k];
            let r = c.expand(-1.0);
            let mut cand = match header {
                Some(h) => {
                    let mut cand = Cand::new(NewKind::Text, r, Some(h), 3);
                    cand.name = clean_name(&h.text).map(|n| format!("{n}Row{}", row + 1));
                    cand
                }
                None if lefts[row].is_none() && data_row(c) => continue,
                None => {
                    // Text over it: free, or in the cell right over it (a heading).
                    let over = above_label(ls, c, 30.0).filter(|p| {
                        let (x, y) = center(&p.r);
                        short_label(p, c.x0, c.x1)
                            && usable.iter().all(|o| {
                                !inside(o, x, y)
                                    || ((o.x0 - c.x0).abs() <= TOL
                                        && (o.x1 - c.x1).abs() <= TOL
                                        && (o.y1 - c.y0).abs() <= TOL)
                            })
                    });
                    Cand::new(NewKind::Text, r, lefts[row].or(over), 3)
                }
            };
            cand.multiline = r.height() >= 30.0;
            out.push(cand);
        }
    }
}

/// Fields over lines to write on, in each stretch the text on the line leaves free.
#[allow(clippy::too_many_arguments)]
fn rule_fields(
    rules: &[Rule],
    ps: &[Phrase],
    ls: &[Phrase],
    cells: &[Rect],
    h: &[Seg],
    bounds: &Rect,
    median: f64,
    out: &mut Vec<Cand>,
) {
    // A box's bottom or top edge at (x, y).
    // (Within 4.5 points: a table ruled with double lines.)
    let bottom_of_cell = |x: f64, y: f64| {
        cells
            .iter()
            .any(|c| (c.y1 - y).abs() <= 4.5 && x >= c.x0 - 1.0 && x <= c.x1 + 1.0)
    };
    let top_of_cell = |x: f64, y: f64| {
        cells
            .iter()
            .any(|c| (c.y0 - y).abs() <= 4.5 && x >= c.x0 - 1.0 && x <= c.x1 + 1.0)
    };
    for r in rules {
        if r.width > 2.5 || r.x1 - r.x0 < 12.0 {
            continue;
        }
        let on: Vec<&Phrase> = ps
            .iter()
            .filter(|p| {
                p.r.x1 > r.x0 + 1.0
                    && p.r.x0 < r.x1 - 1.0
                    && p.r.y0 < r.y - 1.0
                    && p.r.y1 >= r.y - 0.5 * p.size - 1.5
                    && p.r.y1 <= r.y + 0.45 * p.size + 1.0
            })
            .collect();
        // A table's rule: under a row of headings, over one (two texts or more just under
        // it) or under a row of cells (three or more just over it).
        let size = r.size.unwrap_or(median);
        let under = ps
            .iter()
            .filter(|p| {
                overlap_x(&p.r, r.x0, r.x1) > 0.0 && p.r.y0 >= r.y - 1.5 && p.r.y0 <= r.y + 14.0
            })
            .count();
        let over = ps
            .iter()
            .filter(|p| {
                overlap_x(&p.r, r.x0, r.x1) > 0.0
                    && !on.iter().any(|o| std::ptr::eq(*o, *p))
                    && p.r.y1 <= r.y - 1.0
                    && p.r.y1 >= r.y - 1.6 * size
            })
            .count();
        if on.len() >= 3 || under >= 2 || over >= 3 {
            continue;
        }
        let length = r.x1 - r.x0;
        if r.kind == RuleKind::Line {
            // A heading's rule: a heading in bold or large type on a long rule, or one
            // centred on it.
            if on.len() == 1 {
                let p = on[0];
                let centred = ((p.r.x0 + p.r.x1) / 2.0 - (r.x0 + r.x1) / 2.0).abs() < 0.1 * length
                    && length >= 3.0 * p.r.width();
                if centred
                    || p.size >= 1.3 * median
                    || (length >= 0.6 * bounds.width() && (p.bold || p.size >= 1.2 * median))
                {
                    continue;
                }
            }
            // A running head's or foot's rule.
            if length >= 0.4 * bounds.width()
                && (r.y < bounds.y0 + 0.1 * bounds.height()
                    || r.y > bounds.y1 - 0.08 * bounds.height())
            {
                continue;
            }
        }
        // A table's row: text to its end, a value; a table of contents' leader: a page
        // number just after it.
        if on.iter().any(|p| p.r.x1 >= r.x1 - 20.0)
            || ps.iter().any(|p| {
                p.r.x0 >= r.x1 - 2.0
                    && p.r.x0 <= r.x1 + 40.0
                    && p.r.y1 >= r.y - p.size
                    && p.r.y0 <= r.y
                    && (p
                        .text
                        .chars()
                        .all(|c| c.is_ascii_digit() || "ivxlcdmIVXLCDM".contains(c))
                        || number(&p.text))
            })
        {
            continue;
        }
        // A table's top edge.
        if r.kind == RuleKind::Line && top_of_cell(r.x0 + 4.0, r.y) && top_of_cell(r.x1 - 4.0, r.y)
        {
            continue;
        }
        let mut free = vec![(r.x0, r.x1)];
        for p in &on {
            let (a, b) = (p.r.x0 - 2.0, p.r.x1 + 2.0);
            free = free
                .into_iter()
                .flat_map(|(s, e)| {
                    let mut parts = Vec::new();
                    if a > s {
                        parts.push((s, a.min(e)));
                    }
                    if b < e {
                        parts.push((b.max(s), e));
                    }
                    parts
                })
                .filter(|(s, e)| e > s)
                .collect();
        }
        let least = if r.kind == RuleKind::Line { 20.0 } else { 12.0 };
        for (x0, x1) in free {
            if x1 - x0 < least {
                continue;
            }
            // A gap that text on the line closes at its right: a field's only if that text
            // is the next field's label, not a table's next column.
            if let Some(next) = on
                .iter()
                .filter(|p| p.r.x0 >= x1 - 1.0)
                .min_by(|a, b| a.r.x0.total_cmp(&b.r.x0))
                && !labelish(&next.text, 40)
            {
                continue;
            }
            let mid = (x0 + x1) / 2.0;
            if r.kind == RuleKind::Line && bottom_of_cell(mid, r.y) {
                continue;
            }
            let bottom = r.y - r.width / 2.0 - 0.5;
            let probe = Rect::new(x0, bottom - 12.0, x1, bottom);
            let lefts: Vec<Phrase> = ls
                .iter()
                .filter(|p| p.text.chars().count() <= 60)
                .cloned()
                .collect();
            let left = left_label(&lefts, &probe, 150.0);
            let size = left.map(|p| p.size).or(r.size).unwrap_or(median);
            let mut top = bottom - (1.45 * size).clamp(12.0, 22.0);
            for p in ps {
                if overlap_x(&p.r, x0, x1) > 0.0 && p.r.y1 <= bottom - 1.0 && p.r.y1 > top {
                    top = p.r.y1 + 0.5;
                }
            }
            for s in h {
                if s.a < x1 && s.b > x0 && s.pos < bottom - 2.0 && s.pos > top {
                    top = s.pos + 1.0;
                }
            }
            if bottom - top < 10.0 {
                continue;
            }
            let rect = Rect::new(x0, top, x1, bottom);
            // A caption is short and under the line, not a footnote under its rule; text
            // over a line is a label of it, not a paragraph's last line.
            let caption = below_label(ls, &Rect::new(x0, top, x1, r.y), 12.0)
                .filter(|p| short_label(p, x0, x1));
            let label = left_label(&lefts, &rect, 150.0)
                .or(caption)
                .or_else(|| above_label(ls, &rect, 10.0).filter(|p| short_label(p, x0, x1)));
            let mut cand = Cand::new(NewKind::Text, rect, label, 2);
            cand.weak = r.kind == RuleKind::Line;
            out.push(cand);
        }
    }
}

/// Small circles in a row or a column: a group of radio buttons each, named from the text
/// before the group, each button's value from the text after it. A circle alone is a
/// checkbox.
fn radio_fields(circles: &[Rect], ls: &[Phrase], out: &mut Vec<Cand>) {
    let mut cs: Vec<Rect> = Vec::new();
    for c in circles {
        // A circle drawn twice (a ring, a dot in it) is one.
        if !cs.iter().any(|k| {
            (center(k).0 - center(c).0).abs() < 2.0 && (center(k).1 - center(c).1).abs() < 2.0
        }) {
            cs.push(*c);
        }
    }
    let n = cs.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for i in 0..n {
        for k in i + 1..n {
            let (a, b) = (center(&cs[i]), center(&cs[k]));
            let same_size = (cs[i].width() - cs[k].width()).abs() <= 2.0;
            let row = (a.1 - b.1).abs() <= 2.0 && (a.0 - b.0).abs() <= 200.0;
            let column = (a.0 - b.0).abs() <= 2.0 && (a.1 - b.1).abs() <= 30.0;
            if same_size && (row || column) {
                let (ra, rb) = (root(&mut parent, i), root(&mut parent, k));
                parent[ra] = rb;
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut index: Vec<Option<usize>> = vec![None; n];
    for i in 0..n {
        let r = root(&mut parent, i);
        match index[r] {
            Some(g) => groups[g].push(i),
            None => {
                index[r] = Some(groups.len());
                groups.push(vec![i]);
            }
        }
    }
    for (g, members) in groups.iter_mut().enumerate() {
        members.sort_by(|&a, &b| {
            cs[a]
                .y0
                .total_cmp(&cs[b].y0)
                .then(cs[a].x0.total_cmp(&cs[b].x0))
        });
        if members.len() == 1 {
            let r = cs[members[0]];
            let label = right_label(ls, &r, 30.0).or_else(|| left_label(ls, &r, 30.0));
            out.push(Cand::new(NewKind::Checkbox, r, label, 5));
            continue;
        }
        let first = cs[members[0]];
        let labels: Vec<Option<&Phrase>> = members
            .iter()
            .map(|&m| right_label(ls, &cs[m], 30.0))
            .collect();
        // Circles without their choices beside them are no question's.
        if labels.iter().any(Option::is_none) {
            continue;
        }
        let question = left_label(ls, &first, 250.0)
            .filter(|q| !labels.iter().flatten().any(|l| std::ptr::eq(*l, *q)))
            .or_else(|| above_label(ls, &first, 30.0));
        let mut taken: Vec<String> = Vec::new();
        for (k, &m) in members.iter().enumerate() {
            let mut cand = Cand::new(NewKind::Radio, cs[m], question, 5);
            cand.group = u32::try_from(g).ok();
            let base = labels[k]
                .and_then(|l| clean_name(&l.text))
                .filter(|s| {
                    s.chars()
                        .all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
                })
                .unwrap_or_else(|| format!("Choice{}", k + 1));
            let mut choice = base.clone();
            let mut n = 2;
            while taken.contains(&choice) {
                choice = format!("{base}{n}");
                n += 1;
            }
            taken.push(choice.clone());
            cand.choice = Some(choice);
            out.push(cand);
        }
    }
}

/// Top to bottom in rows, each row left to right: the order Tab goes in.
fn reading_order(cands: &mut [Cand]) {
    cands.sort_by(|a, b| a.r.y0.total_cmp(&b.r.y0));
    let mut rows: Vec<(f64, f64, usize)> = Vec::new();
    let mut row_of = vec![0usize; cands.len()];
    for (i, c) in cands.iter().enumerate() {
        let cy = center(&c.r).1;
        match rows.last_mut() {
            Some(row) if cy >= row.0 && cy <= row.1 => {
                row_of[i] = row.2;
                row.1 = row.1.max(c.r.y1.min(cy + 4.0));
            }
            _ => {
                rows.push((c.r.y0, c.r.y1, rows.len()));
                row_of[i] = rows.len() - 1;
            }
        }
    }
    let mut keyed: Vec<(usize, f64, Cand)> = cands
        .iter()
        .enumerate()
        .map(|(i, c)| (row_of[i], c.r.x0, c.clone()))
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    for (slot, (_, _, c)) in cands.iter_mut().zip(keyed) {
        *slot = c;
    }
}

// ----- Names -----

/// Words of a label that mean a date or a signature.
const DATE_WORDS: [&str; 7] = [
    "date",
    "dated",
    "dob",
    "дата",
    "datum",
    "fecha",
    "date of birth",
];
const SIGNATURE_WORDS: [&str; 6] = [
    "signature",
    "signed",
    "sign",
    "подпись",
    "unterschrift",
    "firma",
];

/// What a text field with this label is: a date field, a signature field or a text field.
fn kind_of(label: &str) -> NewKind {
    let lower = label.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let has = |list: &[&str]| words.iter().any(|w| list.contains(w));
    match (has(&DATE_WORDS), has(&SIGNATURE_WORDS)) {
        (true, false) => NewKind::Date,
        (false, true) => NewKind::Signature,
        _ => NewKind::Text,
    }
}

/// A label as a tooltip: its words, without the colon after it.
fn clean_tooltip(label: &str) -> String {
    let s = label.split_whitespace().collect::<Vec<_>>().join(" ");
    s.trim_end_matches([':', '*', ' ']).trim().to_owned()
}

/// A label as a field's name: without numbering before it, brackets in it and punctuation
/// after it, its first six words; no dots, which would make a hierarchy. `None` when no
/// letter or digit is left.
pub(crate) fn clean_name(label: &str) -> Option<String> {
    let mut s = String::new();
    let mut depth = 0i32;
    for c in label.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => s.push(if c == '.' { ' ' } else { c }),
            _ => {}
        }
    }
    let mut words: Vec<&str> = s.split_whitespace().collect();
    // "1", "1a", "a)", "(b)", "IV": numbering, when words follow it.
    let numbering = |w: &str| {
        let w = w.trim_end_matches([')', ':']);
        let digits = w.chars().take_while(char::is_ascii_digit).count();
        (digits > 0 && digits <= 3 && w.chars().count() - digits <= 1)
            || (w.chars().count() == 1
                && w.chars().all(char::is_alphabetic)
                && w != "I"
                && w != "A"
                && w != "a")
            || (!w.is_empty() && w.len() <= 4 && w.chars().all(|c| "IVX".contains(c)))
    };
    while words.len() > 1 && numbering(words[0]) {
        words.remove(0);
    }
    words.truncate(6);
    let mut name = words.join(" ");
    name = name
        .trim_end_matches(|c: char| !c.is_alphanumeric() && c != ')')
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .to_owned();
    if name.chars().count() > 40 {
        name = name
            .chars()
            .take(40)
            .collect::<String>()
            .trim_end()
            .to_owned();
    }
    name.chars().any(char::is_alphanumeric).then_some(name)
}

fn to_found(page: usize, c: Cand) -> Found {
    let label = c.label.as_deref().unwrap_or("");
    let kind = match c.kind {
        NewKind::Text if c.comb.is_none() && !c.multiline => kind_of(label),
        k => k,
    };
    Found {
        page,
        kind,
        rect: [c.r.x0, c.r.y0, c.r.x1, c.r.y1],
        name: c.name.or_else(|| clean_name(label)),
        tooltip: clean_tooltip(label),
        comb: c.comb,
        multiline: c.multiline,
        group: c.group,
        choice: c.choice,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(pos: f64, a: f64, b: f64) -> Seg {
        Seg {
            pos,
            a,
            b,
            width: 1.0,
            rule: true,
        }
    }

    #[test]
    fn names_from_labels() {
        assert_eq!(clean_name("Name:").as_deref(), Some("Name"));
        assert_eq!(
            clean_name("1 Name (as shown on your income tax return)").as_deref(),
            Some("Name")
        );
        assert_eq!(
            clean_name("2a. Street address").as_deref(),
            Some("Street address")
        );
        assert_eq!(clean_name("(b) Phone no.").as_deref(), Some("Phone no"));
        assert_eq!(clean_name("E-mail *").as_deref(), Some("E-mail"));
        assert_eq!(
            clean_name("A sample label").as_deref(),
            Some("A sample label")
        );
        assert_eq!(clean_name("( )"), None);
        assert_eq!(clean_name("1"), Some("1".into()));
        assert_eq!(
            clean_name("one two three four five six seven eight").as_deref(),
            Some("one two three four five six")
        );
        assert_eq!(clean_tooltip("Name (as shown):  "), "Name (as shown)");
    }

    #[test]
    fn kinds_from_labels() {
        assert_eq!(kind_of("Date"), NewKind::Date);
        assert_eq!(kind_of("Date of birth:"), NewKind::Date);
        assert_eq!(kind_of("Signature of applicant"), NewKind::Signature);
        assert_eq!(kind_of("Подпись"), NewKind::Signature);
        assert_eq!(kind_of("Signature and date"), NewKind::Text);
        assert_eq!(kind_of("Update"), NewKind::Text);
        assert_eq!(kind_of("Designation"), NewKind::Text);
    }

    #[test]
    fn a_grid_makes_cells_and_an_underline_none() {
        // Two cells side by side, and a line under them that closes nothing.
        let h = [
            seg(100.0, 50.0, 250.0),
            seg(120.0, 50.0, 250.0),
            seg(200.0, 50.0, 250.0),
        ];
        let v = [
            seg(50.0, 100.0, 120.0),
            seg(150.0, 100.0, 120.0),
            seg(250.0, 100.0, 120.0),
        ];
        let mut found = cells(&h, &v);
        found.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].x0, found[0].y0, found[0].x1, found[0].y1),
            (50.0, 100.0, 150.0, 120.0)
        );
        assert_eq!(found[1].x0, 150.0);
    }

    #[test]
    fn an_open_box_is_no_cell() {
        // A box missing its right side.
        let h = [seg(100.0, 50.0, 150.0), seg(120.0, 50.0, 150.0)];
        let v = [seg(50.0, 100.0, 120.0), seg(150.0, 100.0, 110.0)];
        assert!(cells(&h, &v).is_empty());
    }
}
