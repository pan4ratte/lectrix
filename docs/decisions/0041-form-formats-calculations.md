# 0041: Formats, checks and calculations are written as Acrobat's AF calls, and run with Lectrix's corrections of MuPDF's

- Status: accepted
- Date: 2026-12-10

## Context

Job 4 of the forms plan ([planned-forms.md](../status/planned-forms.md)): Prepare form
(ADR 0040) gives text fields and dropdowns formats (number, percentage, date, time,
special, custom), checks (a range, a custom script) and calculations (sum, product,
average, minimum and maximum of chosen fields, simplified field notation, a custom
script), and the Fields pane the calculation order. Acrobat keeps none of these as data:
each is a script in the field's `/AA` (`/F` format, `/K` keystroke, `/V` validate, `/C`
calculate), and Acrobat's Properties dialog shows a field's format only when the script is
one of its own calls with arguments it knows. A form made in Lectrix must open in Acrobat
with its Format, Validate and Calculate tabs filled in, and work in every reader that runs
scripts; one made in Acrobat must show its settings in Lectrix.

Scripts run in MuPDF (ADR 0039), whose `AF…` functions (`source/pdf/js/util.js`) differ
from Acrobat's in ways a form made in Lectrix would show at once: no `1'234.56` separator
style, a negative number always drawn black, a decimal comma not taken by the number check,
a sum of `1,5` that is not a number, no `O` in masks. And Lectrix threw away what a
keystroke script made of a committed value, so a mask could check a value but not put its
dashes in.

## Decision

1. **Written as Acrobat writes them** (`forms/format.rs`), the templates read from the
   installed Acrobat DC (its `AForm.js` in `JSByteCodeWin.bin`, the dialog's lists in
   `Acroform.RUS`): `AFNumber_Format(2, 0, 0, 0, "€", false);` and its
   `AFNumber_Keystroke`, `AFPercent_…`, `AFDate_FormatEx("dd.mm.yyyy")` with
   `AFDate_KeystrokeEx`, `AFTime_FormatEx` with `AFTime_Keystroke` (the index of Acrobat's
   list), `AFSpecial_Format(n)` with `AFSpecial_Keystroke(n)`, a mask as
   `AFSpecial_KeystrokeEx("999-AAA")` alone, `AFRange_Validate(true, 0, true, 100);`,
   `AFSimple_Calculate("SUM", new Array ("a", "b"));` and simplified field notation as
   Acrobat's `/** BVCALC … EVCALC **/` comment, which its dialog reads back, before the
   script it translates to (`AFMakeNumber(getField("a").value)`…). Currency symbols are
   written as `\uXXXX` escapes, as Acrobat does. The calls are set on the field, not on its
   widgets (a widget's own copy of the same key is removed). Reading is strict: a field
   whose script is anything but one of these calls, or whose keystroke script doesn't match
   its format's, shows as a custom script, kept as written.
2. **`/AcroForm /CO`** holds every field with a calculation, in order: a field given one is
   added at the end, a field losing its calculation (or deleted) is taken out, and the
   Fields pane's third view reorders it ("Change calculation order"). Lectrix doesn't
   reorder by dependencies, as Acrobat doesn't.
3. **Checked before writing:** a calculation of fields that don't exist, or of itself, a
   range whose least is above its most, and a formula that doesn't parse are refused with
   a sentence saying what to change (`Error::Calculation`). A sum of no field yet is
   allowed, as Acrobat allows it, so fields can be ticked one by one. Copied and pasted
   fields keep their calculations unchecked, since the fields they name may come later.
4. **Renaming a field renames it in calculations** (the lists and the formulas of
   simplified field notation), where Acrobat leaves them naming a field that no longer
   exists. Custom scripts are not rewritten.
5. **Lectrix's corrections to MuPDF's functions** (`forms/aform.js`), run once when a
   document's scripts are turned on, before its own: `AFNumber_Format` and
   `AFPercent_Format` as Acrobat's (all five separator styles, red only for the styles
   that ask for it, the percent sign's place), `AFNumber_Keystroke` taking a decimal comma
   on commit for the comma styles, `AFSimple_Calculate` reading values as Acrobat does
   (`AFMakeNumber`, fields that are missing skipped, rounded to six places), and
   `AFSpecial_KeystrokeEx` with Acrobat's `9`, `A`, `O` and `X`. A function the document
   defines itself (in its document-level scripts) is left as the document has it.
6. **A keystroke script's committed value is kept:** what `event.value` becomes when a
   value is committed (a mask's dashes, a decimal comma made a point) is what is filled in,
   then validated.
7. **The properties show an example** of the format (12.50%, 11/05/2026, `($1,234.56)` in
   red), drawn by the frontend with the same rules as the prelude, so the user sees what a
   format does before filling a field in.

## Alternatives considered

- **Lectrix's own format data** (a private key, or a structure in `/AA` Acrobat doesn't
  know): against section 5.1's rule against private keys, and every other reader would
  show the fields unformatted.
- **MuPDF's `AF…` functions as they are:** forms made in Lectrix would show differently in
  Lectrix and in Acrobat (black negatives, no `1'234.56`), and a calculation over values
  with a decimal comma would fail. Patching `util.js` in the fork would do the same as the
  prelude but needs a fork release for each correction, and the prelude can be tested here.
- **Acrobat's Properties dialog with its tabs:** the user chose a docked panel for job 3
  (ADR 0040); the sections follow its order (Format, Validate, Calculate) in that panel.
- **Calculation order kept by Lectrix from dependencies:** handy, but Acrobat writes the
  order the user gives, and a form made elsewhere may rely on its own order.
