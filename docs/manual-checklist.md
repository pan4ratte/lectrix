# Manual release checklist: annotations

AGENTS.md section 9: machines check every commit; a person checks before every release.
This list is for that person. It takes about 30 minutes.

## The files

Run `python tests/interop/run.py phase5` and the end-to-end tests (`npm test` in
`tests/e2e`). They write the files to `target/test-output/manual/phase5/`:

| File | What is in it |
| --- | --- |
| `types-normal.pdf` | One annotation per page, all written by Lectrix: 1 highlight with a note ("Highlight note — ünïcödé"), 60% opacity; 2 green underline; 3 red strikeout; 4 blue squiggly underline; 5 sticky note ("Sticky note text"); 6 blue drawing, two strokes, 80% opacity; 7 red text box, two lines; 8 area highlight (a rectangle, 50% opacity). Author "Lectrix Harness". |
| `types-rot90.pdf` | The same on pages turned 90°. The four text markups follow the text, so they turn with it. The note, drawing, text box and area highlight were placed the way you place them in the app on a turned page: at the same spot on screen as in `types-normal.pdf` (top left of the page as shown), upright as you see it. Relative to the text they are therefore elsewhere than in `types-normal.pdf`, and not turned with it. |
| `turned-normal.pdf`, `turned-rot90.pdf` | Three pages, each with a red text box ("Typed on a page shown at 90 degrees", then 180 and 270, and "Second line") typed as on a page turned that far on screen only: on page 1 its text reads when the page is turned a quarter clockwise, on page 2 upside down, on page 3 when turned a quarter counter-clockwise. The second file's pages are also rotated 90° in the document. Each must be visible, and when edited in Acrobat keep its direction. |
| `types-crop.pdf` | The same on pages with a cropped, offset visible area. |
| `types-userunit.pdf` | The same on pages with a UserUnit of 2 (pages twice the usual size). |
| `edited.pdf` | `types-normal.pdf` after edits: the highlight is pink with the note "Edited note", the green underline on page 2 is now a green highlight, the blue squiggly on page 4 is now a blue underline, the note moved to the lower middle, the drawing resized to a wide box with 4 pt strokes, the text box retyped at 16 pt, and the strikeout deleted. |
| `replies.pdf` | `types-normal.pdf` with a reply ("Reply on page 1 — ünïcödé") to the highlight on page 1 and one ("Reply on page 5 — ünïcödé") to the sticky note on page 5, by "Lectrix Harness" (ADR 0012). |
| `app-annotations.pdf` | Made in the app by the end-to-end test: a highlight, a note ("Hello from the note"), a drawing, a text box ("Typed in a box") on page 1, and a highlight by "E2E Tester" on page 2. |
| `problems-before-repair.pdf` | Eight annotations "another app" wrote with problems (no appearance, corners in the wrong order, too-small bounds, missing keys). Several are invisible in some readers. |
| `problems-repaired.pdf`, `app-repaired.pdf` | The same after Repair annotations (the second one repaired in the app). |

## Readers

Adobe Acrobat Reader, Microsoft Edge, Mozilla Firefox, Foxit PDF Reader.

## For each reader, and each `types-*.pdf` file

For every annotation type (highlight, underline, strikeout, squiggly, note, drawing, text
box, area highlight):

- [ ] It is visible, in the right place (on the "quick brown fox" line for the four text
      markups; near the top left for the note; across the middle for the drawing).
- [ ] The colour and the opacity look as listed above (the highlight lets the text through).
- [ ] It appears in the reader's comments list, with the author "Lectrix Harness" and, for
      the highlight and the note, its note text (with the accented letters intact).
- [ ] It prints (print to PDF or paper; one page is enough per file).
- [ ] It can be edited (change its colour or note) and deleted.

Expected differences, not failures:

- **Sticky notes on `types-rot90.pdf`:** Acrobat and Foxit show the icon upright at the
  spot it was placed. Edge and Firefox show it turned with the page, next to that spot
  (ADR 0006).
- **`types-userunit.pdf` in Edge:** the page is shown at half the size of the other
  readers (Edge ignores UserUnit). The annotations stay on the right text.

## `edited.pdf`, `app-annotations.pdf`

- [ ] Everything listed above shows, with the edits, in every reader.
- [ ] In `edited.pdf`, the comments list calls the annotation on page 2 a highlight and the
      one on page 4 an underline (types changed in Lectrix), and each can be edited there.
- [ ] Nothing was lost: count the annotations in each reader's comments list (7 and 5).

## `replies.pdf`

In each reader:

- [ ] The highlight's and the note's threads in the comments list show the reply under
      them, with its author and text (accented letters intact).
- [ ] Pages 1 and 5 look exactly like `types-normal.pdf`: no extra note icon anywhere.
- [ ] Pointing at (or clicking) the sticky note on page 5 shows the note's own text,
      "Sticky note text", not the reply's.
- [ ] A reply written there (in Acrobat or Foxit) shows in Lectrix's annotation list under
      the same annotation.

If Acrobat or Foxit don't list Lectrix's replies, note it: ADR 0012 has the fallback.

## Repair

- [ ] `problems-before-repair.pdf`: note which annotations each reader does not show (for
      example, Edge shows no highlight without an appearance).
- [ ] `problems-repaired.pdf` and `app-repaired.pdf`: every annotation shows in every
      reader, with the same text, colour and author as before, in the same place.

## Your own files

If you have PDFs whose annotations display wrongly in Acrobat, open one in Lectrix: the
annotation list (the Annotations panel, in the right pane at first) marks the ones that need repair. Run Document > Repair annotations,
save a copy, and check the copy in Acrobat.

- [ ] Open a book with a linked table of contents: the hand shows over its lines, the
      line is tinted and a tooltip names the page, a click goes to the chapter, and Alt+Left
      comes back. Its bookmarks read as in Acrobat.
- [ ] In the same book, with the Bookmarks panel open, scroll through a few chapters, down
      and up: the selected bookmark changes as each chapter reaches the top of the view.
      Double-click a title of several lines: its text stays where it is while edited.
- [ ] Rest the pointer on a web link in a document: the tooltip shows its address. Click
      it: it opens in the default browser, and Lectrix names the address it opened. The
      same for a bookmark that is a web link.
- [ ] Select a sentence in English, and another in a script with accents (French, Russian),
      and right-click: Translate with DeepL, Search Google and Search Google Scholar show,
      each with the external link icon. In Settings > Look up, tick the other five
      and pick each of the eight: each opens its website in the default browser with the
      text in it. Google Translate and DeepL detect the text's language and translate it
      into the system's; Wikipedia searches the system language's Wikipedia. A text with a
      slash ("and/or") reaches DeepL whole. Set Translate into to German: both translate
      into German, and Wikipedia is the German one.
- [ ] Select two pages of text and pick Translate with Google: it opens with the start of
      the text, and a notice says only the start was looked up. Don't show again: the
      next long lookup shows no notice, and its switch in Settings > Look up is off.
- [ ] Open a PDF/A file (Word: Save As > PDF > Options > "PDF/A compliant"; LibreOffice:
      Export as PDF > Archive). Lectrix shows the bar "This file claims compliance with the
      PDF/A standard…" with the same level Acrobat names in its Standards panel, and the
      annotation tools are disabled.
- [ ] After **Enable editing**, add a bookmark and save: no notification about PDF/A, and
      Acrobat still opens the file with its own PDF/A bar.
- [ ] Add a highlight and save: Lectrix says the file "no longer claims to be PDF/A-…".
      Acrobat opens it without its PDF/A bar, and File > Properties still shows the title,
      author and other details the file had.

# Manual release checklist: installers, crash recovery, accessibility

About 20 minutes. The installer comes from CI (the `installers` artifact) or from
`npm run bundle` (`target/release/bundle/`). CI installs and uninstalls it silently and
checks the registry; what it cannot check is the pages you click through and what Windows
does afterwards.

## Installers

- [ ] In Explorer, `Lectrix_<version>_x64-setup.exe` shows Lectrix's icon. After
      installing, so does `uninstall.exe` in the install folder.
