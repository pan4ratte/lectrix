//! Moving and deleting pages (ADR 0018): the page tree changes where it must and nowhere
//! else, pages look the same in their new place, links and bookmarks follow them, labels
//! stay with the positions, and what led to deleted pages goes with them. And extracting
//! pages into a new file: they come as the document is now, with their labels and the
//! bookmarks and links among them, and the document is not changed.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::{
    assemble, objects_written_after, open, out_dir, qpdf_check, raw_object, sample_file, writing,
};
use mupdf::pdf::{PdfDocument, PdfObject};
use pdf_core::Error;
use pdf_core::crop::Margins;
use pdf_core::ops::{InsertSource, Operation};
use pdf_core::outline::{Bookmark, Outline, Target, lookup_dest};
use pdf_core::save::SaveKind;
use pdf_core::session::{ExtractStep, RecoveryWrite, Session};
use pdf_core::testgen::SampleSpec;

fn content(text: &str) -> String {
    let body = format!("BT /F1 24 Tf 20 150 Td ({text}) Tj ET");
    format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len())
}

/// "Book": six pages in two nodes. The first node turns its pages 90 degrees, the second
/// crops its pages to 200 x 200; the media box and the font come from the root. Labels
/// are i, ii, 1, 2, 3, 4. Page 1 links to page 4, to page 2 by name and to page 6; page 3
/// links to page 2; page 5 links to page 2 by its page number (as some producers write).
/// Page 2 has a sticky note, the field "Name" and one widget of the field "Shared", whose
/// other widget is on page 5. Bookmarks: "Part" (page 2) with "Two again" (page 2) and
/// "Four" (page 4) inside, "Two by name" and "Six". The structure tree has one element,
/// which is on page 2.
fn book() -> Vec<u8> {
    let page = |parent: u32, contents: u32, annots: &str| {
        format!("<< /Type /Page /Parent {parent} 0 R /Contents {contents} 0 R {annots} >>")
    };
    let link = |x: u32, target: &str| {
        format!(
            "<< /Type /Annot /Subtype /Link /Rect [{x} 10 {} 30] /Border [0 0 0] {target} >>",
            x + 40
        )
    };
    assemble(&[
        // 1
        "<< /Type /Catalog /Pages 2 0 R /Names << /Dests 3 0 R >> /StructTreeRoot 28 0 R /Outlines 30 0 R \
          /PageLabels << /Nums [0 << /S /r >> 2 << /S /D >>] >> \
          /AcroForm << /Fields [24 0 R 25 0 R] /DA (/Helv 0 Tf 0 g) /CO [24 0 R] >> >>"
            .into(),
        // 2
        "<< /Type /Pages /Kids [4 0 R 5 0 R] /Count 6 /MediaBox [0 0 300 400] \
          /Resources << /Font << /F1 29 0 R >> >> >>"
            .into(),
        // 3
        "<< /Names [(four) [9 0 R /Fit] (two) [7 0 R /Fit]] >>".into(),
        // 4-5: the two nodes
        "<< /Type /Pages /Parent 2 0 R /Kids [6 0 R 7 0 R 8 0 R] /Count 3 /Rotate 90 >>".into(),
        "<< /Type /Pages /Parent 2 0 R /Kids [9 0 R 10 0 R 11 0 R] /Count 3 /CropBox [0 0 200 200] >>".into(),
        // 6-11: pages
        page(4, 12, "/Annots [18 0 R 19 0 R 20 0 R]"),
        page(4, 13, "/Annots [22 0 R 24 0 R 26 0 R]"),
        page(4, 14, "/Annots [23 0 R]"),
        page(5, 15, ""),
        page(5, 16, "/Annots [21 0 R 27 0 R]"),
        page(5, 17, ""),
        // 12-17: contents
        content("Book 1"),
        content("Book 2"),
        content("Book 3"),
        content("Book 4"),
        content("Book 5"),
        content("Book 6"),
        // 18-20: links on page 1
        link(10, "/Dest [9 0 R /Fit]"),
        link(60, "/A << /S /GoTo /D (two) >>"),
        link(110, "/Dest [11 0 R /Fit]"),
        // 21: link on page 5, to page 2 by number
        link(10, "/Dest [1 /Fit]"),
        // 22: sticky note on page 2
        "<< /Type /Annot /Subtype /Text /Rect [20 300 40 320] /Contents (Note) /T (Ann) /P 7 0 R /NM (note-1) /F 4 >>".into(),
        // 23: link on page 3
        link(10, "/Dest [7 0 R /Fit]"),
        // 24: field "Name", its own widget, on page 2
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Name) /V (Ada) /Rect [20 100 200 120] /P 7 0 R /F 4 >>".into(),
        // 25-27: field "Shared" with a widget on page 2 and one on page 5
        "<< /FT /Tx /T (Shared) /Kids [26 0 R 27 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 25 0 R /Rect [20 150 200 170] /P 7 0 R /F 4 >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 25 0 R /Rect [20 150 200 170] /P 10 0 R /F 4 >>".into(),
        // 28: a structure tree with one paragraph, on page 2
        "<< /Type /StructTreeRoot /K [ << /Type /StructElem /S /P /P 28 0 R /Pg 7 0 R /K 0 >> ] >>".into(),
        // 29
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        // 30: outline
        "<< /Type /Outlines /First 31 0 R /Last 33 0 R /Count 3 >>".into(),
        // 31-33: top level
        "<< /Title (Part) /Parent 30 0 R /Next 32 0 R /First 34 0 R /Last 35 0 R /Count -2 /Dest [7 0 R /Fit] >>".into(),
        "<< /Title (Two by name) /Parent 30 0 R /Prev 31 0 R /Next 33 0 R /Dest (two) >>".into(),
        "<< /Title (Six) /Parent 30 0 R /Prev 32 0 R /Dest [11 0 R /Fit] >>".into(),
        // 34-35: inside "Part"
        "<< /Title (Two again) /Parent 31 0 R /Next 35 0 R /Dest [7 0 R /XYZ 0 400 null] >>".into(),
        "<< /Title (Four) /Parent 31 0 R /Prev 34 0 R /Dest [9 0 R /Fit] >>".into(),
    ])
}

