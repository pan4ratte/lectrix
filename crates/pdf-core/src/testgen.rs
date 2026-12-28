//! Generated sample documents for tests, benchmarks and the interop harness.
//!
//! Real-world files belong in `tests/corpus/`. These generated files cover the geometric
//! cases (every rotation, an offset CropBox, UserUnit) deterministically, and give the
//! performance checks a large file of known shape.

pub mod books;
pub mod servers;

use mupdf::pdf::{PdfDocument, PdfObject};
use mupdf::{Buffer, Font, SimpleFontEncoding};

use crate::docinfo::PdfA;
use crate::error::Result;
use crate::forms::create::NewKind;
use crate::geometry::Rect;
use crate::objects;

/// The sentence every sample page contains, used to find text for markup tests.
pub const MARKER: &str = "The quick brown fox jumps over the lazy dog";

#[derive(Debug, Clone)]
pub struct SampleSpec {
    pub pages: usize,
    pub media_box: Rect,
    pub rotate: i32,
    pub crop_box: Option<Rect>,
    pub user_unit: Option<f64>,
    pub title: String,
    /// The PDF/A level the document claims in XMP metadata. Only the claim is written:
    /// the pages do not comply (their font is not embedded).
    pub pdfa: Option<PdfA>,
}

impl Default for SampleSpec {
    fn default() -> Self {
        SampleSpec {
            pages: 3,
            media_box: Rect::new(0.0, 0.0, 612.0, 792.0),
            rotate: 0,
            crop_box: None,
            user_unit: None,
            title: "Lectrix sample".into(),
            pdfa: None,
        }
    }
}

const FILLER: [&str; 6] = [
    "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor.",
    "Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip.",
    "Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu.",
    "Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt.",
    "Sed ut perspiciatis unde omnis iste natus error sit voluptatem accusantium dolor.",
    "Nemo enim ipsam voluptatem quia voluptas sit aspernatur aut odit aut fugit.",
];

/// Builds a document with `spec.pages` text pages. Text is placed relative to the visible
/// box so it stays on-screen with any CropBox.
pub fn sample_document(spec: &SampleSpec) -> Result<PdfDocument> {
    let mut doc = PdfDocument::new();

    // Base-14 Helvetica, not embedded, with /Widths so every reader spaces it the same.
    let font = doc.add_simple_font(&Font::new("Helvetica")?, SimpleFontEncoding::Latin)?;

    let visible = spec
        .crop_box
        .map(|c| c.intersect(&spec.media_box))
        .unwrap_or(spec.media_box);

    for i in 0..spec.pages {
        let content = page_content(i, visible);
        let stream =
            doc.add_stream(&Buffer::from_copied_bytes(content.as_bytes())?, None, false)?;

        let mut fonts = doc.new_dict()?;
        fonts.dict_put("F1", font.clone())?;
        let mut resources = doc.new_dict()?;
        resources.dict_put("Font", fonts)?;

        let mut page = doc.new_dict()?;
        page.dict_put("Type", PdfObject::new_name("Page")?)?;
        page.dict_put("MediaBox", objects::rect_array(&doc, spec.media_box)?)?;
        if let Some(crop) = spec.crop_box {
            page.dict_put("CropBox", objects::rect_array(&doc, crop)?)?;
        }
        if spec.rotate != 0 {
            page.dict_put("Rotate", PdfObject::new_int(spec.rotate)?)?;
        }
        if let Some(unit) = spec.user_unit {
            page.dict_put("UserUnit", PdfObject::new_real(unit as f32)?)?;
        }
        page.dict_put("Resources", resources)?;
        page.dict_put("Contents", stream)?;
        let page = doc.add_object(&page)?;
        doc.insert_page(doc.page_count()?, &page)?;
    }

    let mut info = doc.new_dict()?;
    info.dict_put("Title", objects::text_string(&doc, &spec.title)?)?;
    info.dict_put("Producer", PdfObject::new_string("Lectrix testgen")?)?;
    let info = doc.add_object(&info)?;
    doc.trailer()?.dict_put("Info", info)?;
    if let Some(level) = spec.pdfa {
        let xmp = pdfa_metadata(level);
        let mut metadata =
            doc.add_stream(&Buffer::from_copied_bytes(xmp.as_bytes())?, None, false)?;
        metadata.dict_put("Type", PdfObject::new_name("Metadata")?)?;
        metadata.dict_put("Subtype", PdfObject::new_name("XML")?)?;
        doc.catalog()?.dict_put("Metadata", metadata)?;
    }
    Ok(doc)
}

/// An XMP packet that claims a PDF/A level, as PDF/A writers identify their files.
fn pdfa_metadata(level: PdfA) -> String {
    let conformance = level
        .conformance
        .map(|c| format!("   <pdfaid:conformance>{c}</pdfaid:conformance>{NL}"))
        .unwrap_or_default();
    [
        r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>"#,
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/">"#,
        r#" <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">"#,
        r#"  <rdf:Description rdf:about="" xmlns:pdfaid="http://www.aiim.org/pdfa/ns/id/">"#,
        &format!(
            "   <pdfaid:part>{}</pdfaid:part>{NL}{conformance}  </rdf:Description>",
            level.part
        ),
        " </rdf:RDF>",
        "</x:xmpmeta>",
        r#"<?xpacket end="w"?>"#,
    ]
    .join(NL)
}

const NL: &str = "\n";

fn page_content(index: usize, visible: Rect) -> String {
    let left = visible.x0 + 36.0;
    let top = visible.y1 - 60.0;
    let mut s = String::new();
    // A thin frame inside the visible box, to make crop and rotation visible in renders.
    s.push_str(&format!(
        "0.6 G 1 w {} {} {} {} re S\n",
        visible.x0 + 18.0,
        visible.y0 + 18.0,
        visible.width() - 36.0,
        visible.height() - 36.0
    ));
    s.push_str(&format!(
        "BT /F1 24 Tf {left} {top} Td (Page {}) Tj ET\n",
        index + 1
    ));
    s.push_str(&format!(
        "BT /F1 12 Tf {left} {} Td ({MARKER} on page {}.) Tj ET\n",
        top - 36.0,
        index + 1
    ));
    let mut y = top - 60.0;
    let mut line = index;
    while y > visible.y0 + 48.0 {
        s.push_str(&format!(
            "BT /F1 11 Tf {left} {y} Td ({}) Tj ET\n",
            FILLER[line % FILLER.len()]
        ));
        y -= 15.0;
        line += 1;
    }
    s
}

/// A Letter-size document with a page for each list of lines (Helvetica 12 pt, Latin-1
/// only), each page with `header` at its top and "Page n" at its bottom: what Compare's
/// tests compare.
pub fn text_document(header: &str, pages: &[Vec<String>]) -> Result<PdfDocument> {
    let mut doc = PdfDocument::new();
    let font = doc.add_simple_font(&Font::new("Helvetica")?, SimpleFontEncoding::Latin)?;
    let escape = |t: &str| {
        t.replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)")
    };
    for (n, lines) in pages.iter().enumerate() {
        let mut content = format!(
            "BT /F1 10 Tf 72 750 Td ({}) Tj ET\nBT /F1 10 Tf 280 36 Td (Page {}) Tj ET\n",
            escape(header),
            n + 1
        );
        for (i, line) in lines.iter().enumerate() {
            content.push_str(&format!(
                "BT /F1 12 Tf 72 {} Td ({}) Tj ET\n",
                700.0 - i as f64 * 16.0,
                escape(line)
            ));
        }
        let stream =
            doc.add_stream(&Buffer::from_copied_bytes(content.as_bytes())?, None, false)?;
        let mut fonts = doc.new_dict()?;
        fonts.dict_put("F1", font.clone())?;
        let mut resources = doc.new_dict()?;
        resources.dict_put("Font", fonts)?;
        let mut page = doc.new_dict()?;
        page.dict_put("Type", PdfObject::new_name("Page")?)?;
        page.dict_put(
            "MediaBox",
            objects::rect_array(&doc, Rect::new(0.0, 0.0, 612.0, 792.0))?,
        )?;
        page.dict_put("Resources", resources)?;
        page.dict_put("Contents", stream)?;
        let page = doc.add_object(&page)?;
        doc.insert_page(doc.page_count()?, &page)?;
    }
    Ok(doc)
}

/// A one-page document with a line for each `(font, text)`: the text, Latin-1 only, in
/// that base 14 font (WinAnsiEncoding), each line's font a resource of its own. Russian
/// typed in Latin-1's places ("Ñîâåòà") reads as a file set in a font that keeps
/// Windows-1251's letters there does (ADR 0043).
pub fn latin1_lines_document(lines: &[(&str, &str)]) -> Result<PdfDocument> {
    let mut doc = PdfDocument::new();
    let mut fonts = doc.new_dict()?;
    let mut content = String::new();
    for (i, (font, text)) in lines.iter().enumerate() {
        let name = format!("F{i}");
        let added = doc.add_simple_font(&Font::new(font)?, SimpleFontEncoding::Latin)?;
        fonts.dict_put(name.as_str(), added)?;
        let mut string = String::new();
        for c in text.chars() {
            match c {
                '(' | ')' | '\\' => {
                    string.push('\\');
                    string.push(c);
                }
                ' '..='~' => string.push(c),
                _ => string.push_str(&format!("\\{:03o}", u32::from(c).min(0xFF))),
            }
        }
        content.push_str(&format!(
            "BT /{name} 12 Tf 72 {} Td ({string}) Tj ET\n",
            700.0 - i as f64 * 20.0
        ));
    }
    let stream = doc.add_stream(&Buffer::from_copied_bytes(content.as_bytes())?, None, false)?;
    let mut resources = doc.new_dict()?;
    resources.dict_put("Font", fonts)?;
    let mut page = doc.new_dict()?;
    page.dict_put("Type", PdfObject::new_name("Page")?)?;
    page.dict_put(
        "MediaBox",
        objects::rect_array(&doc, Rect::new(0.0, 0.0, 612.0, 792.0))?,
    )?;
    page.dict_put("Resources", resources)?;
    page.dict_put("Contents", stream)?;
    let page = doc.add_object(&page)?;
    doc.insert_page(0, &page)?;
    Ok(doc)
}

/// The fields of [`form_document`]: full name, what it is, and what the page shows beside
/// it.
pub const FORM_FIELDS: &[(&str, &str)] = &[
    (
        "name",
        "text, 12 pt Helvetica, background and border, tooltip",
    ),
    ("notes", "multiline text, size 0 (fits)"),
    ("code", "comb of 6 cells"),
    ("agree", "checkbox with appearances (/Yes, /Off), off"),
    ("plain", "checkbox without appearances"),
    (
        "colour",
        "three radio buttons (/Red, /Green, /Blue), Green on, default Green",
    ),
    ("country", "dropdown of three countries, default France"),
    ("langs", "list allowing several choices"),
    ("locked", "read-only text with a value"),
    ("turned", "text turned by /MK /R 90"),
    ("address", "text with a widget on each page"),
    (
        "city",
        "text on page 2 (turned 90, CropBox not at 0,0), required",
    ),
    ("pin", "password text"),
];

