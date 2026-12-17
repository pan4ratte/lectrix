//! A text item's text read back from what it draws. Acrobat keeps no copy of the text,
//! only its hash (`/Text`), so the text is read from the item's content stream: its strings
//! decoded in their fonts (simple fonts as MuPDF reads them, Type0 fonts through their
//! `ToUnicode` maps), a new line at each move down. The caller checks the result against
//! the hash.

use std::collections::HashMap;

use mupdf::pdf::{PdfDocument, PdfObject};

use crate::error::Result;
use crate::ffi::forms::simple_font_map;
use crate::forms::name_of;

/// The text an item's content draws, lines joined by `\n`, and the font size of its first
/// line, in the item's own units. `None` if it draws no text or text that can't be read.
pub(crate) fn read(doc: &PdfDocument, item: &PdfObject) -> Result<Option<(String, f64)>> {
    let content = item.read_stream()?;
    let fonts = item
        .get_dict("Resources")?
        .and_then(|r| r.get_dict("Font").ok().flatten());
    let mut decoders: HashMap<Vec<u8>, Option<Decoder>> = HashMap::new();
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut started = false;
    let mut font: Option<Vec<u8>> = None;
    let mut size: Option<f64> = None;
    let mut first_size: Option<f64> = None;
    // The baseline of the line being read, in text space, as far as the moves tell it.
    let mut y = 0.0f64;
    let mut operands: Vec<Token> = Vec::new();
    for token in Lexer::new(&content) {
        let Token::Operator(op) = token else {
            operands.push(token);
            continue;
        };
        let nums: Vec<f64> = operands
            .iter()
            .filter_map(|t| match t {
                Token::Number(n) => Some(*n),
                _ => None,
            })
            .collect();
        let new_line = |line: &mut String, lines: &mut Vec<String>, started: &mut bool| {
            if *started {
                lines.push(std::mem::take(line));
            }
            *started = true;
        };
        match op.as_slice() {
            b"Tf" => {
                if let Some(Token::Name(n)) = operands.first() {
                    font = Some(n.clone());
                }
                size = nums.last().copied();
            }
            b"Td" | b"TD" => {
                if let Some(dy) = nums.get(1)
                    && dy.abs() > 1e-6
                {
                    y += dy;
                    new_line(&mut line, &mut lines, &mut started);
                }
            }
            b"T*" | b"'" | b"\"" => new_line(&mut line, &mut lines, &mut started),
            b"Tm" => {
                if let Some(f) = nums.get(5)
                    && (f - y).abs() > 1e-6
                {
                    y = *f;
                    new_line(&mut line, &mut lines, &mut started);
                }
            }
            _ => {}
        }
        if matches!(op.as_slice(), b"Tj" | b"TJ" | b"'" | b"\"") {
            let Some(name) = &font else {
                return Ok(None);
            };
            let decoder = match decoders.get(name) {
                Some(d) => d.clone(),
                None => {
                    let d = match &fonts {
                        Some(fonts) => {
                            match fonts.get_dict(String::from_utf8_lossy(name).as_ref())? {
                                Some(f) => Decoder::of(doc, &f)?,
                                None => None,
                            }
                        }
                        None => None,
                    };
                    decoders.insert(name.clone(), d.clone());
                    d
                }
            };
            let Some(decoder) = decoder else {
                return Ok(None);
            };
            for t in &operands {
                let strings: Vec<&Vec<u8>> = match t {
                    Token::String(s) => vec![s],
                    Token::Array(items) => items
                        .iter()
                        .filter_map(|i| match i {
                            Token::String(s) => Some(s),
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                for s in strings {
                    let Some(text) = decoder.decode(s) else {
                        return Ok(None);
                    };
                    line.push_str(&text);
                }
            }
            started = true;
            if first_size.is_none() {
                first_size = size;
            }
        }
        operands.clear();
    }
    if !started {
        return Ok(None);
    }
    lines.push(line);
    match first_size {
        Some(size) if size > 0.0 => Ok(Some((lines.join("\n"), size))),
        _ => Ok(None),
    }
}

/// The font a text item's text is written in, as the font list names it
/// ([`crate::fonts::fallback::text_families`]): "Helvetica", "Times" or "Courier" for the
/// standard fonts, else the family of the installed font with its PostScript name, else
/// that name. The font its first line starts in; `None` if it sets none.
pub(crate) fn font_of(item: &PdfObject) -> Result<Option<String>> {
    let content = item.read_stream()?;
    let mut operands: Vec<Token> = Vec::new();
    let mut first: Option<Vec<u8>> = None;
    for token in Lexer::new(&content) {
        let Token::Operator(op) = token else {
            operands.push(token);
            continue;
        };
        if op == b"Tf"
            && let Some(Token::Name(n)) = operands.first()
        {
            first = Some(n.clone());
            break;
        }
        operands.clear();
    }
    let Some(name) = first else {
        return Ok(None);
    };
    let Some(font) = item
        .get_dict("Resources")?
        .and_then(|r| r.get_dict("Font").ok().flatten())
        .and_then(|f| {
            f.get_dict(String::from_utf8_lossy(&name).as_ref())
                .ok()
                .flatten()
        })
    else {
        return Ok(None);
    };
    let Some(base) = name_of(&font, "BaseFont")? else {
        return Ok(None);
    };
    Ok(Some(family_of(&String::from_utf8_lossy(&base))))
}

/// The family a font of a PDF names (its `/BaseFont`) belongs to, as [`font_of`] says it.
pub(crate) fn family_of(base: &str) -> String {
    use crate::fonts::{base14_name, installed_fonts, strip_subset_prefix};
    if let Some(standard) = base14_name(base) {
        return if standard.starts_with("Times") {
            "Times".into()
        } else if standard.starts_with("Courier") {
            "Courier".into()
        } else {
            "Helvetica".into()
        };
    }
    let bare = strip_subset_prefix(base);
    if let Some(family) = crate::fonts::fallback::text_family_of(bare) {
        return family.to_owned();
    }
    match installed_fonts().by_postscript(bare) {
        Some(face) if !face.family_name().is_empty() => face.family_name().to_owned(),
        _ => bare.to_owned(),
    }
}

/// The text of a font's codes.
#[derive(Clone)]
enum Decoder {
    /// One byte a code.
    Simple(Vec<Option<char>>),
    /// Two bytes a code (`Identity-H`), mapped by the font's `ToUnicode`.
    Cid(HashMap<u16, String>),
}

impl Decoder {
    fn of(doc: &PdfDocument, font: &PdfObject) -> Result<Option<Decoder>> {
        if name_of(font, "Subtype")?.as_deref() == Some(b"Type0") {
            let Some(cmap) = font.get_dict("ToUnicode")? else {
                return Ok(None);
            };
            if !cmap.is_stream()? {
                return Ok(None);
            }
            return Ok(Some(Decoder::Cid(to_unicode(&cmap.read_stream()?))));
        }
        Ok(simple_font_map(doc, font)?.map(|m| Decoder::Simple(m.chars)))
    }

    fn decode(&self, bytes: &[u8]) -> Option<String> {
        match self {
            Decoder::Simple(chars) => bytes
                .iter()
                .map(|b| chars.get(usize::from(*b)).copied().flatten())
                .collect(),
            Decoder::Cid(map) => bytes
                .chunks(2)
                .map(|c| {
                    let code = u16::from_be_bytes([c[0], *c.get(1)?]);
                    map.get(&code).cloned()
                })
                .collect(),
        }
    }
}

/// A `ToUnicode` CMap's two-byte codes and their text (`bfchar` and `bfrange`).
fn to_unicode(cmap: &[u8]) -> HashMap<u16, String> {
    let mut map = HashMap::new();
    let tokens: Vec<Token> = Lexer::new(cmap).collect();
    let mut i = 0;
    let code = |t: &Token| match t {
        Token::String(s) if s.len() == 2 => Some(u16::from_be_bytes([s[0], s[1]])),
        Token::String(s) if s.len() == 1 => Some(u16::from(s[0])),
        _ => None,
    };
    let text = |s: &[u8]| -> Option<String> {
        let units: Vec<u16> = s
            .chunks(2)
            .map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)]))
            .collect();
        String::from_utf16(&units).ok()
    };
    while i < tokens.len() {
        match &tokens[i] {
            Token::Operator(op) if op == b"beginbfchar" => {
                i += 1;
                while i + 1 < tokens.len() && tokens[i] != Token::Operator(b"endbfchar".to_vec()) {
                    if let (Some(c), Token::String(dst)) = (code(&tokens[i]), &tokens[i + 1])
                        && let Some(t) = text(dst)
                    {
                        map.insert(c, t);
                    }
                    i += 2;
                }
            }
            Token::Operator(op) if op == b"beginbfrange" => {
                i += 1;
                while i + 2 < tokens.len() && tokens[i] != Token::Operator(b"endbfrange".to_vec()) {
                    if let (Some(lo), Some(hi)) = (code(&tokens[i]), code(&tokens[i + 1])) {
                        match &tokens[i + 2] {
                            Token::String(dst) => {
                                let units: Vec<u16> = dst
                                    .chunks(2)
                                    .map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)]))
                                    .collect();
                                for (n, c) in (lo..=hi).enumerate() {
                                    let mut u = units.clone();
                                    if let Some(last) = u.last_mut() {
                                        *last = last.wrapping_add(n as u16);
                                    }
                                    if let Ok(t) = String::from_utf16(&u) {
                                        map.insert(c, t);
                                    }
                                }
                            }
                            Token::Array(items) => {
                                for (c, item) in (lo..=hi).zip(items) {
                                    if let Token::String(dst) = item
                                        && let Some(t) = text(dst)
                                    {
                                        map.insert(c, t);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    i += 3;
                }
            }
            _ => {}
        }
        i += 1;
    }
    map
}

