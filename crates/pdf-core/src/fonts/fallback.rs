//! Installed fonts that Lectrix embeds, in subsets, where a document has no font for text
//! it writes: the values of form fields (ADR 0038). Only TrueType fonts (`glyf` outlines)
//! whose license allows embedding and subsetting are used.
//!
//! Candidates come from the installed-font index (ADR 0005) by family, in an order that
//! puts a font like the field's own first, then fonts for other scripts; then from
//! font files every system of a kind has in known places (`platform::fallback_font_files`),
//! for platforms whose index is still empty.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use super::installed_fonts;
use super::sfnt::Sfnt;

/// What kind of font a field asks for, to pick a fallback that looks like it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Sans,
    Serif,
    Mono,
}

impl Look {
    /// The look of a font named `name` in a PDF (`/BaseFont` or a `/DA` resource name).
    pub fn of(name: &str) -> Look {
        let n = name.to_ascii_lowercase();
        if n.contains("cour") || n.contains("mono") || n.contains("consol") {
            Look::Mono
        } else if n.contains("times")
            || n.contains("tiro")
            || n.contains("roman")
            || n.contains("serif") && !n.contains("sans")
            || n.contains("georgia")
            || n.contains("garamond")
            || n.contains("cambria")
            || n.contains("minion")
        {
            Look::Serif
        } else {
            Look::Sans
        }
    }
}

/// Families tried first for a look.
fn look_families(look: Look) -> &'static [&'static str] {
    match look {
        Look::Sans => &[
            "Arial",
            "Liberation Sans",
            "Arimo",
            "DejaVu Sans",
            "Noto Sans",
        ],
        Look::Serif => &[
            "Times New Roman",
            "Liberation Serif",
            "Tinos",
            "DejaVu Serif",
            "Noto Serif",
        ],
        Look::Mono => &[
            "Courier New",
            "Liberation Mono",
            "Cousine",
            "DejaVu Sans Mono",
            "Noto Sans Mono",
        ],
    }
}

/// Families with wide coverage and for other scripts, tried after the look's own. CJK
/// families come in the order of the text's language (`cjk_first`).
const BROAD: &[&str] = &[
    "Segoe UI",
    "Tahoma",
    "Microsoft Sans Serif",
    "Arial Unicode MS",
    "DejaVu Sans",
    "Noto Sans",
    "Nirmala UI",
    "Leelawadee UI",
    "Ebrima",
    "Gadugi",
    "Myanmar Text",
    "Mongolian Baiti",
    "Javanese Text",
    "Sylfaen",
    "Segoe UI Historic",
    "Segoe UI Symbol",
];

const CHINESE: &[&str] = &[
    "Microsoft YaHei",
    "SimSun",
    "Microsoft JhengHei",
    "WenQuanYi Micro Hei",
    "Droid Sans Fallback",
];
const JAPANESE: &[&str] = &["Yu Gothic", "Meiryo", "MS Gothic"];
const KOREAN: &[&str] = &["Malgun Gothic", "Gulim"];

/// One face of an installed font file, read once per process.
pub struct Face {
    pub data: Arc<Vec<u8>>,
    pub index: u32,
    /// The PostScript name, for the PDF font's name.
    pub name: String,
}

impl Face {
    pub fn sfnt(&self) -> Option<Sfnt<'_>> {
        Sfnt::parse(&self.data, self.index)
    }
}

/// Faces read so far by file and index (`None`: not usable).
type Cache = Mutex<HashMap<(PathBuf, u32), Option<Arc<Face>>>>;

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// The face at `path`, if it is a TrueType font that may be embedded and subset.
fn load(path: &Path, index: u32) -> Option<Arc<Face>> {
    let key = (path.to_path_buf(), index);
    let mut cache = cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(face) = cache.get(&key) {
        return face.clone();
    }
    let face = std::fs::read(path).ok().and_then(|data| {
        let sfnt = Sfnt::parse(&data, index)?;
        if !sfnt.embeddable() {
            return None;
        }
        let name = sfnt
            .postscript_name()
            .unwrap_or_else(|| "LectrixFallback".into());
        Some(Arc::new(Face {
            data: Arc::new(data),
            index,
            name,
        }))
    });
    cache.insert(key, face.clone());
    face
}

