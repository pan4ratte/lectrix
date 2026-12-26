//! Appearances of text and choice fields, drawn by Lectrix (ADR 0038).
//!
//! **Fonts.** The text is written in the field's own font (its `/DA` font in the form's
//! `/DR`) when that font has every character and is not a subset; otherwise in the standard
//! font of the same look (Helvetica, Times, Courier) when Windows-1252 has every character;
//! otherwise in subsets of installed TrueType fonts, embedded (`fonts::fallback`), the first
//! that has each character. Text that needs shaping or runs right to left (Arabic, Hebrew,
//! Indic and South-East Asian scripts) is refused for now, as is a character no font has.
//!
//! **Layout**, as Acrobat lays fields out: a border of `/BS /W` points (drawn in `/MK
//! /BC`), a background in `/MK /BG`, the text inset twice the border width, clipped to the
//! inside of the border, inside `/Tx BMC … EMC`; one line centred vertically, or lines
//! wrapped from the top for a multiline field; comb fields one character a cell; a size of
//! 0 fits the text to the field. `/MK /R` turns the appearance with its `/Matrix`.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, PoisonError};

use mupdf::Buffer;
use mupdf::pdf::{PdfDocument, PdfObject};

use super::read::read_options;
use super::{TextAlign, alignment, default_appearance, ff, mk_color, name_of, text_of};
use crate::annot::Rgb;
use crate::error::{Error, Result};
use crate::ffi::forms::{SimpleFontMap, simple_font_map};
use crate::fonts::fallback::{self, Face, Look};
use crate::objects;

/// Acrobat's highlight behind the chosen items of a list box.
const LIST_HIGHLIGHT: [f64; 3] = [0.600006, 0.756866, 0.854904];

/// Line height of wrapped text and list items, in ems.
const LINE_HEIGHT: f64 = 1.15;

/// Where a line's baseline sits above the bottom of its em box, in ems (Helvetica's
/// descender, about; MuPDF and Acrobat centre single lines the same way).
const DESCENT: f64 = 0.2;

/// Smallest size an automatically sized text shrinks to.
const MIN_AUTO_SIZE: f64 = 4.0;

/// Largest size of automatically sized wrapped text and list items (Acrobat's).
const MAX_WRAPPED_AUTO_SIZE: f64 = 12.0;

/// A font the appearance writes with.
enum FieldFont {
    /// A simple font (the field's own, or a standard one): one byte a character.
    Simple {
        resource: PdfObject,
        map: SimpleFontMap,
        codes: HashMap<char, u8>,
    },
    /// An installed font, embedded as a subset: glyph ids as CIDs.
    Embedded { face: Arc<Face> },
}

/// One character placed with its font.
#[derive(Debug, Clone, Copy)]
struct Glyph {
    font: usize,
    /// The byte (simple fonts) or the font's own glyph id (embedded fonts).
    code: u16,
    /// Advance in ems.
    width: f64,
    ch: char,
}

/// What a field shows: text laid out in its fonts.
struct Shaped {
    fonts: Vec<FieldFont>,
    /// The text's characters as glyphs, with `None` for a line break.
    items: Vec<Option<Glyph>>,
}

/// Characters of scripts that need shaping or run right to left, which Lectrix does not
/// lay out yet.
fn needs_shaping(c: char) -> bool {
    matches!(u32::from(c),
        0x0590..=0x08FF      // Hebrew, Arabic, Syriac, Thaana, NKo, Samaritan, Mandaic
        | 0x0900..=0x0DFF    // Indic scripts, Sinhala
        | 0x0E00..=0x0FFF    // Thai, Lao, Tibetan
        | 0x1000..=0x109F    // Myanmar
        | 0x1780..=0x18AF    // Khmer, Mongolian
        | 0x1A00..=0x1CFF    // Buginese to Sundanese, Vedic
        | 0xA800..=0xABFF    // Syloti Nagri to Meetei Mayek
        | 0xFB1D..=0xFDFF    // Hebrew and Arabic presentation forms
        | 0xFE70..=0xFEFF    // Arabic presentation forms B
        | 0x10800..=0x10FFF  // historic right-to-left scripts
        | 0x11000..=0x11FFF  // Brahmi and other historic Indic scripts
    )
}

/// The text with characters that are not drawn turned into what is: tabs into spaces,
/// other control characters left out. Line breaks become `\n`.
fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter_map(|c| match c {
            '\n' => Some('\n'),
            '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

/// The map of a simple font dictionary, if it can be written with: a whole font (not a
/// subset, which lacks the glyphs it did not need).
fn usable_simple(doc: &PdfDocument, font: &PdfObject) -> Result<Option<SimpleFontMap>> {
    if !font.is_dict()? {
        return Ok(None);
    }
    if let Some(base) = name_of(font, "BaseFont")? {
        let base = String::from_utf8_lossy(&base);
        if let Some((prefix, _)) = base.split_once('+')
            && prefix.len() == 6
            && prefix.bytes().all(|b| b.is_ascii_uppercase())
        {
            return Ok(None);
        }
    }
    simple_font_map(doc, font)
}

fn simple_font(resource: PdfObject, map: SimpleFontMap) -> FieldFont {
    let mut codes = HashMap::new();
    // Lowest code first, so a character found twice uses the plainer code.
    for (code, ch) in map.chars.iter().enumerate().rev() {
        if let (Some(ch), Ok(code)) = (ch, u8::try_from(code))
            && code >= 0x20
        {
            codes.insert(*ch, code);
        }
    }
    FieldFont::Simple {
        resource,
        map,
        codes,
    }
}

/// The standard font of `look`, with Windows-1252 codes.
fn standard_font(doc: &PdfDocument, look: Look) -> Result<(PdfObject, Option<SimpleFontMap>)> {
    let base = match look {
        Look::Sans => "Helvetica",
        Look::Serif => "Times-Roman",
        Look::Mono => "Courier",
    };
    let mut font = doc.new_dict()?;
    font.dict_put("Type", PdfObject::new_name("Font")?)?;
    font.dict_put("Subtype", PdfObject::new_name("Type1")?)?;
    font.dict_put("BaseFont", PdfObject::new_name(base)?)?;
    font.dict_put("Encoding", PdfObject::new_name("WinAnsiEncoding")?)?;
    // The map is the same in every document, so it is read once for the process instead
    // of loading the font again for each field. (Until ADR 0049 MuPDF also gave each
    // document's copy of this dictionary one font, used by several threads at once.)
    static MAPS: Mutex<Vec<(Look, Option<SimpleFontMap>)>> = Mutex::new(Vec::new());
    let mut maps = MAPS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, map)) = maps.iter().find(|(l, _)| *l == look) {
        return Ok((font, map.clone()));
    }
    let map = simple_font_map(doc, &font)?;
    maps.push((look, map.clone()));
    Ok((font, map))
}

