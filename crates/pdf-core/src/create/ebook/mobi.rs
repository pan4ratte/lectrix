//! MOBI, Kindle's older format (version 6 and before): a Palm database whose records hold
//! one long web page, compressed, then its pictures and its table of contents. Links in it
//! go by position in the page. Kindle's later format (KF8, `.azw3`) is not read; a file
//! that has both, as Amazon's tools made them, is read by its older half.
//!
//! The layout of the records is the one the MobileRead wiki and KindleUnpack describe.

use std::collections::BTreeMap;

use super::html::{self, Piece, Tag, push_tag, scale_lengths};
use super::xml::escape;
use super::{
    Book, Chapter, Entry, HYPHENS, Shown, SourceKind, Style, Target, cover_picture, damaged,
    language,
};
use crate::error::Result;
use crate::ffi::ebook::decode_text;

/// The look Kindle gives a page that says nothing else.
const LOOK: &str = "\
    p{margin:0;text-indent:1.5em}\
    body{text-align:justify}h1,h2,h3,h4,h5,h6{text-align:left}\
    dl,ol,ul{margin:0}blockquote{margin:0 0 0 2em}\
    center{display:block;text-align:center}\
    big{font-size:1.17em}strike,s{text-decoration:line-through}u{text-decoration:underline}";

/// The most text a book is taken to have; more is a damaged file's doing.
const MAX_TEXT: usize = 256 << 20;
/// How deep a phrase of the compression's dictionary may be made of others.
const MAX_PHRASE_DEPTH: usize = 32;
const NONE: u32 = 0xFFFF_FFFF;

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn usize_at(data: &[u8], at: usize) -> Option<usize> {
    u32_at(data, at).and_then(|v| usize::try_from(v).ok())
}

/// What kind of Kindle file `data` is, if it is one.
pub(super) fn kind(data: &[u8]) -> Option<SourceKind> {
    if data.starts_with(b"TPZ") || data.starts_with(b"\xEADRMION\xEE") {
        return Some(SourceKind::UnreadableEbook("Kindle"));
    }
    if data.starts_with(b"CONT")
        && data
            .windows(8)
            .take(65536)
            .any(|w| w == b"kfxlib-\x00" || w == b"yj.eidhas")
    {
        return Some(SourceKind::UnreadableEbook("KFX"));
    }
    if data.get(60..68)? != b"BOOKMOBI" {
        return None;
    }
    let records = Records::new(data);
    let head = records.get(0)?;
    Some(if u16_at(head, 12) != Some(0) {
        SourceKind::ProtectedEbook
    } else if version(head) >= 8 {
        SourceKind::UnreadableEbook("AZW3")
    } else {
        SourceKind::Ebook
    })
}

fn version(head: &[u8]) -> u32 {
    u32_at(head, 36).unwrap_or(0)
}

/// The records of a Palm database.
struct Records<'a> {
    data: &'a [u8],
    count: usize,
}

impl<'a> Records<'a> {
    fn new(data: &'a [u8]) -> Records<'a> {
        Records {
            data,
            count: u16_at(data, 76).map_or(0, usize::from),
        }
    }

    fn get(&self, index: usize) -> Option<&'a [u8]> {
        if index >= self.count {
            return None;
        }
        let from = usize_at(self.data, 78 + 8 * index)?;
        let to = if index + 1 < self.count {
            usize_at(self.data, 78 + 8 * (index + 1))?
        } else {
            self.data.len()
        };
        self.data.get(from..to.min(self.data.len()))
    }
}

pub(super) fn read(data: &[u8], style: &Style) -> Result<Book> {
    let records = Records::new(data);
    let head = records
        .get(0)
        .ok_or_else(|| damaged("the MOBI file has no records"))?;
    let raw = text(&records, head)?;
    if raw.starts_with(b"%MOP") {
        // (A PDF in Kindle's wrapping.)
        return Err(damaged("the book is a Kindle print replica"));
    }
    let encoding = match u32_at(head, 28) {
        Some(65001) => "utf-8",
        _ => "windows-1252",
    };
    let mut book = Book::default();
    let first_picture = usize_at(head, 108).unwrap_or(usize::MAX);
    let about = About::read(head, encoding);
    book.title = about.title;
    book.authors = about.authors;
    book.language = about.language;
    book.cover = (about.cover)
        .and_then(|offset| records.get(first_picture.checked_add(offset)?))
        .and_then(|data| cover_picture(data.to_vec()));

    let contents = contents(&records, head, encoding);
    let pages = Pages::cut(&raw, contents.iter().map(|c| c.position));
    let language = book
        .language
        .as_deref()
        .map_or_else(String::new, |l| format!(" lang=\"{}\"", escape(l)));
    let look = format!("{HYPHENS}{LOOK}{}", style.after);
    let mut shown = Vec::new();
    for (index, range) in pages.ranges.iter().enumerate() {
        let body = pages.write(index, range.clone(), encoding, style.em, &mut shown);
        let page = format!(
            "<html{language}><head><style type=\"text/css\">{look}</style></head><body>{body}</body></html>"
        );
        let (pictures, text) = html::pictures_and_text(&page);
        let blank = pictures.is_empty() && text == 0;
        // The cover is often the first page too.
        let cover = index == 0 && book.cover.is_some() && text == 0 && pictures.len() == 1;
        book.chapters.push(Chapter {
            path: file_name(index),
            shown: match (blank, cover) {
                (true, _) => Shown::Blank,
                (_, true) => Shown::AsCover,
                _ => Shown::Pages,
            },
        });
        book.files.push((file_name(index), page.into_bytes()));
    }
    book.contents = if contents.is_empty() {
        pages.listed_contents(encoding)
    } else {
        tree(&contents, &pages)
    };
    shown.sort_unstable();
    shown.dedup();
    for number in shown {
        // (Pictures are numbered from one.)
        let record = (number.checked_sub(1)).and_then(|n| first_picture.checked_add(n));
        if let Some(data) = record.and_then(|r| records.get(r)) {
            book.files.push((picture_path(number), data.to_vec()));
        }
    }
    Ok(book)
}

