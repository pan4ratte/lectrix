//! Fill & Sign (section 6.15, ADR 0045): items as Acrobat writes them read back, changed
//! with Acrobat's keys kept, and items Lectrix places of every kind written as Acrobat
//! writes them, one undo step each, read back after a save, in files qpdf passes.

mod common;

use common::{out_dir, qpdf_check, writing};
use mupdf::pdf::PdfDocument;
use pdf_core::annot::Rgb;
use pdf_core::fillsign::{
    FillSignEdit, Item, ItemKind, NewItem, SignatureImage, SignatureInk, Strokes, acrobat_hash,
};
use pdf_core::geometry::Rect;
use pdf_core::ops::Operation;
use pdf_core::save::{SaveKind, save_atomic};
use pdf_core::session::Session;
use pdf_core::testgen::{ACROBAT_FILL_SIGN_ITEMS, acrobat_fill_sign_document, flat_form_document};

fn save(doc: &PdfDocument, name: &str) -> std::path::PathBuf {
    let path = out_dir("fill_sign").join(name);
    writing(|| save_atomic(doc, SaveKind::Full, None, &path).unwrap());
    path
}

fn items(session: &Session) -> Vec<Item> {
    session.fill_sign_items().unwrap().0
}

fn op(edit: FillSignEdit) -> Operation {
    Operation::FillSign { edit }
}

