# Forms

Part of the status: [docs/status.md](../status.md) is the index a session reads, with one line for each item; this file has the gaps of filling in forms (section 6.15) in full. Keep both current. The jobs still to come are in [planned-forms.md](planned-forms.md).

Job 1, filling in, was built 2026-12-03 (ADR 0038); job 2, scripts, 2026-12-04 (ADR 0039);
job 3, Prepare form, 2026-12-09 (ADR 0040); job 4, formats, checks and calculations in
Prepare form, 2026-12-10 (ADR 0041); job 5, finding fields, 2026-12-10 (ADR 0042); job 6,
form data and the flattened copy, 2026-12-13 (ADR 0044); job 7, Fill & Sign, 2026-12-13
(ADR 0045).

- **Scripts that need shaping can't be filled in:** Arabic, Hebrew, Indic and South-East
  Asian text is refused with a plain message ("Lectrix can't write these characters into
  the form field…"), since the appearance writer places one glyph per character, left to
  right. Shaping (HarfBuzz, or a smaller shaper) may come as a second step; ADR 0038 puts
  it off.
- **The editor types in Helvetica** at the field's size, so text typed in a field whose
  font is Times, Courier or the form's own looks a little different until it is sent and
  drawn by Rust.
- **A list box's rows** are laid over the page's own rows from the field's top edge, while
  the appearance draws them from inside its border: on a field with a thick border the
  item under the first click is up to a border's width off.
- **Scripts, what isn't run:** focus, blur, enter and exit actions, widgets' page open and
  close actions, and the document's will-save, did-save, will-print and will-close actions
  don't run.
- **MuPDF's JavaScript API is Acrobat's in part:** `util.printf`, `printd`, `printx` and
  `scand`; `app.alert`, `execMenuItem` and `launchURL`; a field's `value`, `type`,
  `borderStyle`, `textColor`, `fillColor`, `display` and `name`; the document's
  `getField`, `resetForm`, `calculateNow`, `print`, `mailDoc`, page count and metadata;
  `console`; and the `AF…` functions. A script that calls something else (`app.response`,
  `Field.setItems`, `this.getPageNthWord`) stops with an error in the log; one that sets
  another property (`readonly`, `required`) changes nothing. Keystroke scripts other than
  Acrobat's number check run as the value is committed, not on each key.
- **The date picker** writes only formats of a day, a month and a year; a field with a time
  in its format is typed in.
- **Prepare form, what it doesn't do yet:** buttons have a label only (no icons, no icon
  layouts, no rollover look); a field can't be
  dragged to another page (cut and paste it there); aligning, centring and sizing work on
  the fields picked page by page; a page turned on screen turns the boxes' names and the
  name box with it; fields are moved without snapping to a grid or to other fields, and the
  pages don't scroll while a field is dragged to their edge.
- **Formats and calculations, what isn't there yet:** a special format or mask is checked
  when the value is sent, not key by key (only the number check runs while typing, above);
  picking Custom script starts from an empty box, not from the calls the field had; the
  calculation order isn't worked out from what each field depends on (as in Acrobat, the
  user orders it); a sum of a group's name (`items`, for `items.0`, `items.1`…), which
  Acrobat reads as every field under it, leaves the group out, since MuPDF has no
  `Field.getArray`; Lectrix offers the fields' own names only. There is no picker for
  time fields.
- **Finding fields, how good it is:** measured only on the sample form Lectrix makes
  (`pdf-cli forms gen-flat`, every field found and nothing more) and on the local corpus's
  documents without forms (no field on 26 of 30 files, about 8,000 pages; a few on three:
  real signature lines on a thesis's title page, a magazine's picture drawn as a pattern,
  some 30 on an atlas's maps and tables). How many fields it finds on real forms without
  fields, and how that compares with Acrobat's recognition, waits for such forms with
  Acrobat's results on them (the user adds them; planned-forms.md, "Tests and corpus").
  It reads what a page draws: a scanned page gives nothing until OCR; fields marked only
  by a tint, labels inside the line or a field without a label are not found; a radio
  group needs a label beside every circle. It takes about 10 to 50 ms a page (release,
  2026-12-10), so a 1,000-page book takes half a minute, with progress and Stop.
- **Form data:** FDF and XFDF only (no tab-separated text, no XML of the form's own
  schema). Imported values aren't checked by the form's keystroke and validate scripts, as
  in Acrobat, so a value the form would refuse when typed goes in; calculations run. A
  file attachment or a field's `/AA` sent in an FDF is ignored: only values are read.
- **Flattened copy, what isn't drawn:** a push button, or an annotation of a type Repair
  annotations doesn't draw (a sound, movie, 3D or redact annotation, or a reply) that
  comes without an appearance is taken out and drawn as nothing; MuPDF would show its own
  drawing of it on screen. It makes the copy in one go, without progress or Stop: 1.5 s for
  the corpus's 343 pages and 1,356 buttons (`12-forms-many-widgets.pdf`, release
  `pdf-cli forms flatten`, 2026-12-13). A tagged document's structure tree still names the
  annotations taken out, as after MuPDF's own flatten; readers ignore such references.