fn book_file(dir: &Path) -> PathBuf {
    let path = dir.join("book.pdf");
    std::fs::write(&path, book()).unwrap();
    path
}

fn page_text(doc: &PdfDocument, page: i32) -> String {
    let page = doc.load_page(page).unwrap();
    page.to_text_page(mupdf::text_page::TextPageFlags::empty())
        .unwrap()
        .to_text()
        .unwrap()
}

/// The number each page shows ("Book 3" is 3), in document order.
fn order(doc: &PdfDocument) -> Vec<u32> {
    (0..doc.page_count().unwrap())
        .map(|p| {
            let text = page_text(doc, p);
            let digits: String = text.chars().filter(char::is_ascii_digit).collect();
            digits
                .parse()
                .unwrap_or_else(|_| panic!("page {p}: {text:?}"))
        })
        .collect()
}

fn annots(doc: &PdfDocument, page: i32) -> Vec<PdfObject> {
    match doc.find_page(page).unwrap().get_dict("Annots").unwrap() {
        Some(a) => (0..a.len().unwrap() as i32)
            .map(|i| a.get_array(i).unwrap().unwrap())
            .collect(),
        None => Vec::new(),
    }
}

/// The page a link leads to.
fn link_page(doc: &PdfDocument, item: &PdfObject) -> Option<i32> {
    let dest = match item.get_dict("Dest").unwrap() {
        Some(d) => d,
        None => item.get_dict("A").unwrap()?.get_dict("D").unwrap()?,
    };
    let array = if dest.is_array().unwrap() {
        dest
    } else {
        lookup_dest(doc, &dest.as_bytes().unwrap()).unwrap()?
    };
    Some(
        doc.lookup_page_number(&array.get_array(0).unwrap().unwrap())
            .unwrap(),
    )
}

/// Where the links on `page` lead, in the order of its annotations.
fn link_pages(doc: &PdfDocument, page: i32) -> Vec<Option<i32>> {
    annots(doc, page)
        .iter()
        .filter(|a| a.get_dict("Subtype").unwrap().unwrap().as_name().unwrap() == b"Link")
        .map(|a| link_page(doc, a))
        .collect()
}

fn sizes(session: &Session) -> Vec<(f32, f32, u16)> {
    session
        .info()
        .unwrap()
        .pages
        .iter()
        .map(|p| (p.width, p.height, p.rotation))
        .collect()
}

fn labels(session: &Session) -> Vec<String> {
    session.info().unwrap().labels.unwrap().labels
}

/// Title, target page and number of children of each bookmark.
fn titles(items: &[Bookmark]) -> Vec<(String, Option<usize>, usize)> {
    items
        .iter()
        .map(|b| {
            let page = match b.target {
                Target::Page { page, .. } => Some(page),
                _ => None,
            };
            (b.title.clone(), page, b.children.len())
        })
        .collect()
}

fn kids(doc: &PdfDocument, num: i32) -> Vec<i32> {
    let node = doc.new_indirect(num, 0).unwrap();
    let kids = node.get_dict("Kids").unwrap().unwrap();
    (0..kids.len().unwrap() as i32)
        .map(|i| kids.get_array(i).unwrap().unwrap().as_indirect().unwrap())
        .collect()
}

fn count(doc: &PdfDocument, num: i32) -> i32 {
    let node = doc.new_indirect(num, 0).unwrap();
    node.get_dict("Count").unwrap().unwrap().as_int().unwrap()
}

fn move_pages(pages: &[usize], to: usize) -> Operation {
    Operation::MovePages {
        pages: pages.to_vec(),
        to,
    }
}

const TURNED: (f32, f32, u16) = (400.0, 300.0, 90);
const CROPPED: (f32, f32, u16) = (200.0, 200.0, 0);

#[test]
fn moved_pages_look_the_same_and_links_follow_them() {
    let dir = out_dir("pages-move");
    let path = book_file(&dir);
    let (session, info) = Session::open(&path, None).unwrap();
    assert_eq!(info.pages.len(), 6);
    assert_eq!(
        sizes(&session),
        [TURNED, TURNED, TURNED, CROPPED, CROPPED, CROPPED]
    );

    // Pages 1 and 2 to between pages 5 and 6: out of the turned node, into the cropped one.
    let change = session.apply(move_pages(&[1, 0], 5)).unwrap();
    assert_eq!(change.state.undo_name.as_deref(), Some("Move pages"));
    assert_eq!(change.page_count, 6);
    assert_eq!(
        change.page_map,
        Some(vec![Some(2), Some(3), Some(4), Some(0), Some(1), Some(5)])
    );
    // They stay turned and are not cropped: what they inherited went with them.
    assert_eq!(
        sizes(&session),
        [TURNED, CROPPED, CROPPED, TURNED, TURNED, CROPPED]
    );
    // Labels belong to the positions, so none changed.
    assert_eq!(change.labels, None);
    assert_eq!(labels(&session), ["i", "ii", "1", "2", "3", "4"]);
    // Bookmarks lead to the same pages, which are elsewhere now.
    let outline = change.outline.unwrap();
    assert_eq!(
        titles(&outline.items),
        [
            ("Part".to_string(), Some(4), 2),
            ("Two by name".to_string(), Some(4), 0),
            ("Six".to_string(), Some(5), 0)
        ]
    );
    assert_eq!(change.deleted, None);

    let undone = session.undo().unwrap();
    assert_eq!(
        undone.page_map,
        Some(vec![Some(3), Some(4), Some(0), Some(1), Some(2), Some(5)])
    );
    assert_eq!(
        sizes(&session),
        [TURNED, TURNED, TURNED, CROPPED, CROPPED, CROPPED]
    );
    assert_eq!(session.redo().unwrap().page_count, 6);

    let out = dir.join("moved.pdf");
    writing(|| session.save(SaveKind::Incremental, Some(out.clone()))).unwrap();
    session.close();
    qpdf_check(&out);
    let doc = open(&out);
    assert_eq!(order(&doc), [3, 4, 5, 1, 2, 6]);
    // The first node keeps its one page; the second lists the moved ones before page 6.
    assert_eq!(kids(&doc, 4), [8]);
    assert_eq!(count(&doc, 4), 1);
    assert_eq!(kids(&doc, 5), [9, 10, 6, 7, 11]);
    assert_eq!(count(&doc, 5), 5);
    assert_eq!(count(&doc, 2), 6);
    // Page 1's links: to page 4, to page 2 by name, to page 6.
    assert_eq!(link_pages(&doc, 3), [Some(1), Some(4), Some(5)]);
    // Page 5's link named page 2 by its number; it leads to that page still.
    assert_eq!(link_pages(&doc, 2), [Some(4)]);
    // The sticky note went with its page.
    let note = annots(&doc, 4)
        .into_iter()
        .find(|a| a.get_dict("NM").unwrap().is_some())
        .unwrap();
    assert_eq!(
        doc.lookup_page_number(&note.get_dict("P").unwrap().unwrap())
            .unwrap(),
        4
    );
}

