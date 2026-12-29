# Changelog

<!--
What changed in each version of Lectrix, written for the people who use it. Help > What's new
shows this file, and each GitHub release is written from it. How to write it (the sections,
the wording, translations): docs/releasing.md, "The changelog".
-->

## Unreleased

Check who signed a PDF, and sign or certify your own with a digital certificate; find any setting in a tidier Settings window, see your place in the bookmarks as you read, and get clearer notifications.

### Start screen

- A **Sign with certificate** card signs a PDF with your digital certificate, straight from the start screen.
- In the list of recent files, a new button on each file opens its location.
- Changed: After an update, the note beside Lectrix's name sums up what the new version brings. Click anywhere on it to see all the changes.
- Changed: Names and folders in the list of recent files use the whole width of the row, and make way for the buttons only under the pointer.
- Changed: In the list of recent files, a pinned file has a small star on its icon.
- Changed: In the grid of recent files, the previews fade out at the top and bottom as you scroll.
- Fixed: In the grid of recent files, the shadow of the file under the pointer was cut off at the edges.

### Bookmarks

- The **Bookmarks** panel keeps up with you: as you scroll into the next chapter or section, its bookmark is selected.
- Changed: A long bookmark title stays on its lines while you rename it, instead of becoming one line.

### Digital signatures

- Open a signed PDF, and Lectrix tells you who signed it and whether it has changed since.
- Lectrix asks the issuer of a signer's certificate whether it has been withdrawn, and says so if it has. To keep Lectrix from asking, turn off **Settings > Forms and signatures > Ask issuers if a certificate was withdrawn**.
- The new **Signatures** panel shows each signature's signer, time and reason, and what was changed after it. Click a change to go to its page.
- **View signed version** opens the document exactly as it was signed.
- **Document > Sign with certificate** signs a PDF digitally, so anyone can check that it is yours and hasn't changed since. Drag a box where the signature goes, click a signature field, or keep the signature invisible.
- Sign with a certificate file (.pfx or .p12), or create a certificate of your own in Lectrix.
- On Windows, sign with the certificates Windows keeps too, including those on a smart card or a USB token. Windows asks for the PIN.
- **Certify the document** when you sign it, and choose what others may do afterwards: nothing, fill in forms and sign, or comment as well.
- Choose how your signature looks: your name or your handwritten signature, with or without the date, reason and location.
- A time server can confirm when you signed, so your signature stays valid once your certificate expires. Lectrix uses the one your certificate names, or the one you enter in **Settings > Forms and signatures**.
- The signed PDF is saved beside the original, which stays as it was. Signing a PDF again keeps the earlier signatures valid.
- Trust a signer's certificate yourself, once you have compared its fingerprint with them. **Settings > Forms and signatures** lists the ones you trust.
- Changed: Lectrix keeps to what the signers of a document allow. It asks before a change that would break a signature, and opens a document certified against all changes for reading only.

### Settings

- The new **Search settings** field finds any setting or keyboard shortcut, and takes you to it.
- A small sample page in **Settings > Appearance** shows what brightness, contrast, sepia, inverted colours and greyscale do, as you change them.
- In **Settings > Toolbars**, pick the place of the annotation toolbar from pictures.
- In **Settings > Shortcuts**, buttons over the list take you to a group of commands, and stay in view as you scroll.
- Changed: The Settings window is larger and tidier, with settings in clear groups, shorter descriptions, and tick boxes for things you choose several of. **Viewing** is now **Reading** and **Look up**, and forms and signatures share a page.
- Fixed: Hints inside empty fields were too pale to read easily, here and in the rest of Lectrix.

### Installation and updates

- Changed: With a document open, the notification after an update sums up what the new version brings too.

### General

- **Help > Report a bug** and **Help > Suggestions and discussions** open Lectrix's pages on GitHub, where you can report a problem, suggest a feature or start a discussion.
- Changed: Notifications are shorter and easier to read, and each shows at a glance whether something is done, isn't allowed or went wrong. They keep to the corner of the page, clear of the side panes and the toolbar.
- Changed: A notification stays while the pointer is on it, longer texts stay longer, and an error that offers a way out stays until you close it.
- Changed: **Undo** is a button in the notification after deleting pages, repairing annotations, finding form fields or importing form data.
- Changed: The bars over a document look the same everywhere, and a yellow or red one marks what needs your attention.
- Changed: When several documents have unsaved or recovered changes, Lectrix lists them, each on a line of its own. Discarding recovered changes is marked in red, as it can't be undone.

## 1.7.0

Make a PDF of your photos, scans, screenshots and e-books with Create PDF, and split documents, crop, replace and add blank pages in Organize pages.

### Start screen

- A **Create PDF** card makes a PDF of pictures, e-books and PDFs. Drag a file from **Recent files** onto it to start with that file.
- An **Export as images** card saves a PDF's pages as PNG, JPEG or TIFF pictures, straight from the start screen.
- Changed: The cards say what each tool is for: **Create PDF** turns pictures and e-books into a PDF, **Combine files** merges files into one PDF, and **Organize pages** reorders, splits and replaces pages.

### Viewer and tabs

- Fixed: The search field sits evenly inside the find bar, with the same space on every side.

### Annotations

- Right-click the **Pen** or **Shapes** button to open its settings at once, without picking the tool first.
- Changed: In the **Shapes** panel, the shape in use is outlined and coloured in the accent, as the tool in use is in the toolbar.
- Changed: The **Pen** panel is shorter, without the line of text under **Smoothing**.

### Combining files

- **Insert pages from file** takes pictures too: add a photo, a scan or a screenshot to a document, on its own or together with PDFs, or drop it between two pages in **Organize pages**. **Fit on paper** offers the size of the page before it first, so a scan added to a Letter document comes as a Letter page. **Undo** takes everything you inserted with a picture back in one step.
- It takes e-books too (EPUB, FB2 and MOBI), laid out on pages of the size you pick, with their bookmarks and links.
- **Combine files** takes pictures and e-books along with PDFs. A picture becomes a page its own size, and an e-book is laid out as **Create PDF** last laid one out. To choose their paper, margins and quality, use **Create PDF**.
- Hold **Ctrl** or **Shift** and click to select several files in the list, then drag them to another place or press **Delete** to leave them out.
- Added the files the wrong way round? The button at the top of the list reverses them, pages and all.
- Changed: **Combine files** and **Create PDF** share one layout: the files in a pane at the left, the settings in one at the right, and **Combine…** or **Create** at the end of the toolbar. Close the view from its tab.

### Organizing pages

- **Insert > Blank pages…** adds blank pages after the selected ones, the size of the page before them or of any paper size. They are numbered with the pages before them.
- **Replace** puts pages of another PDF, or a picture, over the selected pages, one for each. Each page keeps its place, its label, its comments and the links and bookmarks that lead to it, and the new pages' comments come along.
- **Split** makes separate files of a document: one every few pages, one for each top-level bookmark, one from each selected page on, or files no larger than the size you enter, for an email that only takes so many megabytes. The files go into a folder you pick, and the document stays as it is.
- **Crop** trims the margins of pages. Drag the frame over the page or type the margins, or let **Remove white margins** find them, and crop the selected pages, all of them, or only the odd or even ones. Nothing is deleted: **No crop** brings the whole page back.
- The **Document** menu has **Insert blank pages…**, **Replace pages…**, **Crop pages…** and **Split document…** too, and a page's right-click menu offers blank pages, **Crop** and **Replace**.

