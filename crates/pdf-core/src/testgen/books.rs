//! Small e-books for the tests of Create PDF (section 6.16), one of each kind: written here
//! from nothing, with a cover, chapters, a table of contents, notes that links lead to and
//! back from, a web address and a picture.

use crate::error::Result;
use crate::ffi::compress::encode_jpeg;

/// What every sample book calls itself.
pub const TITLE: &str = "The Lantern Keeper";
pub const AUTHOR: &str = "Ada Example";

/// A zip file of `files`, stored as they are.
pub fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    fn crc32(data: &[u8]) -> u32 {
        !data.iter().fold(!0u32, |crc, &b| {
            (0..8).fold(crc ^ u32::from(b), |c, _| {
                if c & 1 != 0 {
                    (c >> 1) ^ 0xEDB8_8320
                } else {
                    c >> 1
                }
            })
        })
    }
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, data) in files {
        let at = out.len() as u32;
        // What the file's own header and its entry in the directory both say.
        let mut facts = Vec::new();
        // The version needed, names in UTF-8, stored, no time.
        facts.extend([20, 0, 0, 8, 0, 0, 0, 0, 0x21, 0]);
        facts.extend(crc32(data).to_le_bytes());
        facts.extend((data.len() as u32).to_le_bytes());
        facts.extend((data.len() as u32).to_le_bytes());
        facts.extend((name.len() as u16).to_le_bytes());
        facts.extend([0, 0]);

        out.extend(b"PK\x03\x04");
        out.extend(&facts);
        out.extend(name.as_bytes());
        out.extend(*data);

        directory.extend(b"PK\x01\x02");
        directory.extend([20, 0]);
        directory.extend(&facts);
        directory.extend([0; 10]);
        directory.extend(at.to_le_bytes());
        directory.extend(name.as_bytes());
    }
    let at = out.len() as u32;
    let count = (files.len() as u16).to_le_bytes();
    out.extend(&directory);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count);
    out.extend(count);
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// A picture of `width` × `height` pixels in one color, as JPEG.
pub fn picture(width: usize, height: usize, color: [u8; 3]) -> Result<Vec<u8>> {
    encode_jpeg(&color.repeat(width * height), width, height, 3, 90, false)
}

/// The text of a chapter: `count` paragraphs, each with its number.
fn paragraphs(chapter: &str, count: usize) -> String {
    (1..=count)
        .map(|n| {
            format!(
                "<p>{chapter}, paragraph {n}. Every evening the keeper climbed the narrow stairs, \
                 trimmed the wick and counted the ships that passed the harbour, remembering their \
                 names and the weather they had brought with them.</p>"
            )
        })
        .collect()
}

/// An EPUB 3: a cover in an SVG wrapper, two chapters with a style of their own (its
/// lengths in pixels), notes, and the contents as a page.
pub fn epub() -> Result<Vec<u8>> {
    epub_with(&[])
}

/// The same book as a shop sells it: its chapters encrypted, as its list of them says.
/// (They are not really; Lectrix goes by the list.)
pub fn protected_epub() -> Result<Vec<u8>> {
    epub_with(&[(
        "META-INF/encryption.xml",
        br#"<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><EncryptedData xmlns="http://www.w3.org/2001/04/xmlenc#"><EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes128-cbc"/><CipherData><CipherReference URI="OPS/text/one.xhtml"/></CipherData></EncryptedData></encryption>"#,
    )])
}

