# Planned forms

Part of the status: [docs/status.md](../status.md) is the index a session reads, with one line for each item; this file has the plan in full. Keep both current.

Planned 2026-12-03. Filling in forms and creating and editing their fields, to Acrobat's
bar where an open-source approach can reach it. Job 1 (filling in) is built: AGENTS.md
section 5.5 has the form rules, `docs/spec/forms.md` (section 6.15) the feature, ADR 0038
the appearances, and [forms.md](forms.md) its gaps.

## Decided by the user (2026-12-03)

- Creating and editing fields is part of the feature, beside filling them in.
- **JavaScript in forms:** mupdf-sys's `js` feature (mujs, ISC) turned on; on by default,
  with a setting to turn it off, as Acrobat has.
- **Hybrid XFA forms** (XFA beside AcroForm fields): `/XFA` is taken out of `/AcroForm`
  at the first change of a field, and a banner says so once; otherwise Acrobat shows the
  XFA data and ignores what was filled in.
- **Fields are highlighted by default** (a light tint, required fields outlined), with a
  View menu item and a setting.
- **Lectrix draws text and choice field appearances itself** (decided 2026-12-03 after
  job 1's spike): MuPDF's appearance code is right only for Windows-1252 Latin, Cyrillic,
  Greek and (with installed fonts) CJK; other Latin letters (Polish, Czech, Turkish,
  Romanian, Vietnamese) go through its HTML layout, which draws single lines too low
  (clipped) and drops letters Nimbus Sans lacks; Arabic, Hebrew, Thai and Indic text
  come out blank; and it replaces the form's own font with Helvetica. Lectrix uses the
  form's font when it can encode the text, Helvetica when that suffices, otherwise a
  subset of an installed font, embedded; Acrobat's layout. Shaping for Arabic and Indic
  scripts may come in a second step. Checkboxes and radio buttons keep their appearances.
- **All the extras:** form data imported and exported (FDF, XFDF), a date picker for date
  fields, a flattened copy, and Fill & Sign for forms without fields.
- **Dynamic XFA forms** (no AcroForm fields, the layout made from the XFA template): not
  supported for now, a banner only (see "Dynamic XFA" below).

## Not included

Digital signing (planned on its own; signature fields can be created and show, but are not
signed), submitting a form (Lectrix never sends anything, AGENTS.md section 2; a Submit
action in a form made in Lectrix is for the apps its readers use), and dynamic XFA (the
user's decision, 2026-12-03: a banner only, revisited after the seven jobs if people bring
such forms).

## Filling in

- **What a field looks like:** its appearance stream, always: what other readers show and
  print. Only the field being edited gets Lectrix's own control over it (an `<input>` or
  `<textarea>` turned with the page and `/MK /R`, as the text box editor is; `Dropdown` for
  combo boxes; an overlay list for list boxes), opaque, so focusing a field needs no new
  page image. On commit Rust sets the value and writes the appearances of all the field's
  widgets; the overlay keeps showing the committed value until the new revision's image
  has loaded, and checkboxes and radio buttons show their new state at once. Rejected:
  HTML controls over every field all the time (pdf.js), which show something other than
  the file.