fn file_name(index: usize) -> String {
    format!("text/{index:05}.xhtml")
}

fn picture_path(number: usize) -> String {
    format!("pictures/{number}")
}

/// What the file says about the book.
#[derive(Default)]
struct About {
    title: Option<String>,
    authors: Vec<String>,
    language: Option<String>,
    /// The cover's place among the pictures.
    cover: Option<usize>,
}

impl About {
    fn read(head: &[u8], encoding: &str) -> About {
        let mut about = About::default();
        let words = |data: &[u8]| {
            let text = decode(encoding, data);
            let text = text.trim().trim_end_matches('\0').to_owned();
            (!text.is_empty()).then_some(text)
        };
        let extra = usize_at(head, 20).unwrap_or(0).saturating_add(16);
        if u32_at(head, 128).unwrap_or(0) & 0x40 != 0
            && head.get(extra..extra.saturating_add(4)) == Some(b"EXTH")
        {
            let count = u32_at(head, extra + 8).unwrap_or(0);
            let mut at = extra + 12;
            for _ in 0..count {
                let (Some(kind), Some(len)) = (u32_at(head, at), usize_at(head, at + 4)) else {
                    break;
                };
                let Some(value) = head.get(at + 8..at.saturating_add(len)) else {
                    break;
                };
                match kind {
                    100 => about.authors.extend(words(value)),
                    201 => {
                        about.cover = u32_at(value, 0)
                            .filter(|&v| v != NONE)
                            .and_then(|v| usize::try_from(v).ok());
                    }
                    503 => about.title = words(value),
                    524 => about.language = words(value).and_then(|l| language(&l)),
                    _ => {}
                }
                at += len;
            }
        }
        if about.title.is_none()
            && let (Some(from), Some(len)) = (usize_at(head, 84), usize_at(head, 88))
        {
            about.title = head.get(from..from.saturating_add(len)).and_then(words);
        }
        if about.language.is_none() {
            // (Windows's number of a language.)
            about.language = match u32_at(head, 92).unwrap_or(0) & 0xFF {
                4 => Some("zh"),
                5 => Some("cs"),
                7 => Some("de"),
                9 => Some("en"),
                10 => Some("es"),
                12 => Some("fr"),
                16 => Some("it"),
                17 => Some("ja"),
                19 => Some("nl"),
                21 => Some("pl"),
                22 => Some("pt"),
                25 => Some("ru"),
                34 => Some("uk"),
                _ => None,
            }
            .map(str::to_owned);
        }
        about
    }
}

fn decode(encoding: &str, data: &[u8]) -> String {
    if encoding == "utf-8" {
        String::from_utf8_lossy(data).into_owned()
    } else {
        decode_text(encoding, data).unwrap_or_else(|_| String::from_utf8_lossy(data).into_owned())
    }
}

// ----- the text -----

/// The book's page, out of its records.
fn text(records: &Records<'_>, head: &[u8]) -> Result<Vec<u8>> {
    let short = || damaged("the MOBI file is cut short");
    let compression = u16_at(head, 0).ok_or_else(short)?;
    let count = usize::from(u16_at(head, 8).ok_or_else(short)?);
    let len = usize_at(head, 4).ok_or_else(short)?.min(MAX_TEXT);
    let header = usize_at(head, 20).unwrap_or(0);
    let extra = if header >= 228 {
        u16_at(head, 242).unwrap_or(0)
    } else {
        0
    };
    let mut huff = match compression {
        1 | 2 => None,
        0x4448 => Some(Huff::read(records, head).ok_or_else(short)?),
        _ => return Err(damaged("the MOBI file is compressed in an unknown way")),
    };
    let mut out = Vec::new();
    for index in 1..=count {
        let Some(record) = records.get(index) else {
            break;
        };
        let record = without_trailers(record, extra);
        match (&mut huff, compression) {
            (Some(huff), _) => huff.unpack(record, 0, &mut out),
            (None, 2) => unpack_palmdoc(record, &mut out),
            (None, _) => out.extend_from_slice(record),
        }
        if out.len() > MAX_TEXT {
            break;
        }
    }
    if out.is_empty() {
        return Err(damaged("the MOBI file has no text"));
    }
    if len > 0 {
        out.truncate(len);
    }
    Ok(out)
}

/// A text record without what `flags` says follows the text in it: for each flag but the
/// lowest an entry with its size at its end, and for the lowest the rest of a character
/// that goes on in the next record.
fn without_trailers(record: &[u8], flags: u16) -> &[u8] {
    let mut end = record.len();
    for _ in 0..(flags >> 1).count_ones() {
        // The size, seven bits a byte, backwards from the end to a byte with its top bit
        // set.
        let (mut size, mut shift) = (0usize, 0);
        for &b in record[..end].iter().rev().take(4) {
            size |= usize::from(b & 0x7F) << shift;
            shift += 7;
            if b & 0x80 != 0 {
                break;
            }
        }
        end = end.saturating_sub(size);
    }
    if flags & 1 != 0
        && let Some(&last) = record[..end].last()
    {
        end = end.saturating_sub(usize::from(last & 3) + 1);
    }
    &record[..end]
}