- [ ] `Lectrix_<version>_x64-setup.exe` from an administrator account: a UAC prompt comes
      first, then a "Choose Users" page with "Install for anyone using this computer"
      preselected. Pick "Install just for me": the folder page shows
      `%LOCALAPPDATA%\Programs\Lectrix` (ADR 0015).
- [ ] After the folder page comes a "PDF files" page with "Open PDF files with Lectrix"
      checked and a sentence about Windows asking. Leave it checked and finish. Lectrix
      starts; drag a PDF from Explorer onto it, and it opens (it was not started as
      administrator).
- [ ] Double-click a PDF in Explorer: Windows asks which app to use and offers Lectrix (or,
      if you had chosen a default before, it keeps it; Lectrix is then listed under Open with
      and in Settings > Apps > Default apps). Choosing Lectrix opens the file in it, with
      no glimpse of the start screen before the page shows.
- [ ] With Lectrix as the default app, Explorer shows the Lectrix PDF icon (the page with
      the blue swan and "PDF", the swan alone at small sizes) for PDFs, in the Details and
      Large icons views. If the old icon stays, sign out and in again: Explorer caches icons.
- [ ] The install folder holds `LICENSE.txt`, `THIRD_PARTY_NOTICES.md` and
      `THIRD_PARTY_LICENSES.md`.
- [ ] Help > About shows the installed version and "by Mark Ingrem"; the name turns blue
      under the pointer and opens github.com/pan4ratte, and "Source code on GitHub" opens
      github.com/pan4ratte/lectrix, both in the default browser.
- [ ] Help > Report a bug opens Lectrix's issues on GitHub in the default browser, and
      Help > Suggestions and discussions its discussions.
- [ ] Uninstall (Settings > Apps): Lectrix disappears from Open with and Default apps.
- [ ] Install again for anyone using this computer, with the box unchecked: Lectrix is in
      `C:\Program Files\Lectrix` and not offered for PDFs. Uninstall.
- [ ] Fedora (GNOME Software), final versions only (a beta has no rpm): install the `.rpm`, then
      close Software and open it again. Under Installed, Lectrix has its icon, and its page
      shows the icon, "View, annotate and combine PDF files" and the description. The app
      grid shows the icon too.
- [ ] Ubuntu: install the `.deb`. In Files, right-click a PDF > Open With…: Lectrix is
      listed; pick it and the file opens in it. Right-click > Properties > Open With: Lectrix
      can be set as the default, and a double-click then opens PDFs in it. With Lectrix
      already running, a double-click on another PDF opens it there, in a new tab.
- [ ] macOS: install from the `.dmg`. In Finder, right-click a PDF > Open With: Lectrix is
      listed, and Preview stays the default. Opening a PDF with Lectrix while it is closed
      starts it with that file; while it runs, opens the file in a new tab and brings the
      window forward. Drag a PDF onto Lectrix's Dock icon: it opens too.

## Updates (from the second release on)

Needs an installed earlier release and a newer one published (ADR 0011,
`docs/releasing.md`).

- [ ] Start the earlier version: within a few seconds a dialog offers the new version,
      with its headline. Not now closes it. Restart Lectrix: no notice, since GitHub answered less than a day
      ago. Help > Check for updates still offers it.
- [ ] Close Lectrix, then in `%LOCALAPPDATA%\org.lectrix.pdf\state.json` set
      `last_update_check` (seconds since 1970) to more than a day ago, or remove it: the
      next start offers the new version again.
- [ ] From 1.1.0 on: the dialog's "See what's new" lists each version newer than the one
      installed, in `CHANGELOG.md`'s words, the newest one open and the others closed to
      their number and headline, with Update at the bottom, which starts the download.
      Closed, it gives the dialog back.
- [ ] Update: in the same dialog, a progress bar fills (Hide puts the dialog away and it
      comes back when the download is done), then "Ready to install" (Windows) or
      "Update installed".
- [ ] With a document that has unsaved changes, Restart now asks about saving first. Then
      Lectrix closes, the installer shows its progress window (Windows; an administrator
      answers a UAC prompt first, ADR 0015) and Lectrix opens again; Help > About shows
      the new version, and it is still in the same folder. It started on the start screen:
      "What's new in <version>" with the version's headline sits to the right of the name;
      a click anywhere on it opens the changelog, and its close button puts it away. The
      next start doesn't show it.
- [ ] After an update, open a PDF from File Explorer as the first start: a notification
      "Lectrix was updated to <version>." with the version's headline and See what's new,
      instead of the start screen's.
- [ ] Windows: Update, then Later, then close Lectrix: the installer runs and does not
      reopen Lectrix. The next start is the new version.
- [ ] If Lectrix was installed without "Open PDF files with Lectrix", it is still not
      offered for PDFs after updating.
- [ ] Updating from `1.0.0-beta.1` (where PDFs showed the app icon), with Lectrix as the
      default app: PDFs show the Lectrix PDF icon afterwards.
- [ ] Updating a copy installed from the MSI (ADR 0020; once, at the first release after
      1.1.0): install `Lectrix_1.1.0_x64_en-US.msi` from its release, make Lectrix the
      default app for PDFs, and update with Restart now. After the UAC
      prompt come two progress windows, Windows Installer's and the setup program's, and
      no question. Lectrix opens again as the new version, in `C:\Program Files\Lectrix`.
      Settings > Apps lists Lectrix once, and a PDF double-clicked in Explorer still opens
      in it.
- [ ] The same from an MSI installed with "Open PDF files with Lectrix" unchecked: after
      the update Lectrix is still not offered for PDFs.
- [ ] Settings: turn off "Check for updates once a day", and remove
      `last_update_check` as above: no notice at the next start.
- [ ] With that setting still off, Help > Check for updates…: "Checking for updates…",
      then the dialog for the new version (on the earlier version), its checkbox ticked, or
      "Lectrix is up to date." (on the latest). Untick it: the setting is on again. Tick it,
      then Not now: the setting is off, and Check for updates… still offers the version.
- [ ] With the network unplugged, Check for updates…: a plain error naming the internet
      connection.

## Organizing pages

- [ ] Open a book with bookmarks and a linked table of contents, and choose **Document >
      Organize pages**. Drag a page to another place with the mouse, then drag three
      selected pages together: a line shows where they will go, and they land there.
- [ ] Draw a rectangle over several pages, starting between two of them: the pages it
      touches are selected as it grows. Drag down past the edge: the grid scrolls.
- [ ] Pinch on the touchpad over the grid, then turn the mouse wheel with Ctrl held: the
      pictures follow the fingers and glide for the wheel, and the page under the pointer
      stays under it. Point at a page: its label gives way to a bar with the label and
      the buttons that rotate and delete that page.
- [ ] Drag a PDF from File Explorer over the grid: a line shows the gap under the pointer
      and follows it (also on a second monitor with another display scale), and the grid
      scrolls near its top and bottom edges. Drop it: the dialog names that place, and the
      inserted pages are there, selected. Drop two files at once, one of them protected by
      a password: the dialog comes after the password and lists both, and both go in.
- [ ] Drag two photos and a PDF from File Explorer between two pages of a Letter or A4
      document: the note names PDFs and pictures, and the dialog asks about the pictures'
      pages. Choose **Fit on paper**: the paper is that of the page before the gap. Insert:
      the photos are upright on pages of that size, in the gap, and one Undo takes everything
      back. Save, and open the file in Acrobat Reader and Edge: the same there.
- [ ] Drop about twenty large PNG or TIFF pictures between two pages: the files are counted as
      they are read, and **Stop** gives it up.
- [ ] Insert about twenty phone photos with **Compact** quality: the dialog counts them.
      Press **Stop**: nothing goes in, and the dialog is still there. Insert again.
- [ ] On the start screen, choose **Organize pages…** and pick a book: its pages show as
      a grid. Press **Larger pages** until it is disabled: one page fills the window, in
      the middle, and the pages come one under another. Make the window smaller: the
      page shrinks to fit. Step back down to several columns: they stay centered.
- [ ] In a book's grid, select a page and choose **Insert > Blank pages…**: the size offered
      is that page's. Insert three as A4 landscape: they come after it, selected, numbered
      with the pages before them. Save, and open the file in Acrobat Reader and Edge.