### Comparing documents

- Changed: **Compare** is in the toolbar, with its progress, so it is at hand while you look through the differences, and the options are easier to take in.

### Forms

- Fixed: Filling in a form while another document's form is being filled in or flattened no longer closes Lectrix now and then.

### Creating PDFs

- Make a PDF of pictures, e-books and PDFs with **File > Create PDF…** or **Ctrl+N**: add JPEG, PNG, TIFF, BMP, GIF and JPEG 2000 pictures, EPUB, FB2 and MOBI books and PDFs, put their pages in order, turn or remove them, and create. The new PDF opens in a tab, ready to save.
- Each picture becomes a page its own size, or is fitted on A4, Letter, another paper size or a size you type, with the margins you choose. Phone photos stand upright, and every page of a multi-page TIFF is added.
- Pictures keep their quality: photos are stored as they are, and screenshots and scans without loss. Pick **Balanced** or **Compact** under **Picture quality** for a smaller file.
- An e-book becomes a PDF you can read anywhere: its cover first, its table of contents as bookmarks, and its links and footnotes working. Pick the page (A5, A4, Letter, an e-reader's or your own size), the margins and the size of the text; change them later and **Lay out again**.
- **One PDF per file** makes a separate PDF of each file you add.
- A picture or an e-book dropped on the window offers to make a PDF of it. WebP and HEIC pictures, Kindle's AZW3 books and books protected by their shop can't be read, and Lectrix says so.

### Settings

- Pages can glare less in the dark theme: **Settings > Appearance > In the dark theme** tones them sepia, inverts their colours, or both, while the dark theme is on. Documents you adjusted by themselves keep their own.

### General

- The panes of **Combine files**, **Create PDF**, **Compare** and **Prepare form** can be hidden, as the side panes can: each with the button at its corner, or all with **F4**. Lectrix remembers which you keep open.
- Changed: The check marks in menus are drawn as the app's other icons are, so they look the same in every menu.

## 1.6.0

Fill in PDF forms, make your own, and fill in and sign any document with Fill & Sign; look up selected text on the web, and search without typing accents.

### Start screen

- Drag a file from **Recent files** onto any tool to use the tool on it, without looking for the file again: onto **Compress** to make it smaller, onto **Fill & Sign** to sign it, or several in turn onto **Combine files** to merge them.
- Fixed: **Organize pages** on the start screen works with a file that needs a password: its pages show as a grid once you have typed the password.

### Viewer and tabs

- Right-click selected text to translate it with Google Translate or DeepL, or to search for it on Google, DuckDuckGo, Wikipedia, Google Scholar, Semantic Scholar or JSTOR. Each opens the website in your browser, as the icon beside it shows. A website takes only so much text at a time: for a long passage, a notice says that only its start was sent.
- Translate with DeepL, Search Google and Search Google Scholar are in a selection's right-click menu to begin with: switch each website on or off in **Settings > Viewing > Look up selected text**. There you can also pick the language translations go into and Wikipedia is searched in (your system's, until you choose another).
- Search ignores accents, so you can type a word without them: **lodz** finds **Łódź**, **ecole** finds **école**. Arabic and Hebrew are found without their vowel points, and a straight apostrophe or quote finds a curly one: **don't** finds **don’t**. The suggestions under the search field work the same way.
- Search finds letters such as ø, ł, đ, ð, ħ and ı by o, l, d, d, h and i, and ß, æ, œ and þ by ss, ae, oe and th, which helps with German, French, Polish, the Scandinavian languages, Croatian, Serbian, Vietnamese, Icelandic, Maltese and Turkish: **strasse** finds **Straße**. In Russian, е finds ё, while й stays a letter of its own.
- Fixed: The search bar's counter shows the match number in full; it was cut off.
- Fixed: On Linux and macOS, a document that uses a font without including it shows it in that font when the font is installed on your computer, as on Windows, and its Chinese, Japanese and Korean text shows. Form fields and Fill & Sign find the fonts they need there too, and a typed signature can use the handwriting fonts installed.
- Fixed: Russian text that search couldn't find and that copied as gibberish such as **Ñîâåòà öåðêâåé**, as in many PDFs typeset with Russian fonts of the 1990s and 2000s, now reads as Russian: search finds it, and it copies correctly. Ukrainian, Belarusian, Serbian and Bulgarian letters set in such fonts read correctly too.

### Exporting images

- Export a page, or copy it as an image, from its thumbnail's right-click menu in the **Pages** panel.
- Exporting a single page can name its file by the page's number or its label, as exporting several pages does.
- Changed: The **Snapshot** tool has left the annotation toolbar: take a snapshot with **Edit > Take a snapshot** or from a page's right-click menu. While you frame an area, the rest of the view is dimmed.
- Fixed: In the export preview, the previous page button goes back at once after you change the pages to export; it could take many clicks to move.

### Forms

