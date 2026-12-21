//! Create PDF (section 6.16, ADR 0047): pictures made into pages as Acrobat makes them (the
//! picture's own size at its stated resolution, 72 dpi when it states none; turned upright
//! by its EXIF orientation; JPEG, JPEG 2000 and fax data stored as they are, the rest
//! without loss), or fitted on paper; at a lower quality only ever smaller; and combined
//! with PDFs, a picture's pages continuing the numbering before them.
//!
//! The pictures in `tests/fixtures/pictures` are 96 × 64 pixels in four quadrants (red top
//! left, green top right, blue bottom left, yellow bottom right), so a render shows which
//! way up a page came out.

mod common;

use std::path::{Path, PathBuf};

use common::{assemble, open, out_dir, qpdf_check, writing};
use mupdf::pdf::{PdfDocument, PdfObject};
use mupdf::{Colorspace, Document, Pixmap};
use pdf_core::create::{self, PageSize, Paper, Quality, SourceKind};
use pdf_core::merge::{self, InsertLabels, InsertOptions, MergeOptions, MergeSource};
use pdf_core::ops::{InsertSource, Operation};
use pdf_core::outline::read_bookmarks;
use pdf_core::render::{RgbaImage, display_list, render_rgba};
use pdf_core::save::SaveKind;
use pdf_core::session::Session;

const RED: usize = 0;
const GREEN: usize = 1;
const BLUE: usize = 2;
const YELLOW: usize = 3;
const COLORS: [[u8; 3]; 4] = [[220, 30, 30], [30, 170, 60], [30, 60, 220], [240, 220, 30]];

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/pictures")
        .join(name)
}

/// The picture at `input` made into a PDF at `dir/name`, checked by qpdf.
fn make(input: &Path, size: PageSize, dir: &Path, name: &str) -> PdfDocument {
    let out = dir.join(name);
    writing(|| create::write_picture_pdf(input, size, &out)).unwrap();
    qpdf_check(&out);
    open(&out)
}

/// A page's MediaBox, as its width and height.
fn page_size(doc: &PdfDocument, page: i32) -> (f32, f32) {
    let page = doc.find_page(page).unwrap();
    let mb = page.get_dict("MediaBox").unwrap().unwrap();
    let n = |i| mb.get_array(i).unwrap().unwrap().as_float().unwrap();
    assert_eq!((n(0), n(1)), (0.0, 0.0));
    assert!(
        page.get_dict("Rotate").unwrap().is_none(),
        "pages are upright, unrotated"
    );
    (n(2), n(3))
}

fn assert_size(doc: &PdfDocument, page: i32, expected: (f32, f32)) {
    let (w, h) = page_size(doc, page);
    assert!(
        (w - expected.0).abs() < 0.01 && (h - expected.1).abs() < 0.01,
        "page {page}: {w} × {h}, expected {} × {}",
        expected.0,
        expected.1
    );
}

/// The page's one image XObject.
fn image(doc: &PdfDocument, page: i32) -> PdfObject {
    let xobjects = doc
        .find_page(page)
        .unwrap()
        .get_dict("Resources")
        .unwrap()
        .unwrap()
        .get_dict("XObject")
        .unwrap()
        .unwrap();
    assert_eq!(xobjects.dict_len().unwrap(), 1);
    xobjects.get_dict_val(0).unwrap().unwrap()
}

fn name(object: &PdfObject, key: &str) -> Option<String> {
    let value = object.get_dict(key).unwrap()?;
    Some(String::from_utf8(value.as_name().unwrap()).unwrap())
}

fn render(doc: &PdfDocument, page: usize, scale: f32) -> RgbaImage {
    let doc: &Document = doc;
    render_rgba(&display_list(doc, page).unwrap(), scale, None).unwrap()
}

/// Which of the four colours is nearest the pixel at (`fx`, `fy`) of the render (fractions
/// of its width and height).
fn color_at(image: &RgbaImage, fx: f32, fy: f32) -> usize {
    let x = (image.width as f32 * fx) as usize;
    let y = (image.height as f32 * fy) as usize;
    let i = (y * image.width as usize + x) * 4;
    let pixel = &image.data[i..i + 3];
    let distance = |c: &[u8; 3]| -> i32 {
        c.iter()
            .zip(pixel)
            .map(|(a, b)| (i32::from(*a) - i32::from(*b)).pow(2))
            .sum()
    };
    (0..4).min_by_key(|&i| distance(&COLORS[i])).unwrap()
}

