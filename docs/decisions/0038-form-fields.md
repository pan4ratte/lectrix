# 0038: Form fields drawn from their appearances, which Lectrix writes

- Status: accepted (the user's decisions, 2026-12-03)
- Date: 2026-12-03

## Context

Filling in forms moves from "Not in v1" (AGENTS.md section 1) into the product, in seven
jobs ([planned-forms.md](../status/planned-forms.md)); this is the first, filling in
without JavaScript. Two questions shape it: what the viewer shows of a field, and who
writes a filled field's appearance stream, which is what every other reader shows and
prints (section 5.1, rule 2, for annotations).

A spike (2026-12-03) filled text fields through MuPDF's appearance code
(`pdf_set_text_field_value` with `pdf_update_appearance`) in Latin, Polish, Cyrillic,
Greek, CJK and Arabic values, comb, multiline and turned fields, and rendered them in
MuPDF, PDFium and pdf.js:

- Right only for Windows-1252 Latin, Cyrillic and Greek, and (with the font hooks of ADR
  0005) CJK.
- Other Latin letters (Polish, Czech, Turkish, Romanian, Vietnamese) go through MuPDF's
  HTML layout, which draws one-line fields too low (clipped) and drops letters its Nimbus
  Sans lacks.
- Arabic, Hebrew, Thai and Indic text comes out blank.
- The form's own font (`/DA` in `/DR`) is replaced with Helvetica.
- A failed synthesis is swallowed with a warning; `pdf_reset_form` marks checkboxes dirty,
  so their appearances are made again, against section 5.1 rule 10; `/V` of a checkbox is
  written as a string.

## Decision

1. **The viewer shows a field's appearance** (the page's own pixels), and lays a control
   of its own over each fillable field: transparent until used, opaque in the field's
   colours while typed in. Rejected: HTML controls over every field all the time, as
   pdf.js does, which show something other than the file.
2. **Lectrix writes text and choice field appearances itself** (`pdf-core/src/forms/
   appearance.rs`, the user's choice after the spike). The text is written in the form's
   font when that font encodes every character and is not a subset; else in the standard
   font of the field's look (Helvetica, Times, Courier) when Windows-1252 has them; else in
   installed TrueType fonts that have them (the font index, ADR 0005, and the system's
   fonts by look), embedded as subsets (CIDFontType2, Identity-H, with ToUnicode) made by
   Lectrix's own TrueType subsetter (`fonts/sfnt.rs`; no new dependency). Layout as
   Acrobat's: the border and background from `/MK`, the text inset twice the border width
   (four times for bevelled and inset borders), clipped to the inside, in `/Tx BMC … EMC`;
   one line centred, wrapped lines from the top, comb cells, list box rows with Acrobat's
   highlight, automatic sizes as Acrobat's; `/MK /R` turns the form with its `/Matrix`.
   Text that needs shaping (Arabic, Hebrew, Indic, South-East Asian scripts) is refused for
   now, with a plain message; shaping may come as a second step.
3. **Checkboxes and radio buttons keep their appearances:** a change sets `/AS` on each
   widget to its on-state where its appearance has it, else `/Off`, and `/V` as a name.
   Only what differs is written. A button without appearances gets them from Lectrix
   (ZapfDingbats' mark from `/MK /CA`, or a dot in a round radio button), on-state `/Yes`
   for a checkbox and the button's place for a radio button.
4. **Clear form** is Lectrix's own (`forms::reset_form`), not `pdf_reset_form`: `/V` to
   `/DV` (or removed), button states as above, stale `/I` removed, appearances drawn anew
   for fields that changed. Read-only fields keep their values.
5. **Hybrid XFA:** the first change of a field takes `/AcroForm /XFA` out, in the same
   journal step, and the user is told once (the user's decision). A dynamic XFA form gets
   a banner only.
6. **Permissions:** filling needs the annotate or the fill-in-forms permission (bits 6 or
   9), `DocumentFlags.can_fill_forms`.

## Consequences

- Filled fields look the same in MuPDF, PDFium and pdf.js (the interop harness's `forms`
  suite checks it) and in Acrobat (the manual checklist), in scripts MuPDF could not draw.
- Arabic, Hebrew and Indic values can't be written yet (a known gap in
  [docs/status/forms.md](../status/forms.md)); on Linux and macOS the fallback fonts are a
  list of well-known files until the font index covers those systems (since ADR 0046, it
  does; the files stay as a last resort).
- Embedding a subset adds a few kilobytes per filled field that needs one.
- The interop harness now has PDFium set up forms (`init_forms`), as Chrome and Edge do,
  and pdf.js read its standard fonts from a path, which it couldn't from a `file://` URL
  under Node.

## Alternatives considered

- **MuPDF's appearance code** for everything: wrong or blank output outside Windows-1252
  and CJK (above).
- **`/NeedAppearances true`** and no appearances: Acrobat redraws fields itself, but
  PDFium and pdf.js draw them inconsistently, printing differs, and Acrobat then asks to
  save on closing. Section 5.1 rule 2 asks for appearances.
- **A shaping library (HarfBuzz) now:** a large C dependency for the scripts refused
  above; put off to a second step.
