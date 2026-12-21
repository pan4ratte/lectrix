//! EPUB, versions 2 and 3: a zip of web pages with a package file that lists them.

use std::collections::{BTreeMap, HashSet};

use super::html::{Settings, pictures_and_text, prepare, scale_lengths};
use super::xml::{self, Element};
use super::{
    Book, Chapter, Entry, HYPHENS, Shown, Style, Target, cover_picture, damaged, language,
};
use crate::error::Result;
use crate::ffi::ebook::Zip;

const CONTAINER: &str = "META-INF/container.xml";
/// How much text a page with the cover's picture may have (a caption) and still be the
/// cover.
const COVER_TEXT: usize = 40;
/// How many of the first chapters may be the cover.
const COVER_CHAPTERS: usize = 3;

/// The file that names the package, and the folder everything is in (books zipped with
/// their folder).
pub(super) fn container(names: &[String]) -> Option<(&str, &str)> {
    names
        .iter()
        .filter_map(|n| n.strip_suffix(CONTAINER).map(|prefix| (n.as_str(), prefix)))
        .filter(|(_, prefix)| prefix.is_empty() || prefix.ends_with('/'))
        .min_by_key(|(_, prefix)| prefix.len())
}

/// The package itself, in a book whose container is missing.
pub(super) fn package_name(names: &[String]) -> Option<&str> {
    names
        .iter()
        .find(|n| n.to_ascii_lowercase().ends_with(".opf"))
        .map(String::as_str)
}

/// The book's files, found also when their names differ in case.
struct Files<'a> {
    zip: &'a Zip,
    lower: BTreeMap<String, &'a str>,
}

impl<'a> Files<'a> {
    fn new(zip: &'a Zip, names: &'a [String]) -> Files<'a> {
        Files {
            zip,
            lower: (names.iter())
                .map(|n| (n.to_lowercase(), n.as_str()))
                .collect(),
        }
    }

    fn read(&self, name: &str) -> Result<Option<Vec<u8>>> {
        match self.lower.get(&name.to_lowercase()) {
            Some(own) => self.zip.read(own),
            None => Ok(None),
        }
    }

    fn text(&self, name: &str) -> Result<Option<String>> {
        Ok(self.read(name)?.map(|data| xml::decode(&data)))
    }
}

/// How a font is disguised in a book: its first bytes mixed with the book's identifier, in
/// one of two ways. That is no protection, and every reader undoes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Disguise {
    Idpf,
    Adobe,
}

/// The files the book lists as encrypted, with a font's disguise, or `None` for a file that
/// is encrypted in earnest.
fn encrypted(zip: &Zip, prefix: &str) -> Result<Vec<(String, Option<Disguise>)>> {
    let Some(data) = zip.read(&format!("{prefix}META-INF/encryption.xml"))? else {
        return Ok(Vec::new());
    };
    let tree = xml::parse(&xml::decode(&data));
    let mut entries = Vec::new();
    tree.find_all("EncryptedData", &mut entries);
    Ok(entries
        .into_iter()
        .filter_map(|entry| {
            let uri = entry.find("CipherReference")?.attr("URI")?;
            let how = (entry.child("EncryptionMethod")).and_then(|m| m.attr("Algorithm"));
            let disguise = match how {
                Some("http://www.idpf.org/2008/embedding") => Some(Disguise::Idpf),
                Some("http://ns.adobe.com/pdf/enc#RC") => Some(Disguise::Adobe),
                _ => None,
            };
            let uri = xml::percent_decode(uri);
            Some((format!("{prefix}{}", uri.trim_start_matches('/')), disguise))
        })
        .collect())
}

fn is_font(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".ttf", ".otf", ".woff", ".woff2", ".ttc"]
        .iter()
        .any(|e| name.ends_with(e))
}

