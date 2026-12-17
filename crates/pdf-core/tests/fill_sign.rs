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
        font: None,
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
            size: None,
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
            font: None,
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
            font: None,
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
            size: None,
        }))
        .unwrap();
    assert!(items(&session).is_empty());
}

#[test]
fn items_turn_round_their_centres_and_stay_turned_when_changed() {
    let doc = flat_form_document().unwrap();
    let mut page = doc.find_page(1).unwrap();
    page.dict_put("Rotate", mupdf::pdf::PdfObject::new_int(270).unwrap())
        .unwrap();
    let path = save(&doc, "rotate.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let add = |item: NewItem| {
        session
            .apply(op(FillSignEdit::Add {
                item,
                initials: false,
            }))
            .unwrap()
            .created
            .unwrap()
    };
    let mut text = new_item(ItemKind::Text, Rect::new(100.0, 100.0, 100.0, 100.0), 12.0);
    text.page = 1;
    text.text = "Turned".into();
    let id = add(text);
    let mut line = new_item(ItemKind::Line, Rect::new(100.0, 300.0, 200.0, 310.2), 2.0);
    line.page = 1;
    let line = add(line);
    let before = items(&session);
    let t0 = before.iter().find(|i| i.id == id).unwrap().clone();
    assert!(
        t0.turnable && t0.angle == 0.0 && t0.frame == t0.rect,
        "{t0:?}"
    );

    session
        .apply(op(FillSignEdit::Rotate {
            items: vec![(1, id, 90.0), (1, line, -30.0)],
        }))
        .unwrap();
    let got = items(&session);
    let t = got.iter().find(|i| i.id == id).unwrap();
    assert!(near(t.angle, 90.0) && !t.upright && t.turnable, "{t:?}");
    // The same frame round the same centre; the box shown is the frame on its side.
    assert!(
        near(t.frame.x0, t0.frame.x0) && near(t.frame.y1, t0.frame.y1),
        "{t:?}"
    );
    assert!(near(t.rect.width(), t0.rect.height()), "{t:?}");
    assert_eq!(t.text.as_deref(), Some("Turned"));
    let l = got.iter().find(|i| i.id == line).unwrap();
    assert!(near(l.angle, -30.0) && near(l.size, 2.0), "{l:?}");

    // Retyped, resized and restyled, they keep their turn; the text where it starts.
    let start = t.rect;
    session
        .apply(op(FillSignEdit::SetText {
            page: 1,
            id,
            text: "Turned twice as long".into(),
            size: None,
        }))
        .unwrap();
    let f = l.frame;
    session
        .apply(op(FillSignEdit::SetRects {
            rects: vec![(1, line, Rect::new(f.x0, f.y0, f.x1 + 50.0, f.y1))],
            resize: true,
        }))
        .unwrap();
    session
        .apply(op(FillSignEdit::SetStyle {
            items: vec![(1, id)],
            size: Some(18.0),
            color: Some(Rgb {
                r: 0.0,
                g: 0.0,
                b: 1.0,
            }),
            font: None,
        }))
        .unwrap();
    let got = items(&session);
    let t = got.iter().find(|i| i.id == id).unwrap();
    assert!(near(t.angle, 90.0) && near(t.size, 18.0), "{t:?}");
    // Turned a quarter clockwise, the text's top-left corner is its box's top-right.
    assert!(
        near(t.rect.x1, start.x1) && near(t.rect.y0, start.y0),
        "{t:?} {start:?}"
    );
    let l = got.iter().find(|i| i.id == line).unwrap();
    assert!(
        near(l.angle, -30.0) && near(l.frame.width(), f.width() + 50.0),
        "{l:?}"
    );

    // Back upright.
    session
        .apply(op(FillSignEdit::Rotate {
            items: vec![(1, id, 0.0)],
        }))
        .unwrap();
    let t = items(&session).into_iter().find(|i| i.id == id).unwrap();
    assert!(t.upright && t.frame == t.rect, "{t:?}");
    let out = out_dir("fill_sign").join("rotate-saved.pdf");
    writing(|| session.save(SaveKind::Full, Some(out.clone())).unwrap());
    qpdf_check(&out);
}