#[test]
fn moving_within_a_node_rewrites_only_its_kids() {
    let dir = out_dir("pages-move-within");
    let path = book_file(&dir);
    let original = std::fs::metadata(&path).unwrap().len() as usize;
    let (session, _) = Session::open(&path, None).unwrap();
    // Page 3 to the front: all within the first node.
    let change = session.apply(move_pages(&[2], 0)).unwrap();
    assert_eq!(change.state.undo_name.as_deref(), Some("Move page"));
    let out = dir.join("moved.pdf");
    writing(|| session.save(SaveKind::Incremental, Some(out.clone()))).unwrap();
    session.close();
    qpdf_check(&out);
    let bytes = std::fs::read(&out).unwrap();
    // The node, and the link that named a page by its number (now a reference). No page,
    // no other node, not the catalog.
    let written = objects_written_after(&bytes, original);
    assert_eq!(written.into_iter().collect::<Vec<_>>(), [4, 21]);
    assert!(raw_object(&bytes, 21).contains("7 0 R"));
    let doc = open(&out);
    assert_eq!(order(&doc), [3, 1, 2, 4, 5, 6]);
    assert_eq!(kids(&doc, 4), [8, 6, 7]);
}

#[test]
fn a_move_that_leaves_every_page_in_place_changes_nothing() {
    let dir = out_dir("pages-move-nothing");
    let path = book_file(&dir);
    let (session, info) = Session::open(&path, None).unwrap();
    let in_place: [(&[usize], usize); 4] = [
        (&[1, 2], 1),
        (&[1, 2], 2),
        (&[1, 2], 3),
        (&[0, 1, 2, 3, 4, 5], 4),
    ];
    for (pages, to) in in_place {
        let change = session.apply(move_pages(pages, to)).unwrap();
        assert_eq!(
            change.state.revision, info.state.revision,
            "{pages:?} to {to}"
        );
        assert!(!change.state.dirty);
        assert_eq!(change.page_map, None);
    }
    // Pages that are apart come together, in their order.
    let change = session.apply(move_pages(&[4, 0], 2)).unwrap();
    assert_eq!(
        change.page_map,
        Some(vec![Some(1), Some(0), Some(4), Some(2), Some(3), Some(5)])
    );
    session.close();
}

#[test]
fn a_node_left_without_pages_leaves_the_tree() {
    let dir = out_dir("pages-move-prune");
    let path = book_file(&dir);
    let (session, _) = Session::open(&path, None).unwrap();
    // Every page of the second node, to the front: into the first node, which turns its
    // pages. These were not turned, and must not be now.
    session.apply(move_pages(&[3, 4, 5], 0)).unwrap();
    assert_eq!(
        sizes(&session),
        [CROPPED, CROPPED, CROPPED, TURNED, TURNED, TURNED]
    );
    let out = dir.join("moved.pdf");
    writing(|| session.save(SaveKind::Incremental, Some(out.clone()))).unwrap();
    session.close();
    qpdf_check(&out);
    let doc = open(&out);
    assert_eq!(order(&doc), [4, 5, 6, 1, 2, 3]);
    assert_eq!(kids(&doc, 2), [4]);
    assert_eq!(kids(&doc, 4), [9, 10, 11, 6, 7, 8]);
    assert_eq!((count(&doc, 2), count(&doc, 4)), (6, 6));
    // A page that moved has its own media box and resources now, and no rotation.
    let moved = doc.find_page(0).unwrap();
    for key in ["MediaBox", "CropBox", "Resources"] {
        assert!(moved.get_dict(key).unwrap().is_some(), "{key}");
    }
    assert_eq!(
        moved.get_dict("Rotate").unwrap().unwrap().as_int().unwrap(),
        0
    );
    assert!(page_text(&doc, 0).contains("Book 4"));
}

