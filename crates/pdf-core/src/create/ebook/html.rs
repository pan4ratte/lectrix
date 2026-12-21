//! The pages of e-books corrected as text, tag by tag, before MuPDF lays them out: what it
//! would get wrong or can't do is written in a way it does right. The text itself, and
//! every tag not named here, stays as the book has it.

use super::xml::escape;

/// A piece of a page: text (comments and the like left out), or a tag.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece<'a> {
    Text(&'a str),
    Tag(Tag<'a>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tag<'a> {
    /// As written, from `<` to `>`.
    pub raw: &'a str,
    /// In lower case, without a namespace prefix.
    pub name: String,
    pub closing: bool,
    /// Closed at once (`<br/>`).
    pub empty: bool,
}

impl<'a> Tag<'a> {
    pub fn opens(&self, name: &str) -> bool {
        !self.closing && self.name == name
    }

    /// Its attributes: names in lower case without prefix, values as written.
    pub fn attrs(&self) -> Vec<(String, &'a str)> {
        let mut rest = self
            .raw
            .trim_start_matches('<')
            .trim_end_matches('>')
            .trim_end_matches('/');
        rest = rest
            .find(|c: char| c.is_ascii_whitespace())
            .map_or("", |i| &rest[i..]);
        let mut out = Vec::new();
        loop {
            rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
            if rest.is_empty() {
                return out;
            }
            let end = rest
                .find(|c: char| c.is_ascii_whitespace() || c == '=')
                .unwrap_or(rest.len());
            let name = local_name(&rest[..end]);
            // (A stray `=`.)
            let after = rest[end..].trim_start();
            if let Some(value) = after.strip_prefix('=') {
                let value = value.trim_start();
                let (value, next) = match value.chars().next() {
                    Some(q @ ('"' | '\'')) => match value[1..].find(q) {
                        Some(i) => (&value[1..1 + i], &value[i + 2..]),
                        None => (&value[1..], ""),
                    },
                    _ => {
                        let i = value
                            .find(|c: char| c.is_ascii_whitespace())
                            .unwrap_or(value.len());
                        value.split_at(i)
                    }
                };
                out.push((name, value));
                rest = next;
            } else {
                if !name.is_empty() {
                    out.push((name, ""));
                }
                rest = after;
            }
        }
    }

    /// The attribute `name` as written, trimmed, if it is there and not empty.
    pub fn attr(&self, name: &str) -> Option<&'a str> {
        self.attrs()
            .into_iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    }
}

fn local_name(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase()
}

/// `text` cut into text and tags. Comments, declarations and the document type are left
/// out.
pub fn pieces(text: &str) -> Pieces<'_> {
    Pieces { rest: text }
}

pub struct Pieces<'a> {
    rest: &'a str,
}

impl<'a> Pieces<'a> {
    /// Passes over everything up to the closing tag `name`, that tag too; returns what was
    /// before it.
    pub fn skip_to_close(&mut self, name: &str) -> &'a str {
        let all = self.rest;
        let mut from = 0;
        while let Some(i) = all[from..].find("</") {
            let at = from + i;
            let tag = &all[at..];
            let end = tag.find('>').map_or(tag.len(), |e| e + 1);
            if local_name(tag[2..end].trim_end_matches('>').trim()) == name {
                self.rest = &tag[end..];
                return &all[..at];
            }
            from = at + 2;
        }
        self.rest = "";
        all
    }
}

impl<'a> Iterator for Pieces<'a> {
    type Item = Piece<'a>;

    fn next(&mut self) -> Option<Piece<'a>> {
        loop {
            if self.rest.is_empty() {
                return None;
            }
            let Some(start) = tag_start(self.rest) else {
                return Some(Piece::Text(std::mem::take(&mut self.rest)));
            };
            if start > 0 {
                let (text, rest) = self.rest.split_at(start);
                self.rest = rest;
                return Some(Piece::Text(text));
            }
            let skip =
                |rest: &'a str, end: &str| rest.find(end).map_or("", |i| &rest[i + end.len()..]);
            if self.rest.starts_with("<!--") {
                self.rest = skip(self.rest, "-->");
            } else if let Some(inner) = self.rest.strip_prefix("<![CDATA[") {
                self.rest = skip(inner, "]]>");
            } else if self.rest.starts_with("<?") {
                self.rest = skip(self.rest, ">");
            } else if self.rest.starts_with("<!") {
                // (A document type may declare things in brackets.)
                let end = self.rest.find('>').unwrap_or(self.rest.len());
                self.rest = if self.rest[..end].contains('[') {
                    skip(skip(self.rest, "]"), ">")
                } else {
                    skip(self.rest, ">")
                };
            } else {
                let end = tag_end(self.rest);
                let (raw, rest) = self.rest.split_at(end);
                self.rest = rest;
                let inner = raw.trim_start_matches('<').trim_end_matches('>');
                let closing = inner.starts_with('/');
                let name = inner
                    .trim_start_matches('/')
                    .split(|c: char| c.is_ascii_whitespace() || c == '/')
                    .next()
                    .unwrap_or("");
                return Some(Piece::Tag(Tag {
                    raw,
                    name: local_name(name),
                    closing,
                    empty: inner.ends_with('/'),
                }));
            }
        }
    }
}

