//! Installed fonts listed without a system font service (ADR 0046): from fontconfig's
//! `fc-list` where it is (Linux), else by reading the font files of the system's font
//! folders (macOS, and Linux without fontconfig). Reading a file takes only its table
//! directory and its `name`, `OS/2` and `head` tables, a few kilobytes, never its glyphs.
//!
//! Portable, so it is tested on every platform; `platform` picks the folders.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::index::{FontFace, Style};

/// How deep folders are walked under a font folder.
const MAX_DEPTH: usize = 6;
/// The most files read, so a folder full of fonts can't hold the index up for long.
const MAX_FILES: usize = 20_000;
/// The most bytes read of one table.
const MAX_TABLE: u32 = 1 << 20;

/// Every face of the font files in `dirs` and the folders under them, in the order found.
pub fn scan_dirs(dirs: &[PathBuf]) -> Vec<FontFace> {
    let mut files = Vec::new();
    for dir in dirs {
        walk(dir, 0, &mut files);
    }
    files.sort();
    files.dedup();
    files.iter().flat_map(|f| faces_of_file(f)).collect()
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() || (kind.is_symlink() && path.is_dir()) {
            walk(&path, depth + 1, out);
        } else if is_font_file(&path) && out.len() < MAX_FILES {
            out.push(path);
        }
    }
}

fn is_font_file(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "ttf" | "otf" | "ttc" | "otc"
        )
    })
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

fn read_at(file: &mut File, offset: u64, len: usize) -> Option<Vec<u8>> {
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = vec![0; len];
    file.read_exact(&mut buf).ok()?;
    Some(buf)
}

/// The faces of one font file (several in a collection); none for a file that can't be
/// read.
pub fn faces_of_file(path: &Path) -> Vec<FontFace> {
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let Some(head) = read_at(&mut file, 0, 12) else {
        return Vec::new();
    };
    let starts: Vec<u32> = if head.get(0..4) == Some(b"ttcf") {
        let count = u32_at(&head, 8).unwrap_or(0).min(256);
        read_at(&mut file, 12, 4 * count as usize)
            .map(|d| {
                (0..count as usize)
                    .filter_map(|i| u32_at(&d, 4 * i))
                    .collect()
            })
            .unwrap_or_default()
    } else {
        vec![0]
    };
    starts
        .iter()
        .enumerate()
        .filter_map(|(index, &start)| {
            let index = u32::try_from(index).ok()?;
            face_at(&mut file, start, path, index)
        })
        .collect()
}

fn face_at(file: &mut File, start: u32, path: &Path, index: u32) -> Option<FontFace> {
    let header = read_at(file, u64::from(start), 12)?;
    let version = u32_at(&header, 0)?;
    // TrueType, OpenType with CFF, and Apple's `true`.
    if version != 0x0001_0000
        && version != u32::from_be_bytes(*b"OTTO")
        && version != u32::from_be_bytes(*b"true")
    {
        return None;
    }
    let count = usize::from(u16_at(&header, 4)?);
    let dir = read_at(file, u64::from(start) + 12, 16 * count)?;
    let mut table = |tag: &[u8; 4]| -> Option<Vec<u8>> {
        (0..count).find_map(|i| {
            let rec = 16 * i;
            if dir.get(rec..rec + 4)? != tag {
                return None;
            }
            let offset = u32_at(&dir, rec + 8)?;
            let len = u32_at(&dir, rec + 12)?.min(MAX_TABLE);
            read_at(file, u64::from(offset), len as usize)
        })
    };
    let name = table(b"name")?;
    let os2 = table(b"OS/2");
    let head = table(b"head");
    describe(&name, os2.as_deref(), head.as_deref(), path, index)
}