- [ ] Select two pages that have highlights and bookmarks leading to them, choose
      **Replace**, and pick a two-page PDF with a comment on one page: the dialog offers
      pages 1-2. Replace: the pages show the new content in their places, keep their labels,
      highlights and bookmarks, and gain the comment; one Undo brings the old pages back.
      Replace a page with a phone photo: it fills the page, upright. Save, and open the
      file in Acrobat Reader, Edge and Firefox: the same there.
- [ ] Choose **Split** on a book with chapters as top-level bookmarks, pick **At each
      top-level bookmark** and a folder: a file for each chapter, named after it, opens in
      Acrobat Reader with its pages, bookmarks and links. Split again into the same folder:
      the new files get numbers, nothing is overwritten. Split a long file every page and
      press **Stop**: no file stays.
- [ ] Split a scanned book of about 100 MB into files of at most 10 MB: each file in the
      folder is at most 10 MB as File Explorer shows it, and the notification counts them.
- [ ] Select two pages of a scanned book and choose **Crop**: the page shows whole, the
      frame's edges and corners drag, and the fields follow. **Remove white margins**
      hugs the text; crop **Pages 1, 3, 5…**: the odd pages are smaller in the grid, the
      even ones not. Open **Crop** again on a cropped page: the part cut away shows dimmed
      around the frame; **No crop**, then **Crop**: the page is whole again. Undo, redo,
      save, and open the file in Acrobat Reader, Edge and Firefox: the pages are cropped
      the same, and Acrobat's Crop Pages dialog shows the same margins.
- [ ] Select a chapter's pages and choose **Extract**: a new document opens in a tab of
      its own, named "Pages from …", marked unsaved, with its pages as a grid and their
      bookmarks, annotations and page labels. Move a page in it, then press Ctrl+S: the
      dialog starts in the book's folder with that name. Save, and open the file in
      Acrobat Reader: it is the same there.
- [ ] Extract pages again and close the new tab: Lectrix asks whether to save the
      document. Choose Don't save; `%LOCALAPPDATA%\org.lectrix.pdf\unsaved` is then
      empty. Extract once more, wait two minutes, end Lectrix in Task Manager and start
      it again: it offers to restore the document, which comes back unsaved, and Save
      asks where.
- [ ] While reading, open the Document menu and the menu of a page in the Pages panel:
      neither has page labels, and the bar above the pages has no Organize pages
      button. Choose **Document > Organize pages**, select the front matter's pages,
      choose **Labels**, pick i, ii, iii and Apply; then the body's first page to its
      last with a prefix: every page's label under it follows as you type, and the
      pages you did not pick keep their labels. Narrator reads the choices and the
      fields. Point at a page: the bar with its label and buttons keeps clear of the
      lower edge of the page's block.
- [ ] Delete a chapter's first page: Lectrix asks first, then says what went with it and
      offers Save As (optimized). Back in the viewer, the table of contents' other lines
      still lead to their chapters, and Undo brings the page and its bookmark back.
- [ ] Save, then open the file in Acrobat Reader, Edge and Firefox: the pages are in the
      new order, the bookmarks lead to the right pages, and the page labels read as
      Lectrix shows them.
- [ ] Delete a page and choose Save As (optimized) from the notification: the new file is
      smaller, and searching it for a phrase from the deleted page finds nothing.
- [ ] In the largest book you have with a long list of bookmarks (thousands), select a
      page in the grid and hold Alt+Shift+Right: the page moves along without the grid
      falling behind the key. Press Ctrl+Z as many times, then go back to reading: the
      bookmarks lead to the same pages as before.

## Window

- [ ] Resize and move the window, close Lectrix and start it again: same size and place.
- [ ] Maximize it, close and start again: maximized; Restore gives the size from before.
- [ ] Minimize it and close it from the taskbar: the next start is as before minimizing.
- [ ] With a second monitor: leave the window on it, close, unplug the monitor, start:
      the window is on the remaining monitor, its title bar reachable.

## Side by side

- [ ] Drag a tab to the right edge of the pages: the column it would take shows; drop it,
      and the two documents share one tab. Drag one to the middle of the pages instead: it
      gets a window of its own, as before.
- [ ] Resize the columns with the line between them; double-click it: even again. Narrated:
      Narrator names each pane and the divider.
- [ ] Turn the lock on, scroll either side: the other keeps its distance. Two pages side by
      side in single page mode: Page Down in one turns both.
- [ ] Show a document twice, annotate in one view: the highlight shows in both. Zoom one with
      the lock on: the other follows.

## Search

- [ ] Search a long book for a word with many matches. Type a number in the counter and
      press Enter: the view goes to that match, and Enter goes on to the next. A number
      above the count: the box is marked, nothing moves; Esc puts the number back.
- [ ] Turn on the counter's follow button, scroll far from the match shown: the counter
      counts the matches on screen, and next and previous go on from there. Scroll to a
      place with no match on screen: previous goes to the one just above. Turn it off:
      scrolling leaves the counter alone again.
- [ ] In a book in Polish, German, French or Vietnamese, search for a word typed without
      its accents ("lodz", "strasse", "ecole"): the matches are highlighted over the whole
      word, accents included, and the suggestions show the document's own spelling, the
      typed part marked. In a Russian book, "еж" finds "ёж", but "мои" does not find "мой".
      In a pointed Hebrew text or a vowelled Arabic one, a word typed without its points
      is found; in a typeset English book, "don't" finds "don’t".

## Recent files

- [ ] Right-click a recent file on the start screen, **Open file location**: File Explorer
      opens its folder with the file selected; again with that window open, it is reused.
      The same for a file in a folder whose name has spaces and non-Latin letters.
- [ ] Move a recent file elsewhere, then **Open file location**: its folder opens alone.
      Delete the folder too: a notification says the folder is no longer there.
- [ ] Pin a file with its star, close Lectrix and start it again: still at the top, a
      small star on its file icon (in the grid, its star filled).
- [ ] Drag a recent file onto each tool, from the list and from the grid: its name follows
      the pointer, the tool under it lifts in blue, and the tool works on that file. In a
      narrow window with a long list, drag a file from the bottom to the top edge: the start
      screen scrolls to the tools. On Linux and macOS too.

## Unlock

Make the protected files with `pdf-cli` (`target/release/pdf-cli.exe`):
`pdf-cli gen locked.pdf --password open --owner-password owner` and
`pdf-cli gen restricted.pdf --owner-password owner`. Check in Acrobat Reader first that
`locked.pdf` asks for a password and `restricted.pdf` can't be printed.

- [ ] **Unlock…** on the start screen with `locked.pdf`: it asks for the password; type
      `open`. Choose **Save as a copy** and save where suggested ("locked (unlocked).pdf"):
      it opens in a tab.
- [ ] Open the copy in Acrobat Reader: no password is asked, and **File > Properties >
      Security** says No Security. It prints, and its text can be copied.
- [ ] **File > Unlock…** with `restricted.pdf`: no password is asked. Choose **Save**: the
      file itself opens in Acrobat Reader with No Security.
- [ ] A signed file of your own: the question says its signatures will not be valid; after
      **Save as a copy**, Acrobat shows the copy's signature as invalid, the original's
      still valid.

## Protect

Make a plain file with `pdf-cli gen plain.pdf`, and a protected one with
`pdf-cli protect plain.pdf both.pdf --open-password user --permissions-password owner --printing low --changes comments`.

- [ ] Open `both.pdf` in Acrobat Reader: it asks for a password; `user` opens it.
      **File > Properties > Security** shows Password Security, 256-bit AES, printing at
      low resolution, commenting and form filling allowed, copying and page changes not.
- [ ] The same file opens with `user` in Edge, Firefox and Foxit, and not without it.
- [ ] **Protect…** on the start screen with `plain.pdf`: tick **Restrict printing, changes
      and copying**, permissions password `owner`, printing Not allowed, changes None,
      copying off. **Save as a copy**: in Acrobat Reader the copy opens without a password
      and can't be printed or have its text copied; **File > Properties > Security** lists
      exactly that.
- [ ] With `plain.pdf` open in Lectrix, **File > Protect…** with a password to open made of
      letters outside ASCII (`пароль`), then Ctrl+S: Acrobat Reader opens the file with
      that password.