fn epub_with(more: &[(&str, &[u8])]) -> Result<Vec<u8>> {
    let cover = picture(300, 400, [200, 60, 40])?;
    let lamp = picture(120, 60, [40, 160, 80])?;
    let package = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id" xml:lang="en">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
<dc:identifier id="id">urn:uuid:12345678-1234-1234-1234-123456789abc</dc:identifier>
<dc:title>{TITLE}</dc:title><dc:creator>{AUTHOR}</dc:creator><dc:language>en-GB</dc:language>
</metadata>
<manifest>
<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
<item id="cover" href="text/cover.xhtml" media-type="application/xhtml+xml" properties="svg"/>
<item id="c1" href="text/one.xhtml" media-type="application/xhtml+xml"/>
<item id="c2" href="text/chapter%20two.xhtml" media-type="application/xhtml+xml"/>
<item id="notes" href="text/notes.xhtml" media-type="application/xhtml+xml"/>
<item id="css" href="style.css" media-type="text/css"/>
<item id="cover-image" href="images/cover.jpg" media-type="image/jpeg" properties="cover-image"/>
<item id="lamp" href="images/lamp.jpg" media-type="image/jpeg"/>
</manifest>
<spine><itemref idref="cover"/><itemref idref="c1"/><itemref idref="c2"/><itemref idref="notes"/></spine>
</package>"#
    );
    let page = |title: &str, body: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n\
             <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\">\
             <head><title>{title}</title><link rel=\"stylesheet\" type=\"text/css\" href=\"../style.css\"/></head>\
             <body>{body}</body></html>"
        )
    };
    let nav = "<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>Contents</title></head><body>\
        <nav epub:type=\"toc\"><ol>\
        <li><a href=\"text/one.xhtml\">One: The Stairs</a><ol><li><a href=\"text/one.xhtml#wick\">The Wick</a></li></ol></li>\
        <li><a href=\"text/chapter%20two.xhtml\">Two: The Harbour</a></li>\
        <li><a href=\"text/notes.xhtml\">Notes</a></li>\
        </ol></nav></body></html>";
    let cover_page = page(
        "Cover",
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 300 400\">\
         <image width=\"300\" height=\"400\" xlink:href=\"../images/cover.jpg\"/></svg>",
    );
    let one = page(
        "One",
        &format!(
            "<h1>One: The Stairs</h1><p>The lamp was old<a id=\"back\" href=\"notes.xhtml#n1\">[1]</a> and the \
             <a href=\"https://example.com/lamps\">makers</a> long gone. \
             <a href=\"mailto:keeper@example.com\">Write to the keeper</a>, or read a chapter \
             <a href=\"missing.xhtml\">that was never written</a>.</p>{}\
             <h2 id=\"wick\">The Wick</h2>{}",
            paragraphs("One", 12),
            paragraphs("The Wick", 4)
        ),
    );
    let two = page(
        "Two",
        &format!(
            "<h1>Two: The Harbour</h1>{}<p><img src=\"../images/lamp.jpg\" alt=\"A lamp\"/></p>\
             <table><tr><th>Ship</th><th>Arrived</th></tr><tr><td>Heron</td><td>May</td></tr></table>",
            paragraphs("Two", 3)
        ),
    );
    let notes = page(
        "Notes",
        "<h1>Notes</h1><p id=\"n1\">1. It was lit first in 1887. <a href=\"one.xhtml#back\">Back</a></p>",
    );
    let mut files: Vec<(&str, &[u8])> = vec![
        ("mimetype", b"application/epub+zip"),
        (
            "META-INF/container.xml",
            br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OPS/book.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        ),
        ("OPS/book.opf", package.as_bytes()),
        ("OPS/nav.xhtml", nav.as_bytes()),
        (
            "OPS/style.css",
            b"body{margin:40px}h1{font-size:24px;text-align:center}p{font-size:16px;margin:0;text-indent:20px;text-align:justify}",
        ),
        ("OPS/text/cover.xhtml", cover_page.as_bytes()),
        ("OPS/text/one.xhtml", one.as_bytes()),
        ("OPS/text/chapter two.xhtml", two.as_bytes()),
        ("OPS/text/notes.xhtml", notes.as_bytes()),
        ("OPS/images/cover.jpg", &cover),
        ("OPS/images/lamp.jpg", &lamp),
    ];
    files.extend(more);
    Ok(zip(&files))
}

