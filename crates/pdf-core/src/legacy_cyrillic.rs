//! Russian text in fonts that keep Cyrillic letters in Latin-1's places (ADR 0043).
//!
//! Russian typesetting of the 1990s and 2000s often used fonts made for Western Windows
//! with Cyrillic glyphs drawn where Windows-1251 has them: "А" in the place of "À",
//! "я" in that of "ÿ". The text looks right, but the font's own cmap, its glyph names and
//! the file's ToUnicode map all say Latin-1, so every reader copies and searches
//! "Ñîâåòà" for "Совета". Nothing in such a file tells the two apart; the letters do.
//! Western text has at most a fifth of its letters accented (French, Hungarian,
//! Icelandic), and where a file puts its accented letters in a font of their own, each
//! stands in a word of another font's letters. A font whose letters are nearly all
//! accented, run on one after another, is such a font, and its characters are read as
//! Windows-1251.

/// A font's letters on a page, counted for [`cyrillic_fonts`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Letters {
    /// Plain Latin letters, A to Z.
    pub latin: u32,
    /// Accented Latin-1 letters: U+00C0 to U+00FF but × and ÷, which are no letters in
    /// Latin-1 and Ч and ч in Windows-1251 (a font of figures with a few × signs is not
    /// Cyrillic).
    pub accented: u32,
    /// Accented letters that follow a letter of the same font, a space between or not.
    pub joined: u32,
    /// Accented capitals, À to ß: Russian text has some.
    pub capitals: u32,
    /// Accented capitals right after an accented small letter of the same font, with no
    /// space between: where Hebrew set in Windows-1255's places has its vowel points
    /// (which are there), and Russian has hardly a capital.
    pub capitals_in_words: u32,
    /// Accented letters that are a letter Russian has and Hebrew set in Windows-1255's
    /// places has not: Ы, Ь, Я, ы, ь, я.
    pub russian: u32,
    /// Letters a font made for Western Windows has none of: neither Latin-1 nor the
    /// letters Windows' Western code page adds (Š, Œ, Ž, Ÿ); and characters with no
    /// Unicode (U+FFFD), which such a font does not have either.
    pub foreign: u32,
}

impl Letters {
    /// Whether `c` is a letter [`Letters::add`] counts as plain or accented.
    pub(crate) fn is_letter(c: char) -> bool {
        c.is_ascii_alphabetic() || is_accented(c)
    }

    /// Whether `c` is an accented small letter, à to ÿ.
    pub(crate) fn is_small_accented(c: char) -> bool {
        is_accented(c) && c >= 'à'
    }

    /// Counts `c`. `joined` is whether the character before it in its line, spaces aside,
    /// is a letter of the same font, and `after_small` whether the one right before it is
    /// an accented small letter of the same font.
    pub(crate) fn add(&mut self, c: char, joined: bool, after_small: bool) {
        if c.is_ascii_alphabetic() {
            self.latin += 1;
        } else if is_accented(c) {
            self.accented += 1;
            self.joined += u32::from(joined);
            self.capitals += u32::from(c < 'à');
            self.capitals_in_words += u32::from(c < 'à' && after_small);
            self.russian += u32::from(matches!(c, 'Û' | 'Ü' | 'ß' | 'û' | 'ü' | 'ÿ'));
        } else if c == '\u{FFFD}'
            || (c.is_alphabetic() && !matches!(c, '\u{A0}'..='\u{FF}') && windows_1251(c) == c)
        {
            self.foreign += 1;
        }
    }

    /// Whether a font with these letters is such a font beyond doubt: at least four
    /// accented letters, over half as many as plain ones (a third of all, where Western
    /// text has at most a fifth; a title page may give the English title in the same
    /// font), at least half of them run on from a letter
    /// of the font, no letter the font could not have, and capitals as Russian has them:
    /// at the start of words, and a letter only Russian has among the letters or at least
    /// three capitals (a title page's "СБОРНИК" has none of Ы, Ь or Я).
    fn surely_cyrillic(self) -> bool {
        self.accented >= 4
            && 2 * self.accented > self.latin
            && 2 * self.joined >= self.accented
            && self.foreign == 0
            && self.capitals > 0
            && 2 * self.capitals_in_words < self.capitals
            && (self.russian > 0 || self.capitals >= 3)
    }

    /// Whether it may be one: its letters are mostly accented, but they are few ("è",
    /// which is "и").
    fn maybe_cyrillic(self) -> bool {
        self.accented >= 1 && self.accented > 2 * self.latin
    }
}

