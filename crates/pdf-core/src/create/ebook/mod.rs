//! E-books made into pages (Create PDF, section 6.16, ADR 0048): EPUB, FictionBook (FB2)
//! and MOBI.
//!
//! MuPDF lays the text out, but reads books its own way: a FictionBook or a MOBI file as one
//! endless page (each page drawn then costs the whole book), a MOBI file without its
//! contents, cover and links, and an EPUB with covers in SVG as "[image]". So each kind has
//! a reader here that makes a [`Book`] of it: chapters MuPDF gets right, the contents, the
//! cover and who wrote it. MuPDF then lays the chapters out one by one, as an EPUB, and
//! this module puts the rest around them as PDF has it: links, bookmarks, title, author and
//! language.
//!
//! - [`epub`], [`fb2`], [`mobi`]: the readers.
//! - [`html`], [`xml`]: the pages and the XML in books.

mod epub;
mod fb2;
mod html;
mod mobi;
mod xml;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use mupdf::pdf::{PdfDocument, PdfObject};

use super::{Paper, SourceKind, picture};
use crate::error::{Error, Result};
use crate::ffi::ebook::{BookLink, OpenBook, Place, Zip, plain_image_colours};
use crate::objects::{real_array, text_string};
use crate::outline::edit::{NewBookmark, insert_items};
use crate::save::{SaveKind, save_atomic};

/// How a book's pages are to be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    /// The page, in points.
    pub width: f32,
    pub height: f32,
    /// The room left on every side, in points.
    pub margin: f32,
    /// The size of the book's normal text, in points.
    pub text_size: f32,
}

/// The smallest and largest type sizes, in points.
pub const TEXT_SIZES: (f32, f32) = (6.0, 36.0);

impl Default for Layout {
    /// A5 with margins of 15 mm and text of 11 points: lines of 60 to 70 letters.
    fn default() -> Layout {
        let (width, height) = Paper::A5.size();
        Layout {
            width,
            height,
            margin: 15.0 * 72.0 / 25.4,
            text_size: 11.0,
        }
    }
}

impl Layout {
    /// The layout with its sides kept between an inch and the largest page a PDF allows,
    /// margins that leave room for text, and a type size that can be read.
    fn sane(self) -> Layout {
        let keep = |v: f32, low: f32, high: f32, instead: f32| {
            if v.is_finite() {
                v.clamp(low, high)
            } else {
                instead
            }
        };
        let width = keep(self.width, picture::MIN_PAPER, picture::MAX_PAGE, 420.0);
        let height = keep(self.height, picture::MIN_PAPER, picture::MAX_PAGE, 595.0);
        Layout {
            width,
            height,
            margin: keep(self.margin, 0.0, width.min(height) / 3.0, 0.0),
            text_size: keep(self.text_size, TEXT_SIZES.0, TEXT_SIZES.1, 11.0),
        }
    }
}

/// The styles put around a book's own, and what its lengths follow.
struct Style {
    em: f32,
    /// After the book's own style, over it.
    after: String,
}

impl Style {
    fn new(layout: &Layout) -> Style {
        Style {
            em: layout.text_size,
            // The margins are the user's, not the book's.
            after: format!(
                "@page{{margin:{}pt !important}}\
                 html,body{{margin:0 !important;padding:0 !important}}",
                layout.margin
            ),
        }
    }
}

/// Style before every book's own: words are divided at line ends, by the rules of the
/// book's language, but not in headings. Nor in Indian languages and Thai: MuPDF shapes the
/// parts of a word that may be divided each by itself, which breaks their joined letters.
const HYPHENS: &str = "html{hyphens:auto}h1,h2,h3,h4,h5,h6{hyphens:none}\
    [lang|=as],[lang|=bn],[lang|=gu],[lang|=hi],[lang|=kn],[lang|=ml],[lang|=mr],[lang|=or],\
    [lang|=pa],[lang|=pi],[lang|=sa],[lang|=ta],[lang|=te],[lang|=th]{hyphens:none}";

/// How a chapter goes into the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Pages,
    /// Its picture is the cover, which stands for it.
    AsCover,
    /// There is nothing on it.
    Blank,
}

#[derive(Debug, Clone, PartialEq)]
struct Chapter {
    /// Its file in the book.
    path: String,
    shown: Shown,
}

/// A place in the book: a file, and an id in it.
type Target = (String, Option<String>);

/// An entry of a book's table of contents.
#[derive(Debug, Clone, PartialEq, Default)]
struct Entry {
    title: String,
    /// Where it leads.
    target: Option<Target>,
    children: Vec<Entry>,
}

