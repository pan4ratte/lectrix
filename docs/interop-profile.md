# Annotation interoperability profile

This is AGENTS.md section 5 in full, which AGENTS.md keeps in short; keep the two in step. Every annotation Lectrix
writes must display, print and be editable in Acrobat Reader, PDFium-based viewers (Edge,
Chrome), pdf.js (Firefox) and Foxit. Write conservatively, read leniently, and never weaken
these rules to make a test pass: report the conflict instead.

## Write profile

| # | Rule | Where it is enforced | Test |
| --- | --- | --- | --- |
| 1 | Standard subtypes only (Highlight, Underline, StrikeOut, Squiggly, Text, Ink, FreeText); no custom subtypes or private keys. The Shapes tool's lines, arrows, rectangles and ellipses are Ink | `annot::Kind` (closed enum), `annot::create`; the shapes' strokes: `pen.ts` | type system; `annotations::every_type_has_every_profile_key_on_every_page_geometry`, `annotations::the_pens_shapes_are_drawings_that_keep_their_corners` |
| 2 | Normal appearance `/AP /N` on every annotation, regenerated after every edit, by MuPDF synthesis; the corrections Lectrix applies are in ADR 0006 | `annot::write::synthesize` (every create, edit and repair ends there; it fails if MuPDF draws nothing) | round trip, interop harness `phase5` |
| 3 | QuadPoints in Acrobat order (UL, UR, LL, LR) in PDF user space, written by one function. Selected text becomes quads in Rust, from MuPDF's character quads, so they follow the text's direction: one quad for each run of selected characters that lie side by side on the page, from the start edge of the first one there to the end edge of the last, its corners named as the glyphs stand. Right-to-left text, whose characters MuPDF lists running leftwards, so gets a quad in Acrobat order that covers all of it; a range that crosses between the two directions gets several (ADR 0017) | `annot::quads::quad_points_array`; `text::range_quads` | `quads` unit tests, `text::tests::a_range_runs_from_its_first_edge_on_the_page_to_its_last`, `annotations::selected_text_becomes_quads_in_the_text_direction`, `annotations::right_to_left_text_is_marked_whole_and_needs_no_repair` |
| 4 | `/Rect` = union of content + stroke width + 1 pt margin, grown together with the appearance `/BBox` when MuPDF's bounds are tighter. Text boxes keep the margin in `/RD [1 1 1 1]` | `annot::write::finalize_rect`, `synthesize` | round trip (every type, every page geometry) |
| 5 | Highlights blend with Multiply; opacity in `/CA` on the annotation (also at 1) and in the appearance | MuPDF `pdf_write_highlight_appearance`; `annot::write::set_opacity` | round trip checks the ExtGState of every markup type |
| 6 | `/NM` (UUID), `/T` (the author from Settings, by default the system user name), `/CreationDate`, `/M` (with time zone), `/F 4`, `/C`, `/P`; notes and markup with a note get a `/Popup` with `/Parent` (the popup also gets `/P` and `/F 28`, as Acrobat writes). **Text boxes:** `/C` is the background fill for FreeText (PDF 32000-1 12.5.6.6), so Lectrix writes `/C []` (no background) and the text colour in `/DA` (decided by the user on 2026-10-04: `/C` as the type defines it) | `annot::write::write_metadata`, `set_color`, `ensure_popup` | round trip |
| 7 | FreeText: Helvetica via `/DA` (`/Helv`), one size and colour, plain `/Contents`, no `/RC`, no `/CL`; the box grows to fit its text, measured with MuPDF's Helvetica widths and line breaks | `annot::create`, `annot::text_box` | round trip; `text_box` unit tests |
| 8 | All screen/PDF coordinate conversions through `geometry.rs` (Rotate, offset CropBox, UserUnit) | `geometry::PageGeometry` (annotation keys are written in user space, never through MuPDF's page transform) | unit tests + `roundtrip::geometry_matches_mupdf_page_transform`; every annotation test runs on 7 page geometries |
| 9 | Ink simplified with Ramer–Douglas–Peucker, 0.5 pt (in view space, so in points whatever the UserUnit) | `annot::ink::simplify` | `ink` unit tests; round trip checks every input point is within 0.5 pt |
| 10 | Never rewrite, reorder or drop annotations the user did not touch; edits change only edited keys plus `/M` and the appearance (and the geometry keys synthesis draws from: `/Rect`, `/RD`, `/BS`). Editing a note's text removes `/RC` (rich text), which readers would otherwise show instead. Turning text markup into another text-markup type (Highlight, Underline, StrikeOut, Squiggly) rewrites `/Subtype` and replaces the whole `/AP`, so no rollover or down appearance of the old type remains; quads, colour, opacity, note, author and names stay. An edit of text markup whose QuadPoints are not in Acrobat order (crossed or mirrored) puts them in it, the same corners, before the appearance is drawn from them (ADR 0017). An appearance stream from the file may be shared by several annotations (Acrobat, MuPDF's garbage collection and Compress write them so): it is never changed in place. MuPDF's synthesis writes a new one, and growing an appearance's `/BBox` with its `/Rect` (rule 4, repair) copies it first | `annot::edit`; `annot::write::grow_with_appearance`; incremental saves | `annotations::editing_another_apps_annotation_changes_only_the_edited_keys` (unknown keys kept; other annotations keep their bytes), `annotations::repair_changes_no_appearance_another_annotation_shares`, `annotations::text_markup_changes_type_and_keeps_everything_else` (every type into every other, on every page geometry), interop harness `phase5` (`edited.pdf`) |

