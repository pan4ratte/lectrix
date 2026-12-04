# 0039: Scripts in forms run in MuPDF's JavaScript, with what they ask of the app answered by Lectrix

- Status: accepted (the user's decisions, 2026-12-03 and 2026-12-04)
- Date: 2026-12-04

## Context

Job 2 of the forms plan ([planned-forms.md](../status/planned-forms.md)). Forms carry
JavaScript: format scripts (a number shown as `1,234.50`, a date as `05/11/2026`),
keystroke and validate scripts that refuse a value, calculations (a total) and actions on
buttons, checkboxes and pages. Without them a form shows its raw values, takes anything and
calculates nothing. The user decided (2026-12-03) to turn MuPDF's JavaScript on, on by
default, with a setting to turn it off, as Acrobat has.

A spike (2026-12-04) built MuPDF with JavaScript through the fork's `mupdf-sys` and ran
the scripts of a test form:

- **Size:** `lectrix.exe` grows by about 120 KB (mujs and MuPDF's form JavaScript), the
  installer by less.
- **License:** mujs is ISC, compatible with the AGPL; it is part of MuPDF's source, which
  `THIRD_PARTY_NOTICES.md` already lists.
- **A script that never ends** is stopped by MuPDF's own limit (`js_setlimit`, a step and
  memory limit), with "script ran too long" in the log; the document's actor goes on.
- **Undo:** MuPDF's script events nest their journal operations inside the one Lectrix
  begins, so a fill and everything its scripts change are one undo step.
- **Appearances:** a script that sets a value has MuPDF mark the field dirty, for MuPDF's
  own appearance code to draw it again the next time its page is loaded or the file saved,
  over what Lectrix drew (ADR 0038); and a calculation flag that has MuPDF calculate again
  then on its own.
- **Two MuPDF bugs** stood in the way: scripts' `getField` crashed on a NULL, and
  `textColor` set to the colour a field already has rewrote its `/DA`. Both are fixed in
  the fork (`PDF_JS`, `PDF_FORM` in `folio_patches.rs`), with a patch in `docs/upstream/`.

## Decision

1. **MuPDF runs the scripts** (`mupdf-sys` feature `js`). Lectrix calls the field events
   itself (`ffi/scripts.c`): the keystroke script on commit and the validate script judge a
   value before it is written (`Error::ScriptRefused` when either refuses it; an empty
   value skips the keystroke script, as Acrobat lets a field be cleared), a checkbox's or
   radio button's click runs its mouse-up action after the change, a push button's when
   clicked, then the form's calculations in `/CO` order. Page open and close actions run as
   the page shown changes; the document-level scripts as scripts come on.
2. **Lectrix still draws every appearance** (ADR 0038). After scripts run, Rust compares
   the form's fields with a snapshot taken before, draws each text or choice field that
   changed with what its format script makes of the value (`/V` keeps the value as typed,
   as Acrobat), and turns checkboxes and radio buttons on or off by their new value. Then it
   clears MuPDF's dirty marks and calculation flag, so MuPDF draws nothing of its own.
3. **One undo step:** everything a fill, a button or a page action changes, scripts
   included, is one journal step ("Fill in field", "Press button", "Form script"). What
   the scripts change in a document that may not be changed (open for reading only, signed,
   or without permission to fill in) is undone at once.
4. **What scripts ask of the app** goes to a host (`ScriptHost`): `app.alert` shows
   Lectrix's dialog, headed "Message from the form" with the document's name, its buttons
   and its checkbox, while the script waits; `app.launchURL` asks the user each time before
   opening an http or https address; `print` and the Print menu item open the Print dialog.
   Mail, submitting a form, other menu items, file and network access are refused (MuPDF
   implements neither files nor network for scripts), logged, and the user told once a
   document. What scripts write to the console goes to the log.
5. **While typing,** a number field takes only what Acrobat's `AFNumber_Keystroke` would
   (digits, a sign, one decimal point or comma), checked in the frontend from the field's
   script, read by Rust (`FormField.keys`); other keystroke scripts judge the value as it is
   committed. A field formatted by `AFDate_FormatEx` with a day, a month and a year and no
   time gets a calendar, which writes the date in the field's format.
6. **Settings > Viewing > Forms > Run scripts in forms**, on by default, turns the scripts
   of every open document on or off at once.

## Alternatives considered

- **Running only Acrobat's `AF…` functions in Rust,** without a JavaScript engine: covers
  formats, ranges and sums, but not the forms whose scripts are custom (most calculations
  in real forms), and duplicates what MuPDF already has.
- **Letting MuPDF draw what scripts change:** against ADR 0038; its drawing loses the
  form's font and fails for many languages.
- **Asking Rust on every keystroke:** a round trip per character for a check the frontend
  can make from the script's arguments; scripts other than the `AF…` ones run on commit,
  which only a custom per-keystroke script (rare) notices.
- **Running scripts only on request** (a banner, as some readers have): the user chose to
  run them as Acrobat does, with the setting to turn them off.

## Consequences

- `pdf-core` gains `forms/script.rs` and `ffi/scripts.{c,rs}`; operation `PressButton`;
  `Session::set_scripts` and `page_shown`; `DocumentInfo.page_scripts`; `PageLink.button`.
- A push button with a script does something only with scripts on; with them off, a click
  says so. A Reset Form action works either way, through Lectrix's own Clear form.
- Known gaps (`docs/status/forms.md`): a push button's caption a script changes is not
  drawn; focus, blur, enter and exit actions, widgets' page actions and the document's
  will-save, will-print and will-close actions do not run; MuPDF implements part of
  Acrobat's JavaScript API, so a script using the rest stops with an error in the log.