/// A book as its reader made it, for MuPDF to lay out.
#[derive(Default)]
struct Book {
    /// The file it came as, whose files are used but for those in `files`.
    zip: Option<Zip>,
    /// Files made or corrected.
    files: Vec<(String, Vec<u8>)>,
    chapters: Vec<Chapter>,
    contents: Vec<Entry>,
    title: Option<String>,
    authors: Vec<String>,
    language: Option<String>,
    /// The cover's picture, a file Lectrix reads.
    cover: Option<Vec<u8>>,
}

impl Book {
    /// Adds the files that make it an EPUB: which file lists the chapters, and that list.
    fn add_package(&mut self) {
        const PACKAGE: &str = "lectrix.opf";
        let (mut manifest, mut spine) = (String::new(), String::new());
        for (i, chapter) in self.chapters.iter().enumerate() {
            let href = xml::percent_encode(&chapter.path);
            manifest.push_str(&format!(
                "<item id=\"c{i}\" href=\"{href}\" media-type=\"application/xhtml+xml\"/>"
            ));
            spine.push_str(&format!("<itemref idref=\"c{i}\"/>"));
        }
        let container = format!(
            "<container><rootfiles><rootfile full-path=\"{PACKAGE}\"/></rootfiles></container>"
        );
        let package = format!(
            "<package version=\"2.0\"><manifest>{manifest}</manifest><spine>{spine}</spine></package>"
        );
        // (MuPDF passes over the files an EPUB lists as encrypted: the readable ones among
        // them are in `files`, readable.)
        let encryption = "<encryption></encryption>".to_owned();
        for (name, text) in [
            ("META-INF/container.xml", container),
            ("META-INF/encryption.xml", encryption),
            (PACKAGE, package),
        ] {
            self.files.push((name.to_owned(), text.into_bytes()));
        }
    }
}

/// What the file at `path` is, if it is an e-book, from `data`, its bytes. (A damaged one
/// may show only when it is made into pages.)
pub(super) fn kind(path: &Path, data: &[u8]) -> Option<SourceKind> {
    if data.starts_with(b"PK\x03\x04") {
        let zip = Zip::open(path).ok()?;
        let names = zip.names().ok()?;
        return if epub::container(&names).is_some() || epub::package_name(&names).is_some() {
            Some(match epub::is_protected(&zip, &names) {
                Ok(true) => SourceKind::ProtectedEbook,
                _ => SourceKind::Ebook,
            })
        } else {
            fb2::name_in_zip(&names).map(|_| SourceKind::Ebook)
        };
    }
    mobi::kind(data).or_else(|| fb2::is_fb2(data).then_some(SourceKind::Ebook))
}

fn read(path: &Path, style: &Style) -> Result<Book> {
    let data = std::fs::read(path)?;
    match kind(path, &data) {
        Some(SourceKind::Ebook) => {}
        Some(SourceKind::ProtectedEbook) => return Err(Error::ProtectedBook),
        _ => return Err(damaged("it is not an e-book Lectrix reads")),
    }
    let mut book = if data.starts_with(b"PK\x03\x04") {
        drop(data);
        let zip = Zip::open(path)?;
        let names = zip.names()?;
        match fb2::name_in_zip(&names) {
            Some(name) if epub::container(&names).is_none() => {
                fb2::read(&zip.read(name)?.unwrap_or_default(), style)?
            }
            _ => epub::read(zip, &names, style)?,
        }
    } else if mobi::kind(&data).is_some() {
        mobi::read(&data, style)?
    } else {
        fb2::read(&data, style)?
    };
    if book.chapters.is_empty() {
        return Err(damaged("the book has no chapters"));
    }
    book.add_package();
    Ok(book)
}

fn damaged(what: &str) -> Error {
    Error::DamagedBook(what.to_owned())
}

/// How much a book's MuPDF context keeps of what it read (pictures are copied, not drawn).
const STORE_MAX: usize = 32 << 20;

/// Makes the e-book at `path` into a PDF at `target`; returns how many pages. `progress` is
/// told how much of the book is done, from 0 to 1; returning false stops with
/// [`Error::Cancelled`].
///
/// It runs on a thread with a MuPDF context of its own. What contexts share otherwise is not
/// for a book: the fonts a script falls back on, which here must be fit to embed
/// (`fonts::only_embeddable`), and the hyphenation rules, which MuPDF reads without a lock.
pub fn write_ebook_pdf(
    path: &Path,
    layout: Layout,
    target: &Path,
    progress: &mut (dyn FnMut(f32) -> bool + Send),
) -> Result<usize> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("e-book".into())
            .spawn_scoped(scope, || {
                mupdf::init_thread_context(Some(STORE_MAX))?;
                write_here(path, layout, target, progress)
            })?
            .join()
            .map_err(|_| Error::ActorGone)?
    })
}