/// Whether the book can be read only with a key (Adobe's, Apple's or another's protection).
pub(super) fn is_protected(zip: &Zip, names: &[String]) -> Result<bool> {
    let prefix = container(names).map_or("", |(_, prefix)| prefix);
    Ok(encrypted(zip, prefix)?
        .iter()
        .any(|(name, disguise)| disguise.is_none() && !is_font(name)))
}

pub(super) fn read(zip: Zip, names: &[String], style: &Style) -> Result<Book> {
    let mut book = Book::default();
    let files = Files::new(&zip, names);
    let path =
        package_path(&files, names)?.ok_or_else(|| damaged("the EPUB has no package file"))?;
    let text = files
        .text(&path)?
        .ok_or_else(|| damaged("the EPUB's package file is missing"))?;
    let tree = xml::parse(&text);
    let package = Package::read(&tree, &path);
    read_about(&package, &mut book);
    read_chapters(&files, &package, style, &mut book)?;
    for name in names {
        if name.to_ascii_lowercase().ends_with(".css")
            && let Some(css) = files.text(name)?
        {
            let css = scale_lengths(&css, style.em).into_bytes();
            book.files.push((name.clone(), css));
        }
    }
    read_fonts(&files, names, &package, &mut book)?;
    book.contents = read_contents(&files, &package)?;
    read_cover(&files, &package, &mut book)?;
    book.zip = Some(zip);
    Ok(book)
}

fn package_path(files: &Files<'_>, names: &[String]) -> Result<Option<String>> {
    if let Some((name, prefix)) = container(names)
        && let Some(text) = files.text(name)?
    {
        let tree = xml::parse(&text);
        let mut roots = Vec::new();
        tree.find_all("rootfile", &mut roots);
        let path = roots
            .iter()
            .find(|r| r.attr("media-type") == Some("application/oebps-package+xml"))
            .or(roots.first())
            .and_then(|r| r.attr("full-path"));
        for path in path
            .iter()
            .flat_map(|p| [xml::percent_decode(p), (*p).into()])
        {
            let path = format!("{prefix}{}", path.trim_start_matches('/'));
            if files.lower.contains_key(&path.to_lowercase()) {
                return Ok(Some(path));
            }
        }
    }
    Ok(package_name(names).map(str::to_owned))
}

/// An item of the package's list of files.
struct Item {
    path: String,
    kind: String,
    properties: String,
}

/// The package file: what is in the book, in what order.
struct Package<'a> {
    metadata: Option<&'a Element>,
    items: BTreeMap<&'a str, Item>,
    /// The items to read, in order.
    spine: Vec<&'a str>,
    /// The item with the contents (EPUB 2).
    ncx: Option<&'a str>,
    /// The page the guide calls the cover (EPUB 2).
    guide_cover: Option<String>,
    identifier: Option<String>,
}

