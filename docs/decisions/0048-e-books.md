# 0048: E-books are read by Lectrix and laid out by MuPDF, a chapter at a time

- Status: accepted (job 3 of Create PDF, ADR 0047; amends ADR 0005, point 3, and ADR 0008)
- Date: 2026-12-21

## Context

The last job of Create PDF takes e-books: EPUB, FictionBook (FB2) and MOBI, laid out on
pages of the size the user picks, with the contents as bookmarks, the links kept and the
title, author and language written (settled with the user, `docs/status/planned-create.md`).
MuPDF has an HTML engine that opens all three. The plan was to hand it the file, lay it out
and draw the pages into a PDF.

A spike on 17 real books (English, Russian, Chinese and Japanese; 1 to 28 MB; up to 3,400
pages) showed that the engine's typography is good enough, and where the rest falls short:

- FB2 and MOBI files open as one endless page, and each page drawn goes through all of it:
  a 3,100-page MOBI book took 43.6 s, and its time grows with the square of its length.
- A MOBI file comes without its contents, cover and links; an EPUB's cover in SVG, as most
  are, comes as the word "[image]".
- Links and contents lead to the wrong height on the page, or nowhere.
- The PDF writer draws every link as page content, but writes no `/Link`; pictures get ICC
  profiles they never had; a font is embedded whole.
- Cyrillic words were divided anywhere, tall pictures were cut in two at the page's end or
  shrunk to a stamp, and scripts the built-in fonts lack (Hebrew, Arabic, Hindi, accented
  Greek, a transliteration's dots) were left blank.

## Decision

1. **Lectrix reads the books, MuPDF lays them out.** `pdf-core/src/create/ebook/` has a
   reader for each format that makes the same thing of all three: a list of chapters as web
   pages, the contents, the cover, and who wrote it. Chapters are corrected as text only
   where MuPDF would get them wrong (`html.rs`). They are handed to MuPDF as an EPUB in
   memory, so a chapter is laid out by itself and a book's time grows with its length: the
   same MOBI book takes 14.5 s.

2. **The rest of the PDF is Lectrix's:** links (`/Link` with `/Dest`, or a URI action for
   web and mail addresses), bookmarks, `/Title`, `/Author` and `/Lang`, device
   colour spaces for pictures without a profile, and fonts subset as Compress subsets them.
   The cover is the first page, filling it.

3. **The book's style is kept, but not its margins.** Page size, margins and text size are
   the user's; everything else is the book's, over a plain default. FB2 says only what its
   parts are, so Lectrix gives it the look of a printed novel. Words are divided by the
   rules of the book's language, except in headings, and in Indian languages and Thai,
   where MuPDF would break joined letters.

4. **A MuPDF context for each book, on a thread of its own.** Contexts cloned from one
   share the fonts scripts fall back on and the hyphenation rules, which are read without a
   lock. A book needs fonts that may be embedded, and must not leave them behind for the
   rest of the app. The context keeps at most 32 MB of what it read.

5. **Installed fonts for other scripts** (`fonts/scripts.rs`), while a book is laid out and
   only then: the script's letters are looked for in the installed fonts that may be
   embedded, serif first. ADR 0005's "other scripts keep falling back to MuPDF" still holds
   for documents shown.

6. **Three corrections to MuPDF,** in Lectrix's fork (ADR 0008) and as plain patches in
   `docs/upstream/`: hyphenation patterns read by character instead of byte, applied at the
   ends of words too, and at least three letters after a break; pictures sized to a page's
   height and drawn on one page only; and one HarfBuzz lock for the process, since HarfBuzz
   is built without thread safety and keeps its context in a static (without it, two books
   laid out at once crashed the app).

7. **Another layout is applied when asked for, not at once.** Pictures are made again as
   their options change; a book takes seconds, and its new pages are not its old ones, so
   the pane has a **Lay out again** button and says what it undoes. The book's pages are
   replaced as a block where its first page was.

8. **Protected books are refused,** told by an EPUB's `META-INF` (encrypted text, not
   scrambled fonts, which are read) and a MOBI file's header. Lectrix does not remove such
   protection.

## Consequences

- `mupdf-sys` is built with its `epub` feature. No library is added. What it adds to the
  app is in `docs/versions.md`.
- Files are about as large as Calibre's for the same books (2.24 MB against 2.30 MB; 6.3 MB
  against 4.3 MB for a book of many pictures).
- A book is laid out as it is added, on one thread each, up to four at once. Peak memory
  was 250 to 450 MB on the largest books of the spike, over the 200 MB aimed at for reading
  documents, and is given back when the book is done.
- Lectrix's readers are about 4,000 lines with their tests, and a damaged or hostile book
  reaches them; they are plain Rust with bounds on sizes and nesting, and nothing in a book
  is fetched or run.
- MuPDF's hyphenation patterns are used for the first time. They have been in every build,
  but were not in the notices. Some, the Russian ones among them, are under the LPPL, a free
  licence that is not on Lectrix's list of AGPL-compatible ones. The user agreed to keep them
  (2026-12-21): they are data, used unchanged, and named in `THIRD_PARTY_NOTICES.md`.
- What stays out is in `docs/status/known-gaps.md`: Kindle's later formats, SVG and WebP
  pictures, floats and complex CSS, fixed layouts.

## Alternatives considered

- **MuPDF alone,** as planned: the least code, but slow on long FB2 and MOBI books and
  without the links and contents of the last.
- **Printing through WebView2.** A browser's typography, but only on Windows, and a
  second engine for pages beside MuPDF. Not tried.
- **Calibre or its converters.** The reference for quality, but GPL-3.0 Python with Qt,
  hundreds of megabytes.
- **Reading `.azw3` (KF8).** It is web pages in a Palm database, so a reader is possible
  later; the user asked for EPUB, FB2 and MOBI.