fn write_here(
    path: &Path,
    layout: Layout,
    target: &Path,
    progress: &mut dyn FnMut(f32) -> bool,
) -> Result<usize> {
    let layout = layout.sane();
    let mut book = read(path, &Style::new(&layout))?;
    let mut pdf = PdfDocument::new();
    let _fonts = crate::fonts::only_embeddable();

    let laid_out = OpenBook::open(book.zip.as_ref(), &book.files)?;
    book.files = Vec::new();
    laid_out.lay_out(layout.width, layout.height, layout.text_size)?;
    let mut pages = Pages {
        layout,
        starts: Vec::with_capacity(book.chapters.len()),
        count: 0,
        links: Vec::new(),
    };
    if let Some(cover) = book.cover.take() {
        picture::add_filling(&mut pdf, &cover, layout.width, layout.height)?;
        pages.count = 1;
    }
    let chapters = book.chapters.len();
    for (index, chapter) in book.chapters.iter().enumerate() {
        pages.starts.push(match chapter.shown {
            Shown::AsCover => 0,
            _ => pages.count,
        });
        if chapter.shown != Shown::Pages {
            continue;
        }
        let count = laid_out.count_pages(index)?;
        for number in 0..count {
            let done = (index as f32 + number as f32 / count as f32) / chapters as f32;
            if !progress(done) {
                return Err(Error::Cancelled);
            }
            for link in laid_out.add_page(index, number, layout.margin, &mut pdf)? {
                pages.add_link(link);
            }
            pages.count += 1;
        }
    }
    if pages.count == 0 {
        return Err(damaged("the book has nothing to show"));
    }

    let places = pages.find_places(&laid_out, &book, progress)?;
    drop(laid_out);
    pages.write_links(&mut pdf, &places)?;
    let contents = bookmarks(&pdf, &book.contents, &places, 0)?;
    insert_items(&mut pdf, None, 0, contents)?;
    describe(&mut pdf, &book)?;
    plain_image_colours(&mut pdf)?;
    crate::ffi::compress::subset_fonts(&mut pdf)?;
    if !progress(1.0) {
        return Err(Error::Cancelled);
    }
    save_atomic(&pdf, SaveKind::Collected, None, target)?;
    Ok(pages.count)
}

/// A place in the document: a page, and how far up it (PDF user space).
type Spot = (usize, f32);
/// Where the places in the book, as MuPDF names them ("file#id"), are in the document.
type Spots = BTreeMap<String, Spot>;

/// The pages made so far, and what is known about them.
struct Pages {
    layout: Layout,
    /// The page each chapter starts on.
    starts: Vec<usize>,
    count: usize,
    /// The links, with the page each is on.
    links: Vec<(usize, BookLink)>,
}

impl Pages {
    /// Notes a link of the page being made; one that goes on where the last ended (MuPDF
    /// gives a link word by word) is the same link.
    fn add_link(&mut self, link: BookLink) {
        if let Some((page, last)) = self.links.last_mut()
            && *page == self.count
            && last.uri == link.uri
            && (last.rect[1] - link.rect[1]).abs() < 1.0
            && (last.rect[3] - link.rect[3]).abs() < 1.0
            && (link.rect[0] - last.rect[2]).abs() < self.layout.text_size
        {
            last.rect[2] = last.rect[2].max(link.rect[2]);
            return;
        }
        self.links.push((self.count, link));
    }

    /// Where the places that links and the contents name are. An id that is not in its
    /// file is the start of that file.
    fn find_places(
        &self,
        laid_out: &OpenBook,
        book: &Book,
        progress: &mut dyn FnMut(f32) -> bool,
    ) -> Result<Spots> {
        let chapter_of: BTreeMap<&str, usize> = (book.chapters.iter().enumerate())
            .map(|(i, c)| (c.path.as_str(), i))
            .collect();
        // By chapter, since asking about one may have it laid out again.
        let mut wanted: BTreeSet<(usize, String)> = BTreeSet::new();
        let mut want = |name: &str| {
            if let Some(&chapter) = chapter_of.get(split_place(name).0) {
                wanted.insert((chapter, name.to_owned()));
            }
        };
        for (_, link) in &self.links {
            if external(&link.uri).is_none() {
                want(&link.uri);
                want(&xml::percent_decode(&link.uri));
            }
        }
        want_entries(&book.contents, &mut want);

        let mut spots = Spots::new();
        for (chapter, name) in wanted {
            let found = match book.chapters[chapter].shown {
                Shown::Pages if split_place(&name).1.is_some() => laid_out.find(&name)?,
                _ => None,
            };
            if !progress(1.0) {
                return Err(Error::Cancelled);
            }
            spots.insert(name, self.spot(chapter, found));
        }
        Ok(spots)
    }