- [ ] A signed file of your own, protected as a copy: the question says its signatures will
      not be valid; Acrobat shows the copy's signature as invalid, the original's still
      valid.

## Document properties

- [ ] Ctrl+D on a book from the local corpus: the folder, size, version, title, author,
      dates and producer match Acrobat Reader's **File > Properties > Description**, and
      the fonts match its **Fonts** tab (embedded or not, subset or not).
- [ ] Change the title and author, OK, Ctrl+S: Acrobat Reader's Description shows them,
      and so does File Explorer's Details pane for the file (which reads the XMP).
- [ ] The same on a PDF/A file opened ready to edit: Acrobat still says it claims PDF/A,
      and its Preflight finds the title and author in agreement with the XMP.
- [ ] A book with a long title or many keywords: the field is as tall as its text, which
      wraps; typing or deleting a line's worth grows or shrinks it, and Enter still
      confirms.

## Compress

Make the sample with `pdf-cli gen-images images.pdf` (it lists the kinds of images in it),
and run `python tests/interop/run.py compress`, which writes each preset's result to
`target/test-output/interop/compress/` (`lossless.pdf`, `balanced.pdf`, `smallest.pdf`,
`jpeg2000.pdf`, `grey.pdf`, `bw.pdf`).

- [ ] Open `images.pdf` and `lossless.pdf` side by side in Acrobat Reader: every page looks
      the same, the red ellipse (an image mask) and the soft-edged square (a soft mask)
      included. The same in Edge, Firefox and Foxit.
- [ ] `balanced.pdf` and `jpeg2000.pdf` in all four readers: every picture shows, in its
      colours (the CMYK one on page 3 too, not inverted), the stamp on page 3 and the
      tiled pattern beside it included. Print page 3 from Acrobat Reader.
- [ ] In Acrobat Pro, if you have it: **File > Save as Other > Reduced Size PDF** on
      `images.pdf`, and compare its size with `balanced.pdf`'s, and the two at 400%.
- [ ] **Compress…** on the start screen with a book of your own (a large one from the
      local corpus): the sizes, the preset, Compress; the progress counts the pages, then
      the images. The result's preview at 400% shows the same page before and after.
      **Save as a copy**: it opens in a tab, and in Acrobat Reader.
- [ ] A file with form fields of your own, compressed with **Subset embedded fonts**:
      typing new text in a field in Acrobat Reader shows every character.
- [ ] A signed file of your own: the dialog says its signatures will not be valid; Acrobat
      shows the copy's signature as invalid, the original's still valid.

## Compare

Make the two versions with `pdf-cli gen-text` as `tests/e2e/specs/compare.test.mjs` does, or
take two versions of a document of your own, and compare them in Lectrix.

- [ ] Save the first document with the differences marked, and open the copy in Acrobat
      Reader, Edge, Firefox and Foxit: each difference is highlighted in its colour (a
      sticky note where text was inserted), its comment says what the other document has
      there, and the comments list shows them. Print a page from Acrobat Reader.
- [ ] The same for the second document; the documents compared are unchanged.
- [ ] Save the report and open it in Acrobat Reader: the summary, the table in its groups,
      text in other scripts (Cyrillic, CJK) readable.
- [ ] Two versions of a long document of your own: the differences FineReader finds, if you
      have it, are the ones Lectrix finds; scrolling one pane keeps the other on the same
      passage across pages added or removed.
- [ ] A scanned document and a copy with one page changed: compared as images, the changed
      area is marked.

## Create PDF

Copy the pictures in `crates/pdf-core/tests/fixtures/pictures/` somewhere, and add photos
of your own: phone photos taken upright, sideways and upside down, a screenshot, a scanned
multi-page TIFF, a CMYK JPEG if you have one.

- [ ] **Create PDF** on the start screen, then **Add files**: every picture shows as a page,
      upright, each TIFF page as a page of its own. A WebP or HEIC file is refused by name.
- [ ] Hide the files at the left and the settings at the right with the buttons at the ends
      of the toolbar's row, and with F4; drag their edges. Close Lectrix and open the view
      again: they are as you left them. **Create** is at the end of the toolbar, also in a
      narrow window, where it wraps. **Combine files** has the same panes, as you left them
      here; Compare's pane and Prepare form's Fields pane hide and come back the same way.
- [ ] The settings in both themes, with a picture and an e-book in the list: nothing is cut
      off at the pane's narrowest. The button at the top of the Files panel
      reverses the files and their pages.
- [ ] Create with **Same as picture**, save, and open the file in Acrobat Reader, Edge,
      Firefox and Foxit: every page upright, the size Acrobat's **Create PDF** gives the
      same picture, the colours the same (the CMYK one not inverted), transparent PNGs
      transparent. Print a page from Acrobat Reader.
- [ ] **Fit on paper** with A4 and Medium margins: landscape pictures on landscape pages,
      each centred within the margins. Turn a page in Acrobat: it turns from upright.
- [ ] **Custom size** 100 × 150 mm (4 × 6 in): Acrobat's Document Properties gives the
      page that size, turned to each picture; a side of 10 mm is refused with the limits.
- [ ] **Balanced** and **Compact** with a folder of phone photos: each file smaller than the
      last, the photos still sharp enough to read at 100%.
- [ ] A labelled PDF (roman front matter) and pictures after it: the pictures' pages go on
      with its numbering in Acrobat's page box; the PDF's bookmarks are there, nested under
      its name, and the pictures have none.
- [ ] Drop pictures on the window: a note offers **Create PDF**, which opens the view with
      them. Drop them on the Create view: they are added.
- [ ] Drop two photos and an EPUB book on **Combine files** among PDFs: they are added, the
      book's pages counted as it is read, and the settings say to use Create PDF for their
      pages' options. Combine: the Save dialog starts in the photos' folder, the photos are
      pages their own size with no bookmark of their own, the book's bookmarks are there.
- [ ] **One PDF per file**: a tab for each file, named after it; the Save dialog starts in
      its folder.
- [ ] Add an EPUB, an FB2 and a MOBI book of your own, one of them in Russian: each opens on
      its cover, the text is justified, words are divided where they should be, and italics,
      tables and pictures are as in the book. No picture crosses the margins.
- [ ] Create a PDF of one book and open it in Acrobat Reader, Edge, Firefox and Foxit: the
      bookmarks are the book's contents and lead to their chapters; a note's number leads to
      the note and back; a web address opens the browser; text can be searched and copied.
      Document Properties shows the book's title and author.
- [ ] Pick another **Text size**: nothing changes until **Lay out again**. Remove a page of
      the book and pick another size: the pane says the page will come back. **Create** then
      asks which pages to use.
- [ ] A book bought from a shop with protection, and an `.azw3`, are refused with a message
      that says why. An EPUB dropped on the window offers **Create PDF**.
- [ ] **Insert pages from file** with an e-book: the dialog asks for its pages' size, and the
      book's links still work inside the document. Undo takes it out in one step.

## Print

On a paper printer of your own, with a document whose pages are not all alike (a book with
roman front matter and a landscape table, or `pdf-cli merge mixed.pdf a.pdf --pages
"1:1-2,1:3@90,1:4@270"` from a generated `a.pdf`):

- [ ] **File > Print…** and Ctrl+P open the dialog, with your printers, the default one
      marked. The preview's sheets match the pages asked for: "ii-1" by label, "5-3"
      backwards, odd pages only.
- [ ] **Print**, fitted, as the pages are: every page is on paper upright, the turned ones
      included, inside the printer's margins, and the text is sharp (600 dpi).
- [ ] **Actual size** with a form or a drawing of known size: a measured line is as long
      on paper as the document says.
- [ ] Two copies on both sides, collated, of three pages: the second copy starts on a sheet
      of its own.
- [ ] **Printer settings…**: the driver's dialog opens over Lectrix; a paper or quality
      chosen there is what prints, and the dialog's Paper follows it.
- [ ] A document with a highlight and a sticky note: they print with **Annotations** on,
      the note's icon too, and not with it off. **In greys** prints no colour.
- [ ] A file made with `pdf-cli gen restricted.pdf --owner-password owner --allow copy`:
      Ctrl+P says it doesn't allow printing. With `--allow print`: it prints, and the
      dialog says 150 dpi.