/// Lays `text` out in a font that has all of it (see the module's comment).
fn shape(
    doc: &PdfDocument,
    form: Option<&PdfObject>,
    font_name: Option<&str>,
    text: &str,
) -> Result<Shaped> {
    let shaping: String = text.chars().filter(|c| needs_shaping(*c)).collect();
    if !shaping.is_empty() {
        return Err(Error::UnwritableText(dedup(&shaping)));
    }
    let simple_items = |font: &FieldFont| -> Option<Vec<Option<Glyph>>> {
        let FieldFont::Simple { map, codes, .. } = font else {
            return None;
        };
        text.chars()
            .map(|c| {
                if c == '\n' {
                    return Some(None);
                }
                let code = *codes.get(&c)?;
                Some(Some(Glyph {
                    font: 0,
                    code: u16::from(code),
                    width: map.widths[usize::from(code)],
                    ch: c,
                }))
            })
            .collect()
    };

    // The field's own font.
    let own = match (font_name, form) {
        (Some(name), Some(form)) => form
            .get_dict("DR")?
            .and_then(|dr| dr.get_dict("Font").ok().flatten())
            .and_then(|fonts| fonts.get_dict(name).ok().flatten()),
        _ => None,
    };
    let look = Look::of(
        &own.as_ref()
            .and_then(|f| name_of(f, "BaseFont").ok().flatten())
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .or(font_name.map(str::to_owned))
            .unwrap_or_default(),
    );
    if let Some(own) = own
        && let Some(map) = usable_simple(doc, &own)?
    {
        let font = simple_font(own, map);
        if let Some(items) = simple_items(&font) {
            return Ok(Shaped {
                fonts: vec![font],
                items,
            });
        }
    }
    // The standard font of its look.
    if let (resource, Some(map)) = standard_font(doc, look)? {
        let font = simple_font(resource, map);
        if let Some(items) = simple_items(&font) {
            return Ok(Shaped {
                fonts: vec![font],
                items,
            });
        }
    }
    // Installed fonts.
    shape_installed(&fallback::candidates(look, text), text)
}

/// Lays `text` out in the first of `faces` that has each character (installed fonts,
/// embedded as subsets).
fn shape_installed(faces: &[Arc<Face>], text: &str) -> Result<Shaped> {
    let wanted: Vec<char> = text.chars().filter(|c| *c != '\n').collect();
    let wanted_text: String = wanted.iter().collect();
    let assigned = fallback::assign(faces, &wanted_text);
    let missing: String = wanted
        .iter()
        .zip(&assigned)
        .filter(|(_, a)| a.is_none())
        .map(|(c, _)| *c)
        .collect();
    if !missing.is_empty() {
        return Err(Error::UnwritableText(dedup(&missing)));
    }
    let mut fonts: Vec<FieldFont> = Vec::new();
    let mut slot: HashMap<usize, usize> = HashMap::new();
    let mut items = Vec::new();
    let mut next = assigned.into_iter();
    for c in text.chars() {
        if c == '\n' {
            items.push(None);
            continue;
        }
        let Some(Some((face, gid))) = next.next() else {
            return Err(Error::UnwritableText(c.to_string()));
        };
        let font = *slot.entry(face).or_insert_with(|| {
            fonts.push(FieldFont::Embedded {
                face: faces[face].clone(),
            });
            fonts.len() - 1
        });
        let width = faces[face].sfnt().map_or(0.5, |s| s.advance(gid));
        items.push(Some(Glyph {
            font,
            code: gid,
            width,
            ch: c,
        }));
    }
    Ok(Shaped { fonts, items })
}

/// Each character once, in order (for messages).
fn dedup(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if !out.contains(c) {
            out.push(c);
        }
    }
    out
}

/// A line of glyphs placed at `x`, `y` (baseline) in the appearance's space.
struct Line {
    x: f64,
    y: f64,
    glyphs: Vec<Glyph>,
}

fn width_of(glyphs: &[Glyph]) -> f64 {
    glyphs.iter().map(|g| g.width).sum()
}