impl<'a> Package<'a> {
    fn read(tree: &'a Element, path: &str) -> Package<'a> {
        let package = tree.child("package").unwrap_or(tree);
        let metadata = package.child("metadata");
        let mut items = BTreeMap::new();
        for item in package.child("manifest").iter().flat_map(|m| m.elements()) {
            if let (Some(id), Some(href)) = (item.attr("id"), item.attr("href")) {
                items.insert(
                    id,
                    Item {
                        path: xml::resolve(path, href).0,
                        kind: item.attr("media-type").unwrap_or("").to_ascii_lowercase(),
                        properties: item.attr("properties").unwrap_or("").to_owned(),
                    },
                );
            }
        }
        let spine = package.child("spine");
        let mut identifiers = Vec::new();
        if let Some(metadata) = metadata {
            metadata.find_all("identifier", &mut identifiers);
        }
        let unique = package.attr("unique-identifier");
        let guide_cover = package.child("guide").and_then(|guide| {
            (guide.elements())
                .find(|r| {
                    r.attr("type")
                        .is_some_and(|t| t.eq_ignore_ascii_case("cover"))
                })
                .and_then(|r| r.attr("href"))
                .map(|href| xml::resolve(path, href).0)
        });
        Package {
            metadata,
            items,
            spine: (spine.iter())
                .flat_map(|s| s.elements())
                .filter_map(|i| i.attr("idref"))
                .collect(),
            ncx: spine.and_then(|s| s.attr("toc")),
            guide_cover,
            identifier: identifiers
                .iter()
                .find(|i| unique.is_some() && i.attr("id") == unique)
                .or(identifiers.first())
                .map(|i| i.text()),
        }
    }

    fn with_property(&self, property: &str) -> Option<&Item> {
        self.items
            .values()
            .find(|i| i.properties.split_whitespace().any(|p| p == property))
    }
}

fn read_about(package: &Package<'_>, book: &mut Book) {
    let Some(metadata) = package.metadata else {
        return;
    };
    let all = |name: &str| {
        let mut found = Vec::new();
        metadata.find_all(name, &mut found);
        found
    };
    book.title = (all("title").iter())
        .map(|t| t.text())
        .find(|t| !t.is_empty());
    for creator in all("creator") {
        let name = creator.text();
        let writes = creator.attr("role").is_none_or(|r| r == "aut");
        if writes && !name.is_empty() && !book.authors.contains(&name) {
            book.authors.push(name);
        }
    }
    book.language = (all("language").iter()).find_map(|l| language(&l.text()));
}

fn read_chapters(
    files: &Files<'_>,
    package: &Package<'_>,
    style: &Style,
    book: &mut Book,
) -> Result<()> {
    let language = book.language.clone();
    let settings = Settings {
        em: style.em,
        language: language.as_deref(),
        before: HYPHENS,
        after: &style.after,
    };
    let mut seen = HashSet::new();
    for id in &package.spine {
        let Some(item) = package.items.get(id) else {
            continue;
        };
        if item.kind.starts_with("image/") || !seen.insert(item.path.as_str()) {
            continue;
        }
        // (A chapter the book lists but doesn't have.)
        let Some(page) = files.text(&item.path)? else {
            continue;
        };
        let page = prepare(&page, &settings);
        let (pictures, text) = pictures_and_text(&page);
        book.chapters.push(Chapter {
            path: item.path.clone(),
            shown: if pictures.is_empty() && text == 0 {
                Shown::Blank
            } else {
                Shown::Pages
            },
        });
        book.files.push((item.path.clone(), page.into_bytes()));
    }
    Ok(())
}

/// Puts the disguised fonts in the book as they are.
fn read_fonts(
    files: &Files<'_>,
    names: &[String],
    package: &Package<'_>,
    book: &mut Book,
) -> Result<()> {
    let prefix = container(names).map_or("", |(_, prefix)| prefix);
    let Some(identifier) = &package.identifier else {
        return Ok(());
    };
    for (name, disguise) in encrypted(files.zip, prefix)? {
        if let Some(disguise) = disguise
            && let Some(mut font) = files.read(&name)?
            && undisguise(&mut font, disguise, identifier)
        {
            book.files.push((name, font));
        }
    }
    Ok(())
}

/// Undoes a font's disguise; false if the book's identifier can't be its key.
fn undisguise(font: &mut [u8], disguise: Disguise, identifier: &str) -> bool {
    let (key, len) = match disguise {
        Disguise::Idpf => {
            let plain: String = (identifier.chars())
                .filter(|c| !matches!(c, ' ' | '\t' | '\r' | '\n'))
                .collect();
            (sha1(plain.as_bytes()).to_vec(), 1040)
        }
        Disguise::Adobe => {
            let hex: Vec<u8> = identifier
                .trim_start_matches("urn:uuid:")
                .chars()
                .filter_map(|c| c.to_digit(16).map(|d| d as u8))
                .collect();
            if hex.len() != 32 {
                return false;
            }
            let key = hex
                .as_chunks::<2>()
                .0
                .iter()
                .map(|[a, b]| a * 16 + b)
                .collect();
            (key, 1024)
        }
    };
    for (i, b) in font.iter_mut().take(len).enumerate() {
        *b ^= key[i % key.len()];
    }
    true
}

/// SHA-1, which the EPUB standard's font disguise is made with (and nothing else here).
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend((data.len() as u64 * 8).to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (w, b) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *w = u32::from_be_bytes(*b);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.iter().enumerate() {
            let (f, k) = match i {
                0..20 => ((b & c) | (!b & d), 0x5A82_7999),
                20..40 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..60 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let next = (a.rotate_left(5))
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*w);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
        }
        for (h, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(v);
        }
    }
    let mut out = [0; 20];
    for (o, h) in out.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        *o = h.to_be_bytes();
    }
    out
}