/// A FictionBook in Russian, written in windows-1251 as many are: parts with chapters, a
/// note, a verse, a picture and a cover.
pub fn fb2() -> Result<Vec<u8>> {
    fn base64(data: &[u8]) -> String {
        const DIGITS: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for group in data.chunks(3) {
            let bits = (0..3).fold(0u32, |b, i| {
                b << 8 | u32::from(group.get(i).copied().unwrap_or(0))
            });
            for i in 0..4 {
                out.push(if i <= group.len() {
                    DIGITS[(bits >> (18 - 6 * i) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        out
    }
    let text = |chapter: &str, count: usize| -> String {
        (1..=count)
            .map(|n| {
                format!(
                    "<p>{chapter}, абзац {n}. Каждый вечер смотритель поднимался по узкой лестнице, \
                     зажигал фонарь и пересчитывал корабли, проходившие мимо гавани, вспоминая их \
                     названия и погоду, которую они приносили с собой.</p>"
                )
            })
            .collect()
    };
    let book = format!(
        "<?xml version=\"1.0\" encoding=\"windows-1251\"?>\n\
         <FictionBook xmlns=\"http://www.gribuser.ru/xml/fictionbook/2.0\" xmlns:l=\"http://www.w3.org/1999/xlink\">\
         <description><title-info><genre>prose</genre><author><first-name>Ада</first-name><last-name>Примерова</last-name></author>\
         <book-title>Смотритель маяка</book-title><coverpage><image l:href=\"#cover.jpg\"/></coverpage><lang>ru</lang></title-info></description>\
         <body><title><p>Ада Примерова</p><p>Смотритель маяка</p></title>\
         <epigraph><p>Свет виден издалека.</p><text-author>Старая поговорка</text-author></epigraph>\
         <section><title><p>Часть первая</p></title>\
         <section><title><p>Лестница</p></title><p>Фонарь был старым<a l:href=\"#n1\" type=\"note\">[1]</a>.</p>{}</section>\
         <section><title><p>Гавань</p></title><image l:href=\"#lamp.jpg\"/>{}<poem><stanza><v>Огонь горит,</v><v>и море спит.</v></stanza></poem></section>\
         </section>\
         <section><title><p>Часть вторая</p></title>{}</section></body>\
         <body name=\"notes\"><title><p>Примечания</p></title><section id=\"n1\"><title><p>1</p></title><p>Его зажгли впервые в 1887 году.</p></section></body>\
         <binary id=\"cover.jpg\" content-type=\"image/jpeg\">{}</binary>\
         <binary id=\"lamp.jpg\" content-type=\"image/jpeg\">{}</binary></FictionBook>",
        text("Лестница", 8),
        text("Гавань", 2),
        text("Часть вторая", 2),
        base64(&picture(300, 400, [40, 60, 200])?),
        base64(&picture(120, 60, [40, 160, 80])?),
    );
    Ok(book
        .chars()
        .map(|c| match c {
            '\0'..='\x7f' => c as u8,
            'А'..='я' => (c as u32 - 0x410 + 0xC0) as u8,
            'ё' => 0xB8,
            _ => b'?',
        })
        .collect())
}

/// A MOBI file (version 6): the pages in one, cut by page breaks, links by position, a
/// cover, a picture and the contents in index records.
pub fn mobi() -> Result<Vec<u8>> {
    // The page, with places for the positions the links give.
    let page = format!(
        "<html><head><guide></guide></head><body>\
         <h1>One: The Stairs</h1><p width=\"0\">The lamp was old<a filepos=NNNNNNNNN1>[1]</a> and the \
         <a href=\"https://example.com/lamps\">makers</a> long gone.</p>{}<mbp:pagebreak/>\
         <h1>Two: The Harbour</h1><p align=\"center\"><img recindex=\"00002\"/></p>{}<mbp:pagebreak/>\
         <h2>Notes</h2><p>1. It was lit first in 1887. <a filepos=BBBBBBBBB1>Back</a></p></body></html>",
        paragraphs("One", 8),
        paragraphs("Two", 2)
    );
    let at = |what: &str| page.find(what).unwrap_or(0);
    let entries = [
        ("One: The Stairs", at("<h1>One")),
        ("Two: The Harbour", at("<h1>Two")),
        ("Notes", at("<h2>Notes")),
    ];
    let page = page
        .replace("NNNNNNNNN1", &format!("{:010}", at("<p>1. It")))
        .replace("BBBBBBBBB1", &format!("{:010}", at("<p width")));

    // The records: the head, the page, the pictures, then the contents' index.
    const TEXT_RECORD: usize = 4096;
    let text: Vec<Vec<u8>> = (page.as_bytes().chunks(TEXT_RECORD))
        .map(<[u8]>::to_vec)
        .collect();
    let first_picture = 1 + text.len();
    let index = first_picture + 2;

    let mut head = vec![0; 16 + 232];
    let mut put = |at: usize, value: u32| head[at..at + 4].copy_from_slice(&value.to_be_bytes());
    put(0, 1 << 16);
    put(4, page.len() as u32);
    put(8, (text.len() as u32) << 16 | TEXT_RECORD as u32);
    put(16, u32::from_be_bytes(*b"MOBI"));
    put(20, 232);
    put(24, 2);
    put(28, 65001);
    put(36, 6);
    put(108, first_picture as u32);
    put(128, 0x40);
    put(244, index as u32);
    let about: [(u32, &[u8]); 4] = [
        (100, AUTHOR.as_bytes()),
        (201, &[0, 0, 0, 0]),
        (503, TITLE.as_bytes()),
        (524, b"en"),
    ];
    head.extend(b"EXTH\0\0\0\0");
    head.extend((about.len() as u32).to_be_bytes());
    for (kind, value) in about {
        head.extend(kind.to_be_bytes());
        head.extend((value.len() as u32 + 8).to_be_bytes());
        head.extend(value);
    }

    let number = |mut value: usize| {
        let mut bytes = vec![0x80 | (value & 0x7F) as u8];
        while value > 0x7F {
            value >>= 7;
            bytes.insert(0, (value & 0x7F) as u8);
        }
        bytes
    };
    let mut shape = b"INDX".to_vec();
    shape.resize(56, 0);
    shape[4..8].copy_from_slice(&56u32.to_be_bytes());
    shape[24..28].copy_from_slice(&1u32.to_be_bytes());
    shape[52..56].copy_from_slice(&1u32.to_be_bytes());
    shape.extend(b"TAGX\0\0\0\x18\0\0\0\x01");
    // Tag 1, the position; tag 3, where the title is.
    shape.extend([1, 1, 1, 0, 3, 1, 2, 0, 0, 0, 0, 1]);
    let mut listed = b"INDX".to_vec();
    listed.resize(56, 0);
    let mut starts = b"IDXT".to_vec();
    let mut titles = Vec::new();
    for (i, (title, position)) in entries.iter().enumerate() {
        starts.extend((listed.len() as u16).to_be_bytes());
        listed.extend([1, b'0' + i as u8, 0b11]);
        listed.extend(number(*position));
        listed.extend(number(titles.len()));
        titles.extend(number(title.len()));
        titles.extend(title.as_bytes());
    }
    let ends = (listed.len() as u32).to_be_bytes();
    listed[20..24].copy_from_slice(&ends);
    listed[24..28].copy_from_slice(&(entries.len() as u32).to_be_bytes());
    listed.extend(starts);

    let mut records = vec![head];
    records.extend(text);
    records.push(picture(300, 400, [120, 40, 160])?);
    records.push(picture(120, 60, [40, 160, 80])?);
    records.extend([shape, listed, titles]);

    let mut out = b"The_Lantern_Keeper".to_vec();
    out.resize(60, 0);
    out.extend(b"BOOKMOBI");
    out.extend([0; 8]);
    out.extend((records.len() as u16).to_be_bytes());
    let mut at = 78 + 8 * records.len() + 2;
    for record in &records {
        out.extend((at as u32).to_be_bytes());
        out.extend([0; 4]);
        at += record.len();
    }
    out.extend([0, 0]);
    out.extend(records.concat());
    Ok(out)
}