Dates are written in UTC as `D:YYYYMMDDHHmmSS+00'00'`.

## Replies (ADR 0012)

A reply is a `/Text` note answering another annotation through `/IRT`; readers show it in
that annotation's thread, not on the page. Rules 2, 4 and 6 have these exceptions for
replies, and only for them:

| Rule | For a reply | Where | Tested by |
| --- | --- | --- | --- |
| 2 | An empty normal appearance (an empty form, `/BBox [0 0 0 0]`): nothing draws it, and pdf.js draws no icon of its own. Edits never redraw it; repair gives another app's reply without an appearance an empty one | `annot::reply::put_empty_appearance`, `add_reply`, `edit_reply`; `annot::repair` | `annotations::replies_are_threaded_notes_that_nothing_draws` (MuPDF draws the page pixel for pixel as without the reply, after adding, editing and repairing it); interop harness `phase5` (`replies.pdf`: MuPDF, PDFium and pdf.js change 0 pixels) |
| 4 | `/Rect` of no area at the parent's top-left corner (user space): pdf.js's annotation layer skips it, so no element of the reply covers the parent and takes its hover | `annot::reply::add_reply` | same tests; the harness checks pdf.js reads a `/Rect` of no area |
| 6 | No `/Popup`. `/IRT` (the parent), `/Name /Comment`, `/Open false`, the parent's `/C` (yellow without one), and the usual `/NM`, `/T`, `/CreationDate`, `/M`, `/F 4`, `/P` | `annot::reply::add_reply` | same tests; pdf.js links each reply to its parent |

Only a reply's text and author can change (plus `/M`); emptying it deletes it in the app.

## Reading other apps' annotations

- Every standard type MuPDF supports is displayed (MuPDF renders them; Lectrix draws its own
  overlay only for the selection).
- The annotation list reads `/Annots` from the page dictionaries without loading pages
  (1,316 notes in 29 ms). Popups, links and form widgets are not listed.
- Missing appearance or unreadable quads: MuPDF draws them from their properties for
  display only (a local appearance, never saved); the list shows a "needs repair" badge.