/// The order CJK families are tried in for `text`: Japanese if it has kana, Korean if it
/// has Hangul, Chinese otherwise.
fn cjk_first(text: &str) -> [&'static [&'static str]; 3] {
    let has = |lo: u32, hi: u32| text.chars().any(|c| (lo..=hi).contains(&u32::from(c)));
    if has(0x3040, 0x30FF) {
        [JAPANESE, CHINESE, KOREAN]
    } else if has(0x1100, 0x11FF) || has(0xAC00, 0xD7AF) || has(0x3130, 0x318F) {
        [KOREAN, CHINESE, JAPANESE]
    } else {
        [CHINESE, JAPANESE, KOREAN]
    }
}

/// The candidate faces for `text` written in a font of `look`, in the order they are tried.
pub fn candidates(look: Look, text: &str) -> Vec<Arc<Face>> {
    let index = installed_fonts();
    let mut families: Vec<&str> = look_families(look).to_vec();
    families.extend_from_slice(BROAD);
    for group in cjk_first(text) {
        families.extend_from_slice(group);
    }
    let mut out: Vec<Arc<Face>> = Vec::new();
    let mut push = |face: Option<Arc<Face>>| {
        if let Some(face) = face
            && !out.iter().any(|f| Arc::ptr_eq(f, &face))
        {
            out.push(face);
        }
    };
    for family in families {
        if let Some(entry) = index.best_match(family, false, false) {
            push(load(&entry.path, entry.index));
        }
    }
    for file in crate::platform::fallback_font_files(look) {
        push(load(Path::new(file), 0));
    }
    out
}

/// The regular face of the installed family `family` (any case), if it is a TrueType font
/// that may be embedded and subset: a typed signature's font (Fill & Sign).
pub fn family_face(family: &str) -> Option<Arc<Face>> {
    let entry = installed_fonts().best_match(family, false, false)?;
    load(&entry.path, entry.index)
}

/// The families of installed fonts Fill & Sign's text can be written in (section 6.15):
/// those whose regular face is a TrueType font that may be embedded and subset, with Latin
/// letters, sorted by name, without the vertical forms of CJK fonts ("@…"). Found once a
/// process, reading only the parts of the files that say so.
pub fn text_families() -> &'static [String] {
    &text_fonts().0
}

/// The family of [`text_families`] whose regular face's file names itself `postscript`
/// (its `name` table, which the system's list of fonts may not give as it is).
pub fn text_family_of(postscript: &str) -> Option<&'static str> {
    text_fonts().1.get(postscript).map(String::as_str)
}

type TextFonts = (Vec<String>, HashMap<String, String>);

fn text_fonts() -> &'static TextFonts {
    static FONTS: OnceLock<TextFonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let index = installed_fonts();
        let mut families = Vec::new();
        let mut names = HashMap::new();
        for family in index.family_names() {
            if family.starts_with('@') {
                continue;
            }
            let Some(face) = index.best_match(family, false, false) else {
                continue;
            };
            if let Some(name) = writes_text(&face.path, face.index) {
                families.push(family.to_owned());
                if let Some(name) = name {
                    names.entry(name).or_insert_with(|| family.to_owned());
                }
            }
        }
        families.sort_by_key(|f| f.to_lowercase());
        (families, names)
    })
}