- Fill in PDF forms: type in text fields, tick checkboxes, pick radio buttons and items in dropdowns and lists. What you fill in shows the same in Acrobat, your browser and other PDF apps, and each change can be undone. **Tab** and **Shift+Tab** go from field to field and on to the next page.
- Text in any language that doesn't join or reorder its letters can be filled in, Polish, Vietnamese, Russian, Greek, Chinese and Japanese among them: when the form's own font lacks a letter, Lectrix writes it in a font from your computer. Arabic, Hebrew and Indian scripts can't be filled in yet.
- Fields you can fill in are tinted light blue and required ones outlined in red. Switch this with **View > Highlight form fields**, or in **Settings > Viewing > Forms**.
- **Edit > Clear form** puts every field back to its starting value.
- A form that also has an XFA version, which Acrobat would show instead of your answers, loses that version when you first fill it in, and Lectrix tells you so. Lectrix can't show or fill in dynamic XFA forms; a banner over such a form says so.
- Forms run their scripts, as in Acrobat: numbers and dates show in the form's format, totals add up as you type, a field refuses a value the form doesn't accept and says why, and buttons do what they're made for. A form's messages appear in a dialog headed **Message from the form**, and you can turn scripts off in **Settings > Viewing > Forms**. A form can't send anything: it asks before opening a web page, and printing opens the Print dialog.
- Date fields have a calendar: point at the field, or press **Alt+Down** in it, and pick a day.
- Make your own forms with **Document > Prepare form**, or the **Prepare form** card on the start screen: add text fields, date fields, checkboxes, radio buttons, dropdowns, list boxes, buttons and signature fields with a click or a drag, name them as you place them, then move, resize, align and space them out, and copy and paste them, into another document or window too. Put a field on several pages at once, or make copies in rows and columns. Fields you make or change work in Acrobat, your browser and other PDF apps, and each change can be undone.
- In **Prepare form**, the **Fields** pane at the right lists the fields in Tab order or by name, sets the Tab order, and shows the properties of the fields you pick: name, tooltip, border, fill, font, options, items, and what a click does.
- A form's button shows the new label when one of its scripts changes it.
- In **Prepare form**, give text fields and dropdowns a format, a check and a calculation, as in Acrobat's Format, Validate and Calculate tabs: numbers with decimals, separators and a currency, percentages, dates, times, zip codes, phone numbers and masks; a range a value must be in; and the sum, product, average, minimum or maximum of other fields, or a formula of fields, as Acrobat writes it. An example shows how a value will look, and Acrobat shows the same settings in its own dialog. The **Fields** pane lists the fields in calculation order too, and you can drag them to change it.
- A field with a mask fills in its dashes and brackets for you: **123abc** typed into a **999-AAA** field becomes **123-abc**. Numbers with a decimal comma are accepted in fields whose format writes one, and add up correctly.
- Forms that ask for negative numbers in red, or for the **1'234.56** style of separators, show them that way.
- **Prepare form** finds the fields a form made without them asks for, as Acrobat does: it reads the pages' lines, boxes, tables and labels, and adds text fields, date fields, checkboxes, radio buttons, signature fields and fields with a box per letter, named after their labels. It looks when you open a document with no fields in **Prepare form**, and again whenever you pick **Find fields**; one Undo takes away all it added. Scanned pages aren't read yet.
- **File > Export > Form data…** saves what a form holds as an FDF or XFDF file, and **File > Import form data…** fills a form in from one, made by Lectrix, Acrobat or another app, as one step that Undo takes back. Read-only fields are filled too, as in Acrobat.
- **File > Export > Flattened copy…** saves a copy with the form's fields, and if you like its annotations, drawn into the pages as they print, so the copy looks the same in every app and can't be changed. The copy opens in a new tab; your document stays as it is.
- Fill in a form that has no fields with **Document > Fill & Sign**, or the **Fill & Sign** card on the start screen, as with Acrobat's Fill & Sign: click anywhere on a page to type text, add today's date, a check mark, a cross, a dot, a line or an oval, then move, resize, rotate, recolour, retype, copy, paste or delete them, in another document too. Everything is drawn into the page, so it shows and prints the same everywhere, and Acrobat can still move and change it.
- In **Fill & Sign**, write text in any font on your computer, picked from a list that shows each font as it looks, as Word's does, or in Helvetica, Times or Courier, which every PDF app has. Click just above any line on the page, or a form's row of boxes, and your text sits on it, one letter to a box, and gets smaller as you type rather than run past the end of a form's line; click a checkbox's square and the mark lands in it. Pick how the date is written from the menu beside **Add date**, or in **Settings > Viewing > Forms**.
- Sign with **Fill & Sign**: type your signature and initials in a handwriting font from your computer, draw them, or take them from a photo or scan, whose paper turns transparent. Lectrix can keep them on your computer for next time. This is not a digital signature.

### Installation and updates

- Changed: Updating has a dialog of its own instead of a notification in the corner: it shows the new version and what it brings in one sentence, then the download’s progress and the restart. **Hide** puts it away while the download goes on.
- Changed: **Don’t ask again** is now a checkbox there and goes for every future version, not only the one offered: Lectrix stops looking for updates until you pick **Help > Check for updates**. Turn it back on with **Settings > General > Check for updates automatically**.

### General

- Changed: In **Document > Properties…**, the title, author, subject and keywords fields grow to show long text in full, wrapped over several lines.
- Changed: **Help > What’s new** opens with the latest version’s changes, and shows each earlier version as its number and a one-sentence summary: click one to see its changes.

## 1.5.0

Presentations with a presenter view, a new Shapes tool, and pages, areas and pictures saved or copied as images.

### Viewer and tabs

- **View > Presentation** (F5) shows the document one page at a time, as large as fits the screen, on black. Turn pages with the arrow keys, Space, a click or the mouse wheel, go back with a right click, type a page number and press Enter to go there, and press B or W to blank the screen. Moving the mouse shows a bar with the page number and buttons, links work, and Esc ends the presentation at the page you reached.
- Presentations play the page transitions a document comes with, such as wipes, fades and pushes, and turn to the next page by themselves when the document gives a page a set time, as decks exported from PowerPoint or Beamer often do.
- With a second screen, such as a projector, a presentation shows the pages there, and your screen shows the presenter view: the page, the next page, the page's notes (the comments of its annotations), a timer and the time, with buttons to blank the screen and to swap screens.
- Presentations show the pages with your visual adjustments, as the viewer does.
- In the search bar, type a match's number in the counter and press Enter to go straight to it.
- A new button in the search bar has the counter follow the view: as you scroll, it counts the matches on screen, and next and previous go on from there instead of from the match you last went to.
- Fixed: The marks of a search's matches beside the scrollbar are where the scrollbar shows them: in a long book, a match near its start or end was marked several pages away.
- Fixed: Esc closes the visual adjustments panel even when pressed the moment it opens; it could stay open.
- Fixed: With many tabs open, the tabs no longer run under the window buttons: the row scrolls sideways with the mouse wheel, fades out at the end where tabs are hidden, and glides to keep the tab you are on in view. Drag a tab to either end to scroll the row while moving it.
- Fixed: Scanned books whose pages share one dictionary of letter shapes (JBIG2 scans, such as those made by PDFBeads) no longer crash Lectrix while pages are drawn, for example after a search goes to its first match, or on reopening the book there.

### Annotations

- A new **Shapes** tool (S) draws lines, arrows, rectangles and ellipses: click its button again to pick the shape. Hold Shift for lines at 45° steps, squares and circles. Shapes are saved as ordinary drawings, so every PDF reader shows them, and they move and resize like any drawing.
- A new **Smoothing** slider, under the pen's stroke width, steadies pen strokes: the pen trails the pointer a little and ignores small wobbles, which helps when writing with a mouse.
- Press Esc while drawing to drop the stroke or shape.
- Changed: The stroke width is a slider, from 0.5 to 12 pt. For the pen and the Shapes tool, click the tool's button once it is picked; a selected drawing has it too.
- Changed: The comment that shows when you rest the pointer on an annotation is centred under the pointer, its tail in the middle.
- Changed: An annotation's comment panel and the bars over selected text and beside annotations fade in and out with a slight zoom from what they belong to, instead of appearing and vanishing at once.

### Exporting images

- **File > Export > Pages as images…** saves the document's pages, or the pages you choose, as PNG, JPEG or TIFF images, at the resolution you pick, in colour, greyscale or black and white, with or without annotations.
- A preview shows a page as it will be saved, as a whole or pixel for pixel, with its size in pixels and the size of its file.
- Each page becomes a file of its own, named after the name you give and the page's number or its page label. TIFF can also put every page in one file.
- If some of the files are already there, Lectrix asks whether to replace them or keep them.
- Export a single page from its right-click menu, or the pages selected in **Organize pages** from its bar or right-click menu.
- **Copy page as image**, in a page's right-click menu and in **Edit**, puts the page on the clipboard as a picture, annotations and all, to paste into a document, a slide, an image editor or a chat. **Settings > Viewing** sets its resolution, 150 dpi to start with.
- A new **Snapshot** tool, after Select in the annotation toolbar, copies or saves part of a page: drag over the area, adjust it with its handles, then choose **Copy as image** (or press Ctrl+C) or **Save as image…** in the small bar above it. It works in documents you can't annotate too.
- **File > Export > Images in the document…** saves the pictures in the document, or on the pages you choose, as files of their own, each once however often it appears. JPEG and JPEG 2000 pictures are saved exactly as the document keeps them, without losing any quality; the others as PNG, with their transparency. The dialog shows the pictures that will be saved, and can leave out small ones such as icons and bullets.

