# Planned forms

Part of the status: [docs/status.md](../status.md) is the index a session reads, with one line for each item; this file has the plan in full. Keep both current.

Planned 2026-12-03. Filling in forms and creating and editing their fields, to Acrobat's
bar where an open-source approach can reach it, in seven jobs. **Jobs 1 (filling in,
2026-12-03, af04177) and 2 (JavaScript, 2026-12-04) are built; job 3 (Prepare form) is
next.** What is built is described by AGENTS.md section 5.5 (the form rules),
[docs/spec/forms.md](../spec/forms.md) (section 6.15), ADR 0038 (who draws appearances),
ADR 0039 (scripts) and [docs/interop-profile.md](../interop-profile.md), "Forms"; its gaps
are in [forms.md](forms.md).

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

## Form rules for the jobs to come

Job 1's rules are in AGENTS.md section 5.5. Jobs 3 and 4 add these, to go into section 5.5
and the interop profile when built:

- Fields Lectrix makes are written as Acrobat writes them: field and widget merged when
  there is one widget, `/Kids` otherwise and for radio groups; `/AcroForm /Fields`,
  `/DA (/Helv 0 Tf 0 g)` and `/DR` with `/Helv` and `/ZaDb` created when missing (an
  existing `/DR` kept); each widget with `/Rect`, `/P`, `/F 4`, `/MK` (`/BC`, `/BG`, `/CA`
  for the check style, `/R`), `/BS`, `/DA`, `/Q`, `/FT`, `/Ff`, `/T`, `/TU`, `/V`, `/DV`,
  `/Opt`, `/MaxLen` as they apply, and `/AP` from Lectrix's appearance writer (`/N`, and
  `/D` for buttons, with on and `/Off` states). Names are unique among siblings; dots make
  the hierarchy.
- Format, keystroke, validate and calculate scripts are written as the `AF…` calls
  Acrobat writes (`AFNumber_Format`, `AFDate_FormatEx`, `AFRange_Validate`,
  `AFSimple_Calculate`…), and `/AcroForm /CO` holds the calculation order.
- Editing another app's field changes only what was edited, plus its appearances (section
  5.1, rule 10). Creating and editing fields needs permission bit 6 (annotate); filling
  needs bit 6 or 9.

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
     refused and logged. A setting, **Settings > Viewing > Forms > Run scripts in forms**
     (on by default), and a notice the first time a form's script is refused something.
   - *Date picker:* fields whose format is `AFDate_FormatEx` (or Acrobat's date format)
     get a calendar button beside the editor, writing the date in the field's format.
   - *Questions for the user:* whether document-level and page-open scripts run (Acrobat
     runs them; they can show alerts on opening); what a refused action says.
   - *Tests:* `testgen` fixtures with each `AF…` format, a validation, a sum across two
     pages, an endless loop; round trips; the interop suite checks calculated values
     read back in PDFium and pdf.js; e2e for typing into a number field and a sum.

3. **Prepare form** (next): making, changing and deleting fields of every type. ADR 0040.
   - *Open questions for the user before building* (proposed, Acrobat's model): a mode of a
     document, as Organize pages is (section 6.7), from the Document menu and the start
     screen's tools; fields show as boxes with their names and can't be filled meanwhile.
   - *Making fields:* a bar of types (text, checkbox, radio button, list box, dropdown,
     button, signature, date: a text field with a date format); a drag places one, a click
     places one of the default size; names from the type (`Text1`, `Check Box2`), edited at
     once in place.
   - *Changing them:* select one or several (click, Ctrl+click, a marquee), move and
     resize with the annotation handles (`geometry.ts`), arrow keys (1 pt, Shift 10 pt),
     align, centre, distribute, match size, delete, copy and paste (new names), Duplicate
     on pages… (one field, a widget on each page), Create multiple copies (a grid). Each
     change is one undo step.
   - *Fields panel:* the fields by name in their hierarchy, to rename, select and order;
     the Tab order (rows, columns, structure, by hand: `/Tabs` or `/Annots` reordered).
   - *Properties dialog,* Acrobat's tabs: General (name, tooltip, visible, hidden, visible
     but not printed, read-only, required, orientation), Appearance (border colour, width
     and style, fill, font and size, text colour), Options (per type: alignment, default
     value, multiline, scroll, password, character limit, comb, spell check; check style
     and export value; items with export values, sort, editable, multiple selection, commit
     at once; button caption and layout), Actions (go to a page, open a web link, reset
     the form, show or hide a field, run JavaScript, submit kept as is).
   - *pdf-core:* `forms/create.rs` (new fields as the rules above), `forms/edit.rs` (one
     operation per property, touching only its keys); appearances from `appearance.rs`,
     which then also draws push buttons (caption, `/MK /CA`, layout) and signature fields'
     empty look. Once push buttons are drawn, `script::redraw_changed` draws a button whose
     caption a script changed (`buttonSetCaption`), closing that gap of job 2.
   - *With scripts (job 2):* a field changed in Prepare form is a change like a fill, so the
     calculations run after it; a document in Prepare form runs no field scripts (fields
     can't be filled meanwhile), and its page actions wait until it leaves the mode.
   - *Tests:* every type made through `pdf-cli forms add`, `qpdf --check`, the interop
     suite fills fields Lectrix made; the manual checklist opens them in Acrobat's Prepare
     Form with their properties.

4. **Format, Validate and Calculate tabs** and the calculation order (needs job 2):
   number, percentage, date, time, special (zip code, phone, social security number) and
   custom formats; range and custom validation; sum, product, average, minimum, maximum of
   chosen fields, simplified field notation and custom scripts; the calculation order in
   the Fields panel (`/AcroForm /CO`). All written as Acrobat's `AF…` calls, so Acrobat's
   own dialog shows them. Reading a field's calls back for the dialog extends job 2's
   `script::text_format` (`call_args`), which reads `AFNumber_…` and `AFDate_…` now; the
   date picker and number key filter then follow formats made here with no more work.

5. **Finding fields automatically** (Acrobat's form field recognition): fields proposed
   from a page's vector content and text (underscore runs and lines with a label before
   them, boxes, comb cells, small squares as checkboxes), named from the nearest label,
   shown for review, made in one undo step. Scans wait for OCR. Heuristic: measured on the
   corpus's flat forms against Acrobat's result on the same files.

6. **Form data and the flattened copy.**
   - File > Export > Form data (FDF, XFDF) and File > Import form data…, as Acrobat's.
     Whether MuPDF reads or writes FDF is to be checked in its headers; XFDF needs an XML
     parser (`quick-xml`, MIT, the candidate: a dependency to name to the user). Imported
     values go through `set_field_value`, so appearances are Lectrix's; one undo step.
   - A flattened copy: the fields (and, as an option, the annotations) drawn into the
     pages, written as a copy. MuPDF's `pdf_bake_document` is checked against Lectrix's
     appearances (it must not redraw them) before it is used.

7. **Fill & Sign** for forms without fields: text, ✓, ✗, ● and the date placed anywhere,
   and a drawn or typed signature (not a digital one). How Acrobat writes them (FreeText
   and stamps, or something else) is read from a file it makes here (Acrobat DC is
   installed) before Lectrix's form is chosen and shown to the user.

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
