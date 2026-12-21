//! Create PDF's e-books (section 6.16, ADR 0048): EPUB, FictionBook and MOBI files laid out
//! on pages of the size, margins and type size asked for, with their cover as the first
//! page, their contents as bookmarks, their links as links, and what they say about
//! themselves; protected ones refused. The books are generated (`testgen::books`).

mod common;

use std::path::{Path, PathBuf};

use common::{open, out_dir, qpdf_check, writing};
use mupdf::TextPageFlags;
use mupdf::pdf::{PdfDocument, PdfObject};
use pdf_core::Error;
use pdf_core::create::{self, Layout, SourceKind};
use pdf_core::outline::{Bookmark, Target, read_bookmarks};
use pdf_core::testgen::books;

/// The book written at `dir/name`.
fn book(dir: &Path, name: &str, data: Vec<u8>) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, data).unwrap();
    path
}

/// The book at `path` made into a PDF beside it, checked by qpdf.
fn make(path: &Path, layout: Layout) -> PdfDocument {
    let out = path.with_extension("pdf");
    let pages = writing(|| create::write_ebook_pdf(path, layout, &out, &mut |_| true)).unwrap();
    qpdf_check(&out);
    let doc = open(&out);
    assert_eq!(doc.page_count().unwrap() as usize, pages);
    doc
}

fn text(doc: &PdfDocument, page: usize) -> String {
    (doc.load_page(page as i32).unwrap())
        .to_text_page(TextPageFlags::empty())
        .unwrap()
        .to_text()
        .unwrap()
}

/// The page that has `what` on it.
fn page_with(doc: &PdfDocument, what: &str) -> usize {
    (0..doc.page_count().unwrap() as usize)
        .find(|&p| text(doc, p).contains(what))
        .unwrap_or_else(|| panic!("no page has {what:?}"))
}