/// Where the next `<` that begins a tag, a comment or a declaration is.
fn tag_start(s: &str) -> Option<usize> {
    s.match_indices('<').map(|(i, _)| i).find(|&i| {
        s.as_bytes()
            .get(i + 1)
            .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, b'/' | b'!' | b'?'))
    })
}

/// Where the tag at the start of `s` ends: after the `>` outside quotes, or, if its quotes
/// don't match, after the first `>`.
fn tag_end(s: &str) -> usize {
    let mut quote = None;
    for (i, b) in s.bytes().enumerate() {
        match (quote, b) {
            (None, b'>') => return i + 1,
            (None, b'"' | b'\'') if s[..i].trim_end().ends_with('=') => quote = Some(b),
            (Some(q), b) if q == b => quote = None,
            (Some(_), b'<') => break,
            _ => {}
        }
    }
    s.find('>').map_or(s.len(), |i| i + 1)
}

/// `css` with its lengths in pixels, points and root ems made to follow the type size: 16
/// pixels, 12 points or one root em is the book's normal text, `em` points here. (MuPDF
/// takes a pixel for a point and a root em for 16 points, whatever the size.)
pub fn scale_lengths(css: &str, em: f32) -> String {
    let bytes = css.as_bytes();
    let mut out = String::with_capacity(css.len() + 64);
    let mut copied = 0;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        // Strings and addresses are not lengths.
        if b == b'"' || b == b'\'' {
            i = css[i + 1..]
                .find(b as char)
                .map_or(bytes.len(), |e| i + e + 2);
            continue;
        }
        if bytes[i..].len() > 4 && bytes[i..i + 4].eq_ignore_ascii_case(b"url(") {
            i = css[i..].find(')').map_or(bytes.len(), |e| i + e + 1);
            continue;
        }
        let word = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'#') || b >= 128;
        let starts =
            b.is_ascii_digit() || (b == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit));
        // (A digit inside a name, `h1` or `#a12px`, is none; one after a minus is.)
        let mut before = i;
        if before > 0 && bytes[before - 1] == b'-' {
            before -= 1;
        }
        if !starts || (before > 0 && (word(bytes[before - 1]) || bytes[before - 1] == b'.')) {
            i += 1;
            continue;
        }
        let end = bytes[i..]
            .iter()
            .position(|c| !c.is_ascii_digit() && *c != b'.')
            .map_or(bytes.len(), |e| i + e);
        let unit_end = bytes[end..]
            .iter()
            .position(|c| !c.is_ascii_alphabetic() && *c != b'%')
            .map_or(bytes.len(), |e| end + e);
        let per_em = match css[end..unit_end].to_ascii_lowercase().as_str() {
            "px" => 16.0,
            "pt" => 12.0,
            "rem" => 1.0,
            _ => 0.0,
        };
        if per_em > 0.0
            && let Ok(value) = css[i..end].parse::<f32>()
        {
            out.push_str(&css[copied..i]);
            out.push_str(&format!("{:.3}pt", value * em / per_em));
            copied = unit_end;
        }
        i = unit_end.max(i + 1);
    }
    out.push_str(&css[copied..]);
    out
}

/// What a book's page is prepared with.
pub struct Settings<'a> {
    /// The type size, in points.
    pub em: f32,
    /// The book's language, for the pages that name none.
    pub language: Option<&'a str>,
    /// Style that comes before the book's own.
    pub before: &'a str,
    /// Style that comes after it.
    pub after: &'a str,
}