    fn spot(&self, chapter: usize, place: Option<Place>) -> Spot {
        let start = self.starts.get(chapter).copied().unwrap_or(0);
        let last = self.count.saturating_sub(1);
        match place {
            Some(p) => {
                let up = self.layout.height - self.layout.margin - p.y;
                (
                    (start + p.page).min(last),
                    up.clamp(0.0, self.layout.height),
                )
            }
            None => (start.min(last), self.layout.height),
        }
    }

    fn write_links(&self, pdf: &mut PdfDocument, places: &Spots) -> Result<()> {
        for links in self.links.chunk_by(|(a, _), (b, _)| a == b) {
            let mut page = pdf.find_page(page_number(links[0].0)?)?;
            let mut annots = pdf.new_array()?;
            let mut any = false;
            for (_, link) in links {
                if let Some(dict) = self.link(pdf, &page, link, places)? {
                    annots.array_push(pdf.add_object(&dict)?)?;
                    any = true;
                }
            }
            if any {
                page.dict_put("Annots", annots)?;
            }
        }
        Ok(())
    }

    /// The annotation of a link; `None` for one that leads nowhere, or is not on its page.
    fn link(
        &self,
        pdf: &PdfDocument,
        page: &PdfObject,
        link: &BookLink,
        places: &Spots,
    ) -> Result<Option<PdfObject>> {
        let (w, h) = (self.layout.width, self.layout.height);
        let [x0, y0, x1, y1] = link.rect;
        let (x0, x1) = (x0.clamp(0.0, w), x1.clamp(0.0, w));
        let (y0, y1) = (y0.clamp(0.0, h), y1.clamp(0.0, h));
        if x1 - x0 < 0.5 || y1 - y0 < 0.5 {
            return Ok(None);
        }
        let mut dict = pdf.new_dict()?;
        dict.dict_put("Type", PdfObject::new_name("Annot")?)?;
        dict.dict_put("Subtype", PdfObject::new_name("Link")?)?;
        let rect = [x0, h - y1, x1, h - y0].map(f64::from);
        dict.dict_put("Rect", real_array(pdf, &rect)?)?;
        dict.dict_put("Border", real_array(pdf, &[0.0, 0.0, 0.0])?)?;
        dict.dict_put("F", PdfObject::new_int(4)?)?;
        dict.dict_put("P", page.clone())?;
        if let Some(address) = external(&link.uri) {
            let mut action = pdf.new_dict()?;
            action.dict_put("S", PdfObject::new_name("URI")?)?;
            action.dict_put("URI", PdfObject::new_string(&address)?)?;
            dict.dict_put("A", action)?;
        } else if let Some(&spot) =
            (places.get(&link.uri)).or_else(|| places.get(&xml::percent_decode(&link.uri)))
        {
            dict.dict_put("Dest", dest(pdf, spot)?)?;
        } else {
            return Ok(None);
        }
        Ok(Some(dict))
    }
}

/// How deep contents are kept nested.
const MAX_CONTENTS_DEPTH: usize = 32;

fn bookmarks(
    pdf: &PdfDocument,
    entries: &[Entry],
    places: &Spots,
    depth: usize,
) -> Result<Vec<NewBookmark>> {
    let mut out = Vec::new();
    if depth > MAX_CONTENTS_DEPTH {
        return Ok(out);
    }
    for entry in entries {
        let mut dict = pdf.new_dict()?;
        dict.dict_put("Title", text_string(pdf, &entry.title)?)?;
        if let Some(spot) = first_place(entry, places) {
            dict.dict_put("Dest", dest(pdf, spot)?)?;
        }
        out.push(NewBookmark {
            dict,
            open: entries.len() == 1,
            children: bookmarks(pdf, &entry.children, places, depth + 1)?,
        });
    }
    Ok(out)
}