- [ ] On Linux or macOS: the printers are listed and a page prints through CUPS, on both
      sides where the printer can.

## Export as images

- [ ] On the start screen, choose **Export as images** and pick a PDF: it opens in a tab and
      the dialog is there, for all its pages. Drag a recent file onto the card: the same,
      for that file; for a file open already, in its tab.
With a document of a few pages with annotations and page labels (a book with roman front
matter):

- [ ] **File > Export > Pages as images…**: the preview shows the page as the viewer does;
      **Actual pixels** at 72 and at 300 dpi shows the difference. JPEG at quality 20 shows
      soft edges in the preview.
- [ ] Export all pages as PNG at 300 dpi, named by page label: the files are in the folder
      chosen, named after the name given ("book-iv.png"), and **Open file location** shows
      them. They open in Windows Photos (or Preview, or an image viewer on Linux), a
      browser and GIMP, at the size the dpi says when printed.
- [ ] The same as JPEG and as TIFF (LZW and ZIP): each opens in a browser (JPEG) or an
      image viewer, and in GIMP.
- [ ] TIFF, black and white, all pages in one file: Windows Photos or a fax viewer shows
      every page, black on white.
- [ ] Export the same pages again: Lectrix asks about the files there; **Keep them** writes
      nothing, **Replace** writes them anew.
- [ ] A page's right-click menu, and Organize pages with pages selected: the dialog starts
      with that page, or those pages.
- [ ] Compare a page exported at 300 dpi with Acrobat's **Export a PDF > Image** at 300
      dpi: same size in pixels, the same look.
- [ ] **File > Export > Images in the document…** on a magazine or brochure with photos,
      logos with transparency and a CMYK picture (from InDesign or Acrobat): the dialog's
      thumbnails show each picture once; exported, the JPEGs open in Windows Photos, a
      browser and GIMP with the colours the document shows (CMYK ones too, in Photoshop or
      GIMP), and the PNGs keep their transparency (a logo on a checkerboard in GIMP).
- [ ] The same on a scanned book (FineReader's or the Internet Archive's): the page images
      come out at their size, the text layers sharp; **Leave out images smaller than**
      drops icons and rules. Compare with Acrobat's **Export a PDF > Image > Export all
      images**: the same pictures, as many.
- [ ] **Copy page as image** from a page's right-click menu, then paste: into Word or
      LibreOffice Writer, Paint (or GIMP), a browser's chat app and a Telegram message.
      The page shows, its annotations on it, sharp at 150 dpi; the notification names the
      page by its label.
- [ ] Settings > Reading > Copy page as image at 600 dpi: a Letter page pastes at 5,100 ×
      6,600 pixels; a poster-size page says it was copied at a lower resolution.
- [ ] Edit > Copy page as image copies the current page; in Organize pages, the one page
      selected (disabled with two selected).
- [ ] On Linux, X11 and Wayland: the page pastes into GIMP and LibreOffice, also after
      Lectrix is closed if a clipboard manager runs.
- [ ] **Edit > Take a snapshot** (lined up with Edit's other items) and the page's
      right-click menu pick the Snapshot tool; the annotation toolbar has no button for it. Drag over
      a chart or a paragraph: the rest of the view, other pages too, dims around the area,
      in both themes, and the handles show whole. Adjust the area with its
      handles and move it; **Copy as image** and Ctrl+C paste just that area into Word,
      Paint and a chat app, sharp, annotations on it. On a page turned with View > Rotate,
      the pasted image is turned as the page shows.
- [ ] **Save as image…** from its bar and from the right-click menu: the dialog says
      "Save an area of …", previews the area, and the file saved is the area alone.
- [ ] Snapshot works in a document that forbids changes or is open for reading only; Esc
      lets the area go, a second Esc picks Select; another tool lets the area go.

## Forms

Make the sample form with `pdf-cli gen-form form.pdf`, and have two real forms at hand: the
IRS W-9 or 1040 (irs.gov), a Russian or Polish form, and a hybrid XFA form if one comes
your way (a government form made in LiveCycle Designer).

- [ ] Fill in every field of `form.pdf` with the mouse: the editor shows over a text field
      in its colours, a checkbox and a radio button switch at once, the dropdown's list and
      the list box's items show. The page then shows what was typed, in the field's font.
- [ ] Fill it in again with the keyboard only: Tab and Shift+Tab go through the fields in
      order and on to page 2 (the address, then the city); Space switches a checkbox; the
      arrows move between the colours; Enter sends a line, Ctrl+Enter the notes; Esc puts a
      field back.
- [ ] Type Polish, Vietnamese, Cyrillic, Greek and Chinese text into the name field: each
      shows on the page; Arabic or Hebrew text says it can't be written.
- [ ] Undo and Redo each change; **Edit > Clear form** puts the defaults back (Green,
      France), the locked field keeps "Fixed value".
- [ ] **View > Highlight form fields** and Settings > Forms and signatures switch the tint
      together; the city field is outlined in red; a field's tooltip shows on the pointer.
- [ ] Save, and open the filled form in Acrobat Reader, Edge, Firefox and Foxit: every value
      shows as Lectrix drew it, prints, and can be changed there. Acrobat closes it without
      asking to save (asking would mean it redrew the fields).
- [ ] Fill in the W-9 or 1040 and the Russian or Polish form, save, and compare in Acrobat:
      the text sits in the fields as Acrobat's own does, in the form's font where it has
      the letters.
- [ ] A hybrid XFA form: the first change says the XFA version was taken out; Undo brings it
      back; saved, Acrobat shows what was filled in. **Debug > Dynamic XFA form** shows the
      banner, and its cross hides it.
- [ ] A form whose security forbids filling in says so and points to Unlock; a PDF/A form
      asks to Enable editing first.

Scripts: make the sample with `pdf-cli gen-form --scripts scripts.pdf`.

- [ ] Type `1234.5` into A and `10` into B: they show as `1,234.50` and `10.00` once left,
      and page 2's Total shows `1,244.50` and Twice A `2469`. A letter typed into A types
      nothing. Undo takes the fill and the totals back in one step.
- [ ] Type `150` into "0 to 100": a message from the form says why, with the document's
      name under its heading, and the field shows its value as it was. Type `31/02/2026`
      into Date: refused the same way. Clearing A is allowed.
- [ ] Point at Date: a calendar button shows at its right; pick a day, and the field shows
      it as dd/mm/yyyy. Alt+Down in the field opens the calendar too.
- [ ] Tick "Show extra": the Extra field appears; untick it: it goes.
- [ ] The buttons: press sets Note to "Pressed"; reset clears A; hang does nothing and the
      app stays responsive; mail says once that Lectrix doesn't let forms send email; link
      asks whether to open example.com, and Open opens it in the browser; print opens the
      Print dialog.
- [ ] Scroll to page 2: Opened shows "yes".
- [ ] Turn off **Settings > Forms and signatures > Run scripts in forms**: A takes letters,
      the totals stay, press says scripts are off and its tooltip says so; reset still works.
- [ ] Save the filled sample and open it in Acrobat Reader, Edge, Firefox and Foxit: A shows
      `1,234.50` and Total `1,244.50` there too, and Acrobat closes it without asking to
      save.
- [ ] **Debug > Form scripts** shows each dialog (a message, a question with a checkbox, a
      web page), and **Debug > Notifications > Form script asked for what Lectrix refuses**
      the notice.

Prepare form: open a blank PDF (or `pdf-cli gen-text blank.pdf --page "Form"`).

- [ ] **Document > Prepare form**, and the start screen's **Prepare form** card: the bar
      shows under the view bar, the Fields pane at the right, the side panes and the
      annotation tools go. Esc picks Select, then lets go of the fields picked, then leaves.
- [ ] With each field tool, click once on the page and drag once: a box asks for the name;
      type one and press Enter. A checkbox or radio button dragged is square. Double-click a
      tool: it stays picked for several fields.
- [ ] Make two radio buttons named alike: the Fields pane lists one group of two buttons.
- [ ] Pick fields by click, Ctrl+click and a frame; move them with the pointer and the arrow
      keys (Shift: further); resize one by its handles; Align, Size, Delete. Undo and Redo
      each step.
- [ ] Ctrl+C, Ctrl+V and Ctrl+X; copy fields, then paste them into another document in a
      second window, and into Notepad (their names); copy text elsewhere, then Ctrl+V in
      Prepare form says there are no fields on the clipboard (**Debug > Notifications > No
      fields to paste**). **Duplicate on other pages** onto pages 2-3 of a longer
      document (once out of the mode, what is typed in one shows in all); **Create multiple
      copies** two rows by three columns.
- [ ] In the Fields pane, sort by name and by Tab order; drag a field up the order, move one
      with Alt+Shift+Up; set the Tab order by columns. Out of the mode, Tab goes in that order.
- [ ] Change each property of a text field, a checkbox, a dropdown (add three items, make
      one the default, move one up) and a button (a label, a Go to a page action): the page
      shows each change at once.
- [ ] Rename a field to `Address.City`: the tree shows the group. Rename a text field to a
      checkbox's name: refused, saying to give it another name.
- [ ] Formats, checks and calculations: three text fields Price, Qty and Total, and a
      fourth, Code. Give Price a number format in euros after the number, with a space,
      decimal commas, negative in red; Qty a range from 1 to 10; Total the product of Price
      and Qty; Code a mask `999-AAA`; a fifth field a date `dd.mm.yyyy`, a sixth a percentage,
      a seventh the formula `Total * 2`. Each example under Format shows the format. The
      Fields pane's calculation order lists Total, then the seventh; drag to swap them. Rename
      Qty: Total's list shows the new name.
- [ ] **Done**, then fill in: Price `1234,5` shows `1.234,50 €`, Qty `11` is refused with
      the form's message, Qty `3` makes Total `3703.5`, `-1` in Price shows red, `123abc` in
      Code becomes `123-abc`, the date field has its calendar. Save, open in Acrobat: its
      Properties show each field's Format, Validate and Calculate tabs as set in Lectrix
      (the formula as simplified field notation), **Edit Fields > Set Field Calculation
      Order** shows the same order, and filling in there works the same. Edge and Firefox
      show the calculated values; a form made in Acrobat with each format shows its settings
      in Lectrix's properties.
- [ ] **Done**, then fill in each field, save, and open the file in Acrobat: Prepare Form
      there lists every field with the same names, kinds and properties; each fills in, the
      button goes to its page, and Acrobat closes the file without asking to save. Edge,
      Firefox and Foxit fill them in too.
- [ ] Find fields: `pdf-cli forms gen-flat flat.pdf`, then **Prepare form** on it: the bar
      shows "Finding fields…" and a notice says 26 fields were added; each sits on
      its line, box or cell, named after its label (the table’s cells DescriptionRow1…, the
      radio group Contact by with Email, Phone and Post), and page 2 has none. Undo takes
      them all away; **Find fields** finds them again; Stop (or Esc) while it looks adds
      nothing. On a document of prose, **Find fields** says it found none (**Debug >
      Notifications > Fields found** and **No fields found** show both notices). Save and
      open in Acrobat: the found fields fill in there. Then, on a real form without fields
      (a printed form saved as PDF from Word), compare with Acrobat's **Prepare Form**.
- [ ] Open a form made in Acrobat, move one of its checkboxes and change a text field's font
      size: saved, Acrobat shows everything else as it was.
- [ ] A document whose security forbids changes: the bar says so, with Unlock, and a field
      tool says it can't change the form (**Debug > Notifications > Changing a form not
      allowed** shows that notice); a PDF/A file asks to enable editing first.