### Settings

- **Settings > Viewing > Presentation** turns off the presenter view on a second screen, page transitions, or pages turning by themselves.
- **Settings > Viewing > Search** has the search bar's counter follow the view, as its new button does.
- **Settings > Shortcuts** can give each shape of the Shapes tool a shortcut.

### Installation and updates

- Fixed: Uninstalling Lectrix right after an update removes it completely: a virus scanner still checking the updated program could leave it behind in its folder.

## 1.4.0

A new start screen, Compare documents, documents side by side that zoom and scroll together, and several annotations selected at once.

### Start screen

- **Settings > Appearance > Recent files always under the tools** keeps the recent files under the tools in a wide window too, instead of beside them.
- Changed: The tools are cards, each with a line on what it does. A card lifts under the pointer, and a ripple runs from where you click it.
- Changed: In the light theme, the title bar is now darker than the start screen, as in the dark theme.
- Changed: In a wide window, the tools are on the left, three to a row, and the recent files beside them, starting level with the tools. The tool cards keep their width at any window size, and the cards of a last row that is not full widen to fill it.
- Changed: In a wide window, a long list of recent files scrolls by itself, and the tools stay in view.
- Changed: Recent files match the tools: the list is a card, with when each file was opened, its size and its folder under its name, and in the grid each file is a card that lifts under the pointer. The file under the pointer is highlighted, and its star and remove buttons fade in. Pinned files are set apart from the others by a line.
- Changed: The line under Lectrix's name is gone, since the tools say what to do, and the name is larger.
- Changed: After an update, the note beside Lectrix's name is wider, with a **See what’s new** button, and fades away when you close it. It no longer pushes the tools down as it appears.
- Fixed: A PDF opened from File Explorer while Lectrix is closed opens without the start screen flashing up first.

### Viewer and tabs

- Buttons on the page, such as the Contents button of books made for reading on screen, can now be clicked. They work as links do.
- Documents side by side can now zoom together: turn on **Synchronize zoom** with its button beside the scrolling lock, or in **View > Side by side**, and zooming one document zooms the others to the same size, or fits them the same way.
- Right-click a tab of documents side by side to turn on **Synchronize scrolling** or **Synchronize zoom** there.
- A **+** button after the tabs opens files, as **File > Open** does.
- Type a zoom into the zoom box, such as 150 or 87.5%, and press Enter. Up and Down in the box zoom in and out, and the arrow at its end opens the fit and preset zooms as before.
- **Ctrl+Shift+T** (**File > Reopen closed tab**) opens the tab you closed last again, at the page you left it on. Press it again for the one closed before.
- Changed: Links in text you have highlighted, underlined or struck out can now be clicked with the Select tool: the click follows the link instead of selecting the annotation. To select the annotation there, Ctrl+click or right-click it. A note, drawing or text box placed over a link still comes first.
- Fixed: With documents side by side, after you had looked at another tab, **Save** and the side panels could keep acting on the document you clicked away from: Save saved the other document, and the **Bookmarks**, **Annotations** and **Pages** panels showed it. They now follow the document you click.
- Fixed: With **Greyscale** on, selected text and search results keep their colours, as annotations do, instead of turning grey.
- Fixed: Text in some books from academic publishers, whose fonts number their letters instead of naming them, can now be searched and copied. Before, it could be selected, but search found nothing and copying gave only question marks.

### Annotations

- Select several annotations at once: with the Select tool, drag a rectangle from an empty part of the page over them, as on a desktop, or Ctrl+click them on the page or in the **Annotations** panel. Change their colour, move them or delete them together, each in one step you can undo. Hold Ctrl or Shift while dragging to add to the selection.
- In the **Annotations** panel, Shift+click a row, or press Shift with the arrow keys, to select every row from the one you clicked before. The new **Select all** button in the panel's header, or Ctrl+A in the list, selects every annotation the list shows (with a search or filters on, only those), and a second click deselects them. Right-click one of them to delete them all.
- With the highlight, underline, strikeout, squiggly, note and text box tools, click an annotation to select it, as with the Select tool: its bar or comment shows, and you can recolour, move or delete it without switching tools. Dragging from an annotation still does what the tool does, so you can highlight text under a highlight. The pen still draws wherever you press it.
- Changed: A selected highlight, underline, strikeout or squiggly is outlined around the text it marks, starting and ending where the marked text does, instead of in a box as wide as all its lines.

### Comparing documents

- **Compare** on the start screen and **File > Compare documents…** find what changed between two versions of a document, word by word. Open one version on each side, or pick a document you have open, or drop the files there, and click **Compare**. With a document open, it is the first of the two.
- The differences are marked on both documents side by side: inserted text in green, deleted text in red, changed text in yellow. The two scroll and zoom together, keeping the same passages side by side even where pages were added or removed.
- The **Differences** list groups them into body text, headers and footers, and numbering, as ABBYY FineReader does. Click one, or press **Ctrl+Right** and **Ctrl+Left**, to go to it in both documents. Ignore the ones that don't matter with Delete, one at a time or every one like it, and copy them as text.
- Choose whether differences in punctuation and one-letter differences count, and whether headers and footers are found and listed apart. Pages without text, such as scans and drawings, are compared as pictures.
- Save either document with the differences highlighted and commented, for anyone to read in any PDF app, or save a report listing them all. The documents compared are not changed.

### Settings

- Changed: **Toolbars > Quick tools** shows each tool's icon beside its name, as the bar over selected text shows it.

### General

- Fixed: **Help > About** shows the version as soon as it opens, instead of a moment later.
- Fixed: A touchpad swipe that goes partly sideways no longer slides the pages, the start screen, a panel or a list sideways when they scroll only up and down, nor up and down when they scroll only sideways.

## 1.3.1

Text that selects and copies correctly in more documents and languages, F4 to hide the side panes, and Copy comment on annotations.

### Viewer and tabs

- In the **Pages** panel, press a thumbnail and drag to move the view over that page, as in Acrobat. The part of the page on screen is outlined on the thumbnail while you drag.
- **F4** hides both side panes, and shows them again. **View > Side panes** does the same.
- Apps that read the text you select, such as translators and dictionaries like Easydict, and screen readers, now get the text selected in a document. On macOS, **Edit > Copy** in the menu bar copies it too.
- Changed: The page's context menu moves with the page when you scroll, instead of staying put on the screen.
- Fixed: Text in documents whose fonts don't say which letter each character is, as many Georgian, Armenian and Indian documents are written, can now be selected, copied and searched. Before, copying gave only question marks, search found nothing and a double-click selected a single letter.
- Fixed: A double-click selects the whole word in Hindi, Bengali, Tamil and other scripts with vowel signs, and in Arabic and Hebrew with vowel points. Before, the selection stopped at the first vowel sign or point. Ctrl with the arrow keys moves by whole words there too.
- Fixed: In Thai, Chinese and Japanese, which are written without spaces between words, a double-click selects one word instead of the whole run of text, and Ctrl with the arrow keys moves a word at a time.
- Fixed: Pressing Esc to close a context menu no longer also clears the selected text or deselects the annotation the menu was for.
- Fixed: The accent line of a side pane's resizer no longer shows in the row of panel tabs above the pane's edge.