/// A two-page AcroForm with every field type Lectrix fills in, for tests, the interop
/// harness and the end-to-end tests: see [`FORM_FIELDS`]. Page 2 is turned 90 degrees and
/// has a CropBox that does not start at (0, 0). The form's `/DA` is Helvetica.
pub fn form_document() -> Result<PdfDocument> {
    let mut doc = PdfDocument::new();
    let font = doc.add_simple_font(&Font::new("Helvetica")?, SimpleFontEncoding::Latin)?;
    let helv = doc.new_object_from_str(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    )?;
    let helv = doc.add_object(&helv)?;
    let zadb =
        doc.new_object_from_str("<< /Type /Font /Subtype /Type1 /BaseFont /ZapfDingbats >>")?;
    let zadb = doc.add_object(&zadb)?;

    // Labels beside the fields: (page, y) to text.
    let rows: [(usize, f64, &str); 13] = [
        (0, 720.0, "Name"),
        (0, 650.0, "Notes"),
        (0, 600.0, "Code"),
        (0, 560.0, "Agree"),
        (0, 530.0, "Plain"),
        (0, 500.0, "Colour"),
        (0, 460.0, "Country"),
        (0, 400.0, "Languages"),
        (0, 330.0, "Locked"),
        (0, 290.0, "Turned"),
        (0, 150.0, "Address"),
        (1, 600.0, "City"),
        (1, 560.0, "Address"),
    ];
    let mut pages = Vec::new();
    for n in 0..2 {
        let mut content = String::from("BT /F1 10 Tf 72 760 Td (Lectrix form sample) Tj ET\n");
        for (page, y, label) in rows {
            if page == n {
                content.push_str(&format!("BT /F1 10 Tf 72 {} Td ({label}) Tj ET\n", y + 6.0));
            }
        }
        if n == 0 {
            content.push_str("BT /F1 10 Tf 72 116 Td (PIN) Tj ET\n");
        }
        let stream =
            doc.add_stream(&Buffer::from_copied_bytes(content.as_bytes())?, None, false)?;
        let mut fonts = doc.new_dict()?;
        fonts.dict_put("F1", font.clone())?;
        let mut resources = doc.new_dict()?;
        resources.dict_put("Font", fonts)?;
        let mut page = doc.new_dict()?;
        page.dict_put("Type", PdfObject::new_name("Page")?)?;
        page.dict_put(
            "MediaBox",
            objects::rect_array(&doc, Rect::new(0.0, 0.0, 612.0, 792.0))?,
        )?;
        if n == 1 {
            page.dict_put(
                "CropBox",
                objects::rect_array(&doc, Rect::new(36.0, 36.0, 600.0, 780.0))?,
            )?;
            page.dict_put("Rotate", PdfObject::new_int(90)?)?;
        }
        page.dict_put("Resources", resources)?;
        page.dict_put("Contents", stream)?;
        page.dict_put("Annots", doc.new_array()?)?;
        let page = doc.add_object(&page)?;
        doc.insert_page(doc.page_count()?, &page)?;
        pages.push(page);
    }

    let mut fields = doc.new_array()?;
    // A widget on `page` from `dict`, which gets `/Type`, `/Subtype`, `/F` and `/P`.
    let widget = |doc: &mut PdfDocument, page: usize, dict: &str| -> Result<PdfObject> {
        let mut w =
            doc.new_object_from_str(&format!("<< /Type /Annot /Subtype /Widget /F 4 {dict} >>"))?;
        w.dict_put("P", pages[page].clone())?;
        let w = doc.add_object(&w)?;
        pages[page]
            .get_dict("Annots")?
            .ok_or(crate::error::Error::NotPdf)?
            .array_push(w.clone())?;
        Ok(w)
    };
    // Appearances of a button widget `w` × `h` in state `on` and `/Off`.
    let button_ap = |doc: &mut PdfDocument,
                     on: &str,
                     w: f64,
                     h: f64,
                     round: bool|
     -> Result<PdfObject> {
        let bbox = format!(
            "<< /Type /XObject /Subtype /Form /BBox [0 0 {w} {h}] /Resources << /Font << /ZaDb {} 0 R >> >> >>",
            zadb.as_indirect()?
        );
        let mark = if round {
            let (cx, cy, r) = (w / 2.0, h / 2.0, w.min(h) / 4.0);
            let k = r * 0.5523;
            format!(
                "0 g {} {cy} m {} {} {} {} {cx} {} c {} {} {} {} {} {cy} c {} {} {} {} {cx} {} c {} {} {} {} {} {cy} c f",
                cx + r,
                cx + r,
                cy + k,
                cx + k,
                cy + r,
                cy + r,
                cx - k,
                cy + r,
                cx - r,
                cy + k,
                cx - r,
                cx - r,
                cy - k,
                cx - k,
                cy - r,
                cy - r,
                cx + k,
                cy - r,
                cx + r,
                cy - k,
                cx + r
            )
        } else {
            format!("q BT 0 g /ZaDb {} Tf 2 2 Td (4) Tj ET Q", h - 4.0)
        };
        let border = format!("0 G 1 w 0.5 0.5 {} {} re S\n", w - 1.0, h - 1.0);
        let dict = doc.new_object_from_str(&bbox)?;
        let on_stream = doc.add_stream(
            &Buffer::from_copied_bytes(format!("{border}{mark}").as_bytes())?,
            Some(&dict),
            false,
        )?;
        let dict = doc.new_object_from_str(&bbox)?;
        let off_stream = doc.add_stream(
            &Buffer::from_copied_bytes(border.as_bytes())?,
            Some(&dict),
            false,
        )?;
        let mut n = doc.new_dict()?;
        n.dict_put(on, on_stream)?;
        n.dict_put("Off", off_stream)?;
        let mut ap = doc.new_dict()?;
        ap.dict_put("N", n)?;
        Ok(ap)
    };
    let text = |doc: &mut PdfDocument,
                fields: &mut PdfObject,
                page: usize,
                name: &str,
                rect: &str,
                extra: &str|
     -> Result<PdfObject> {
        let w = widget(
            doc,
            page,
            &format!("/FT /Tx /T ({name}) /Rect [{rect}] {extra}"),
        )?;
        fields.array_push(w.clone())?;
        Ok(w)
    };
    let boxed = "/MK << /BG [0.95 0.95 1] /BC [0.2 0.2 0.5] >> /BS << /W 1 /S /S >>";

    text(
        &mut doc,
        &mut fields,
        0,
        "name",
        "150 714 450 736",
        &format!("/DA (/Helv 12 Tf 0 g) /TU (Full name) {boxed}"),
    )?;
    text(
        &mut doc,
        &mut fields,
        0,
        "notes",
        "150 620 450 680",
        "/Ff 4096 /DA (/Helv 0 Tf 0 0 0.6 rg) /MK << /BC [0 0 0] >>",
    )?;
    text(
        &mut doc,
        &mut fields,
        0,
        "code",
        "150 594 270 616",
        "/Ff 16777216 /MaxLen 6 /DA (/Helv 12 Tf 0 g) /MK << /BC [0 0 0] >>",
    )?;

    let mut agree = widget(
        &mut doc,
        0,
        "/FT /Btn /T (agree) /Rect [150 554 168 572] /V /Off /AS /Off /DA (/ZaDb 0 Tf 0 g) /MK << /CA (4) /BC [0 0 0] >>",
    )?;
    let ap = button_ap(&mut doc, "Yes", 18.0, 18.0, false)?;
    agree.dict_put("AP", ap)?;
    fields.array_push(agree)?;
    let plain = widget(
        &mut doc,
        0,
        "/FT /Btn /T (plain) /Rect [150 524 168 542] /DA (/ZaDb 0 Tf 0 g) /MK << /BC [0 0 0] /BG [1 1 1] >>",
    )?;
    fields.array_push(plain)?;

    let colour =
        doc.new_object_from_str("<< /FT /Btn /Ff 49152 /T (colour) /V /Green /DV /Green >>")?;
    let mut colour = doc.add_object(&colour)?;
    let mut kids = doc.new_array()?;
    for (i, state) in ["Red", "Green", "Blue"].iter().enumerate() {
        let x = 150.0 + 40.0 * i as f64;
        let shown = if *state == "Green" { "Green" } else { "Off" };
        let mut kid = widget(
            &mut doc,
            0,
            &format!(
                "/Rect [{x} 494 {} 512] /AS /{shown} /MK << /CA (l) /BC [0 0 0] >> /DA (/ZaDb 0 Tf 0 g)",
                x + 18.0
            ),
        )?;
        kid.dict_put("Parent", colour.clone())?;
        let ap = button_ap(&mut doc, state, 18.0, 18.0, true)?;
        kid.dict_put("AP", ap)?;
        kids.array_push(kid)?;
    }
    colour.dict_put("Kids", kids)?;
    fields.array_push(colour)?;

    let mut country = widget(
        &mut doc,
        0,
        &format!(
            "/FT /Ch /Ff 131072 /T (country) /Rect [150 454 350 476] /Opt [[(fr) (France)] [(de) (Germany)] [(pl) (Poland)]] /V (fr) /DV (fr) /DA (/Helv 11 Tf 0 g) {boxed}"
        ),
    )?;
    crate::forms::appearance::write(&mut doc, &mut country)?;
    fields.array_push(country)?;
    let mut langs = widget(
        &mut doc,
        0,
        "/FT /Ch /Ff 2097152 /T (langs) /Rect [150 380 350 440] /Opt [(English) (French) (German) (Polish) (Russian)] /DA (/Helv 10 Tf 0 g) /MK << /BC [0 0 0] >>",
    )?;
    crate::forms::appearance::write(&mut doc, &mut langs)?;
    fields.array_push(langs)?;
    let mut locked = text(
        &mut doc,
        &mut fields,
        0,
        "locked",
        "150 324 450 346",
        "/Ff 1 /V (Fixed value) /DA (/Helv 12 Tf 0 g) /MK << /BG [0.9 0.9 0.9] >>",
    )?;
    crate::forms::appearance::write(&mut doc, &mut locked)?;
    text(
        &mut doc,
        &mut fields,
        0,
        "turned",
        "150 200 172 320",
        "/DA (/Helv 12 Tf 0 g) /MK << /R 90 /BC [0 0 0] >>",
    )?;

    let address = doc.new_object_from_str("<< /FT /Tx /T (address) /DA (/Helv 11 Tf 0 g) >>")?;
    let mut address = doc.add_object(&address)?;
    let mut kids = doc.new_array()?;
    for (page, rect) in [(0, "150 144 450 166"), (1, "150 554 450 576")] {
        let mut kid = widget(
            &mut doc,
            page,
            &format!("/Rect [{rect}] /MK << /BC [0 0 0] >>"),
        )?;
        kid.dict_put("Parent", address.clone())?;
        kids.array_push(kid)?;
    }
    address.dict_put("Kids", kids)?;
    fields.array_push(address)?;
    text(
        &mut doc,
        &mut fields,
        1,
        "city",
        "150 594 450 616",
        &format!("/Ff 2 /DA (/Helv 12 Tf 0 g) {boxed}"),
    )?;
    text(
        &mut doc,
        &mut fields,
        0,
        "pin",
        "150 110 250 132",
        "/Ff 8192 /DA (/Helv 12 Tf 0 g) /MK << /BC [0 0 0] >>",
    )?;

    let mut dr_fonts = doc.new_dict()?;
    dr_fonts.dict_put("Helv", helv)?;
    dr_fonts.dict_put("ZaDb", zadb)?;
    let mut dr = doc.new_dict()?;
    dr.dict_put("Font", dr_fonts)?;
    let mut form = doc.new_dict()?;
    form.dict_put("Fields", fields)?;
    form.dict_put("DA", PdfObject::new_string("/Helv 0 Tf 0 g")?)?;
    form.dict_put("DR", dr)?;
    let form = doc.add_object(&form)?;
    doc.catalog()?.dict_put("AcroForm", form)?;
    Ok(doc)
}