fn is_accented(c: char) -> bool {
    matches!(c, '\u{C0}'..='\u{FF}') && c != '×' && c != '÷'
}

/// Which of a page's fonts, whose letters are `fonts`, keep Cyrillic letters in
/// Latin-1's places: those that surely do, and on a page with one of those, the fonts
/// that may (a word in italics, a lone "и" in another size).
pub(crate) fn cyrillic_fonts(fonts: &[Letters]) -> Vec<bool> {
    let page_has_one = fonts.iter().any(|l| l.surely_cyrillic());
    fonts
        .iter()
        .map(|l| l.surely_cyrillic() || (page_has_one && l.maybe_cyrillic()))
        .collect()
}

/// Whether `c` reads as another character in Windows-1251: see [`windows_1251`].
pub(crate) fn reads_differently(c: char) -> bool {
    windows_1251(c) != c
}

/// The character a font that keeps Windows-1251's letters in Latin-1's places means by
/// `c`. Its code is the byte Windows' Western code page (1252) gives `c`, the one such
/// fonts were made for: Latin-1 from 0xA0 up, and below that the few letters 1252 has
/// there (Š for 0x8A, which is Љ). The punctuation both code pages share (dashes,
/// quotes, «») stays as it is.
pub(crate) fn windows_1251(c: char) -> char {
    let byte = match c {
        '\u{A0}'..='\u{FF}' => c as u32,
        '€' => 0x80,
        'ƒ' => 0x83,
        'ˆ' => 0x88,
        'Š' => 0x8A,
        'Œ' => 0x8C,
        'Ž' => 0x8E,
        'š' => 0x9A,
        'œ' => 0x9C,
        'ž' => 0x9E,
        'Ÿ' => 0x9F,
        _ => return c,
    };
    let to = match byte {
        0xC0..=0xFF => 0x0410 + (byte - 0xC0),
        0x80 => 0x0402, // Ђ
        0x83 => 0x0453, // ѓ
        0x88 => 0x20AC, // €
        0x8A => 0x0409, // Љ
        0x8C => 0x040A, // Њ
        0x8E => 0x040B, // Ћ
        0x9A => 0x0459, // љ
        0x9C => 0x045A, // њ
        0x9E => 0x045B, // ћ
        0x9F => 0x045F, // џ
        0xA1 => 0x040E, // Ў
        0xA2 => 0x045E, // ў
        0xA3 => 0x0408, // Ј
        0xA5 => 0x0490, // Ґ
        0xA8 => 0x0401, // Ё
        0xAA => 0x0404, // Є
        0xAF => 0x0407, // Ї
        0xB2 => 0x0406, // І
        0xB3 => 0x0456, // і
        0xB4 => 0x0491, // ґ
        0xB8 => 0x0451, // ё
        0xB9 => 0x2116, // №
        0xBA => 0x0454, // є
        0xBC => 0x0458, // ј
        0xBD => 0x0405, // Ѕ
        0xBE => 0x0455, // ѕ
        0xBF => 0x0457, // ї
        _ => byte,
    };
    char::from_u32(to).unwrap_or(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> String {
        text.chars().map(windows_1251).collect()
    }

    /// The letters of `text`, as if all in one font.
    fn letters(text: &str) -> Letters {
        let mut l = Letters::default();
        let (mut after_letter, mut after_small) = (false, false);
        for c in text.chars() {
            if c.is_whitespace() {
                after_small = false;
                continue;
            }
            l.add(c, after_letter, after_small);
            after_letter = Letters::is_letter(c);
            after_small = Letters::is_small_accented(c);
        }
        l
    }

    #[test]
    fn latin_1_reads_as_windows_1251() {
        assert_eq!(read("Ñîâåòà öåðêâåé ÅÕÁ"), "Совета церквей ЕХБ");
        assert_eq!(read("×ÅÐÍÎÁÛËÜÑÊÎÃÎ ÐÀÉÎÍÀ"), "ЧЕРНОБЫЛЬСКОГО РАЙОНА");
        assert_eq!(read("¨ëêà, ¹ 5"), "Ёлка, № 5");
        // Ukrainian, Belarusian and Serbian letters.
        assert_eq!(read("¯æà, ²ãîð, ¡, ¥ðóíò"), "Їжа, Ігор, Ў, Ґрунт");
        assert_eq!(read("Šóáà, šóáè"), "Љуба, љуби");
        // What the two code pages share stays: digits, Latin, punctuation, «», dashes.
        assert_eq!(read("«1965—2000» – A, I; § ©"), "«1965—2000» – A, I; § ©");
        // The whole alphabet runs from À and à.
        let upper: String = (0xC0..0xE0).map(|b| char::from_u32(b).unwrap()).collect();
        assert_eq!(read(&upper), "АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ");
        let lower: String = (0xE0..=0xFF).map(|b| char::from_u32(b).unwrap()).collect();
        assert_eq!(read(&lower), "абвгдежзийклмнопрстуфхцчшщъыьэюя");
    }

    #[test]
    fn a_font_is_cyrillic_when_nearly_all_its_letters_are_accented_and_run_on() {
        let russian = letters("Íàøà îáùèíà ðåøèëà âîçâðàòèòü âàì âàø Óñòàâ, ãëàâà IV");
        let french = letters("Après l'été, à côté de l'école élémentaire, où naît");
        let icelandic = letters("Þórður og Guðrún búa í Reykjavík á Íslandi");
        let figures = letters("3×4 × 12×12 = 1728 ÷ 2");
        let lone = letters("è");
        assert_eq!(
            cyrillic_fonts(&[french, icelandic, figures, lone]),
            [false, false, false, false]
        );
        // On a page with a Russian font, a lone "è" is "и"; French stays French.
        assert_eq!(
            cyrillic_fonts(&[russian, french, figures, lone]),
            [true, false, false, true]
        );
        // A title page has no letter only Russian has, but capitals.
        let title = letters("Ñîâåòà öåðêâåé ÅÕÁ «Áðàòñêèé ëèñòîê»");
        assert_eq!(cyrillic_fonts(&[title]), [true]);
        assert_eq!(cyrillic_fonts(&[letters("Ñ Á Î Ð Í È Ê")]), [true]);
        assert_eq!(cyrillic_fonts(&[letters("ÂÅÑÒÍÈÊ ÈÑÒÈÍÛ")]), [true]);
        // With fewer capitals and none of Ы, Ь, Я, it is read as Russian beside Russian
        // text only.
        let short = letters("Èçäàíèå ñîâåòà");
        assert_eq!(cyrillic_fonts(&[short]), [false]);
        assert_eq!(cyrillic_fonts(&[short, russian]), [true, true]);
    }

    #[test]
    fn a_title_in_english_and_russian_in_one_font_is_russian() {
        let title = letters("EURO-ASIAN THEOLOGICAL JOURNAL ÅÂÐÎ-ÀÇÈÀÒÑÊÈÉ ÆÓÐÍÀË ÁÎÃÎÑËÎÂÈß");
        assert_eq!(cyrillic_fonts(&[title]), [true]);
    }

    #[test]
    fn a_font_with_unmapped_characters_is_not_cyrillic() {
        assert_eq!(
            cyrillic_fonts(&[letters("\u{FFFD}Ø\u{FFFD}\u{FFFD}ØÆØª\u{FFFD}")]),
            [false]
        );
    }

    #[test]
    fn accented_letters_in_a_font_of_their_own_are_not_cyrillic() {
        // "Müller, Gödel, Lüneburg, Bürger": a file that sets ü and ö in another font than
        // the rest. Each stands alone among that font's letters.
        let mut accents = Letters::default();
        for c in "üöüü".chars() {
            accents.add(c, false, false);
        }
        assert_eq!(cyrillic_fonts(&[accents]), [false]);
    }

    #[test]
    fn hebrew_and_greek_in_latin_1_places_are_not_read_as_russian() {
        // Hebrew in Windows-1255's places ("úåøä", תורה): no capitals, no letter only
        // Russian has.
        assert_eq!(cyrillic_fonts(&[letters("úåøä îùä ìëì éùøàì")]), [false]);
        // Pointed Hebrew: its points (in À to Ò) follow its letters inside words.
        assert_eq!(
            cyrillic_fonts(&[letters("áÌÀøÅàùÑÄéú áÌÈøÈà àÁìÉäÄéí")]),
            [false]
        );
        // A Greek font with a letter outside Latin-1 (SBL Greek's "Ŧ").
        assert_eq!(cyrillic_fonts(&[letters("ÁŧÉÀÇË ÌÀìÏÀìÿ")]), [false]);
    }
}