/// A page of a book as MuPDF is to have it: UTF-8 that says nothing else, in a language
/// (hyphenation goes by it), with Lectrix's style around the book's own, lengths that
/// follow the type size, and pictures in an SVG wrapper (most covers) as plain pictures.
pub fn prepare(page: &str, settings: &Settings<'_>) -> String {
    let mut out = String::with_capacity(page.len() + 512);
    let before = format!("<style type=\"text/css\">{}</style>", settings.before);
    let after = format!("<style type=\"text/css\">{}</style>", settings.after);
    let mut styled = false;
    let mut all = pieces(page);
    while let Some(piece) = all.next() {
        let tag = match piece {
            Piece::Text(text) => {
                out.push_str(text);
                continue;
            }
            Piece::Tag(tag) => tag,
        };
        match tag.name.as_str() {
            "html" if !tag.closing => {
                let named = tag.attr("lang").is_some();
                match settings.language.filter(|_| !named) {
                    Some(language) => {
                        out.push_str(&insert_attr(tag.raw, "lang", language));
                    }
                    None => out.push_str(tag.raw),
                }
            }
            "head" if tag.opens("head") && tag.empty => {
                out.push_str("<head>");
                out.push_str(&before);
                out.push_str(&after);
                out.push_str("</head>");
                styled = true;
            }
            "head" if tag.opens("head") => {
                out.push_str(tag.raw);
                out.push_str(&before);
            }
            "head" => {
                if !styled {
                    out.push_str(&after);
                    styled = true;
                }
                out.push_str(tag.raw);
            }
            "body" if tag.opens("body") => {
                if !styled {
                    out.push_str(&format!("<head>{before}{after}</head>"));
                    styled = true;
                }
                push_tag(&mut out, &tag, settings.em);
            }
            "meta" => {
                let names_encoding = tag.raw.to_ascii_lowercase().contains("charset");
                if names_encoding {
                    // (Dropped, but the page may close it.)
                    out.push_str(if tag.closing || tag.empty {
                        ""
                    } else {
                        "<meta name=\"x\">"
                    });
                } else {
                    out.push_str(tag.raw);
                }
            }
            "style" if tag.opens("style") && !tag.empty => {
                let css = all.skip_to_close("style");
                out.push_str("<style type=\"text/css\">");
                out.push_str(&scale_lengths(strip_wrappers(css), settings.em));
                out.push_str("</style>");
            }
            "script" if tag.opens("script") && !tag.empty => {
                all.skip_to_close("script");
            }
            "svg" if tag.opens("svg") && !tag.empty => {
                let inner = all.skip_to_close("svg");
                if let Some(address) = svg_picture(inner) {
                    out.push_str(&format!("<img src=\"{address}\"/>"));
                }
            }
            _ => push_tag(&mut out, &tag, settings.em),
        }
    }
    out
}

/// A `<style>`'s text without the comment or CDATA marks around it.
fn strip_wrappers(css: &str) -> &str {
    let mut css = css.trim();
    for (open, close) in [
        ("/*<![CDATA[*/", "/*]]>*/"),
        ("<![CDATA[", "]]>"),
        ("<!--", "-->"),
    ] {
        css = css.strip_prefix(open).unwrap_or(css).trim();
        css = css.strip_suffix(close).unwrap_or(css).trim();
    }
    css
}

/// Writes a tag as it is, the lengths in its style following the type size.
pub fn push_tag(out: &mut String, tag: &Tag<'_>, em: f32) {
    let style = tag
        .attr("style")
        .filter(|s| s.bytes().any(|b| b.is_ascii_digit()));
    match style {
        Some(style) => out.push_str(&tag.raw.replacen(style, &scale_lengths(style, em), 1)),
        None => out.push_str(tag.raw),
    }
}

/// The tag `raw` with one more attribute.
fn insert_attr(raw: &str, name: &str, value: &str) -> String {
    let at = raw
        .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
        .unwrap_or(raw.len());
    format!("{} {name}=\"{}\"{}", &raw[..at], escape(value), &raw[at..])
}

/// The address of the picture an SVG drawing is, if a picture is all there is in it.
fn svg_picture(svg: &str) -> Option<&str> {
    let mut found = None;
    for piece in pieces(svg) {
        let Piece::Tag(tag) = piece else { continue };
        if tag.closing {
            continue;
        }
        match tag.name.as_str() {
            "image" => {
                if found.is_some() {
                    return None;
                }
                found = Some(tag.attr("href")?);
            }
            "g" | "a" | "defs" | "title" | "desc" | "metadata" => {}
            _ => return None,
        }
    }
    found
}