/// The fields Find fields should propose for [`flat_form_document`]: page (0-based), kind,
/// name, and the zone of the page (view space) the field lies in. Page 2 has none.
pub const FLAT_FORM_FIELDS: &[(usize, NewKind, &str, [f64; 4])] = &[
    (0, NewKind::Text, "Name", [90.0, 70.0, 305.0, 96.0]),
    (0, NewKind::Date, "Date", [345.0, 70.0, 455.0, 96.0]),
    (0, NewKind::Text, "Address", [95.0, 100.0, 275.0, 128.0]),
    (0, NewKind::Text, "City", [80.0, 130.0, 305.0, 156.0]),
    (
        0,
        NewKind::Text,
        "Full legal name",
        [58.0, 190.0, 302.0, 234.0],
    ),
    (0, NewKind::Text, "Phone", [298.0, 190.0, 452.0, 234.0]),
    (
        0,
        NewKind::Text,
        "Postal code",
        [128.0, 247.0, 216.0, 269.0],
    ),
    (0, NewKind::Checkbox, "Employed", [58.0, 290.0, 72.0, 304.0]),
    (
        0,
        NewKind::Checkbox,
        "Student",
        [158.0, 290.0, 172.0, 304.0],
    ),
    (
        0,
        NewKind::Checkbox,
        "Retired",
        [255.0, 285.0, 272.0, 305.0],
    ),
    (
        0,
        NewKind::Radio,
        "Contact by",
        [133.0, 322.0, 147.0, 336.0],
    ),
    (
        0,
        NewKind::Radio,
        "Contact by",
        [203.0, 322.0, 217.0, 336.0],
    ),
    (
        0,
        NewKind::Radio,
        "Contact by",
        [273.0, 322.0, 287.0, 336.0],
    ),
    (
        0,
        NewKind::Text,
        "DescriptionRow1",
        [59.0, 391.0, 261.0, 411.0],
    ),
    (
        0,
        NewKind::Text,
        "QuantityRow1",
        [259.0, 391.0, 361.0, 411.0],
    ),
    (0, NewKind::Text, "PriceRow1", [359.0, 391.0, 461.0, 411.0]),
    (
        0,
        NewKind::Text,
        "DescriptionRow2",
        [59.0, 409.0, 261.0, 429.0],
    ),
    (
        0,
        NewKind::Text,
        "QuantityRow2",
        [259.0, 409.0, 361.0, 429.0],
    ),
    (0, NewKind::Text, "PriceRow2", [359.0, 409.0, 461.0, 429.0]),
    (
        0,
        NewKind::Text,
        "DescriptionRow3",
        [59.0, 427.0, 261.0, 447.0],
    ),
    (
        0,
        NewKind::Text,
        "QuantityRow3",
        [259.0, 427.0, 361.0, 447.0],
    ),
    (0, NewKind::Text, "PriceRow3", [359.0, 427.0, 461.0, 447.0]),
    (
        0,
        NewKind::Signature,
        "Signature of applicant",
        [58.0, 468.0, 252.0, 494.0],
    ),
    (0, NewKind::Date, "Date", [298.0, 468.0, 452.0, 494.0]),
    (0, NewKind::Text, "Occupation", [108.0, 522.0, 210.0, 547.0]),
    (0, NewKind::Text, "Comments", [58.0, 620.0, 452.0, 694.0]),
];

/// A flat form, with no fields, for Find fields (section 6.15). Page 1 asks for a field in
/// each way a form does: labels before lines (`Name`, `Date`), a run of underscores, a label
/// on its line, boxes with their labels in them, a row of boxes for a comb, squares and a
/// box glyph for checkboxes, circles for radio buttons, a table with a heading row, lines
/// with captions under them, a dot leader and a box for comments, under a heading with a
/// rule ([`FLAT_FORM_FIELDS`]). Page 2 asks for none: a heading with a rule, a table ruled
/// above and below its heading row and under its last, a table of contents' leader and
/// prose.
pub fn flat_form_document() -> Result<PdfDocument> {
    let mut doc = PdfDocument::new();
    let font = |doc: &mut PdfDocument, base: &str, encoding: bool| -> Result<PdfObject> {
        let enc = if encoding {
            " /Encoding /WinAnsiEncoding"
        } else {
            ""
        };
        let f = doc.new_object_from_str(&format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /{base}{enc} >>"
        ))?;
        Ok(doc.add_object(&f)?)
    };
    let helv = font(&mut doc, "Helvetica", true)?;
    let bold = font(&mut doc, "Helvetica-Bold", true)?;
    let zadb = font(&mut doc, "ZapfDingbats", false)?;

    let text = |font: &str, size: f64, x: f64, y: f64, s: &str| {
        format!("BT /{font} {size} Tf {x} {y} Td ({s}) Tj ET\n")
    };
    let line = |x0: f64, y0: f64, x1: f64, y1: f64| format!("{x0} {y0} m {x1} {y1} l S\n");
    let circle = |cx: f64, cy: f64, r: f64| {
        let k = 0.5523 * r;
        format!(
            "{} {cy} m {} {} {} {} {cx} {} c {} {} {} {} {} {cy} c {} {} {} {} {cx} {} c {} {} {} {} {} {cy} c h S\n",
            cx + r,
            cx + r,
            cy + k,
            cx + k,
            cy + r,
            cy + r,
            cx - k,
            cy + r,
            cx - r,
            cy + k,
            cx - r,
            cx - r,
            cy - k,
            cx - k,
            cy - r,
            cy - r,
            cx + k,
            cy - r,
            cx + r,
            cy - k,
            cx + r,
        )
    };

    let mut one = String::from("0 G 0.75 w\n");
    one += &text("F2", 16.0, 50.0, 750.0, "Application form");
    one += "1 w\n";
    one += &line(50.0, 740.0, 562.0, 740.0);
    one += "0.75 w\n";
    one += &text("F1", 10.0, 60.0, 700.0, "Name:");
    one += &line(95.0, 698.0, 300.0, 698.0);
    one += &text("F1", 10.0, 320.0, 700.0, "Date:");
    one += &line(350.0, 698.0, 450.0, 698.0);
    one += &text(
        "F1",
        10.0,
        60.0,
        670.0,
        "Address: ______________________________",
    );
    one += &text("F1", 10.0, 62.0, 640.0, "City");
    one += &line(60.0, 638.0, 300.0, 638.0);
    one += "60 560 240 40 re S 300 560 150 40 re S\n";
    one += &text(
        "F1",
        7.0,
        63.0,
        590.0,
        "1 Full legal name \\(as on your passport\\)",
    );
    one += &text("F1", 7.0, 303.0, 590.0, "Phone");
    one += &text("F1", 10.0, 60.0, 530.0, "Postal code");
    for i in 0..6 {
        one += &format!("{} 525 14 18 re S\n", 130 + 14 * i);
    }
    one += "60 490 10 10 re S 160 490 10 10 re S\n";
    one += &text("F1", 10.0, 75.0, 491.0, "Employed");
    one += &text("F1", 10.0, 175.0, 491.0, "Student");
    one += &text("F3", 10.0, 260.0, 491.0, "o");
    one += &text("F1", 10.0, 275.0, 491.0, "Retired");
    one += &text("F1", 10.0, 60.0, 460.0, "Contact by:");
    for (x, label) in [(140.0, "Email"), (210.0, "Phone"), (280.0, "Post")] {
        one += &circle(x, 463.0, 5.0);
        one += &text("F1", 10.0, x + 10.0, 460.0, label);
    }
    for y in [420.0, 400.0, 382.0, 364.0, 346.0] {
        one += &line(60.0, y, 460.0, y);
    }
    for x in [60.0, 260.0, 360.0, 460.0] {
        one += &line(x, 346.0, x, 420.0);
    }
    one += &text("F2", 10.0, 63.0, 406.0, "Description");
    one += &text("F2", 10.0, 263.0, 406.0, "Quantity");
    one += &text("F2", 10.0, 363.0, 406.0, "Price");
    one += &line(60.0, 300.0, 250.0, 300.0);
    one += &line(300.0, 300.0, 450.0, 300.0);
    one += &text("F1", 8.0, 60.0, 290.0, "Signature of applicant");
    one += &text("F1", 8.0, 300.0, 290.0, "Date");
    one += &text(
        "F1",
        10.0,
        60.0,
        250.0,
        "Occupation ..............................",
    );
    one += &text(
        "F1",
        10.0,
        60.0,
        200.0,
        "I declare that the information I have given is true and complete.",
    );
    one += &text(
        "F1",
        10.0,
        60.0,
        186.0,
        "Send the form to the office named on its first page.",
    );
    one += "60 100 390 70 re S\n";
    one += &text("F1", 8.0, 63.0, 160.0, "Comments");

    let mut two = String::from("0 G\n");
    two += &text("F2", 14.0, 50.0, 750.0, "Price list");
    two += "1 w\n";
    two += &line(50.0, 740.0, 562.0, 740.0);
    two += "0.5 w\n";
    two += &line(60.0, 650.0, 400.0, 650.0);
    two += &text("F2", 10.0, 60.0, 636.0, "Item");
    two += &text("F2", 10.0, 200.0, 636.0, "Quantity");
    two += &text("F2", 10.0, 320.0, 636.0, "Price");
    two += &line(60.0, 630.0, 400.0, 630.0);
    for (i, (item, qty, price)) in [
        ("Apples", "3", "1.20"),
        ("Pears", "5", "2.10"),
        ("Plums", "12", "3.40"),
    ]
    .iter()
    .enumerate()
    {
        let y = 615.0 - 15.0 * i as f64;
        two += &text("F1", 10.0, 60.0, y, item);
        two += &text("F1", 10.0, 200.0, y, qty);
        two += &text("F1", 10.0, 320.0, y, price);
    }
    two += &line(60.0, 576.0, 400.0, 576.0);
    two += &text(
        "F1",
        10.0,
        60.0,
        520.0,
        "Introduction ........................................ 3",
    );
    two += &text(
        "F1",
        10.0,
        60.0,
        490.0,
        "Prices hold until the end of the month and include taxes.",
    );

    for content in [one, two] {
        let stream =
            doc.add_stream(&Buffer::from_copied_bytes(content.as_bytes())?, None, false)?;
        let mut fonts = doc.new_dict()?;
        fonts.dict_put("F1", helv.clone())?;
        fonts.dict_put("F2", bold.clone())?;
        fonts.dict_put("F3", zadb.clone())?;
        let mut resources = doc.new_dict()?;
        resources.dict_put("Font", fonts)?;
        let mut page = doc.new_dict()?;
        page.dict_put("Type", PdfObject::new_name("Page")?)?;
        page.dict_put(
            "MediaBox",
            objects::rect_array(&doc, Rect::new(0.0, 0.0, 612.0, 792.0))?,
        )?;
        page.dict_put("Resources", resources)?;
        page.dict_put("Contents", stream)?;
        let page = doc.add_object(&page)?;
        doc.insert_page(doc.page_count()?, &page)?;
    }
    Ok(doc)
}

