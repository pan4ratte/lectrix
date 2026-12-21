//! The XML inside e-books (an EPUB's package and contents, a FictionBook), read leniently
//! into a small tree: books are full of small mistakes, and whatever can be read is.

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;

use crate::ffi::ebook::decode_text;

/// How deep elements are kept nested; the ones inside are taken as their siblings.
const MAX_DEPTH: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Element(Element),
    Text(String),
}

/// An element, its names without their namespace prefixes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Element {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    /// The attribute `name`, trimmed, if it is there and not empty.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    }

    pub fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    /// The elements directly in it.
    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|c| match c {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    /// The first element `name` directly in it.
    pub fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.is(name))
    }

    /// The first element `name` anywhere in it, in reading order.
    pub fn find(&self, name: &str) -> Option<&Element> {
        self.elements()
            .find_map(|e| if e.is(name) { Some(e) } else { e.find(name) })
    }

    /// Every element `name` anywhere in it, in reading order.
    pub fn find_all<'a>(&'a self, name: &str, out: &mut Vec<&'a Element>) {
        for e in self.elements() {
            if e.is(name) {
                out.push(e);
            }
            e.find_all(name, out);
        }
    }

    /// All the text in it, each run of white space one space, trimmed.
    pub fn text(&self) -> String {
        let mut raw = String::new();
        self.collect_text(&mut raw);
        collapse(&raw)
    }

    fn collect_text(&self, out: &mut String) {
        for c in &self.children {
            match c {
                Node::Text(t) => out.push_str(t),
                Node::Element(e) => {
                    // (Paragraphs and line breaks part words.)
                    let apart = matches!(e.name.as_str(), "p" | "br" | "div" | "v" | "empty-line");
                    if apart {
                        out.push(' ');
                    }
                    e.collect_text(out);
                    if apart {
                        out.push(' ');
                    }
                }
            }
        }
    }
}