- [ ] Form data: fill in `form.pdf`, **File > Export > Form data…** as FDF, then again as
      XFDF; a notice says how many values were written. **Edit > Clear form**, then **File >
      Import form data…** with the FDF: every field shows its value again, the locked field
      included, and one Undo clears them all. The same with the XFDF. In Acrobat, **Prepare
      Form > More > Import Data** of Lectrix's FDF and XFDF fills the form the same, and an
      FDF and an XFDF Acrobat exports (**More > Export Data**) import into Lectrix. A text
      file or a PDF picked to import says it isn't form data (**Debug > Notifications >
      Form data imported**, **Form data for another form**, **File that isn’t form data**
      and **Form data exported** show these notices).
- [ ] Flattened copy: with `form.pdf` filled in and a sticky note added, **File > Export >
      Flattened copy…** asks Fields only or Fields and annotations (**Debug > Notifications
      > Flattened copy: what to draw in**, **Flattened copy saved** and **Nothing to
      flatten** show the question and notices). Fields only: the copy opens in a new tab, looks as the form
      did, and has no fields to fill; the note is still a note. Print preview of both match.
      Fields and annotations: the note is drawn in, its pop-up gone. A field set to
      "visible but doesn't print" in Prepare form is not in the copy. `form.pdf` stays
      unchanged (no unsaved changes). Open the copy in Acrobat, Edge, Firefox and Foxit:
      it looks the same, nothing can be filled in, and Acrobat closes it without asking to
      save. A document without fields or annotations says it has nothing to flatten.