/// A face from its `name`, `OS/2` and `head` tables.
fn describe(
    name: &[u8],
    os2: Option<&[u8]>,
    head: Option<&[u8]>,
    path: &Path,
    index: u32,
) -> Option<FontFace> {
    let names = names(name);
    // The typographic family (16) groups a family's weights as DirectWrite's does; the
    // legacy one (1) where there is none.
    let mut families: Vec<String> = Vec::new();
    for id in [16, 1] {
        for (_, text) in names.iter().filter(|(n, _)| *n == id) {
            if !families.contains(text) {
                families.push(text.clone());
            }
        }
        if !families.is_empty() {
            break;
        }
    }
    if families.is_empty() {
        return None;
    }
    let postscript_name = names
        .iter()
        .find(|(id, _)| *id == 6)
        .map(|(_, t)| {
            t.chars()
                .filter(|c| c.is_ascii_graphic())
                .collect::<String>()
        })
        .filter(|t| !t.is_empty());
    let weight = os2
        .and_then(|t| u16_at(t, 4))
        .filter(|w| (1..=1000).contains(w))
        .unwrap_or(400);
    let stretch = os2
        .and_then(|t| u16_at(t, 6))
        .and_then(|w| u8::try_from(w).ok())
        .filter(|w| (1..=9).contains(w))
        .unwrap_or(5);
    let selection = os2.and_then(|t| u16_at(t, 62)).unwrap_or(0);
    let mac_style = head.and_then(|t| u16_at(t, 44)).unwrap_or(0);
    let style = if selection & 0x0200 != 0 {
        Style::Oblique
    } else if selection & 0x0001 != 0 || (os2.is_none() && mac_style & 0x0002 != 0) {
        Style::Italic
    } else {
        Style::Normal
    };
    Some(FontFace {
        postscript_name,
        families,
        weight,
        stretch,
        style,
        path: path.to_path_buf(),
        index,
    })
}

/// The names of a `name` table, (name id, text), English first, then in table order.
fn names(name: &[u8]) -> Vec<(u16, String)> {
    let mut out: Vec<(bool, u16, String)> = Vec::new();
    let (Some(count), Some(strings)) = (u16_at(name, 2), u16_at(name, 4)) else {
        return Vec::new();
    };
    for i in 0..usize::from(count) {
        let rec = 6 + 12 * i;
        let (Some(platform), Some(encoding), Some(language), Some(id), Some(len), Some(off)) = (
            u16_at(name, rec),
            u16_at(name, rec + 2),
            u16_at(name, rec + 4),
            u16_at(name, rec + 6),
            u16_at(name, rec + 8),
            u16_at(name, rec + 10),
        ) else {
            break;
        };
        if !matches!(id, 1 | 6 | 16) {
            continue;
        }
        let at = usize::from(strings) + usize::from(off);
        let Some(bytes) = name.get(at..at + usize::from(len)) else {
            continue;
        };
        let (text, english) = match platform {
            // Unicode, and Windows' Unicode encodings: UTF-16BE.
            0 => (utf16(bytes), true),
            3 if encoding == 1 || encoding == 10 => (utf16(bytes), language == 0x0409),
            // Macintosh Roman, ASCII in practice.
            1 if encoding == 0 => (
                bytes.iter().map(|&b| char::from(b)).collect(),
                language == 0,
            ),
            _ => continue,
        };
        let text = text.trim().to_owned();
        if !text.is_empty() {
            out.push((english, id, text));
        }
    }
    // A stable sort keeps the table's order within each group.
    out.sort_by_key(|(english, _, _)| !english);
    out.into_iter().map(|(_, id, text)| (id, text)).collect()
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_be_bytes(c))
        .collect();
    String::from_utf16_lossy(&units)
}

/// The faces `fc-list` printed with [`FC_LIST_FORMAT`]: a line a face, its fields
/// separated by tabs. Named instances of variable fonts (an index past the file's faces)
/// are left out: the file's own face stands for them.
pub fn parse_fc_list(out: &str) -> Vec<FontFace> {
    out.lines().filter_map(parse_fc_line).collect()
}

/// What `fc-list --format` prints of each face: file, index, PostScript name, weight,
/// width, slant and families.
pub const FC_LIST_FORMAT: &str =
    "%{file}\\t%{index}\\t%{postscriptname}\\t%{weight}\\t%{width}\\t%{slant}\\t%{family}\\n";

fn parse_fc_line(line: &str) -> Option<FontFace> {
    let mut fields = line.split('\t');
    let path = PathBuf::from(fields.next().filter(|f| !f.is_empty())?);
    if !is_font_file(&path) {
        return None;
    }
    let index: u32 = fields.next()?.trim().parse().ok()?;
    if index > 0xFFFF {
        return None;
    }
    let postscript_name = fields
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let weight = fc_weight(first_number(fields.next()?)?);
    let stretch = fc_width(first_number(fields.next()?)?);
    let slant = first_number(fields.next()?)?;
    let families = fc_list_values(fields.next()?);
    if families.is_empty() {
        return None;
    }
    Some(FontFace {
        postscript_name,
        families,
        weight,
        stretch,
        style: if slant >= 110.0 {
            Style::Oblique
        } else if slant >= 100.0 {
            Style::Italic
        } else {
            Style::Normal
        },
        path,
        index,
    })
}