/// The pictures a page shows, as it writes their addresses, and how many characters of
/// text there are in its body.
pub fn pictures_and_text(page: &str) -> (Vec<String>, usize) {
    let mut pictures = Vec::new();
    let mut text = 0;
    let mut all = pieces(page);
    while let Some(piece) = all.next() {
        match piece {
            Piece::Text(t) => text += t.chars().filter(|c| c.is_alphanumeric()).count(),
            Piece::Tag(tag) if !tag.closing => match tag.name.as_str() {
                "head" | "style" | "script" | "title" if !tag.empty => {
                    all.skip_to_close(&tag.name);
                }
                "img" => pictures.extend(tag.attr("src").map(str::to_owned)),
                "image" => pictures.extend(tag.attr("href").map(str::to_owned)),
                _ => {}
            },
            Piece::Tag(_) => {}
        }
    }
    (pictures, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: Settings<'_> = Settings {
        em: 8.0,
        language: Some("ru"),
        before: "a{}",
        after: "b{}",
    };

    #[test]
    fn a_page_is_cut_into_text_and_tags() {
        let found: Vec<Piece<'_>> =
            pieces("<!DOCTYPE a [<!ENTITY b 'c'>]>1 < 2<!-- <p> --><P a='>' b=c d>x</P>").collect();
        assert_eq!(found[0], Piece::Text("1 < 2"));
        let Piece::Tag(tag) = &found[1] else { panic!() };
        assert!(tag.opens("p"));
        assert_eq!(tag.attr("a"), Some(">"));
        assert_eq!(tag.attr("b"), Some("c"));
        assert_eq!(tag.attrs().len(), 3);
        assert_eq!(found.len(), 4);
        // A quote that never closes ends the tag at the first `>`.
        assert_eq!(pieces("<p a=\"x>text<b>more").count(), 4);
    }

    #[test]
    fn lengths_follow_the_type_size() {
        assert_eq!(
            scale_lengths("p{font-size:16px;margin:-6pt 1.5em .5rem 0;width:50%}", 8.0),
            "p{font-size:8.000pt;margin:-4.000pt 1.5em 4.000pt 0;width:50%}"
        );
        let kept = "h1.a12px,#b16pt{background:url(16px.png);content:'12pt';margin:1cm}";
        assert_eq!(scale_lengths(kept, 8.0), kept);
        assert_eq!(scale_lengths("é 2px é", 8.0), "é 1.000pt é");
        assert_eq!(scale_lengths("a{content:\"", 8.0), "a{content:\"");
    }

    #[test]
    fn a_page_gets_its_language_and_style() {
        let page = "<?xml version=\"1.0\" encoding=\"koi8-r\"?><html xmlns=\"x\"><head><meta charset=\"koi8-r\"/>\
                    <style>p{margin:16px}</style></head><body style=\"margin:2rem\"><p>т</p></body></html>";
        assert_eq!(
            prepare(page, &SETTINGS),
            "<html lang=\"ru\" xmlns=\"x\"><head><style type=\"text/css\">a{}</style>\
             <style type=\"text/css\">p{margin:8.000pt}</style><style type=\"text/css\">b{}</style></head>\
             <body style=\"margin:16.000pt\"><p>т</p></body></html>"
        );
        // Its own language stays, and a page without a head gets one.
        let bare = prepare("<html xml:lang='de'><body>x</body></html>", &SETTINGS);
        assert!(bare.starts_with("<html xml:lang='de'><head><style"));
        assert!(bare.contains("b{}</style></head><body>x"));
    }

    #[test]
    fn a_picture_in_an_svg_wrapper_becomes_a_plain_one() {
        let page = "<html><head/><body><svg viewBox='0 0 1 1'><image xlink:href=\"../a.jpg\"/></svg>\
                    <svg><path d='M0 0'/></svg></body></html>";
        let out = prepare(page, &SETTINGS);
        assert!(
            out.contains("<body><img src=\"../a.jpg\"/></body>"),
            "{out}"
        );
        assert_eq!(pictures_and_text(page), (vec!["../a.jpg".to_owned()], 0));
        assert_eq!(pictures_and_text("<title>T</title><p>a b</p>").1, 2);
    }
}