/// The colours of the render's quadrants: top left, top right, bottom left, bottom right.
fn quadrants(image: &RgbaImage) -> [usize; 4] {
    [
        color_at(image, 0.25, 0.25),
        color_at(image, 0.75, 0.25),
        color_at(image, 0.25, 0.75),
        color_at(image, 0.75, 0.75),
    ]
}

/// The JPEG with an EXIF segment stating `orientation` put after its start.
fn with_orientation(jpeg: &[u8], orientation: u8) -> Vec<u8> {
    // A big-endian TIFF header, one IFD entry (Orientation, SHORT, 1), no next IFD.
    let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
    tiff.extend_from_slice(&[orientation, 0, 0, 0, 0, 0, 0]);
    let mut app1 = b"\xFF\xE1".to_vec();
    let length = u16::try_from(2 + 6 + tiff.len()).unwrap();
    app1.extend_from_slice(&length.to_be_bytes());
    app1.extend_from_slice(b"Exif\0\0");
    app1.extend_from_slice(&tiff);
    let mut out = jpeg[..2].to_vec();
    out.extend_from_slice(&app1);
    out.extend_from_slice(&jpeg[2..]);
    out
}

#[test]
fn a_picture_without_a_stated_resolution_is_72_dpi_and_one_with_one_keeps_it() {
    let dir = out_dir("create-resolution");
    for (file, size) in [
        ("quad.png", (96.0, 64.0)),
        ("quad.jpg", (96.0, 64.0)),
        ("quad.gif", (96.0, 64.0)),
        ("quad-144.png", (48.0, 32.0)),
        ("quad-144.jpg", (48.0, 32.0)),
        // Written at 96 dpi, as BMP writers do by default.
        ("quad.bmp", (72.0, 48.0)),
        ("quad-fax.tif", (34.56, 23.04)),
    ] {
        let doc = make(
            &fixture(file),
            PageSize::Picture,
            &dir,
            &format!("{file}.pdf"),
        );
        assert_eq!(doc.page_count().unwrap(), 1, "{file}");
        assert_size(&doc, 0, size);
        if file != "quad-fax.tif" {
            assert_eq!(
                quadrants(&render(&doc, 0, 4.0)),
                [RED, GREEN, BLUE, YELLOW],
                "{file}"
            );
        }
    }
}

#[test]
fn every_exif_orientation_comes_out_upright() {
    let dir = out_dir("create-orientation");
    let jpeg = std::fs::read(fixture("quad.jpg")).unwrap();
    // What each orientation shows, quadrant by quadrant (EXIF 2.32, tag 0x0112).
    let expected = [
        [RED, GREEN, BLUE, YELLOW],
        [GREEN, RED, YELLOW, BLUE],
        [YELLOW, BLUE, GREEN, RED],
        [BLUE, YELLOW, RED, GREEN],
        [RED, BLUE, GREEN, YELLOW],
        [BLUE, RED, YELLOW, GREEN],
        [YELLOW, GREEN, BLUE, RED],
        [GREEN, YELLOW, RED, BLUE],
    ];
    for (orientation, quads) in (1u8..=8).zip(expected) {
        let input = dir.join(format!("exif-{orientation}.jpg"));
        std::fs::write(&input, with_orientation(&jpeg, orientation)).unwrap();
        let doc = make(
            &input,
            PageSize::Picture,
            &dir,
            &format!("exif-{orientation}.pdf"),
        );
        let size = if orientation >= 5 {
            (64.0, 96.0)
        } else {
            (96.0, 64.0)
        };
        assert_size(&doc, 0, size);
        assert_eq!(
            quadrants(&render(&doc, 0, 4.0)),
            quads,
            "orientation {orientation}"
        );
        // Turned by the drawing, the JPEG data still stored as it is.
        let image = image(&doc, 0);
        assert_eq!(name(&image, "Filter").as_deref(), Some("DCTDecode"));
    }
}

