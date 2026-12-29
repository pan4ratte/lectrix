# Planned forms

Part of the status: [docs/status.md](../status.md) is the index a session reads, with one line for each item; this file has the plan in full. Keep both current.

Planned 2026-12-03. Filling in forms and creating and editing their fields, to Acrobat's
bar where an open-source approach can reach it, in seven jobs. **Jobs 1 (filling in,
2026-12-03, af04177), 2 (JavaScript, 2026-12-04, e4c71e7), 3 (Prepare form, 2026-12-09,
b40f208), 4 (Format, Validate and Calculate, 2026-12-10, ca7a3b0), 5 (finding fields
automatically, 2026-12-10, bb3b99d), 6 (form data and the flattened copy, 2026-12-13,
cf3ed18) and 7 (Fill & Sign, 2026-12-13) are built: the plan is done.** What is built is
described by AGENTS.md section 5.5 (the form rules), [docs/spec/forms.md](../spec/forms.md)
(section 6.15), ADR 0038 (who draws appearances), ADR 0039 (scripts), ADR 0040 (Prepare
form), ADR 0041 (formats and calculations), ADR 0042 (finding fields), ADR 0044 (form data and
the flattened copy), ADR 0045 (Fill & Sign) and [docs/interop-profile.md](../interop-profile.md), "Forms"; its gaps are in
[forms.md](forms.md).

**How to run a job.** Each job is committed before the next starts, after the user has
tried it in the app. A session that starts one reads this file, the spec, ADR 0038 and
`forms.md`, then the job's section below; its open questions go to the user before building
(AGENTS.md section 10: stop and ask), and a spike comes first where the job says so. Each
job changes the spec, the interop profile, the changelog (section Forms), the manual
checklist and `forms.md` in its own commit, and moves its line here to "Built".

## Decided by the user (2026-12-03)

- Creating and editing fields is part of the feature, beside filling them in.
- **JavaScript in forms:** MuPDF's JavaScript (mujs, ISC) turned on; on by default, with a
  setting to turn it off, as Acrobat has.
- **Hybrid XFA forms:** `/XFA` is taken out of `/AcroForm` at the first change of a field,
  and the user is told once (built in job 1).
- **Fields are highlighted by default,** with a View menu item and a setting (built).
- **Lectrix draws text and choice field appearances itself** (after job 1's spike; ADR
  0038). Checkboxes and radio buttons keep their appearances. Shaping for Arabic, Hebrew
  and Indic scripts may come as a second step.
- **All the extras:** form data imported and exported (FDF, XFDF), a date picker for date
  fields, a flattened copy, and Fill & Sign for forms without fields.
- **Dynamic XFA forms:** a banner only (built), revisited after the seven jobs if people
  bring such forms.

## Not included

Digital signing (planned on its own; signature fields can be made and show, but are not
signed), submitting a form (Lectrix never sends anything, AGENTS.md section 2; a Submit
action in a form made in Lectrix is kept for the apps its readers use), and dynamic XFA.

## What job 1 left to build on

- **pdf-core `forms/`:** `read.rs` (a page's fields as `FormField`, Tab order from `/Tabs`
  or `/Annots`, push buttons left out), `fill.rs` (`set_field_value`, `reset_form`, buttons
  without appearances), `appearance.rs` (Lectrix's appearance writer: `write` for text
  and choice fields, `write_button`, `widget_frame`, `form_xobject`), `xfa.rs` (detection,
  removal),
  `fonts/sfnt.rs` (TrueType subsetter), `fonts/fallback.rs` (fonts by look and by
  character). Operations `SetFieldValue` and `ResetForm` in `ops.rs`.
- **IPC:** fields come with `get_page_text` (`PageText.fields`); fills go through
  `apply_operation` (`OperationInput::SetFieldValue`, `ResetForm`); `DocumentInfo.xfa`,
  `has_form`; `DocumentChange.xfa_removed`; `DocumentFlags.can_fill_forms`.