### Annotations

- Right-click an annotation for **Copy comment** and **Copy selection**, which copies the text a highlight, underline, strikeout or squiggly line marks. The annotation list's menu has both too. With text selected, **Copy selection** copies that text, as the menu's **Copy** did.
- Changed: **Copy** on the quick tools over selected text shows a tick when the text is copied, then the quick tools close. The text stays selected.
- Changed: Right-clicking an annotation no longer opens its comment next to the menu.
- Changed: A comment opened for a new note, by **Highlight with note** or by a double-click, closes when you leave it empty, instead of staying open as an empty box.

### Bookmarks

- Changed: Long bookmark titles wrap onto more lines in the Bookmarks panel instead of being cut off.

### Settings

- Changed: **Settings > Shortcuts** no longer lists the **Help** menu's commands (What's new, Check for updates, About), which have no shortcuts by default. Shortcuts you gave them stop working.

## 1.3.0

Documents side by side, Print, Compress, Unlock and Protect, a text cursor and search suggestions, and menus and windows at home on macOS and Linux.

### Start screen

- A star on a recent file pins it to the top of the list, where it stays however many other files you open. In the grid of previews, the star is in the top left corner of the preview.
- Right-click a recent file to open it, pin it, show it in its folder or remove it from the list.
- **Unlock…** on the start screen and in the **File** menu removes a PDF's password and restrictions, so it opens, prints and copies anywhere without asking. Enter the file's password if it has one, then save the file itself or an unlocked copy. With a protected document open, **File > Unlock…** unlocks that document.
- A protected document shows a lock before its name in its tab. Click it to see the document's protection.
- **Protect…** on the start screen and in the **File** menu gives a PDF a password to open it, restrictions on printing, changing and copying it, or both. Save the file itself or a protected copy. The file is encrypted with AES-256, which Acrobat, Edge, Chrome, Firefox and Foxit all open.
- Fixed: On macOS and Linux, clicking **Open…**, **Combine files…** or **Organize pages…** while recent files are listed as a table opened one of the recent files instead. The tools now do what they say.

### Viewer and tabs

- Show documents side by side: drag a tab to the left or right edge of the pages, or right-click it and choose **Show beside the current tab**. Up to four documents share one tab, each in its own column with a header, and you can resize the columns by dragging the line between them. **View > Side by side** has the same commands.
- Show one document twice, side by side, to read two parts of it at once: right-click its tab and choose **Show twice, side by side**. Each view has its own page and zoom, and a change made in one shows in both.
- With documents side by side, the lock in the view bar scrolls them together, each keeping its distance from the others: page 3 beside page 10 stays page 3 beside page 10. Two views of the same document also share their zoom and rotation.
- A click in the text puts a blinking text cursor there. The arrow keys move it, and Shift with them (Ctrl+Shift for whole words) selects text from it, so you can select without the mouse.
- As you type in the search bar, a list under it suggests the words of the document that contain what you typed, each with its number of matches. Pick one with the mouse, or with the arrow keys and Enter, to search for it.
- With text selected, **Ctrl+F** puts that text in the search bar and starts at the selection itself.
- While you search, marks beside the scrollbar show where the matches are in the document, the one shown in a stronger colour. **Settings > Viewing > Search** can turn them off.
- Changed: Pages with JPEG pictures appear sooner. In a book scanned as JPEG, each page takes about a third less time to draw, its thumbnails half the time, and a page you jump to is there sooner. A book whose cover is one large photo shows it about a fifth sooner when it opens.
- Changed: Text on the pages is sharper. Pages are now shown pixel for pixel as they were drawn. Before, a page was drawn slightly larger than shown and then shrunk to fit, which softened every letter.
- Changed: Tabs grow into the row as they open and shrink away as they close, instead of appearing and vanishing at once.
- Changed: A tab dragged off the row and let go inside its window now stays there. Only a tab dropped outside the window gets a window of its own.
- Changed: While you drag a tab, the document on screen stays on screen. A tab is shown when you let it go.
- Changed: After a double-click on a word, keeping the button down and dragging selects whole words, as in a word processor. Before, the drag went on letter by letter. The same goes for whole lines after a triple-click.
- Changed: Typing in the search bar no longer scrolls to the first match: the bar counts the matches, and **Enter** or the arrows take you to them, starting from the page you are on. Editing the document while the search bar is open no longer jumps back to a match either.
- Changed: Closed and opened again, the search bar keeps its text and shows its matches again. Before, they showed only once you typed again.
- Changed: With **Greyscale** on in Visual adjustments, annotations keep their colours: only the page turns grey.
- Changed: With **Invert colours** on, annotations keep clear colours on the dark page. A yellow highlight is a gold the light text stays readable on, instead of a dark brown, pale highlights show, and black ink and text boxes turn white.
- Changed: Going to the next or previous match glides there, as bookmarks do. **Settings > Viewing > Motion** can turn this off.
- Changed: The search bar slides in and fades in as it opens, and goes the same way.
- Changed: Pressed a second time, a shortcut you gave to the Pages, Bookmarks or Annotations panel hides it again. In the **View** menu, the panel on screen has a check mark, and choosing it again hides it.

### Annotations

- The text cursor works with the Highlight, Underline, Strikeout and Squiggly tools too: select from it with Shift and the arrow keys, let go of **Shift**, and what you selected is marked.
- The number keys **1** to **9** pick the first nine preset colours for new annotations. The presets now start with yellow, green, red and blue, the colours used most for marking text, with each light colour under its brighter colour. Preset colours you changed in Settings keep their colours.
- Changed: The annotation list keeps the sort you picked in every document, and after Lectrix restarts. **Settings > Annotations** can turn this off, so that each document starts sorted by page.
- Changed: With the Select tool, a click on a highlight (or another text markup) selects it, and a drag that starts on it now selects the text under it, as a drag anywhere else does.
- Changed: New annotations share one colour, whatever the tool: a colour picked for a highlight is the one underlines, notes, drawings and text boxes get too. Opacity, stroke width and font size are still kept for each tool. Your current highlight colour becomes the shared one.
- Changed: The colour button is always in the annotation toolbar, before the tools, so you can pick a colour before choosing a tool. It is also the first button over selected text, so you can pick the colour before marking the text.
- Changed: An empty annotation list shows how to start: highlight text with **H** or add a note with **N**. When the search or the filters leave nothing in the list, a button clears them.
- Changed: The tail of a comment panel, a bookmark's panel and a tooltip now grows out of its border, so the two read as one shape. Before, the tail sat over the border like a separate piece.
- Changed: Selecting an annotation in the annotation list slides its tools open, instead of making them appear at once. They rise out from under the comment, which stays where it is. The selected row also has the same room on every side, so its tools and comment sit evenly in it.
- Changed: With **Add a comment after marking text** on, **Ctrl+Z** in the new annotation’s empty comment removes the annotation itself, and so it does in a new sticky note. Before, it did nothing there. Text you typed in the comment is undone first.
- Fixed: Marking text that starts or ends on a superscript or a subscript (a footnote number, a squared x) gives a straight highlight, underline or strikeout along the line. Before, it slanted up or down towards the raised or lowered character.
- Fixed: When the floating toolbar is set to show only near its edge, it now stays while one of its colour panels or lists is open. Before, it disappeared and left the panel or list floating on its own.
- Fixed: **Repair annotations** no longer changes how another annotation looks when the two share their appearance, as files saved by some apps have them.