#[test]
fn jpeg_data_is_stored_as_it_is_and_the_rest_without_loss() {
    let dir = out_dir("create-storage");
    let jpeg = std::fs::read(fixture("quad.jpg")).unwrap();
    let doc = make(&fixture("quad.jpg"), PageSize::Picture, &dir, "jpeg.pdf");
    let im = image(&doc, 0);
    assert_eq!(im.read_raw_stream().unwrap(), jpeg, "the file's own bytes");
    assert_eq!(name(&im, "ColorSpace").as_deref(), Some("DeviceRGB"));

    // CMYK as Adobe writes it: its inverted values say so in /Decode.
    let doc = make(
        &fixture("quad-cmyk.jpg"),
        PageSize::Picture,
        &dir,
        "cmyk.pdf",
    );
    let im = image(&doc, 0);
    assert_eq!(name(&im, "ColorSpace").as_deref(), Some("DeviceCMYK"));
    assert_eq!(name(&im, "Filter").as_deref(), Some("DCTDecode"));
    assert_eq!(quadrants(&render(&doc, 0, 4.0)), [RED, GREEN, BLUE, YELLOW]);

    // PNG decoded and stored with Flate: every pixel as it was.
    let doc = make(&fixture("quad.png"), PageSize::Picture, &dir, "png.pdf");
    let im = image(&doc, 0);
    assert_eq!(name(&im, "Filter").as_deref(), Some("FlateDecode"));
    let page = render(&doc, 0, 1.0);
    let at = |x: usize, y: usize| page.data[(y * 96 + x) * 4..(y * 96 + x) * 4 + 3].to_vec();
    assert_eq!(at(10, 10), COLORS[RED]);
    assert_eq!(at(90, 60), COLORS[YELLOW]);

    let doc = make(
        &fixture("quad-gray.png"),
        PageSize::Picture,
        &dir,
        "gray.pdf",
    );
    assert_eq!(
        name(&image(&doc, 0), "ColorSpace").as_deref(),
        Some("DeviceGray")
    );

    // Transparency becomes a soft mask.
    let doc = make(
        &fixture("quad-alpha.png"),
        PageSize::Picture,
        &dir,
        "alpha.pdf",
    );
    assert!(image(&doc, 0).get_dict("SMask").unwrap().is_some());

    // Fax data passes through, one bit a pixel.
    let doc = make(&fixture("quad-fax.tif"), PageSize::Picture, &dir, "fax.pdf");
    let im = image(&doc, 0);
    assert_eq!(name(&im, "Filter").as_deref(), Some("CCITTFaxDecode"));
    assert_eq!(
        im.get_dict("BitsPerComponent")
            .unwrap()
            .unwrap()
            .as_int()
            .unwrap(),
        1
    );

    // JPEG 2000 too.
    let jp2 = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/quadrants-1024.jp2");
    let doc = make(&jp2, PageSize::Picture, &dir, "jp2.pdf");
    assert_eq!(
        name(&image(&doc, 0), "Filter").as_deref(),
        Some("JPXDecode")
    );
}

#[test]
fn a_multi_page_tiff_makes_a_page_for_each_of_its_pictures() {
    let dir = out_dir("create-tiff");
    assert_eq!(
        create::source_kind(&fixture("pages.tif")).unwrap(),
        SourceKind::Picture { pages: 3 }
    );
    let doc = make(&fixture("pages.tif"), PageSize::Picture, &dir, "pages.pdf");
    assert_eq!(doc.page_count().unwrap(), 3);
    for (page, color) in [RED, GREEN, BLUE].into_iter().enumerate() {
        assert_size(&doc, page as i32, (60.0, 80.0));
        assert_eq!(
            color_at(&render(&doc, page, 1.0), 0.5, 0.5),
            color,
            "page {page}"
        );
    }
}