#[test]
fn deleting_pages_takes_what_led_to_them() {
    let dir = out_dir("pages-delete");
    let path = book_file(&dir);
    let (session, _) = Session::open(&path, None).unwrap();

    // Pages 2 and 3.
    let change = session
        .apply(Operation::DeletePages { pages: vec![2, 1] })
        .unwrap();
    assert_eq!(change.state.undo_name.as_deref(), Some("Delete pages"));
    assert_eq!(change.page_count, 4);
    assert_eq!(
        change.page_map,
        Some(vec![Some(0), Some(3), Some(4), Some(5)])
    );
    let report = change.deleted.unwrap();
    assert_eq!(report.pages, 2);
    // Page 1's link by name and page 5's link by number (page 3's own link went with it).
    assert_eq!(report.links, 2);
    // "Two by name" and "Two again"; "Part" has "Four" inside and stays as a heading.
    assert_eq!(report.bookmarks, 2);
    // "Name"; "Shared" keeps its widget on page 5.
    assert_eq!(report.fields, 1);
    assert_eq!(sizes(&session), [TURNED, CROPPED, CROPPED, CROPPED]);
    // The body started on page 3 and starts on page 2 now: the numbering closes up.
    assert_eq!(labels(&session), ["i", "1", "2", "3"]);
    let outline = change.outline.unwrap();
    assert_eq!(
        titles(&outline.items),
        [
            ("Part".to_string(), None, 1),
            ("Six".to_string(), Some(3), 0)
        ]
    );
    assert_eq!(
        titles(&outline.items[0].children),
        [("Four".to_string(), Some(1), 0)]
    );
    assert_eq!(outline.items[0].target, Target::None);

    let undone = session.undo().unwrap();
    assert_eq!(undone.page_count, 6);
    assert_eq!(undone.deleted, None);
    assert_eq!(labels(&session), ["i", "ii", "1", "2", "3", "4"]);
    assert_eq!(titles(&undone.outline.unwrap().items).len(), 3);
    assert_eq!(session.redo().unwrap().page_count, 4);

    let out = dir.join("deleted.pdf");
    writing(|| session.save(SaveKind::Incremental, Some(out.clone()))).unwrap();
    qpdf_check(&out);
    let doc = open(&out);
    assert_eq!(order(&doc), [1, 4, 5, 6]);
    assert_eq!(kids(&doc, 4), [6]);
    assert_eq!((count(&doc, 2), count(&doc, 4), count(&doc, 5)), (4, 1, 3));
    // Page 1 keeps its links to pages 4 and 6; page 5 keeps the widget alone.
    assert_eq!(link_pages(&doc, 0), [Some(1), Some(3)]);
    assert!(link_pages(&doc, 2).is_empty());
    assert_eq!(annots(&doc, 2).len(), 1);
    // The name that led to page 2 is gone, the other stays.
    assert!(lookup_dest(&doc, b"two").unwrap().is_none());
    assert!(lookup_dest(&doc, b"four").unwrap().is_some());
    // The form: "Shared" with one widget, nothing in the calculation order.
    let form = doc
        .catalog()
        .unwrap()
        .get_dict("AcroForm")
        .unwrap()
        .unwrap();
    let fields = form.get_dict("Fields").unwrap().unwrap();
    assert_eq!(fields.len().unwrap(), 1);
    assert_eq!(
        fields.get_array(0).unwrap().unwrap().as_indirect().unwrap(),
        25
    );
    assert_eq!(kids(&doc, 25), [27]);
    assert_eq!(form.get_dict("CO").unwrap().unwrap().len().unwrap(), 0);
    // The deleted pages' objects hold nothing.
    for num in [7, 8] {
        let page = doc.new_indirect(num, 0).unwrap();
        assert_eq!(page.dict_len().unwrap(), 1, "object {num}");
    }

    // An optimized save leaves none of the deleted pages' content in the file, though the
    // structure tree still names page 2.
    let optimized = dir.join("optimized.pdf");
    writing(|| session.save(SaveKind::Optimized, Some(optimized.clone()))).unwrap();
    session.close();
    qpdf_check(&optimized);
    let doc = open(&optimized);
    assert_eq!(order(&doc), [1, 4, 5, 6]);
    let mut streams = Vec::new();
    for num in 1..doc.xref_len().unwrap() as i32 {
        let obj = doc.new_indirect(num, 0).unwrap();
        if obj.is_stream().unwrap_or(false) {
            streams.push(String::from_utf8_lossy(&obj.read_stream().unwrap()).into_owned());
        }
    }
    assert!(streams.iter().any(|s| s.contains("Book 4")));
    assert!(
        !streams
            .iter()
            .any(|s| s.contains("Book 2") || s.contains("Book 3"))
    );
}

#[test]
fn deleting_a_whole_label_range_drops_its_rule() {
    let dir = out_dir("pages-delete-labels");
    let path = book_file(&dir);
    let (session, _) = Session::open(&path, None).unwrap();
    // The front matter: the document is numbered 1, 2, 3, 4.
    let change = session
        .apply(Operation::DeletePages { pages: vec![0, 1] })
        .unwrap();
    assert_eq!(change.state.undo_name.as_deref(), Some("Delete pages"));
    assert_eq!(labels(&session), ["1", "2", "3", "4"]);
    let rules = session.info().unwrap().labels.unwrap().rules;
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].start_page, 0);
    // One page from the end changes no rule.
    let change = session
        .apply(Operation::DeletePages { pages: vec![3] })
        .unwrap();
    assert_eq!(change.state.undo_name.as_deref(), Some("Delete page"));
    assert_eq!(labels(&session), ["1", "2", "3"]);
    let out = dir.join("deleted.pdf");
    writing(|| session.save(SaveKind::Incremental, Some(out.clone()))).unwrap();
    session.close();
    qpdf_check(&out);
    assert_eq!(order(&open(&out)), [3, 4, 5]);
}

#[test]
fn a_document_keeps_at_least_one_page() {
    let dir = out_dir("pages-delete-all");
    let path = book_file(&dir);
    let (session, info) = Session::open(&path, None).unwrap();
    let all = Operation::DeletePages {
        pages: (0..6).collect(),
    };
    assert!(matches!(session.apply(all), Err(Error::InvalidArgument(_))));
    assert!(matches!(
        session.apply(Operation::DeletePages { pages: vec![6] }),
        Err(Error::PageOutOfRange(6))
    ));
    assert_eq!(session.info().unwrap().state.revision, info.state.revision);
    // All but one is fine.
    let change = session
        .apply(Operation::DeletePages {
            pages: (0..5).collect(),
        })
        .unwrap();
    assert_eq!(change.page_count, 1);
    assert_eq!(change.page_map, Some(vec![Some(5)]));
    session.close();
}