### Bookmarks

- A bookmark can be given a colour in its properties, with the same colours as annotations, or set back to the default. Its title shows in that colour, as in other PDF readers; a colour from another app showed as a dot before.
- Changed: An empty Bookmarks panel is clearer: it says what bookmarks are for and has an **Add bookmark** button. A document that can't have bookmarks added says why.
- Changed: A bookmark’s properties open beside the bookmark in the Bookmarks panel, pointing at it. Before, they opened at the top right of the pages.
- Changed: The bookmark properties no longer have a **Go to** button: click the bookmark to go to it.
- Fixed: **Rename** in a bookmark’s menu now works. Before, the title field closed as soon as it opened.

### Combining files

- Changed: The **Smaller pages** and **Larger pages** buttons, and **Ctrl+-** and **Ctrl+=**, change the size of the pages in one step, without the glide. The mouse wheel still glides.
- Changed: The pages start at the top left of the grid, however few there are, instead of in the middle.

### Organizing pages

- Changed: The same goes for the page grid: the size buttons and keys change the size in one step, and the pages start at the top left.

### Compressing files

- **Compress…** on the start screen and in the **File** menu writes a PDF smaller. Choose a preset (**Lossless**, **High quality**, **Balanced** or **Smallest**) or set the image resolution, the compression (JPEG, JPEG 2000 or as it is), the quality and the colour (greyscale or black and white) yourself, with separate settings for colour, greyscale and black-and-white images if you want them.
- Before anything is saved, Compress shows the size before and after, what it did, and a page as it was and as it will be, side by side at 100%, 200% or 400%. Then save the file itself or a compressed copy, or go back and change the settings.
- **Lossless** changes nothing you can see: pictures are packed tighter without losing a pixel, fonts keep only the characters the document uses, and copies of the same picture or font are kept once.
- Compress can also remove page thumbnails and other apps' editing data, and, when you tick them, attached files, JavaScript and accessibility tags. It offers only what the file has.
- With a document open, **File > Compress…** compresses that document's file.

### Printing

- **File > Print…** (Ctrl+P) prints the document shown, with its unsaved changes. Choose the printer, the copies, and the pages: all, the current one, or a range typed by number or by page label, such as "i-iv, 1-5". Print only the odd or the even pages to print on both sides by hand, or the last page first.
- Fit pages to the paper, print them at their actual size, shrink only those too large, or choose a scale. Landscape pages print on landscape paper, and in a document that mixes them they are turned to fit, upright.
- Choose the paper and, on printers that can, printing on both sides. **Printer settings…** opens the printer's own settings for its trays, quality and finishing.
- Print with or without annotations, and in colour or in greys. A preview shows each sheet as it will print.
- Lectrix remembers your choices for the next time you print. Documents whose security settings forbid printing say so, and those that allow only low-quality printing print at 150 dpi, as in other readers.

### Settings

- A new command switches between the light and the dark theme. It has no shortcut until you give it one in **Settings > Shortcuts**, under View.
- One switch in **Settings > Toolbars > Quick tools** hides the quick tools over selected text, and keeps your choice of tools for when you turn them back on.
- **Check now** in **Settings > General > Updates** looks for an update at once.
- Changed: Pressed again while it is open, the shortcut for Settings closes it. The same goes for About and What’s new, once you give them a shortcut.
- Changed: Settings are easier to find. A new **Viewing** group holds what changes how you read: page display, selected text, search, links, tooltips and motion. The author name moved to **Annotations**, and every group is in sections named for what they change.
- Fixed: On macOS and Linux, Settings no longer says the theme and animations follow Windows.

### General

- **Document > Properties…** (Ctrl+D) shows a document's file, its title, author, subject and keywords, which you can change there, when and with what it was made, its security and the fonts it uses. Fonts that are not embedded, and so can look different in other readers, are marked.
- With a document open, **File > Protect…** chooses the password and restrictions it is saved with next, or removes them. **Change protection…** in its properties does the same.
- Changed: Files whose security settings forbid changes, such as adding comments, changing pages or copying text, now open with those changes turned off, as in other readers; before, Lectrix let you make them. When one is refused, the notification has an **Unlock…** button that removes the file's restrictions, with no password needed. An annotation tool such a file locks now says why when you pick it, instead of doing nothing.
- Changed: On macOS, the window has the system’s own buttons at the top left, with its shadow, rounded corners and full screen. Dialogs come down from under the title bar as sheets, and questions look like the system’s alerts, with the main button where macOS puts it: press Return to choose it.
- Changed: On macOS, the menus are in the menu bar at the top of the screen, arranged as in other Mac apps: Settings, About and Quit are in the Lectrix menu, and there is a Window menu. Shortcuts use the Command key and are shown as macOS shows them (⇧⌘S), and some follow Mac conventions: ⌘Q quits, ⇧⌘Z redoes, ⌘G finds the next match, ⌥⌘G goes to a page, ⌘[ and ⌘] go back and forward, ⇧⌘F turns on full screen.
- Changed: On Linux, the window buttons look like those of GTK apps and sit where your desktop puts them: in GNOME, a single close button at the right, unless you have turned on minimize and maximize.
- Fixed: About and What’s new no longer show a blue ring inside them as they open.
- Fixed: On Linux, Lectrix is now offered for PDF files: it is listed under **Open With** and can be chosen as the app that opens PDFs.
- Fixed: On macOS, PDFs opened from Finder, with **Open With** or from another app now open in Lectrix, whether it is running or not. Before, nothing opened. Finder also lists Lectrix under **Open With** for PDFs.

## 1.2.0

Organize pages to reorder, rotate, delete, insert and extract pages, page labels set in a dialog, and one setup program on Windows.

### Start screen

- **Organize pages…** is among the tools: pick a file, and its pages show as a grid, ready to be put in order.

### Viewer and tabs

- Visual adjustments have a **Sepia** slider: the paper takes the tone of old paper, as in an e-book, as much as you like, and the text stays black. It is on screen only and remembered for the file, as the other adjustments are.
- Changed: The rotate buttons of the Pages panel, and **Rotate page** in a thumbnail’s menu, now turn a page on screen only, as **View > Rotate view** turns them all. The file is not changed, so there is nothing to save, and a file open for reading only can be turned too.
- Changed: Lectrix remembers which pages you turned, and the view rotation, for each file.
- Fixed: After **Reset** in Visual adjustments, **Esc** closes the panel. Before, it did nothing until you clicked elsewhere.
- Fixed: Choosing **File > Exit** right after moving a tab to a new window no longer closes that window without asking about its unsaved changes.

