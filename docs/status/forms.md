# Forms

Part of the status: [docs/status.md](../status.md) is the index a session reads, with one line for each item; this file has the gaps of filling in forms (section 6.15) in full. Keep both current. The jobs still to come are in [planned-forms.md](planned-forms.md).

Job 1, filling in, was built 2026-12-03 (ADR 0038); job 2, scripts, 2026-12-04 (ADR 0039);
job 3, Prepare form, 2026-12-09 (ADR 0040).

- **Scripts that need shaping can't be filled in:** Arabic, Hebrew, Indic and South-East
  Asian text is refused with a plain message ("Lectrix can't write these characters into
  the form field…"), since the appearance writer places one glyph per character, left to
  right. Shaping (HarfBuzz, or a smaller shaper) may come as a second step; ADR 0038 puts
  it off.
- **Fonts on Linux and macOS:** the fallback fonts for letters the form's font and the
  standard fonts lack are found through the font index on Windows (ADR 0005), but on Linux
  and macOS from a list of well-known font files, until the index covers those systems.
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
  layouts, no rollover look); formats, validation and calculations can't be made (job 4;
  those a field has are kept, and a date field's format can be picked); a field can't be
  dragged to another page (cut and paste it there); aligning, centring and sizing work on
  the fields picked page by page; a page turned on screen turns the boxes' names and the
  name box with it; fields are moved without snapping to a grid or to other fields, and the
  pages don't scroll while a field is dragged to their edge.
- **Prepare form, copies:** fields go on the system clipboard in Lectrix's own way (HTML
  with JSON in it), so they paste only into Lectrix; Acrobat gets their names as text. A
  pasted field with "another action" (submit, a named action) gets none: only the actions
  Lectrix writes are copied.
- **Not checked by a person yet:** fields made in Prepare form in Acrobat's Prepare Form,
  Foxit, Edge and Firefox (the manual checklist, "Forms"); filled forms in Acrobat, Foxit, Edge and Firefox (the
  manual checklist, "Forms"), real forms (W-9, 1040, a Russian form) and a hybrid XFA form
  from the wild; the harness checks MuPDF, PDFium and pdf.js on the sample form.
- **Test corpus:** the local corpus's `12-forms-many-widgets.pdf` holds 1,356 push buttons
  (navigation, no field to fill), so it measures only reading: every page's fields of its
  343 pages, the file opened too, in 92 ms (2026-12-03, release `pdf-cli forms list`).
  `11-forms.pdf` has one text field. A form with many fillable fields is still to be added.