/// A token of a content stream (or CMap).
#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Name(Vec<u8>),
    /// A literal or hexadecimal string, decoded to its bytes.
    String(Vec<u8>),
    Array(Vec<Token>),
    /// An operator, or a keyword (`true`, `null`).
    Operator(Vec<u8>),
    /// A dictionary (marked content properties), skipped.
    Dict,
}

struct Lexer<'a> {
    data: &'a [u8],
    at: usize,
}

fn is_white(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0C | 0)
}

fn is_delimiter(b: u8) -> bool {
    matches!(
        b,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

impl<'a> Lexer<'a> {
    fn new(data: &'a [u8]) -> Self {
        Lexer { data, at: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        while let Some(b) = self.peek() {
            if is_white(b) {
                self.at += 1;
            } else if b == b'%' {
                while let Some(b) = self.peek() {
                    if b == b'\n' || b == b'\r' {
                        break;
                    }
                    self.at += 1;
                }
            } else {
                break;
            }
        }
    }

    fn regular(&mut self) -> Vec<u8> {
        let start = self.at;
        while let Some(b) = self.peek() {
            if is_white(b) || is_delimiter(b) {
                break;
            }
            self.at += 1;
        }
        self.data[start..self.at].to_vec()
    }

    fn literal(&mut self) -> Vec<u8> {
        // After the opening bracket.
        let mut out = Vec::new();
        let mut depth = 1;
        while let Some(b) = self.peek() {
            self.at += 1;
            match b {
                b'(' => {
                    depth += 1;
                    out.push(b);
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push(b);
                }
                b'\\' => {
                    let Some(e) = self.peek() else { break };
                    self.at += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'\r' => {
                            if self.peek() == Some(b'\n') {
                                self.at += 1;
                            }
                        }
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut v = u32::from(e - b'0');
                            for _ in 0..2 {
                                match self.peek() {
                                    Some(d @ b'0'..=b'7') => {
                                        v = v * 8 + u32::from(d - b'0');
                                        self.at += 1;
                                    }
                                    _ => break,
                                }
                            }
                            out.push((v & 0xFF) as u8);
                        }
                        other => out.push(other),
                    }
                }
                _ => out.push(b),
            }
        }
        out
    }

    fn hex(&mut self) -> Vec<u8> {
        // After the opening angle bracket.
        let mut digits = Vec::new();
        while let Some(b) = self.peek() {
            self.at += 1;
            if b == b'>' {
                break;
            }
            if let Some(d) = (b as char).to_digit(16) {
                digits.push(d as u8);
            }
        }
        if digits.len() % 2 == 1 {
            digits.push(0);
        }
        digits.chunks(2).map(|p| p[0] * 16 + p[1]).collect()
    }

    fn skip_dict(&mut self) {
        // After `<<`.
        let mut depth = 1;
        while depth > 0 {
            self.skip_space();
            match self.peek() {
                None => return,
                Some(b'<') if self.data.get(self.at + 1) == Some(&b'<') => {
                    self.at += 2;
                    depth += 1;
                }
                Some(b'>') if self.data.get(self.at + 1) == Some(&b'>') => {
                    self.at += 2;
                    depth -= 1;
                }
                Some(b'(') => {
                    self.at += 1;
                    self.literal();
                }
                Some(b'<') => {
                    self.at += 1;
                    self.hex();
                }
                Some(b) if is_delimiter(b) => self.at += 1,
                Some(_) => {
                    self.regular();
                }
            }
        }
    }

    fn token(&mut self) -> Option<Token> {
        self.skip_space();
        let b = self.peek()?;
        match b {
            b'/' => {
                self.at += 1;
                Some(Token::Name(self.regular()))
            }
            b'(' => {
                self.at += 1;
                Some(Token::String(self.literal()))
            }
            b'<' if self.data.get(self.at + 1) == Some(&b'<') => {
                self.at += 2;
                self.skip_dict();
                Some(Token::Dict)
            }
            b'<' => {
                self.at += 1;
                Some(Token::String(self.hex()))
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_space();
                    match self.peek() {
                        None => break,
                        Some(b']') => {
                            self.at += 1;
                            break;
                        }
                        Some(_) => match self.token() {
                            Some(t) => items.push(t),
                            None => break,
                        },
                    }
                }
                Some(Token::Array(items))
            }
            b']' | b')' | b'>' | b'{' | b'}' => {
                self.at += 1;
                Some(Token::Operator(vec![b]))
            }
            _ => {
                let word = self.regular();
                if word.is_empty() {
                    self.at += 1;
                    return Some(Token::Operator(vec![b]));
                }
                match std::str::from_utf8(&word)
                    .ok()
                    .and_then(|s| s.parse::<f64>().ok())
                {
                    Some(n) if word[0] != b'i' && word[0] != b'n' && word[0] != b'N' => {
                        Some(Token::Number(n))
                    }
                    _ => Some(Token::Operator(word)),
                }
            }
        }
    }
}