- QuadPoints out of Acrobat order get the badge only when their corners are crossed.
  Mirrored ones are read as they are (hit-testing, the list's order and the marked text
  use each quad's corners whatever their order) and reported as nothing (ADR 0017).
- Replies (`/IRT`) appear in their parent's thread in the list, where they can be edited and
  deleted, and new ones written (see "Replies"). The viewer does not hit-test them. Deleting
  an annotation deletes its replies (after asking) and its popup.

## Repair

Scan, summarize problems, and on confirmation fix them in one undoable operation
(`annot::repair`):

- missing appearances (for the types MuPDF can draw), generated by MuPDF synthesis
  written into the document (`ffi::request_appearance`; without it MuPDF only draws a
  display-only appearance);
- crossed QuadPoints into Acrobat order (`annot::quads::crossed`, quad by quad): the
  spec's counter-clockwise order, a clockwise one, a scramble, which readers that draw
  from the corners fill as a bow-tie. Other apps' orders are tried first, then the corners
  as they appear on screen, and text that would come out on its head on the page as shown
  is taken to be upright. Mirrored QuadPoints (the bottom edge first, as apps built on
  Apple's PDFKit write, or each edge from right to left) are the same shape read either
  way: while the annotation has an appearance they are not reported and stay as their app
  wrote them, and they are put in order only where repair has to draw the annotation (no
  appearance, or a new one for a bigger `/Rect`). ADR 0017;
- `/Rect` grown where the content lies more than the 1 pt margin outside it (Acrobat's own
  highlights miss skewed quads by a fraction of a point, harmlessly); the appearance
  `/BBox` grows with it, or a new appearance is drawn when its `/Matrix` makes that
  impossible;
- missing `/NM`, `/F 4` (only when `/F` is absent), `/M`, `/P`.

Unreadable QuadPoints are reported and left alone; a quad whose corners lie in one line has
no order and is neither reported nor rewritten. Content, colour, author and position never
change; every change is written to the app log with the object number. What a scan
reports as fixable is what repair fixes, so a second repair finds nothing to do
(`annotations::mirrored_corners_stay_as_written_while_the_annotation_keeps_its_appearance`).

## Forms

AGENTS.md section 5.5 in full (ADR 0038, scripts ADR 0039, Prepare form ADR 0040,
formats and calculations ADR 0041, finding fields ADR 0042, form data and the flattened copy ADR 0044; the feature is section 6.15, the jobs still to come are in `docs/status/planned-forms.md`):

1. **Filling changes only the value:** a text field's `/V` (a PDF text string; line breaks
   written as `\r`, as Acrobat writes them, in multiline fields, spaces in others), a
   choice field's `/V` (a string, or an array for several items) and `/I` (the chosen
   items' places, for a list allowing several), a button field's `/V` (a name) and each
   widget's `/AS`, and the
   appearances (`/AP /N`) of every widget of the field, on every page. Everything else,
   unknown keys included, stays (section 5.1, rule 10). The same value again writes nothing.
2. **Lectrix draws text and choice field appearances:** in the form's own font (`/DA` in
   `/DR`) when it encodes every character and is not a subset; else in the standard font of
   the field's look (Helvetica, Times, Courier) when Windows-1252 has the characters; else
   in installed TrueType fonts, embedded as subsets (CIDFontType2, Identity-H, with
   ToUnicode). Acrobat's layout: border and background from `/MK` and `/BS`, the text
   inset twice the border width (four times for bevelled and inset borders) and clipped,
   in `/Tx BMC … EMC`; one line centred vertically, wrapped lines from the top, comb cells,
   list rows from `/TI` with the chosen ones highlighted, automatic sizes as Acrobat's;
   `/MK /R` turns the form through its `/Matrix`. Text that needs shaping (Arabic, Hebrew,
   Indic and South-East Asian scripts) is refused, as is a character no installed font has.
3. **Buttons keep their appearances:** a change sets each widget's `/AS` to its on-state
   where its `/AP /N` has it, else `/Off`, and the field's `/V` to the on-state as a name;
   radio buttons with the same on-state turn on together. A checkbox or radio button without
   appearances gets them when first switched: on-state `/Yes` for a checkbox, the button's
   place (`/0`, `/1`…) for a radio button; the mark is ZapfDingbats' from `/MK /CA` (a
   check, `4`, by default), or a dot in a round radio button.
4. **`/NeedAppearances`** is left as found, and never set: every field Lectrix fills has
   its appearances.
5. **What can't be filled:** read-only fields, file-select fields, signature fields and push
   buttons; hidden fields don't show. Required fields are marked (outlined). Import form
   data (rule 14) fills read-only fields too, as Acrobat's import does.
6. **Clear form** (`forms::reset_form`, not MuPDF's `pdf_reset_form`, which redraws every
   checkbox): `/V` back to `/DV`, or removed; button states as in rule 3; a stale `/I`
   removed; appearances drawn anew only for fields that changed. Read-only fields keep their
   values.
7. **Permissions:** filling needs permission bit 6 (annotate) or 9 (fill in forms). Signed
   files: the warning before the first edit, incremental saves. PDF/A: filling is a change
   like any other while the file is open for reading only.
8. **XFA:** a hybrid form's first change (a fill or Clear form) takes `/AcroForm /XFA` out in
   the same undo step, since Acrobat would show the XFA data and not what was filled in. A
   dynamic XFA form (`/NeedsRendering`, or XFA without fields) is shown as its pages are,
   with a banner.