fn is_cjk(c: char) -> bool {
    matches!(u32::from(c), 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// Breaks `items` into lines no wider than `max` ems: at spaces, between CJK characters,
/// and inside a word too long for a line of its own; at every line break.
fn wrap(items: &[Option<Glyph>], max: f64) -> Vec<Vec<Glyph>> {
    let mut lines = Vec::new();
    for paragraph in items.split(|i| i.is_none()) {
        let glyphs: Vec<Glyph> = paragraph.iter().flatten().copied().collect();
        let mut line: Vec<Glyph> = Vec::new();
        let mut i = 0;
        if glyphs.is_empty() {
            lines.push(Vec::new());
            continue;
        }
        while i < glyphs.len() {
            // The next unit: a run up to and including a space, or one CJK character.
            let mut j = i;
            if is_cjk(glyphs[i].ch) {
                j += 1;
            } else {
                while j < glyphs.len() && glyphs[j].ch != ' ' && !is_cjk(glyphs[j].ch) {
                    j += 1;
                }
                while j < glyphs.len() && glyphs[j].ch == ' ' {
                    j += 1;
                }
            }
            let unit = &glyphs[i..j];
            let trimmed: f64 = width_of(unit)
                - unit
                    .iter()
                    .rev()
                    .take_while(|g| g.ch == ' ')
                    .map(|g| g.width)
                    .sum::<f64>();
            if width_of(&line) + trimmed <= max || line.is_empty() && trimmed <= max {
                line.extend_from_slice(unit);
            } else if line.is_empty() {
                // A word longer than a line: as much of it as fits, then the rest.
                let mut k = i;
                let mut w = 0.0;
                while k < j && (w + glyphs[k].width <= max || k == i) {
                    w += glyphs[k].width;
                    k += 1;
                }
                line.extend_from_slice(&glyphs[i..k]);
                lines.push(std::mem::take(&mut line));
                i = k;
                continue;
            } else {
                lines.push(std::mem::take(&mut line));
                continue;
            }
            i = j;
        }
        lines.push(line);
    }
    // Trailing spaces take no room.
    for line in &mut lines {
        while line.last().is_some_and(|g| g.ch == ' ') {
            line.pop();
        }
    }
    lines
}

/// The parts of a widget's look the layout needs.
struct Frame {
    /// The appearance's size (the widget's rectangle, its sides swapped when turned a
    /// quarter).
    w: f64,
    h: f64,
    /// Border width and inset of the text.
    border: f64,
    pad: f64,
}

fn border_width(widget: &PdfObject) -> Result<f64> {
    if let Some(bs) = widget.get_dict("BS")?
        && let Some(w) = bs.get_dict("W")?
        && let Some(w) = objects::number(&w)?
    {
        return Ok(w.max(0.0));
    }
    if let Some(border) = widget.get_dict("Border")?
        && let Some(v) = objects::numbers(&border)?
        && let Some(w) = v.get(2)
    {
        return Ok(w.max(0.0));
    }
    Ok(1.0)
}

pub(crate) fn color_op(c: Rgb, stroke: bool) -> String {
    let (r, g, b) = (f64::from(c.r), f64::from(c.g), f64::from(c.b));
    if (r - g).abs() < 1e-6 && (g - b).abs() < 1e-6 {
        format!("{} {}\n", num(r), if stroke { "G" } else { "g" })
    } else {
        format!(
            "{} {} {} {}\n",
            num(r),
            num(g),
            num(b),
            if stroke { "RG" } else { "rg" }
        )
    }
}

/// A number as content streams write it: at most 4 decimals, no trailing zeros.
pub(crate) fn num(v: f64) -> String {
    let s = format!("{:.4}", if v.abs() < 5e-5 { 0.0 } else { v });
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// The background and border, drawn before the text.
fn decoration(widget: &PdfObject, frame: &Frame) -> Result<String> {
    decoration_as(widget, frame, false)
}

/// A colour a quarter darker, as a pressed button's background.
fn darker(c: Rgb) -> Rgb {
    Rgb {
        r: c.r * 0.75,
        g: c.g * 0.75,
        b: c.b * 0.75,
    }
}

/// The background and border, as [`decoration`] draws them, or as the button looks while
/// pressed (`down`): its background darker (grey without one), a bevelled border inset, as
/// Acrobat draws a button's down appearance.
fn decoration_as(widget: &PdfObject, frame: &Frame, down: bool) -> Result<String> {
    let mut out = String::new();
    let (w, h, b) = (frame.w, frame.h, frame.border);
    let bg = match (mk_color(widget, "BG")?, down) {
        (Some(bg), true) => Some(darker(bg)),
        (None, true) => Some(Rgb {
            r: 0.75,
            g: 0.75,
            b: 0.75,
        }),
        (bg, false) => bg,
    };
    if let Some(bg) = bg {
        out += &color_op(bg, false);
        let _ = writeln!(out, "0 0 {} {} re f", num(w), num(h));
    }
    let Some(bc) = mk_color(widget, "BC")? else {
        return Ok(out);
    };
    if b <= 0.0 {
        return Ok(out);
    }
    let mut style = match widget.get_dict("BS")? {
        Some(bs) => name_of(&bs, "S")?.unwrap_or_else(|| b"S".to_vec()),
        None => b"S".to_vec(),
    };
    if down && style == b"B" {
        style = b"I".to_vec();
    }
    match style.as_slice() {
        b"U" => {
            out += &color_op(bc, true);
            let _ = writeln!(
                out,
                "{} w 0 {} m {} {} l S",
                num(b),
                num(b / 2.0),
                num(w),
                num(b / 2.0)
            );
        }
        b"B" | b"I" => {
            out += &color_op(bc, true);
            let _ = writeln!(
                out,
                "{} w {} {} {} {} re S",
                num(b),
                num(b / 2.0),
                num(b / 2.0),
                num(w - b),
                num(h - b)
            );
            // The bevel: light above and to the left, dark below and to the right (inset:
            // grey above, light grey below), as Acrobat draws them.
            let (upper, lower) = if style == b"B" {
                ("1 g", "0.5 g")
            } else {
                ("0.5 g", "0.75 g")
            };
            let (i0, i1) = (b, 2.0 * b);
            let _ = writeln!(
                out,
                "{upper}\n{i0} {i0} m {i0} {y1} l {x1} {y1} l {x2} {y2} l {i1} {y2} l {i1} {i1} l f",
                i0 = num(i0),
                i1 = num(i1),
                y1 = num(h - i0),
                x1 = num(w - i0),
                x2 = num(w - i1),
                y2 = num(h - i1)
            );
            let _ = writeln!(
                out,
                "{lower}\n{x1} {y1} m {x1} {i0} l {i0} {i0} l {i1} {i1} l {x2} {i1} l {x2} {y2} l f",
                i0 = num(i0),
                i1 = num(i1),
                x1 = num(w - i0),
                y1 = num(h - i0),
                x2 = num(w - i1),
                y2 = num(h - i1)
            );
        }
        _ => {
            out += &color_op(bc, true);
            let dash = if style == b"D" {
                let pattern = widget
                    .get_dict("BS")?
                    .and_then(|bs| bs.get_dict("D").ok().flatten())
                    .map(|d| objects::numbers(&d))
                    .transpose()?
                    .flatten()
                    .filter(|d| !d.is_empty() && d.iter().all(|v| *v >= 0.0))
                    .unwrap_or_else(|| vec![3.0]);
                let parts: Vec<String> = pattern.iter().map(|v| num(*v)).collect();
                format!("[{}] 0 d ", parts.join(" "))
            } else {
                String::new()
            };
            let _ = writeln!(
                out,
                "{dash}{} w {} {} {} {} re S",
                num(b),
                num(b / 2.0),
                num(b / 2.0),
                num(w - b),
                num(h - b)
            );
        }
    }
    Ok(out)
}

/// A string of glyphs in one font, as the content stream writes it.
fn encode(font: &FieldFont, glyphs: &[Glyph], new_ids: &HashMap<u16, u16>) -> String {
    match font {
        FieldFont::Simple { .. } => {
            let mut s = String::from("(");
            for g in glyphs {
                let b = g.code as u8;
                match b {
                    b'(' | b')' | b'\\' => {
                        s.push('\\');
                        s.push(char::from(b));
                    }
                    0x20..=0x7E => s.push(char::from(b)),
                    _ => {
                        let _ = write!(s, "\\{b:03o}");
                    }
                }
            }
            s.push(')');
            s
        }
        FieldFont::Embedded { .. } => {
            let mut s = String::from("<");
            for g in glyphs {
                let _ = write!(s, "{:04X}", new_ids.get(&g.code).copied().unwrap_or(0));
            }
            s.push('>');
            s
        }
    }
}

/// The text operators of `lines`, switching fonts where a line's glyphs change font.
fn text_ops(
    lines: &[Line],
    fonts: &[FieldFont],
    size: f64,
    color: Rgb,
    new_ids: &[HashMap<u16, u16>],
) -> String {
    let mut out = String::from("BT\n");
    out += &color_op(color, false);
    let mut current: Option<usize> = None;
    for line in lines {
        if line.glyphs.is_empty() {
            continue;
        }
        let _ = writeln!(out, "1 0 0 1 {} {} Tm", num(line.x), num(line.y));
        let mut start = 0;
        while start < line.glyphs.len() {
            let font = line.glyphs[start].font;
            let mut end = start;
            while end < line.glyphs.len() && line.glyphs[end].font == font {
                end += 1;
            }
            if current != Some(font) {
                let _ = writeln!(out, "/F{font} {} Tf", num(size));
                current = Some(font);
            }
            let _ = writeln!(
                out,
                "{} Tj",
                encode(&fonts[font], &line.glyphs[start..end], &new_ids[font])
            );
            start = end;
        }
    }
    out += "ET\n";
    out
}

/// A tag for a subset's name, from what it holds (six capital letters).
fn subset_tag(name: &str, glyphs: &[u16]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name
        .bytes()
        .chain(glyphs.iter().flat_map(|g| g.to_be_bytes()))
    {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    (0..6)
        .map(|i| char::from(b'A' + ((h >> (i * 5)) % 26) as u8))
        .collect()
}

/// Embeds the glyphs `used` (with their characters) of `face` as a Type0 font with a
/// TrueType subset; returns the font and each original glyph id's new one.
fn embed(
    doc: &mut PdfDocument,
    face: &Face,
    used: &[(u16, char)],
) -> Result<(PdfObject, HashMap<u16, u16>)> {
    let sfnt = face
        .sfnt()
        .ok_or_else(|| Error::InvalidArgument("the fallback font can't be read".into()))?;
    let gids: Vec<u16> = used.iter().map(|(g, _)| *g).collect();
    let (data, old) = sfnt
        .subset(&gids)
        .ok_or_else(|| Error::InvalidArgument("the fallback font can't be subset".into()))?;
    let new_ids: HashMap<u16, u16> = old
        .iter()
        .enumerate()
        .map(|(i, g)| (*g, i as u16))
        .collect();
    let name = format!("{}+{}", subset_tag(&face.name, &old), face.name);
    let metrics = sfnt.metrics();

    let compressed = crate::ffi::compress::deflate(&data, 9)?;
    let mut file = doc.new_dict()?;
    file.dict_put(
        "Length1",
        PdfObject::new_int(i32::try_from(data.len()).unwrap_or(i32::MAX))?,
    )?;
    file.dict_put("Filter", PdfObject::new_name("FlateDecode")?)?;
    let file = doc.add_stream(&Buffer::from_copied_bytes(&compressed)?, Some(&file), true)?;

    let mut descriptor = doc.new_dict()?;
    descriptor.dict_put("Type", PdfObject::new_name("FontDescriptor")?)?;
    descriptor.dict_put("FontName", PdfObject::new_name(&name)?)?;
    let flags = 32 | if metrics.fixed_pitch { 1 } else { 0 };
    descriptor.dict_put("Flags", PdfObject::new_int(flags)?)?;
    descriptor.dict_put(
        "FontBBox",
        objects::real_array(doc, &metrics.bbox.map(f64::round))?,
    )?;
    descriptor.dict_put(
        "ItalicAngle",
        PdfObject::new_real(metrics.italic_angle as f32)?,
    )?;
    descriptor.dict_put("Ascent", PdfObject::new_int(metrics.ascent.round() as i32)?)?;
    descriptor.dict_put(
        "Descent",
        PdfObject::new_int(metrics.descent.round() as i32)?,
    )?;
    descriptor.dict_put(
        "CapHeight",
        PdfObject::new_int(metrics.cap_height.round() as i32)?,
    )?;
    descriptor.dict_put("StemV", PdfObject::new_int(80)?)?;
    descriptor.dict_put("FontFile2", file)?;
    let descriptor = doc.add_object(&descriptor)?;

    let mut widths = doc.new_array()?;
    for g in &old {
        widths.array_push(PdfObject::new_int(
            (sfnt.advance(*g) * 1000.0).round() as i32
        )?)?;
    }
    let mut w = doc.new_array()?;
    w.array_push(PdfObject::new_int(0)?)?;
    w.array_push(widths)?;
    let mut info = doc.new_dict()?;
    info.dict_put("Registry", PdfObject::new_string("Adobe")?)?;
    info.dict_put("Ordering", PdfObject::new_string("Identity")?)?;
    info.dict_put("Supplement", PdfObject::new_int(0)?)?;
    let mut cid = doc.new_dict()?;
    cid.dict_put("Type", PdfObject::new_name("Font")?)?;
    cid.dict_put("Subtype", PdfObject::new_name("CIDFontType2")?)?;
    cid.dict_put("BaseFont", PdfObject::new_name(&name)?)?;
    cid.dict_put("CIDSystemInfo", info)?;
    cid.dict_put("FontDescriptor", descriptor)?;
    cid.dict_put("DW", PdfObject::new_int(1000)?)?;
    cid.dict_put("W", w)?;
    cid.dict_put("CIDToGIDMap", PdfObject::new_name("Identity")?)?;
    let cid = doc.add_object(&cid)?;

    let mut chars: Vec<(u16, char)> = used
        .iter()
        .filter_map(|(g, c)| new_ids.get(g).map(|n| (*n, *c)))
        .collect();
    chars.sort_unstable();
    chars.dedup_by_key(|(g, _)| *g);
    let to_unicode = doc.add_stream(
        &Buffer::from_copied_bytes(to_unicode_cmap(&chars).as_bytes())?,
        None,
        false,
    )?;

    let mut font = doc.new_dict()?;
    font.dict_put("Type", PdfObject::new_name("Font")?)?;
    font.dict_put("Subtype", PdfObject::new_name("Type0")?)?;
    font.dict_put("BaseFont", PdfObject::new_name(&name)?)?;
    font.dict_put("Encoding", PdfObject::new_name("Identity-H")?)?;
    let mut descendants = doc.new_array()?;
    descendants.array_push(cid)?;
    font.dict_put("DescendantFonts", descendants)?;
    font.dict_put("ToUnicode", to_unicode)?;
    Ok((doc.add_object(&font)?, new_ids))
}

/// A ToUnicode CMap mapping each glyph to its character.
fn to_unicode_cmap(chars: &[(u16, char)]) -> String {
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    for chunk in chars.chunks(100) {
        let _ = writeln!(out, "{} beginbfchar", chunk.len());
        for (g, c) in chunk {
            let mut units = [0u16; 2];
            let hex: String = c
                .encode_utf16(&mut units)
                .iter()
                .map(|u| format!("{u:04X}"))
                .collect();
            let _ = writeln!(out, "<{g:04X}> <{hex}>");
        }
        out += "endbfchar\n";
    }
    out += "endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n";
    out
}

/// What to draw in a field: its kind and value as the appearance shows them.
enum Content<'a> {
    Text {
        text: &'a str,
        multiline: bool,
        comb: Option<u32>,
    },
    List {
        labels: Vec<String>,
        selected: Vec<bool>,
        top: usize,
    },
}

/// Writes a new normal appearance for a text or choice widget showing its field's value.
/// The caller has written the value (`/V`) already.
pub fn write(doc: &mut PdfDocument, widget: &mut PdfObject) -> Result<()> {
    write_shown(doc, widget, None)
}

/// Writes a widget's appearance as [`write`] does, showing `formatted` in place of the
/// value of a text field or a dropdown: what the field's format script made of the value
/// (ADR 0039). Never given for a password field.
pub fn write_shown(
    doc: &mut PdfDocument,
    widget: &mut PdfObject,
    formatted: Option<&str>,
) -> Result<()> {
    let form = super::acro_form(doc)?;
    let kind = super::kind(widget)?;
    let flags = super::flags(widget)?;
    let value = widget.get_dict_inheritable("V")?;
    let value_text = match &value {
        Some(v) => text_of(v)?.unwrap_or_default(),
        None => String::new(),
    };
    let options = match kind {
        Some(super::FieldKind::Combo | super::FieldKind::List) => read_options(widget)?,
        _ => Vec::new(),
    };
    let selected = super::read::read_selected(widget, value.as_ref(), &options)?;

    let shown: String;
    let content = match kind {
        Some(super::FieldKind::Text) => {
            let multiline = flags & ff::MULTILINE != 0;
            let max_len = match super::inherited_int(widget, "MaxLen")? {
                Some(n) if n > 0 => Some(n as u32),
                _ => None,
            };
            let comb = if flags & (ff::COMB | ff::MULTILINE | ff::PASSWORD | ff::FILE_SELECT)
                == ff::COMB
            {
                max_len
            } else {
                None
            };
            let text = clean(formatted.unwrap_or(&value_text));
            shown = if flags & ff::PASSWORD != 0 {
                text.chars().filter(|c| *c != '\n').map(|_| '*').collect()
            } else if multiline {
                text
            } else {
                text.replace('\n', " ")
            };
            Content::Text {
                text: &shown,
                multiline,
                comb,
            }
        }
        Some(super::FieldKind::Combo) => {
            // The chosen item's label, or what was typed in an editable dropdown; or what
            // its format script made of it.
            let label = match formatted {
                Some(f) => f.to_owned(),
                None => selected
                    .first()
                    .map(|v| {
                        options
                            .iter()
                            .find(|o| &o.value == v)
                            .map_or(v.clone(), |o| o.label.clone())
                    })
                    .unwrap_or_default(),
            };
            shown = clean(&label).replace('\n', " ");
            Content::Text {
                text: &shown,
                multiline: false,
                comb: None,
            }
        }
        Some(super::FieldKind::List) => {
            let top = match super::inherited_int(widget, "TI")? {
                Some(t) if t > 0 => t as usize,
                _ => 0,
            };
            Content::List {
                labels: options
                    .iter()
                    .map(|o| clean(&o.label).replace('\n', " "))
                    .collect(),
                selected: options
                    .iter()
                    .map(|o| selected.contains(&o.value))
                    .collect(),
                top,
            }
        }
        Some(super::FieldKind::Button) => {
            shown = clean(&super::design::mk_text(widget, "CA")?.unwrap_or_default())
                .replace('\n', " ");
            Content::Text {
                text: &shown,
                multiline: false,
                comb: None,
            }
        }
        _ => {
            return Err(Error::InvalidArgument(
                "only text, choice and push button fields have their appearance drawn by Lectrix"
                    .into(),
            ));
        }
    };
    let button = kind == Some(super::FieldKind::Button);

    let (frame, rotate) = widget_frame(widget)?;
    let Frame { w, h, border, .. } = frame;

    let da = default_appearance(widget, form.as_ref())?;
    let color = da.color.unwrap_or(Rgb::BLACK);
    // A push button's caption is centred.
    let align = if button {
        TextAlign::Center
    } else {
        alignment(widget, form.as_ref())?
    };

    // Everything shown, in one string, so the fonts are chosen once for all of it.
    let all_text = match &content {
        Content::Text { text, .. } => (*text).to_owned(),
        Content::List { labels, .. } => labels.join("\n"),
    };
    let shaped = shape(doc, form.as_ref(), da.font.as_deref(), &all_text)?;

    let (lines, size, highlights) = layout(&shaped, &content, &frame, align, da.size)?;

    let (resources, new_ids) = font_resources(doc, &shaped)?;

    let mut body = String::new();
    body += "/Tx BMC\nq\n";
    let inner = (
        border.max(0.0),
        w - 2.0 * border.max(0.0),
        h - 2.0 * border.max(0.0),
    );
    let _ = writeln!(
        body,
        "{} {} {} {} re W n",
        num(inner.0),
        num(inner.0),
        num(inner.1.max(0.0)),
        num(inner.2.max(0.0))
    );
    for (y, height) in &highlights {
        let _ = writeln!(
            body,
            "{} {} {} rg {} {} {} {} re f",
            num(LIST_HIGHLIGHT[0]),
            num(LIST_HIGHLIGHT[1]),
            num(LIST_HIGHLIGHT[2]),
            num(inner.0),
            num(*y),
            num(inner.1.max(0.0)),
            num(*height)
        );
    }
    if lines.iter().any(|l| !l.glyphs.is_empty()) {
        body += &text_ops(&lines, &shaped.fonts, size, color, &new_ids);
    }
    body += "Q\nEMC\n";

    let stream = decoration(widget, &frame)? + &body;
    let mut ap = doc.new_dict()?;
    if button {
        // A push button also looks pressed while it is clicked (`/D`).
        let down = decoration_as(widget, &frame, true)? + &body;
        let fonts = resources.try_clone()?;
        let down = form_xobject(doc, &frame, rotate, fonts, &down)?;
        ap.dict_put("D", down)?;
    }
    let normal = form_xobject(doc, &frame, rotate, resources, &stream)?;
    ap.dict_put("N", normal)?;
    widget.dict_put("AP", ap)?;
    Ok(())
}

/// The fonts of `shaped` as a resource dictionary's `/Font` (`/F0`, `/F1`…), embedded fonts
/// as subsets of the glyphs used; with each font's new glyph ids (empty for simple fonts).
fn font_resources(
    doc: &mut PdfDocument,
    shaped: &Shaped,
) -> Result<(PdfObject, Vec<HashMap<u16, u16>>)> {
    let mut new_ids: Vec<HashMap<u16, u16>> = vec![HashMap::new(); shaped.fonts.len()];
    let mut resources = doc.new_dict()?;
    for (i, font) in shaped.fonts.iter().enumerate() {
        let obj = match font {
            FieldFont::Simple { resource, .. } => resource.clone(),
            FieldFont::Embedded { face } => {
                let mut used: Vec<(u16, char)> = Vec::new();
                for g in shaped.items.iter().flatten().filter(|g| g.font == i) {
                    if !used.iter().any(|(c, _)| *c == g.code) {
                        used.push((g.code, g.ch));
                    }
                }
                let (obj, ids) = embed(doc, face, &used)?;
                new_ids[i] = ids;
                obj
            }
        };
        resources.dict_put(format!("F{i}").as_str(), obj)?;
    }
    Ok((resources, new_ids))
}

/// One line of text set by [`text_run`].
pub(crate) struct RunLine {
    /// Its operators: the font set where it changes (from the first line's first glyph
    /// on), then the glyphs (`Tj`).
    pub ops: String,
    /// Its width in points, the character spacing after each character included.
    pub width: f64,
}

/// Text set line by line for a drawing of Lectrix's own (Fill & Sign, `crate::fillsign`):
/// in `first` where it has the characters (a typed signature's font), else as a form
/// field's text is set in a font of `look` (the standard font when Windows-1252 has the
/// text, else installed fonts, embedded as subsets). Returns the fonts (a resource
/// dictionary's `/Font`: `/F0`, `/F1`…) and the lines. Text that needs shaping, or a
/// character no font has, is refused (`Error::UnwritableText`).
pub(crate) fn text_run(
    doc: &mut PdfDocument,
    text: &str,
    look: Look,
    first: Option<Arc<Face>>,
    size: f64,
    char_spacing: f64,
) -> Result<(PdfObject, Vec<RunLine>)> {
    let text = clean(text);
    let shaped = match first {
        Some(face) => {
            let shaping: String = text.chars().filter(|c| needs_shaping(*c)).collect();
            if !shaping.is_empty() {
                return Err(Error::UnwritableText(dedup(&shaping)));
            }
            let mut faces = vec![face];
            for f in fallback::candidates(look, &text) {
                if !faces.iter().any(|g| Arc::ptr_eq(g, &f)) {
                    faces.push(f);
                }
            }
            shape_installed(&faces, &text)?
        }
        None => {
            let name = match look {
                Look::Sans => "Helvetica",
                Look::Serif => "Times-Roman",
                Look::Mono => "Courier",
            };
            shape(doc, None, Some(name), &text)?
        }
    };
    let (resources, new_ids) = font_resources(doc, &shaped)?;
    let mut lines = Vec::new();
    let mut current: Option<usize> = None;
    for line in shaped.items.split(Option::is_none) {
        let glyphs: Vec<Glyph> = line.iter().flatten().copied().collect();
        let mut ops = String::new();
        let mut start = 0;
        while start < glyphs.len() {
            let font = glyphs[start].font;
            let mut end = start;
            while end < glyphs.len() && glyphs[end].font == font {
                end += 1;
            }
            if current != Some(font) {
                let _ = writeln!(ops, "/F{font} {} Tf", num(size));
                current = Some(font);
            }
            let _ = writeln!(
                ops,
                "{}Tj",
                encode(&shaped.fonts[font], &glyphs[start..end], &new_ids[font])
            );
            start = end;
        }
        lines.push(RunLine {
            ops,
            width: width_of(&glyphs) * size + char_spacing * glyphs.len() as f64,
        });
    }
    Ok((resources, lines))
}

/// Text for a drawing that fits it to its boxes (a digital signature's look): its lines
/// one after another, each wrapped to a width and set at a size as asked, all in the same
/// fonts, which are chosen as a form field's are.
pub(crate) struct FittedText {
    shaped: Shaped,
    new_ids: Vec<HashMap<u16, u16>>,
    /// A resource dictionary's `/Font`.
    pub fonts: PdfObject,
}

/// Lines set at one size ([`FittedText::fit`]).
pub(crate) struct Fitted {
    pub size: f64,
    lines: Vec<Vec<Glyph>>,
}

impl Fitted {
    pub fn height(&self) -> f64 {
        self.lines.len() as f64 * self.size * LINE_HEIGHT
    }
}

impl FittedText {
    pub fn new(doc: &mut PdfDocument, text: &str) -> Result<FittedText> {
        let shaped = shape(doc, None, Some("Helvetica"), &clean(text))?;
        let (fonts, new_ids) = font_resources(doc, &shaped)?;
        Ok(FittedText {
            shaped,
            new_ids,
            fonts,
        })
    }

    /// The lines of the text from number `from` up to `to`, wrapped to `width` at the
    /// largest size up to `most` at which they fit in `height` without a word broken; at
    /// the smallest, as many lines as fit.
    pub fn fit(&self, from: usize, to: usize, width: f64, height: f64, most: f64) -> Fitted {
        let paragraphs: Vec<&[Option<Glyph>]> = self
            .shaped
            .items
            .split(Option::is_none)
            .skip(from)
            .take(to.saturating_sub(from))
            .collect();
        let longest = paragraphs
            .iter()
            .flat_map(|p| p.split(|g| g.is_none_or(|g| g.ch == ' ' || is_cjk(g.ch))))
            .map(|word| word.iter().flatten().map(|g| g.width).sum())
            .fold(0.0, f64::max);
        let mut size = most.max(MIN_AUTO_SIZE);
        loop {
            let lines: Vec<Vec<Glyph>> = paragraphs
                .iter()
                .flat_map(|p| wrap(p, width / size))
                .collect();
            let smallest = size <= MIN_AUTO_SIZE;
            let fits = lines.len() as f64 * size * LINE_HEIGHT <= height;
            if smallest || fits && longest * size <= width {
                let room = (height / (size * LINE_HEIGHT)).floor().max(1.0) as usize;
                return Fitted {
                    size,
                    lines: lines.into_iter().take(room).collect(),
                };
            }
            size = (size - 0.25).max(MIN_AUTO_SIZE);
        }
    }

    /// The operators that draw `text` with its top-left corner at (`x`, `top`).
    pub fn draw(&self, text: Fitted, x: f64, top: f64, color: Rgb) -> String {
        let step = text.size * LINE_HEIGHT;
        let lines: Vec<Line> = text
            .lines
            .into_iter()
            .enumerate()
            .map(|(i, glyphs)| Line {
                x,
                y: top - step * (i + 1) as f64 + DESCENT * text.size + (step - text.size) / 2.0,
                glyphs,
            })
            .collect();
        text_ops(&lines, &self.shaped.fonts, text.size, color, &self.new_ids)
    }
}

/// Writes the appearance of a widget with what `draw` draws over its background and
/// border: given the width and height inside them, upright, it returns the content, from
/// the bottom-left corner there, and its resources.
pub(crate) fn write_drawn(
    doc: &mut PdfDocument,
    widget: &mut PdfObject,
    draw: impl FnOnce(&mut PdfDocument, f64, f64) -> Result<(String, PdfObject)>,
) -> Result<()> {
    let (frame, rotate) = widget_frame(widget)?;
    let pad = frame.border.max(1.0);
    let (w, h) = (frame.w - 2.0 * pad, frame.h - 2.0 * pad);
    let mut stream = decoration(widget, &frame)?;
    let resources = if w > 0.0 && h > 0.0 {
        let (content, resources) = draw(doc, w, h)?;
        let (x, y) = (num(pad), num(pad));
        let _ = write!(
            stream,
            "q\n1 0 0 1 {x} {y} cm\n0 0 {} {} re W n\n{content}Q\n",
            num(w),
            num(h)
        );
        resources
    } else {
        doc.new_dict()?
    };
    let normal = form_xobject_with(doc, &frame, rotate, resources, &stream)?;
    let mut ap = doc.new_dict()?;
    ap.dict_put("N", normal)?;
    widget.dict_put("AP", ap)?;
    Ok(())
}

/// Writes the appearance of a signature field that holds no signature: its background and
/// border, as Acrobat draws an empty one.
pub fn write_signature(doc: &mut PdfDocument, widget: &mut PdfObject) -> Result<()> {
    let (frame, rotate) = widget_frame(widget)?;
    let stream = decoration(widget, &frame)?;
    let normal = form_xobject(doc, &frame, rotate, doc.new_dict()?, &stream)?;
    let mut ap = doc.new_dict()?;
    ap.dict_put("N", normal)?;
    widget.dict_put("AP", ap)?;
    Ok(())
}

/// The widget's frame (size, border, inset) and its turn (`/MK /R`, normalized).
fn widget_frame(widget: &PdfObject) -> Result<(Frame, i32)> {
    let rect = widget
        .get_dict("Rect")?
        .map(|r| objects::rect(&r))
        .transpose()?
        .flatten()
        .ok_or_else(|| Error::InvalidArgument("the field has no rectangle".into()))?;
    let rotate = match widget.get_dict("MK")? {
        Some(mk) => match mk.get_dict("R")? {
            Some(r) => objects::number(&r)?.map_or(0, |v| v.round() as i32),
            None => 0,
        },
        None => 0,
    };
    let rotate = crate::geometry::normalize_rotation(rotate);
    let (mut w, mut h) = (rect.width(), rect.height());
    if rotate == 90 || rotate == 270 {
        std::mem::swap(&mut w, &mut h);
    }
    let border = border_width(widget)?;
    let bevelled = matches!(
        widget
            .get_dict("BS")?
            .map(|bs| name_of(&bs, "S"))
            .transpose()?
            .flatten()
            .as_deref(),
        Some(b"B" | b"I")
    );
    let pad = if border <= 0.0 {
        2.0
    } else if bevelled {
        4.0 * border
    } else {
        2.0 * border
    };
    Ok((Frame { w, h, border, pad }, rotate))
}

/// A form XObject of the frame's size, turned by `rotate`, drawing `stream` with the fonts
/// `fonts`.
fn form_xobject(
    doc: &mut PdfDocument,
    frame: &Frame,
    rotate: i32,
    fonts: PdfObject,
    stream: &str,
) -> Result<PdfObject> {
    let mut resources = doc.new_dict()?;
    resources.dict_put("Font", fonts)?;
    form_xobject_with(doc, frame, rotate, resources, stream)
}

/// [`form_xobject`] with all of its resources given.
fn form_xobject_with(
    doc: &mut PdfDocument,
    frame: &Frame,
    rotate: i32,
    resources: PdfObject,
    stream: &str,
) -> Result<PdfObject> {
    let mut form_dict = doc.new_dict()?;
    form_dict.dict_put("Type", PdfObject::new_name("XObject")?)?;
    form_dict.dict_put("Subtype", PdfObject::new_name("Form")?)?;
    form_dict.dict_put(
        "BBox",
        objects::real_array(doc, &[0.0, 0.0, frame.w, frame.h])?,
    )?;
    let matrix: [f64; 6] = match rotate {
        90 => [0.0, 1.0, -1.0, 0.0, 0.0, 0.0],
        180 => [-1.0, 0.0, 0.0, -1.0, 0.0, 0.0],
        270 => [0.0, -1.0, 1.0, 0.0, 0.0, 0.0],
        _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };
    form_dict.dict_put("Matrix", objects::real_array(doc, &matrix)?)?;
    form_dict.dict_put("Resources", resources)?;
    Ok(doc.add_stream(
        &Buffer::from_copied_bytes(stream.as_bytes())?,
        Some(&form_dict),
        false,
    )?)
}

/// Widths and heights (in ems) of the ZapfDingbats marks a checkbox or radio button can
/// show (`/MK /CA`): check, circle, cross, diamond, square, star.
fn mark_metrics(mark: u8) -> (f64, f64) {
    match mark {
        b'l' => (0.791, 0.705),
        b'8' => (0.758, 0.692),
        b'u' => (0.759, 0.734),
        b'n' => (0.761, 0.691),
        b'H' => (0.816, 0.705),
        _ => (0.846, 0.705),
    }
}

/// Four Bézier curves round a circle at (`cx`, `cy`) of radius `r`.
pub(crate) fn circle(cx: f64, cy: f64, r: f64) -> String {
    let k = r * 0.552_284_75;
    format!(
        "{x1} {cy} m {x1} {u} {v} {y1} {cx} {y1} c {w} {y1} {x0} {u} {x0} {cy} c {x0} {d} {w} {y0} {cx} {y0} c {v} {y0} {x1} {d} {x1} {cy} c\n",
        x0 = num(cx - r),
        x1 = num(cx + r),
        y0 = num(cy - r),
        y1 = num(cy + r),
        cx = num(cx),
        cy = num(cy),
        u = num(cy + k),
        d = num(cy - k),
        v = num(cx + k),
        w = num(cx - k),
    )
}

/// Writes the appearances of a checkbox or radio button widget that has none: `/Off`, and
/// `on` showing its mark (`/MK /CA` in ZapfDingbats, a check for checkboxes and a dot for
/// radio buttons by default), as Acrobat draws them: a radio button whose mark is the dot is
/// round, everything else square. The caller sets `/AS`.
pub fn write_button(doc: &mut PdfDocument, widget: &mut PdfObject, on: &[u8]) -> Result<()> {
    let radio = super::kind(widget)? == Some(super::FieldKind::Radio);
    let mark = match widget
        .get_dict("MK")?
        .map(|mk| mk.get_dict("CA"))
        .transpose()?
        .flatten()
    {
        Some(ca) => text_of(&ca)?
            .and_then(|t| t.bytes().next())
            .filter(u8::is_ascii_graphic),
        None => None,
    }
    .unwrap_or(if radio { b'l' } else { b'4' });
    let round = radio && mark == b'l';
    let (frame, rotate) = widget_frame(widget)?;
    let Frame { w, h, border, pad } = frame;

    let decoration = if round {
        let mut out = String::new();
        let r = w.min(h) / 2.0;
        if let Some(bg) = mk_color(widget, "BG")? {
            out += &color_op(bg, false);
            out += &circle(w / 2.0, h / 2.0, r);
            out += "f\n";
        }
        if let Some(bc) = mk_color(widget, "BC")?
            && border > 0.0
        {
            out += &color_op(bc, true);
            let _ = writeln!(out, "{} w", num(border));
            out += &circle(w / 2.0, h / 2.0, (r - border / 2.0).max(0.0));
            out += "S\n";
        }
        out
    } else {
        decoration(widget, &frame)?
    };

    let form = super::acro_form(doc)?;
    let da = default_appearance(widget, form.as_ref())?;
    let color = da.color.unwrap_or(Rgb::BLACK);
    let mut on_stream = decoration.clone();
    if round {
        // The dot, a quarter of the button across.
        on_stream += &color_op(color, false);
        on_stream += &circle(w / 2.0, h / 2.0, w.min(h) / 4.0);
        on_stream += "f\n";
    } else {
        let (mw, mh) = mark_metrics(mark);
        let (aw, ah) = ((w - 2.0 * pad).max(0.0), (h - 2.0 * pad).max(0.0));
        let size = match da.size.filter(|s| *s > 0.0) {
            Some(s) => s,
            None => (aw / mw).min(ah / mh),
        };
        let x = (w - size * mw) / 2.0;
        let y = (h - size * mh) / 2.0;
        on_stream += "q BT\n";
        on_stream += &color_op(color, false);
        let escaped = match mark {
            b'(' | b')' | b'\\' => format!("\\{}", mark as char),
            m => (m as char).to_string(),
        };
        let _ = writeln!(
            on_stream,
            "/ZaDb {} Tf {} {} Td ({escaped}) Tj\nET Q",
            num(size),
            num(x),
            num(y)
        );
    }

    // While pressed (`/D`), the button's background darker, as Acrobat draws it.
    let pressed = if round {
        let mut out = String::new();
        let r = w.min(h) / 2.0;
        out += &color_op(
            mk_color(widget, "BG")?.map_or(
                Rgb {
                    r: 0.75,
                    g: 0.75,
                    b: 0.75,
                },
                darker,
            ),
            false,
        );
        out += &circle(w / 2.0, h / 2.0, r);
        out += "f\n";
        if let Some(bc) = mk_color(widget, "BC")?
            && border > 0.0
        {
            out += &color_op(bc, true);
            let _ = writeln!(out, "{} w", num(border));
            out += &circle(w / 2.0, h / 2.0, (r - border / 2.0).max(0.0));
            out += "S\n";
        }
        out
    } else {
        decoration_as(widget, &frame, true)?
    };
    let mark_part = &on_stream[decoration.len()..];
    let zadb_fonts = |doc: &PdfDocument| -> Result<PdfObject> {
        let mut fonts = doc.new_dict()?;
        if !round {
            let mut zadb = doc.new_dict()?;
            zadb.dict_put("Type", PdfObject::new_name("Font")?)?;
            zadb.dict_put("Subtype", PdfObject::new_name("Type1")?)?;
            zadb.dict_put("BaseFont", PdfObject::new_name("ZapfDingbats")?)?;
            fonts.dict_put("ZaDb", zadb)?;
        }
        Ok(fonts)
    };
    let on_name = String::from_utf8_lossy(on).into_owned();
    let mut ap = doc.new_dict()?;
    let mut normal = doc.new_dict()?;
    let off = form_xobject(doc, &frame, rotate, doc.new_dict()?, &decoration)?;
    let fonts = zadb_fonts(doc)?;
    let on_obj = form_xobject(doc, &frame, rotate, fonts, &on_stream)?;
    normal.dict_put(on_name.as_str(), on_obj)?;
    normal.dict_put("Off", off)?;
    ap.dict_put("N", normal)?;
    let mut down = doc.new_dict()?;
    let off_down = form_xobject(doc, &frame, rotate, doc.new_dict()?, &pressed)?;
    let fonts = zadb_fonts(doc)?;
    let on_down = form_xobject(doc, &frame, rotate, fonts, &(pressed.clone() + mark_part))?;
    down.dict_put(on_name.as_str(), on_down)?;
    down.dict_put("Off", off_down)?;
    ap.dict_put("D", down)?;
    widget.dict_put("AP", ap)?;
    Ok(())
}

/// Text laid out in a field: its lines, the font size, and the list rows to highlight
/// (bottom and height).
type Layout = (Vec<Line>, f64, Vec<(f64, f64)>);

/// Places the shaped text in the frame.
fn layout(
    shaped: &Shaped,
    content: &Content<'_>,
    frame: &Frame,
    align: TextAlign,
    size: Option<f64>,
) -> Result<Layout> {
    let Frame {
        w, h, border, pad, ..
    } = *frame;
    let avail_w = (w - 2.0 * pad).max(0.0);
    let avail_h = (h - 2.0 * pad).max(0.0);
    let x_for = |width: f64, size: f64| match align {
        TextAlign::Left => pad,
        TextAlign::Center => (w - width * size) / 2.0,
        TextAlign::Right => w - pad - width * size,
    };
    match content {
        Content::Text {
            comb: Some(cells), ..
        } => {
            let glyphs: Vec<Glyph> = shaped.items.iter().flatten().copied().collect();
            let cells = (*cells).max(1);
            let cell_w = (w - 2.0 * border) / f64::from(cells);
            let widest = glyphs.iter().map(|g| g.width).fold(0.0, f64::max);
            let size = match size {
                Some(s) => s,
                None => {
                    let by_width = if widest > 0.0 {
                        cell_w * 0.9 / widest
                    } else {
                        avail_h
                    };
                    avail_h.min(by_width).max(MIN_AUTO_SIZE)
                }
            };
            let y = pad + (avail_h - size) / 2.0 + DESCENT * size;
            let lines = glyphs
                .iter()
                .take(cells as usize)
                .enumerate()
                .map(|(i, g)| Line {
                    x: border + cell_w * (i as f64 + 0.5) - g.width * size / 2.0,
                    y,
                    glyphs: vec![*g],
                })
                .collect();
            Ok((lines, size, Vec::new()))
        }
        Content::Text {
            multiline: false, ..
        } => {
            let glyphs: Vec<Glyph> = shaped.items.iter().flatten().copied().collect();
            let width = width_of(&glyphs);
            let size = match size {
                Some(s) => s,
                None => {
                    let by_width = if width > 0.0 {
                        avail_w / width
                    } else {
                        avail_h
                    };
                    avail_h.min(by_width).max(MIN_AUTO_SIZE)
                }
            };
            let y = pad + (avail_h - size) / 2.0 + DESCENT * size;
            Ok((
                vec![Line {
                    x: x_for(width, size),
                    y,
                    glyphs,
                }],
                size,
                Vec::new(),
            ))
        }
        Content::Text {
            multiline: true, ..
        } => {
            let place = |size: f64| -> Vec<Vec<Glyph>> { wrap(&shaped.items, avail_w / size) };
            let size = match size {
                Some(s) => s,
                None => {
                    let mut s = MAX_WRAPPED_AUTO_SIZE;
                    while s > MIN_AUTO_SIZE
                        && place(s).len() as f64 * s * LINE_HEIGHT > avail_h + 1e-6
                    {
                        s -= 0.5;
                    }
                    s.max(MIN_AUTO_SIZE)
                }
            };
            let first = h - pad - (1.0 - DESCENT) * size;
            let lines = place(size)
                .into_iter()
                .enumerate()
                .map(|(i, glyphs)| Line {
                    x: x_for(width_of(&glyphs), size),
                    y: first - i as f64 * size * LINE_HEIGHT,
                    glyphs,
                })
                .collect();
            Ok((lines, size, Vec::new()))
        }
        Content::List { selected, top, .. } => {
            let size = size.unwrap_or(MAX_WRAPPED_AUTO_SIZE);
            let row = size * LINE_HEIGHT;
            let rows: Vec<Vec<Glyph>> = shaped
                .items
                .split(|i| i.is_none())
                .map(|r| r.iter().flatten().copied().collect())
                .collect();
            let mut lines = Vec::new();
            let mut highlights = Vec::new();
            let top_y = h - border;
            for (n, (glyphs, chosen)) in rows.iter().zip(selected).skip(*top).enumerate() {
                let row_top = top_y - n as f64 * row;
                if row_top <= border {
                    break;
                }
                if *chosen {
                    highlights.push((row_top - row, row));
                }
                lines.push(Line {
                    x: x_for(width_of(glyphs), size),
                    y: row_top - row + (row - size) / 2.0 + DESCENT * size,
                    glyphs: glyphs.clone(),
                });
            }
            Ok((lines, size, highlights))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyphs(s: &str) -> Vec<Option<Glyph>> {
        s.chars()
            .map(|ch| {
                (ch != '\n').then_some(Glyph {
                    font: 0,
                    code: 0,
                    width: 1.0,
                    ch,
                })
            })
            .collect()
    }

    fn text(lines: &[Vec<Glyph>]) -> Vec<String> {
        lines
            .iter()
            .map(|l| l.iter().map(|g| g.ch).collect())
            .collect()
    }

    #[test]
    fn wraps_at_spaces_and_breaks_long_words() {
        assert_eq!(text(&wrap(&glyphs("aa bb cc"), 5.0)), ["aa bb", "cc"]);
        assert_eq!(text(&wrap(&glyphs("abcdefgh"), 3.0)), ["abc", "def", "gh"]);
        assert_eq!(text(&wrap(&glyphs("a\n\nb"), 9.0)), ["a", "", "b"]);
        assert_eq!(text(&wrap(&glyphs("東京大阪"), 2.0)), ["東京", "大阪"]);
        assert_eq!(text(&wrap(&glyphs("ab   "), 2.0)), ["ab"]);
    }

    #[test]
    fn numbers_are_written_short() {
        assert_eq!(num(2.0), "2");
        assert_eq!(num(7.399_999_8), "7.4");
        assert_eq!(num(-0.00001), "0");
        assert_eq!(num(0.600006), "0.6");
    }

    #[test]
    fn shaping_scripts_are_told_apart() {
        assert!(needs_shaping('م'));
        assert!(needs_shaping('ש'));
        assert!(needs_shaping('क'));
        assert!(!needs_shaping('Ж'));
        assert!(!needs_shaping('ł'));
        assert!(!needs_shaping('東'));
    }

    #[test]
    fn to_unicode_maps_glyphs_to_characters() {
        let cmap = to_unicode_cmap(&[(1, 'Ж'), (2, '😀')]);
        assert!(cmap.contains("<0001> <0416>"));
        assert!(cmap.contains("<0002> <D83DDE00>"));
    }

    #[test]
    fn cleaning_keeps_line_breaks_and_drops_controls() {
        assert_eq!(clean("a\r\nb\rc\td\u{7}"), "a\nb\nc d");
    }
}