#[test]
fn fitted_on_paper_a_picture_is_centred_within_the_margins_on_paper_turned_its_way() {
    let dir = out_dir("create-paper");
    // A4, 36 pt margins: the landscape picture on landscape A4, as large as the margins
    // allow (its height decides: 595.28 - 72 = 523.28 pt, so 784.92 pt wide).
    let doc = make(
        &fixture("quad.png"),
        Paper::A4.page_size(36.0),
        &dir,
        "a4.pdf",
    );
    assert_size(&doc, 0, (841.89, 595.28));
    let page = render(&doc, 0, 0.5);
    // White in the margins, the picture's quadrants inside them.
    let white = |fx: f32, fy: f32| {
        let x = (page.width as f32 * fx) as usize;
        let y = (page.height as f32 * fy) as usize;
        let i = (y * page.width as usize + x) * 4;
        page.data[i..i + 3] == [255, 255, 255]
    };
    assert!(white(0.01, 0.5) && white(0.99, 0.5) && white(0.5, 0.02) && white(0.5, 0.98));
    assert_eq!(quadrants(&page), [RED, GREEN, BLUE, YELLOW]);

    // Turned by its orientation, it is a portrait picture: portrait paper.
    let jpeg = std::fs::read(fixture("quad.jpg")).unwrap();
    let input = dir.join("exif-6.jpg");
    std::fs::write(&input, with_orientation(&jpeg, 6)).unwrap();
    let doc = make(&input, Paper::Letter.page_size(0.0), &dir, "letter.pdf");
    assert_size(&doc, 0, (612.0, 792.0));
    assert_eq!(quadrants(&render(&doc, 0, 0.5))[0], BLUE);
}

#[test]
fn a_huge_picture_is_scaled_down_to_the_largest_page_a_pdf_allows() {
    let dir = out_dir("create-huge");
    // 30000 × 300 pixels at 1 dpi would be 2,160,000 pt wide.
    let mut pixmap = Pixmap::new_with_w_h(&Colorspace::device_gray(), 30000, 300, false).unwrap();
    pixmap.samples_mut().fill(128);
    pixmap.set_resolution(1, 1);
    let input = dir.join("huge.png");
    pixmap
        .save_as(input.to_str().unwrap(), mupdf::ImageFormat::PNG)
        .unwrap();
    let doc = make(&input, PageSize::Picture, &dir, "huge.pdf");
    let (w, h) = page_size(&doc, 0);
    assert!((w - 14400.0).abs() < 0.01, "{w}");
    assert!((h - 144.0).abs() < 0.01, "{h}");
}

#[test]
fn a_lower_quality_only_ever_makes_the_file_smaller() {
    let dir = out_dir("create-quality");
    // A 1200 × 900 gradient at 300 dpi: 288 × 216 pt.
    let mut pixmap = Pixmap::new_with_w_h(&Colorspace::device_rgb(), 1200, 900, false).unwrap();
    for (i, px) in pixmap.samples_mut().chunks_mut(3).enumerate() {
        let (x, y) = (i % 1200, i / 1200);
        px.copy_from_slice(&[
            (x * 255 / 1200) as u8,
            (y * 255 / 900) as u8,
            ((x + y) % 256) as u8,
        ]);
    }
    pixmap.set_resolution(300, 300);
    let input = dir.join("gradient.png");
    pixmap
        .save_as(input.to_str().unwrap(), mupdf::ImageFormat::PNG)
        .unwrap();
    let original = dir.join("original.pdf");
    writing(|| create::write_picture_pdf(&input, PageSize::Picture, &original)).unwrap();
    assert_size(&open(&original), 0, (288.0, 216.0));
    let original_size = std::fs::metadata(&original).unwrap().len();

    assert!(
        !create::apply_quality(
            &original,
            Quality::Original,
            &dir.join("unused.pdf"),
            &mut || true
        )
        .unwrap()
    );
    let mut last = original_size;
    for (quality, width) in [(Quality::Balanced, 600), (Quality::Compact, 384)] {
        let out = dir.join(format!("{quality:?}.pdf"));
        assert!(writing(|| create::apply_quality(&original, quality, &out, &mut || true)).unwrap());
        qpdf_check(&out);
        let size = std::fs::metadata(&out).unwrap().len();
        assert!(size < last, "{quality:?}: {size} bytes, not under {last}");
        last = size;
        let doc = open(&out);
        assert_size(&doc, 0, (288.0, 216.0));
        let im = image(&doc, 0);
        assert_eq!(
            im.get_dict("Width").unwrap().unwrap().as_int().unwrap(),
            width,
            "{quality:?}"
        );
    }

    // A picture under the resolution keeps its pixels; its JPEG data is replaced only by
    // smaller data.
    let jpeg = std::fs::read(fixture("quad.jpg")).unwrap();
    let small = dir.join("small.pdf");
    writing(|| create::write_picture_pdf(&fixture("quad.jpg"), PageSize::Picture, &small)).unwrap();
    for quality in [Quality::Balanced, Quality::Compact] {
        let out = dir.join(format!("small-{quality:?}.pdf"));
        writing(|| create::apply_quality(&small, quality, &out, &mut || true)).unwrap();
        let doc = open(&out);
        let im = image(&doc, 0);
        assert_eq!(im.get_dict("Width").unwrap().unwrap().as_int().unwrap(), 96);
        assert!(
            im.read_raw_stream().unwrap().len() <= jpeg.len(),
            "{quality:?}"
        );
        assert_eq!(quadrants(&render(&doc, 0, 4.0)), [RED, GREEN, BLUE, YELLOW]);
    }
}