9. **Scripts** (MuPDF's JavaScript, ADR 0039) change only what a script sets: values,
   `/F`, `/MK`, `/DA` colours. Lectrix draws every text and choice field they change, with
   what the field's format script shows (`/V` keeps the value as typed, as Acrobat), and
   turns buttons on and off as in rule 3; MuPDF's own appearance code never draws a field
   (its dirty marks and calculation flag are cleared after each script). A fill and what
   its scripts change are one journal step. Calculated values are written to `/V` and drawn,
   so readers without scripts (or with them off) show them as calculated. Nothing is sent:
   submit and mail are refused, a web address opens only after the user agrees.
10. **Fields Lectrix makes** (Prepare form) are written as Acrobat writes them: field and
    widget merged when there is one widget, `/Kids` otherwise and for every radio group;
    `/AcroForm /Fields`, `/DA (/Helv 0 Tf 0 g)` and `/DR` with `/Helv` and `/ZaDb` created
    when missing (an existing `/DR` kept, a standard font added to it only when a field is
    given one it lacks); each widget with `/Rect`, `/P`, `/F 4`, `/MK` (`/BC`, `/BG`, `/CA`
    for the check style or a button's caption, `/R` as the page's `/Rotate`), `/BS`, `/DA`,
    `/Q`, `/FT`, `/Ff`, `/T`, `/TU`, `/V`, `/DV`, `/Opt`, `/MaxLen` as they apply, and `/AP`
    from Lectrix's appearance writer (`/N`, and `/D` for buttons, with on and `/Off` states;
    a push button's caption centred; a signature field's border and fill). Radio groups:
    `/Ff` radio and NoToggleToOff, states `Choice1`, `Choice2`…. A date field is a text field
    with Acrobat's `AFDate_FormatEx` and `AFDate_KeystrokeEx` in `/AA /F` and `/K`. Names are
    unique among siblings; dots make the hierarchy (intermediate fields created, emptied ones
    removed, with `/Fields`, `/Kids` and `/CO` kept in step).
11. **Changing a field** (Prepare form) touches only the keys of what changed, plus the
    appearances: a move only `/Rect`, keeping the appearance; a resize or a change of how it
    looks draws it anew (another app's checkbox or radio button keeps its own drawing
    otherwise). An export value renames the on-state in `/AP`, `/AS`, `/V` and `/DV`.
    Actions are written as `/A` (GoTo `[page /XYZ x top null]`, URI, ResetForm, Hide,
    JavaScript); another action is kept unless replaced. The tab order is the page's
    `/Tabs` (`/R`, `/C`, `/S`), or taken out with the page's `/Annots` reordered for an
    order by hand. Deleting removes the widget from `/Annots` and the field tree. Making
    and changing fields needs permission bit 6 (annotate); each change is one journal step
    and runs the form's calculations, as a fill does.
12. **Formats, checks and calculations** (Prepare form) are written as the `AF…` calls
    Acrobat writes, with its arguments and spacing, in the field's `/AA` (not a widget's):
    `/F` and `/K` `AFNumber_Format`/`AFNumber_Keystroke` (currency symbols as `\uXXXX`
    escapes), `AFPercent_…`, `AFDate_FormatEx`/`AFDate_KeystrokeEx`,
    `AFTime_FormatEx`/`AFTime_Keystroke`, `AFSpecial_Format`/`AFSpecial_Keystroke`, a mask
    as `/K AFSpecial_KeystrokeEx` alone; `/V` `AFRange_Validate`; `/C`
    `AFSimple_Calculate("SUM", new Array ("a", "b"))`, or simplified field notation as
    Acrobat's `/** BVCALC … EVCALC **/` comment before the script it stands for. Custom
    scripts are written as typed. `/AcroForm /CO` holds every field with a calculation, in
    the user's order: a field given one is added at the end, one losing it or deleted is
    taken out. A rename renames the field in the calculations that name it. A field whose
    scripts are other than these calls keeps them as they are until the user picks another
    format. When scripts run, Lectrix's corrections of MuPDF's `AF…` functions make them
    behave as Acrobat's (all separator styles, red negatives, decimal commas, masks), unless
    the document defines the function itself.
13. **Fields found** (Find fields) are made by the same code as fields made by hand (rule
    10), as one journal step, then given what was found as rule 11 changes it: `/TU` the
    label, `/MaxLen` with the comb flag, the multiline flag, a radio button's state named
    after its label. Nothing on the page is changed, and fields already there are left as
    they are.