#[test]
fn items_are_copied_and_pasted_into_another_document() {
    let from = save(&acrobat_fill_sign_document().unwrap(), "copy-from.pdf");
    let (source, _) = Session::open(&from, None).unwrap();
    let mut text = new_item(ItemKind::Text, Rect::new(60.0, 60.0, 60.0, 60.0), 12.0);
    text.text = "Copied".into();
    let mut signature = new_item(
        ItemKind::Signature,
        Rect::new(60.0, 100.0, 60.0, 130.0),
        0.0,
    );
    signature.ink = Some(SignatureInk::Image(SignatureImage {
        width: 4,
        height: 2,
        rgba: [10u8, 20, 120, 255].repeat(8),
    }));
    let mut ids = Vec::new();
    for item in [text, signature] {
        ids.push(
            source
                .apply(op(FillSignEdit::Add {
                    item,
                    initials: false,
                }))
                .unwrap()
                .created
                .unwrap(),
        );
    }
    source
        .apply(op(FillSignEdit::Rotate {
            items: vec![(0, ids[1], 45.0)],
        }))
        .unwrap();
    let originals: Vec<Item> = items(&source)
        .into_iter()
        .filter(|i| ids.contains(&i.id))
        .collect();
    let clip = source
        .copy_fill_sign(ids.iter().map(|&id| (0, id)).collect())
        .unwrap();
    assert_eq!(clip.items.len(), 2);
    assert_eq!(clip.items[0].text.as_deref(), Some("Copied"));
    let read = pdf_core::fillsign::read_clip(&clip.pdf).unwrap();
    assert_eq!(read.len(), 2);
    assert!(near(read[0].rect.x0, originals[0].rect.x0));
    assert!(
        pdf_core::fillsign::read_clip(b"not a clip")
            .unwrap()
            .is_empty()
    );

    // Into a page of another document that is turned, 10 points lower and to the right.
    let doc = flat_form_document().unwrap();
    let mut page = doc.find_page(1).unwrap();
    page.dict_put("Rotate", mupdf::pdf::PdfObject::new_int(90).unwrap())
        .unwrap();
    let to = save(&doc, "paste-to.pdf");
    let (target, _) = Session::open(&to, None).unwrap();
    let change = target
        .apply(op(FillSignEdit::Paste {
            page: 1,
            clip: clip.pdf.clone(),
            dx: 10.0,
            dy: 10.0,
        }))
        .unwrap();
    assert_eq!(change.created_widgets.len(), 2);
    assert_eq!(change.state.undo_name.as_deref(), Some("Paste 2 items"));
    let pasted = items(&target);
    assert_eq!(pasted.len(), 2);
    for (p, o) in pasted.iter().zip(&originals) {
        assert_eq!(p.page, 1);
        assert_eq!(p.kind, o.kind);
        assert!(near(p.angle, o.angle), "{p:?} {o:?}");
        assert!(
            near(p.rect.x0, o.rect.x0 + 10.0) && near(p.rect.y0, o.rect.y0 + 10.0),
            "{p:?} {o:?}"
        );
    }
    // Still text Lectrix can change.
    assert_eq!(pasted[0].text.as_deref(), Some("Copied"));
    target
        .apply(op(FillSignEdit::SetText {
            page: 1,
            id: pasted[0].id,
            text: "Pasted".into(),
            size: None,
        }))
        .unwrap();
    let out = out_dir("fill_sign").join("paste-saved.pdf");
    writing(|| target.save(SaveKind::Full, Some(out.clone())).unwrap());
    qpdf_check(&out);
    let (reopened, _) = Session::open(&out, None).unwrap();
    assert_eq!(items(&reopened).len(), 2);
}

