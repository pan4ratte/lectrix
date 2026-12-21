# 0047: Create PDF is a view of its own, built on Combine, with pictures made into PDF sources

- Status: accepted (amends AGENTS.md section 1: converting pictures, and later e-books, to PDF is in)
- Date: 2026-12-20

## Context

AGENTS.md section 1 put "converting other formats to PDF" out of v1. The user asked for a
Create PDF tool (2026-12-20) and settled its scope: pictures, e-books (EPUB, FB2, MOBI) and
PDFs, in any mix, in a view of its own beside Combine; Office files, web pages, scanners,
the clipboard, plain text, HTML, XPS, SVG and CBZ stay out. The plan, in three jobs, is
in `docs/status/planned-create.md`; this ADR covers how job 1 (pictures and PDFs) is
built, and what jobs 2 and 3 build on.

Combine (section 6.4) already does nearly everything the view needs: a list of files, all
their pages in one grid, reordering, turning and removing them with undo, the bookmark and
label options, copying pages into a new document with progress and Stop, saved and
encrypted sources, signed ones. What it lacks is a source that is not a PDF.

Acrobat DC's Create PDF from a picture was the reference (a spike on 2026-12-20, through
its COM interface): a picture without a stated resolution comes out at 72 dpi; the EXIF
orientation is applied by drawing the picture turned on an upright page; every picture is
written again as a JPEG (PNG and TIFF ones too, so they lose quality); a CMYK JPEG keeps
its inverted values; a multi-page TIFF makes a page of each; no `/Title` is set.

## Decision

1. **A view of its own, built from Combine's pieces.** `CreateState` extends
   `CombineState`; `CreateView.svelte` uses `CombineFiles`, `CombineGrid` and
   `CopyProgress`. Combine's view and behaviour are unchanged. The engine
   (`pdf-core/src/merge`, `src-tauri/src/combine.rs`) is shared: a `MergeSource` made from
   a picture is marked (`picture`), gets no top-level bookmark, and its pages' labels
   continue the numbering before them.

2. **Every picture becomes a PDF source as it is added.** pdf-core's `create::picture`
   makes a picture file into a PDF, a page for each of its pictures, written into a
   working copy (`unsaved/`, ADR 0019) and opened as a Combine source under the
   picture's name. From then on, nothing distinguishes it from a PDF but the mark.
   Changing how picture pages are sized makes them again, and their pages keep their
   places in the grid. Making them runs on up to four threads.

3. **Pictures are stored as Acrobat sizes and turns them, but not encoded again.** The
   picture's stated resolution (PNG `pHYs`, JPEG JFIF or EXIF, read by Lectrix where MuPDF
   would assume 96 dpi), 72 dpi without one, pages at most 14,400 pt; the EXIF
   orientation drawn, not `/Rotate`. MuPDF's `pdf_add_image` keeps JPEG, JPEG 2000 and fax
   data as they are, and Lectrix stores the rest decoded, compressed losslessly on save.
   Images whose colour space is MuPDF's device RGB, Gray or CMYK (an ICC profile in this
   build) are written as DeviceRGB, DeviceGray or DeviceCMYK, so no profile is embedded
   that the picture did not have.

4. **Quality through Compress.** Balanced and Compact run Compress's image pipeline (ADR
   0027) on the pictures' PDFs, with its Balanced and Smallest settings, before copying:
   one encoder for the app, and its rule that an image is only replaced by a smaller one.

5. **The result is a document without a file** (ADR 0019), opened unsaved: one for all
   the files, or one for each (One PDF per file). It is marked with `/Creator`,
   `/CreationDate` and `/ModDate`, as Acrobat's are; Combine's result is not, being made
   of its files.

6. **Pictures enter Lectrix only through the Create view.** Open, drops on the window and
   on Combine, and Open with stay PDF-only; a picture dropped there is answered with a
   note and a button to the Create view, which Rust holds the dropped paths for (under a
   token, the last eight drops). Where dropped files go is now one of three targets
   (`DropTarget`: tabs, a grid's sources, the Create view).

## Consequences

- Everything Combine gains, Create gains: the same grid, keys, undo, progress and checks.
  A change to Combine's view must keep `CreateView` working.
- Pictures are converted when added, not when created: adding hundreds of large photos
  takes as long as decoding them (JPEGs are not decoded). The working copies are removed
  when their source is closed, and swept with the other working copies otherwise.
- Lectrix's picture pages are smaller than Acrobat's and lossless where the picture was;
  they render the same as Acrobat's (checked on the spike's pictures, at most 40 levels
  apart on any pixel). Every EXIF orientation is covered by a test that renders it.
- Jobs 2 (Insert pages from file takes pictures) and 3 (e-books) add sources the same way:
  a converter in `pdf-core/src/create/` into a PDF source.
- WebP, HEIC, AVIF and JPEG XR are refused by name: MuPDF has no decoder, and HEIC's would
  bring an LGPL library and a patent-encumbered codec.

## Job 2: pictures inserted into a document (2026-12-21)

- **Insert pages from file** opens pictures as the Create view does (`create::add`), at their
  own size. The dialog's options are applied when Insert is pressed (`create::for_insertion`):
  the pages don't show in the dialog, so nothing is made again while the options change.
- **One operation inserts several files** (`Operation::InsertPages { sources }`), so fifty
  photos are one undo step. PDFs without pictures among them stay one step each, as section
  6.4 settled.
- **The options are kept apart from the Create view's,** which may be open meanwhile with
  its own, and the paper of the page beside the insertion is never remembered.
- Point 6 above is amended: pictures also enter Lectrix through Insert pages from file and a
  drop on the grid of a document's pages.

## Job 3: e-books (2026-12-21)

- E-books are sources as pictures are, made into PDFs by `create::ebook` (ADR 0048), in the
  Create view and in Insert pages from file. The mark on a source says what it is
  (`CreateKind`), and an e-book keeps its bookmarks, as a PDF does.
- Point 2 above holds for them, but for one thing: they are laid out again when the user
  says so, not as an option changes.
- Adding files to the Create view shows progress and can be stopped, since a book takes
  seconds.

## Alternatives considered

- **Pictures in the Combine view.** One view fewer, but the user wanted Combine to stay as
  it is, and Create's options (page size, quality) mean nothing for PDFs.
- **Converting at Create time, with pictures as a new kind of source in the grid.** Saves
  the working copies, but every part of Combine (thumbnails, labels, copying) would need a
  second path for non-PDF sources.
- **Encoding every picture as JPEG, as Acrobat does.** Simpler, and Acrobat's files show
  that readers accept it, but PNG screenshots and scanned TIFFs lose quality and the files
  are larger, not smaller.
- **`/Rotate` for the EXIF orientation.** Fewer bytes in the content stream, but the page
  then starts turned, and other apps' "rotate page" would turn it from there.