14. **Form data** (ADR 0044): exported as Acrobat writes it. FDF: `%FDF-1.2`, a binary
    comment, the catalog's `/FDF` with `/F` (the document's file name) and `/Fields`, nested
    by the dotted parts of the names (`/T` a partial name, `/Kids`, `/V` a PDF text string,
    a name for a checkbox or radio button, an array for several list items). XFDF: Adobe's
    namespace `http://ns.adobe.com/xfdf/`, `xml:space="preserve"`, `<f href>`, nested
    `<field name>` with one `<value>` per item. Every field with widgets is written but
    push buttons and signatures, in the form's order, empty ones as empty values. Imported
    values are written as a fill writes them (rules 1 to 3), read-only fields included, as
    one journal step, followed by the form's calculations (rule 9) and the XFA removal of
    rule 8; a button's value is its state name or its `/Opt` export value. A value that
    can't be written leaves its field as it was.
15. **The flattened copy** (ADR 0044): on each page, every widget (and, if asked, every
    annotation but links; pop-ups of those are dropped) is taken out of `/Annots`, and if
    its `/F` has Print and not Hidden its normal appearance (`/AP /N`, the `/AS` state) is
    drawn into the page as a form XObject (`/Resources /XObject`, placed by `/Rect`, the
    BBox and `/Matrix`), after the page's content made `q`/`Q`-balanced, inside
    `/OC … BDC … EMC` when the annotation has `/OC`. New `/Annots` and `/Contents` arrays are
    written, never shared ones changed. Missing appearances are Lectrix's (rule 2, rule 3,
    a signature field's frame, Repair annotations' for annotations), never MuPDF's. The
    catalog loses `/AcroForm`, `/Perms` and `/NeedsRendering`, and a PDF/A claim. The copy
    keeps the document's encryption and is written in full, unused objects dropped.
