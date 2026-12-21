# Planned: Create PDF

Part of the status: [docs/status.md](../status.md) is the index a session reads, with one line for each item; this file has the plan in full. Keep both current.

Planned 2026-12-20. A PDF made from pictures, e-books and PDFs, in a view of its own, to
Acrobat's and FineReader's bar where an open-source approach can reach it, in three jobs.
**All three are built** (2026-12-21): what is built is described by the specs,
`docs/spec/create.md` (section 6.16) and `docs/spec/organize.md` (section 6.7), and ADRs
0047 and 0048; this file keeps the plan, and what each job found.

**How to run a job.** Each job is committed before the next starts, after the user has
tried it in the app. A session that starts one reads this file, the Combine spec
([combine.md](../spec/combine.md), section 6.4) and ADR 0019 (documents without a file),
then the job's section below; its open questions go to the user before building (AGENTS.md
section 10: stop and ask), and a spike comes first where the job says so. Each job changes
the spec, the changelog, the manual checklist, `docs/status/known-gaps.md` and this file in
its own commit, and moves its line here to "Built". Job 1 also moves "converting other
formats to PDF" out of AGENTS.md section 1's "Not in v1" (pictures and e-books only) and
adds 6.16 to section 6.

## Decided by the user (2026-12-20)

- **Sources:** pictures, e-books (EPUB, FB2, MOBI) and PDFs. Not blank pages, the
  clipboard, a scanner, plain text, HTML, XPS, SVG or CBZ. Office files stay out (DOCX was
  dropped earlier).
- **A view of its own,** like Combine's: the sources listed in a pane, all their pages in
  one grid, the options in the pane, a Create button. Any mix of pictures, e-books and
  PDFs goes into one creation. **Combine stays as it is.**
- **Pictures' page size:** a choice in the pane between **Same as the picture** (the picture
  at its resolution, as Acrobat) and **Fit on paper** (a paper size and margins, the page
  turned to suit the picture, as FineReader). Same as the picture is picked the first time,
  and the last choice is remembered.
- **Picture quality:** an option in the pane, **Original**, **Balanced**, **Compact**, using
  Compress's encoder and settings (section 6.11, ADR 0027); Original at first.
- **The result** opens unsaved in a new tab (as extracted pages do, ADR 0019), and Save asks
  where. An option **One PDF per file** opens a tab for each source instead.
