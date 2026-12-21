//! FictionBook 2: one XML file that holds the whole book, pictures and all. It says what
//! each part is, not how it looks, so the look is given here: the plain setting of a
//! printed novel.

use std::collections::HashMap;

use super::xml::{self, Element, Node, escape};
use super::{
    Book, Chapter, Entry, HYPHENS, Shown, Style, Target, cover_picture, damaged, language,
};
use crate::error::Result;

/// The look of a FictionBook.
const LOOK: &str = "\
    p{margin:0;text-indent:1.5em;text-align:justify}\
    h1,h2,h3,h4,h5,h6{text-align:center;margin:1.2em 0 1em}\
    h1{font-size:1.7em}h2{font-size:1.45em}h3{font-size:1.25em}\
    h4{font-size:1.1em}h5{font-size:1em}h6{font-size:1em}\
    .blank{text-indent:0}\
    .subtitle{text-align:center;text-indent:0;font-weight:bold;margin:1em 0;\
        hyphens:none;page-break-after:avoid}\
    .epigraph{margin:0 0 1em 30%;font-size:.9em}\
    .epigraph p,.poem p{text-indent:0;text-align:left}\
    .poem{margin:1em 0 1em 2em}\
    .stanza{margin:0 0 .8em}\
    .cite{margin:1em 2em}\
    p.author{text-align:right;text-indent:0;font-style:italic}\
    .picture{text-align:center;margin:1em 0}\
    a.note{font-size:.75em;vertical-align:super;text-decoration:none}\
    .remark{margin:0 0 .5em;font-size:.9em}\
    .remark p{text-indent:0}\
    table{margin:1em 0;border-collapse:collapse}\
    td,th{border:1px solid;padding:2pt 4pt}\
    td p,th p{text-indent:0;text-align:left}\
    code{font-family:monospace}";

/// How deep sections may begin a page of their own.
const PAGE_DEPTH: usize = 2;
/// Marks a link to a place whose file is known only once the whole book is written. (No
/// text has it: `escape` leaves it out.)
const LATER: char = '\u{1}';

/// Whether `data` is a FictionBook: its first bytes, whatever their encoding.
pub(super) fn is_fb2(data: &[u8]) -> bool {
    let plain: Vec<u8> = (data[..data.len().min(8192)].iter())
        .copied()
        .filter(|&b| b != 0)
        .collect();
    plain.windows(12).any(|w| w == b"<FictionBook")
}

/// The book in a zip, as they are often kept (`.fb2.zip`).
pub(super) fn name_in_zip(names: &[String]) -> Option<&str> {
    names
        .iter()
        .find(|n| n.to_ascii_lowercase().ends_with(".fb2"))
        .map(String::as_str)
}

pub(super) fn read(data: &[u8], style: &Style) -> Result<Book> {
    let tree = xml::parse(&xml::decode(data));
    let root = tree
        .child("FictionBook")
        .ok_or_else(|| damaged("the file has no book in it"))?;
    let mut book = Book::default();
    let mut writer = Writer::new(style);

    let mut pictures: HashMap<String, Vec<u8>> = root
        .elements()
        .filter(|e| e.is("binary"))
        .filter_map(|e| {
            let name = e.attr("id")?;
            Some((name.to_owned(), base64(&e.text())))
        })
        .collect();

    if let Some(info) = root
        .child("description")
        .and_then(|d| d.child("title-info"))
    {
        book.title = (info.child("book-title"))
            .map(|t| t.text())
            .filter(|t| !t.is_empty());
        for author in info.elements().filter(|e| e.is("author")) {
            let name = author_name(author);
            if !name.is_empty() && !book.authors.contains(&name) {
                book.authors.push(name);
            }
        }
        book.language = info.child("lang").and_then(|l| language(&l.text()));
        if let Some(name) = info
            .child("coverpage")
            .and_then(|c| c.find("image"))
            .and_then(picture_name)
        {
            // (Taken out only if nothing in the text shows it too.)
            book.cover = pictures.get(name).cloned().and_then(cover_picture);
        }
    }
    writer.language = book.language.clone();

    for body in root.elements().filter(|e| e.is("body")) {
        let notes = body.attr("name").is_some();
        writer.body(body, notes);
    }
    let (files, contents) = writer.finish();
    for (i, page) in files.into_iter().enumerate() {
        let path = file_name(i);
        book.chapters.push(Chapter {
            path: path.clone(),
            shown: Shown::Pages,
        });
        book.files.push((path, page.into_bytes()));
    }
    book.contents = contents;
    for (name, data) in pictures.drain() {
        book.files.push((picture_path(&name), data));
    }
    Ok(book)
}