- **pdf-core `forms/`:** `read.rs` (a page's fields: widget and field object numbers, full
  name, type, flags, rectangle and `/MK /R`, value, on-states, options with export values,
  `/Q`, font size and colour from `/DA`, `/MK` colours, `/TU`); `fill.rs` (one function
  per type: text `/V` as a PDF text string; checkbox `/V` and `/AS` to the on-state named in
  `/AP /N`; radio `/V` on the parent and `/AS` on every kid, radios in unison; choice `/V`
  and `/I` for multi-select); `xfa.rs` (detection, removal); `order.rs` (Tab order from
  `/Tabs`, else `/Annots`). Operations `SetFieldValue { field, value }` ("Fill in
  ‘Name’") and `ResetForm { fields }` ("Clear form"), one undo step each; `DocumentChange`
  lists every page whose fields changed (calculations reach other pages).
- **MuPDF:** `pdf_set_field_value`, `pdf_set_text_field_value`,
  `pdf_set_choice_field_value`, `pdf_toggle_widget`, `pdf_reset_form`,
  `pdf_button_field_on_state`, `pdf_choice_widget_options`, `pdf_text_widget_max_len` (in
  the pinned headers); the crate's `PdfWidget` has the rest, new wrappers in
  `ffi/forms.rs`.
- **IPC:** `page_fields(doc, page, revision)` once per page and revision, `set_field_value`,
  `reset_form`. **CLI:** `pdf-cli forms list`, `pdf-cli forms set … --field Name=Ada`.
- **Frontend `src/lib/features/forms/`:** `FieldLayer.svelte` per visible page, the
  editors, `state.svelte.ts` (focused field, Tab order across pages). Each field is a
  focusable element named from `/TU` or its name, so screen readers reach forms.
- **Keys:** Tab and Shift+Tab between fields (scrolling to them); Enter commits a one-line
  field; Esc reverts the edit; Space toggles a checkbox; arrows in a radio group; Alt+Down
  opens a combo box. Fields answer the text selection and hand tools; with an annotation
  tool a click annotates, as in Acrobat. Edit > Clear form.

## Form rules (AGENTS.md section 5.5, `docs/interop-profile.md`)

1. Filling changes only `/V` (and `/I`), `/AS` and the widgets' `/AP`; everything else,
   unknown keys included, stays (rule 10 of section 5.1).
2. A field with several widgets gets new appearances on all of them.
3. `/NeedAppearances` is left as found; every field Lectrix fills or makes has an
   appearance all the same. Lectrix never sets it.
4. Read-only fields, fields a signature's `/Lock` covers and file-select fields cannot be
   filled; required fields are marked.
5. Encrypted files: filling needs permission bit 6 or 9; creating and editing fields needs
   bit 6. Signed files: the warning before the first edit, incremental saves. PDF/A: a
   change of a field removes the claim, as an annotation does.
6. Fields Lectrix makes are written as Acrobat writes them: field and widget merged when
   there is one widget, `/Kids` otherwise and for radio groups; `/AcroForm /Fields`,
   `/DA (/Helv 0 Tf 0 g)` and `/DR` with `/Helv` and `/ZaDb` created when missing (an
   existing `/DR` kept); each widget with `/Rect`, `/P`, `/F 4`, `/MK` (`/BC`, `/BG`, `/CA`
   for the check style, `/R`), `/BS`, `/DA`, `/Q`, `/FT`, `/Ff`, `/T`, `/TU`, `/V`, `/DV`,
   `/Opt`, `/MaxLen` as they apply, `/AP` with `/N` (and `/D` for buttons; on and `/Off`
   states) from MuPDF's appearance code; format, keystroke, validate and calculate scripts
   as the `AF…` calls Acrobat writes, and `/AcroForm /CO` for the calculation order. Names
   are unique among siblings; dots make the hierarchy.

## Creating and editing fields

As Acrobat's Prepare Form, proposed for the user's review:

- **Prepare form:** a mode of a document, as Organize pages is (section 6.7), from Tools
  (and the start screen, which opens a file in it). Fields show as boxes with their names
  and cannot be filled meanwhile.
- **Making fields:** a bar of types (text, checkbox, radio button, list box, dropdown,
  button, signature, date: a text field with a date format); a drag places one, a click
  places one of the default size. Names are made from the type (`Text1`, `Check Box2`) and
  can be changed at once.
- **Changing them:** select one or several (click, Ctrl+click, marquee), move, resize
  (the annotation handles and `geometry.ts`), arrow keys (1 pt, Shift 10 pt), align,
  centre, distribute, match size, delete, copy and paste (new names), Duplicate on pages…
  (the same field on each page, so one value), Create multiple copies (a grid of fields).
  Every change is one undo step.
- **Fields panel:** the fields by name in their hierarchy, to rename, select and order:
  Tab order (by rows, by columns, by structure, by hand, written as `/Tabs` or by
  reordering `/Annots`) and the calculation order.
- **Properties dialog,** with Acrobat's tabs: General (name, tooltip, visible, hidden,
  visible but not printed, read-only, required, orientation), Appearance (border colour,
  width and style, fill, font and size among the base-14 fonts, text colour), Options (per
  type: alignment, default value, multiline, scroll, password, character limit, comb,
  spell check; check style and export value; items with export values, sort, editable,
  multiple selection, commit at once; button caption and layout), Actions (go to a page,
  open a web link, reset the form, show or hide a field, run JavaScript, submit), Format
  (number, percentage, date, time, special, custom script), Validate (range, script),
  Calculate (sum, product, average, minimum, maximum of chosen fields, simplified field
  notation, custom script). Editing another app's field changes only what was edited,
  plus its appearances.
- **Finding fields automatically** (Acrobat's form field recognition): fields proposed
  from a page's vector content (underscore runs and lines with a label before them,
  boxes, comb cells, small squares as checkboxes), named from the nearest label, made in
  one undo step. Scans wait for OCR.

## Extras

- **Form data:** File > Export > Form data (FDF, XFDF) and File > Import form data, as
  Acrobat's; XFDF needs an XML parser (a dependency to name; `quick-xml`, MIT, is the
  candidate). Whether MuPDF reads FDF itself is to be checked.