### Annotations

- Fixed: A text box added to a page that is turned on screen, by **View > Rotate view** or in the Pages panel, is typed and written upright as you see the page. Before, in a rotated view it lay on its side.
- Fixed: A note or an area highlight added to such a page is placed as you see the page, too.

### Page labels

- Changed: Page labels are now set in a dialog, as in Acrobat: choose **Labels** in **Organize pages**. Pick all pages, the pages selected in the grid or a range of pages, then a style, a prefix and a first number, or continue the numbering of the page before.
- Changed: Only the pages you pick are numbered anew; the others keep their labels. The grid shows the result under each page before you apply it.
- Changed: Page labels now belong to **Organize pages** alone: the Page labels side panel is gone, and so are **Page labels** and **New label range from this page** in the Document menu and in the menu of a page in the Pages panel.

### Combining files

- Drag a rectangle over the pages to select the ones it touches. Start anywhere but on a page’s picture, which still drags the page; hold **Ctrl** or **Shift** to add to the pages already selected.
- Drag a file up or down the list to put it at another place, or press **Alt+Shift** with the up or down arrow; its pages move with it in the grid.
- Make the pages larger or smaller with the toolbar’s buttons, **Ctrl+=** and **Ctrl+-**, **Ctrl** and the mouse wheel, or a pinch on the touchpad, up to one page filling the window.
- The pane with the files and the options can be made wider or narrower by dragging its edge. Lectrix remembers its width.
- Changed: **Insert pages from file** no longer asks for a page number: the pages go after the page you are on, into the grid of pages (see Organizing pages), where they can be dragged anywhere. Several files can be picked at once; their pages go in one file after another.
- Changed: The buttons that turn or remove the page under the pointer are now in a bar under its picture, beside its label.
- Changed: A selected page has a border around its whole block, and the pages are centered in the window.
- Changed: A selected page now has the colour of its file, the one beside the file’s name in the list. The file’s name is no longer repeated under every page: point at a page to see its file’s colour and, in a tooltip, its name.

### Organizing pages

- **Document > Organize pages** shows the document’s pages as a grid in place of the viewer and the side panes. **Done** or **Esc** goes back to reading; a double-click on a page opens it.
- Drag pages to put them in another order, or press **Alt+Shift** with an arrow key. Links and bookmarks still lead to the same pages, and page labels stay with the places: a moved page takes the label of its new place.
- Rotate the selected pages with the bar’s buttons, or **R** and **Shift+R**. This is now the place to rotate pages in the file: **Document > Rotate pages…** is gone.
- Point at a page to rotate or delete it alone, with the buttons that show beside its label.
- Make the pages larger or smaller with the bar’s buttons, **Ctrl+=** and **Ctrl+-**, **Ctrl** and the mouse wheel, or a pinch on the touchpad, up to one page filling the window.
- Delete the selected pages with the bar’s button or **Del**. Lectrix asks first, deletes the links and bookmarks that led to them, and closes the page numbering up.
- After deleting pages, Lectrix says that they stay inside the file until you save with **File > Save As (optimized)**, and offers to do it.
- Insert pages from other files, one or several at once, with the bar’s button, a right click on a page, or by dragging PDFs from File Explorer into the gap where their pages should go. The inserted pages are selected, ready to be moved.
- Extract the selected pages into a new document with **Extract** or a right click. It opens in a tab of its own with its pages as a grid, and is not a file until you save it: **Save** asks where. The pages’ annotations, bookmarks and page labels come along; the document keeps its pages.
- A right click on a page, or **Shift+F10**, offers everything that can be done with the selected pages.
- Every change applies to the document at once and can be undone with **Ctrl+Z**.

### Settings

- **Appearance** has a **Visual adjustments** section: brightness, contrast, sepia, inverted colours and greyscale for the pages of every document, with **Reset**. A document you adjust by itself keeps its own adjustments; **Reset** in its Visual adjustments panel goes back to the ones in Settings.

### Installation and updates

- Changed: On Windows, Lectrix now comes as one installer, the setup program, which installs it for you alone or for everyone who uses the computer. The separate MSI package is gone.
- Changed: A copy installed from the MSI package updates as before. Its first update replaces it with the setup program’s install and keeps whether Lectrix opens PDF files.

### General

- Changed: Notifications grow into view and shrink away, the others making way for them, and have a slight shadow.
- Changed: Dialogs fade in as they open and out as they close.
- Changed: Progress bars move steadily, and a sheen runs along them while the work goes on.
- Changed: In a book with thousands of bookmarks, a change such as a new highlight is applied at once, where it took a moment before. Such a book also opens a little sooner.
- Fixed: A blue or red button keeps its colour under the pointer, and its text stays readable. Before, a blue one turned pale with its text all but gone.

## 1.1.0

Full screen, a window for each document, links that work, visual adjustments, many new settings, and Help > What’s new.

### Start screen

- Click Lectrix’s icon or name in the title bar to see the start screen without closing your documents. Click it again, or a tab, to go back.
- Changed: The tools are plain until the pointer is on them, and take Lectrix’s colours under it.
- Changed: Switching between the list and the grid of recent files is animated.

### Viewer and tabs

- **View > Full screen** (**F11**) fills the screen with the pages alone, the toolbar floating over them with the page and zoom controls. Move the pointer to the left or right side of the screen for that side’s pane, or hold **Alt** to see both panes and the toolbar. **F11** or **Esc** leaves.
- **Visual adjustments**, a new button beside the page display, changes how a document’s pages look: brightness, contrast, inverted colours (dark pages with light text) and greyscale. The file itself is not changed, and Lectrix remembers the adjustments for each document.
- A document can have a window of its own: drag its tab away from the others and let go, or right-click the tab and pick **Move to new window**. Drop a tab on another Lectrix window to move it there. Unsaved changes, and where you were in the document, go with it.
- Links in a document work: click one, such as a line of the table of contents, to go where it leads, and press **Alt+Left** to come back. A web link opens in your browser. The link under the pointer is tinted, and a tooltip says where it leads: the page, or the web address.
- Drag the start or the end of selected text to select more or less of it.
- With text selected, **Shift** and the arrow keys select more or less: a character or a line at a time, and a word or a paragraph with **Ctrl** too.
- A PDF/A file (the standard for documents kept for the long term) opens for reading only, as in Acrobat, so that it is not changed by accident. A bar above the pages says so, and **Enable editing** lets you change the file.
- Saving annotations or inserted pages into a PDF/A file removes the file’s claim to be PDF/A, and Lectrix tells you: it can’t guarantee that they follow the standard. Bookmarks, page labels and rotated pages keep the claim.
- Changed: A tab you drag along the others follows the pointer while they make way for it, and its right-click menu has **Move left** and **Move right**.
- Changed: The taskbar names each window after the document it shows.
- Changed: **File > Exit** closes every window, after asking about unsaved changes in each.
- Changed: On Linux, scrolling is much smoother when the display is scaled to a fraction, such as 125% or 150%, and on displays faster than 60 Hz.
- Changed: The **Previous page** and **Next page** buttons glide to the page instead of jumping to it. With one page shown at a time, the page turned to rises into place.
- Changed: The next and the previous page are prepared while you read, so they are there when you scroll or turn to them. In scanned books, each page used to stay blank for a moment first.
- Fixed: On Linux, pinching on a touchpad zooms the document instead of the whole window, and pages appear sooner while scrolling.
- Fixed: A document stays where you were when you switch to another tab and come back, instead of returning to its first page.
- Fixed: A double-click selects the whole word and a triple-click the whole line, instead of only the part before the pointer.
- Fixed: **Esc** in the zoom menu, the page display menu or a list of stroke widths or font sizes closes it only, instead of also clearing the selection or going back to the Select tool.