fn author_name(author: &Element) -> String {
    let parts: Vec<String> = ["first-name", "middle-name", "last-name"]
        .iter()
        .filter_map(|n| author.child(n).map(|e| e.text()))
        .filter(|t| !t.is_empty())
        .collect();
    if parts.is_empty() {
        author
            .child("nickname")
            .map_or_else(String::new, |n| n.text())
    } else {
        parts.join(" ")
    }
}

fn picture_name(image: &Element) -> Option<&str> {
    image.attr("href").map(|h| h.trim_start_matches('#'))
}

fn file_name(index: usize) -> String {
    format!("text/{index:04}.xhtml")
}

/// The name a picture gets among the book's files: plain, whatever it is called.
fn picture_path(name: &str) -> String {
    let plain: String = (name.bytes()).map(|b| format!("{b:02x}")).collect();
    format!("pictures/{plain}")
}

/// Bytes written as text; anything that isn't Base64 is passed over.
fn base64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut held) = (0u32, 0);
    for b in text.bytes() {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        };
        bits = bits << 6 | u32::from(value);
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    out
}

/// Writes the book's parts as pages of an EPUB.
struct Writer {
    style: String,
    language: Option<String>,
    /// The files finished, without their heads.
    files: Vec<String>,
    /// The file being written.
    page: String,
    /// The file each id is in.
    ids: HashMap<String, usize>,
    /// Numbers for headings without an id of their own.
    headings: usize,
    contents: Vec<Entry>,
}

impl Writer {
    fn new(style: &Style) -> Writer {
        Writer {
            style: format!("{HYPHENS}{LOOK}{}", style.after),
            language: None,
            files: Vec::new(),
            page: String::new(),
            ids: HashMap::new(),
            headings: 0,
            contents: Vec::new(),
        }
    }

    /// The files whole, links leading where they should, and the contents.
    fn finish(mut self) -> (Vec<String>, Vec<Entry>) {
        self.new_page();
        let lang = self
            .language
            .as_deref()
            .map_or_else(String::new, |l| format!(" lang=\"{}\"", escape(l)));
        let files = self
            .files
            .iter()
            .map(|page| {
                let mut out = format!(
                    "<html{lang}><head><style type=\"text/css\">{}</style></head><body>",
                    self.style
                );
                for (i, part) in page.split(LATER).enumerate() {
                    if i % 2 == 0 {
                        out.push_str(part);
                    } else if let Some(&file) = self.ids.get(part) {
                        let file = file_name(file);
                        let file = file.trim_start_matches("text/");
                        out.push_str(&format!("{file}#{}", escape(part)));
                    }
                }
                out.push_str("</body></html>");
                out
            })
            .collect();
        (files, self.contents)
    }

    /// Goes on in a new file, which begins a page.
    fn new_page(&mut self) {
        if !self.page.is_empty() {
            self.files.push(std::mem::take(&mut self.page));
        }
    }

    /// ` id="…"` for an element that has one.
    fn id(&mut self, e: &Element) -> String {
        match e.attr("id") {
            Some(id) => {
                self.ids.entry(id.to_owned()).or_insert(self.files.len());
                format!(" id=\"{}\"", escape(id))
            }
            None => String::new(),
        }
    }

