# 0043: Russian text in fonts that keep Cyrillic letters in Latin-1's places

- Status: accepted (from a user's report, 2026-12-11)
- Date: 2026-12-11

## Context

A 291-page collection of a Russian church bulletin (*Братский листок*, 1965–2000;
user-supplied, not in the corpus) shows its Russian text correctly and lets it be
selected and copied, but search finds nothing and copied text reads "Ñîâåòà öåðêâåé"
for "Совета церквей". It was typeset in InDesign CS2 with 1990s Russian fonts (`Euro`,
`TimesMN`, `Lazurskogo`, `Jurnalnaya`), then re-saved by ABBYY FineReader. Those fonts
were made for Western Windows with the Cyrillic glyphs drawn where Windows-1251 has its
letters: "А" in the place of "À", "я" in that of "ÿ". Everything in the file agrees with
the disguise: the simple fonts say `/WinAnsiEncoding`, the Type0 fonts carry ToUnicode
maps to U+00C0–U+00FF, and the embedded fonts' own cmaps and glyph names (`Agrave`,
`Ntilde`) say Latin-1 too. Acrobat, PDFium and MuPDF all read the text as Latin-1.

Nothing in the file tells it apart from Western text, but the letters do: nearly all of
such a font's letters are accented Latin-1 ones, run on one after another, where Western
text has at most a fifth of its letters accented (French, Hungarian, Icelandic). The
user's library has many more such files (*Вестник истины*, *Богословские размышления*,
*Вестник спасения*).

## Decision

1. **A page's text reads a font's characters as Windows-1251 when the font is such a
   font** (`legacy_cyrillic.rs`, applied in `text.rs` as the page's text is collected, so
   the text the frontend selects and copies and the text search reads both have it). On
   each page, each font's letters are counted: plain Latin (A–Z, a–z) and accented
   Latin-1 (U+00C0–U+00FF, but × and ÷, which are figures' signs in Latin-1 and Ч and ч in
   Windows-1251). A font is surely such a font when
   - it has at least four accented letters, and more than half as many as plain ones
     (a third of its letters, where Western text has at most a fifth: a title page may
     set the English title in the same font as the Russian one);
   - at least half of them follow a letter of the same font, a space between or not.
     Files that put accented letters in a font of their own (Times New Roman holding
     only "ü", STIX only "ç") have each stand alone in a word of another font's letters;
   - it has no letter a font for Western Windows lacks (outside Latin-1 and the letters
     Windows-1252 adds), and no character without Unicode (U+FFFD): Vietnamese, Greek in
     a font of its own encoding, or a font MuPDF cannot read;
   - it has a capital (Russian text has some), and its capitals start words: fewer than
     half follow a small accented letter right before them, where Hebrew set in
     Windows-1255's places has its vowel points;
   - it has a letter only Russian has there (Ы, Ь, Я, ы, ь, я, never Hebrew), or at least
     three capitals (a title page's "СБОРНИК" has none of those letters).

   On a page with such a font, any font whose letters are mostly accented, however few
   they are, is one too (a lone "è" in italics is "и"). Its characters are then
   read as Windows-1251 reads the byte Windows' Western code page gives them: U+00A0 and
   up as their own byte, and the ten letters 1252 has below that (Š is 0x8A, Љ) as theirs.
   Punctuation both code pages share (dashes, quotes, «») stays.
2. **Fonts are told apart by their `fz_font`**, read off each character without taking a
   reference (`TextChar::font_ptr`, patch 7 of the vendored `mupdf` crate): names can
   repeat and need not be UTF-8.
3. **A page with no character that Windows-1251 reads differently is not looked at**, so
   English text and Russian text with proper Unicode pay nothing. On the reported file,
   whose every page needs it, it adds about 0.16 ms a page to reading a page's text
   (1.3 ms without it).
4. Only the text changes; rendering does not. Each character stays one character, so its
   box and quad stay its own.

On the reported file this reads all 291 pages as Russian, title pages included; one line
(`Ä. An. 15, 28`, "Д. Ап.") keeps its "Ä", as its font has only that one accented letter
on a page with no other Russian font.

Checked against the user's library (794 PDFs, Russian, English, German and others, up to
60 pages of each; 2026-12-11): 33 files change. Every Russian one reads as Russian,
title pages included. No Western book changes but one line of one, set in a font of
its own for Arabic transliteration (`]áHÖ`, `]бHЦ` now): unreadable before as after.
Two more change unreadable text into other unreadable text: a Type 3 font from a
printer driver and Greek set in Latin-1's places on Russian pages. A first, looser rule
(the share of accented letters alone) also read Western books' accented letters as
Cyrillic where a file set them in a font of their own, and Hebrew in a font for
Windows-1255; the checks on runs, capitals and foreign letters are there for those.

What stays wrong:

- A short Russian passage, fewer than four letters in its font and no longer word on the
  page in such a font, stays Latin-1.
- Greek set in such fonts for Windows-1253, and other scripts in fonts of their own
  encoding that pass the checks, read as Russian where other readers show Latin-1: both
  are wrong.
- MuPDF's own text output (`to_text`, which Lectrix uses only in tests) is unchanged.

## Alternatives considered

- **Deciding when the font is loaded, in the fork's `mupdf-sys`** (as ADR 0029 does):
  from the codes the font maps, not the text it draws. A subset font for one French word
  ("Café") and one for one Russian word look alike there, with no page to go by, and each
  check of a change means rebuilding MuPDF and a fork push.
- **Deciding per word.** Russian's one-letter words (и, в, с, к, о, у, а, я) are each one
  accented Latin-1 letter, as French "à" is: only the font's other letters tell them apart.
- **Deciding once per document.** Search and selection read a page at a time, without
  the document; the font's letters on its page are enough for real files.
- **Nothing, as other readers do.** The text cannot be searched, and copies as mojibake.
