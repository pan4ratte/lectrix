# Forms

Part of the status: [docs/status.md](../status.md) is the index a session reads, with one line for each item; this file has the gaps of filling in forms (section 6.15) in full. Keep both current. The jobs still to come are in [planned-forms.md](planned-forms.md).

Job 1, filling in without JavaScript, was built 2026-12-03 (ADR 0038).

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
- **No scripts yet** (job 2): formatting (dates, numbers), validation and calculated fields
  don't run; a field's script-made value shows as the file has it.
- **Not checked by a person yet:** filled forms in Acrobat, Foxit, Edge and Firefox (the
  manual checklist, "Forms"), real forms (W-9, 1040, a Russian form) and a hybrid XFA form
  from the wild; the harness checks MuPDF, PDFium and pdf.js on the sample form.
- **Test corpus:** the local corpus's `12-forms-many-widgets.pdf` holds 1,356 push buttons
  (navigation, no field to fill), so it measures only reading: every page's fields of its
  343 pages, the file opened too, in 92 ms (2026-12-03, release `pdf-cli forms list`).
  `11-forms.pdf` has one text field. A form with many fillable fields is still to be added.