    fn body(&mut self, body: &Element, notes: bool) {
        self.new_page();
        let title = body.child("title");
        let mut entry = None;
        if let Some(title) = title {
            let target = self.title(title, 1);
            // (The book's own title is no part of its contents; the notes' is.)
            if notes {
                entry = Some((title.text(), target));
            }
        }
        let mut entries = Vec::new();
        // Until its first section: what is on the title page.
        let mut opening = true;
        for child in body.elements() {
            match child.name.as_str() {
                "title" => {}
                "section" if notes => self.note(child, &mut entries),
                "section" => {
                    // (The title page, if there is one, stays a page of its own.)
                    self.new_page();
                    self.section(child, 1, true, &mut entries);
                    opening = false;
                }
                _ => {
                    if !opening {
                        self.new_page();
                        opening = true;
                    }
                    self.block(child);
                }
            }
        }
        match entry {
            Some((title, target)) if !title.is_empty() => self.contents.push(Entry {
                title,
                target: Some(target),
                children: entries,
            }),
            _ => self.contents.append(&mut entries),
        }
        self.new_page();
    }

    /// Writes a section, and adds it to `contents` if it has a title. `paged`: the ones
    /// around it hold sections alone, so each section in it begins a page (but the first,
    /// which goes on under its title).
    fn section(&mut self, section: &Element, depth: usize, paged: bool, contents: &mut Vec<Entry>) {
        let id = self.id(section);
        // A new page inside would tear the element that carries the id: it is carried by an
        // empty one at the start.
        if !id.is_empty() {
            self.page.push_str(&format!("<a{id}></a>"));
        }
        let mut entry = Entry::default();
        if let Some(title) = section.child("title") {
            entry.title = title.text();
            entry.target = Some(self.title(title, depth + 1));
        }
        let holds_sections = section.elements().any(|e| e.is("section"))
            && (section.elements())
                .all(|e| matches!(e.name.as_str(), "section" | "title" | "epigraph" | "image"));
        let paged = paged && holds_sections && depth < PAGE_DEPTH;
        let mut first = true;
        for child in section.elements() {
            match child.name.as_str() {
                "title" => {}
                "section" => {
                    if paged && !first {
                        self.new_page();
                    }
                    first = false;
                    self.section(child, depth + 1, paged, &mut entry.children);
                }
                _ => self.block(child),
            }
        }
        if entry.title.is_empty() {
            contents.append(&mut entry.children);
        } else {
            contents.push(entry);
        }
    }

    /// Writes a note: its number, then its text beside it. A section of the notes that
    /// holds sections is a chapter's.
    fn note(&mut self, section: &Element, contents: &mut Vec<Entry>) {
        if section.elements().any(|e| e.is("section")) {
            let mut entry = Entry::default();
            if let Some(title) = section.child("title") {
                entry.title = title.text();
                entry.target = Some(self.title(title, 3));
            }
            for child in section.elements() {
                match child.name.as_str() {
                    "title" => {}
                    "section" => self.note(child, &mut entry.children),
                    _ => self.block(child),
                }
            }
            if entry.title.is_empty() {
                contents.append(&mut entry.children);
            } else {
                contents.push(entry);
            }
            return;
        }
        let id = self.id(section);
        self.page.push_str(&format!("<div class=\"remark\"{id}>"));
        let mut number = section
            .child("title")
            .map_or_else(String::new, |t| t.text());
        for child in section.elements().filter(|e| !e.is("title")) {
            if !number.is_empty() && child.is("p") {
                let id = self.id(child);
                let number = std::mem::take(&mut number);
                self.page
                    .push_str(&format!("<p{id}><b>{}</b> ", escape(&number)));
                self.inline(child);
                self.page.push_str("</p>");
            } else {
                self.block(child);
            }
        }
        if !number.is_empty() {
            self.page
                .push_str(&format!("<p><b>{}</b></p>", escape(&number)));
        }
        self.page.push_str("</div>");
    }

    /// Writes a title as a heading, its paragraphs as lines; returns where it is.
    fn title(&mut self, title: &Element, level: usize) -> Target {
        self.headings += 1;
        let id = format!("lectrix-{}", self.headings);
        let level = level.min(6);
        self.page.push_str(&format!("<h{level} id=\"{id}\">"));
        let mut first = true;
        for line in title.elements().filter(|e| !e.is("empty-line")) {
            if !first {
                self.page.push_str("<br/>");
            }
            first = false;
            self.inline(line);
        }
        if first {
            self.page.push_str(&escape(&title.text()));
        }
        self.page.push_str(&format!("</h{level}>"));
        (file_name(self.files.len()), Some(id))
    }