/// A number, or the first of a range ("[100 900]") as fontconfig gives a variable font's.
fn first_number(field: &str) -> Option<f64> {
    field
        .trim()
        .trim_start_matches('[')
        .split([' ', ']'])
        .next()?
        .parse()
        .ok()
}

/// Fontconfig's weight scale to OpenType's (fontconfig's `FcWeightToOpenType`).
fn fc_weight(w: f64) -> u16 {
    const MAP: [(f64, f64); 11] = [
        (0.0, 100.0),
        (40.0, 200.0),
        (50.0, 300.0),
        (55.0, 350.0),
        (75.0, 380.0),
        (80.0, 400.0),
        (100.0, 500.0),
        (180.0, 600.0),
        (200.0, 700.0),
        (205.0, 800.0),
        (210.0, 900.0),
    ];
    let w = w.clamp(0.0, 215.0);
    let (mut lo, mut hi) = (MAP[0], MAP[MAP.len() - 1]);
    for pair in MAP.windows(2) {
        if w >= pair[0].0 && w <= pair[1].0 {
            (lo, hi) = (pair[0], pair[1]);
            break;
        }
    }
    let t = if hi.0 > lo.0 {
        (w - lo.0) / (hi.0 - lo.0)
    } else {
        0.0
    };
    // Within 1..=1000, so the cast keeps it.
    (lo.1 + t * (hi.1 - lo.1)).round().clamp(1.0, 1000.0) as u16
}

/// Fontconfig's width (100 normal) to OpenType's width class (5 normal).
fn fc_width(w: f64) -> u8 {
    const CLASSES: [f64; 9] = [50.0, 62.5, 75.0, 87.5, 100.0, 112.5, 125.0, 150.0, 200.0];
    let mut best = 4;
    for (i, c) in CLASSES.iter().enumerate() {
        if (w - c).abs() < (w - CLASSES[best]).abs() {
            best = i;
        }
    }
    // At most 9.
    best as u8 + 1
}