/// The table of contents: EPUB 3's page of it, else EPUB 2's file.
fn read_contents(files: &Files<'_>, package: &Package<'_>) -> Result<Vec<Entry>> {
    if let Some(item) = package.with_property("nav")
        && let Some(text) = files.text(&item.path)?
    {
        let tree = xml::parse(&text);
        let mut navs = Vec::new();
        tree.find_all("nav", &mut navs);
        let nav = navs
            .iter()
            .find(|n| n.attr("type") == Some("toc"))
            .or(navs.first());
        if let Some(list) = nav.and_then(|n| n.find("ol")) {
            let entries = nav_entries(list, &item.path);
            if !entries.is_empty() {
                return Ok(entries);
            }
        }
    }
    let ncx = (package.ncx.and_then(|id| package.items.get(id))).or_else(|| {
        (package.items.values())
            .find(|i| i.kind == "application/x-dtbncx+xml" || i.path.ends_with(".ncx"))
    });
    if let Some(item) = ncx
        && let Some(text) = files.text(&item.path)?
        && let Some(map) = xml::parse(&text).find("navMap")
    {
        return Ok(ncx_entries(map, &item.path));
    }
    Ok(Vec::new())
}

fn nav_entries(list: &Element, path: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for item in list.elements().filter(|e| e.is("li")) {
        let label = item.elements().find(|e| !e.is("ol"));
        let link = label.and_then(|l| if l.is("a") { Some(l) } else { l.find("a") });
        push_entry(
            &mut out,
            label.map_or_else(String::new, |l| l.text()),
            link.and_then(|a| a.attr("href"))
                .map(|href| xml::resolve(path, href)),
            (item.child("ol")).map_or_else(Vec::new, |ol| nav_entries(ol, path)),
        );
    }
    out
}

fn ncx_entries(parent: &Element, path: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for point in parent.elements().filter(|e| e.is("navPoint")) {
        push_entry(
            &mut out,
            (point.child("navLabel")).map_or_else(String::new, |l| l.text()),
            (point.child("content"))
                .and_then(|c| c.attr("src"))
                .map(|src| xml::resolve(path, src)),
            ncx_entries(point, path),
        );
    }
    out
}

/// Adds an entry; one without a title gives its place to those under it.
fn push_entry(out: &mut Vec<Entry>, title: String, target: Option<Target>, children: Vec<Entry>) {
    if title.is_empty() {
        out.extend(children);
    } else {
        out.push(Entry {
            title,
            target,
            children,
        });
    }
}