/// Whether face `index` of the font file at `path` can write text: a TrueType font that
/// may be embedded and subset, with glyphs for "Aa"; if it can, its PostScript name, if it
/// has one. Reads the file's table directory and the tables that tell, not the whole file.
fn writes_text(path: &Path, index: u32) -> Option<Option<String>> {
    use std::fs::File;
    use std::io::{Read, Seek, SeekFrom};
    let read_at = |file: &mut File, buf: &mut [u8], at: u64| -> Option<()> {
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(buf).ok()
    };
    let probe = || -> Option<Option<String>> {
        let mut file = File::open(path).ok()?;
        let len = usize::try_from(file.metadata().ok()?.len()).ok()?;
        let be32 = |b: &[u8], at: usize| -> Option<usize> {
            Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?) as usize)
        };
        // A sparse copy of the file: what parsing reads is filled in, the rest is zeros.
        let mut data = vec![0u8; len];
        read_at(&mut file, data.get_mut(..len.min(16))?, 0)?;
        let start = if data.get(0..4)? == b"ttcf" {
            let count = be32(&data, 8)?;
            if index as usize >= count {
                return None;
            }
            let at = 12 + 4 * index as usize;
            read_at(&mut file, data.get_mut(at..at + 4)?, at as u64)?;
            be32(&data, at)?
        } else {
            0
        };
        read_at(&mut file, data.get_mut(start..start + 12)?, start as u64)?;
        let count = usize::from(u16::from_be_bytes(
            data.get(start + 4..start + 6)?.try_into().ok()?,
        ));
        let dir = start + 12;
        read_at(&mut file, data.get_mut(dir..dir + 16 * count)?, dir as u64)?;
        for i in 0..count {
            let rec = dir + 16 * i;
            let tag = data.get(rec..rec + 4)?.to_vec();
            if matches!(&tag[..], b"OS/2" | b"cmap" | b"maxp" | b"head" | b"name") {
                let (offset, size) = (be32(&data, rec + 8)?, be32(&data, rec + 12)?);
                let end = offset.checked_add(size)?;
                read_at(&mut file, data.get_mut(offset..end)?, offset as u64)?;
            }
        }
        let sfnt = Sfnt::parse(&data, index)?;
        let writes =
            sfnt.embeddable() && sfnt.glyph_index('A').is_some() && sfnt.glyph_index('a').is_some();
        writes.then(|| sfnt.postscript_name())
    };
    probe()
}

/// Families of installed fonts that look handwritten, for typed signatures (Fill & Sign),
/// in the order they are offered: those of `HANDWRITING` that are installed and can be
/// embedded and that have the letters of `sample`.
pub fn handwriting_families(sample: &str) -> Vec<String> {
    HANDWRITING
        .iter()
        .filter(|family| {
            family_face(family).is_some_and(|face| {
                face.sfnt()
                    .is_some_and(|s| sample.chars().all(|c| s.glyph_index(c).is_some()))
            })
        })
        .map(|family| (*family).to_owned())
        .collect()
}

/// Handwriting and script fonts of Windows, Office, macOS and Linux distributions, those
/// most installed first.
const HANDWRITING: &[&str] = &[
    "Segoe Script",
    "Segoe Print",
    "Ink Free",
    "Gabriola",
    "Monotype Corsiva",
    "Lucida Handwriting",
    "Brush Script MT",
    "Freestyle Script",
    "Bradley Hand ITC",
    "Kristen ITC",
    "Mistral",
    "Vladimir Script",
    "Edwardian Script ITC",
    "French Script MT",
    "Snell Roundhand",
    "Apple Chancery",
    "Bradley Hand",
    "Noteworthy",
    "Caveat",
    "Marck Script",
    "Bad Script",
    "Dancing Script",
    "Kalam",
    "Z003",
    "URW Chancery L",
    "TeX Gyre Chorus",
    "Purisa",
];

/// For each character of `text`, the first of `faces` that has a glyph for it, with the
/// glyph; `None` for a character none has. Spaces and line breaks are looked up too.
pub fn assign(faces: &[Arc<Face>], text: &str) -> Vec<Option<(usize, u16)>> {
    let parsed: Vec<Option<Sfnt<'_>>> = faces.iter().map(|f| f.sfnt()).collect();
    text.chars()
        .map(|c| {
            parsed
                .iter()
                .enumerate()
                .find_map(|(i, f)| f.as_ref().and_then(|f| f.glyph_index(c)).map(|g| (i, g)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_are_told_from_font_names() {
        assert_eq!(Look::of("Helv"), Look::Sans);
        assert_eq!(Look::of("ArialMT"), Look::Sans);
        assert_eq!(Look::of("TiRo"), Look::Serif);
        assert_eq!(Look::of("TimesNewRomanPSMT"), Look::Serif);
        assert_eq!(Look::of("NotoSerif-Regular"), Look::Serif);
        assert_eq!(Look::of("NotoSans-Regular"), Look::Sans);
        assert_eq!(Look::of("Cour"), Look::Mono);
        assert_eq!(Look::of("DejaVuSansMono"), Look::Mono);
    }

    #[test]
    fn cjk_families_follow_the_text() {
        assert_eq!(cjk_first("東京")[0], CHINESE);
        assert_eq!(cjk_first("東京です")[0], JAPANESE);
        assert_eq!(cjk_first("서울")[0], KOREAN);
    }
}
