# 0044: Form data is read and written by Lectrix (FDF by hand, XFDF with quick-xml), and the flattened copy is drawn by Lectrix as the pages print

- Status: accepted
- Date: 2026-12-13

## Context

Job 6 of the forms plan ([planned-forms.md](../status/planned-forms.md)): what a form holds
exported as form data (Acrobat's File > Export > Form data, FDF and XFDF), form data
imported into a form, and a flattened copy, the fields (and, as an option, the
annotations) drawn into the pages so the copy looks the same everywhere and can't be
changed.

MuPDF reads FDF, which is PDF syntax: `pdf_open_document` on an FDF file gives a document
whose catalog holds `/FDF /Fields`. It writes no FDF and knows nothing of XFDF, which is
XML. Its `pdf_bake_document` draws annotations and widgets into the pages, but:

- it synthesizes the appearances it lacks with MuPDF's own code, which for text and choice
  fields is what ADR 0038 replaced;
- it draws an annotation whatever its flags say, so a field marked "visible but doesn't
  print" or Hidden ends up drawn on the page;
- it drops a widget's optional content (`/OC`), so a field shown only in one layer shows
  in every one.

The user decided (2026-12-13): FDF and XFDF (no tab-separated text); `quick-xml` for XML;
the copy as printed (what doesn't print is left out); and import fills read-only fields,
as Acrobat's does, while typing still can't.

## Decision

1. **Form data in `pdf-core` `forms/data.rs`.** Export reads every field with widgets, in
   the form's order, empty ones too (as Acrobat's export has them): text and choice
   fields' values, checkboxes' and radio buttons' states (`Off` if none); push buttons and
   signatures are left out. Lectrix writes FDF itself (`%FDF-1.2`, `/FDF /Fields` nested by
   the dotted parts of the names, `/F` the document's file name, strings as PDF text
   strings: escaped ASCII, else UTF-16BE) and XFDF itself (Adobe's namespace, nested
   `<field name>` elements with `<value>`s, `&#13;` for a line break). It reads FDF through
   MuPDF (`PdfDocument::from_copied_bytes`) and XFDF with `quick-xml` 0.42 (MIT, already in
   `lectrix.exe` through Tauri's plist reader, so nothing new is shipped; no default
   features). A file of neither kind, or with no values, is refused in plain words.
2. **Import is one operation** (`Operation::ImportFormData`, "Import form data"): each value
   goes to the field of that name, written as a fill writes it (`fill::write_widget`, so
   appearances are Lectrix's, rule 2 of the interop profile's "Forms"), read-only fields
   included. A checkbox's or radio button's value is its state name or, failing that, its
   `/Opt` export value. A value that can't be written (text that needs shaping, an item the
   list lacks) leaves its field as it was and is reported, as are names the form lacks.
   The form's calculations run once after (ADR 0039); keystroke and validate scripts
   don't, as in Acrobat's import. A hybrid form's XFA is taken out in the same step when a
   field was filled. It needs the fill permission (bit 6 or 9).
3. **The flattened copy in `pdf-core` `flatten.rs`,** Lectrix's port of the page step of
   `pdf_bake_document`: for each page, each widget (and, when asked, each annotation other
   than a link or pop-up) is taken out of `/Annots`; if it prints (`/F` Print, not Hidden)
   its normal appearance (`/AP /N`, the `/AS` state of a button) is drawn into the page as a
   form XObject placed by `/Rect`, the BBox and `/Matrix` (PDF 12.5.5), in a `q … Q` after
   the page's content (balanced first, with MuPDF's `pdf_count_q_balance` through the shim),
   inside `/OC … BDC … EMC` when the annotation has optional content. What lacks an
   appearance gets Lectrix's first: text and choice fields from `appearance.rs`, checkboxes
   and radio buttons from `fill.rs`, signature fields their frame, annotations as Repair
   annotations draws them. `/AcroForm`, `/Perms` and `/NeedsRendering` are taken out of the
   catalog; links stay.
4. **Made like Save as, never in the open document:** the document is saved in full to a
   staging file beside the target, opened, flattened in one journal step, its PDF/A claim
   taken out (a flattened copy no longer holds what the claim promised, section 5.4), and
   written with unused objects dropped and streams compressed. The copy keeps the
   document's encryption and permissions (it is written from the document, as Save as is),
   needs no permission of its own (it changes nothing in the document), can't be written
   over the document's own file or a file open in a tab, and opens in a new tab. Nothing in
   the open document changes.

## Consequences

- Export and import round-trip with Acrobat's files and each other; a FDF or XFDF from
  Acrobat is read as Acrobat writes it (`/Kids` with partial names, `/V` as a string,
  name or array; `<value>` per list item).
- Read-only fields take imported values, as in Acrobat, which differs from typing (section
  5.5); the spec and interop profile say so.
- A copy looks as the document prints in Lectrix. Where MuPDF would draw a field Lectrix
  has no appearance for (a push button without one), nothing is drawn; such a field is
  rare and the gap is listed in [forms.md](../status/forms.md).
- A tagged document's structure tree still names the annotations taken out (as after
  `pdf_bake_document`); readers ignore such references.

## Alternatives considered

- **`pdf_bake_document`:** less code, but MuPDF's appearances for text fields (against ADR
  0038), every field drawn whatever its print flag, and layers lost.
- **Printing to a PDF and keeping that:** the pages would be rebuilt (fonts, structure,
  bookmarks, labels lost or rewritten) and the copy would no longer be the document.
- **Writing XFDF with string templates and reading it with a hand-written parser:** writing
  is done that way (XFDF output is small and fixed), but reading other apps' XML
  (entities, CDATA, encodings, namespaces) needs a real parser, which `quick-xml` is.
- **A flatten in the open document, undone after Save as:** the user's document would
  change for a moment, and an error mid-way would leave it changed.