impl Iterator for Lexer<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        self.token()
    }
}

/// Acrobat's hash of a Fill & Sign text (`/Text`): Java's `String.hashCode` of it, its
/// lines joined by `\n`, as UTF-16 code units.
pub(crate) fn hash(text: &str) -> i32 {
    let mut h: i32 = 0;
    for unit in text.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(i32::from(unit));
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_as_acrobat_does() {
        // Read from a file Acrobat DC wrote (2026-12-13).
        assert_eq!(hash("Mark"), 2_390_765);
        assert_eq!(hash("13.12.2026"), 1_848_256_739);
        assert_eq!(
            hash("Typed signatyre (no such specific option)"),
            -1_107_506_962
        );
        assert_eq!(
            hash(
                "Some multiline long long  long long long long long long long long\nlong long long long comment"
            ),
            304_446_708
        );
    }

    #[test]
    fn lexes_strings_numbers_and_operators() {
        let tokens: Vec<Token> =
            Lexer::new(b"/TT0 12 Tf (a\\(b\\)\\101)Tj <00410042> [(x) -20 (y)] TJ").collect();
        assert_eq!(
            tokens,
            vec![
                Token::Name(b"TT0".to_vec()),
                Token::Number(12.0),
                Token::Operator(b"Tf".to_vec()),
                Token::String(b"a(b)A".to_vec()),
                Token::Operator(b"Tj".to_vec()),
                Token::String(vec![0, 0x41, 0, 0x42]),
                Token::Array(vec![
                    Token::String(b"x".to_vec()),
                    Token::Number(-20.0),
                    Token::String(b"y".to_vec())
                ]),
                Token::Operator(b"TJ".to_vec()),
            ]
        );
    }

    #[test]
    fn reads_to_unicode_maps() {
        let map = to_unicode(
            b"2 beginbfchar\n<0001> <0041>\n<0002> <0416>\nendbfchar\n1 beginbfrange\n<0005> <0007> <0061>\nendbfrange",
        );
        assert_eq!(map.get(&1).map(String::as_str), Some("A"));
        assert_eq!(map.get(&2).map(String::as_str), Some("Ж"));
        assert_eq!(map.get(&7).map(String::as_str), Some("c"));
    }
}