/// Finds the cover's picture, and the chapter that shows it, which the cover stands for.
fn read_cover(files: &Files<'_>, package: &Package<'_>, book: &mut Book) -> Result<()> {
    // What the first chapters show, if it is one picture and hardly any text.
    let first: Vec<Option<String>> = (book.chapters.iter().take(COVER_CHAPTERS))
        .map(|chapter| {
            let page = book.files.iter().find(|(name, _)| *name == chapter.path)?;
            let (pictures, text) = pictures_and_text(std::str::from_utf8(&page.1).ok()?);
            match pictures.as_slice() {
                [picture] if text <= COVER_TEXT => Some(xml::resolve(&chapter.path, picture).0),
                _ => None,
            }
        })
        .collect();
    let named = (package.with_property("cover-image").map(|i| i.path.clone())).or_else(|| {
        let mut metas = Vec::new();
        package.metadata?.find_all("meta", &mut metas);
        let id = metas
            .iter()
            .find(|m| m.attr("name") == Some("cover"))?
            .attr("content")?;
        let item = package.items.get(id)?;
        item.kind.starts_with("image/").then(|| item.path.clone())
    });
    // The chapter the named picture is on; or a first chapter that is a picture alone, or
    // that the guide calls the cover, whatever picture is named (it may be a small copy).
    let on = (named.as_ref())
        .and_then(|named| {
            (first.iter()).position(|p| (p.as_ref()).is_some_and(|p| p.eq_ignore_ascii_case(named)))
        })
        .or_else(|| {
            (0..first.len()).find(|&i| {
                first[i].is_some()
                    && (i == 0 || Some(&book.chapters[i].path) == package.guide_cover.as_ref())
            })
        });
    let path = on.and_then(|i| first[i].clone()).or(named);
    if let Some(path) = path
        && let Some(cover) = files.read(&path)?.and_then(cover_picture)
    {
        book.cover = Some(cover);
        if let Some(i) = on {
            book.chapters[i].shown = Shown::AsCover;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_container_is_found_in_a_folder_too() {
        let names = |n: &[&str]| n.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            container(&names(&["Book/META-INF/container.xml", "Book/a.opf"])),
            Some(("Book/META-INF/container.xml", "Book/"))
        );
        assert_eq!(container(&names(&["XMETA-INF/container.xml"])), None);
        assert_eq!(package_name(&names(&["a/B.OPF"])), Some("a/B.OPF"));
    }

    #[test]
    fn fonts_lose_their_disguise() {
        assert_eq!(
            sha1(b"abc")[..8],
            [0xA9, 0x99, 0x3E, 0x36, 0x47, 0x06, 0x81, 0x6A]
        );
        let id = "urn:uuid:12345678-9abc-def0-1234-56789abcdef0";
        for disguise in [Disguise::Idpf, Disguise::Adobe] {
            let font: Vec<u8> = (0..2000u32).map(|i| i as u8).collect();
            let mut mixed = font.clone();
            assert!(undisguise(&mut mixed, disguise, id));
            assert_ne!(mixed[..1024], font[..1024]);
            assert_eq!(mixed[1040..], font[1040..]);
            assert!(undisguise(&mut mixed, disguise, id));
            assert_eq!(mixed, font);
        }
        assert!(!undisguise(&mut [0; 4], Disguise::Adobe, "isbn 123"));
    }

    #[test]
    fn contents_are_read_from_both_kinds() {
        let nav = xml::parse(
            "<nav epub:type='toc'><ol><li><a href='a.xhtml'>One</a><ol><li><a href='a.xhtml#x'>In\n \
             one</a></li></ol></li><li><span>Part</span><ol><li><a href='b.xhtml'>Two</a></li></ol>\
             </li></ol></nav>",
        );
        let entries = nav_entries(nav.find("ol").unwrap(), "OPS/nav.xhtml");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].target, Some(("OPS/a.xhtml".into(), None)));
        assert_eq!(entries[0].children[0].title, "In one");
        assert_eq!(entries[1].target, None);

        let ncx = xml::parse(
            "<navMap><navPoint><navLabel><text>One</text></navLabel><content src='a.xhtml#p'/>\
             <navPoint><navLabel><text/></navLabel><content src='b'/></navPoint></navPoint></navMap>",
        );
        let entries = ncx_entries(ncx.child("navMap").unwrap(), "toc.ncx");
        assert_eq!(
            entries[0].target,
            Some(("a.xhtml".into(), Some("p".into())))
        );
        assert!(entries[0].children.is_empty());
    }
}