### Annotations

- Changed: The annotation list shows the annotations of a page from its top to its bottom, not in the order they were made.
- Changed: **Esc** in a comment keeps what you typed instead of discarding it.
- Changed: While the annotation list is open, a selected annotation no longer gets a bar or a comment panel over the page. Its row in the list has their tools instead: colour and opacity, stroke width or font size, type, and delete.
- Changed: With the list open, a new note, or a new highlight that opens its comment, puts the cursor in its comment in the list.
- Changed: Searching or filtering the annotation list hides the other annotations on the page too, while the list is open. A new annotation the filters would hide clears them.
- Changed: A comment in the annotation list stays where it is when you select its row, instead of shifting, and the type, author and date above it line up with it.
- Changed: A colour button shows its colours when the pointer rests on it, without a click.
- Changed: The colours sit closer together, the custom colour’s button is beside the opacity slider, and its picker slides open below.
- Fixed: A comment is no longer lost when you click on the page after typing it, and no longer goes to another annotation when you click that one.
- Fixed: Marking right-to-left text, such as Hebrew or Arabic, covers all of it, and Lectrix no longer says that such a mark needs repair.
- Fixed: **Repair annotations** leaves text marks made in Mac apps such as PDFgear as those apps wrote them, and adds only the details they leave out. Lectrix no longer reports the order of their corners as a problem.
- Fixed: An underline or squiggle from another app stays under its text when you change its colour or type.

### Bookmarks

- A bookmark that is a web link opens in your browser.
- Changed: Clicking a bookmark glides to its place instead of jumping there, and so does clicking a link in the text.
- Fixed: Bookmark titles that the program which made the file padded with invisible characters no longer end in a row of � marks; they show as in Acrobat.

### Page labels

- Fixed: A page in a range without labels (the style **None** and no prefix) no longer shows its page number as if that were its label: the page box is empty there and its thumbnail has no caption. The position beside the page box still says which page it is.

### Settings

- The annotation toolbar can be at the left or the right of the pages, with its tools stacked: docked there in a bar of its own (**Toolbars > Where it is docked**), or floating (**Where it floats**). What a tool’s controls open, such as the colours, appears beside the toolbar.
- **Preset colours**, under Annotations, shows the 18 colours every tool offers and lets you replace any of them with your own. **Restore colours** puts the original ones back.
- **Open the colours when the pointer is on their button**, under Annotations, can be turned off to open them with a click.
- **Highlight the link under the pointer** and **Show where a link leads**, under General, can be turned off.
- **Show handles on selected text**, under General, puts a handle at the start and at the end of selected text, to drag it by.
- **Open PDF/A files for reading only**, under General, can be turned off to open such files ready to edit.
- **Shortcuts** lists every keyboard shortcut, with a search field, and lets you change them: press a shortcut, then the keys it should have. Commands without one can get one, and menus and tooltips show the keys you chose.
- **Restore defaults…**, under General, puts every setting back to how Lectrix came, after asking.
- **Smooth scrolling to the next and previous page** and **Smooth scrolling to bookmarks and links**, under Appearance, turn those two animations off, each by itself.
- Changed: On a new install, the annotation toolbar starts docked in the bar above the pages instead of floating over them. Where Lectrix is installed already, it stays as it was; **Toolbars > Placement** changes it.
- Changed: The floating toolbar’s edge and **Show only when the pointer is near**, under Toolbars, can be changed while the toolbar is in the bar above the pages too: they are used in full screen, where the toolbar always floats.
- Changed: The theme is chosen with a three-way switch (System, Light, Dark) instead of a list.
- Changed: Sliders have a cleaner look, like the switches: no outline, a round handle that stands out from the filled part of the track, and a glide from step to step.

### Installation and updates

- Before you update, **See what’s new** in the update notice shows what the new version brings.
- Changed: Lectrix checks for updates once a day instead of at every start. The setting is now **Check for updates automatically**.
- Changed: The update notice’s buttons are on one row, and the download’s progress bar moves smoothly instead of in steps.
- Changed: On Windows, the setup program and the uninstaller have Lectrix’s icon.
- Changed: On Linux, app stores such as GNOME Software show Lectrix with its icon and a description once it is installed from the deb or the rpm, and menus list it under Office.

### General

- **Help > What’s new** shows what changed in each version. The first time Lectrix starts after an update, it offers it beside its name on the start screen, or in a notification.
- Changed: Tooltips have Lectrix’s own look in both themes, with a small tail pointing at what they describe. They also show for the control you reach with **Tab** or the arrow keys.
- Changed: A menu item stays highlighted while its submenu is open, and so does a toolbar button while its menu or panel is open.
- Fixed: On Windows, saving no longer fails when an antivirus or Windows Search looks at the file at that moment.
- Fixed: Saving again after a save failed (for example because the file was open in another program) no longer damages the file. A file damaged this way opened as a blank document with no pages; Lectrix now repairs it when you open it, with everything in it, and **Save As** writes it sound again.
- Fixed: After a **Save As (optimized)** that failed, the next save no longer loses changes.
- Fixed: In many documents, **Undo** did nothing the first time after Lectrix had written a crash recovery copy. It undoes your last change again.

## 1.0.0

The first release of Lectrix: a PDF editor whose annotations, bookmarks and page labels open correctly in Acrobat and every other reader.

### Start screen

- Open a file, combine files, or reopen a recent file from a list or from previews of their first pages.

### Viewer and tabs

- Open documents in tabs. Scroll through them continuously or a page at a time, one or two pages side by side.
- Zoom, search, select and copy text, and go back and forward between places you jumped to.
- Page thumbnails, in a column or a grid. Rotate pages.

### Annotations

- Highlight, underline, strike out and squiggly-underline text, add notes, draw, and add text boxes.
- See every annotation in a list, then search, sort, filter and reply to them.
- **Document > Repair annotations** fixes annotations made by other apps so they show everywhere.

### Bookmarks

- Add, rename, reorder, nest and delete bookmarks, and point them at another place.

### Page labels

- Number front matter i, ii, iii and the rest 1, 2, 3, or give appendices a prefix.

### Combining files

- Combine several PDFs into one, arranging, removing and rotating pages first. Bookmarks and page labels come along.
- Insert pages from another file into an open document.

### Settings

- Your author name, the theme, how documents open, and where the annotation toolbar sits.

### Installation and updates

- Installers for Windows, macOS and Linux. Lectrix checks for updates and installs them when you say so.
