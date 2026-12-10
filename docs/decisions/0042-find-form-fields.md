# 0042: Fields are found by Lectrix's own reading of a page's drawing and text, and added as one undo step

- Status: accepted
- Date: 2026-12-10

## Context

Job 5 of the forms plan ([planned-forms.md](../status/planned-forms.md)): Prepare form
(ADR 0040) finds the fields a form made without them asks for, as Acrobat's form field
recognition does when it prepares a document with no fields. The user decided that it runs
by itself when Prepare form starts on a document without fields, as in Acrobat, and that
the bar's **Find fields** runs it again; and that Lectrix measures it on sample forms it
makes, until the user adds real forms without fields with Acrobat's results.

Acrobat's recognition is a trained model of Adobe's, not published. MuPDF has nothing of
the kind: it gives a page's drawing (paths, text, images, through a device) and its text
with each character's place and font (structured text). No AGPL-compatible library finds
form fields in a PDF's vectors; the machine-learning detectors that exist work on page
images, need a model of tens or hundreds of megabytes and an inference runtime, and are
trained on scans.

## Decision

1. **Lectrix's own heuristics in `pdf-core`** (`forms/find.rs`), over two readings of a
   page's own content (`Part::PageOnly`: no annotations, no widgets, so fields already
   there don't count as boxes): a MuPDF device that collects straight horizontal and
   vertical strokes and thin fills (lines), the edges of rectangles drawn or tinted, small
   circles, the outlines of symbol-font glyphs that are hollow squares (ZapfDingbats'
   box), and everything else drawn (curves, images, dark bars) as marks; and the
   structured text, split into phrases at wide gaps, with runs of underscores and dot
   leaders made lines and box characters made boxes. From these:
   - the lines' lattice gives closed cells; a blank cell is a text field (a table's,
     named after its column header, `QuantityRow1`, Acrobat's way), a small square one a
     checkbox, a row of three or more small adjoining ones a field with a box per letter;
   - a line with a label at its left, under it or over it is a text field above the line,
     as tall as the label's text allows;
   - a box glyph or small square with a label at its right is a checkbox; small circles
     in a row or column, each with a label, are a radio group named by the question;
   - every field needs a label, a header or a question, and its name and tooltip come
     from it; date and signature words make date and signature fields.
   What is not a form is left out by rule: heading and running-head rules, tables with
   data in them, tables of contents' leaders, frames around pictures and text (marks
   inside), lines through or under prose, pages that are mostly prose, and places a field
   already takes.
2. **One undo step:** what is found goes back to Rust as `FormEdit::AddFound`, which makes
   each field with Prepare form's own `create` (so found fields are written exactly as the
   field tools write them, section 5.5) and then sets tooltips, characters and comb,
   multiline and radio values with the same edits as the Properties. Radio buttons found
   together join one group.
3. **Read in chunks from the frontend:** `find_form_fields` reads up to 16 pages a call
   (the frontend asks for 4), on the command's own thread, from display lists made for
   the purpose and not cached, so the bar shows progress, Stop and Esc are heard between
   calls, and the document's actor is busy only while each list is made.
4. **Measured on samples:** `testgen::flat_form_document` holds every kind the finder
   knows on page 1, with the expected fields (`FLAT_FORM_FIELDS`), and on page 2 what it
   must leave alone (a heading rule, a data table, a table of contents, prose);
   `tests/form_find.rs` requires all and only those fields. `pdf-cli forms find` runs it on
   any file, which is how the local corpus of documents without forms was checked for
   fields found where there are none.

## Consequences

- It is a heuristic: it finds what its rules describe and can miss a layout they don't
  (fields marked only by a tint, shaded cells, labels inside the line), and on unusual
  pages (maps, tables of words with empty cells) it can add a field that isn't one. The
  user checks what it added; one Undo takes it all away. How it compares with Acrobat's on
  real forms is not known until such forms are measured (a gap in
  [forms.md](../status/forms.md)).
- A scanned page has no lines or text to read; it waits for OCR.

## Alternatives considered

- **A trained detector on page images** (an object-detection model for form fields):
  closer to Acrobat on scans and odd layouts, but a large model and an inference runtime
  in the installer, against the app's size and memory targets, and no AGPL-compatible
  model trained on PDF forms was found. It could come with OCR, which needs the same
  machinery, and would then take this finder's place on scans.
- **Proposing fields to accept one by one** before adding them: the user chose Acrobat's
  way, which adds them all and lets the user change or delete them; Undo takes them all
  away.
- **Reading the rendered page's pixels for lines:** slower, and loses what the vectors
  say exactly (where a stroke ends, which glyph is a box, the label's font).
