# 0045: Fill & Sign items are written into the pages as Acrobat writes them, with its private `/ADBE_FillSign` data

- Status: accepted
- Date: 2026-12-13

## Context

Job 7 of the forms plan ([planned-forms.md](../status/planned-forms.md)): Fill & Sign, for
forms without fields. Text, a check mark, a cross, a dot, a line, an oval and today's date
go anywhere on a page, and a signature or initials, drawn, typed or from a picture. This
is not a digital signature: nothing is signed.

How Acrobat writes them was read from a file Acrobat DC made on this machine (2026-12-13:
text on one and several lines, comb text, the date, each mark, a line, an oval, a drawn
signature, initials and a coloured text). Acrobat does not use annotations. It draws every
item into the page content:

- The page's content gets a last stream, `/ADBE_FillSign BMC q 1 w /Fm0 Do Q EMC`.
- `/Fm0` is a form XObject whose `/ADBE_FillSign << /Type /FillSignData /Subtype /page >>`
  marks it as the page's container. It draws two containers: `/excludedFields`, and
  `/fields` with an `/OC` (an OCMD over an optional content group named "Adobe Fill &
  Sign").
- Each item is a form XObject with a `/Matrix` and a private dictionary,
  `/ADBE_FillSign << /Type /FillSignData /Subtype … >>`. The subtype is `/text`, `/check`,
  `/x`, `/dot`, `/line`, `/roundrect` or `/signature`, with `/FieldColor` (RGB).
- A text item adds:
  - `/AutoWidth true` and `/Size [w h]`, its box;
  - `/Text`, Java's `String.hashCode` of its text (lines joined by `\n`), so Acrobat can
    tell whether it can read its text back;
  - `/CharSpacing` for text in a field's boxes (comb text, in Courier with `Tc`);
  - `/DetectedField true` when it snapped to a field Acrobat found.
- Text is embedded Arial, each line in `/P BMC … EMC`, lines a font size apart. The box
  runs from 0.325 of the size under the last baseline to 1.04 of it over the first.
- A signature or initials is a JPEG with a soft mask in a unit box scaled by its
  `/Matrix`, with `/AssetID (GlobalSignatureAsset1)` and a 32-byte `/FieldOwner` that ties
  it to the Adobe account. Initials are written as `/signature` too.
- The catalog gets `/ADBE_FillSignInfo << /Version 100 >>`. Acrobat saved the file in full
  and linearized it.

Acrobat reads these items back as its own: it can move, resize, edit and delete them. In
every other reader they are part of the page, and show and print as drawn.

The interop contract (AGENTS.md section 5.1) is about annotations: standard subtypes, no
private keys. Fill & Sign items are not annotations. Writing them as FreeText and Ink
annotations, the obvious alternative, would show in every reader, but Acrobat would treat
them as comments, not as Fill & Sign items. They would also stay editable as comments,
which a filled-in form should not be. The user chose (2026-12-13) to write them as Acrobat
does.

## Decision

Lectrix writes Fill & Sign items as Acrobat does, with Acrobat's private `/ADBE_FillSign`
data on each XObject and `/ADBE_FillSignInfo` in the catalog. This is the one place where
Lectrix writes private keys. They are Acrobat's, not Lectrix's, and they are on form
XObjects in the page content, not on annotations, so rule 5.1.1 does not reach them.

**Writing (`crates/pdf-core/src/fillsign/`).**

- A page's first item gets the container chain:
  - A new container `/page`, holding the container items go to (below).
  - Items go to `/fields`, drawn in Acrobat's optional content group "Adobe Fill & Sign"
    (an `/OC` OCMD over it; the group made as Acrobat makes it, on, in the catalog's
    `/OCProperties` and out of its `/Order`), until a signature or initials are placed.
    That moves every item of the document into its page's `/excludedFields`, and items
    placed after it go there too, until the document is saved; an undo of the signature
    undoes the move, and items go to `/fields` again. Acrobat's own items stay where they
    are, in either.
  - A last content stream as Acrobat's, drawn from the page's initial graphics state: the
    `q` balance of its content is closed first (`ffi::q_balance`, as the flattened copy
    does, ADR 0044).
  - A new `/Contents` array, so content shared with another page stays as it is.
  - The page's own `/Resources`, a copy of an inherited or shared dictionary whose
    entries stay shared.
- Each item is a form XObject drawn by `q 0 Tc 0 Tw 0 Ts 100 Tz 0 Tr /FmN Do Q`, as Acrobat
  writes it. Its `/Matrix` places it upright on the page as shown (`/Rotate` turned), in
  view space at its top-left corner.
- A container's `/BBox` clips, so after every change Lectrix sets it to the union of what
  it draws, plus 1 point.
- Text is written in the standard Helvetica, or Courier for comb text, where
  Windows-1252 has every character. Otherwise it uses an installed font embedded as a
  subset, through the font fallback of form fields (ADR 0038). Text that needs shaping is
  refused, as in a form field.
- Each line is in `/P BMC`, the box and `/Size` are as Acrobat's, and `/Text` is the hash.
- The marks, the line and the oval are drawn as Acrobat draws them:
  - each mark's stroke is a tenth of its side, with round caps;
  - the check runs (0.1, 0.5), (1/3, 0.1), (0.9, 0.9) of its side;
  - the dot is a disc of 0.3 of its side;
  - a line's box is 5.1 strokes high;
  - an oval is a pill with round ends.
- A signature has no `/AssetID` or `/FieldOwner`, which belong to Adobe's account. That
  Acrobat moves, resizes and deletes such a signature, as it does its own, is checked by a
  person (the manual checklist).
  - **Drawn:** vector strokes (simplified and smoothed with cubic curves), not a
    picture, so it stays sharp at any zoom and in print.
  - **Typed:** a line of text in an installed handwriting font, embedded as a subset.
  - **From a picture:** PNG, JPEG, BMP, GIF or TIFF. The paper is made transparent from
    its median edge brightness, the picture is cropped and scaled to at most 1400 pixels,
    and it is written as RGB with a soft mask, Flate-compressed.
- Initials are written as `/signature`, as Acrobat writes them.

**Reading.** Every page's container chain is walked, whoever wrote it, Acrobat or Lectrix.
Each item's kind, box in view space, colour and size are read from its keys, its `/Matrix`
and its content. A text item's text is read back from its content, through its fonts'
encodings and `ToUnicode`, and kept only when its hash matches `/Text`. Text that doesn't
match can be moved and deleted, but not edited, as in Acrobat.

**Changing.** Each change is one operation (`Operation::FillSign`), one undo step.

- A move, or a resize of a signature (or of an item that isn't upright), changes only the
  item's `/Matrix`.
- A change of text, size or colour draws the item again in the same XObject. Its object
  number stays, its `/ADBE_FillSign` keys are updated, and its other keys are kept.
- A delete takes the item's `Do` out of its container.
- Empty text deletes its item.
- A turn (round the item's centre) changes only its `/Matrix`, as a move does. Acrobat's
  Fill & Sign does not turn items; an item turned by Lectrix is read by its `/Matrix`, as
  Acrobat reads any item's place (checked by a person, the manual checklist). An item is
  read as turned when its `/Matrix` turns and scales it without slant or mirroring; its
  box before the turn is what is moved and resized, and a change that draws it anew draws
  it turned as it was, its first line's corner where it was.
- A paste copies items through the clipboard as a small PDF holding each item's XObject
  (grafted, with all it uses) and its matrix to view space where it was. The items are
  grafted into the document and drawn by the container new items go to (a signature
  among them moves the rest first, as placing one does), placed where they were and
  moved as the frontend says. A copy keeps its `/ADBE_FillSign` keys, so pasted text is
  read back and can be retyped.

Added 2026-12-14: turning, copy and paste, at the user's request (the gaps left by the
first build).

Added 2026-12-14 too: the two containers. The first build put every item in
`/excludedFields`, since Acrobat's reference file held all but one item there. Files the
user then made in Acrobat DC, read save by save, show the rule: a session that placed only
text and a check mark left all its items in `/fields`, its later sessions adding to it;
the session that placed a signature (with text, marks and shapes, on two pages) wrote
every item to `/excludedFields` when it saved, and an item placed after reopening went to
`/fields`. Whether Acrobat moves items at the signature or at the save, and what it does
with items of an earlier session that sit in `/fields` when a signature is placed, are not
known (a signature could not be placed in the test); Lectrix moves them all at the
signature, so the file it saves is what Acrobat saved. Lectrix writes initials as a
signature (`/Subtype /signature`), so they move the items too; whether Acrobat's initials
do is not known.

**Permission and saving.** Fill & Sign needs the permission to annotate (bit 6), as Prepare
form does. A PDF/A file opens for reading only until Enable editing (section 5.4), and the
first item removes the claim when the change may break it. Saving is incremental, as for
any change.

**Kept signatures.** The signature and the initials, when the user keeps them, are stored
in `signatures.json` beside Lectrix's state file, on this computer only. They are never
sent anywhere, and the Sign menu can remove them. Without a state file (test runs), they
last until Lectrix closes.

## Consequences

- Items Lectrix writes are in Acrobat's own form, for Acrobat to move, edit and delete as
  its own (checked by a person, the manual checklist), and Lectrix does the same to
  Acrobat's (checked by the tests on a copy of Acrobat's structure, and on Acrobat's file
  here).
- Every reader shows and prints them, since they are page content. No reader but Acrobat
  and Lectrix can change them. That is the point of filling in a form without fields.
- They don't show in the annotation list and aren't changed by Repair annotations.
- A drawn signature is a few hundred bytes of vector paths, where Acrobat's picture is
  some kilobytes.
- Without a bundled font, a typed signature needs an installed handwriting font (Windows
  has Segoe Script, Segoe Print and Ink Free). Without one it is written in a standard
  serif font, and the dialog says why.

## Alternatives considered

- **FreeText, Ink and Stamp annotations,** which the interop profile already covers. They
  show in every reader, but Acrobat treats them as comments, not Fill & Sign items. They
  stay editable as comments in every reader, and they need a flattening step to become
  part of the page. The user chose Acrobat's form.
- **Acrobat's form without the private keys:** plain page content, which nobody could edit
  again, Lectrix included.
- **A drawn signature as a picture,** as Acrobat writes it: larger and blurred when zoomed.
  Acrobat's own signature content is a drawing it places by `/Matrix` like any other; if a
  person finds that Acrobat can't handle vector strokes there, Lectrix writes the strokes
  as a picture.
- **A bundled handwriting font** for typed signatures: the user chose installed fonts only.