#[test]
fn pictures_lectrix_cannot_read_are_named() {
    let dir = out_dir("create-unreadable");
    for (bytes, kind) in [
        (&b"RIFF\x24\0\0\0WEBPVP8 "[..], "WebP"),
        (&b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"[..], "HEIC"),
        (&b"\0\0\0\x1cftypavif\0\0\0\0avifmif1"[..], "AVIF"),
    ] {
        let path = dir.join(kind);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(
            create::source_kind(&path).unwrap(),
            SourceKind::UnreadablePicture(kind)
        );
    }
    let path = dir.join("text.txt");
    std::fs::write(&path, "hello").unwrap();
    assert_eq!(create::source_kind(&path).unwrap(), SourceKind::Other);
}

/// A PDF at `dir/front.pdf` of two 300 × 400 pt pages labelled i and ii, with one bookmark.
fn front_matter(dir: &Path) -> PathBuf {
    let pdf = dir.join("front.pdf");
    let content = |text: &str| {
        let body = format!("BT /F1 24 Tf 20 350 Td ({text}) Tj ET");
        format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len())
    };
    std::fs::write(
        &pdf,
        assemble(&[
            "<< /Type /Catalog /Pages 2 0 R /Outlines 7 0 R /PageLabels << /Nums [0 << /S /r >>] >> >>".into(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 300 400] \
              /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>"
                .into(),
            "<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>".into(),
            "<< /Type /Page /Parent 2 0 R /Contents 6 0 R >>".into(),
            content("Front 1"),
            content("Front 2"),
            "<< /Type /Outlines /First 8 0 R /Last 8 0 R /Count 1 >>".into(),
            "<< /Title (Preface) /Parent 7 0 R /Dest [3 0 R /Fit] >>".into(),
        ]),
    )
    .unwrap();
    pdf
}

#[test]
fn combined_with_pdfs_a_pictures_pages_continue_the_numbering_and_get_no_bookmark() {
    let dir = out_dir("create-mixed");
    let pdf = front_matter(&dir);
    let picture = dir.join("quad.pdf");
    writing(|| create::write_picture_pdf(&fixture("pages.tif"), PageSize::Picture, &picture))
        .unwrap();

    let mut sources = vec![
        MergeSource::open(&pdf, None).unwrap(),
        MergeSource::open(&picture, None).unwrap(),
    ];
    sources[1].picture = true;
    let (mut merged, report) = merge::merge_all(&sources, MergeOptions::default()).unwrap();
    assert_eq!(report.pages, 5);
    create::stamp_new(&mut merged, "Lectrix").unwrap();
    let out = dir.join("mixed.pdf");
    writing(|| pdf_core::save::save_atomic(&merged, SaveKind::Full, None, &out)).unwrap();
    qpdf_check(&out);
    let doc = open(&out);
    let labels: Vec<String> = (0..5).map(|p| doc.page_label(p).unwrap()).collect();
    assert_eq!(labels, ["i", "ii", "iii", "iv", "v"]);
    // The PDF's bookmark under one for the PDF; none for the picture.
    let outline = read_bookmarks(&doc).unwrap();
    assert_eq!(outline.items.len(), 1);
    assert_eq!(outline.items[0].children.len(), 1);
    assert_eq!(outline.items[0].children[0].title, "Preface");
    // Marked as made by Lectrix, now, without a title.
    let info = doc.trailer().unwrap().get_dict("Info").unwrap().unwrap();
    let text = |key: &str| info.get_dict(key).unwrap().map(|v| v.as_string().unwrap());
    assert_eq!(text("Creator").as_deref(), Some("Lectrix"));
    assert!(text("CreationDate").unwrap().starts_with("D:20"));
    assert_eq!(text("CreationDate"), text("ModDate"));
    assert_eq!(text("Title"), None);
}