fn unpack_palmdoc(record: &[u8], out: &mut Vec<u8>) {
    let start = out.len();
    let mut i = 0;
    while let Some(&b) = record.get(i) {
        i += 1;
        match b {
            1..=8 => {
                let end = (i + usize::from(b)).min(record.len());
                out.extend_from_slice(&record[i..end]);
                i = end;
            }
            0 | 9..=0x7F => out.push(b),
            0x80..=0xBF => {
                let Some(&low) = record.get(i) else { return };
                i += 1;
                let pair = (usize::from(b) << 8 | usize::from(low)) & 0x3FFF;
                let (back, len) = (pair >> 3, (pair & 7) + 3);
                if back == 0 || back > out.len() - start {
                    continue;
                }
                for _ in 0..len {
                    out.push(out[out.len() - back]);
                }
            }
            0xC0..=0xFF => out.extend([b' ', b ^ 0x80]),
        }
    }
}

/// Kindle's own compression: a Huffman code over a dictionary of phrases, themselves
/// compressed.
struct Huff {
    /// By a code's first byte: its length, whether that is certain, and the largest code.
    quick: Vec<(u32, bool, u32)>,
    /// The smallest and largest codes of each length.
    lowest: [u32; 33],
    highest: [u32; 33],
    phrases: Vec<Phrase>,
}

enum Phrase {
    Packed(Vec<u8>),
    Plain(Vec<u8>),
}

impl Huff {
    fn read(records: &Records<'_>, head: &[u8]) -> Option<Huff> {
        let first = usize_at(head, 112)?;
        let count = usize_at(head, 116)?;
        let huff = records.get(first).filter(|r| r.starts_with(b"HUFF"))?;
        // The largest code of a length, the bits after it all ones.
        let highest = |code: u32, len: u32| {
            let next = (u64::from(code) + 1) << (32 - len);
            u32::try_from(next.saturating_sub(1)).unwrap_or(u32::MAX)
        };
        let quick = usize_at(huff, 8)?;
        let quick = (0..256)
            .map(|i| {
                let v = u32_at(huff, quick.checked_add(4 * i)?)?;
                let len = v & 0x1F;
                (len > 0).then(|| (len, v & 0x80 != 0, highest(v >> 8, len)))
            })
            .collect::<Option<Vec<_>>>()?;
        let lengths = usize_at(huff, 12)?;
        let mut low = [0; 33];
        let mut high = [0; 33];
        for len in 1..=32usize {
            let at = lengths.checked_add(8 * (len - 1))?;
            let shift = 32 - len as u32;
            low[len] = u32_at(huff, at)?.checked_shl(shift).unwrap_or(0);
            high[len] = highest(u32_at(huff, at + 4)?, len as u32);
        }
        let mut phrases = Vec::new();
        for index in 1..count {
            let cdic = records
                .get(first.checked_add(index)?)
                .filter(|r| r.starts_with(b"CDIC"))?;
            let all = usize_at(cdic, 8)?;
            let bits = u32_at(cdic, 12)?;
            let here = 1usize.checked_shl(bits).unwrap_or(usize::MAX);
            for i in 0..here.min(all.saturating_sub(phrases.len())) {
                let at = 16 + usize::from(u16_at(cdic, 16 + 2 * i)?);
                let len = u16_at(cdic, at)?;
                let bytes = cdic
                    .get(at + 2..at + 2 + usize::from(len & 0x7FFF))?
                    .to_vec();
                phrases.push(if len & 0x8000 != 0 {
                    Phrase::Plain(bytes)
                } else {
                    Phrase::Packed(bytes)
                });
            }
        }
        Some(Huff {
            quick,
            lowest: low,
            highest: high,
            phrases,
        })
    }

    fn unpack(&mut self, data: &[u8], depth: usize, out: &mut Vec<u8>) {
        if depth > MAX_PHRASE_DEPTH {
            return;
        }
        let total = data.len() * 8;
        let mut at = 0;
        while at < total && out.len() <= MAX_TEXT {
            // The next 32 bits, zeros after the end.
            let mut window = 0u64;
            for i in 0..5 {
                window = window << 8 | u64::from(data.get(at / 8 + i).copied().unwrap_or(0));
            }
            let code = (window >> (8 - at % 8)) as u32;
            let (mut len, certain, mut top) = self.quick[(code >> 24) as usize];
            if !certain {
                while len < 32 && code < self.lowest[len as usize] {
                    len += 1;
                }
                top = self.highest[len as usize];
            }
            at += len as usize;
            if at > total {
                return;
            }
            let index = (top.wrapping_sub(code) >> (32 - len)) as usize;
            let packed = match self.phrases.get_mut(index) {
                Some(Phrase::Plain(text)) => {
                    out.extend_from_slice(text);
                    continue;
                }
                // (Empty while it is unpacked, so one made of itself ends.)
                Some(Phrase::Packed(packed)) => std::mem::take(packed),
                None => return,
            };
            let mut text = Vec::new();
            self.unpack(&packed, depth + 1, &mut text);
            out.extend_from_slice(&text);
            self.phrases[index] = Phrase::Plain(text);
        }
    }
}

// ----- the pages -----