/// A two-page form with Acrobat's form scripts (ADR 0039), by field name:
///
/// - Page 1: `a` and `b`, numbers with two decimals (`AFNumber_Keystroke`,
///   `AFNumber_Format`); `date` (`AFDate_FormatEx("dd/mm/yyyy")`); `v`, 0 to 100
///   (`AFRange_Validate`); `show`, a checkbox whose click shows or hides `extra`, hidden to
///   start with; push buttons `press` (sets `note` to "Pressed"), `reset` (a Reset Form
///   action for `a`), `hang` (a script that never ends), `mail`, `link` (example.com) and
///   `print`.
/// - Page 2: `total`, read-only, the sum of `a` and `b` (`AFSimple_Calculate`), formatted
///   as a number; `twice`, twice `a` through a function the document-level script defines;
///   `opened`, set to "yes" by the page's open action.
pub fn form_scripts_document() -> Result<PdfDocument> {
    let mut doc = PdfDocument::new();
    let font = doc.add_simple_font(&Font::new("Helvetica")?, SimpleFontEncoding::Latin)?;
    let helv = doc.new_object_from_str(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    )?;
    let helv = doc.add_object(&helv)?;
    let labels: [&[(f64, &str)]; 2] = [
        &[
            (720.0, "A"),
            (686.0, "B"),
            (652.0, "Date"),
            (618.0, "0 to 100"),
            (584.0, "Show extra"),
            (550.0, "Extra"),
            (516.0, "Note"),
        ],
        &[(720.0, "Total"), (686.0, "Twice A"), (652.0, "Opened")],
    ];
    let mut pages = Vec::new();
    for (n, rows) in labels.iter().enumerate() {
        let mut content = String::from("BT /F1 10 Tf 72 760 Td (Lectrix form scripts) Tj ET\n");
        for (y, label) in rows.iter() {
            content.push_str(&format!("BT /F1 10 Tf 72 {} Td ({label}) Tj ET\n", y + 6.0));
        }
        let stream =
            doc.add_stream(&Buffer::from_copied_bytes(content.as_bytes())?, None, false)?;
        let mut fonts = doc.new_dict()?;
        fonts.dict_put("F1", font.clone())?;
        let mut resources = doc.new_dict()?;
        resources.dict_put("Font", fonts)?;
        let mut page = doc.new_dict()?;
        page.dict_put("Type", PdfObject::new_name("Page")?)?;
        page.dict_put(
            "MediaBox",
            objects::rect_array(&doc, Rect::new(0.0, 0.0, 612.0, 792.0))?,
        )?;
        page.dict_put("Resources", resources)?;
        page.dict_put("Contents", stream)?;
        page.dict_put("Annots", doc.new_array()?)?;
        if n == 1 {
            let open = doc.new_object_from_str(
                "<< /O << /S /JavaScript /JS (this.getField(\"opened\").value = \"yes\";) >> >>",
            )?;
            page.dict_put("AA", open)?;
        }
        let page = doc.add_object(&page)?;
        doc.insert_page(doc.page_count()?, &page)?;
        pages.push(page);
    }

    let mut fields = doc.new_array()?;
    let mut order = doc.new_array()?;
    let mut field = |doc: &mut PdfDocument, page: usize, dict: &str| -> Result<PdfObject> {
        let mut w = doc.new_object_from_str(&format!(
            "<< /Type /Annot /Subtype /Widget /F 4 /DA (/Helv 12 Tf 0 g) /MK << /BC [0 0 0] >> {dict} >>"
        ))?;
        w.dict_put("P", pages[page].clone())?;
        let w = doc.add_object(&w)?;
        pages[page]
            .get_dict("Annots")?
            .ok_or(crate::error::Error::NotPdf)?
            .array_push(w.clone())?;
        fields.array_push(w.clone())?;
        Ok(w)
    };
    let number = "/K << /S /JavaScript /JS (AFNumber_Keystroke\\(2, 0, 0, 0, \"\", true\\);) >> \
                  /F << /S /JavaScript /JS (AFNumber_Format\\(2, 0, 0, 0, \"\", true\\);) >>";
    field(
        &mut doc,
        0,
        &format!("/FT /Tx /T (a) /Rect [150 714 300 736] /AA << {number} >>"),
    )?;
    field(
        &mut doc,
        0,
        &format!("/FT /Tx /T (b) /Rect [150 680 300 702] /AA << {number} >>"),
    )?;
    field(
        &mut doc,
        0,
        "/FT /Tx /T (date) /Rect [150 646 300 668] /AA << \
         /K << /S /JavaScript /JS (AFDate_KeystrokeEx\\(\"dd/mm/yyyy\"\\);) >> \
         /F << /S /JavaScript /JS (AFDate_FormatEx\\(\"dd/mm/yyyy\"\\);) >> >>",
    )?;
    field(
        &mut doc,
        0,
        "/FT /Tx /T (v) /Rect [150 612 300 634] /AA << \
         /V << /S /JavaScript /JS (AFRange_Validate\\(true, 0, true, 100\\);) >> >>",
    )?;
    field(
        &mut doc,
        0,
        "/FT /Btn /T (show) /Rect [150 580 168 598] /DA (/ZaDb 0 Tf 0 g) /MK << /CA (4) /BC [0 0 0] >> \
         /A << /S /JavaScript /JS (this.getField\\(\"extra\"\\).display = \
         event.target.value == \"Off\" ? display.hidden : display.visible;) >>",
    )?;
    field(
        &mut doc,
        0,
        "/FT /Tx /T (extra) /Rect [150 546 300 568] /F 6",
    )?;
    field(&mut doc, 0, "/FT /Tx /T (note) /Rect [150 512 300 534]")?;
    let buttons: [(&str, &str); 6] = [
        (
            "press",
            "/S /JavaScript /JS (this.getField\\(\"note\"\\).value = \"Pressed\";)",
        ),
        ("reset", "/S /ResetForm /Fields [(a)]"),
        (
            "hang",
            "/S /JavaScript /JS (var i = 0; while \\(true\\) { i++; })",
        ),
        ("mail", "/S /JavaScript /JS (this.mailDoc\\(true\\);)"),
        (
            "link",
            "/S /JavaScript /JS (app.launchURL\\(\"https://example.com/\", true\\);)",
        ),
        ("print", "/S /JavaScript /JS (this.print\\(\\);)"),
    ];
    for (i, (name, action)) in buttons.iter().enumerate() {
        let x = 72.0 + 80.0 * i as f64;
        field(
            &mut doc,
            0,
            &format!(
                "/FT /Btn /Ff 65536 /T ({name}) /Rect [{x} 440 {} 470] /MK << /BC [0 0 0] /BG [0.9 0.9 0.9] /CA ({name}) >> /A << {action} >>",
                x + 70.0
            ),
        )?;
    }
    let total = field(
        &mut doc,
        1,
        "/FT /Tx /T (total) /Ff 1 /Rect [150 714 300 736] /AA << \
         /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", new Array\\(\"a\", \"b\"\\)\\);) >> \
         /F << /S /JavaScript /JS (AFNumber_Format\\(2, 0, 0, 0, \"\", true\\);) >> >>",
    )?;
    order.array_push(total)?;
    let twice = field(
        &mut doc,
        1,
        "/FT /Tx /T (twice) /Ff 1 /Rect [150 680 300 702] /AA << \
         /C << /S /JavaScript /JS (event.value = double\\(this.getField\\(\"a\"\\).value\\);) >> >>",
    )?;
    order.array_push(twice)?;
    field(&mut doc, 1, "/FT /Tx /T (opened) /Rect [150 646 300 668]")?;

    let zadb =
        doc.new_object_from_str("<< /Type /Font /Subtype /Type1 /BaseFont /ZapfDingbats >>")?;
    let zadb = doc.add_object(&zadb)?;
    let mut dr_fonts = doc.new_dict()?;
    dr_fonts.dict_put("Helv", helv)?;
    dr_fonts.dict_put("ZaDb", zadb)?;
    let mut dr = doc.new_dict()?;
    dr.dict_put("Font", dr_fonts)?;
    let mut form = doc.new_dict()?;
    form.dict_put("Fields", fields)?;
    form.dict_put("CO", order)?;
    form.dict_put("DA", PdfObject::new_string("/Helv 0 Tf 0 g")?)?;
    form.dict_put("DR", dr)?;
    let form = doc.add_object(&form)?;
    doc.catalog()?.dict_put("AcroForm", form)?;
    let script = doc.new_object_from_str(
        "<< /S /JavaScript /JS (function double\\(x\\) { return 2 * Number\\(x\\); }) >>",
    )?;
    let script = doc.add_object(&script)?;
    let mut names = doc.new_array()?;
    names.array_push(PdfObject::new_string("lectrix")?)?;
    names.array_push(script)?;
    let mut tree = doc.new_dict()?;
    tree.dict_put("Names", names)?;
    let mut name_dict = doc.new_dict()?;
    name_dict.dict_put("JavaScript", tree)?;
    doc.catalog()?.dict_put("Names", name_dict)?;
    Ok(doc)
}

/// What [`image_sample`] draws, by image resource name.
pub const IMAGE_SAMPLE_CASES: &[(&str, &str)] = &[
    (
        "Photo",
        "RGB photograph, 1200 x 900, Flate, drawn at 400 dpi",
    ),
    (
        "Screen",
        "RGB screenshot of a few colours, 600 x 400, Flate, 300 dpi",
    ),
    (
        "Formed",
        "RGB photograph in a form scaled by half, 800 x 600, 288 dpi",
    ),
    (
        "GrayRgb",
        "grey pixels stored as RGB, 600 x 600, Flate, 200 dpi",
    ),
    (
        "Bitonal",
        "black and white stored as 8-bit grey, 1000 x 1000, 400 dpi",
    ),
    (
        "Mask",
        "image mask (stencil), 800 x 200, painted red, 400 dpi",
    ),
    ("Soft", "RGB with a soft mask, 400 x 400, 200 dpi"),
    ("Jpeg", "RGB JPEG at quality 95, 1200 x 800, 400 dpi"),
    ("Cmyk", "CMYK JPEG at quality 95, 600 x 400, 200 dpi"),
    (
        "Palette",
        "Indexed RGB, 16 colours, 500 x 500, Flate, 250 dpi",
    ),
    (
        "Stamp",
        "RGB photograph in a stamp annotation's appearance, 600 x 600, 288 dpi",
    ),
    (
        "Tiled",
        "RGB photograph tiled by a pattern scaled by half, 400 x 400, 576 dpi",
    ),
];

/// A deterministic photograph-like image: smooth colour gradients with fine noise.
pub(crate) fn photo(width: usize, height: usize, seed: u32) -> Vec<u8> {
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    let mut data = Vec::with_capacity(width * height * 3);
    for y in 0..height {
        for x in 0..width {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let noise = f64::from(state % 9) - 4.0;
            let fx = x as f64 / width as f64;
            let fy = y as f64 / height as f64;
            let r = 128.0 + 100.0 * (fx * 6.0 + fy * 2.0).sin() + noise;
            let g = 128.0 + 90.0 * (fy * 5.0 - fx * 3.0).cos() + noise;
            let b = 128.0 + 80.0 * ((fx + fy) * 4.0).sin() + noise;
            data.extend([r, g, b].map(|v| v.clamp(0.0, 255.0) as u8));
        }
    }
    data
}

/// Adds an image XObject: `dict` its entries besides the type; `samples` Flate-compressed
/// (no predictors, as many generators write them) if `flate`, or already encoded.
pub(crate) fn add_image(
    doc: &mut PdfDocument,
    dict: &str,
    samples: &[u8],
    flate: bool,
) -> Result<PdfObject> {
    let (data, filter) = if flate {
        (
            crate::ffi::compress::deflate(samples, 6)?,
            "/Filter /FlateDecode",
        )
    } else {
        (samples.to_vec(), "")
    };
    let dict = doc.new_object_from_str(&format!(
        "<< /Type /XObject /Subtype /Image {dict} {filter} >>"
    ))?;
    Ok(doc.add_stream(&Buffer::from_copied_bytes(&data)?, Some(&dict), true)?)
}

/// Adds a form XObject drawing `content` with `xobjects` (name, object) as its resources.
fn add_form(
    doc: &mut PdfDocument,
    dict: &str,
    content: &str,
    xobjects: Vec<(&str, PdfObject)>,
) -> Result<PdfObject> {
    let mut form = doc.new_object_from_str(dict)?;
    let mut resources = doc.new_dict()?;
    let mut names = doc.new_dict()?;
    for (name, obj) in xobjects {
        names.dict_put(name, obj)?;
    }
    resources.dict_put("XObject", names)?;
    form.dict_put("Resources", resources)?;
    Ok(doc.add_stream(
        &Buffer::from_copied_bytes(content.as_bytes())?,
        Some(&form),
        false,
    )?)
}

pub(crate) fn rgb_dict(w: usize, h: usize) -> String {
    format!("/Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8")
}

pub(crate) fn gray_dict(w: usize, h: usize) -> String {
    format!("/Width {w} /Height {h} /ColorSpace /DeviceGray /BitsPerComponent 8")
}

/// Adds a Letter page at the end of `doc` drawing `content` with `xobjects` (name,
/// object) as its resources.
#[cfg(test)]
pub(crate) fn add_drawing_page(
    doc: &mut PdfDocument,
    content: &str,
    xobjects: Vec<(&str, PdfObject)>,
) -> Result<()> {
    let stream = doc.add_stream(&Buffer::from_copied_bytes(content.as_bytes())?, None, false)?;
    let mut names = doc.new_dict()?;
    for (name, obj) in xobjects {
        names.dict_put(name, obj)?;
    }
    let mut resources = doc.new_dict()?;
    resources.dict_put("XObject", names)?;
    let mut page = doc.new_dict()?;
    page.dict_put("Type", PdfObject::new_name("Page")?)?;
    page.dict_put(
        "MediaBox",
        objects::rect_array(doc, Rect::new(0.0, 0.0, 612.0, 792.0))?,
    )?;
    page.dict_put("Resources", resources)?;
    page.dict_put("Contents", stream)?;
    let page = doc.add_object(&page)?;
    doc.insert_page(doc.page_count()?, &page)?;
    Ok(())
}

/// A document of three pages whose images cover what Compress handles (see
/// [`IMAGE_SAMPLE_CASES`]), with text in an embedded font (MuPDF's Times, CFF, as a CID
/// font) to subset.
pub fn image_sample() -> Result<PdfDocument> {
    use crate::ffi::compress::encode_jpeg;

    let mut doc = PdfDocument::new();
    let photo_im = add_image(&mut doc, &rgb_dict(1200, 900), &photo(1200, 900, 1), true)?;
    let mut screen = Vec::with_capacity(600 * 400 * 3);
    for y in 0..400 {
        for x in 0..600 {
            screen.extend(match (x / 100 + y / 80) % 4 {
                0 => [255, 255, 255],
                1 => [30, 60, 160],
                2 => [240, 240, 240],
                _ => [20, 20, 20],
            });
        }
    }
    let screen_im = add_image(&mut doc, &rgb_dict(600, 400), &screen, true)?;
    let formed_im = add_image(&mut doc, &rgb_dict(800, 600), &photo(800, 600, 2), true)?;
    let gray_rgb: Vec<u8> = photo(600, 600, 3)
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|p| [p[1]; 3])
        .collect();
    let gray_rgb_im = add_image(&mut doc, &rgb_dict(600, 600), &gray_rgb, true)?;
    let bitonal: Vec<u8> = (0..1000 * 1000)
        .map(|i| {
            let (x, y) = (i % 1000, i / 1000);
            if (y / 20) % 2 == 0 && (x / 7) % 3 != 0 && x > 50 && x < 950 {
                0
            } else {
                255
            }
        })
        .collect();
    let bitonal_im = add_image(&mut doc, &gray_dict(1000, 1000), &bitonal, true)?;
    // An ellipse: 0 bits paint.
    let mut mask = vec![0xffu8; 100 * 200];
    for y in 0..200i32 {
        for x in 0..800i32 {
            if (x - 400).pow(2) / 16 + (y - 100).pow(2) < 90 * 90 {
                mask[y as usize * 100 + x as usize / 8] &= !(0x80 >> (x % 8));
            }
        }
    }
    let mask_im = add_image(
        &mut doc,
        "/Width 800 /Height 200 /ImageMask true /BitsPerComponent 1",
        &mask,
        true,
    )?;
    let alpha: Vec<u8> = (0..400 * 400)
        .map(|i| ((i % 400) as f64 / 400.0 * 255.0) as u8)
        .collect();
    let alpha_im = add_image(&mut doc, &gray_dict(400, 400), &alpha, true)?;
    let mut soft_im = add_image(&mut doc, &rgb_dict(400, 400), &photo(400, 400, 4), true)?;
    soft_im.dict_put("SMask", alpha_im)?;
    let jpeg = encode_jpeg(&photo(1200, 800, 5), 1200, 800, 3, 95, false)?;
    let jpeg_im = add_image(
        &mut doc,
        &format!("{} /Filter /DCTDecode", rgb_dict(1200, 800)),
        &jpeg,
        false,
    )?;
    let cmyk: Vec<u8> = photo(600, 400, 6)
        .as_chunks::<3>()
        .0
        .iter()
        .flat_map(|p| [255 - p[0], 255 - p[1], 255 - p[2], 20])
        .collect();
    let cmyk_jpeg = encode_jpeg(&cmyk, 600, 400, 4, 95, false)?;
    let cmyk_im = add_image(
        &mut doc,
        "/Width 600 /Height 400 /ColorSpace /DeviceCMYK /BitsPerComponent 8 /Filter /DCTDecode",
        &cmyk_jpeg,
        false,
    )?;
    let palette: String = (0..16)
        .map(|i| format!("{:02X}{:02X}{:02X}", i * 16, 255 - i * 12, (i * 40) % 256))
        .collect();
    let indices: Vec<u8> = (0..500 * 500)
        .map(|i| (((i % 500) / 32 + (i / 500) / 32) % 16) as u8)
        .collect();
    let palette_im = add_image(
        &mut doc,
        &format!(
            "/Width 500 /Height 500 /ColorSpace [/Indexed /DeviceRGB 15 <{palette}>] /BitsPerComponent 8"
        ),
        &indices,
        true,
    )?;
    let stamp_im = add_image(&mut doc, &rgb_dict(600, 600), &photo(600, 600, 7), true)?;
    let tiled_im = add_image(&mut doc, &rgb_dict(400, 400), &photo(400, 400, 8), true)?;

    let font = Font::new("Times-Roman")?;
    let times = doc.add_font(&font)?;
    let helvetica = doc.add_simple_font(&Font::new("Helvetica")?, SimpleFontEncoding::Latin)?;
    let mut glyphs = String::new();
    for c in MARKER.chars() {
        glyphs.push_str(&format!("{:04X}", font.encode_character(c as i32)?));
    }

    let form = add_form(
        &mut doc,
        "<< /Type /XObject /Subtype /Form /BBox [0 0 400 300] /Matrix [0.5 0 0 0.5 0 0] >>",
        "q 400 0 0 300 0 0 cm /Formed Do Q",
        vec![("Formed", formed_im)],
    )?;
    let pattern = add_form(
        &mut doc,
        "<< /Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 100 100] \
         /XStep 100 /YStep 100 /Matrix [0.5 0 0 0.5 0 0] >>",
        "q 100 0 0 100 0 0 cm /Tiled Do Q",
        vec![("Tiled", tiled_im)],
    )?;
    let stamp_ap = add_form(
        &mut doc,
        "<< /Type /XObject /Subtype /Form /BBox [0 0 150 150] >>",
        "q 150 0 0 150 0 0 cm /Stamp Do Q",
        vec![("Stamp", stamp_im)],
    )?;

    let pages: Vec<(String, Vec<(&str, PdfObject)>)> = vec![
        (
            format!(
                "q 216 0 0 162 72 560 cm /Photo Do Q\n\
                 q 144 0 0 96 360 620 cm /Screen Do Q\n\
                 q 1 0 0 1 72 300 cm /Fm Do Q\n\
                 BT /T 14 Tf 72 740 Td <{glyphs}> Tj ET\n"
            ),
            vec![("Photo", photo_im), ("Screen", screen_im), ("Fm", form)],
        ),
        (
            "q 216 0 0 216 72 520 cm /GrayRgb Do Q\n\
             q 180 0 0 180 330 560 cm /Bitonal Do Q\n\
             1 0 0 rg q 144 0 0 36 72 420 cm /Mask Do Q\n\
             q 144 0 0 144 330 300 cm /Soft Do Q\n\
             BT /H 12 Tf 72 740 Td (Grey, black and white, a mask and transparency) Tj ET\n"
                .to_owned(),
            vec![
                ("GrayRgb", gray_rgb_im),
                ("Bitonal", bitonal_im),
                ("Mask", mask_im),
                ("Soft", soft_im),
            ],
        ),
        (
            "q 216 0 0 144 72 560 cm /Jpeg Do Q\n\
             q 216 0 0 144 330 560 cm /Cmyk Do Q\n\
             q 144 0 0 144 72 360 cm /Palette Do Q\n\
             q /Pattern cs /P1 scn 330 300 200 200 re f Q\n\
             BT /H 12 Tf 72 740 Td (JPEG, CMYK JPEG, a palette, a stamp and a pattern) Tj ET\n"
                .to_owned(),
            vec![
                ("Jpeg", jpeg_im),
                ("Cmyk", cmyk_im),
                ("Palette", palette_im),
            ],
        ),
    ];
    for (index, (content, images)) in pages.into_iter().enumerate() {
        let stream =
            doc.add_stream(&Buffer::from_copied_bytes(content.as_bytes())?, None, false)?;
        let mut xobjects = doc.new_dict()?;
        for (name, im) in images {
            xobjects.dict_put(name, im)?;
        }
        let mut fonts = doc.new_dict()?;
        fonts.dict_put("T", times.clone())?;
        fonts.dict_put("H", helvetica.clone())?;
        let mut resources = doc.new_dict()?;
        resources.dict_put("XObject", xobjects)?;
        resources.dict_put("Font", fonts)?;
        if index == 2 {
            let mut patterns = doc.new_dict()?;
            patterns.dict_put("P1", pattern.clone())?;
            resources.dict_put("Pattern", patterns)?;
        }
        let mut page = doc.new_dict()?;
        page.dict_put("Type", PdfObject::new_name("Page")?)?;
        page.dict_put(
            "MediaBox",
            objects::rect_array(&doc, Rect::new(0.0, 0.0, 612.0, 792.0))?,
        )?;
        page.dict_put("Resources", resources)?;
        page.dict_put("Contents", stream)?;
        let page = doc.add_object(&page)?;
        doc.insert_page(doc.page_count()?, &page)?;
    }

    // A stamp on page 3 whose appearance draws a photograph into 150 pt.
    let mut page = doc.find_page(2)?;
    let mut stamp = doc.new_object_from_str(
        "<< /Type /Annot /Subtype /Stamp /Rect [72 150 222 300] /F 4 /Name /Approved >>",
    )?;
    let mut appearance = doc.new_dict()?;
    appearance.dict_put("N", stamp_ap)?;
    stamp.dict_put("AP", appearance)?;
    stamp.dict_put("P", page.clone())?;
    let stamp = doc.add_object(&stamp)?;
    let mut annots = doc.new_array()?;
    annots.array_push(stamp)?;
    page.dict_put("Annots", annots)?;
    Ok(doc)
}