fn want_entries(entries: &[Entry], want: &mut dyn FnMut(&str)) {
    for entry in entries {
        if let Some(target) = &entry.target {
            want(&place_name(target));
        }
        want_entries(&entry.children, want);
    }
}

/// Where an entry leads: a heading that leads nowhere, where the first one under it does.
fn first_place(entry: &Entry, places: &Spots) -> Option<Spot> {
    (entry.target.as_ref())
        .and_then(|t| places.get(&place_name(t)).copied())
        .or_else(|| entry.children.iter().find_map(|c| first_place(c, places)))
}

fn place_name((file, id): &Target) -> String {
    match id {
        Some(id) => format!("{file}#{id}"),
        None => file.clone(),
    }
}

fn split_place(name: &str) -> (&str, Option<&str>) {
    match name.split_once('#') {
        Some((file, id)) => (file, Some(id).filter(|id| !id.is_empty())),
        None => (name, None),
    }
}

/// The address a link of a book leads to outside it: a web page, or someone's mail. (MuPDF
/// takes an address without `//` for a file beside the one the link is in.)
fn external(uri: &str) -> Option<String> {
    let lower = uri.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(uri.to_owned());
    }
    let at = lower.find("mailto:")?;
    (at == 0 || lower.as_bytes()[at - 1] == b'/').then(|| uri[at..].to_owned())
}

fn page_number(page: usize) -> Result<i32> {
    i32::try_from(page).map_err(|_| Error::PageOutOfRange(page))
}

/// `[page /XYZ null y null]`: the page with `y` at the top of the window, the zoom as it
/// is.
fn dest(pdf: &PdfDocument, (page, y): Spot) -> Result<PdfObject> {
    let mut dest = pdf.new_array_with_capacity(5)?;
    dest.array_push(pdf.find_page(page_number(page)?)?)?;
    dest.array_push(PdfObject::new_name("XYZ")?)?;
    dest.array_push(PdfObject::new_null())?;
    dest.array_push(PdfObject::new_real(y)?)?;
    dest.array_push(PdfObject::new_null())?;
    Ok(dest)
}

/// Writes who wrote the book, its title and its language into the document.
fn describe(pdf: &mut PdfDocument, book: &Book) -> Result<()> {
    if book.title.is_some() || !book.authors.is_empty() {
        let mut info = pdf.new_dict()?;
        if let Some(title) = &book.title {
            info.dict_put("Title", text_string(pdf, title)?)?;
        }
        if !book.authors.is_empty() {
            info.dict_put("Author", text_string(pdf, &book.authors.join("; "))?)?;
        }
        let info = pdf.add_object(&info)?;
        pdf.trailer()?.dict_put("Info", info)?;
    }
    if let Some(language) = &book.language {
        pdf.catalog()?
            .dict_put("Lang", text_string(pdf, language)?)?;
    }
    Ok(())
}

/// A language as documents name it ("ru", "en-US"), if `name` is one.
fn language(name: &str) -> Option<String> {
    let name = name.trim().replace('_', "-");
    let first = name.split('-').next().unwrap_or("");
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    ((2..=3).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_alphabetic())
        && plain
        && !first.eq_ignore_ascii_case("und"))
    .then_some(name)
}

/// `data` if it is a picture Lectrix can put on the cover.
fn cover_picture(data: Vec<u8>) -> Option<Vec<u8>> {
    matches!(picture::page_count(&data), Ok(Some(1..))).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_is_kept_within_reason() {
        let layout = Layout {
            width: 10.0,
            height: f32::NAN,
            margin: 500.0,
            text_size: 1.0,
        }
        .sane();
        assert_eq!((layout.width, layout.height), (72.0, 595.0));
        assert_eq!((layout.margin, layout.text_size), (24.0, 6.0));
    }

    #[test]
    fn links_out_of_the_book_are_told_from_places_in_it() {
        assert_eq!(external("http://a.b/c").as_deref(), Some("http://a.b/c"));
        assert_eq!(
            external("OPS/mailto:a@b.c").as_deref(),
            Some("mailto:a@b.c")
        );
        assert_eq!(external("OPS/a.xhtml#b"), None);
        assert_eq!(external("OPS/notmailto:x"), None);
    }

    #[test]
    fn languages_are_recognised() {
        assert_eq!(language("en_US").as_deref(), Some("en-US"));
        assert_eq!(language(" ru ").as_deref(), Some("ru"));
        assert_eq!(language("und"), None);
        assert_eq!(language("UNKNOWN"), None);
    }
}