- **Frontend `src/lib/features/forms/`:** `FieldLayer.svelte` (one per page, inside
  PageView's turned layer), `actions.ts` (fill, Clear form, Tab across pages), `fields.ts`,
  `XfaBanner.svelte`. `DocState.fieldsOn(page)` keeps a page's last fields while its text
  is read again, so focus survives a fill.
- **Tests:** `crates/pdf-core/tests/forms.rs`, `testgen::form_document` (`pdf-cli
  gen-form`), the interop `forms` suite, `tests/e2e/specs/forms.test.mjs`.

## What job 2 left to build on

- **pdf-core:** `forms/script.rs` (the host trait `ScriptHost`, `start`/`stop`/`hand_over`,
  the snapshot of fields and `redraw_changed`, which draws what scripts changed and then
  clears MuPDF's dirty marks, `check_value`, `click`, `page_event`; `text_format` reads a
  field's `AFNumber_…`/`AFDate_…` calls back into `KeyFilter` and a date format, the start
  of what job 4's dialog needs to show a field's format); `ffi/scripts.{c,rs}` (MuPDF's
  field events, alerts and requests to the host, `settle`); `fill.rs` `press_button` and
  operation `PressButton`; `Session::set_scripts`, `page_shown`, `run_scripts` (the "Form
  script" step, undone for documents that can't be changed).
- **IPC and app:** `src-tauri/src/scripts.rs` (`WindowHost`: alerts block the actor until
  `answer_form_alert`, links wait for `open_form_link`; events `form-alert`, `form-link`,
  `form-print`, `form-refused`); `FormField.keys`, `date_format`; `PageLink.button`;
  `DocumentInfo.page_scripts`; setting `run_form_scripts`.
- **Frontend:** `forms/scripts.svelte.ts` (turning scripts on per document, page shown,
  the question queue), `ScriptDialog.svelte`, `DatePicker.svelte`, `fields.ts`
  (`keyAccepts`, `writeDate`, `readDate`, `datePickable`), push buttons pressed from
  `viewer/links.ts`.
- **Tests:** `crates/pdf-core/tests/form_scripts.rs`, `testgen::form_scripts_document`
  (`pdf-cli gen-form --scripts`, `pdf-cli forms set/clear/press --scripts`), the scripts
  part of the interop `forms` suite, the scripts test in `tests/e2e/specs/forms.test.mjs`.

## What job 3 left to build on

- **pdf-core:** `forms/design.rs` (`form_design`: every widget with `FieldProps`, the tab
  orders, the fonts; `read_action`), `forms/create.rs` (`NewKind`, `create`), `forms/edit.rs`
  (`FieldEdit`, one per property, `RectChange`, `FormEdit` and its `apply`), `forms/tree.rs`
  (names, `attach`/`detach`, `split_field`, `merge_single`); `appearance.rs`
  `write_signature` and push buttons in `write_shown`; operation `EditForm`;
  `Session::form_design`; `DocumentChange.created_widgets`.
- **IPC and app:** `get_form_design`; `OperationInput::EditForm` (`FormEditInput`,
  `FieldEditInput`); `PaneLayout.form_fields_width`.
- **Frontend:** `forms/prepare.ts` (boxes, align, grid, name tree, date formats),
  `prepare.svelte.ts` (`PrepareState`), `mode.ts`, `PrepareBar`, `DesignLayer` (in
  PageView in FieldLayer's place), `FieldsPane`, `FieldProperties` (where job 4's Format,
  Validate and Calculate sections go), `DuplicateDialog`, `CopiesDialog`.
- **Tests:** `crates/pdf-core/tests/form_design.rs`, `pdf-cli forms add/design/delete/
  rename`, the made-fields part of the interop `forms` suite,
  `src/lib/features/forms/prepare.test.ts`, `tests/e2e/specs/prepare-form.test.mjs`.

## What job 4 left to build on

- **pdf-core:** `forms/format.rs` (`FieldFormat`, `FieldValidation`, `FieldCalculation`,
  read strictly from a field's `/AA` and written as Acrobat's calls; `/CO` kept by
  `write_calculation`, `set_calculation_order`; `rename_in_calculations`; simplified field
  notation parsed and translated; a small JavaScript call reader, `single_call`, for any
  later job that reads Acrobat's calls), `forms/aform.js` (the corrections of MuPDF's `AF…`
  functions, run by `script::prelude` when scripts are turned on); `FieldEdit::Format`,
  `Validation`, `Calculation`, `FormEdit::SetCalculationOrder`; a keystroke script's
  committed value kept (`ffi/scripts` `commit_keystroke`).
- **IPC and app:** `FieldProps.format`, `validation`, `calculation`;
  `FormDesign.calculation_order`; `FieldEditInput` `format`, `validation`, `calculation`;
  `FormEditInput::SetCalculationOrder`.
- **Frontend:** `prepare.ts` (the lists of separators, currencies, time formats, specials,
  `formatNumber`, `printDate`, `formatExample`), the Format, Validate and Calculate
  sections of `FieldProperties`, the calculation-order view of `FieldsPane`.
- **Tests:** `crates/pdf-core/tests/form_formats.rs`, `pdf-cli forms format/validate/
  calculate`, the calculations part of the interop `forms` suite, the second test in
  `tests/e2e/specs/prepare-form.test.mjs`.

## What job 5 left to build on

- **pdf-core:** `forms/find.rs` (`find_fields` over a display list of a page's own content,
  `Part::PageOnly` in `render.rs`; `Found`; the lines, cells, circles and box glyphs a page
  draws and its phrases, which a later job, Fill & Sign or OCR, can reuse to place text on
  a form without fields); `clean_name` (a label made a field name); `FormEdit::AddFound`;
  `Session::find_fields`; `testgen::flat_form_document` with `FLAT_FORM_FIELDS`.
- **IPC and app:** `find_form_fields` (pages in chunks), `FoundField`, `FoundFields`,
  `FormEditInput::AddFound`.
- **Frontend:** `PrepareMode.find` and `finding` (the run by itself on a form without
  fields, progress, Stop), the bar's **Find fields**, `notifyFieldsFound`,
  `notifyNoFieldsFound`.
- **Tests:** `crates/pdf-core/tests/form_find.rs` (all and only the sample's fields, one
  undo step, found again nowhere), `pdf-cli forms find` and `forms gen-flat`, the third
  test in `tests/e2e/specs/prepare-form.test.mjs`.

## What job 6 left to build on

- **pdf-core:** `forms/data.rs` (`read_values`, `write_fdf`, `write_xfdf`, `read_file`,
  `import`; `FieldData`, `DataValue`, `ImportReport`), `fill::write_widget` (a value
  written without the read-only check), operation `ImportFormData`, `flatten.rs` (`count`,
  `flatten`: any later job that draws something into a page, Fill & Sign's flatten for one,
  can reuse its placing of an appearance and its `q` balancing, `ffi::q_balance`),
  `annot::draw_missing_appearance`, `save::SaveKind::Collected`, `save::write_bytes_atomic`,
  `Session::form_values`, `flatten_count`, `flatten_copy`.
- **IPC and app:** `pick_form_data`, `export_form_data`, `flatten_info`,
  `save_flattened_copy`; `OperationInput::ImportFormData`, `DocumentChange.form_import`.
- **Frontend:** `forms/data.ts` (the three actions), `forms/formdata.ts` (their messages and
  the question).
- **Tests:** `crates/pdf-core/tests/form_data.rs`, `pdf-cli forms export`, `import` and
  `flatten`, `src/lib/features/forms/formdata.test.ts`, the form data test in
  `tests/e2e/specs/forms.test.mjs`.

## What job 7 left to build on

- **pdf-core:** `fillsign/` (`mod.rs`: `ItemKind`, `Item`, `NewItem`, `SignatureInk`,
  `FillSignEdit` and its `apply`, `items`, `page_items`, `has_items`; the container chain
  and Acrobat's keys; `draw.rs`: marks, lines, ovals, strokes, pictures; `text.rs`: an
  item's text read back from its content through its fonts, Acrobat's hash; `image.rs`: a
  picture of a signature made one), `forms::appearance::text_run` (a line of text in the
  standard fonts or installed ones, for anything else that writes text into a page),
  `fonts::fallback::family_face` and `handwriting_families`; operation `FillSign`;
  `Session::fill_sign_items`; `testgen::acrobat_fill_sign_document` with
  `ACROBAT_FILL_SIGN_ITEMS` (Acrobat's structure, rebuilt without the user's signature).
- **IPC and app:** `get_fill_sign_items`, `get_saved_signatures`, `keep_signature`,
  `pick_signature_image`, `signature_fonts`; `OperationInput::FillSign`
  (`FillSignEditInput`); `src-tauri/src/fillsign.rs` (`SignatureStore`, `signatures.json`).
- **Frontend:** `src/lib/features/fillsign/` (`state.svelte.ts` `FillSignState`,
  `actions.ts`, `fillsign.ts`, `signatures.svelte.ts`, `FillSignBar`, `FillSignLayer` in
  PageView under FieldLayer, `SignatureDialog`, `InkPreview`).
- **Tests:** `crates/pdf-core/tests/fill_sign.rs`, `pdf-cli fill-sign list`, `add` and
  `gen-acrobat`, the Fill & Sign part of the interop `forms` suite,
  `src/lib/features/fillsign/fillsign.test.ts`, `tests/e2e/specs/fill-sign.test.mjs`.

## Form rules for the jobs to come

The rules of jobs 1 to 4 are in AGENTS.md section 5.5 and the interop profile, "Forms"
(rules 10 to 12 for fields Lectrix makes and changes).

## Jobs

1. **Built 2026-12-03 (af04177). Filling in, without JavaScript:** text, checkbox, radio,
   dropdown and list fields; Tab order across pages; Clear form; highlighting; hybrid XFA
   removal; the dynamic XFA banner. ADR 0038.

2. **Built 2026-12-04. JavaScript:** formats, keystroke and validate checks, calculations
   across pages, button, checkbox, page and document-level scripts, alerts, links after
   asking, print; mail and submit refused; the setting; the date picker. ADR 0039. The plan
   as it was:
   - *Spike first:* whether the fork's `mupdf-sys` builds MuPDF with JavaScript (MuPDF's
     `FZ_ENABLE_JS`; a fork change needs the user's OK to push, memory
     `mupdf-fork-local-clone`), the size it adds to `lectrix.exe` and the installer, and
     what MuPDF's JavaScript does to appearances: a script that sets a field value (a
     calculation, a format) has MuPDF mark the field for its own appearance code, against
     ADR 0038. Lectrix must find the fields scripts changed (`pdf_field_event_*`, the
     document's event callback, or comparing values) and draw them itself, in the same
     journal step as the fill. Check whether mujs can stop a script that never ends (a
     step limit or interrupt hook), since a stuck script would stop its document's actor.
   - *Build:* `pdf_enable_js` on open when the setting allows; keystroke events while
     typing (a field's keystroke script may refuse a character: the editor asks Rust, or
     runs the `AFNumber_Keystroke`-style checks itself, to decide in the spike), format
     events on commit (the field shows the formatted value, `/V` keeps what was typed, as
     Acrobat), validation (a refused value shows the script's message and goes back),
     calculations in `/CO` order after each fill, reaching other pages
     (`DocumentChange` names every page whose fields changed). `app.alert` as Lectrix's
     dialog (the document's event callback); `app.launchURL` through `open_link` (http
     and https only); mail, print, submit, `app.execMenuItem`, file and network access
     refused and logged. A setting, **Settings > Forms and signatures > Run scripts in forms**
     (on by default), and a notice the first time a form's script is refused something.
   - *Date picker:* fields whose format is `AFDate_FormatEx` (or Acrobat's date format)
     get a calendar button beside the editor, writing the date in the field's format.
   - *Questions for the user:* whether document-level and page-open scripts run (Acrobat
     runs them; they can show alerts on opening); what a refused action says.
   - *Tests:* `testgen` fixtures with each `AF…` format, a validation, a sum across two
     pages, an endless loop; round trips; the interop suite checks calculated values
     read back in PDFium and pdf.js; e2e for typing into a number field and a sum.

3. **Built 2026-12-09. Prepare form:** making, changing and deleting fields of every kind,
   a mode of a document with a bar of field tools, boxes to pick, move and resize, align,
   space, size, copy and paste, Duplicate on other pages and Create multiple copies; the
   Fields pane at the right (by name or in Tab order, the tab order), with the properties
   docked under it (the user chose a docked panel over Acrobat's dialog); push buttons and
   empty signature fields drawn by Lectrix, closing job 2's caption gap. ADR 0040.

4. **Built 2026-12-10. Format, Validate and Calculate,** as sections of the docked
   properties, and the calculation order as a third view of the Fields pane; MuPDF's `AF…`
   functions corrected to behave as Acrobat's. ADR 0041. The plan as it was:
   number, percentage, date, time, special (zip code, phone, social security number) and
   custom formats; range and custom validation; sum, product, average, minimum, maximum of
   chosen fields, simplified field notation and custom scripts; the calculation order in
   the Fields panel (`/AcroForm /CO`). All written as Acrobat's `AF…` calls, so Acrobat's
   own dialog shows them. Reading a field's calls back for the dialog extends job 2's
   `script::text_format` (`call_args`), which reads `AFNumber_…` and `AFDate_…` now; the
   date picker and number key filter then follow formats made here with no more work.

5. **Built 2026-12-10. Finding fields automatically** (Acrobat's form field recognition):
   text, date and signature fields on labelled lines, boxes and blank table cells, combs,
   checkboxes on squares and box characters, radio groups on circles, named after their
   labels, made in one undo step. ADR 0042. The user decided (2026-12-10) that it runs by
   itself when Prepare form starts on a document without fields, as in Acrobat, and again
   from the bar's **Find fields**; that Lectrix measures it on sample forms it makes
   (`pdf-cli forms gen-flat`: all 26 fields, nothing more), and that the user adds real
   forms without fields, with Acrobat's results on them, later. The local corpus's
   documents without forms (about 8,000 pages) give no field on most files and a few on
   three (a title page's signature lines, a magazine picture, an atlas's maps). Scans wait
   for OCR. The plan as it was: fields proposed from a page's vector content and text
   (underscore runs and lines with a label before them, boxes, comb cells, small squares as
   checkboxes), named from the nearest label, shown for review, made in one undo step.
   Heuristic: measured on the corpus's flat forms against Acrobat's result on the same
   files.

6. **Built 2026-12-13. Form data and the flattened copy:** File > Export > Form data (FDF,
   XFDF), File > Import form data… (one undo step, read-only fields filled as in Acrobat,
   calculations run, checks not), File > Export > Flattened copy… (fields, and as an
   option annotations, drawn in as printed; the copy opens in a new tab). ADR 0044. The
   user decided (2026-12-13): `quick-xml` for XFDF (already in `lectrix.exe` through Tauri);
   FDF and XFDF, no tab-separated text; the copy as printed; read-only fields filled on
   import. MuPDF reads FDF but writes none, so Lectrix writes it; `pdf_bake_document` was
   not used, since it draws text fields with MuPDF's appearances, ignores the Print flag and
   drops layers, so `flatten.rs` ports its page step. The plan as it was: File > Export >
   Form data (FDF, XFDF) and File > Import form data…, as Acrobat's, imported values drawn
   by Lectrix in one undo step; a flattened copy, the fields (and, as an option, the
   annotations) drawn into the pages, written as a copy.

7. **Built 2026-12-13. Fill & Sign** for forms without fields: text, the date, ✓, ✗, ●, a
   line and an oval placed anywhere (on a found field's line or boxes when clicked there),
   moved, resized, retyped, recoloured and deleted; a signature and initials typed, drawn
   or from a picture, kept on this computer if asked. ADR 0045. Acrobat's own form was read
   from a file Acrobat DC made here: items drawn into the page content with its private
   `/ADBE_FillSign` data, not annotations. The user decided (2026-12-13): written as
   Acrobat writes them; drawn, typed and picture signatures; installed fonts only for typed
   ones (none bundled); the signature and initials kept locally, removable. The plan as it
   was: text, ✓, ✗, ● and the date placed anywhere, and a drawn or typed signature (not a
   digital one), in the form Acrobat writes, read from a file it makes here first.

## Tests and corpus

- Real forms for the local corpus, still to be added: IRS W-9 and 1040 (public domain), a
  Russian form, a form made in Acrobat DC here, a hybrid XFA form, a form with
  calculations, a flat form for field finding, a form with many fillable fields (the
  corpus's `12-forms-many-widgets.pdf` has only push buttons).
- Performance: a checkbox's change visible in under 100 ms (to measure); calculations on
  a form of a few hundred fields after each fill, and the snapshot of every field that each
  scripted change takes (job 2 built it; not yet measured on a large form).

## Risks

- **Appearances made by scripts** and **a script that never ends:** settled in job 2 (ADR
  0039: Lectrix draws what scripts change and clears MuPDF's marks; MuPDF's step limit
  stops a stuck script).
- **MuPDF's JavaScript** implements part of Acrobat's API; forms with heavy custom scripts
  may misbehave (the list is in `forms.md`).
- **Shaping:** Arabic, Hebrew and Indic values stay refused until a shaper is added
  (HarfBuzz is large; a decision for the user when it comes).
- **Field finding** is heuristic; Acrobat's recognition is the bar and may not be reached.