/// A one-page document whose line of `text` is drawn with an embedded TrueType CIDFont
/// that has no `/ToUnicode`, as some tools write Georgian, Armenian and Indic text: the
/// text is known only from the font's own cmap. With `cid_to_gid_map` the CIDs are not
/// the glyph ids and a `/CIDToGIDMap` stream maps them; otherwise the map is `/Identity`.
/// Each character of `text` (in the Basic Multilingual Plane) has a glyph of its own, with
/// no outline. `aliases` are further code points the cmap maps to the glyph of a
/// character of `text` (code point, character).
pub fn unmapped_font_document(
    text: &str,
    aliases: &[(char, char)],
    cid_to_gid_map: bool,
) -> Result<PdfDocument> {
    let mut chars: Vec<char> = text.chars().collect();
    chars.sort_unstable();
    chars.dedup();
    let gid = |c: char| {
        chars
            .iter()
            .position(|x| *x == c)
            .map_or(0, |i| i as u16 + 1)
    };
    let mut mapping: Vec<(u16, u16)> = chars.iter().map(|c| (*c as u16, gid(*c))).collect();
    mapping.extend(aliases.iter().map(|(code, c)| (*code as u16, gid(*c))));
    let font = truetype_font(chars.len() as u16 + 1, &mapping);

    // CID 100 + n for glyph n with a CIDToGIDMap, the glyph id itself without.
    let cid = |c: char| if cid_to_gid_map { gid(c) + 100 } else { gid(c) };
    let shown: String = text.chars().map(|c| format!("{:04X}", cid(c))).collect();
    let content = format!("BT /F1 24 Tf 72 700 Td <{shown}> Tj ET");

    let mut doc = PdfDocument::new();
    let file_dict = doc.new_object_from_str(&format!("<< /Length1 {} >>", font.len()))?;
    let file = doc.add_stream(&Buffer::from_copied_bytes(&font)?, Some(&file_dict), false)?;
    let mut descriptor = doc.new_object_from_str(
        "<< /Type /FontDescriptor /FontName /AAAAAA+Unmapped /Flags 4 \
         /FontBBox [0 -200 600 800] /ItalicAngle 0 /Ascent 800 /Descent -200 \
         /CapHeight 700 /StemV 80 >>",
    )?;
    descriptor.dict_put("FontFile2", file)?;
    let descriptor = doc.add_object(&descriptor)?;
    let mut cid_font = doc.new_object_from_str(
        "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /AAAAAA+Unmapped \
         /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 600 >>",
    )?;
    cid_font.dict_put("FontDescriptor", descriptor)?;
    if cid_to_gid_map {
        let mut map = vec![0u8; (chars.len() + 101) * 2];
        for g in 1..=chars.len() {
            let at = (g + 100) * 2;
            map[at..at + 2].copy_from_slice(&(g as u16).to_be_bytes());
        }
        let map = doc.add_stream(&Buffer::from_copied_bytes(&map)?, None, false)?;
        cid_font.dict_put("CIDToGIDMap", map)?;
    } else {
        cid_font.dict_put("CIDToGIDMap", PdfObject::new_name("Identity")?)?;
    }
    let cid_font = doc.add_object(&cid_font)?;
    let mut type0 = doc.new_object_from_str(
        "<< /Type /Font /Subtype /Type0 /BaseFont /AAAAAA+Unmapped /Encoding /Identity-H >>",
    )?;
    let mut descendants = doc.new_array()?;
    descendants.array_push(cid_font)?;
    type0.dict_put("DescendantFonts", descendants)?;
    let type0 = doc.add_object(&type0)?;

    let stream = doc.add_stream(&Buffer::from_copied_bytes(content.as_bytes())?, None, false)?;
    let mut fonts = doc.new_dict()?;
    fonts.dict_put("F1", type0)?;
    let mut resources = doc.new_dict()?;
    resources.dict_put("Font", fonts)?;
    let mut page = doc.new_object_from_str("<< /Type /Page /MediaBox [0 0 612 792] >>")?;
    page.dict_put("Resources", resources)?;
    page.dict_put("Contents", stream)?;
    let page = doc.add_object(&page)?;
    doc.insert_page(0, &page)?;
    Ok(doc)
}