#[test]
fn pictures_inserted_with_a_pdf_are_one_undo_step_numbered_with_the_pages_before_them() {
    let dir = out_dir("create-insert");
    let document = front_matter(&dir);
    let more = dir.join("more.pdf");
    std::fs::copy(&document, &more).unwrap();
    // On paper the size of the document's pages, turned to each picture.
    let size = PageSize::custom(300.0, 400.0, 0.0);
    let made = |name: &str| {
        let out = dir.join(name).with_extension("made.pdf");
        writing(|| create::write_picture_pdf(&fixture(name), size, &out)).unwrap();
        InsertSource {
            path: out,
            password: None,
            pages: Vec::new(),
            picture: true,
        }
    };
    let pdf = InsertSource {
        path: more,
        password: None,
        pages: vec![1],
        picture: false,
    };

    let (session, _) = Session::open(&document, None).unwrap();
    let change = session
        .apply(Operation::InsertPages {
            sources: vec![made("quad.png"), made("pages.tif"), pdf],
            at: 1,
            options: InsertOptions {
                labels: InsertLabels::FollowDocument,
                ..InsertOptions::default()
            },
        })
        .unwrap();
    assert_eq!(change.page_count, 7);
    assert_eq!(change.merge_report.unwrap().pages, 5);
    assert_eq!(change.state.undo_name.as_deref(), Some("Insert pages"));
    // The landscape picture on the paper turned its way, the portrait ones upright.
    let sizes: Vec<(f32, f32)> = session
        .info()
        .unwrap()
        .pages
        .iter()
        .map(|p| (p.width, p.height))
        .collect();
    assert_eq!(sizes[1], (400.0, 300.0));
    assert!(sizes[2..].iter().all(|s| *s == (300.0, 400.0)), "{sizes:?}");

    let saved = dir.join("inserted.pdf");
    session
        .save(SaveKind::Incremental, Some(saved.clone()))
        .unwrap();
    session.close();
    qpdf_check(&saved);
    let doc = open(&saved);
    let labels: Vec<String> = (0..7).map(|p| doc.page_label(p).unwrap()).collect();
    assert_eq!(labels, ["i", "ii", "iii", "iv", "v", "vi", "vii"]);
    // The PDF inserted has its bookmark; the pictures have none.
    assert_eq!(read_bookmarks(&doc).unwrap().items.len(), 2);
    let picture = render(&doc, 1, 1.0);
    assert_eq!(quadrants(&picture), [RED, GREEN, BLUE, YELLOW]);

    // One step takes all of it back.
    let (session, _) = Session::open(&document, None).unwrap();
    session
        .apply(Operation::InsertPages {
            sources: vec![made("quad.png"), made("pages.tif")],
            at: 2,
            options: InsertOptions::default(),
        })
        .unwrap();
    let undone = session.undo().unwrap();
    assert_eq!(undone.page_count, 2);
    assert_eq!(undone.state.undo_name, None);
    assert_eq!(session.redo().unwrap().page_count, 6);
    // Without a file there is nothing to insert.
    assert!(
        session
            .apply(Operation::InsertPages {
                sources: Vec::new(),
                at: 0,
                options: InsertOptions::default(),
            })
            .is_err()
    );
    session.close();
}