- **Date picker:** for fields whose format script is `AFDate_FormatEx` or Acrobat's date
  format, a calendar beside the field, writing the date in the field's format.
- **Flattened copy:** the fields (and, as an option, the annotations) drawn into the
  pages, in a copy; MuPDF's `pdf_bake_document`, checked against the write rules.
- **Fill & Sign** for forms without fields: text, ✓, ✗, ● and the date placed anywhere.
  How Acrobat writes them is read from a file it makes (Acrobat DC is installed here)
  before Lectrix's form is chosen.

## Dynamic XFA

XFA (XML Forms Architecture) is Adobe's XML form format from LiveCycle Designer (now AEM
Forms Designer), stored in `/AcroForm /XFA`. A static XFA form has a fixed layout drawn
in the PDF, usually with AcroForm fields too (a hybrid form, handled above). A dynamic
form has no real pages: the file holds a placeholder page ("Please wait… If this message
is not eventually replaced…") and the layout is computed from the XML template as data
comes in (sections that grow, rows added, pages added), with FormCalc and JavaScript
against XFA's own object model. ISO 32000-2 (PDF 2.0) deprecates XFA.

Ways to support it, considered and put off by the user (2026-12-03): Lectrix's own XFA engine in Rust (layout, data
binding, FormCalc, the XFA script model, rich text; pdf.js's XFA support, the nearest
open-source model, is large and still lays out some forms wrongly); PDFium built with XFA
(BSD, but needs V8, adding tens of megabytes to an 8.7 MB download); or a notice only.
For now: a banner saying the form is a dynamic XFA form that Lectrix cannot show, with
what to use instead.

## Jobs

Each committed before the next, after the user tries it.

1. **Built 2026-12-03. Filling in, without JavaScript:** everything under "Filling in", hybrid XFA, Clear
   form, highlighting, the dynamic XFA banner. It starts with a spike on appearances:
   Latin, Cyrillic, Greek, CJK and Arabic values, comb and multiline fields, rotated
   widgets; whether MuPDF keeps the form's `/DR` font or uses Helvetica; the results in the
   four readers. ADR 0038 (fields drawn from their appearances, MuPDF's appearance code,
   XFA).
2. **JavaScript:** formatting, keystroke, validation and calculation scripts; `app.alert`
   as Lectrix's dialog (`pdf_set_doc_event_callback`), `launchURL` through `open_link`
   (http and https), mail, print, submit and menu items refused; the setting; the date
   picker. ADR 0039 (mujs: license, size, safety).
3. **Prepare form:** making, changing and deleting fields of every type, the Fields panel,
   names, Tab order, the General, Appearance, Options and Actions tabs.
4. **Format, Validate and Calculate tabs** and the calculation order.
5. **Finding fields automatically.**
6. **Form data** import and export, and the **flattened copy**.
7. **Fill & Sign.**

## Tests and corpus

- `testgen.rs` fixtures: every field type, a rotated page, `/MK /R 90`, a CropBox not at
  (0, 0), kids sharing a field, radios in unison, `/NeedAppearances` without appearances,
  a hybrid and a dynamic XFA form, calculated fields.
- Round trips for filling, making and editing each type, `qpdf --check` on every output; a
  `forms` interop suite (filled and made through `pdf-cli`, each engine shows the value
  and reads it back); `tests/e2e/specs/forms.test.mjs`.
- Real forms for the local corpus, which has two: IRS W-9 and 1040 (public domain), a
  Russian form, a form made in Acrobat DC here, a hybrid XFA form, a form with
  calculations, a flat form for field finding.
- Manual checklist: in each reader values show and stay editable; Acrobat closes a filled
  form without asking to save (which would mean it redid the appearances); fields made in
  Lectrix open in Acrobat's Prepare Form with their properties.
- Performance: a checkbox's change visible in under 100 ms; `page_fields` on
  `12-forms-many-widgets.pdf` (1,356 widgets) measured; first page and scrolling unchanged.

## Risks

- **Scripts without glyphs:** MuPDF's appearance code adds fonts for Latin, Greek and
  Cyrillic, CJK only when CJK fonts are built in; Arabic, Hebrew, Thai, Devanagari and
  others get no glyphs until Lectrix embeds a font itself (the Windows font index, ADR
  0005, could give one).
- **A script that never ends** would stop its document's actor; mujs's limits are to be
  checked before job 2.
- **MuPDF's JavaScript** implements part of Acrobat's API; forms with heavy custom scripts
  may misbehave.
- **Field finding** is heuristic; Acrobat's recognition is the bar and may not be reached.