/// A fontconfig list ("Noto Sans,Noto Sans Regular"), commas inside a value escaped
/// with a backslash.
fn fc_list_values(field: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            ',' => {
                let v = cur.trim().to_owned();
                if !v.is_empty() && !out.contains(&v) {
                    out.push(v);
                }
                cur.clear();
            }
            c => cur.push(c),
        }
    }
    let v = cur.trim().to_owned();
    if !v.is_empty() && !out.contains(&v) {
        out.push(v);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fc_list_lines_are_read() {
        let out = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf\t0\tDejaVuSans-Bold\t200\t100\t0\tDejaVu Sans\n\
                   /usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc\t2\tNotoSansCJKjp-Regular\t80\t100\t0\tNoto Sans CJK JP,Noto Sans CJK JP Regular\n\
                   /usr/share/fonts/x/Var.ttf\t65536\tVar-Light\t50\t100\t0\tVar\n\
                   /usr/share/fonts/x/Var.ttf\t0\t\t[0 210]\t[75 100]\t100\tVar\\, Inc\n\
                   /usr/share/fonts/X11/misc/6x13.pcf.gz\t0\t\t80\t100\t0\tFixed\n";
        let faces = parse_fc_list(out);
        assert_eq!(faces.len(), 3);
        assert_eq!(faces[0].weight, 700);
        assert_eq!(faces[0].stretch, 5);
        assert_eq!(faces[0].postscript_name.as_deref(), Some("DejaVuSans-Bold"));
        assert_eq!(faces[1].index, 2);
        assert_eq!(
            faces[1].families,
            ["Noto Sans CJK JP", "Noto Sans CJK JP Regular"]
        );
        assert_eq!(faces[1].weight, 400);
        assert_eq!(faces[2].families, ["Var, Inc"]);
        assert_eq!(faces[2].style, Style::Italic);
        assert_eq!(faces[2].weight, 100);
        assert_eq!(faces[2].stretch, 3);
        assert_eq!(faces[2].postscript_name, None);
    }

    #[test]
    fn weights_and_widths_map_to_opentype() {
        assert_eq!(fc_weight(80.0), 400);
        assert_eq!(fc_weight(200.0), 700);
        assert_eq!(fc_weight(210.0), 900);
        assert_eq!(fc_weight(0.0), 100);
        assert_eq!(fc_width(100.0), 5);
        assert_eq!(fc_width(75.0), 3);
        assert_eq!(fc_width(200.0), 9);
    }

    /// A font file with only the tables the scan reads: names (Windows English family
    /// and PostScript name, a typographic family, a French family), `OS/2` and `head`.
    fn font_file() -> Vec<u8> {
        let utf16 = |s: &str| {
            s.encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect::<Vec<u8>>()
        };
        let records: [(u16, u16, &str); 4] = [
            (0x040C, 1, "Écriture"),
            (0x0409, 1, "Scribble Light"),
            (0x0409, 6, "Scribble-LightItalic"),
            (0x0409, 16, "Scribble"),
        ];
        let mut strings = Vec::new();
        let mut name = Vec::new();
        name.extend_from_slice(&0u16.to_be_bytes());
        name.extend_from_slice(&(records.len() as u16).to_be_bytes());
        name.extend_from_slice(&(6 + 12 * records.len() as u16).to_be_bytes());
        for (language, id, text) in records {
            let bytes = utf16(text);
            for v in [
                3u16,
                1,
                language,
                id,
                bytes.len() as u16,
                strings.len() as u16,
            ] {
                name.extend_from_slice(&v.to_be_bytes());
            }
            strings.extend_from_slice(&bytes);
        }
        name.extend_from_slice(&strings);
        let mut os2 = vec![0u8; 78];
        os2[4..6].copy_from_slice(&300u16.to_be_bytes());
        os2[6..8].copy_from_slice(&4u16.to_be_bytes());
        os2[62..64].copy_from_slice(&1u16.to_be_bytes());
        let head = vec![0u8; 54];
        let tables: [(&[u8; 4], Vec<u8>); 3] = [(b"OS/2", os2), (b"head", head), (b"name", name)];
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(tables.len() as u16).to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        let mut offset = 12 + 16 * tables.len();
        let mut body = Vec::new();
        for (tag, data) in &tables {
            out.extend_from_slice(*tag);
            out.extend_from_slice(&0u32.to_be_bytes());
            out.extend_from_slice(&(offset as u32).to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            body.extend_from_slice(data);
            offset += data.len();
        }
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn font_files_are_read_without_a_font_service() {
        let dir = std::env::temp_dir().join(format!("lectrix-scan-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("Scribble.TTF"), font_file()).unwrap();
        std::fs::write(dir.join("notes.txt"), b"not a font").unwrap();
        std::fs::write(dir.join("broken.ttf"), b"\0\x01\0\0").unwrap();
        let faces = scan_dirs(std::slice::from_ref(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(faces.len(), 1, "{faces:?}");
        let face = &faces[0];
        // The typographic family, English first.
        assert_eq!(face.families, ["Scribble"]);
        assert_eq!(
            face.postscript_name.as_deref(),
            Some("Scribble-LightItalic")
        );
        assert_eq!(face.weight, 300);
        assert_eq!(face.stretch, 4);
        assert_eq!(face.style, Style::Italic);
        assert_eq!(face.index, 0);
    }

    #[cfg(windows)]
    #[test]
    fn the_scan_finds_what_directwrite_finds() {
        // Windows' own fonts, read as macOS's are: Arial is found with its bold and italic.
        let windir =
            std::env::var_os("WINDIR").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
        let faces = scan_dirs(&[windir.join("Fonts")]);
        let index = super::super::index::FontIndex::new(faces);
        let regular = index.best_match("Arial", false, false).unwrap();
        assert_eq!(regular.postscript_name.as_deref(), Some("ArialMT"));
        let bold_italic = index.best_match("arial", true, true).unwrap();
        assert_eq!(bold_italic.weight, 700);
        assert_eq!(bold_italic.style, Style::Italic);
        assert!(index.by_postscript("TimesNewRomanPSMT").is_some());
    }
}