/// The book's one long page cut where it says a new page begins.
struct Pages<'a> {
    raw: &'a [u8],
    ranges: Vec<std::ops::Range<usize>>,
    /// The places links and contents name, by the position they give, and where in the page
    /// that is, never inside a tag.
    places: BTreeMap<usize, usize>,
    /// Where the page's own list of contents is.
    list: Option<usize>,
}

/// Where `what` is in `raw` from `from` on, in either case.
fn find(raw: &[u8], what: &[u8], from: usize) -> Option<usize> {
    let first = what[0].to_ascii_lowercase();
    (from..raw.len().saturating_sub(what.len() - 1)).find(|&i| {
        raw[i].to_ascii_lowercase() == first && raw[i..i + what.len()].eq_ignore_ascii_case(what)
    })
}

fn end_of_tag(raw: &[u8], from: usize) -> usize {
    (raw[from..].iter().position(|&b| b == b'>')).map_or(raw.len(), |i| from + i + 1)
}

impl<'a> Pages<'a> {
    fn cut(raw: &'a [u8], wanted: impl Iterator<Item = usize>) -> Pages<'a> {
        const BREAK: &[u8] = b"<mbp:pagebreak";
        let start = find(raw, b"<body", 0).map_or(0, |i| end_of_tag(raw, i));
        let end = find(raw, b"</body", start).unwrap_or(raw.len());
        let mut ranges = Vec::new();
        let mut from = start;
        while let Some(at) = find(&raw[..end], BREAK, from) {
            ranges.push(from..at);
            from = end_of_tag(raw, at).min(end);
        }
        ranges.push(from..end);

        let mut positions: Vec<usize> = wanted.collect();
        let mut at = 0;
        while let Some(i) = find(raw, b"filepos=", at) {
            at = i + 8;
            positions.extend(number(&raw[at..]));
        }
        let places = positions
            .into_iter()
            .filter(|&p| p < end)
            .map(|p| {
                // Out of the tag it is in, if it is in one.
                let before = &raw[p.saturating_sub(4096)..p];
                let tag = before.iter().rposition(|&b| b == b'<' || b == b'>');
                let place = match tag {
                    Some(i) if before[i] == b'<' => p - before.len() + i,
                    _ => p,
                };
                (p, place.max(start))
            })
            .collect();
        // `<reference type="toc" … filepos=…>`, in the page's head.
        let mut list = None;
        let mut at = 0;
        while let Some(i) = find(&raw[..start], b"<reference", at) {
            at = end_of_tag(raw, i);
            let tag = &raw[i..at];
            if find(tag, b"\"toc\"", 0).is_some() {
                list = find(tag, b"filepos=", 0).and_then(|f| number(&tag[f + 8..]));
            }
        }
        Pages {
            raw,
            ranges,
            places,
            list,
        }
    }

    /// The page the place `position` names is on, and its id there.
    fn target(&self, position: usize) -> Option<Target> {
        let &place = self.places.get(&position)?;
        // (A place at a page break is on the page after it.)
        let index = self
            .ranges
            .partition_point(|r| r.end <= place)
            .min(self.ranges.len() - 1);
        Some((file_name(index), Some(format!("at{position}"))))
    }

    /// Page `index` as MuPDF is to have it. The numbers of its pictures go to `shown`.
    fn write(
        &self,
        index: usize,
        range: std::ops::Range<usize>,
        encoding: &str,
        em: f32,
        shown: &mut Vec<usize>,
    ) -> String {
        // The places on the page, with the ids they get.
        let from = if index == 0 {
            0
        } else {
            self.ranges[index - 1].end
        };
        let last = index + 1 == self.ranges.len();
        let mut here: Vec<(usize, usize)> = (self.places.iter())
            .filter(|&(_, &place)| place >= from && (place < range.end || last))
            .map(|(&position, &place)| (place.clamp(range.start, range.end), position))
            .collect();
        here.sort_unstable();
        let mut out = String::new();
        let mut at = range.start;
        for (place, position) in here {
            self.write_part(&self.raw[at..place], encoding, em, shown, &mut out);
            out.push_str(&format!("<a id=\"at{position}\"></a>"));
            at = place;
        }
        self.write_part(&self.raw[at..range.end], encoding, em, shown, &mut out);
        out
    }

    fn write_part(
        &self,
        raw: &[u8],
        encoding: &str,
        em: f32,
        shown: &mut Vec<usize>,
        out: &mut String,
    ) {
        if raw.is_empty() {
            return;
        }
        let text = decode(encoding, raw);
        for piece in html::pieces(&text) {
            let tag = match piece {
                Piece::Text(text) => {
                    out.push_str(text);
                    continue;
                }
                Piece::Tag(tag) => tag,
            };
            match tag.name.as_str() {
                "html" | "head" | "body" | "guide" | "reference" | "pagebreak" | "nu"
                | "section" => {}
                "font" if tag.closing => out.push_str("</span>"),
                "font" => out.push_str(&format!("<span style=\"{}\">", font_style(&tag, em))),
                "img" if !tag.closing => {
                    let number = tag.attr("recindex").and_then(|v| v.parse().ok());
                    if let Some(number) = number {
                        shown.push(number);
                        let size = (tag.attr("width"))
                            .and_then(length)
                            .map(|w| format!(" style=\"width:{}\"", scale_lengths(&w, em)))
                            .unwrap_or_default();
                        out.push_str(&format!("<img src=\"../{}\"{size}/>", picture_path(number)));
                    }
                }
                "a" if !tag.closing => match tag.attr("filepos").and_then(|p| p.parse().ok()) {
                    Some(position) => {
                        if let Some((file, Some(id))) = self.target(position) {
                            let file = file.trim_start_matches("text/");
                            out.push_str(&format!("<a href=\"{file}#{id}\">"));
                        } else {
                            out.push_str("<a>");
                        }
                    }
                    None => push_tag(out, &tag, em),
                },
                "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "blockquote"
                    if !tag.closing =>
                {
                    write_block(out, &tag, em);
                }
                _ => push_tag(out, &tag, em),
            }
        }
    }

    /// The contents a page of the book lists, for a file without a table of them: the
    /// links on the page the guide names.
    fn listed_contents(&self, encoding: &str) -> Vec<Entry> {
        let Some(at) = self.list else {
            return Vec::new();
        };
        let Some(range) = self.ranges.iter().find(|r| r.end > at) else {
            return Vec::new();
        };
        let text = decode(encoding, &self.raw[at.max(range.start)..range.end]);
        let mut out = Vec::new();
        let mut all = html::pieces(&text);
        while let Some(piece) = all.next() {
            let Piece::Tag(tag) = piece else { continue };
            let position = tag.attr("filepos").and_then(|p| p.parse().ok());
            if let (true, Some(position)) = (tag.opens("a"), position) {
                let title = super::xml::parse(all.skip_to_close("a")).text();
                if !title.is_empty() {
                    out.push(Entry {
                        title,
                        target: self.target(position),
                        children: Vec::new(),
                    });
                }
            }
        }
        out
    }
}

/// The number at the start of `text`, in quotes or not.
fn number(text: &[u8]) -> Option<usize> {
    let digits: String = (text.iter())
        .skip_while(|b| matches!(b, b'"' | b'\''))
        .take_while(|b| b.is_ascii_digit())
        .take(12)
        .map(|&b| b as char)
        .collect();
    digits.parse().ok()
}

/// A length as an attribute gives it, for a style: a bare number is pixels.
fn length(value: &str) -> Option<String> {
    let digits = value.trim_start_matches('-');
    let end = digits
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(digits.len());
    let unit = digits[end..].trim();
    if end == 0 || !unit.chars().all(|c| c.is_ascii_alphabetic() || c == '%') {
        return None;
    }
    let unit = if unit.is_empty() { "px" } else { unit };
    let sign = if value.starts_with('-') { "-" } else { "" };
    Some(format!("{sign}{}{unit}", &digits[..end]))
}

/// The style a `<font>` tag stands for.
fn font_style(tag: &Tag<'_>, em: f32) -> String {
    const SIZES: [&str; 7] = ["0.63", "0.82", "1", "1.13", "1.5", "2", "3"];
    let mut style = String::new();
    if let Some(size) = tag.attr("size") {
        let relative = size.starts_with(['+', '-']);
        if let Ok(size) = size.trim_start_matches('+').parse::<i32>() {
            // (A size without a sign is one of seven; one with a sign is from the third.)
            let index = if relative { size + 2 } else { size - 1 }.clamp(0, 6);
            style.push_str(&format!("font-size:{}em;", SIZES[index as usize]));
        } else if let Some(size) = length(size) {
            style.push_str(&format!("font-size:{};", scale_lengths(&size, em)));
        }
    }
    let color = (tag.attr("color")).filter(|c| {
        c.trim_start_matches('#')
            .chars()
            .all(|c| c.is_ascii_alphanumeric())
    });
    if let Some(color) = color {
        style.push_str(&format!("color:{color};"));
    }
    style
}

/// Writes a paragraph's tag, with the room above it, its indent and its alignment, which
/// MOBI gives as `height`, `width` and `align`, as a style.
fn write_block(out: &mut String, tag: &Tag<'_>, em: f32) {
    let mut style = String::new();
    for (attr, property) in [("height", "margin-top"), ("width", "text-indent")] {
        if let Some(value) = tag.attr(attr).and_then(length) {
            style.push_str(&format!("{property}:{};", scale_lengths(&value, em)));
        }
    }
    let align = tag.attr("align").map(str::to_ascii_lowercase);
    if let Some(align @ ("left" | "right" | "center" | "justify")) = align.as_deref() {
        style.push_str(&format!("text-align:{align};"));
        if align == "center" && !style.contains("text-indent") {
            style.push_str("text-indent:0;");
        }
    }
    if let Some(own) = tag.attr("style") {
        style.push_str(&scale_lengths(own, em).replace('"', "'"));
    }
    out.push_str(&format!("<{}", tag.name));
    if let Some(id) = tag.attr("id") {
        out.push_str(&format!(" id=\"{id}\""));
    }
    if !style.is_empty() {
        out.push_str(&format!(" style=\"{style}\""));
    }
    out.push_str(if tag.empty { "/>" } else { ">" });
}

// ----- the contents -----

/// An entry of the table of contents as the file keeps it.
#[derive(Debug, Default, Clone)]
struct Listed {
    title: String,
    position: usize,
    /// Which entry it is under.
    parent: Option<usize>,
}

/// The table of contents, from the index records it is kept in; empty if there is none or
/// it is damaged.
fn contents(records: &Records<'_>, head: &[u8], encoding: &str) -> Vec<Listed> {
    let header = usize_at(head, 20).unwrap_or(0);
    let first = match u32_at(head, 244) {
        Some(first) if header >= 232 && first != NONE => first as usize,
        _ => return Vec::new(),
    };
    read_index(records, first, encoding).unwrap_or_default()
}

/// How a tag of an index entry is kept: its number, how many values one has, and the bits
/// of the control byte that say how many there are. `None`: the next control byte.
type TagShape = Option<(u8, usize, u8)>;

fn read_index(records: &Records<'_>, first: usize, encoding: &str) -> Option<Vec<Listed>> {
    let index = records.get(first).filter(|r| r.starts_with(b"INDX"))?;
    let count = usize_at(index, 24)?;
    let label_records = usize_at(index, 52)?;
    let tagx = index.get(usize_at(index, 4)?..)?;
    if !tagx.starts_with(b"TAGX") {
        return None;
    }
    let control_bytes = usize_at(tagx, 8)?;
    let shapes: Vec<TagShape> = (tagx.get(12..usize_at(tagx, 4)?)?.as_chunks::<4>().0.iter())
        .map(|t| (t[3] != 1).then_some((t[0], usize::from(t[1]), t[2])))
        .collect();
    let label = |offset: usize| -> Option<String> {
        let record = offset >> 16;
        let labels = records.get(first + count + 1 + record)?;
        if record >= label_records {
            return None;
        }
        let mut at = offset & 0xFFFF;
        let len = forward(labels, &mut at)?;
        Some(decode(encoding, labels.get(at..at.checked_add(len)?)?))
    };
    let mut out = Vec::new();
    for record in (1..=count).map_while(|i| records.get(first + i)) {
        let ends = usize_at(record, 20)?;
        let entries = usize_at(record, 24)?;
        for i in 0..entries {
            let from = usize::from(u16_at(record, ends + 4 + 2 * i)?);
            let to = if i + 1 < entries {
                usize::from(u16_at(record, ends + 6 + 2 * i)?)
            } else {
                ends
            };
            let entry = record.get(from..to)?;
            let after_name = 1 + usize::from(*entry.first()?);
            let tags = read_tags(entry.get(after_name..)?, control_bytes, &shapes)?;
            let value = |tag: u8| tags.iter().find(|t| t.0 == tag).map(|t| t.1);
            out.push(Listed {
                title: value(3)
                    .and_then(label)
                    .map(|t| super::xml::collapse(&t))
                    .unwrap_or_default(),
                position: value(1)?,
                parent: value(21),
            });
        }
    }
    Some(out)
}

/// The first value of each tag of an index entry.
fn read_tags(entry: &[u8], control_bytes: usize, shapes: &[TagShape]) -> Option<Vec<(u8, usize)>> {
    let mut at = control_bytes;
    let mut control = 0;
    // Each tag there is, with how many values it has, or how many bytes they take.
    let mut there = Vec::new();
    for shape in shapes {
        let Some((tag, values, mask)) = *shape else {
            control += 1;
            continue;
        };
        let bits = entry.get(control)? & mask;
        if bits == 0 {
            continue;
        }
        there.push(if bits == mask && mask.count_ones() > 1 {
            (tag, 0, forward(entry, &mut at)?)
        } else {
            (tag, usize::from(bits >> mask.trailing_zeros()) * values, 0)
        });
    }
    let mut out = Vec::new();
    for (tag, values, bytes) in there {
        let end = at + bytes;
        let mut left = values;
        let mut first = None;
        while left > 0 || at < end {
            let value = forward(entry, &mut at)?;
            first.get_or_insert(value);
            left = left.saturating_sub(1);
        }
        out.push((tag, first?));
    }
    Some(out)
}

/// A number kept seven bits a byte, the last byte with its top bit set.
fn forward(data: &[u8], at: &mut usize) -> Option<usize> {
    let mut value = 0usize;
    for _ in 0..5 {
        let b = *data.get(*at)?;
        *at += 1;
        value = value << 7 | usize::from(b & 0x7F);
        if b & 0x80 != 0 {
            return Some(value);
        }
    }
    None
}

/// The entries under one another, as the file says they are.
fn tree(listed: &[Listed], pages: &Pages<'_>) -> Vec<Entry> {
    fn under(
        parent: Option<usize>,
        by_parent: &BTreeMap<Option<usize>, Vec<usize>>,
        listed: &[Listed],
        pages: &Pages<'_>,
    ) -> Vec<Entry> {
        let mut out = Vec::new();
        for &i in by_parent.get(&parent).into_iter().flatten() {
            let mut children = under(Some(i), by_parent, listed, pages);
            if listed[i].title.is_empty() {
                out.append(&mut children);
            } else {
                out.push(Entry {
                    title: listed[i].title.clone(),
                    target: pages.target(listed[i].position),
                    children,
                });
            }
        }
        out
    }
    let mut by_parent: BTreeMap<Option<usize>, Vec<usize>> = BTreeMap::new();
    for (i, entry) in listed.iter().enumerate() {
        // (An entry comes after the one it is under, or the file is damaged.)
        let parent = entry.parent.filter(|&p| p < i);
        by_parent.entry(parent).or_default().push(i);
    }
    under(None, &by_parent, listed, pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Error;

    /// A database of `records` as a MOBI file.
    fn database(records: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![0; 60];
        out.extend(b"BOOKMOBI");
        out.extend([0; 8]);
        out.extend((records.len() as u16).to_be_bytes());
        let mut at = 78 + 8 * records.len() + 2;
        for record in records {
            out.extend((at as u32).to_be_bytes());
            out.extend([0; 4]);
            at += record.len();
        }
        out.extend([0; 2]);
        out.extend(records.concat());
        out
    }

    struct Head {
        compression: u16,
        text: usize,
        version: u32,
        encryption: u16,
        pictures: u32,
        huff: (u32, u32),
        contents: u32,
        flags: u16,
    }

    const PLAIN: Head = Head {
        compression: 1,
        text: 0,
        version: 6,
        encryption: 0,
        pictures: NONE,
        huff: (0, 0),
        contents: NONE,
        flags: 0,
    };

    fn head(h: &Head) -> Vec<u8> {
        let mut out = vec![0; 16 + 232];
        let mut put = |at: usize, bytes: &[u8]| out[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &h.compression.to_be_bytes());
        put(4, &(h.text as u32).to_be_bytes());
        put(8, &1u16.to_be_bytes());
        put(12, &h.encryption.to_be_bytes());
        put(16, b"MOBI");
        put(20, &232u32.to_be_bytes());
        put(28, &65001u32.to_be_bytes());
        put(36, &h.version.to_be_bytes());
        put(108, &h.pictures.to_be_bytes());
        put(112, &h.huff.0.to_be_bytes());
        put(116, &h.huff.1.to_be_bytes());
        put(128, &0x40u32.to_be_bytes());
        put(242, &h.flags.to_be_bytes());
        put(244, &h.contents.to_be_bytes());
        // What is said about the book.
        let entries: [(u32, &[u8]); 4] = [
            (100, "Автор".as_bytes()),
            (201, &[0, 0, 0, 0]),
            (503, b"Title"),
            (524, b"ru"),
        ];
        out.extend(b"EXTH\0\0\0\0");
        out.extend((entries.len() as u32).to_be_bytes());
        for (kind, value) in entries {
            out.extend(kind.to_be_bytes());
            out.extend((value.len() as u32 + 8).to_be_bytes());
            out.extend(value);
        }
        out
    }

    fn style() -> Style {
        Style {
            em: 8.0,
            after: String::new(),
        }
    }

    fn body(book: &Book, index: usize) -> &str {
        let text = std::str::from_utf8(&book.files[index].1).unwrap();
        &text[text.find("<body>").unwrap() + 6..text.find("</body>").unwrap()]
    }

    #[test]
    fn a_book_is_cut_into_pages_with_its_links_and_what_it_says_of_itself() {
        let text = "<html><head><guide><reference title=\"C\" type=\"toc\" filepos=0000000149 /></guide></head><body>\
                    <p height=\"1em\" width=\"0pt\" align=\"center\">Один</p><mbp:pagebreak/>\
                    <a filepos=0000000085 >Back</a> <a filepos=0000000149>Here</a><mbp:pagebreak/><img recindex=\"00001\" width=\"16\"/></body></html>";
        // The positions the links name, as they come out above.
        let one = text.find("<p height").unwrap();
        let list = text.find("<a filepos").unwrap();
        let text = text
            .replace("0000000085", &format!("{one:010}"))
            .replace("0000000149", &format!("{list:010}"));
        let records = [
            head(&Head {
                text: text.len(),
                pictures: 2,
                ..PLAIN
            }),
            text.clone().into_bytes(),
            b"picture".to_vec(),
        ];
        let data = database(&records);
        assert_eq!(kind(&data), Some(SourceKind::Ebook));
        let book = read(&data, &style()).unwrap();
        assert_eq!(book.title.as_deref(), Some("Title"));
        assert_eq!(book.authors, ["Автор"]);
        assert_eq!(book.language.as_deref(), Some("ru"));
        assert_eq!(book.chapters.len(), 3);
        assert_eq!(
            body(&book, 0),
            format!(
                "<a id=\"at{one}\"></a><p style=\"margin-top:1em;text-indent:0.000pt;text-align:center;\">Один</p>"
            )
        );
        assert!(body(&book, 1).contains(&format!("<a href=\"00000.xhtml#at{one}\">Back</a>")));
        assert_eq!(
            body(&book, 2),
            "<img src=\"../pictures/1\" style=\"width:8.000pt\"/>"
        );
        assert_eq!(book.files[3].1, b"picture");
        // Without a table of contents, the page the guide names is it.
        let titles: Vec<&str> = book.contents.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Back", "Here"]);
        assert_eq!(
            book.contents[1].target,
            Some(("text/00001.xhtml".into(), Some(format!("at{list}"))))
        );
    }

    #[test]
    fn what_cannot_be_read_is_told_from_the_first_record() {
        let with = |h: Head| kind(&database(&[head(&h), Vec::new()]));
        assert_eq!(
            with(Head {
                encryption: 2,
                ..PLAIN
            }),
            Some(SourceKind::ProtectedEbook)
        );
        assert_eq!(
            with(Head {
                version: 8,
                ..PLAIN
            }),
            Some(SourceKind::UnreadableEbook("AZW3"))
        );
        assert_eq!(kind(b"hello"), None);
    }

    #[test]
    fn records_lose_what_follows_their_text() {
        // An entry of three bytes, its size last, and two bytes of a character.
        let record = [b"text".as_slice(), &[0xE2, 0x01], &[1, 2, 0x83]].concat();
        assert_eq!(without_trailers(&record, 0b11), b"text");
        assert_eq!(without_trailers(b"text", 0), b"text");
        assert_eq!(without_trailers(&[0xFF], 0b11), b"");
    }

    #[test]
    fn palmdoc_text_is_unpacked() {
        let mut out = Vec::new();
        // "abc", back 3 for 5, a space and "d", two bytes as they are.
        unpack_palmdoc(
            &[
                b'a',
                b'b',
                b'c',
                0x80,
                3 << 3 | 2,
                b'd' | 0x80,
                2,
                0xC3,
                0xA9,
            ],
            &mut out,
        );
        assert_eq!(out, "abcabcab dé".as_bytes());
        // One that goes back further than there is anything is passed over.
        let mut out = Vec::new();
        unpack_palmdoc(&[0xBF, 0xFF, b'a'], &mut out);
        assert_eq!(out, b"a");
    }

    #[test]
    fn huffman_text_is_unpacked() {
        // Two-bit codes: 11 is phrase 0, 10 phrase 1, 01 phrase 2, 00 phrase 3.
        let mut huff = b"HUFF\0\0\0\x18".to_vec();
        huff.extend(24u32.to_be_bytes());
        huff.extend((24u32 + 1024).to_be_bytes());
        huff.extend([0; 8]);
        for _ in 0..256 {
            huff.extend((3u32 << 8 | 0x80 | 2).to_be_bytes());
        }
        for _ in 0..32 {
            huff.extend([0; 4]);
            huff.extend(3u32.to_be_bytes());
        }
        let mut cdic = b"CDIC\0\0\0\x10".to_vec();
        cdic.extend(4u32.to_be_bytes());
        cdic.extend(2u32.to_be_bytes());
        // Phrase 2 is phrases 0 and 1 (codes 11, 10), and twice phrase 3, empty.
        let phrases: [(&[u8], bool); 4] = [
            (b"one ", true),
            (b"two ", true),
            (&[0b1110_0000], false),
            (b"", true),
        ];
        let mut at = 2 * phrases.len();
        let mut bodies = Vec::new();
        for (text, plain) in phrases {
            cdic.extend((at as u16).to_be_bytes());
            let len = text.len() as u16 | if plain { 0x8000 } else { 0 };
            bodies.extend(len.to_be_bytes());
            bodies.extend(text);
            at += 2 + text.len();
        }
        cdic.extend(bodies);
        // Phrases 2, 0, 2, 3.
        let records = [
            head(&Head {
                compression: 0x4448,
                text: 1000,
                huff: (2, 2),
                ..PLAIN
            }),
            vec![0b0111_0100],
            huff,
            cdic,
        ];
        let data = database(&records);
        let records = Records::new(&data);
        let text = text(&records, records.get(0).unwrap()).unwrap();
        assert_eq!(text, b"one two one one two ");
    }

    #[test]
    fn contents_are_read_from_the_index() {
        // The index: its shape in the first record, its entries in the second, the titles
        // in the third.
        let mut shape = b"INDX".to_vec();
        shape.resize(56, 0);
        shape[4..8].copy_from_slice(&56u32.to_be_bytes());
        shape[24..28].copy_from_slice(&1u32.to_be_bytes());
        shape[52..56].copy_from_slice(&1u32.to_be_bytes());
        shape.extend(b"TAGX");
        shape.extend(28u32.to_be_bytes());
        shape.extend(1u32.to_be_bytes());
        shape.extend([1, 1, 1, 0, 3, 1, 2, 0, 21, 1, 4, 0, 0, 0, 0, 1]);

        let mut entries = b"INDX".to_vec();
        entries.resize(56, 0);
        let mut starts = Vec::new();
        for entry in [
            // Position 0, title at 0; position 300 (2, 44), title at 4, under the first.
            &[1, b'0', 0b011, 0x80, 0x80][..],
            &[1, b'1', 0b111, 0x02, 0x80 | 44, 0x84, 0x80][..],
        ] {
            starts.push(entries.len() as u16);
            entries.extend(entry);
        }
        let ends = entries.len() as u32;
        entries[20..24].copy_from_slice(&ends.to_be_bytes());
        entries[24..28].copy_from_slice(&2u32.to_be_bytes());
        entries.extend(b"IDXT");
        for start in starts {
            entries.extend(start.to_be_bytes());
        }
        let titles = [&[0x83][..], b"One", &[0x86], "Два".as_bytes()].concat();

        let text = format!(
            "<body><p>one</p>{}<mbp:pagebreak/><p>two</p>",
            " ".repeat(268)
        );
        let two = text.find("<p>two").unwrap();
        assert!(two <= 300 && 300 < text.len(), "{two}");
        let records = [
            head(&Head {
                text: text.len(),
                contents: 2,
                ..PLAIN
            }),
            text.into_bytes(),
            shape,
            entries,
            titles,
        ];
        let book = read(&database(&records), &style()).unwrap();
        assert_eq!(book.contents.len(), 1);
        assert_eq!(book.contents[0].title, "One");
        assert_eq!(book.contents[0].children[0].title, "Два");
        assert_eq!(
            book.contents[0].children[0].target,
            Some(("text/00001.xhtml".into(), Some("at300".into())))
        );
    }

    #[test]
    fn damaged_files_are_refused_or_read_as_far_as_they_go() {
        let whole = database(&[
            head(&Head {
                text: 100,
                contents: 1,
                huff: (1, 1),
                ..PLAIN
            }),
            b"<p>text</p>".to_vec(),
        ]);
        for len in (0..whole.len()).step_by(7) {
            let cut = &whole[..len];
            let _ = kind(cut);
            let _ = read(cut, &style());
        }
        assert!(read(&whole, &style()).is_ok());
        assert!(matches!(
            read(&database(&[Vec::new()]), &style()),
            Err(Error::DamagedBook(_))
        ));
    }
}