/// The smallest TrueType font FreeType loads: `glyphs` glyphs (glyph 0 is .notdef), all
/// without outlines and 600 units wide, and a Unicode cmap (format 4) of `mapping`
/// (code point, glyph id).
fn truetype_font(glyphs: u16, mapping: &[(u16, u16)]) -> Vec<u8> {
    let be16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_be_bytes());
    let be32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_be_bytes());

    let mut head = Vec::new();
    be32(&mut head, 0x0001_0000); // version
    be32(&mut head, 0x0001_0000); // fontRevision
    be32(&mut head, 0); // checkSumAdjustment
    be32(&mut head, 0x5F0F_3CF5); // magicNumber
    be16(&mut head, 0); // flags
    be16(&mut head, 1000); // unitsPerEm
    head.extend_from_slice(&[0; 16]); // created, modified
    for v in [0i16, -200, 600, 800] {
        be16(&mut head, v as u16); // xMin, yMin, xMax, yMax
    }
    be16(&mut head, 0); // macStyle
    be16(&mut head, 8); // lowestRecPPEM
    be16(&mut head, 2); // fontDirectionHint
    be16(&mut head, 0); // indexToLocFormat: short
    be16(&mut head, 0); // glyphDataFormat

    let mut hhea = Vec::new();
    be32(&mut hhea, 0x0001_0000);
    for v in [800i16, -200, 0] {
        be16(&mut hhea, v as u16); // ascender, descender, lineGap
    }
    be16(&mut hhea, 600); // advanceWidthMax
    hhea.extend_from_slice(&[0; 6]); // minLeftSideBearing, minRightSideBearing, xMaxExtent
    be16(&mut hhea, 1); // caretSlopeRise
    hhea.extend_from_slice(&[0; 14]); // caretSlopeRun, caretOffset, reserved, metricDataFormat
    be16(&mut hhea, glyphs); // numberOfHMetrics

    let mut maxp = Vec::new();
    be32(&mut maxp, 0x0001_0000);
    be16(&mut maxp, glyphs);
    maxp.extend_from_slice(&[0; 26]);

    let mut hmtx = Vec::new();
    for _ in 0..glyphs {
        be16(&mut hmtx, 600);
        be16(&mut hmtx, 0);
    }
    // Every glyph empty: all offsets 0.
    let loca = vec![0u8; (usize::from(glyphs) + 1) * 2];
    let glyf = vec![0u8; 4];

    let mut segments: Vec<(u16, u16)> = mapping.to_vec();
    segments.sort_unstable();
    segments.dedup_by_key(|s| s.0);
    let count = segments.len() as u16 + 1;
    let mut sub = Vec::new();
    be16(&mut sub, 4); // format
    be16(&mut sub, 16 + count * 8); // length
    be16(&mut sub, 0); // language
    be16(&mut sub, count * 2);
    let range = 2 * (1u16 << (15 - count.leading_zeros()));
    be16(&mut sub, range);
    be16(&mut sub, 15 - count.leading_zeros() as u16);
    be16(&mut sub, count * 2 - range);
    for (code, _) in &segments {
        be16(&mut sub, *code); // endCode
    }
    be16(&mut sub, 0xFFFF);
    be16(&mut sub, 0); // reservedPad
    for (code, _) in &segments {
        be16(&mut sub, *code); // startCode
    }
    be16(&mut sub, 0xFFFF);
    for (code, glyph) in &segments {
        be16(&mut sub, glyph.wrapping_sub(*code)); // idDelta
    }
    be16(&mut sub, 1);
    sub.extend(std::iter::repeat_n(0, usize::from(count) * 2)); // idRangeOffset
    let mut cmap = Vec::new();
    be16(&mut cmap, 0);
    be16(&mut cmap, 1);
    be16(&mut cmap, 3); // Windows
    be16(&mut cmap, 1); // Unicode BMP
    be32(&mut cmap, 12);
    cmap.extend(sub);

    let tables: [(&[u8; 4], Vec<u8>); 7] = [
        (b"cmap", cmap),
        (b"glyf", glyf),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"loca", loca),
        (b"maxp", maxp),
    ];
    let mut font = Vec::new();
    be32(&mut font, 0x0001_0000);
    be16(&mut font, tables.len() as u16);
    font.extend_from_slice(&[0, 64, 0, 2, 0, 48]); // searchRange, entrySelector, rangeShift
    let mut offset = 12 + 16 * tables.len();
    for (tag, data) in &tables {
        font.extend_from_slice(*tag);
        be32(&mut font, 0); // checksum (FreeType does not check it)
        be32(&mut font, offset as u32);
        be32(&mut font, data.len() as u32);
        offset += data.len().div_ceil(4) * 4;
    }
    for (_, data) in &tables {
        font.extend_from_slice(data);
        font.resize(font.len().div_ceil(4) * 4, 0);
    }
    font
}