- **E-books** are laid out on A5 pages (148 x 210 mm) at the book's own type size, with
  options for page size (A4, Letter, A5, a 6-inch e-reader's, custom), type size and
  margins. The table of contents becomes bookmarks.
- **Pictures and e-books are added only in the Create view.** File > Open, a file dropped on
  the window and Open with from File Explorer stay PDF-only, and Lectrix registers itself
  for no new file types.
- **Insert pages from file** (Organize pages, section 6.7) takes pictures and e-books too,
  converted with the same options, which its dialog then shows.

## Not included

Blank documents, the clipboard, scanners, plain text, HTML, XPS, SVG, CBZ and Office files
(see above); web pages (Lectrix fetches nothing, AGENTS.md section 2). OCR is the next
planned tool ([planned-tools.md](planned-tools.md), item 4): when it comes, the Create view
gets a **Recognize text** option for pictures (FineReader's "PDF from files" has one), which
this plan leaves room for but does not build.

## Design

- **Every source becomes a PDF source first.** A picture or an e-book is converted by
  pdf-core into a PDF in a working folder (beside the `unsaved/` working copies of ADR
  0019, swept the same way), and is then registered as a Combine source under its own
  file's name. From there everything is Combine's: the grid (`PageGrid.svelte`), the order,
  turning and removing pages, the bookmark and page-label options, the copying engine
  (`pdf-core/src/merge/`). Changing a conversion option converts the affected sources again
  and replaces their pages in the grid.
- **pdf-core `create/`** (no Tauri): `picture.rs` (pictures into pages), `ebook.rs` (job
  3), `options.rs` (the options, serialized for `ts-rs`); `pdf-cli create` exposes both
  for tests and the interop harness (`pdf-cli create out.pdf a.jpg b.png --fit a4
  --margin 10 --quality balanced`).
- **src-tauri:** commands to add sources to the Create view (`open_create_sources`, from a
  dialog, a drop, or a recent file dragged onto the card by its place in the list, as the
  other tools do), to convert again with new options, and to create (the merge engine,
  then `Session::open_unsaved`). Each is declared in `build.rs` and granted in
  `capabilities/default.json`.
- **Frontend `src/lib/features/create/`:** `CreateView.svelte`, built from Combine's pieces
  (`CombineFiles.svelte`, `CombineGrid.svelte`, `merge/pages.ts`), which are made general
  enough to serve both rather than copied. The view is a tab of its own, as Combine's is.
- **Entry points:** a **Create PDF** card on the start screen ("From pictures, e-books or
  PDFs"), **File > Create PDF…** with **Ctrl+N** (free in `SHORTCUT_GROUPS`; Acrobat's key
  for it), recent files dragged onto the card (as for every tool card).
- **Settings remembered** in app data as Compress's are: page-size choice, paper, margins,
  quality, e-book layout, One PDF per file.

## Jobs

1. **The Create view, with PDFs and pictures.** *Built 2026-12-21* (section 6.16, ADR
   0047). The spike against Acrobat DC (its COM interface) settled: 72 dpi for a picture
   that states no resolution (Lectrix reads PNG's and JPEG's own, where MuPDF assumes 96);
   the EXIF orientation drawn on an upright page; a multi-page TIFF a page each; a CMYK
   JPEG's inverted `/Decode` kept; no `/Title`. Acrobat writes every picture again as a
   JPEG; Lectrix keeps JPEG, JPEG 2000 and fax data and stores the rest losslessly, and
   writes device colour spaces without MuPDF's ICC profiles, so its files are smaller and
   render the same (at most 40 levels apart on any pixel, on the spike's pictures). Unlike
   the plan below: the result of several files is named "New PDF.pdf", not "Created.pdf";
   the custom paper size is typed in mm or inches, 1 to 200 inches a side (`pdf-cli create
   --paper-size WxH` in points); the result gets `/Creator` and dates but
   the interop harness has no `create` suite yet (the renders are checked in
   `tests/create.rs`); test pictures are small committed fixtures
   (`crates/pdf-core/tests/fixtures/pictures/`) with EXIF orientations spliced in by the
   test, not testgen.
   - *Pictures:* JPEG, JPEG 2000, PNG, BMP, GIF (its first frame), TIFF and PNM (every
     page of a multi-page file), PSD, as MuPDF decodes them (`fitz/image.h`:
     `fz_load_tiff_subimage_count`, `fz_load_bmp_subimage_count`, `fz_load_pnm_…`). One
     page per picture. The EXIF orientation is applied (`fz_image_orientation_matrix`), so
     a phone photo stands upright in every reader: drawn turned in the page's content, not
     by `/Rotate`. Colour profiles are kept (ICCBased), transparency becomes a soft mask.
   - *Same as the picture:* the page is the picture at its resolution
     (`fz_image_resolution`); a picture without one at 72 dpi, unless the spike finds
     Acrobat does otherwise (screenshots without a resolution at 72 dpi come out large).
   - *Fit on paper:* paper sizes A4, Letter, Legal, A3, A5 and custom, A4 or Letter at
     first by the system's region; margins in mm or inches by region, none at first; the
     page turned to the picture's orientation; the picture scaled to fill the room left,
     centred, never cropped.
   - *Quality:* **Original** stores JPEG, JPEG 2000 and black-and-white fax and JBIG2 data
     byte for byte (`pdf_add_image` keeps a compressed buffer it can pass through; to check
     for CMYK JPEGs with Adobe's inverted values), the rest losslessly (Flate). **Balanced**
     and **Compact** run Compress's image pipeline with its Balanced and Smallest presets
     (150 dpi at JPEG quality 75; 96 dpi at 50), and never make a picture larger than its
     original (the original is kept then).
   - *The view:* sources added by the + button (a dialog with PDFs, pictures and e-books
     in one filter, and each kind on its own), drag-and-drop from File Explorer, and recent
     files dragged onto the card. Unreadable files are left out with a notification, as
     Combine does; a picture type MuPDF can't read gets a plain message naming it. Encrypted
     PDFs ask for their password; PDFs that forbid copying are refused, as in Combine. A
     picture or e-book dropped on the Combine view or on the window is refused with a
     message that points to Create PDF and a button that opens it with those files.
   - *Result:* `/Info` with `/Creator` Lectrix and the dates, no `/Title` (the tab and the
     Save dialog take the first source's name: "photo-001.pdf", or "Created.pdf" for
     several); pictures add no bookmarks of their own, PDFs follow the bookmark option.
     **One PDF per file** gives each source its own tab with its own name. The pages of a
     large batch (hundreds of phone photos) are converted with progress and can be
     stopped, on the worker pool, and never held in memory all at once.
   - *Spike first:* what Acrobat's Create PDF from images does here (Acrobat DC is installed,
     memory `acrobat-reference-sources`): page size without a resolution, EXIF orientation,
     whether JPEGs pass through, CMYK and 16-bit pictures, and what it names the document.
     Its results become the job's settled details.
   - *Answered by the user (2026-12-20):* the start screen gets a tenth card, its last row
     one card across the whole row (ADR 0030 allows it). WebP (no decoder in MuPDF) and
     HEIC (libheif, LGPL, and a patent-encumbered HEVC decoder) are left out: such a file
     gets a plain message naming its type.
   - *Docs:* `docs/spec/create.md` (section 6.16), ADR 0047 (a view of its own beside
     Combine, sources converted into PDF sources, quality through Compress's encoder),
     `docs/spec/viewer.md` (the start screen's card and its drag), `docs/spec/ui.md` if the
     card layout changes, `docs/interop-profile.md` (pages Lectrix makes: what they hold),
     the shortcut in `docs/spec/settings.md` if listed there, AGENTS.md sections 1 and 6, the
     README's comparison table only with the user's OK (memory
     `positioning-not-acrobat-compatible`).

2. **Insert pages from file takes pictures.** *Built 2026-12-21* (section 6.7). Settled while
   building: the options are remembered apart from the Create view's, and the paper always
   starts as the page's; with pictures among the files the whole insertion is one undo step,
   while PDFs alone stay one step each; the pictures' pages are made when Insert is pressed,
   with progress and Stop. *For job 3:* `create::add` and `create::for_insertion`
   (`src-tauri/src/create.rs`) are where an e-book is converted, and the dialog's picture
   options are `PictureOptions.svelte`, shared with the Create view. The Insert dialog (`InsertPagesDialog.svelte`)
   shows the picture options when pictures are among the files. In Fit on paper, the
   paper offered first is **the size of the page they go after** (a scan added to a
   Letter document comes as Letter), then the sizes of the Create view. Dropping pictures
   into the Organize grid works as dropping PDFs does. The inserted pages are one undo
   step ("Insert pages"), as now. Spec: `organize.md`, `combine.md` ("Insert pages").

3. **E-books: EPUB, FB2, MOBI, in the Create view and in Insert.** *Built 2026-12-21*
   (sections 6.16 and 6.7, ADR 0048). The spike, on 17 books of the user's (1 to 28 MB, up
   to 3,478 pages), changed the plan below: MuPDF lays FB2 and MOBI out as one endless
   page, loses a MOBI's contents, cover and links and misplaces an EPUB's, so Lectrix
   reads the three formats itself and hands MuPDF chapters; and the fork did need changes
   (Russian hyphenation, tall pictures, a crash with two books at once). Against the spike:
   a 3,121-page MOBI in 14.5 s instead of 43.6, most books in 0.4 to 5 s; files about as
   large as Calibre's. Type size 11 pt, margins 15 mm. A new layout is applied with a
   button. The `create` interop suite came with this job, for the pictures of job 1 too.
   - *Build:* the fork's `mupdf-sys` feature `epub` turned on in `Cargo.toml` (FB2 and
     MOBI are compiled already with the HTML engine; the fork needs no change); the size it
     adds to `lectrix.exe` and the installer measured and put in the commit message and
     `docs/versions.md`.
   - *Conversion:* `fz_open_document`, then `fz_layout_document` at the page size, the
     margins through Lectrix's user stylesheet (`fz_set_user_css`, set for that
     conversion only, since the context is shared), the type size as the layout's em
     (11 pt at first, to settle in the spike), then each page drawn through MuPDF's PDF
     writer, so text stays text, selectable and searchable. Fonts the book embeds are used,
     others fall back to MuPDF's and the installed fonts (ADR 0005), and are subset as
     Compress subsets them. The table of contents (`fz_load_outline`) becomes bookmarks
     with destinations; links inside the book (footnotes, its own contents page) become
     `/Link` annotations with GoTo destinations, written by Lectrix from `fz_load_links` if
     MuPDF's writer doesn't carry them (to check in the spike); web links become URI links. Title,
     author and language (`fz_lookup_metadata`) go into `/Info` and `/Lang`. The cover is
     the first page.
   - *Options and the grid:* changing the layout lays the book out again and its page
     count changes, so its pages are replaced as a block where its first page was, and
     turns or removals of its pages are lost (the pane says so before applying). Books with
     DRM (Adobe's, Kindle's) are refused with a plain message.
   - *Spike first:* MuPDF's HTML engine on real books: a Russian FB2 (FB2 is mostly
     Russian), an EPUB 3 with CSS, tables, images and footnotes, a CJK EPUB, and a
     1,000-page book (layout time, memory, file size). The bar is Calibre's PDF output.
     The spike reports where MuPDF falls short and what Lectrix can correct (a user
     stylesheet, hyphenation by the book's language) before building.
   - *Docs:* the spec, ADR 0047's consequences, `docs/versions.md`, the license notices
     if the build adds a library (it should not).

## Tests and corpus

- **pdf-core `tests/create.rs`:** each picture type into a page of the expected size and
  orientation (EXIF 1 to 8), JPEG bytes passed through unchanged, a three-page TIFF into
  three pages, transparency as a soft mask, the quality presets never larger than Original,
  Fit on paper with and without margins in both orientations; e-books (job 3) with outline,
  internal links and metadata; `qpdf --check` on every output (AGENTS.md section 9).
- **testgen:** pictures of each type with and without resolution and EXIF orientation,
  generated rather than committed; small EPUB and FB2 files with a contents table and a
  footnote (MuPDF's zip writer for the EPUB).
- **The interop harness:** a `create` suite rendering created pages in PDFium and pdf.js
  against MuPDF (orientation, colour profiles, soft masks, CMYK JPEG).
- **e2e:** `tests/e2e/specs/create.test.mjs`: the card and Ctrl+N, adding files by drop,
  the options, Create, the unsaved tab, One PDF per file; Insert with pictures (job 2).
- **Local corpus, still to be added by the user:** phone photos with EXIF orientation, a
  scanner's multi-page TIFF, a CMYK JPEG, real EPUB, FB2 and MOBI books.
- **Performance:** 200 phone photos (about 4 MB each) into one PDF with Original quality,
  to measure (it should be close to copying the files); memory stays under the 200 MB
  target while converting.

## Risks

- **MuPDF's HTML engine** is simpler than a browser's: complex CSS, floats and tables in
  e-books may lay out worse than Calibre's output. The spike of job 3 measures it; what
  can't be corrected goes into `known-gaps.md`.
- **Fonts for e-books:** a book without embedded fonts in a script the system lacks shows
  missing glyphs, as in other readers. This build has only MuPDF's base 14 fonts, not
  Noto, to keep the size down; whether they cover Cyrillic and Greek well enough for the
  HTML engine's fallback, or Russian books without fonts need the installed ones, is for
  the spike to find.
- **Large batches:** hundreds of high-resolution photos with Balanced or Compact quality
  take time (each is decoded and encoded again); progress and Stop cover it.
- **Picture types MuPDF lacks:** WebP and HEIC (job 1's open question).
