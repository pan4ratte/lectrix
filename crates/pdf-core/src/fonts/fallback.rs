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