16. **Fill & Sign items** (ADR 0045) are not annotations: each is a form XObject drawn into
    the page's content, written as Acrobat's Fill & Sign writes it, so every reader shows
    and prints it and Acrobat can change it as its own. The page's content gets a last
    stream `/ADBE_FillSign BMC q 1 w /FmN Do Q EMC`, after the page's own `q` balance is
    closed, in a new `/Contents` array, with the page's own `/Resources` (a copy of
    inherited or shared ones); `/FmN` is a container (`/ADBE_FillSign /Subtype /page`)
    holding `/fields`, in Acrobat's optional content group "Adobe Fill & Sign" (an OCMD
    over it, the group on and out of `/Order`), which draws the items with `q 0 Tc 0 Tw
    0 Ts 100 Tz 0 Tr /FmN Do Q`; placing a signature or initials moves every item into
    its page's `/excludedFields`, as Acrobat does, and items placed after it go there
    until the document is saved (ADR 0045). Each item has Acrobat's `/ADBE_FillSign << /Type /FillSignData /Subtype …
    >>` (`/text`, `/check`, `/x`, `/dot`, `/line`, `/roundrect`, `/signature`, initials
    too) with `/FieldColor`, and for text `/AutoWidth`, `/Size`, `/Text` (Java's
    `String.hashCode` of the text, lines joined by `\n`), `/CharSpacing` in boxes and
    `/DetectedField` on a found field; these are the only private keys Lectrix writes, and
    they are Acrobat's. Text in Helvetica or Courier (WinAnsi) where they have it, else an
    installed font embedded as a subset (rule 2's fallback), each line in `/P BMC`; no
    `/AssetID` or `/FieldOwner` on a signature. A container's `/BBox` is the union of what
    it draws, plus a point, after every change. A move, a scale or a turn changes only an
    item's `/Matrix`; a change of its text, size or colour draws it anew in the same
    object, turned as it was, its other keys kept; a delete takes its `Do` out of its
    container. A pasted item is a copy of the item's XObject and all it uses, placed by its
    `/Matrix` and added as a new item is. Acrobat's own items, in either container, are
    read and changed alike, never rewritten whole or moved. The catalog gets `/ADBE_FillSignInfo << /Version 100 >>`. Placing and
    changing items needs permission bit 6.

Where it is enforced: `crates/pdf-core/src/forms/` (`read.rs`, `fill.rs`, `appearance.rs`,
`xfa.rs`, `script.rs`; Tab order in `read.rs`; Prepare form in `create.rs`, `edit.rs`,
`tree.rs` and `design.rs`; formats and calculations in `format.rs` and `aform.js`; finding fields in `find.rs`; form data in `data.rs`), `flatten.rs`, `fillsign/` (Fill & Sign),
`ffi/scripts.c` and `fonts/sfnt.rs` (the TrueType subsetter);
tested in `crates/pdf-core/tests/forms.rs`, `form_scripts.rs`, `form_design.rs` and
`form_formats.rs`, `form_find.rs`, `form_data.rs` and `fill_sign.rs` (Acrobat's items, from a copy of a file Acrobat made, read back, changed and kept; every kind placed, read back and undone; items on turned pages upright)
(`qpdf --check` on every output; a fill writes only the keys above; formatted and
calculated values drawn by Lectrix; FDF and XFDF round trips; a flattened copy printing
as the form did, without what doesn't print) and the harness's `forms` suite: every field type of `pdf-cli gen-form` filled
through `pdf-cli forms set`, its value read back by PDFium and pdf.js, every filled field
drawn by MuPDF, PDFium and pdf.js and alike, and Clear form's defaults read back; and every
kind of field made through `pdf-cli forms add`, found and filled in in PDFium and pdf.js
and drawn by all three engines; and formats and calculations set through `pdf-cli forms
format` and `calculate`, whose results PDFium and pdf.js read back and draw.

## Saving

AGENTS.md section 5.4 in full:

- Default save is incremental: changes are appended and the original bytes stay intact.
- If MuPDF reports the file was repaired on open (damaged cross-reference table), it cannot be saved incrementally; do a full save and tell the user once, in plain words, why. A file that opens without an error but with no pages (a cross-reference table that leads nowhere, such as a last section naming itself as the previous one) gets the same repair from Lectrix, and is then treated the same way; if it still has no pages, it is reported as too damaged to open.
- "Save As (optimized)" does a full rewrite with garbage collection and stream compression.
- If the document is digitally signed, warn before the first edit that edits will be shown as changes after signing (of a certified document, with what its signer allows), and always save incrementally. What the document's signers forbid (a certification, `/DocMDP`; fields a signature locks, `/FieldMDP` and `/Lock`) the session refuses (`Error::SignatureLimits`), until the user chooses **Edit anyway** (ADR 0053). One certified with no changes allowed opens for reading only, as a PDF/A file does. Bookmarks expanded or collapsed are not written into a signed document. How signatures are checked: section 6.17, ADR 0051; how they are made: "Signatures Lectrix makes" below.
- Encrypted documents: prompt for the password, keep the encryption on save, and respect permission flags (no annotating if the document disallows it). The exceptions are Unlock (section 6.8, ADR 0025), which writes the file, or a copy, without the encryption, and Protect (section 6.9, ADR 0026), which writes it with a password, restrictions or both that the user chose: always AES-256, in a full save, and checked before the file replaces anything. Exporting pages as images (section 6.14, ADR 0034) does not check the permission to copy content, as the user decided: it writes pictures of the pages, not the document. Nor does exporting the images in a document (ADR 0035), also the user's decision.
- PDF/A: a file that claims a PDF/A level (`pdfaid:part` in the XMP metadata of the catalog's `/Metadata`; the claim is read, compliance is not checked) opens for reading only, as Acrobat opens it. The session refuses every operation meanwhile, the frontend offers nothing that changes the document (annotations, bookmarks, page labels, rotating, moving, deleting or inserting pages, repair; such a shortcut says why in a notification with an Enable editing button), and bookmarks expanded or collapsed meanwhile are not written. A banner under the view bar says so, with the level ("This file claims compliance with the PDF/A standard (PDF/A-1b), so it was opened for reading only. Saving annotations or inserted pages removes that claim."), and its **Enable editing** button makes the document one like any other for as long as it is open. Settings can open such files ready to edit (section 6.6), and one that comes with changes restored after a crash opens that way. Lectrix cannot vouch that what it writes complies, so a file never keeps a claim Lectrix may have broken: a save whose changes include an annotation added, changed, deleted or repaired, pages inserted from another file, pages deleted, or a signature that shows on a page, takes the identification properties (`pdfaid:part`, `conformance`, `amd`, `corr`, `rev`) out of the XMP, leaves the rest of the metadata as it was, and says so in a notification ("report.pdf no longer claims to be PDF/A-1b."). Changes undone before the save do not count. Bookmarks, page labels, page rotation and the order of the pages alone keep the claim, as does a Save As, optimized or not. A document restored after a crash loses the claim at its next save, since what its changes were is not known.

Where it is enforced: "Save As (optimized)" renumbers objects, so the app then takes the new
bookmark and annotation ids. While a PDF/A file is open for reading only, the session refuses
operations (`Error::ReadOnly`). The write profile above is not PDF/A's (blended highlights,
a font that is not embedded), which is why a save that may break the claim removes it
(`docinfo::remove_pdfa_claim`: the `pdfaid` properties go, the rest stays byte for byte),
decided in `session.rs` (`Operation::may_break_pdfa`); tested in
`crates/pdf-core/tests/pdfa.rs` and `tests/e2e/specs/pdfa.test.mjs`.

## Signatures Lectrix makes (ADR 0052, 0053, 0054)

AGENTS.md section 5.6 in full (the feature is section 6.17):

1. **PAdES baseline B-B:** the field's `/V` is a signature dictionary of its own object:
   `/Type /Sig`, `/Filter /Adobe.PPKLite`, `/SubFilter /ETSI.CAdES.detached`, `/ByteRange`,
   `/Contents`, `/M` (with time zone), `/Name` (the certificate's), and `/Reason` and
   `/Location` if given. The container (CMS, one signer) has the certificate and those that
   came with it, and signs the content type, the hash and the certificate's hash; no
   signing time in it, which `/M` gives. SHA-256, and SHA-384 with a P-384 key.
2. **The byte range is the whole file** but the hexadecimal `/Contents`.
3. **Always an appended save,** also of the first signature in a file, unless the file had to
   be repaired on open. The bytes before, and so the signatures before, stay as they were.
   `/AcroForm /SigFlags 3`.
4. **A field made for the signature** is one object with its widget: `/FT /Sig`, `/T`
   ("Signature1", the first free number), `/F 132` (printed, locked), `/P`, in the page's
   `/Annots` and the form's `/Fields`; the form is made if there is none. `/BS` of no width,
   and `/MK /R` on a turned page. An invisible one is on the first page with a `/Rect` of
   zeros and an empty appearance.
5. **A field that was there** keeps all it has; `/V` and its appearance are written. Its
   `/Lock` becomes the signature's `/Reference` (`/FieldMDP`). A read-only or signed field is
   refused.
6. **The look** is one `/AP /N` drawn by Lectrix, in the fonts of the Forms rules (2), a
   picture or drawn signature as Fill & Sign's, without its private keys.
7. **PDF/A:** an invisible signature keeps a claim of level B or U in parts 1 to 3; every
   other takes it out ("Saving").
8. **Permissions:** bit 6, or for a field that is there bit 6 or 9.
9. **A certifying signature,** only as the first of a document, also has a `/Reference` with
   `/TransformMethod /DocMDP` and `/TransformParams << /Type /TransformParams /P 1, 2 or 3
   /V /1.2 >>`, beside a `/FieldMDP` one if its field locks others, and the catalog's
   `/Perms /DocMDP` points at it.
10. **With a time server, PAdES baseline B-T:** its token (RFC 3161, over the SHA-256 hash of
    the signature) is the container's only unsigned attribute, `id-aa-timeStampToken`, checked
    before it goes in. The room for it in `/Contents` is 16 KB, the rest of which stays zeros.
11. **Checked before the file is put in place,** as any signature is checked: one that doesn't
    hold is never saved.

Where it is enforced: `crates/pdf-core/src/signature/write.rs`, `identity.rs` and `timestamp.rs`,
`save.rs` (`save_atomic_finished`) and `session.rs`; tested in
`crates/pdf-core/tests/signing.rs` (`qpdf --check` on every output; every failure leaves the
files as they were), `windows_keys.rs` (keys of Windows), `signature_limits.rs` (every
operation under every certification, against the checker), and in the harness's `signatures`
suite, where pyHanko judges what `pdf-cli sign` made.

## Pages Lectrix makes (ADR 0047, 0048)

Create PDF (section 6.16), and inserting pictures into a document (section 6.7), makes pages of pictures. Each is written conservatively, as
Acrobat writes such pages, and checked by `crates/pdf-core/tests/create.rs`:

- One image XObject drawn by `q a b c d e f cm /Im0 Do Q`, the page's only content; a
  `/MediaBox` at (0, 0), no `/CropBox` and no `/Rotate`. The EXIF orientation is in the
  drawing's matrix, so the page is upright in every reader.
- JPEG (`/DCTDecode`), JPEG 2000 (`/JPXDecode`) and fax (`/CCITTFaxDecode`) data as the
  picture file has it; anything else decoded and stored with `/FlateDecode`. A CMYK JPEG
  written by Adobe's convention keeps `/Decode [1 0 1 0 1 0 1 0]`.
- `/DeviceRGB`, `/DeviceGray` or `/DeviceCMYK` for pictures without a colour profile;
  `/ICCBased` with the picture's own profile otherwise. Transparency is an `/SMask`.
- The document's `/Info` has `/Creator` (Lectrix), `/CreationDate` and `/ModDate` with a
  time zone, and no `/Title`. Bookmarks and page labels follow Combine's rules (section
  6.4).

E-books (section 6.16) become pages of text, checked by `crates/pdf-core/tests/ebooks.rs`:

- Text stays text: Type 0 fonts, embedded as subsets, with a `/ToUnicode` map, so it can be
  selected, searched and read aloud. Only fonts whose licence bits allow embedding are
  used. There is no structure tree, so the file is not tagged.
- Links are `/Link` annotations with `/Border [0 0 0]`, `/F 4` and `/P`: `/Dest [page /XYZ
  null y null]` to a place in the book, an `/S /URI` action for a web or mail address. A
  link to nowhere is left out. Links have no `/AP`, as everywhere.
- The contents are the outline, with explicit destinations. `/Title` and `/Author` in
  `/Info` and `/Lang` in the catalog are the book's, when it is alone in the file.
- Pictures without a colour profile are in device colour spaces, as above.

## Engine notes (from the interop harness)

- PDFium ignores `/UserUnit` when sizing pages; MuPDF and pdf.js honour it. Annotations stay
  correctly placed relative to page content in all three engines.
- Sticky notes (`/Text`) on rotated pages: Acrobat and MuPDF keep the icon upright at the
  upper-left corner of `/Rect` (text annotations behave as NoZoom and NoRotate, PDF
  32000-1 12.5.6.4); PDFium and pdf.js turn it with the page, one icon-width away. Lectrix
  writes notes for Acrobat's model (ADR 0006); the harness accepts either place.
- MuPDF 1.27 writes a `/CL` callout line on every new FreeText; Lectrix removes it.
- A FreeText's `/Rotate` (an Adobe key the specification does not list) says how far its
  text is turned in user space. MuPDF's create gives a new box the page's `/Rotate`, so its
  text is upright on a rotated page, and draws the text by the box's own. Lectrix writes
  the page's `/Rotate` plus the turn of the page on screen where the box was typed (the
  view rotation, a page's own turn), as Acrobat does for a box typed in a rotated view,
  and none when that is 0 (`annot::write::put_text_rotation`). The box is fitted to its
  text where the text is upright (`PageGeometry::turned`), on creation and on every edit,
  by the box's own `/Rotate`: another app's box without one, on a rotated page, is fitted
  along user space, where MuPDF draws its text. Tested in
  `annotations::a_text_box_typed_on_a_page_turned_on_screen_stands_upright_there` (every
  page geometry, each turn) and by the harness (`turned-normal.pdf`, `turned-rot90.pdf`:
  drawn alike by MuPDF, PDFium and pdf.js, which all draw the appearance stream).
- Thin lines (underline, strikeout, squiggly are under 1 pt): the rasterizers spread their
  anti-aliased edges differently, which at 2x render scale outweighed the line in the
  harness's colour comparison (a strikeout on a 180° page: distance 76 against the limit
  60, while the line's own colour matched). The annotation suite (`phase5`) renders at 4x (worst
  distance 49).
- PDFium draws widgets only once forms are set up (`FPDFDOC_InitFormFillEnvironment`, as
  Chrome and Edge do); the harness sets them up for every file (`init_forms`). pdf.js under
  Node loads its standard fonts only from a path, not a `file://` URL; given one, it drew
  Helvetica text in a fallback font with odd spacing. Both are set up so in the harness
  since the `forms` suite (2026-12-03), and every suite passed again.
- Filled fields are compared by their ink inside a 2 pt inset (the border is left out, which
  the engines anti-alias differently) as the sum of the colour channels, so dark blue text
  counts as ink.