/// `text` with each run of white space one space, trimmed. (A no-break space stays.)
pub fn collapse(text: &str) -> String {
    text.split([' ', '\t', '\n', '\r', '\u{c}'])
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The tree of `text`: an element without a name around everything at its top. What
/// follows a mistake that can't be passed over is left out.
pub fn parse(text: &str) -> Element {
    let mut reader = Reader::from_str(text);
    let config = reader.config_mut();
    config.allow_dangling_amp = true;
    config.allow_unmatched_ends = true;
    config.check_end_names = false;
    let mut open = vec![Element::default()];
    while let Ok(event) = reader.read_event() {
        match event {
            Event::Start(e) => {
                let e = element(&e);
                if open.len() < MAX_DEPTH {
                    open.push(e);
                } else {
                    // (Its end tag closes the element it is in; the text still comes in
                    // order.)
                    add(&mut open, Node::Element(e));
                }
            }
            Event::Empty(e) => {
                let e = element(&e);
                add(&mut open, Node::Element(e));
            }
            Event::End(e) => {
                // Closes the last open element of that name, and those left open in it; a
                // tag that closes nothing is passed over.
                let name = e.local_name();
                let name: &str = name.as_ref();
                if let Some(at) = open.iter().rposition(|o| o.name == name)
                    && at > 0
                {
                    while open.len() > at {
                        close(&mut open);
                    }
                }
            }
            Event::Text(t) => add_text(&mut open, &t.xml_content(XmlVersion::Implicit1_0)),
            Event::CData(c) => add_text(&mut open, &c),
            Event::GeneralRef(r) => {
                if let Ok(Some(ch)) = r.resolve_char_ref() {
                    add_text(&mut open, ch.encode_utf8(&mut [0; 4]));
                } else if let Some(s) = entity(&r) {
                    add_text(&mut open, s);
                } else {
                    let name: &str = &r;
                    add_text(&mut open, &format!("&{name};"));
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    while open.len() > 1 {
        close(&mut open);
    }
    open.pop().unwrap_or_default()
}

fn close(open: &mut Vec<Element>) {
    if let Some(e) = open.pop() {
        add(open, Node::Element(e));
    }
}

fn add(open: &mut [Element], node: Node) {
    if let Some(parent) = open.last_mut() {
        parent.children.push(node);
    }
}

fn add_text(open: &mut [Element], text: &str) {
    if let Some(parent) = open.last_mut() {
        if let Some(Node::Text(last)) = parent.children.last_mut() {
            last.push_str(text);
        } else if !text.is_empty() {
            parent.children.push(Node::Text(text.to_owned()));
        }
    }
}

fn element(e: &BytesStart<'_>) -> Element {
    let name = e.local_name();
    let name: &str = name.as_ref();
    let mut attributes = e.attributes();
    let attrs = attributes
        .with_checks(false)
        .filter_map(|a| a.ok())
        .map(|a| {
            let key = a.key.local_name();
            let key: &str = key.as_ref();
            let value = a
                .normalized_value_with(XmlVersion::Implicit1_0, 8, entity)
                .map_or_else(|_| a.value.to_string(), |v| v.into_owned());
            (key.to_owned(), value)
        })
        .collect();
    Element {
        name: name.to_owned(),
        attrs,
        children: Vec::new(),
    }
}

/// The named entities books use: XML's own and HTML's common ones.
fn entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        "shy" => "\u{ad}",
        "ensp" => "\u{2002}",
        "emsp" => "\u{2003}",
        "thinsp" => "\u{2009}",
        "ndash" => "–",
        "mdash" => "—",
        "hellip" => "…",
        "laquo" => "«",
        "raquo" => "»",
        "lsquo" => "‘",
        "rsquo" => "’",
        "sbquo" => "‚",
        "ldquo" => "“",
        "rdquo" => "”",
        "bdquo" => "„",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "sect" => "§",
        "para" => "¶",
        "middot" => "·",
        "bull" => "•",
        "deg" => "°",
        "times" => "×",
        "plusmn" => "±",
        "frac12" => "½",
        "agrave" => "à",
        "aacute" => "á",
        "acirc" => "â",
        "atilde" => "ã",
        "auml" => "ä",
        "aring" => "å",
        "aelig" => "æ",
        "ccedil" => "ç",
        "egrave" => "è",
        "eacute" => "é",
        "ecirc" => "ê",
        "euml" => "ë",
        "igrave" => "ì",
        "iacute" => "í",
        "icirc" => "î",
        "iuml" => "ï",
        "ntilde" => "ñ",
        "ograve" => "ò",
        "oacute" => "ó",
        "ocirc" => "ô",
        "otilde" => "õ",
        "ouml" => "ö",
        "oslash" => "ø",
        "oelig" => "œ",
        "ugrave" => "ù",
        "uacute" => "ú",
        "ucirc" => "û",
        "uuml" => "ü",
        "szlig" => "ß",
        "Eacute" => "É",
        "Agrave" => "À",
        "Auml" => "Ä",
        "Ouml" => "Ö",
        "Uuml" => "Ü",
        _ => return None,
    })
}

/// `text` for an XML text or attribute.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // (Not allowed in XML.)
            '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' => {}
            c => out.push(c),
        }
    }
    out
}

/// A text file's bytes as text: UTF-16 or UTF-8 by its first bytes, UTF-8 if it is valid
/// UTF-8, whatever it declares, else the encoding it declares, or Western.
pub fn decode(data: &[u8]) -> String {
    let utf16 = |data: &[u8], little: bool| {
        let units = data.as_chunks::<2>().0.iter().map(|&b| {
            if little {
                u16::from_le_bytes(b)
            } else {
                u16::from_be_bytes(b)
            }
        });
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect::<String>()
    };
    match data {
        [0xFF, 0xFE, rest @ ..] => return utf16(rest, true),
        [0xFE, 0xFF, rest @ ..] => return utf16(rest, false),
        [b'<', 0, ..] => return utf16(data, true),
        [0, b'<', ..] => return utf16(data, false),
        _ => {}
    }
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let declared = declared_encoding(data);
    // (An escape byte: text of seven-bit bytes that switches between character sets.)
    let shifts = data.contains(&0x1B);
    match std::str::from_utf8(data) {
        Ok(text) if !shifts => text.to_owned(),
        _ => {
            let declared = declared.filter(|d| !d.starts_with("utf"));
            decode_text(declared.as_deref().unwrap_or("windows-1252"), data)
                .unwrap_or_else(|_| String::from_utf8_lossy(data).into_owned())
        }
    }
}

