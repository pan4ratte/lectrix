//! The installed font for a script that a book's own font, or the built-in one in its place,
//! has no letters of (ADR 0048): Hebrew, Arabic and Greek with its accents in a book set in
//! Latin letters, a transliteration's dots and macrons, an Indian language, symbols.

use mupdf_sys::*;

use super::index::FontFace;
use super::sfnt::Sfnt;
use super::{font_data, installed_fonts};

/// Letters a font for the script must have, and families made for it, if the general ones
/// are not enough.
fn wanted(script: u32) -> Option<(&'static str, &'static [&'static str])> {
    const INDIC: &[&str] = &["Nirmala UI", "Nirmala Text", "Mangal", "Noto Sans"];
    Some(match script {
        UCDN_SCRIPT_COMMON => ("\u{2192}\u{2713}", SYMBOLS),
        UCDN_SCRIPT_INHERITED => ("\u{301}\u{323}\u{304}", &[]),
        UCDN_SCRIPT_LATIN => ("\u{1e25}\u{1e6d}\u{101}\u{1ebf}", &[]),
        UCDN_SCRIPT_GREEK => ("\u{1f04}\u{1fb3}\u{1fc6}\u{3c9}", &[]),
        UCDN_SCRIPT_CYRILLIC => ("\u{44f}\u{463}\u{475}", &[]),
        UCDN_SCRIPT_ARMENIAN => ("\u{561}\u{586}", &["Sylfaen", "Noto Sans Armenian"]),
        UCDN_SCRIPT_HEBREW => (
            "\u{5d0}\u{5ea}\u{5b8}",
            &["Noto Serif Hebrew", "Noto Sans Hebrew"],
        ),
        UCDN_SCRIPT_ARABIC => (
            "\u{627}\u{64a}\u{64e}",
            &["Noto Naskh Arabic", "Noto Sans Arabic"],
        ),
        UCDN_SCRIPT_SYRIAC => ("\u{710}\u{72c}", &["Estrangelo Edessa", "Noto Sans Syriac"]),
        UCDN_SCRIPT_THAANA => ("\u{780}\u{7a6}", &["MV Boli", "Noto Sans Thaana"]),
        UCDN_SCRIPT_DEVANAGARI => ("\u{915}\u{94d}\u{93f}", INDIC),
        UCDN_SCRIPT_BENGALI => ("\u{995}\u{9cd}", INDIC),
        UCDN_SCRIPT_GURMUKHI => ("\u{a15}\u{a4d}", INDIC),
        UCDN_SCRIPT_GUJARATI => ("\u{a95}\u{acd}", INDIC),
        UCDN_SCRIPT_ORIYA => ("\u{b15}\u{b4d}", INDIC),
        UCDN_SCRIPT_TAMIL => ("\u{b95}\u{bcd}", INDIC),
        UCDN_SCRIPT_TELUGU => ("\u{c15}\u{c4d}", INDIC),
        UCDN_SCRIPT_KANNADA => ("\u{c95}\u{ccd}", INDIC),
        UCDN_SCRIPT_MALAYALAM => ("\u{d15}\u{d4d}", INDIC),
        UCDN_SCRIPT_SINHALA => ("\u{d9a}\u{dca}", INDIC),
        UCDN_SCRIPT_THAI => ("\u{e01}\u{e31}", &["Leelawadee UI", "Noto Sans Thai"]),
        UCDN_SCRIPT_LAO => ("\u{e81}\u{eb1}", &["Leelawadee UI", "Noto Sans Lao"]),
        UCDN_SCRIPT_TIBETAN => (
            "\u{f40}\u{f72}",
            &["Microsoft Himalaya", "Noto Serif Tibetan"],
        ),
        UCDN_SCRIPT_MYANMAR => ("\u{1000}\u{1031}", &["Myanmar Text", "Noto Sans Myanmar"]),
        UCDN_SCRIPT_GEORGIAN => ("\u{10d0}\u{10f0}", &["Sylfaen", "Noto Sans Georgian"]),
        UCDN_SCRIPT_ETHIOPIC => (
            "\u{1200}\u{1355}",
            &["Ebrima", "Nyala", "Noto Sans Ethiopic"],
        ),
        UCDN_SCRIPT_KHMER => ("\u{1780}\u{17c1}", &["Leelawadee UI", "Noto Sans Khmer"]),
        UCDN_SCRIPT_MONGOLIAN => ("\u{1820}", &["Mongolian Baiti", "Noto Sans Mongolian"]),
        UCDN_SCRIPT_RUNIC => ("\u{16a0}", HISTORIC),
        UCDN_SCRIPT_GOTHIC => ("\u{10330}", HISTORIC),
        UCDN_SCRIPT_COPTIC => ("\u{2c81}", HISTORIC),
        UCDN_SCRIPT_UGARITIC => ("\u{10380}", HISTORIC),
        UCDN_SCRIPT_CUNEIFORM => ("\u{12000}", HISTORIC),
        UCDN_SCRIPT_PHOENICIAN => ("\u{10900}", HISTORIC),
        UCDN_SCRIPT_GLAGOLITIC => ("\u{2c30}", HISTORIC),
        _ => return None,
    })
}

const SYMBOLS: &[&str] = &[
    "Segoe UI Symbol",
    "DejaVu Sans",
    "Apple Symbols",
    "Noto Sans Symbols2",
];
const HISTORIC: &[&str] = &["Segoe UI Historic"];

/// Families with letters of several scripts, tried first (their letters go best with the
/// built-in Times and Helvetica).
const SERIF: &[&str] = &[
    "Times New Roman",
    "Liberation Serif",
    "Tinos",
    "DejaVu Serif",
    "Noto Serif",
    "Times",
];
const SANS: &[&str] = &[
    "Arial",
    "Segoe UI",
    "Liberation Sans",
    "Arimo",
    "DejaVu Sans",
    "Noto Sans",
    "Helvetica",
];

/// An installed face with the letters of `script` (a `UCDN_SCRIPT_*`) that may be embedded.
pub fn face(script: u32, serif: bool) -> Option<&'static FontFace> {
    let (letters, own) = wanted(script)?;
    let (first, second) = if serif { (SERIF, SANS) } else { (SANS, SERIF) };
    [first, own, second]
        .into_iter()
        .flatten()
        .find_map(|family| {
            let face = installed_fonts().best_match(family, false, false)?;
            let sfnt = Sfnt::parse(font_data(face)?, face.index)?;
            let has = sfnt.embeddable() && letters.chars().all(|c| sfnt.glyph_index(c).is_some());
            has.then_some(face)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn windows_has_a_font_for_the_scripts_books_use() {
        for (script, name) in [
            (UCDN_SCRIPT_LATIN, "Latin"),
            (UCDN_SCRIPT_GREEK, "Greek"),
            (UCDN_SCRIPT_HEBREW, "Hebrew"),
            (UCDN_SCRIPT_ARABIC, "Arabic"),
            (UCDN_SCRIPT_COMMON, "symbols"),
        ] {
            assert!(face(script, true).is_some(), "{name}");
            assert!(face(script, false).is_some(), "{name}");
        }
        assert_eq!(face(UCDN_SCRIPT_YI, true).map(|f| &f.path), None);
    }
}