#[test]
fn a_page_listed_twice_is_not_rearranged() {
    let dir = out_dir("pages-damaged");
    let path = dir.join("twice.pdf");
    std::fs::write(
        &path,
        assemble(&[
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R 3 0 R 4 0 R] /Count 3 /MediaBox [0 0 300 400] >>".into(),
            "<< /Type /Page /Parent 2 0 R >>".into(),
            "<< /Type /Page /Parent 2 0 R >>".into(),
        ]),
    )
    .unwrap();
    let (session, info) = Session::open(&path, None).unwrap();
    assert_eq!(info.pages.len(), 3);
    assert!(matches!(
        session.apply(move_pages(&[2], 0)),
        Err(Error::DamagedPageTree)
    ));
    assert!(matches!(
        session.apply(Operation::DeletePages { pages: vec![0] }),
        Err(Error::DamagedPageTree)
    ));
    let after = session.info().unwrap();
    assert_eq!(after.pages.len(), 3);
    assert!(!after.state.dirty);
    session.close();
}

/// The bookmarks as reading the whole document gives them: from a recovery copy, which is
/// the document as it is now, with the same object numbers (`copy`), or from its file
/// when it has no unsaved changes.
fn bookmarks_read_afresh(session: &Session, file: &Path, copy: &Path) -> Outline {
    let written = writing(|| session.write_recovery(copy, None)).unwrap();
    let source = match written {
        RecoveryWrite::Written { .. } => copy,
        RecoveryWrite::Clean | RecoveryWrite::Unchanged => file,
    };
    let (fresh, info) = Session::open(source, None).unwrap();
    fresh.close();
    info.outline
}

/// The session reads the whole outline again only after a step that can have changed
/// anything in it. After the others it works out what the bookmarks show, which must be
/// what reading them again would give.
#[test]
fn bookmarks_are_kept_up_to_date_without_being_read_again() {
    let dir = out_dir("pages-outline-kept");
    let path = book_file(&dir);
    let (session, info) = Session::open(&path, None).unwrap();
    let place = |outline: &Outline| match outline.items[0].children[0].target {
        Target::Page { page, x, y, .. } => (page, x, y),
        ref other => panic!("{other:?}"),
    };
    // "Two again" names a point on page 2, which is turned 90 degrees.
    let at_first = place(&info.outline);
    let mut step = 0;
    let mut check = |what: &str, outline: Option<Outline>, changes: bool| {
        step += 1;
        let held = session.info().unwrap().outline;
        let copy = dir.join(format!("afresh-{step}.pdf"));
        let fresh = bookmarks_read_afresh(&session, &path, &copy);
        assert_eq!(held, fresh, "{what}");
        assert_eq!(outline.is_some(), changes, "{what}");
        if let Some(outline) = outline {
            assert_eq!(outline, fresh, "{what}");
        }
        held
    };

    // Turning page 2 moves the point its bookmark names, and no other bookmark.
    let turn = |page: usize| Operation::RotatePages {
        pages: vec![page],
        degrees: 90,
    };
    let change = session.apply(turn(1)).unwrap();
    let turned = check("page 2 turned", change.outline, true);
    assert_ne!(place(&turned), at_first);
    assert_eq!(place(&turned).0, 1);
    // No bookmark leads to page 5.
    let change = session.apply(turn(4)).unwrap();
    check("page 5 turned", change.outline, false);

    // Pages 1 and 2 to between pages 5 and 6: every bookmark's page has another number.
    let change = session.apply(move_pages(&[1, 0], 5)).unwrap();
    let moved = check("pages moved", change.outline, true);
    assert_eq!(
        titles(&moved.items),
        [
            ("Part".to_string(), Some(4), 2),
            ("Two by name".to_string(), Some(4), 0),
            ("Six".to_string(), Some(5), 0)
        ]
    );
    assert_eq!(place(&moved), (4, place(&turned).1, place(&turned).2));
    // The last two pages change places: only "Six" follows.
    let change = session.apply(move_pages(&[5], 4)).unwrap();
    let swapped = check("last pages swapped", change.outline, true);
    assert_eq!(titles(&swapped.items)[2].1, Some(4));
    assert_eq!(titles(&swapped.items)[0].1, Some(5));

    // Page labels and annotations are no part of a bookmark.
    let change = session
        .apply(Operation::SetPageLabels { rules: Vec::new() })
        .unwrap();
    check("labels removed", change.outline, false);

    // Back through every step, and forward again.
    for (what, changes) in [
        ("labels back", false),
        ("swap undone", true),
        ("move undone", true),
        ("page 5 turned back", false),
        ("page 2 turned back", true),
    ] {
        let change = session.undo().unwrap();
        check(what, change.outline, changes);
    }
    assert_eq!(session.info().unwrap().outline, info.outline);
    for (what, changes) in [
        ("page 2 turned again", true),
        ("page 5 turned again", false),
        ("moved again", true),
        ("swapped again", true),
    ] {
        let change = session.redo().unwrap();
        check(what, change.outline, changes);
    }
    assert_eq!(session.info().unwrap().outline, swapped);

    // Deleting pages takes bookmarks out: that is read from the document.
    let change = session
        .apply(Operation::DeletePages { pages: vec![5] })
        .unwrap();
    let deleted = check("page deleted", change.outline, true);
    assert_eq!(
        titles(&deleted.items),
        [
            ("Part".to_string(), None, 1),
            ("Six".to_string(), Some(4), 0)
        ]
    );
    let change = session.undo().unwrap();
    check("deletion undone", change.outline, true);
    session.close();
}