/// The encoding an XML declaration or a `<meta>` names, in lower case.
fn declared_encoding(data: &[u8]) -> Option<String> {
    let head = String::from_utf8_lossy(&data[..data.len().min(2048)]).to_ascii_lowercase();
    let named = |after: &str| {
        let at = head.find(after)? + after.len();
        let name: String = head[at..]
            .trim_start_matches([' ', '=', '"', '\''])
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'))
            .collect();
        (!name.is_empty()).then_some(name)
    };
    if head.trim_start().starts_with("<?xml")
        && let Some(name) = named("encoding")
    {
        return Some(name);
    }
    named("charset")
}

/// `%XX` escapes undone.
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let Some(high) = bytes.get(i + 1).copied().and_then(hex)
            && let Some(low) = bytes.get(i + 2).copied().and_then(hex)
        {
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A path for an `href`: everything but plain characters escaped.
pub fn percent_encode(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for &b in path.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'-' | b'_') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The path in the book, and the fragment, that `href` in the file `from` names.
pub fn resolve(from: &str, href: &str) -> (String, Option<String>) {
    let (path, fragment) = match href.split_once('#') {
        Some((p, f)) => (p, Some(percent_decode(f)).filter(|f| !f.is_empty())),
        None => (href, None),
    };
    if path.is_empty() {
        return (from.to_owned(), fragment);
    }
    let path = percent_decode(path);
    let mut parts: Vec<&str> = if path.starts_with('/') {
        Vec::new()
    } else {
        let mut parts: Vec<&str> = from.split('/').collect();
        parts.pop();
        parts
    };
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    (parts.join("/"), fragment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tree_is_read_with_its_mistakes() {
        let tree = parse(
            "<a x='1' l:href=\"#n&amp;1\"><b>One &mdash; two & &bogus;</b><i>open<c/></a></z><d>last</d>",
        );
        let a = tree.child("a").unwrap();
        assert_eq!(a.attr("x"), Some("1"));
        assert_eq!(a.attr("href"), Some("#n&1"));
        assert_eq!(a.child("b").unwrap().text(), "One — two & &bogus;");
        assert!(a.child("i").unwrap().child("c").is_some());
        assert_eq!(tree.child("d").unwrap().text(), "last");
    }

    #[test]
    fn deep_nesting_is_flattened() {
        let deep = format!("{}x{}", "<a>".repeat(100_000), "</a>".repeat(100_000));
        assert_eq!(parse(&deep).text(), "x");
    }

    #[test]
    fn text_is_decoded_by_its_bytes_then_by_what_it_declares() {
        assert_eq!(decode("\u{feff}é".as_bytes()), "é");
        assert_eq!(decode(b"\xFF\xFE<\0a\0"), "<a");
        let mut cyrillic = b"<?xml version=\"1.0\" encoding=\"windows-1251\"?>".to_vec();
        cyrillic.extend([0xCF, 0xF0]);
        assert!(decode(&cyrillic).ends_with("Пр"));
        // Declared Cyrillic, but written as UTF-8 since.
        let resaved = "<?xml version=\"1.0\" encoding=\"windows-1251\"?>Привет";
        assert!(decode(resaved.as_bytes()).ends_with("Привет"));
        assert_eq!(decode(b"caf\xE9"), "café");
    }

    #[test]
    fn paths_are_resolved() {
        assert_eq!(
            resolve("OPS/text/a.xhtml", "../img/a%20b.png"),
            ("OPS/img/a b.png".into(), None)
        );
        assert_eq!(
            resolve("OPS/a.xhtml", "#n1"),
            ("OPS/a.xhtml".into(), Some("n1".into()))
        );
        assert_eq!(
            resolve("a.xhtml", "b.xhtml#x"),
            ("b.xhtml".into(), Some("x".into()))
        );
        assert_eq!(
            percent_decode(&percent_encode("Глава 1.xhtml")),
            "Глава 1.xhtml"
        );
    }
}