- **Prepare form, copies:** fields go on the system clipboard in Lectrix's own way (HTML
  with JSON in it), so they paste only into Lectrix; Acrobat gets their names as text. A
  pasted field with "another action" (submit, a named action) gets none: only the actions
  Lectrix writes are copied.
- **Fill & Sign, what Acrobat makes of Lectrix's items:** written as Acrobat writes them
  (ADR 0045), but not yet opened in Acrobat by a person: whether its Fill & Sign moves,
  edits and deletes Lectrix's text and marks, and a signature without its `/AssetID` and
  `/FieldOwner`, drawn as vector strokes where Acrobat writes a picture (the manual
  checklist, "Forms"). If Acrobat won't take strokes, a drawn signature is to be written as
  a picture.
- **Fill & Sign, what it doesn't do yet:** items go to Acrobat's `/fields` container and
  move to `/excludedFields` when a signature is placed, as Acrobat's files show (ADR 0045);
  whether Acrobat moves the items of an earlier session too, as Lectrix does, is not
  known, since no signature could be placed in the test. Text snaps to what Find fields finds and to horizontal lines (rules,
  underscores, dot leaders), not to slanted or vertical ones; a line on a page that has no
  fields to find is read when the tool is first used on it. The editor types in Arial
  (Liberation Sans on Linux) where the item is drawn in Helvetica, and in Courier New for
  letter boxes, both without kerning as the item is written, so a line ends where it will;
  text in a font Lectrix embeds for letters Helvetica lacks may still end a little
  differently once written. On a page turned on screen, the editor turns with the page.
- **Fill & Sign's fonts and lifted items:** text in an installed font is written embedded,
  as form fields are, but whether Acrobat's Fill & Sign retypes it in that font or its own
  has not been tried by a person. The font list leaves out fonts with PostScript (CFF)
  outlines, which Lectrix can't embed yet, and fonts without Latin letters (Wingdings,
  CJK-only fonts). While items are dragged or turned, the page's images without them and
  of them alone come from Rust (tens of milliseconds; the outline moves alone until then)
  and are drawn at most 16 million pixels a page, so a page zoomed in far shows them a
  little soft; overlapping items each carry a sliver of the other's drawing.
- **Fill & Sign's typed signature** offers the handwriting fonts installed: Segoe Script,
  Segoe Print and Ink Free on Windows, and on Linux and macOS whatever
  `fonts::fallback::HANDWRITING` names that the font index finds (ADR 0046), which on most
  Linux systems is nothing until a font such as Purisa or URW Chancery L is installed; then
  a typed name is written in a standard serif font. Drawn signatures and pictures work
  everywhere. No font is bundled (the user's choice, 2026-12-13).
- **Not checked by a person yet:** form data exchanged with Acrobat both ways, and
  flattened copies in Acrobat, Foxit, Edge and Firefox; fields made in Prepare form in Acrobat's Prepare Form
  (formats, checks and calculations in its Format, Validate and Calculate tabs too),
  Foxit, Edge and Firefox (the manual checklist, "Forms"); filled forms in Acrobat, Foxit, Edge and Firefox (the
  manual checklist, "Forms"), real forms (W-9, 1040, a Russian form) and a hybrid XFA form
  from the wild; the harness checks MuPDF, PDFium and pdf.js on the sample form.
- **Test corpus:** the local corpus's `12-forms-many-widgets.pdf` holds 1,356 push buttons
  (navigation, no field to fill), so it measures only reading: every page's fields of its
  343 pages, the file opened too, in 92 ms (2026-12-03, release `pdf-cli forms list`).
  `11-forms.pdf` has one text field. A form with many fillable fields is still to be added.