/// A destination written with a page number gets a reference in its place when pages
/// move, and a document gone through once is not gone through again. Undoing brings the
/// numbers back, and the next move has to find them.
#[test]
fn destinations_by_page_number_are_found_again_after_undo() {
    let dir = out_dir("pages-numbered-dests");
    let path = book_file(&dir);
    let (session, _) = Session::open(&path, None).unwrap();
    // The page the link on `page` leads to (page 5's link names page 2 by its number).
    let leads_to = |page: usize| -> usize {
        let (links, _) = session.page_links(page).unwrap();
        match links[0].target {
            Target::Page { page, .. } => page,
            ref other => panic!("{other:?}"),
        }
    };
    assert_eq!(leads_to(4), 1);

    // Page 3 to the front: 3 1 2 4 5 6. The link gets its reference.
    session.apply(move_pages(&[2], 0)).unwrap();
    assert_eq!(leads_to(4), 2);
    // Page 3 to the end: 1 2 4 5 6 3. Nothing is looked for now, and nothing needs to be.
    session.apply(move_pages(&[0], 6)).unwrap();
    assert_eq!(leads_to(3), 1);

    session.undo().unwrap();
    assert_eq!(leads_to(4), 2);
    session.undo().unwrap();
    assert_eq!(leads_to(4), 1);
    // The link is a number again. Page 1 to the end: 2 3 4 5 6 1.
    session.apply(move_pages(&[0], 6)).unwrap();
    assert_eq!(leads_to(3), 0);

    // Redone after an undo, the same.
    session.undo().unwrap();
    session.redo().unwrap();
    assert_eq!(leads_to(3), 0);
    session.apply(move_pages(&[5], 0)).unwrap();
    assert_eq!(leads_to(4), 1);

    // What was learned holds across a save: 2 1 3 4 5 6 after it.
    let out = dir.join("moved.pdf");
    writing(|| session.save(SaveKind::Incremental, Some(out.clone()))).unwrap();
    session.apply(move_pages(&[1], 0)).unwrap();
    assert_eq!(leads_to(4), 0);
    writing(|| session.save(SaveKind::Incremental, None)).unwrap();
    session.close();
    qpdf_check(&out);
    let doc = open(&out);
    assert_eq!(order(&doc), [2, 1, 3, 4, 5, 6]);
    assert_eq!(link_pages(&doc, 4), [Some(0)]);
}

#[test]
fn extracted_pages_come_as_the_document_is_now() {
    let dir = out_dir("pages-extract");
    let path = book_file(&dir);
    let original = std::fs::read(&path).unwrap();
    let (session, _) = Session::open(&path, None).unwrap();
    // An unsaved change: page 6 turned.
    session
        .apply(Operation::RotatePages {
            pages: vec![5],
            degrees: 90,
        })
        .unwrap();
    let before = session.info().unwrap().state;

    // Pages 6, 1 and 4, in that order.
    let out = dir.join("extract.pdf");
    let steps = Arc::new(Mutex::new(Vec::new()));
    let log = steps.clone();
    let report = writing(|| {
        session.extract(vec![5, 0, 3], &out, move |step| {
            log.lock().unwrap().push(step);
            true
        })
    })
    .unwrap();
    assert_eq!(report.pages, 3);
    // Page 1's link to page 2, and the two bookmarks that led there.
    assert_eq!(report.dropped_links, 1);
    assert_eq!(report.dropped_bookmarks, 2);
    assert_eq!(
        *steps.lock().unwrap(),
        [
            ExtractStep::Copying { done: 1, total: 3 },
            ExtractStep::Copying { done: 2, total: 3 },
            ExtractStep::Copying { done: 3, total: 3 },
            ExtractStep::Writing,
            ExtractStep::Replacing
        ]
    );
    // The document is as it was, and so is its file.
    assert_eq!(session.info().unwrap().state, before);
    assert_eq!(session.info().unwrap().pages.len(), 6);
    session.close();
    assert_eq!(std::fs::read(&path).unwrap(), original);

    qpdf_check(&out);
    let doc = open(&out);
    assert_eq!(order(&doc), [6, 1, 4]);
    // Page 1 keeps its links to pages 4 and 6, which are pages 3 and 1 here.
    assert_eq!(link_pages(&doc, 1), [Some(2), Some(0)]);
    assert!(lookup_dest(&doc, b"four").unwrap().is_some());
    assert!(lookup_dest(&doc, b"two").unwrap().is_none());
    // Not carried over: the structure tree.
    assert!(
        doc.catalog()
            .unwrap()
            .get_dict("StructTreeRoot")
            .unwrap()
            .is_none()
    );
    drop(doc);

    let (extract, info) = Session::open(&out, None).unwrap();
    // Each page looks as it did, page 6 with the turn that was not saved yet.
    assert_eq!(sizes(&extract), [(200.0, 200.0, 90), TURNED, CROPPED]);
    // Each keeps its label.
    assert_eq!(labels(&extract), ["4", "i", "2"]);
    // "Part" led to page 2, which stayed behind; "Four" inside it keeps it as a heading.
    assert_eq!(
        titles(&info.outline.items),
        [
            ("Part".to_string(), None, 1),
            ("Six".to_string(), Some(0), 0)
        ]
    );
    assert_eq!(
        titles(&info.outline.items[0].children),
        [("Four".to_string(), Some(2), 0)]
    );
    assert!(!info.state.dirty);
    extract.close();
}