#[test]
fn lines_to_write_on_are_found_whether_or_not_fields_are() {
    let path = save(&flat_form_document().unwrap(), "lines.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let (lines, _) = session.writing_lines(0).unwrap();
    let (found, _) = session.find_fields(0..1).unwrap();
    assert!(!lines.is_empty());
    // Each text field found on a line has a line to write on under it.
    for f in found.iter().filter(|f| f.comb.is_none() && !f.multiline) {
        let [x0, _, x1, y1] = f.rect;
        if lines
            .iter()
            .any(|l| l.x0 <= x0 + 1.0 && l.x1 >= x1 - 1.0 && (l.y - y1).abs() < 4.0)
        {
            return;
        }
    }
    panic!("no field sits on a line: {lines:?} {found:?}");
}

/// The Fill & Sign subtype of an XObject, if it has one.
fn fill_sign_subtype(obj: &mupdf::pdf::PdfObject) -> Option<String> {
    let info = obj.get_dict("ADBE_FillSign").ok()??;
    let subtype = info.get_dict("Subtype").ok()??;
    Some(String::from_utf8_lossy(&subtype.as_name().ok()?).into_owned())
}

/// The XObjects `obj`'s resources name, in their order.
fn xobjects_of(obj: &mupdf::pdf::PdfObject) -> Vec<mupdf::pdf::PdfObject> {
    let Some(names) = obj
        .get_dict("Resources")
        .unwrap()
        .and_then(|r| r.get_dict("XObject").unwrap())
    else {
        return Vec::new();
    };
    pdf_core::objects::dict_entries(&names)
        .unwrap()
        .into_iter()
        .map(|(_, v)| v)
        .collect()
}

/// The containers in the Fill & Sign container of `page` of the file at `path`, each with
/// the object numbers of its items, and whether it is drawn in Acrobat's optional content
/// group.
fn containers(path: &std::path::Path, page: i32) -> Vec<(String, Vec<u32>, bool)> {
    let doc = PdfDocument::open(path.to_str().unwrap()).unwrap();
    let page = doc.find_page(page).unwrap();
    let Some(container) = xobjects_of(&page)
        .into_iter()
        .find(|x| fill_sign_subtype(x).as_deref() == Some("page"))
    else {
        return Vec::new();
    };
    xobjects_of(&container)
        .into_iter()
        .map(|group| {
            let ids = xobjects_of(&group)
                .iter()
                .map(|item| u32::try_from(item.as_indirect().unwrap()).unwrap())
                .collect();
            let layer = group
                .get_dict("OC")
                .unwrap()
                .and_then(|oc| oc.get_dict("OCGs").unwrap())
                .and_then(|g| g.get_dict("Name").unwrap())
                .map(|n| n.as_string().unwrap());
            (
                fill_sign_subtype(&group).unwrap(),
                ids,
                layer.as_deref() == Some("Adobe Fill & Sign"),
            )
        })
        .collect()
}

#[test]
fn items_go_into_fields_until_a_signature_moves_them_out_as_acrobat_does() {
    let path = save(&flat_form_document().unwrap(), "containers.pdf");
    let add = |session: &Session, item: NewItem| -> u32 {
        session
            .apply(op(FillSignEdit::Add {
                item,
                initials: false,
            }))
            .unwrap()
            .created
            .unwrap()
    };
    let text = |x: f64, y: f64, s: &str| {
        let mut t = new_item(ItemKind::Text, Rect::new(x, y, x, y), 12.0);
        t.text = s.into();
        t
    };
    let mut signature = new_item(
        ItemKind::Signature,
        Rect::new(80.0, 460.0, 80.0, 490.0),
        0.0,
    );
    signature.ink = Some(SignatureInk::Strokes(Strokes {
        width: 100.0,
        height: 40.0,
        pen: 2.0,
        lines: vec![vec![[5.0, 30.0], [50.0, 5.0], [95.0, 30.0]]],
    }));

    // Text and marks go into `/fields`, in Acrobat's layer, which the catalog lists as on.
    let (session, _) = Session::open(&path, None).unwrap();
    let first = add(&session, text(100.0, 80.0, "First"));
    let check = add(
        &session,
        new_item(ItemKind::Check, Rect::new(60.0, 292.0, 70.8, 302.8), 10.8),
    );
    let out = out_dir("fill_sign").join("containers-fields.pdf");
    writing(|| {
        session
            .save(SaveKind::Incremental, Some(out.clone()))
            .unwrap()
    });
    qpdf_check(&out);
    assert_eq!(
        containers(&out, 0),
        vec![("fields".to_string(), vec![first, check], true)]
    );
    let doc = PdfDocument::open(out.to_str().unwrap()).unwrap();
    let properties = doc
        .catalog()
        .unwrap()
        .get_dict("OCProperties")
        .unwrap()
        .unwrap();
    let groups = properties.get_dict("OCGs").unwrap().unwrap();
    assert_eq!(groups.len().unwrap(), 1);
    let on = properties
        .get_dict("D")
        .unwrap()
        .unwrap()
        .get_dict("ON")
        .unwrap()
        .unwrap();
    assert_eq!(
        on.get_array(0).unwrap().unwrap().as_indirect().unwrap(),
        groups.get_array(0).unwrap().unwrap().as_indirect().unwrap()
    );

    // A signature moves them all into `/excludedFields`, and what follows goes there too,
    // until the document is saved; then `/fields` again, in the same layer.
    let signed = add(&session, signature.clone());
    let after = add(&session, text(100.0, 120.0, "After"));
    let out = out_dir("fill_sign").join("containers-signed.pdf");
    writing(|| {
        session
            .save(SaveKind::Incremental, Some(out.clone()))
            .unwrap()
    });
    qpdf_check(&out);
    assert_eq!(
        containers(&out, 0),
        vec![(
            "excludedFields".to_string(),
            vec![first, check, signed, after],
            false
        )]
    );
    let next = add(&session, text(100.0, 160.0, "Next time"));
    let out = out_dir("fill_sign").join("containers-next.pdf");
    writing(|| {
        session
            .save(SaveKind::Incremental, Some(out.clone()))
            .unwrap()
    });
    qpdf_check(&out);
    assert_eq!(
        containers(&out, 0),
        vec![
            (
                "excludedFields".to_string(),
                vec![first, check, signed, after],
                false
            ),
            ("fields".to_string(), vec![next], true),
        ]
    );
    let doc = PdfDocument::open(out.to_str().unwrap()).unwrap();
    let groups = doc
        .catalog()
        .unwrap()
        .get_dict("OCProperties")
        .unwrap()
        .unwrap()
        .get_dict("OCGs")
        .unwrap()
        .unwrap();
    assert_eq!(groups.len().unwrap(), 1, "Acrobat's layer is made once");
    // Where they are drawn didn't change.
    let (reopened, _) = Session::open(&out, None).unwrap();
    let moved = items(&reopened);
    let first_item = moved.iter().find(|i| i.id == first).unwrap();
    assert!(
        near(first_item.rect.x0, 100.0) && near(first_item.rect.y0, 80.0),
        "{first_item:?}"
    );

    // Undoing the signature undoes the move, and what is placed next goes into `/fields`.
    let (session, _) = Session::open(&path, None).unwrap();
    let first = add(&session, text(100.0, 80.0, "First"));
    add(&session, signature);
    session.undo().unwrap();
    let again = add(&session, text(100.0, 120.0, "Again"));
    let out = out_dir("fill_sign").join("containers-undone.pdf");
    writing(|| {
        session
            .save(SaveKind::Incremental, Some(out.clone()))
            .unwrap()
    });
    qpdf_check(&out);
    assert_eq!(
        containers(&out, 0),
        vec![("fields".to_string(), vec![first, again], true)]
    );
}

#[test]
fn items_being_dragged_are_drawn_off_the_page_and_alone() {
    use pdf_core::render::Part;
    let path = save(&flat_form_document().unwrap(), "lifted.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let dot = |x: f64, y: f64| {
        session
            .apply(op(FillSignEdit::Add {
                item: new_item(ItemKind::Dot, Rect::new(x, y, x + 24.0, y + 24.0), 24.0),
                initials: false,
            }))
            .unwrap()
            .created
            .unwrap()
    };
    let lifted = dot(300.0, 500.0);
    let kept = dot(400.0, 500.0);
    assert_ne!(lifted, kept);
    let pixel = |img: &pdf_core::render::RgbaImage, x: u32, y: u32| {
        let at = ((y * img.width + x) * 4) as usize;
        [
            img.data[at],
            img.data[at + 1],
            img.data[at + 2],
            img.data[at + 3],
        ]
    };
    let (whole, _) = session.render_part(0, 1.0, None, &[], Part::Whole).unwrap();
    assert!(pixel(&whole, 312, 512)[0] < 64, "the dot is drawn");
    assert!(pixel(&whole, 412, 512)[0] < 64, "the other dot is drawn");

    let (without, _) = session
        .render_part(0, 1.0, None, &[lifted], Part::WithoutFillSign)
        .unwrap();
    assert_eq!((without.width, without.height), (whole.width, whole.height));
    assert_eq!(
        pixel(&without, 312, 512),
        [255, 255, 255, 255],
        "lifted off"
    );
    assert_eq!(pixel(&without, 412, 512), pixel(&whole, 412, 512), "kept");

    let (alone, _) = session
        .render_part(0, 1.0, None, &[lifted], Part::FillSignAlone)
        .unwrap();
    assert_eq!((alone.width, alone.height), (whole.width, whole.height));
    assert_eq!(
        pixel(&alone, 312, 512),
        pixel(&whole, 312, 512),
        "drawn alone"
    );
    assert_eq!(pixel(&alone, 412, 512)[3], 0, "the other item is not");
    assert_eq!(pixel(&alone, 5, 5)[3], 0, "nor is the page");
}

#[test]
fn text_is_written_in_the_font_picked_and_keeps_it() {
    let path = save(&flat_form_document().unwrap(), "fonts.pdf");
    let (session, _) = Session::open(&path, None).unwrap();
    let mut text = new_item(ItemKind::Text, Rect::new(60.0, 60.0, 60.0, 60.0), 12.0);
    text.text = "In Times".into();
    text.font = Some("Times".into());
    let id = session
        .apply(op(FillSignEdit::Add {
            item: text,
            initials: false,
        }))
        .unwrap()
        .created
        .unwrap();
    let mut plain = new_item(ItemKind::Text, Rect::new(60.0, 100.0, 60.0, 100.0), 12.0);
    plain.text = "Plain".into();
    let plain = session
        .apply(op(FillSignEdit::Add {
            item: plain,
            initials: false,
        }))
        .unwrap()
        .created
        .unwrap();
    let font_of = |id: u32| {
        items(&session)
            .into_iter()
            .find(|i| i.id == id)
            .unwrap()
            .font
    };
    assert_eq!(font_of(id).as_deref(), Some("Times"));
    assert_eq!(font_of(plain).as_deref(), Some("Helvetica"));

    // An installed font, embedded; kept when the text is typed again.
    let families = pdf_core::fonts::fallback::text_families();
    if cfg!(windows) {
        assert!(families.iter().any(|f| f == "Arial"), "{families:?}");
    }
    let Some(family) = families.first().cloned() else {
        return;
    };
    let change = session
        .apply(op(FillSignEdit::SetStyle {
            items: vec![(0, id)],
            size: None,
            color: None,
            font: Some(family.clone()),
        }))
        .unwrap();
    assert_eq!(
        change.state.undo_name.as_deref(),
        Some("Change font of text")
    );
    assert_eq!(font_of(id).as_deref(), Some(family.as_str()));
    session
        .apply(op(FillSignEdit::SetText {
            page: 0,
            id,
            text: "Typed again".into(),
            size: None,
        }))
        .unwrap();
    let t = items(&session).into_iter().find(|i| i.id == id).unwrap();
    assert_eq!(t.text.as_deref(), Some("Typed again"));
    assert_eq!(t.font.as_deref(), Some(family.as_str()));
    // Only text takes a font.
    let check = session
        .apply(op(FillSignEdit::Add {
            item: new_item(ItemKind::Check, Rect::new(200.0, 200.0, 212.0, 212.0), 12.0),
            initials: false,
        }))
        .unwrap()
        .created
        .unwrap();
    session
        .apply(op(FillSignEdit::SetStyle {
            items: vec![(0, check)],
            size: None,
            color: None,
            font: Some("Times".into()),
        }))
        .unwrap();
    assert_eq!(font_of(check), None);
    let out = out_dir("fill_sign").join("fonts-saved.pdf");
    writing(|| session.save(SaveKind::Full, Some(out.clone())).unwrap());
    qpdf_check(&out);
}