fn new_item(kind: ItemKind, rect: Rect, size: f64) -> NewItem {
    NewItem {
        page: 0,
        kind,
        rect,
        text: String::new(),
        size,
        color: Rgb::BLACK,
        char_spacing: 0.0,
        detected: false,
        ink: None,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.05
}

/// The raw dictionary of object `id` in the file at `path`, as qpdf shows it.
fn raw(path: &std::path::Path, id: u32) -> String {
    let doc = PdfDocument::open(path.to_str().unwrap()).unwrap();
    let obj = doc.new_indirect(i32::try_from(id).unwrap(), 0).unwrap();
    obj.resolve().unwrap().unwrap().to_string()
}

#[test]
fn acrobats_items_are_read_back() {
    let path = save(&acrobat_fill_sign_document().unwrap(), "acrobat.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let found = items(&session);
    assert_eq!(found.len(), ACROBAT_FILL_SIGN_ITEMS.len(), "{found:#?}");
    // Each container's items in its order: all of `excludedFields`, then `fields`.
    let order: Vec<(&str, Option<String>)> = found
        .iter()
        .map(|i| (i.kind.subtype(), i.text.clone()))
        .collect();
    let mut expected: Vec<(&str, Option<String>)> = ACROBAT_FILL_SIGN_ITEMS
        .iter()
        .map(|(k, t)| (*k, t.map(str::to_owned)))
        .collect();
    // The orange text is in the second container.
    let orange = expected.remove(9);
    expected.push(orange);
    assert_eq!(order, expected);
    for item in &found {
        assert!(item.upright, "{item:?}");
    }

    let mark = &found[0];
    assert!(near(mark.size, 12.0), "{mark:?}");
    // Its box: from its baseline 0.325 em down to 1.04 em up, the page 792 high.
    assert!(
        near(mark.rect.x0, 96.9341) && near(mark.rect.y1, 792.0 - 701.922 + 3.9),
        "{mark:?}"
    );
    let comb = found
        .iter()
        .find(|i| i.text.as_deref() == Some("123456"))
        .unwrap();
    assert!(near(comb.char_spacing, 5.5793), "{comb:?}");
    let signature = found
        .iter()
        .find(|i| i.kind == ItemKind::Signature)
        .unwrap();
    assert!(
        near(signature.rect.width(), 41.1013) && near(signature.rect.height(), 45.7047),
        "{signature:?}"
    );
    let oval = found.iter().find(|i| i.kind == ItemKind::Oval).unwrap();
    assert!(near(oval.size, 3.0), "{oval:?}");
    let orange = found.last().unwrap();
    assert_eq!(
        orange.color,
        Rgb {
            r: 1.0,
            g: 0.439_209,
            b: 0.007_843_02
        }
    );
    assert!(near(orange.size, 9.0));
}

#[test]
fn acrobats_items_keep_their_keys_when_changed() {
    let path = save(
        &acrobat_fill_sign_document().unwrap(),
        "acrobat-changed.pdf",
    );
    let (session, _) = Session::open(&path, None).unwrap();
    let before = items(&session);
    let mark = before[0].clone();
    let cross = before[1].clone();
    let orange = before.last().unwrap().clone();

    // Moved: only its matrix changes.
    let to = Rect::new(
        mark.rect.x0 + 10.0,
        mark.rect.y0 + 20.0,
        mark.rect.x1 + 10.0,
        mark.rect.y1 + 20.0,
    );
    session
        .apply(op(FillSignEdit::SetRects {
            rects: vec![(0, mark.id, to)],
            resize: false,
        }))
        .unwrap();
    // New text: drawn anew, its hash with it, Acrobat's other keys kept.
    let change = session
        .apply(op(FillSignEdit::SetText {
            page: 0,
            id: mark.id,
            text: "Mark Twain".into(),
        }))
        .unwrap();
    assert!(change.state.dirty);
    // Recoloured, in the container with optional content.
    session
        .apply(op(FillSignEdit::SetStyle {
            items: vec![(0, orange.id)],
            size: None,
            color: Some(Rgb {
                r: 0.0,
                g: 0.0,
                b: 1.0,
            }),
        }))
        .unwrap();
    session
        .apply(op(FillSignEdit::Delete {
            items: vec![(0, cross.id)],
        }))
        .unwrap();

    let after = items(&session);
    assert_eq!(after.len(), before.len() - 1);
    let mark_now = after.iter().find(|i| i.id == mark.id).unwrap();
    assert_eq!(mark_now.text.as_deref(), Some("Mark Twain"));
    assert!(
        near(mark_now.rect.x0, to.x0) && near(mark_now.rect.y0, to.y0),
        "{mark_now:?} {to:?}"
    );
    let orange_now = after.iter().find(|i| i.id == orange.id).unwrap();
    assert_eq!(orange_now.text.as_deref(), Some("An address in orange"));
    assert_eq!(orange_now.color.b, 1.0);

    let out = out_dir("fill_sign").join("acrobat-changed-saved.pdf");
    writing(|| {
        session
            .save(SaveKind::Incremental, Some(out.clone()))
            .unwrap()
    });
    qpdf_check(&out);
    let dict = raw(&out, mark.id);
    assert!(dict.contains("/DetectedField true"), "{dict}");
    assert!(
        dict.contains(&format!("/Text {}", acrobat_hash("Mark Twain"))),
        "{dict}"
    );
    let (reopened, _) = Session::open(&out, None).unwrap();
    assert_eq!(items(&reopened).len(), before.len() - 1);
}

#[test]
fn every_kind_is_placed_read_back_and_undone() {
    let path = save(&flat_form_document().unwrap(), "placed.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let image = SignatureImage {
        width: 4,
        height: 2,
        rgba: [10u8, 20, 120, 255].repeat(8),
    };
    let strokes = Strokes {
        width: 200.0,
        height: 80.0,
        pen: 3.0,
        lines: vec![
            vec![
                [10.0, 60.0],
                [40.0, 20.0],
                [80.0, 60.0],
                [120.0, 20.0],
                [190.0, 40.0],
            ],
            vec![[150.0, 70.0]],
        ],
    };
    let mut text = new_item(ItemKind::Text, Rect::new(100.0, 80.0, 100.0, 80.0), 12.0);
    text.text = "Jane Doe\nSecond line".into();
    let mut comb = new_item(ItemKind::Text, Rect::new(130.0, 250.0, 130.0, 250.0), 12.0);
    comb.text = "123456".into();
    comb.char_spacing = 6.8;
    comb.detected = true;
    let mut drawn = new_item(
        ItemKind::Signature,
        Rect::new(80.0, 460.0, 80.0, 490.0),
        0.0,
    );
    drawn.ink = Some(SignatureInk::Strokes(strokes));
    let mut picture = new_item(
        ItemKind::Signature,
        Rect::new(300.0, 460.0, 300.0, 480.0),
        0.0,
    );
    picture.ink = Some(SignatureInk::Image(image));
    let placed = vec![
        text,
        comb,
        new_item(ItemKind::Check, Rect::new(60.0, 292.0, 70.8, 302.8), 10.8),
        new_item(ItemKind::Cross, Rect::new(160.0, 292.0, 170.8, 302.8), 10.8),
        new_item(ItemKind::Dot, Rect::new(135.0, 324.0, 145.8, 334.8), 10.8),
        new_item(ItemKind::Line, Rect::new(60.0, 600.0, 300.0, 615.3), 3.0),
        new_item(ItemKind::Oval, Rect::new(250.0, 290.0, 312.0, 318.0), 2.0),
        drawn,
        picture,
    ];
    let mut ids = Vec::new();
    for item in &placed {
        let change = session
            .apply(op(FillSignEdit::Add {
                item: item.clone(),
                initials: false,
            }))
            .unwrap();
        ids.push(change.created.expect("the item's id"));
    }
    let found = items(&session);
    assert_eq!(found.len(), placed.len());
    for (item, id) in placed.iter().zip(&ids) {
        let got = found.iter().find(|i| i.id == *id).unwrap();
        assert_eq!(got.kind, item.kind);
        assert!(got.upright);
        // Placed by its top-left corner.
        assert!(
            near(got.rect.x0, item.rect.x0) && near(got.rect.y0, item.rect.y0),
            "{got:?} {item:?}"
        );
        if item.kind == ItemKind::Text {
            assert_eq!(got.text.as_deref(), Some(item.text.as_str()));
            assert!(near(got.size, item.size));
            assert!(near(got.char_spacing, item.char_spacing));
        }
        if item.kind.is_mark() {
            assert!(near(got.rect.width(), item.size), "{got:?}");
        }
    }
    let drawn = found.iter().find(|i| i.id == ids[7]).unwrap();
    // 200 × 80 drawn 30 high: 75 wide, and the pen's round ends.
    assert!((drawn.rect.height() - 30.0).abs() < 1.0, "{drawn:?}");
    assert!((drawn.rect.width() - 75.0).abs() < 1.5, "{drawn:?}");
    let picture = found.iter().find(|i| i.id == ids[8]).unwrap();
    assert!(
        near(picture.rect.width(), 40.0) && near(picture.rect.height(), 20.0),
        "{picture:?}"
    );

    // Each was one undo step (saving starts the history again, ADR 0003).
    for _ in &placed {
        session.undo().unwrap();
    }
    assert!(items(&session).is_empty());
    for _ in &placed {
        session.redo().unwrap();
    }
    assert_eq!(items(&session).len(), placed.len());

    let out = out_dir("fill_sign").join("placed-saved.pdf");
    writing(|| {
        session
            .save(SaveKind::Incremental, Some(out.clone()))
            .unwrap()
    });
    qpdf_check(&out);
    let dict = raw(&out, ids[1]);
    assert!(dict.contains("/CharSpacing 6.8"), "{dict}");
    assert!(dict.contains("/DetectedField true"), "{dict}");
    assert!(
        dict.contains(&format!("/Text {}", acrobat_hash("123456"))),
        "{dict}"
    );
    let text_dict = raw(&out, ids[0]);
    assert!(
        text_dict.contains("/AutoWidth true") && text_dict.contains("/Subtype/text"),
        "{text_dict}"
    );
}

#[test]
fn items_are_resized_restyled_and_kept_upright_on_turned_pages() {
    let doc = flat_form_document().unwrap();
    let mut page = doc.find_page(0).unwrap();
    page.dict_put("Rotate", mupdf::pdf::PdfObject::new_int(90).unwrap())
        .unwrap();
    let path = save(&doc, "turned.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let mut text = new_item(ItemKind::Text, Rect::new(50.0, 40.0, 50.0, 40.0), 10.0);
    text.text = "Upright".into();
    let id = session
        .apply(op(FillSignEdit::Add {
            item: text,
            initials: false,
        }))
        .unwrap()
        .created
        .unwrap();
    let check = session
        .apply(op(FillSignEdit::Add {
            item: new_item(ItemKind::Check, Rect::new(200.0, 100.0, 210.0, 110.0), 10.0),
            initials: false,
        }))
        .unwrap()
        .created
        .unwrap();
    let got = items(&session);
    let t = got.iter().find(|i| i.id == id).unwrap();
    assert!(t.upright, "{t:?}");
    assert!(near(t.rect.x0, 50.0) && near(t.rect.y0, 40.0), "{t:?}");

    // Twice as high: twice the font size, from the same corner.
    let r = t.rect;
    session
        .apply(op(FillSignEdit::SetRects {
            rects: vec![(
                0,
                id,
                Rect::new(r.x0, r.y0, r.x0 + r.width() * 2.0, r.y0 + r.height() * 2.0),
            )],
            resize: true,
        }))
        .unwrap();
    session
        .apply(op(FillSignEdit::SetStyle {
            items: vec![(0, check)],
            size: Some(20.0),
            color: None,
        }))
        .unwrap();
    let got = items(&session);
    let t = got.iter().find(|i| i.id == id).unwrap();
    assert!(
        near(t.size, 20.0) && near(t.rect.x0, 50.0) && near(t.rect.y0, 40.0),
        "{t:?}"
    );
    let c = got.iter().find(|i| i.id == check).unwrap();
    // A mark keeps its centre.
    assert!(
        near(c.rect.width(), 20.0) && near(c.rect.x0, 195.0),
        "{c:?}"
    );
    let out = out_dir("fill_sign").join("turned-saved.pdf");
    writing(|| session.save(SaveKind::Full, Some(out.clone())).unwrap());
    qpdf_check(&out);
}

#[test]
fn empty_text_deletes_and_bad_items_are_refused() {
    let path = save(&flat_form_document().unwrap(), "refused.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let mut text = new_item(ItemKind::Text, Rect::new(50.0, 40.0, 50.0, 40.0), 12.0);
    assert!(
        session
            .apply(op(FillSignEdit::Add {
                item: text.clone(),
                initials: false
            }))
            .is_err()
    );
    text.text = "x".into();
    text.size = 1000.0;
    assert!(
        session
            .apply(op(FillSignEdit::Add {
                item: text.clone(),
                initials: false
            }))
            .is_err()
    );
    text.size = 12.0;
    let id = session
        .apply(op(FillSignEdit::Add {
            item: text,
            initials: false,
        }))
        .unwrap()
        .created
        .unwrap();
    session
        .apply(op(FillSignEdit::SetText {
            page: 0,
            id,
            text: "  ".into(),
        }))
        .unwrap();
    assert!(items(&session).is_empty());
}