#[test]
fn a_stopped_extraction_writes_nothing() {
    let dir = out_dir("pages-extract-stopped");
    let path = book_file(&dir);
    let (session, _) = Session::open(&path, None).unwrap();
    let out = dir.join("extract.pdf");
    // (The folder is kept between runs.)
    let _ = std::fs::remove_file(&out);
    // Stopped after the first page.
    let result = session.extract(vec![0, 1, 2], &out, |step| {
        step != ExtractStep::Copying { done: 1, total: 3 }
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(!out.exists());
    // Stopped once the file is written: a file of that name stays as it was.
    std::fs::write(&out, b"keep me").unwrap();
    let result = writing(|| session.extract(vec![0], &out, |step| step != ExtractStep::Replacing));
    assert!(matches!(result, Err(Error::Cancelled)));
    assert_eq!(std::fs::read(&out).unwrap(), b"keep me");
    let left: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        left.iter().all(|n| !n.ends_with(".lectrix-tmp")),
        "no temporary file left: {left:?}"
    );

    // What cannot be extracted: nothing, a page twice, a page that is not there, and
    // anything into the document's own file.
    for pages in [vec![], vec![1, 1], vec![6]] {
        assert!(
            session.extract(pages.clone(), &out, |_| true).is_err(),
            "{pages:?}"
        );
    }
    assert!(matches!(
        session.extract(vec![0], &path, |_| true),
        Err(Error::InvalidArgument(_))
    ));
    assert_eq!(std::fs::read(&out).unwrap(), b"keep me");
    session.close();
}

#[test]
fn pages_of_a_document_without_labels_get_none() {
    let dir = out_dir("pages-extract-plain");
    let path = sample_file(
        &dir,
        "plain.pdf",
        SampleSpec {
            pages: 5,
            ..SampleSpec::default()
        },
    );
    let (session, _) = Session::open(&path, None).unwrap();
    let out = dir.join("extract.pdf");
    let report = writing(|| session.extract(vec![3, 4], &out, |_| true)).unwrap();
    session.close();
    assert_eq!(report.pages, 2);
    qpdf_check(&out);
    let doc = open(&out);
    assert_eq!(doc.page_count().unwrap(), 2);
    assert!(
        doc.catalog()
            .unwrap()
            .get_dict("PageLabels")
            .unwrap()
            .is_none()
    );
}

#[test]
fn blank_pages_take_their_size_and_the_numbering_before_them() {
    let dir = out_dir("pages-blank");
    let path = book_file(&dir);
    let (session, _) = Session::open(&path, None).unwrap();
    const BLANK: (f32, f32, u16) = (595.0, 842.0, 0);

    // Two A4 pages before page 3, in the node that turns its pages: they stand upright.
    let change = session
        .apply(Operation::InsertBlankPages {
            at: 2,
            count: 2,
            width: 595.0,
            height: 842.0,
        })
        .unwrap();
    assert_eq!(
        change.state.undo_name.as_deref(),
        Some("Insert blank pages")
    );
    assert_eq!(change.page_count, 8);
    assert_eq!(
        change.page_map,
        Some(vec![
            Some(0),
            Some(1),
            None,
            None,
            Some(2),
            Some(3),
            Some(4),
            Some(5)
        ])
    );
    assert_eq!(
        sizes(&session),
        [
            TURNED, TURNED, BLANK, BLANK, TURNED, CROPPED, CROPPED, CROPPED
        ]
    );
    // They go on with the front matter's numbering; the body starts after them.
    assert_eq!(
        labels(&session),
        ["i", "ii", "iii", "iv", "1", "2", "3", "4"]
    );
    let outline = change.outline.unwrap();
    assert_eq!(
        titles(&outline.items),
        [
            ("Part".to_string(), Some(1), 2),
            ("Two by name".to_string(), Some(1), 0),
            ("Six".to_string(), Some(7), 0)
        ]
    );

    // And one at the end, of a custom size.
    let change = session
        .apply(Operation::InsertBlankPages {
            at: 8,
            count: 1,
            width: 100.0,
            height: 50.0,
        })
        .unwrap();
    assert_eq!(change.state.undo_name.as_deref(), Some("Insert blank page"));
    assert_eq!(sizes(&session)[8], (100.0, 50.0, 0));
    assert_eq!(labels(&session)[8], "5");

    let out = dir.join("blank.pdf");
    writing(|| session.save(SaveKind::Incremental, Some(out.clone()))).unwrap();
    qpdf_check(&out);
    let doc = open(&out);
    assert_eq!(doc.page_count().unwrap(), 9);
    for page in [2, 3, 8] {
        assert!(page_text(&doc, page).trim().is_empty(), "page {page}");
    }
    assert!(page_text(&doc, 4).contains("Book 3"));

    // What can't be inserted.
    let blank = |at, count, width| Operation::InsertBlankPages {
        at,
        count,
        width,
        height: 100.0,
    };
    for op in [blank(10, 1, 100.0), blank(0, 0, 100.0), blank(0, 1, 1.0)] {
        assert!(session.apply(op.clone()).is_err(), "{op:?}");
    }
    session.close();
}

/// Two pages of 500 x 250, "New 1" and "New 2"; the first has a comment and a link to the
/// second.
fn new_pages() -> Vec<u8> {
    assemble(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 500 250] \
          /Resources << /Font << /F1 9 0 R >> >> >>"
            .into(),
        "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [7 0 R 8 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 6 0 R >>".into(),
        content("New 1"),
        content("New 2"),
        "<< /Type /Annot /Subtype /Text /Rect [10 200 30 220] /Contents (Fresh) /T (Bo) /P 3 0 R /NM (fresh-1) /F 4 >>".into(),
        "<< /Type /Annot /Subtype /Link /Rect [10 10 50 30] /Border [0 0 0] /Dest [4 0 R /Fit] >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    ])
}

#[test]
fn replaced_pages_keep_their_place_and_what_leads_to_them() {
    let dir = out_dir("pages-replace");
    let path = book_file(&dir);
    let source = dir.join("new.pdf");
    std::fs::write(&source, new_pages()).unwrap();
    let (session, _) = Session::open(&path, None).unwrap();
    let replace = |pages: Vec<usize>, with: Vec<usize>| Operation::ReplacePages {
        pages,
        source: InsertSource {
            path: source.clone(),
            password: None,
            pages: with,
            picture: false,
        },
    };

    // Page 2 (turned by its node) and page 5 (cropped by its node).
    let change = session.apply(replace(vec![1, 4], vec![0, 1])).unwrap();
    assert_eq!(change.state.undo_name.as_deref(), Some("Replace pages"));
    assert_eq!(change.page_count, 6);
    assert_eq!(change.page_map, None);
    const NEW: (f32, f32, u16) = (500.0, 250.0, 0);
    assert_eq!(
        sizes(&session),
        [TURNED, NEW, TURNED, CROPPED, NEW, CROPPED]
    );
    assert_eq!(labels(&session), ["i", "ii", "1", "2", "3", "4"]);
    session.undo().unwrap();
    assert_eq!(
        sizes(&session),
        [TURNED, TURNED, TURNED, CROPPED, CROPPED, CROPPED]
    );
    session.redo().unwrap();
    assert_eq!(
        sizes(&session),
        [TURNED, NEW, TURNED, CROPPED, NEW, CROPPED]
    );

    let out = dir.join("replaced.pdf");
    writing(|| session.save(SaveKind::Incremental, Some(out.clone()))).unwrap();
    qpdf_check(&out);
    let doc = open(&out);
    assert_eq!(order(&doc), [1, 1, 3, 4, 2, 6]);
    assert!(page_text(&doc, 1).contains("New 1"));
    // Page 2 keeps its note and its widgets, and gains the new page's comment, not its link.
    let on_two = annots(&doc, 1);
    assert_eq!(on_two.len(), 4);
    let fresh = &on_two[3];
    assert_eq!(
        fresh.get_dict("NM").unwrap().unwrap().as_string().unwrap(),
        "fresh-1"
    );
    assert_eq!(
        fresh.get_dict("P").unwrap().unwrap().as_indirect().unwrap(),
        7
    );
    assert!(link_pages(&doc, 1).is_empty());
    // What led to the replaced pages still does: page 1's links, page 3's, the bookmarks.
    assert_eq!(link_pages(&doc, 0), [Some(3), Some(1), Some(5)]);
    assert_eq!(link_pages(&doc, 2), [Some(1)]);
    assert_eq!(link_pages(&doc, 4), [Some(1)]);
    assert!(lookup_dest(&doc, b"two").unwrap().is_some());
    // The pages made to copy the new ones from are gone.
    assert_eq!(doc.page_count().unwrap(), 6);

    // As many pages as it replaces, each once.
    for op in [
        replace(vec![1], vec![0, 1]),
        replace(vec![1, 1], vec![0, 1]),
        replace(vec![6], vec![0]),
        replace(vec![0], vec![2]),
    ] {
        assert!(session.apply(op.clone()).is_err(), "{op:?}");
    }
    session.close();
}

#[test]
fn cropped_pages_take_their_margins_as_they_show() {
    let dir = out_dir("pages-crop");
    let path = book_file(&dir);
    let (session, _) = Session::open(&path, None).unwrap();
    let margins = Margins {
        top: 10.0,
        right: 20.0,
        bottom: 30.0,
        left: 40.0,
    };

    // Page 1 is turned by its node, page 4 cropped by its: the margins are measured in
    // the MediaBox (300 x 400) as each shows it.
    let change = session
        .apply(Operation::CropPages {
            pages: vec![0, 3],
            margins,
        })
        .unwrap();
    assert_eq!(change.state.undo_name.as_deref(), Some("Crop pages"));
    assert_eq!(change.page_map, None);
    const TURNED_CROPPED: (f32, f32, u16) = (340.0, 260.0, 90);
    const MARGINS: (f32, f32, u16) = (240.0, 360.0, 0);
    let expected = [TURNED_CROPPED, TURNED, TURNED, MARGINS, CROPPED, CROPPED];
    assert_eq!(sizes(&session), expected);
    let view = session.crop_view(3, 150).unwrap();
    assert_eq!((view.width, view.height), (300.0, 400.0));
    assert_eq!(view.margins, margins);
    assert_eq!(view.image.width, 150);

    // No margins take away the crop page 5 has from its node; too large ones change nothing.
    session
        .apply(Operation::CropPages {
            pages: vec![4],
            margins: Margins::default(),
        })
        .unwrap();
    assert_eq!(sizes(&session)[4], (300.0, 400.0, 0));
    let too_much = Margins {
        top: 200.0,
        bottom: 199.0,
        ..Margins::default()
    };
    let err = session
        .apply(Operation::CropPages {
            pages: vec![2, 5],
            margins: too_much,
        })
        .unwrap_err();
    assert!(matches!(err, Error::CropLeavesNothing(2)), "{err}");
    session.undo().unwrap();
    assert_eq!(sizes(&session)[4], CROPPED);
    session.redo().unwrap();

    let out = dir.join("cropped.pdf");
    writing(|| session.save(SaveKind::Incremental, Some(out.clone()))).unwrap();
    qpdf_check(&out);
    session.close();
    let (saved, _) = Session::open(&out, None).unwrap();
    assert_eq!(
        sizes(&saved),
        [
            TURNED_CROPPED,
            TURNED,
            TURNED,
            MARGINS,
            (300.0, 400.0, 0),
            CROPPED
        ]
    );
    saved.close();
}

#[test]
fn a_split_by_size_writes_the_most_pages_that_fit() {
    let dir = out_dir("pages-split-size");
    let path = sample_file(
        &dir,
        "long.pdf",
        SampleSpec {
            pages: 40,
            ..SampleSpec::default()
        },
    );
    let (session, _) = Session::open(&path, None).unwrap();
    let whole = dir.join("whole.pdf");
    session
        .extract((0..40).collect(), &whole, |_| true)
        .unwrap();
    let limit = std::fs::metadata(&whole).unwrap().len() / 3;

    let (mut start, mut part) = (0, 0);
    while start < 40 {
        part += 1;
        let target = dir.join(format!("part {part}.pdf"));
        let written = session
            .extract_sized(start, limit, 5, &target, |_| true)
            .unwrap();
        assert!(!written.over);
        let size = std::fs::metadata(&target).unwrap().len();
        assert_eq!(size, written.size);
        assert!(size <= limit, "part {part}: {size} bytes");
        qpdf_check(&target);
        assert_eq!(
            open(&target).page_count().unwrap() as usize,
            written.end - start
        );
        if written.end < 40 {
            let more = dir.join("more.pdf");
            session
                .extract((start..=written.end).collect(), &more, |_| true)
                .unwrap();
            assert!(std::fs::metadata(&more).unwrap().len() > limit);
        }
        start = written.end;
    }
    assert!((3..=5).contains(&part), "{part} parts");

    // Stopped: nothing is written.
    let stopped = dir.join("stopped.pdf");
    let err = session
        .extract_sized(0, limit, 5, &stopped, |step| step != ExtractStep::Writing)
        .unwrap_err();
    assert!(matches!(err, Error::Cancelled));
    assert!(!stopped.exists());
    session.close();
}