/// A one-page document whose line of `codes` is drawn with an embedded symbolic Type 1
/// font (CFF) that has no `/ToUnicode` and names each glyph after its code (`/C65` for
/// code 65), as 3B2's Advent fonts do: the text is known only by reading the codes as
/// Adobe's standard encoding. Each code has a glyph of its own, with no outline.
pub fn code_named_font_document(codes: &[u8]) -> Result<PdfDocument> {
    let mut used = codes.to_vec();
    used.sort_unstable();
    used.dedup();
    let font = code_named_cff(&used);
    let shown: String = codes.iter().map(|c| format!("{c:02X}")).collect();
    let content = format!("BT /F1 24 Tf 72 700 Td <{shown}> Tj ET");

    let mut doc = PdfDocument::new();
    let file_dict = doc.new_object_from_str("<< /Subtype /Type1C >>")?;
    let file = doc.add_stream(&Buffer::from_copied_bytes(&font)?, Some(&file_dict), false)?;
    let mut descriptor = doc.new_object_from_str(
        "<< /Type /FontDescriptor /FontName /AAAAAA+Coded /Flags 4 \
         /FontBBox [0 -200 600 800] /ItalicAngle 0 /Ascent 800 /Descent -200 \
         /CapHeight 700 /StemV 80 >>",
    )?;
    descriptor.dict_put("FontFile3", file)?;
    let descriptor = doc.add_object(&descriptor)?;
    let widths = vec!["600"; 256].join(" ");
    let mut font = doc.new_object_from_str(&format!(
        "<< /Type /Font /Subtype /Type1 /BaseFont /AAAAAA+Coded /FirstChar 0 /LastChar 255 \
         /Widths [{widths}] /Encoding << /Type /Encoding /Differences [] >> >>"
    ))?;
    font.dict_put("FontDescriptor", descriptor)?;
    let font = doc.add_object(&font)?;

    let stream = doc.add_stream(&Buffer::from_copied_bytes(content.as_bytes())?, None, false)?;
    let mut fonts = doc.new_dict()?;
    fonts.dict_put("F1", font)?;
    let mut resources = doc.new_dict()?;
    resources.dict_put("Font", fonts)?;
    let mut page = doc.new_object_from_str("<< /Type /Page /MediaBox [0 0 612 792] >>")?;
    page.dict_put("Resources", resources)?;
    page.dict_put("Contents", stream)?;
    let page = doc.add_object(&page)?;
    doc.insert_page(0, &page)?;
    Ok(doc)
}

/// The smallest CFF font FreeType loads with a glyph for each of `codes` (sorted, at most
/// 255), named `C` and the code, in a built-in encoding that maps the code to it. Glyph 0
/// is .notdef; no glyph has an outline.
fn code_named_cff(codes: &[u8]) -> Vec<u8> {
    fn index(items: &[Vec<u8>]) -> Vec<u8> {
        let mut out = (items.len() as u16).to_be_bytes().to_vec();
        if items.is_empty() {
            return out;
        }
        out.push(2); // offSize
        let mut offset = 1u16;
        out.extend(offset.to_be_bytes());
        for item in items {
            offset += item.len() as u16;
            out.extend(offset.to_be_bytes());
        }
        for item in items {
            out.extend(item);
        }
        out
    }
    // A DICT integer in its five-byte form, so the offsets do not change the DICT's size.
    let int = |v: usize| {
        let mut b = vec![29];
        b.extend((v as i32).to_be_bytes());
        b
    };
    let top_dict = |charset: usize, encoding: usize, charstrings: usize, private: usize| {
        let mut d = Vec::new();
        d.extend(int(charset));
        d.push(15);
        d.extend(int(encoding));
        d.push(16);
        d.extend(int(charstrings));
        d.push(17);
        d.extend(int(2)); // the Private DICT's size
        d.extend(int(private));
        d.push(18);
        d
    };

    let header = [1u8, 0, 4, 4];
    let names = index(&[b"Coded".to_vec()]);
    let strings: Vec<Vec<u8>> = codes.iter().map(|c| format!("C{c}").into_bytes()).collect();
    let strings = index(&strings);
    let global_subrs = index(&[]);
    let mut charset = vec![0u8]; // format 0: a string id for each glyph after .notdef
    for i in 0..codes.len() {
        charset.extend((391 + i as u16).to_be_bytes()); // custom strings start at 391
    }
    let mut encoding = vec![0u8, codes.len() as u8]; // format 0: a code for each glyph
    encoding.extend(codes);
    let charstrings = index(&vec![vec![14u8]; codes.len() + 1]); // endchar
    let private = [139u8, 20]; // defaultWidthX 0

    let top_len = index(&[top_dict(0, 0, 0, 0)]).len();
    let charset_at = header.len() + names.len() + top_len + strings.len() + global_subrs.len();
    let encoding_at = charset_at + charset.len();
    let charstrings_at = encoding_at + encoding.len();
    let private_at = charstrings_at + charstrings.len();
    let top = index(&[top_dict(
        charset_at,
        encoding_at,
        charstrings_at,
        private_at,
    )]);

    let mut font = header.to_vec();
    for part in [
        names,
        top,
        strings,
        global_subrs,
        charset,
        encoding,
        charstrings,
    ] {
        font.extend(part);
    }
    font.extend(private);
    font
}

/// What [`acrobat_fill_sign_document`]'s items are, as Acrobat DC wrote them (2026-12-13):
/// subtype, text (for text items) and where the item's box is in view space, about.
pub const ACROBAT_FILL_SIGN_ITEMS: &[(&str, Option<&str>)] = &[
    ("text", Some("Mark")),
    ("x", None),
    ("check", None),
    ("dot", None),
    ("text", Some("13.12.2026")),
    ("text", Some("Some long comment\nthat has a second line")),
    ("signature", None),
    ("text", Some("123456")),
    ("roundrect", None),
    ("text", Some("An address in orange")),
    ("line", None),
];