/// The bookmarks as "title > page", indented by level.
fn bookmarks(doc: &PdfDocument) -> Vec<String> {
    fn add(items: &[Bookmark], depth: usize, out: &mut Vec<String>) {
        for item in items {
            let page = match &item.target {
                Target::Page { page, .. } => page.to_string(),
                _ => "nowhere".into(),
            };
            out.push(format!("{}{} > {page}", " ".repeat(depth), item.title));
            add(&item.children, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    add(&read_bookmarks(doc).unwrap().items, 0, &mut out);
    out
}

/// The page's links: the page each leads to, or its address.
fn links(doc: &PdfDocument, page: usize) -> Vec<Result<usize, String>> {
    let page = doc.find_page(page as i32).unwrap();
    let Some(annots) = page.get_dict("Annots").unwrap() else {
        return Vec::new();
    };
    (0..annots.len().unwrap() as i32)
        .map(|i| {
            let link = annots.get_array(i).unwrap().unwrap();
            let string = |o: PdfObject| o.as_string().unwrap().to_owned();
            let name = link.get_dict("Subtype").unwrap().unwrap();
            assert_eq!(name.as_name().unwrap(), b"Link");
            match link.get_dict("Dest").unwrap() {
                Some(dest) => {
                    let to = dest.get_array(0).unwrap().unwrap().as_indirect().unwrap();
                    Ok((0..doc.page_count().unwrap())
                        .position(|p| doc.find_page(p).unwrap().as_indirect().unwrap() == to)
                        .unwrap())
                }
                None => {
                    let action = link.get_dict("A").unwrap().unwrap();
                    Err(string(action.get_dict("URI").unwrap().unwrap()))
                }
            }
        })
        .collect()
}

fn info(doc: &PdfDocument, key: &str) -> Option<String> {
    let info = doc.trailer().unwrap().get_dict("Info").unwrap()?;
    let value = info.get_dict(key).unwrap()?;
    Some(value.as_string_lossy().unwrap())
}

fn language(doc: &PdfDocument) -> Option<String> {
    let value = doc.catalog().unwrap().get_dict("Lang").unwrap()?;
    Some(value.as_string_lossy().unwrap())
}

/// The colour in the middle of a page.
fn middle(doc: &PdfDocument, page: usize) -> [u8; 3] {
    let list = pdf_core::render::display_list(doc, page).unwrap();
    let image = pdf_core::render::render_rgba(&list, 0.5, None).unwrap();
    let at = (image.height as usize / 2 * image.width as usize + image.width as usize / 2) * 4;
    [image.data[at], image.data[at + 1], image.data[at + 2]]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 12)
}

#[test]
fn an_epub_has_its_cover_contents_links_and_title() {
    let dir = out_dir("ebook-epub");
    let path = book(&dir, "book.epub", books::epub().unwrap());
    assert_eq!(create::source_kind(&path).unwrap(), SourceKind::Ebook);
    let doc = make(&path, Layout::default());

    assert_eq!(info(&doc, "Title").as_deref(), Some(books::TITLE));
    assert_eq!(info(&doc, "Author").as_deref(), Some(books::AUTHOR));
    assert_eq!(language(&doc).as_deref(), Some("en-GB"));

    // The cover fills the first page, and its page in the book does not follow it.
    assert!(near(middle(&doc, 0), [200, 60, 40]));
    assert!(text(&doc, 0).trim().is_empty());
    assert!(text(&doc, 1).contains("One: The Stairs"));

    let wick = page_with(&doc, "The Wick, paragraph 1.");
    let two = page_with(&doc, "Two: The Harbour");
    let notes = page_with(&doc, "It was lit first");
    assert!(wick > 1 && two > wick && notes > two);
    assert_eq!(
        bookmarks(&doc),
        [
            "One: The Stairs > 1".to_owned(),
            format!(" The Wick > {wick}"),
            format!("Two: The Harbour > {two}"),
            format!("Notes > {notes}"),
        ]
    );
    // The note, the web, the mail; the link to a chapter the book doesn't have is none.
    assert_eq!(
        links(&doc, 1),
        [
            Ok(notes),
            Err("https://example.com/lamps".to_owned()),
            Err("mailto:keeper@example.com".to_owned()),
        ]
    );
    assert_eq!(links(&doc, notes), [Ok(1)]);
}

#[test]
fn the_page_the_margins_and_the_type_size_are_those_asked_for() {
    let dir = out_dir("ebook-layout");
    let data = books::epub().unwrap();
    let usual = make(&book(&dir, "usual.epub", data.clone()), Layout::default());
    let layout = Layout {
        width: 612.0,
        height: 792.0,
        margin: 72.0,
        text_size: 22.0,
    };
    let large = make(&book(&dir, "large.epub", data), layout);
    for page in 0..large.page_count().unwrap() {
        let bounds = large.load_page(page).unwrap().bounds().unwrap();
        assert_eq!((bounds.x1, bounds.y1), (612.0, 792.0));
    }
    // The first line of a page of plain text: where it starts, and its letters' size. The
    // book gives its text's size in pixels, and a margin of its own.
    let first_line = |doc: &PdfDocument| {
        let page = page_with(doc, "One, paragraph 9.").max(2);
        let page = doc.load_page(page as i32).unwrap();
        let text = page.to_text_page(TextPageFlags::empty()).unwrap();
        let block = text.blocks().find(|b| b.lines().next().is_some()).unwrap();
        let line = block.lines().next().unwrap();
        let size = line.chars().next().unwrap().size();
        (line.bounds(), size)
    };
    let (line, size) = first_line(&large);
    assert!((size - 22.0).abs() < 0.1, "{size}");
    assert!(
        (line.x0 - 72.0).abs() < 30.0 && line.x1 <= 540.5,
        "{line:?}"
    );
    assert!((line.y0 - 72.0).abs() < 12.0, "{line:?}");
    let (line, size) = first_line(&usual);
    assert!((size - 11.0).abs() < 0.1, "{size}");
    assert!(line.x0 >= 42.0 && line.y0 >= 40.0, "{line:?}");
}

#[test]
fn a_fictionbook_is_set_as_a_printed_book() {
    let dir = out_dir("ebook-fb2");
    let data = books::fb2().unwrap();
    // As it is, and in a zip, as they are often kept.
    let zipped = books::zip(&[("book.fb2", &data)]);
    for (name, data) in [("book.fb2", data), ("zipped.fb2.zip", zipped)] {
        let path = book(&dir, name, data);
        assert_eq!(create::source_kind(&path).unwrap(), SourceKind::Ebook);
        let doc = make(&path, Layout::default());
        assert_eq!(info(&doc, "Title").as_deref(), Some("Смотритель маяка"));
        assert_eq!(info(&doc, "Author").as_deref(), Some("Ада Примерова"));
        assert_eq!(language(&doc).as_deref(), Some("ru"));
        assert!(near(middle(&doc, 0), [40, 60, 200]));
        // The title page, then part one with its first chapter under it.
        assert!(text(&doc, 1).contains("Свет виден издалека"));
        let first = text(&doc, 2);
        assert!(first.contains("Часть первая") && first.contains("Лестница, абзац 1."));
        let harbour = page_with(&doc, "Гавань, абзац 1.");
        let second = page_with(&doc, "Часть вторая, абзац 1.");
        let notes = page_with(&doc, "Его зажгли впервые");
        assert_eq!(
            bookmarks(&doc),
            [
                "Часть первая > 2".to_owned(),
                " Лестница > 2".to_owned(),
                format!(" Гавань > {harbour}"),
                format!("Часть вторая > {second}"),
                format!("Примечания > {notes}"),
            ]
        );
        assert_eq!(links(&doc, 2), [Ok(notes)]);
    }
}

#[test]
fn a_mobi_has_the_contents_links_and_cover_mupdf_does_not_read() {
    let dir = out_dir("ebook-mobi");
    let path = book(&dir, "book.mobi", books::mobi().unwrap());
    assert_eq!(create::source_kind(&path).unwrap(), SourceKind::Ebook);
    let doc = make(&path, Layout::default());
    assert_eq!(info(&doc, "Title").as_deref(), Some(books::TITLE));
    assert_eq!(info(&doc, "Author").as_deref(), Some(books::AUTHOR));
    assert!(near(middle(&doc, 0), [120, 40, 160]));
    let two = page_with(&doc, "Two: The Harbour");
    let notes = page_with(&doc, "It was lit first");
    assert_eq!(
        bookmarks(&doc),
        [
            "One: The Stairs > 1".to_owned(),
            format!("Two: The Harbour > {two}"),
            format!("Notes > {notes}"),
        ]
    );
    assert_eq!(
        links(&doc, 1),
        [Ok(notes), Err("https://example.com/lamps".to_owned())]
    );
    assert_eq!(links(&doc, notes), [Ok(1)]);
}

#[test]
fn words_are_divided_by_the_rules_of_the_books_language() {
    let dir = out_dir("ebook-hyphens");
    // Narrow columns, so that many words are divided.
    let layout = Layout {
        width: 200.0,
        height: 400.0,
        margin: 20.0,
        text_size: 14.0,
    };
    let doc = make(&book(&dir, "book.fb2", books::fb2().unwrap()), layout);
    let mut divided = Vec::new();
    for page in 0..doc.page_count().unwrap() as usize {
        let text = text(&doc, page);
        let lines: Vec<&str> = text.lines().collect();
        for pair in lines.windows(2) {
            if let Some(start) = pair[0].trim_end().strip_suffix(['-', '\u{ad}', '\u{2010}']) {
                // (The rest of the last word of a page is on the next one.)
                let Some(end) = pair[1].split_whitespace().next() else {
                    continue;
                };
                let start = start.split_whitespace().last().unwrap_or("").to_owned();
                divided.push(format!("{start}-{end}"));
            }
        }
    }
    divided.sort();
    divided.dedup();
    assert!(divided.len() > 5, "{divided:?}");
    // Where a Russian word may be divided: with a vowel on each side, not before ь, ъ, й or
    // ы, and never one or two letters alone on the next line.
    let vowel = |s: &str| {
        s.to_lowercase()
            .contains(['а', 'е', 'ё', 'и', 'о', 'у', 'ы', 'э', 'ю', 'я'])
    };
    for word in divided {
        let (start, end) = word.split_once('-').unwrap();
        let end = end.trim_end_matches(|c: char| !c.is_alphabetic());
        assert!(vowel(start) && vowel(end), "{word}");
        assert!(!end.starts_with(['ь', 'ъ', 'й', 'ы']), "{word}");
        assert!(end.chars().count() >= 3, "{word}");
    }
}

/// An EPUB of `pages`, a chapter each, and `files`.
fn plain_epub(pages: &[&str], files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut manifest, mut spine) = (String::new(), String::new());
    let mut all: Vec<(String, Vec<u8>)> = vec![(
        "META-INF/container.xml".into(),
        b"<container><rootfiles><rootfile full-path=\"book.opf\"/></rootfiles></container>".into(),
    )];
    for (i, body) in pages.iter().enumerate() {
        manifest += &format!(
            "<item id=\"c{i}\" href=\"c{i}.xhtml\" media-type=\"application/xhtml+xml\"/>"
        );
        spine += &format!("<itemref idref=\"c{i}\"/>");
        let page = format!(
            "<html xmlns=\"http://www.w3.org/1999/xhtml\"><head/><body>{body}</body></html>"
        );
        all.push((format!("c{i}.xhtml"), page.into_bytes()));
    }
    let package =
        format!("<package><manifest>{manifest}</manifest><spine>{spine}</spine></package>");
    all.push(("book.opf".into(), package.into_bytes()));
    all.extend(files.iter().map(|(n, d)| ((*n).to_owned(), d.to_vec())));
    let all: Vec<(&str, &[u8])> = all.iter().map(|(n, d)| (n.as_str(), &d[..])).collect();
    books::zip(&all)
}

/// Where on a page pixels near `color` are: the box around them, in points.
fn area(doc: &PdfDocument, page: usize, color: [u8; 3]) -> Option<[usize; 4]> {
    let list = pdf_core::render::display_list(doc, page).unwrap();
    let image = pdf_core::render::render_rgba(&list, 1.0, None).unwrap();
    let width = image.width as usize;
    let mut found: Option<[usize; 4]> = None;
    for (i, p) in image.data.as_chunks::<4>().0.iter().enumerate() {
        if near([p[0], p[1], p[2]], color) {
            let (x, y) = (i % width, i / width);
            let b = found.get_or_insert([x, y, x, y]);
            *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
    }
    found
}

#[test]
fn a_tall_picture_is_whole_on_one_page_inside_the_margins() {
    let dir = out_dir("ebook-pictures");
    let green = [40, 160, 80];
    let tall = books::picture(300, 1500, green).unwrap();
    let words = "<p>A few words of text.</p>".repeat(6);
    // On the first page under some text, further on, and as the start of a page.
    let page = format!(
        "{words}<p><img src=\"tall.jpg\"/></p>{words}<p><img src=\"tall.jpg\"/></p>\
         <p><img src=\"tall.jpg\"/></p>{words}"
    );
    let data = plain_epub(&[&page], &[("tall.jpg", &tall)]);
    let layout = Layout::default();
    let doc = make(&book(&dir, "book.epub", data), layout);
    let found: Vec<[usize; 4]> = (0..doc.page_count().unwrap() as usize)
        .filter_map(|p| area(&doc, p, green))
        .collect();
    assert_eq!(found.len(), 3, "{found:?}");
    let (margin, height) = (layout.margin as usize, layout.height as usize);
    for [_, top, _, bottom] in found {
        assert!(top + 1 >= margin && bottom <= height - margin + 1);
        // As tall as the page lets it be, not shrunk to what was left of one.
        assert!(bottom - top > height - 2 * margin - 20, "{top} to {bottom}");
    }
}

/// Letters neither the book nor MuPDF has a font for are drawn with an installed one, in
/// books laid out at the same time too.
#[test]
#[cfg(windows)]
fn letters_of_other_scripts_are_drawn() {
    // As the app does when it starts.
    pdf_core::fonts::install();
    let dir = out_dir("ebook-scripts");
    let words = [
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd}",
        "\u{645}\u{631}\u{62d}\u{628}\u{627}",
        "\u{1f04}\u{1fb3}\u{1fc6}",
        "\u{1e25}\u{1e6d}\u{1ebf}",
    ];
    let data = plain_epub(&words, &[]);
    // (Large, so that their strokes are black through and through.)
    let layout = Layout {
        text_size: 36.0,
        ..Layout::default()
    };
    let paths: Vec<PathBuf> = (0..4)
        .map(|i| book(&dir, &format!("book{i}.epub"), data.clone()))
        .collect();
    std::thread::scope(|s| {
        for path in &paths {
            s.spawn(|| {
                let out = path.with_extension("pdf");
                create::write_ebook_pdf(path, layout, &out, &mut |_| true).unwrap();
            });
        }
    });
    for path in &paths {
        let out = path.with_extension("pdf");
        qpdf_check(&out);
        let doc = open(&out);
        for (page, word) in words.iter().enumerate() {
            assert!(area(&doc, page, [0, 0, 0]).is_some(), "{word} is not drawn");
            let text = text(&doc, page);
            // (Arabic comes back in its joined forms, which readers search as the letters.)
            let joined = "\u{fee3}\u{feae}\u{fea3}\u{fe92}\u{fe8e}";
            assert!(
                word.chars().all(|c| text.contains(c)) || text.contains(joined),
                "{word}: {text:?}"
            );
        }
    }
}

#[test]
fn protected_damaged_and_stopped_books_leave_no_file() {
    let dir = out_dir("ebook-refused");
    let protected = book(&dir, "shop.epub", books::protected_epub().unwrap());
    assert_eq!(
        create::source_kind(&protected).unwrap(),
        SourceKind::ProtectedEbook
    );
    let out = dir.join("out.pdf");
    let write = |path: &Path, progress: &mut (dyn FnMut(f32) -> bool + Send)| {
        create::write_ebook_pdf(path, Layout::default(), &out, progress)
    };
    assert!(matches!(
        write(&protected, &mut |_| true),
        Err(Error::ProtectedBook)
    ));
    let empty = books::zip(&[
        ("META-INF/container.xml", b"<container/>"),
        ("a.opf", b"<package/>"),
    ]);
    let empty = book(&dir, "empty.epub", empty);
    assert!(matches!(
        write(&empty, &mut |_| true),
        Err(Error::DamagedBook(_))
    ));
    // How much is done only grows, and it stops when told to.
    let whole = book(&dir, "book.epub", books::epub().unwrap());
    let mut last = 0.0;
    let stopped = write(&whole, &mut |done| {
        assert!((last..=1.0).contains(&done));
        last = done;
        done < 0.5
    });
    assert!(matches!(stopped, Err(Error::Cancelled)));
    assert!(!out.exists());
    // A zip of something else is no book.
    let other = book(&dir, "other.zip", books::zip(&[("a.txt", b"hello")]));
    assert_eq!(create::source_kind(&other).unwrap(), SourceKind::Other);
}