    /// Writes a part of a section.
    fn block(&mut self, e: &Element) {
        let id = self.id(e);
        let (tag, class) = match e.name.as_str() {
            "p" | "date" => ("p", ""),
            "v" => ("p", "verse"),
            "subtitle" => ("p", "subtitle"),
            "text-author" => ("p", "author"),
            "empty-line" => {
                self.page
                    .push_str(&format!("<p class=\"blank\"{id}>&#160;</p>"));
                return;
            }
            "image" => {
                self.page.push_str(&format!("<div class=\"picture\"{id}>"));
                self.picture(e);
                self.page.push_str("</div>");
                return;
            }
            "title" => {
                self.title(e, 5);
                return;
            }
            "table" => {
                self.table(e, &id);
                return;
            }
            "epigraph" | "poem" | "stanza" | "cite" => {
                self.page
                    .push_str(&format!("<div class=\"{}\"{id}>", e.name));
                self.blocks(e);
                self.page.push_str("</div>");
                return;
            }
            _ => {
                self.blocks(e);
                return;
            }
        };
        let class = if class.is_empty() {
            String::new()
        } else {
            format!(" class=\"{class}\"")
        };
        self.page.push_str(&format!("<{tag}{class}{id}>"));
        self.inline(e);
        self.page.push_str(&format!("</{tag}>"));
    }

    /// Writes what is in an element that holds parts; text right in it (a mistake) becomes
    /// a paragraph.
    fn blocks(&mut self, e: &Element) {
        for child in &e.children {
            match child {
                Node::Element(e) => self.block(e),
                Node::Text(t) => {
                    let t = xml::collapse(t);
                    if !t.is_empty() {
                        self.page.push_str(&format!("<p>{}</p>", escape(&t)));
                    }
                }
            }
        }
    }

    fn table(&mut self, table: &Element, id: &str) {
        self.page.push_str(&format!("<table{id}>"));
        for row in table.elements() {
            self.page.push_str("<tr>");
            for cell in row.elements() {
                let tag = if cell.is("th") { "th" } else { "td" };
                let id = self.id(cell);
                self.page.push_str(&format!("<{tag}{id}"));
                for name in ["colspan", "rowspan"] {
                    if let Some(value) = cell.attr(name) {
                        self.page
                            .push_str(&format!(" {name}=\"{}\"", escape(value)));
                    }
                }
                if let Some(align @ ("left" | "right" | "center")) = cell.attr("align") {
                    self.page
                        .push_str(&format!(" style=\"text-align:{align}\""));
                }
                self.page.push('>');
                self.inline(cell);
                self.page.push_str(&format!("</{tag}>"));
            }
            self.page.push_str("</tr>");
        }
        self.page.push_str("</table>");
    }

    fn picture(&mut self, image: &Element) {
        if let Some(name) = picture_name(image) {
            self.page
                .push_str(&format!("<img src=\"../{}\"/>", picture_path(name)));
        }
    }

    /// Writes the text in an element, with what is marked in it.
    fn inline(&mut self, e: &Element) {
        for child in &e.children {
            let e = match child {
                Node::Text(t) => {
                    self.page.push_str(&escape(t));
                    continue;
                }
                Node::Element(e) => e,
            };
            let tag = match e.name.as_str() {
                "emphasis" => "i",
                "strong" => "b",
                "strikethrough" => "del",
                "sub" => "sub",
                "sup" => "sup",
                "code" => "code",
                "image" => {
                    self.picture(e);
                    continue;
                }
                "a" => {
                    self.link(e);
                    continue;
                }
                // (Paragraphs in a cell or a heading.)
                "p" => {
                    self.inline(e);
                    self.page.push_str("<br/>");
                    continue;
                }
                _ => {
                    self.inline(e);
                    continue;
                }
            };
            self.page.push_str(&format!("<{tag}>"));
            self.inline(e);
            self.page.push_str(&format!("</{tag}>"));
        }
    }