- [ ] Fill & Sign: `pdf-cli forms gen-flat flat.pdf`, then **Document > Fill & Sign** (and
      the start screen's **Fill & Sign** card): the bar shows with Add text picked. Click on
      a labelled line and type two lines; click the date tool on another line; click a
      checkbox's square with Check mark, and a box-per-letter row with Add text and type
      letters (one to a box); put a cross, a dot, a line dragged and an oval anywhere.
      Change the colour and size of one, move it with the mouse and the arrow keys, resize
      it by a corner, double-click text to change it, delete one and undo. **Sign > Add
      signature…**: type a name (each installed handwriting font shows it), draw one, and
      take one from a phone photo of a signature on paper (its paper goes transparent);
      place each, and initials too. With Keep for next time ticked they are there after a
      restart; Remove forgets them. Save; open in Acrobat: everything shows where it was,
      and Acrobat's **Fill & Sign** can move, resize, edit and delete Lectrix's text, marks
      and signatures as its own (note any it can't, a drawn signature above all), also in
      a copy saved before the signature was placed (its items in Acrobat's Fill & Sign
      layer, which Acrobat's **Layers** pane doesn't list), and
      closes the file without asking to save. Edge, Firefox and Foxit show and print it
      all. Then the other way: fill and sign a file in Acrobat's Fill & Sign, open it in
      Lectrix's: every item is listed (its count in the bar) and can be moved, retyped,
      recoloured and deleted, and Acrobat still opens it fine. A document whose security
      forbids changes: the bar says so, with Unlock (**Debug > Notifications > Fill & Sign
      not allowed** and **Characters Fill & Sign can’t write** show the notices). On a page
      turned with `/Rotate`, text and signatures stand upright as the page is shown.
- [ ] Fill & Sign, turning, copying and fitting: on a scanned or printed form with
      underlined blanks but no fields (and on `flat.pdf`), click just above a line with
      Add text: the text sits on the line, starting where you clicked. In a found field,
      type past its width: the text gets smaller down to 6 pt, then runs on. Pick each
      date form from the date tool's menu and place it; **Settings > Forms and
      signatures > Date in Fill & Sign** shows the last one picked, and a restart keeps it. Turn a text, a
      check mark and a signature by the round handle above them (Shift steps by 15°) and
      by **Rotate 90°** in the bar and the context menu; move, resize and retype a turned
      text, and undo each step. Select several items, Ctrl+C and Ctrl+V: the copies land
      a little lower right; paste into another document and onto a page with `/Rotate 90`;
      Ctrl+X removes them. Save; in Acrobat the turned items show turned, and its Fill &
      Sign moves and deletes them (note whether it can resize or retype them). On Linux and
      macOS, with a handwriting font installed (Purisa, URW Chancery L; Apple Chancery on
      macOS), **Add signature… > Type** offers it, and a PDF using a non-embedded font such
      as Arial or a CJK font shows it in an installed font.
- [ ] Fill & Sign, fonts, dragging and turning: with text picked, the font box shows its
      font; open its list: each font shows in itself, Helvetica, Times and Courier first,
      then the fonts picked lately, then every installed font; type part of a name to
      narrow the list, Enter takes it, Esc puts the name back. Place text in Times and in
      an installed font (Georgia, Segoe UI), retype it and save: in Acrobat, Edge, Firefox
      and Foxit it shows in those fonts, and Acrobat's Fill & Sign can still edit it. Drag a
      text, a mark and a signature, resize one by a corner and turn one by its handle: what
      they draw moves, grows and turns with the outline (no copy left behind), and the
      turning handle's cursor is a sharp round arrow at 150% scaling. **Rotate 90°
      counter-clockwise** and **clockwise** in the bar turn the items picked with a short
      eased turn (at once with reduced motion). Smaller and Larger show A−/A+ for text, a
      thinner or thicker stroke for lines and ovals, and shrink/expand arrows for marks
      and signatures. Add date's menu arrow sits in the date button, one control. Open the
      page's context menu, then click on the page with a tool: the menu closes as the item
      is placed.

## Full screen

- [ ] With a document open, press F11: the title bar, the view bar and the side panes slide
      out of the window at once, smoothly also the first time after starting Lectrix, with
      the pages under them and no gap where a bar was; the window then fills the screen,
      taskbar included. The toolbar floats with the page and zoom controls in it, and a
      notification says how to leave (the first time only). F11 again: the bars and panes
      slide back in over the pages, smoothly, the window returns to where it was, and that
      notification is gone. The same from a maximized window, which is maximized again
      afterwards.
- [ ] Rest the pointer at the left edge of the screen, then at the right: that side's pane
      slides over the pages, which do not move, and goes a moment after the pointer has
      left it. Drag the pages' scrollbar up and down: the right pane does not come during
      the drag.
- [ ] Hold Alt: both panes show, and the toolbar when Settings show it only near its edge.
      Let go: they go. No system menu opens, and the next key pressed does what it does.
      Alt+Left still goes back, Alt+Tab switches away and coming back shows no pane left
      behind, and Alt+F4 closes Lectrix.
- [ ] With the Highlight tool, hold Alt and drag on the page: an area highlight is drawn,
      and panes that had come go as the drag starts.
- [ ] With a second monitor beside the screen: moving the pointer across to it brings no
      pane.
- [ ] Close Lectrix in full screen (Alt+F4) and start it again: a window as before full
      screen, not one the size of the screen.
- [ ] With the toolbar docked (as it starts; Settings > Toolbars): full screen floats it,
      and leaving docks it again. The same with it docked at the left or the right of the
      pages: the bar there slides away with the others and comes back.
- [ ] Settings > Toolbars > When it floats > Edge of the window: Left, then full screen. The
      toolbar is at the left of the screen with everything stacked: the page controls (the position in small
      text under the page box), the zoom controls, the tools. The zoom level's menu, the
      page display's and the visual adjustments open to its right, over the pages. The
      same at the right, where they open to its left and the toolbar keeps clear of the
      pages' scrollbar.

## Presentation

- [ ] Open a slide deck saved as PDF and a portrait document. From page 3 of each, press F5:
      the screen goes black and then shows page 3 alone, as large as fits, sharp, in the
      middle; taskbar and title bar are gone. Arrows, Space, Page Down and a click turn
      pages at once (no blank or blurry page); a right click and Backspace go back.
- [ ] Turn the mouse wheel one notch at a time: one page each. Swipe two fingers on a
      touchpad, up and down: one page per swipe, even a long one. On a touchscreen, swipe
      left and right.
- [ ] Type 7 and press Enter: page 7. Press B, then any arrow: black, then the same page.
      W, then Esc: white, then the same page, and the presentation goes on.
- [ ] Move the mouse: the pointer and a bar in the middle of the bottom show, and go after a few
      seconds at rest. Its buttons turn pages and End presentation ends it. Press Tab:
      the bar shows with its first button focused, and Tab keeps going round its buttons.
- [ ] A document with links (a contents page): the hand shows over a link, and a click
      goes to its page, still presenting. A web link opens in the browser.
- [ ] Press Esc: the window comes back as it was (maximized or not), at the page reached.
      From full screen (F11, then F5), Esc leaves full screen on. Alt+F4 while presenting
      closes Lectrix.
- [ ] A deck exported from PowerPoint with transitions (or a Beamer deck with
      `\transwipe`, `\transdissolve` and `\transduration`): each page comes with its
      transition, smoothly, for about as long as in Acrobat; pressing a key during one goes
      on at once. A page with a set time turns by itself, and not while the screen is
      blank. Settings > Reading > Presentation: turning transitions off, then timing off,
      stops each. With Windows' animations off, pages change at once.
- [ ] With visual adjustments on (dark, sepia), F5: the pages look as in the viewer.
- [ ] With a projector or second monitor connected, F5: the pages fill the other screen,
      and this one shows the presenter view, with the page, the next page, the timer and
      the time. A page with a sticky note shows its text under Notes. Keys turn pages in
      either window; a click on the other screen turns too. Black screen and White screen
      blank the other screen only. Swap screens: the two change places; Esc then brings the
      window back to its own screen, as it was before (maximized, or a window). Alt+F4 on
      the pages' screen ends the presentation. With the setting off, F5 presents on this
      screen alone. Try a second screen at another scale (100% beside 150%): both sharp.

## Visual adjustments

- [ ] In a document with photographs and highlights, open Visual adjustments (the button
      after the page display) and turn on Invert colours: the pages and their thumbnails
      turn dark with light text, highlights keep their colour, and the rest of the window
      is as it was. Select text, search, and type a text box: all show on the dark page.
- [ ] Move Brightness and Contrast, turn on Greyscale: the pages follow at once. The tab
      shows no unsaved changes, and the file opens unchanged in Acrobat.
- [ ] Move Sepia in a document with photographs: the paper takes the tone of old paper,
      the more the further; the text stays black and the photographs keep their colours,
      warmed. With Invert colours on too, the paper stays dark and the light text is warm.
      Scroll quickly with Sepia on: as smooth as without.
- [ ] Settings > Appearance > Visual adjustments: move Sepia and turn on Greyscale. Every
      open document follows, in every window, and so does a file opened next. Adjust one
      document in its own panel: it keeps that when Settings change again, and Reset in
      its panel puts it back to what Settings say. Reset in Settings: the documents are as
      their files have them, except any still adjusted by itself.
- [ ] Settings > Appearance > Extra in the dark theme: move Sepia and turn on Invert colours, in
      the light theme: nothing changes. Switch to the dark theme (and, with System, turn on
      Windows' dark mode): every document that follows Settings turns dark and warm at
      once, in every window, its thumbnails too; one adjusted by itself stays as it was.
      Back to the light theme: the pages are as they were.
- [ ] With a state file from 1.1 (a file left inverted there, and one never adjusted): the
      first opens inverted, the second follows Settings.
- [ ] Scroll a long document quickly with adjustments on: as smooth as without.
- [ ] Close Lectrix and open the file again: adjusted as it was; another file is not.

## Settings

- [ ] Go through every group in both themes: names, notes and controls line up, nothing is
      cut off, and the page's name stays put as the settings scroll. Make the window as
      small as it gets: controls go under their names, the toolbar's pictures two by two,
      the sample page goes, and nothing scrolls sideways.
- [ ] Settings > Toolbars: each of the four pictures looks like the window once it is picked,
      in both themes.
- [ ] Search settings: a word from a note ("glare"), one of a website ("JSTOR") and a
      command ("rotate") each lead to the right place, which is tinted for a moment.

## Shapes and the pen's smoothing

- [ ] With the Shapes tool (S; click its button again for the shapes), draw a line, an
      arrow, a rectangle and an ellipse, and each again with Shift held (45° steps, a
      square, a circle). Each looks the same while dragged and once let go; Esc during a
      drag drops it.
- [ ] Save, and open the file in Acrobat, Edge and Firefox: every shape shows as drawn,
      the rectangle's corners and the arrow's head where they were drawn, and Acrobat lists
      each as a drawing (pencil) that can be recoloured and deleted.
- [ ] In the pen's panel (click the Pen button once it is picked), turn Smoothing up to
      50% and write a word with the mouse, then with a stylus if one is at hand: the
      strokes are steadier than at Off, the dashed line shows the string, and each stroke
      ends where the pen was lifted.
- [ ] Select a drawing and change its width on the slider: one undo step puts it back.

## Pages turned on screen

- [ ] In a scan with a page that lies on its side, go to that page and press Rotate
      current page clockwise in the Pages panel: the page and its thumbnail turn, the
      other pages stay, and the tab shows no unsaved changes. Select text on the turned
      page, follow a link, search for a word and make a highlight: each is where the
      pointer is, and the highlight is on the text.
- [ ] On that turned page, type a text box, place a note and Alt-drag an area highlight:
      the box is typed upright as you see the page and grows downwards, and the note's
      icon is below and right of the click (lying on its side with the page). Save, and
      open the file in Acrobat Reader: the page is as the file has it, the box's text
      runs the way the scan's text does, and the note's icon is upright. Double-click the
      box in Lectrix with the page turned back: its editor lies as its text does.
- [ ] Turn another page from its thumbnail's menu, then choose View > Rotate view
      clockwise: every page turns, the two turned pages a quarter further than the rest.
- [ ] Close Lectrix and open the file again: the pages are turned as they were left. The
      file opens unchanged in Acrobat.
- [ ] Open a PDF/A file (the banner shows): its pages turn the same way.
- [ ] With a page turned, choose Document > Organize pages: the grid shows the pages as
      the file has them. Move the turned page to another place and go back to reading:
      it is still turned, in its new place.

## Tabs and windows

- [ ] With three documents open, drag a tab along the others: it follows the pointer, the
      others make way, and it stays where it is dropped.
- [ ] Open documents until the tabs no longer fit: the row stops before the + button and the
      window buttons, fading out at the end where tabs are hidden. The mouse wheel over it
      scrolls it sideways; the tab just opened, and a tab picked with Ctrl+Tab, scroll into
      view. Drag a tab against either end: the row scrolls, and the tab can be dropped there.
- [ ] Add a highlight, then drag that tab down onto the page and let go: a new window opens
      under the pointer with the document on the same page, still marked unsaved, and Undo
      takes the highlight back. The first window no longer has the tab.
- [ ] Drag the tab from the new window onto the first window (anywhere on it) and let go:
      it joins the first window's tabs and the emptied window closes.
- [ ] Drag a tab out to a second monitor, if there is one: the window opens there, its
      title bar reachable.
- [ ] With two windows, each with an unsaved document: the taskbar names each after its
      document. File > Exit asks in each window; Cancel in one keeps that window and the
      one Exit was picked in. Close one window with its own button: only that one closes.
- [ ] With two windows, double-click in Explorer a PDF that is open in the window behind:
      that window comes to the front with the tab shown.

## Digital signatures

- [ ] A PDF signed in Acrobat with a certificate from an authority (an invoice, a contract, a
      form from a public office): the banner names the signer Acrobat names, and the panel
      agrees with Acrobat's Signature panel on whether the document changed. Lectrix can say
      that the signer isn't confirmed where Acrobat trusts them through its own lists.
- [ ] Certify a document in Acrobat allowing nothing: Lectrix opens it for reading only, and
      the bar says why. **Edit anyway…**, add a highlight, save: both apps show the
      signature as broken.
- [ ] Certify one in Lectrix (**Certify the document** in the signing dialog) with each of the
      three choices: Acrobat's Signature panel names it a certification and says the same of
      what is allowed. With *Filling in forms and signing*, fill in a field in Acrobat and
      save: Lectrix says the document changed only as allowed.
- [ ] A form in which signing a field locks others (Acrobat: the field's properties, Signed >
      Mark as read-only): once signed, changing one of them in Lectrix asks first.
- [ ] Add a highlight in Lectrix to a document signed in Acrobat, and save: Acrobat still
      shows the signature as valid, with changes after it. **View signed version** shows the
      document without the highlight; saved as a copy, Acrobat shows no change in it.
- [ ] Trust a self-signed signer's certificate: the shield turns green, in a second window
      too, and still is after a restart. **Settings > Forms and signatures > Stop trusting**
      turns it back.
- [ ] The banner, the panel and the certificate dialog read well in both appearances, and in
      Narrator.
- [ ] Sign a contract of your own (**Document > Sign with certificate**, and the start
      screen's card): drag a box, **Create…** a certificate, add a reason, **Sign and
      save…**. The Save dialog offers the document's folder and "(name)-signed.pdf"; the
      unsigned file stays. Acrobat Reader and Foxit show the signature as the preview did,
      say the document was not changed since, and that the signer isn't trusted; once the
      certificate is trusted there (Signature properties > Show Signer's Certificate >
      Trust), Acrobat's banner turns green.
- [ ] The same with a certificate you were issued (a PFX or P12 file of an authority or a
      company), and with **My signature** in place of the name: Acrobat names you, and
      trusts the certificate if it trusts its issuer.
- [ ] On Windows, with a certificate on a smart card or a USB token: the dialog lists it while
      the card is in, without asking for anything; **Sign and save…** has Windows ask for
      the PIN, once, over Lectrix's window. Cancelled there, the dialog stays as it was and
      no file is written. Pulled out, the certificate leaves the list the next time the
      dialog opens.
- [ ] Sign a signed document again, in Lectrix and then in Acrobat: Acrobat's Signature
      panel shows every signature as valid, the first ones with the later ones after them.
      (Acrobat's scripting calls the first of two "invalid" while it says the document is
      intact, also for files pyHanko signed; its panel has the last word.)
- [ ] A form with a signature field, made in Acrobat or in Prepare form: with the Select
      tool a click on the field asks to sign in it. Then an **Invisible signature**: nothing
      shows on the pages, and the Signatures panel lists it.
- [ ] Sign on a page turned with `/Rotate`: the signature stands upright, in Acrobat too.
- [ ] A document signed with a certificate from an authority, online: the shield is grey for a
      moment, then green, and the panel says the certificate has not been withdrawn. After a
      restart with the network unplugged: yellow, "couldn't be looked up"; plugged in again,
      **Look it up again** turns it green. With **Ask issuers if a certificate was
      withdrawn** off, it is green and the panel says it was not looked up.
- [ ] Sign with a time server of your choice in **Settings > Forms and signatures** (many
      authorities publish the address of theirs): the panel says the time is confirmed by a time server,
      or by one that isn't trusted if Windows doesn't know it, and Acrobat's Signature panel
      says the signature is time stamped. With the network unplugged: a question offers
      **Try again**, **Sign without a time stamp** and **Cancel**, and no file is written.
- [ ] Behind a company's proxy, both of these too.

## Crash recovery

- [ ] Open a PDF, add a highlight, wait two and a half minutes, then end Lectrix in Task
      Manager (End task). Start Lectrix: it asks "Restore unsaved changes?" naming the file.
      Restore: the highlight is back and the tab shows unsaved changes. Save, and check the
      file in another reader.
- [ ] Same again, but answer "Not now": the question comes back at the next start. Then
      "Discard…" and confirm: it does not come back.
- [ ] Quit normally with "Don't save": the next start asks nothing.

## Notifications

The rules are in `docs/spec/notifications.md`; the **Debug** menu shows each kind.

- [ ] With both side panes open and the floating toolbar at the bottom, then at the right:
      notifications sit in the corner of the pages, clear of the panes and the toolbar. In
      split view, Organize pages, Combine files and Compare too.
- [ ] Rest the pointer on a notification: it stays. Move away: it goes a little later. An
      error with a button stays until it is closed.
- [ ] Show four or more: at most three are on screen, and none is cut off.
- [ ] Both appearances, over a white page and a dark one: edges, icons and text read well.
- [ ] Narrow a split pane: a banner's buttons go under its text, and nothing is cut off.

## Accessibility

- [ ] Turn on Narrator (Ctrl+Win+Enter). Tab through the window with a document open:
      each control is announced with a sensible name (tools, page box, zoom, pane buttons and panel tabs,
      bookmarks, annotation rows). On the page box and on a document's tab, Narrator also
      reads what their tooltips say (how to use the page box; the file's path). Turn
      Narrator off.
- [ ] Rest the pointer on a view bar button, an annotation tool and the window's Close
      button, then Tab to a panel tab: each shows Lectrix's own tooltip, with a tail
      pointing at the control, in both appearances. No tooltip is drawn by Windows.
- [ ] Focus rings, the selected tab, the active annotation tool and text fields are
      easy to see in Lectrix blue in both the light and the dark appearance.