/// A one-page document with Fill & Sign items as Acrobat DC writes them (read from a file
/// it made, 2026-12-13; ADR 0045): drawn into the page's content in a container
/// (`/ADBE_FillSign /Subtype /page`) of two (`/excludedFields`, and `/fields` with optional
/// content), each item a form XObject with Acrobat's `/ADBE_FillSign` keys, in the order of
/// [`ACROBAT_FILL_SIGN_ITEMS`]. Text in Helvetica (Acrobat embeds Arial), the comb text in
/// Courier, the signature a 2 × 2 picture with a soft mask.
pub fn acrobat_fill_sign_document() -> Result<PdfDocument> {
    let mut doc = PdfDocument::new();
    let helv = doc.new_object_from_str(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
    )?;
    let helv = doc.add_object(&helv)?;
    let courier = doc.new_object_from_str(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>",
    )?;
    let courier = doc.add_object(&courier)?;

    let stream = |doc: &mut PdfDocument, dict: &str, content: &str| -> Result<PdfObject> {
        let d = doc.new_object_from_str(dict)?;
        Ok(doc.add_stream(
            &Buffer::from_copied_bytes(content.as_bytes())?,
            Some(&d),
            false,
        )?)
    };
    let text_item = |doc: &mut PdfDocument,
                     font: &PdfObject,
                     size: f64,
                     color: [f64; 3],
                     extra: &str,
                     at: (f64, f64),
                     lines: &[&str],
                     width: f64|
     -> Result<PdfObject> {
        let joined = lines.join("\n");
        let hash = crate::fillsign::acrobat_hash(&joined);
        let n = lines.len() as f64;
        let mut content = String::from("0 TL\nq\nBT\n");
        for (i, line) in lines.iter().enumerate() {
            content += "/P BMC \n";
            if i == 0 {
                content += &format!(
                    "{} {} {} rg\n0 i \n/TT0 {size} Tf\n{extra} Tc 0 Tw 0 Ts 100 Tz 0 Tr 1 0 0 1 0 0 Tm\n",
                    color[0], color[1], color[2]
                );
            } else {
                content += &format!("0 -{size} TD\n");
            }
            content += &format!("({line})Tj\nEMC \n");
        }
        content += "ET\nQ\n";
        let spacing = if extra == "0" {
            String::new()
        } else {
            format!("/CharSpacing {extra} ")
        };
        let dict = format!(
            "<< /Type /XObject /Subtype /Form /FormType 1 \
             /BBox [0 {} {width} {}] /Matrix [1 0 0 1 {} {}] \
             /Resources << /ProcSet [/PDF /Text] >> \
             /ADBE_FillSign << /Type /FillSignData /Subtype /text /AutoWidth true /DetectedField true \
             {spacing}/FieldColor [{} {} {}] /Size [{width} {}] /Text {hash} >> >>",
            -0.325 * size - (n - 1.0) * size,
            1.04 * size,
            at.0,
            at.1,
            color[0],
            color[1],
            color[2],
            1.365 * size + (n - 1.0) * size,
        );
        let item = stream(doc, &dict, &content)?;
        let mut fonts = doc.new_dict()?;
        fonts.dict_put("TT0", font.clone())?;
        item.get_dict("Resources")?
            .ok_or_else(|| crate::Error::InvalidArgument("no resources".into()))?
            .dict_put("Font", fonts)?;
        Ok(item)
    };
    let shape =
        |doc: &mut PdfDocument, subtype: &str, bbox: [f64; 4], at: (f64, f64), content: &str| {
            stream(
                doc,
                &format!(
                    "<< /Type /XObject /Subtype /Form /FormType 1 /BBox [{} {} {} {}] \
                 /Matrix [1 0 0 1 {} {}] /Resources << >> \
                 /ADBE_FillSign << /Type /FillSignData /Subtype /{subtype} /DetectedField true \
                 /FieldColor [0 0 0] >> >>",
                    bbox[0], bbox[1], bbox[2], bbox[3], at.0, at.1
                ),
                content,
            )
        };

    let mut items = vec![
        text_item(
            &mut doc,
            &helv,
            12.0,
            [0.0; 3],
            "0",
            (96.9341, 701.922),
            &["Mark"],
            27.336,
        )?,
        shape(
            &mut doc,
            "x",
            [0.0, 0.0, 10.7984, 10.7983],
            (59.5165, 489.646),
            "0 TL\nq\nq\n1 0 0 1 1.0798 1.0798 cm\n0 0 0 RG\n1.08 w 1 J \n0 0 m\n8.639 8.639 l\n8.639 0 m\n0 8.639 l\nS\nQ\nQ\n",
        )?,
        shape(
            &mut doc,
            "check",
            [0.0, 0.0, 10.7984, 10.7983],
            (159.715, 489.646),
            "0 TL\nq\nq\n1 0 0 1 1.0798 5.3992 cm\n0 0 0 RG\n1.08 w 1 J \n0 0 m\n2.52 -4.319 l\n8.639 4.319 l\nS\nQ\nQ\n",
        )?,
        shape(
            &mut doc,
            "dot",
            [0.0, 0.0, 10.7984, 10.5472],
            (134.603, 457.753),
            "0 TL\nq\nq\n1 0 0 1 8.6387 5.2736 cm\n0 0 0 rg\n0 0 m\n0 1.747 -1.45 3.164 -3.24 3.164 c\n-5.029 3.164 -6.479 1.747 -6.479 0 c\n-6.479 -1.747 -5.029 -3.164 -3.24 -3.164 c\n-1.45 -3.164 0 -1.789 0 0 c\nh\nf\nQ\nQ\n",
        )?,
        text_item(
            &mut doc,
            &helv,
            12.0,
            [0.0; 3],
            "0",
            (330.0, 701.922),
            &["13.12.2026"],
            60.048,
        )?,
        text_item(
            &mut doc,
            &helv,
            12.0,
            [0.0; 3],
            "0",
            (103.714, 156.229),
            &["Some long comment", "that has a second line"],
            130.0,
        )?,
    ];
    // The signature: a picture in a unit square, scaled by the matrix (Acrobat's).
    let mask = stream(
        &mut doc,
        "<< /Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceGray /BitsPerComponent 8 >>",
        "\u{0}\u{7f}\u{7f}\u{0}",
    )?;
    let mut picture = stream(
        &mut doc,
        "<< /Type /XObject /Subtype /Image /Width 2 /Height 2 /ColorSpace /DeviceRGB /BitsPerComponent 8 >>",
        "\u{0}\u{0}\u{0}\u{0}\u{0}\u{0}\u{0}\u{0}\u{0}\u{0}\u{0}\u{0}",
    )?;
    picture.dict_put("SMask", mask)?;
    let signature = stream(
        &mut doc,
        "<< /Type /XObject /Subtype /Form /FormType 1 /BBox [0 1 1 0] \
         /Matrix [41.1013 0 0 45.7047 76.1323 293.266] /Resources << /ProcSet [/PDF /ImageC] >> \
         /ADBE_FillSign << /Type /FillSignData /Subtype /signature /AssetID (GlobalSignatureAsset1) \
         /FieldColor [0 0 0] /FieldOwner <00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff> >> >>",
        "0 TL\nq\nq\n/Im0 Do\nQ\nQ\n",
    )?;
    let mut images = doc.new_dict()?;
    images.dict_put("Im0", picture)?;
    signature
        .get_dict("Resources")?
        .ok_or_else(|| crate::Error::InvalidArgument("no resources".into()))?
        .dict_put("XObject", images)?;
    items.push(signature);
    items.push(text_item(
        &mut doc,
        &courier,
        14.0,
        [0.0; 3],
        "5.5793",
        (131.0, 526.0),
        &["123456"],
        83.8756,
    )?);
    items.push(shape(&mut doc, "roundrect", [0.0, 0.0, 62.53, 27.6237], (252.631, 482.363),
        "0 TL\nq\nq\n1 0 0 1 3 13.8119 cm\n0 0 0 RG\n3 w 1 J \n0 0 m\n0 -10.812 0 -10.812 10.812 -10.812 c\n45.718 -10.812 l\n56.53 -10.812 56.53 -10.812 56.53 0 c\n56.53 0 l\n56.53 10.812 56.53 10.812 45.718 10.812 c\n10.812 10.812 l\n0 10.812 0 10.812 0 0 c\n0 0 l\nS\nQ\nQ\n")?);
    let orange = text_item(
        &mut doc,
        &helv,
        9.0,
        [1.0, 0.439209, 0.00784302],
        "0",
        (104.217, 675.0),
        &["An address in orange"],
        90.0,
    )?;
    let line = shape(
        &mut doc,
        "line",
        [0.0, 0.0, 260.165, 15.3186],
        (54.7452, 220.0),
        "0 TL\nq\nq\n1 0 0 1 3 7.6593 cm\n0 0 0 RG\n3 w 1 J \n0 0 m\n254.165 0 l\nS\nQ\nQ\n",
    )?;
    items.push(line);

    // The containers: `excludedFields` draws all but the orange text, which `fields` draws
    // inside the "Adobe Fill & Sign" optional content.
    let container = |doc: &mut PdfDocument,
                     subtype: &str,
                     children: Vec<PdfObject>,
                     oc: Option<PdfObject>|
     -> Result<PdfObject> {
        let mut content = String::from("0 TL\nq\n");
        let mut xobjects = doc.new_dict()?;
        for (i, child) in children.into_iter().enumerate() {
            content += &format!("q\n0 Tc 0 Tw 0 Ts 100 Tz 0 Tr /Fm{i} Do\nQ\n");
            xobjects.dict_put(format!("Fm{i}").as_str(), child)?;
        }
        content += "Q\n";
        let mut c = stream(
            doc,
            &format!(
                "<< /Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 612 792] /Matrix [1 0 0 1 0 0] \
                 /Resources << >> /ADBE_FillSign << /Type /FillSignData /Subtype /{subtype} >> >>"
            ),
            &content,
        )?;
        c.get_dict("Resources")?
            .ok_or_else(|| crate::Error::InvalidArgument("no resources".into()))?
            .dict_put("XObject", xobjects)?;
        if let Some(oc) = oc {
            c.dict_put("OC", oc)?;
        }
        Ok(c)
    };
    let ocg = doc.new_object_from_str("<< /Type /OCG /Name (Adobe Fill & Sign) >>")?;
    let ocg = doc.add_object(&ocg)?;
    let mut ocmd = doc.new_object_from_str("<< /Type /OCMD >>")?;
    ocmd.dict_put("OCGs", ocg.clone())?;
    let ocmd = doc.add_object(&ocmd)?;
    let excluded = container(&mut doc, "excludedFields", items, None)?;
    let fields = container(&mut doc, "fields", vec![orange], Some(ocmd))?;
    let page_container = container(&mut doc, "page", vec![excluded, fields], None)?;

    let content = "BT /F1 16 Tf 50 750 Td (Application form) Tj ET\n\
                   BT /F1 10 Tf 60 700 Td (Name:) Tj ET\n\
                   60 100 390 70 re S\n\
                   /ADBE_FillSign BMC \nq\n1 w \n/Fm0 Do\nQ\nEMC \n";
    let content = doc.add_stream(&Buffer::from_copied_bytes(content.as_bytes())?, None, false)?;
    let mut fonts = doc.new_dict()?;
    fonts.dict_put("F1", helv)?;
    let mut xobjects = doc.new_dict()?;
    xobjects.dict_put("Fm0", page_container)?;
    let mut resources = doc.new_dict()?;
    resources.dict_put("Font", fonts)?;
    resources.dict_put("XObject", xobjects)?;
    let mut page = doc.new_dict()?;
    page.dict_put("Type", PdfObject::new_name("Page")?)?;
    page.dict_put(
        "MediaBox",
        objects::rect_array(&doc, Rect::new(0.0, 0.0, 612.0, 792.0))?,
    )?;
    page.dict_put("Resources", resources)?;
    page.dict_put("Contents", content)?;
    let page = doc.add_object(&page)?;
    doc.insert_page(0, &page)?;

    let mut catalog = doc.catalog()?;
    let info = doc.new_object_from_str("<< /Version 100 >>")?;
    catalog.dict_put("ADBE_FillSignInfo", info)?;
    let mut properties = doc.new_object_from_str("<< /D << /Order [] /RBGroups [] >> >>")?;
    let mut on = doc.new_array()?;
    on.array_push(ocg.clone())?;
    properties
        .get_dict("D")?
        .ok_or_else(|| crate::Error::InvalidArgument("no default configuration".into()))?
        .dict_put("ON", on)?;
    let mut groups = doc.new_array()?;
    groups.array_push(ocg)?;
    properties.dict_put("OCGs", groups)?;
    catalog.dict_put("OCProperties", properties)?;
    Ok(doc)
}