    fn link(&mut self, a: &Element) {
        let class = if a.attr("type") == Some("note") {
            " class=\"note\""
        } else {
            ""
        };
        let href = match a.attr("href") {
            Some(href) => match href.strip_prefix('#') {
                // (An id with the mark in it is none.)
                Some(id) if !id.contains(LATER) => format!("{LATER}{id}{LATER}"),
                Some(_) => String::new(),
                None => escape(href),
            },
            None => String::new(),
        };
        self.page.push_str(&format!("<a{class} href=\"{href}\">"));
        self.inline(a);
        self.page.push_str("</a>");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(text: &str) -> Book {
        let style = Style {
            em: 11.0,
            after: String::new(),
        };
        read(text.as_bytes(), &style).unwrap()
    }

    fn page(book: &Book, index: usize) -> &str {
        let text = std::str::from_utf8(&book.files[index].1).unwrap();
        &text[text.find("<body>").unwrap() + 6..text.find("</body>").unwrap()]
    }

    #[test]
    fn parts_become_pages_and_contents() {
        let book = book(
            "<FictionBook><description><title-info><author><first-name>A</first-name>\
             <last-name>B</last-name></author><author><nickname>C</nickname></author>\
             <book-title>T</book-title><lang>ru</lang></title-info></description>\
             <body><title><p>A B</p><p>T</p></title>\
             <section id='p1'><title><p>Part 1</p></title>\
               <section><title><p>One</p></title><p>x<a l:href='#n1' type='note'>[1]</a></p></section>\
               <section><title><p>Two</p></title><p>y &lt; <emphasis>z</emphasis></p></section>\
             </section>\
             <section><title><p>Part</p><p>2</p></title><p>w</p><section><title><p>In</p></title><p>v</p></section></section></body>\
             <body name='notes'><title><p>Notes</p></title><section id='n1'><title><p>1</p></title><p>See <a l:href='#p1'>it</a>.</p></section></body>\
             </FictionBook>",
        );
        assert_eq!(book.title.as_deref(), Some("T"));
        assert_eq!(book.authors, ["A B", "C"]);
        assert_eq!(book.language.as_deref(), Some("ru"));
        // The title page, part 1 with chapter one, chapter two, part 2, the notes.
        assert_eq!(book.chapters.len(), 5);
        assert_eq!(page(&book, 0), "<h1 id=\"lectrix-1\">A B<br/>T</h1>");
        assert!(page(&book, 1).starts_with("<a id=\"p1\"></a><h2"));
        assert!(page(&book, 1).contains("<a class=\"note\" href=\"0004.xhtml#n1\">[1]</a>"));
        assert!(page(&book, 2).ends_with("<p>y &lt; <i>z</i></p>"));
        assert!(page(&book, 3).contains("<p>v</p>"));
        assert!(page(&book, 4).contains(
            "<div class=\"remark\" id=\"n1\"><p><b>1</b> See <a href=\"0001.xhtml#p1\">it</a>.</p></div>"
        ));
        let titles: Vec<&str> = book.contents.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["Part 1", "Part 2", "Notes"]);
        assert_eq!(book.contents[0].children.len(), 2);
        assert_eq!(
            book.contents[0].children[1].target,
            Some(("text/0002.xhtml".into(), Some("lectrix-4".into())))
        );
    }

    #[test]
    fn a_book_without_sections_and_with_unknown_parts_is_still_read() {
        let book = book(
            "<FictionBook><body>loose<p>a</p><odd><p>b</p></odd><cite><p>c</p></cite></body></FictionBook>",
        );
        assert_eq!(
            page(&book, 0),
            "<p>a</p><p>b</p><div class=\"cite\"><p>c</p></div>"
        );
    }

    #[test]
    fn pictures_are_decoded() {
        assert_eq!(base64("TWFu\n TWE= "), b"ManMa");
        assert!(is_fb2(b"<\0F\0i\0c\0t\0i\0o\0n\0B\0o\0o\0k\0"));
        assert_eq!(picture_path("a/я"), "pictures/612fd18f");
    }
}
