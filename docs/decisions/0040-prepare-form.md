# 0040: Prepare form is a mode of a document, with a docked Fields pane, writing fields as Acrobat writes them

- Status: accepted (the user's decisions, 2026-12-09)
- Date: 2026-12-09

## Context

Job 3 of the forms plan ([planned-forms.md](../status/planned-forms.md)): making, changing
and deleting form fields of every kind, which v1's scope did not have and the user added on
2026-12-03. Acrobat does it in a tool of its own, Prepare Form: the document's fields show
as boxes with their names, a bar makes new ones, a Fields panel lists them, and a
Properties dialog with tabs changes each. Whatever Lectrix writes must open in Acrobat's
Prepare Form with the same properties, and fill in everywhere (section 5.5).

The user decided, before it was built (2026-12-09):

- a **mode of a document,** as Organize pages is (section 6.7), from the Document menu and a
  start-screen card, in which fields can't be filled in;
- the properties in a **docked side panel,** not Acrobat's dialog;
- the **Fields pane at the right,** a pane of its own, resizable;
- the whole job **at once,** one commit after the user has tried it.

## Decision

1. **The mode** (`tab.prepare`, `PrepareState`): the viewer stays, with its zoom and
   scrolling; each page's fill layer gives way to a design layer of boxes
   (`DesignLayer.svelte`); a bar under the view bar holds the field tools and the
   arrangement commands; the Fields pane takes the right pane's place, with the list above
   and the properties of the fields picked below (Lectrix's choice where the user left it
   open). The side panes, the annotation tools and full screen are not there. Field scripts
   don't run meanwhile; a change made in the mode runs the form's calculations as a fill
   does (ADR 0039).
2. **One operation,** `Operation::EditForm { edit: FormEdit }`, with variants for adding
   fields, new rectangles, properties, deleting, duplicating on pages, the tab order and a
   page's order; each is one journal step, named for what it did. It needs the annotate
   permission (bit 6), as Acrobat asks, may break a PDF/A claim, and takes a hybrid form's
   XFA out as a fill does. The frontend reads the whole form back
   (`get_form_design`) at each revision; nothing of the form is kept in the frontend.
3. **Fields are written as Acrobat writes them** (`forms/create.rs`, `tree.rs`): field and
   widget merged when there is one widget, `/Kids` when there are more and for every radio
   group; `/AcroForm` with `/Fields`, `/DA (/Helv 0 Tf 0 g)` and `/DR` with Helvetica and
   ZapfDingbats created when missing (an existing `/DR` kept, a font added to it only when a
   field is given one it lacks); each widget with `/P`, `/F 4`, `/BS`, `/MK` (`/R` as the
   page's `/Rotate`, so the field reads upright), `/DA`, and the field's keys as they
   apply. Radio groups get `NoToggleToOff` and states `Choice1`, `Choice2`…; a date field
   is a text field with `AFDate_FormatEx` and `AFDate_KeystrokeEx` in `/AA`. Names are the
   kind's base name and the next free number, unique among siblings; dots make the
   hierarchy, and a name of an existing field of the same kind joins it (another kind is
   refused).
4. **One edit per property, touching only its keys** (`forms/edit.rs`), so another app's
   field keeps everything else (section 5.1, rule 10). Moving keeps the appearance (the
   rectangle and nothing else); resizing and visual properties draw it anew. Lectrix draws
   every appearance (ADR 0038); the writer now draws push buttons (the caption from
   `/MK /CA`, centred, and a pressed `/D` look) and a signature field's empty look, which
   also closes job 2's gap: a caption a script changes is drawn. A checkbox or radio button
   from another app keeps its own drawing unless a visual property changes.
5. **Actions** (`FieldAction`): go to a page (`/XYZ` at the page's top), open a web link,
   reset the form, show or hide fields, run a script; any other action (submit, named
   actions) is shown as "another action" and kept unless the user picks one. Lectrix never
   runs a submit (section 2).
6. **Copy and paste** go through the system clipboard, so fields copied in one window or
   one Lectrix paste in another, and survive a restart. Rust writes them (`copy_form_fields`,
   through the clipboard plugin) as HTML: one element whose `data-lectrix-form-fields`
   attribute holds the widgets as the frontend describes them (JSON with a version), around
   their names, which are also the plain text; it reads them back with arboard
   (`paste_form_fields`), which the plugin can't. Pasted fields take the next free names; a
   radio button pasted into its document joins its group if a button of it with the same
   name is still there.

## Alternatives considered

- **Acrobat's Properties dialog:** familiar, but it covers the page and the field being
  changed; the user chose a docked panel.
- **Editing fields from the normal view** (select a field as an annotation): every click
  would have to choose between filling and editing; Acrobat and every editor we know keep
  the two apart.
- **MuPDF's widget creation** (`pdf_create_annot` with a widget, `pdf_create_field_name`):
  writes fields MuPDF's way (its own appearance code, no `/MK` defaults Acrobat expects)
  and doesn't make Acrobat's radio groups; Lectrix writes the dictionaries itself and
  uses MuPDF only for objects and the journal.
- **A clipboard of Prepare form's own:** simpler, but fields wouldn't paste into another
  window (each has its own webview) or another Lectrix; the user asked for the system's.
- **A clipboard format of Lectrix's own** (a registered format on Windows, a MIME type
  elsewhere): the plugin writes only text, HTML and images, and arboard reads only those;
  HTML is on every platform, and no app shows an empty element's attribute.
- **Acrobat's own clipboard format for fields:** undocumented.
- **One operation per kind of change in `ops.rs`:** seven variants beside the forty there
  are; one variant holding a `FormEdit` keeps `ops.rs` readable and the form code in
  `forms/`.

## Consequences

- `pdf-core` gains `forms/create.rs`, `design.rs`, `edit.rs` and `tree.rs`; `pdf-cli forms
  add`, `design`, `delete` and `rename`; `DocumentChange.created_widgets` and
  `get_form_design`; the frontend `forms/prepare.ts`, `prepare.svelte.ts`, `mode.ts`,
  `PrepareBar`, `DesignLayer`, `FieldsPane`, `FieldProperties` and two dialogs;
  `src-tauri/src/fieldclip.rs` and `arboard` as a direct dependency of `src-tauri` (the
  version the clipboard plugin brings, so nothing new is built).
- Known gaps (`docs/status/forms.md`): no button icons or icon layouts; no formats,
  validation or calculations made in Lectrix (job 4); fields can't be dragged to another
  page; aligning and sizing work page by page; the name box and the boxes' names turn with
  a page turned on screen.
