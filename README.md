<div align="center">
<img src="src-tauri/icons/128x128@2x.png" alt="Lectrix logo" width="96" height="96">
<h3>Lectrix</h3>
<p>Free, open-source PDF editor for Windows, macOS and Linux:<br>lightweight, fast, and designed with care</p>
<p><a href="https://github.com/pan4ratte/lectrix/releases/latest"><img alt="Download for Windows, macOS and Linux" src="docs/images/button-download.svg"></a></p>
<p>
<a href="#features">Features</a> &nbsp;·&nbsp;
<a href="#how-lectrix-compares">How it compares</a> &nbsp;·&nbsp;
<a href="CHANGELOG.md">What’s new</a> &nbsp;·&nbsp;
<a href="https://ko-fi.com/pan4ratte">Support on Ko-fi</a> &nbsp;·&nbsp;
<a href="https://pay.cloudtips.ru/p/c0e8eac4">Поддержать (RU карты)</a>
</p>
</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.webp">
  <img alt="Lectrix with the opening page of a chapter of an astronomy textbook: the book’s bookmarks on the left, highlights and a drawing on the page, and the list of annotations on the right" src="docs/images/hero-light.webp">
</picture>


## Why Lectrix

- **Free, and private.** Open-source, with no paid version or paid features, no account and no data collected. Lectrix works offline. It goes online only to check for a new version and to check digital signatures, both of which **Settings** can turn off, and to time-stamp a document you sign.
- **The same app on Windows, macOS and Linux.** One interface and the same tools on all three systems; none of them is treated as second-class.
- **Lightweight and fast.** The Windows installer is about 9 MB. On a mid-range laptop the window is up in a tenth of a second, and the first page of a 1,000-page book is on screen within about 0.7 seconds of launch.
- **Designed with care.** A modern, well thought-out interface that takes the pain out of the part of a PDF app you meet most: everyday use. Choose a light or a dark theme, dock the annotation toolbar or let it float at any edge of the pages, pick the quick tools offered for selected text, move the side panels between the two panes, and change any keyboard shortcut.
- **Careful with your files.** Saving never leaves a half-written file behind, and a copy of your unsaved changes, kept every two minutes, is offered back after a crash.


## What Lectrix is not

- **Not a copy of Acrobat.** Lectrix has its own ideas about how a PDF app should look and feel, and aims to be better to use than Acrobat and apps like it. What it shares with them is the file format, so your documents open in all of them.
- **Not a reverse-engineered replacement.** It is written from scratch, on the open-source MuPDF engine and the published PDF standard.
- **Not an enterprise app.** It has no accounts to manage, no admin console and no cloud to sign in to.
- **Not a commercial product.** There is nothing to buy and nothing to upgrade to.

Lectrix is an app for ordinary people, made with care for comfortable reading and everyday use by someone who uses it every day.


## Features

### Read comfortably

Open documents in tabs, and drag a tab away from the others to give it a window of its own. Pages scroll continuously or turn one at a time, alone or two side by side, and **View > Full screen** leaves them alone on the screen. Search suggests the document's words as you type and marks every match beside the scrollbar. Right-click a word or a passage to translate it with Google Translate or DeepL, or to look it up on Google, DuckDuckGo, Wikipedia, Google Scholar, Semantic Scholar or JSTOR. **Visual adjustments** changes the brightness, contrast and sepia tone of the pages, or inverts their colours for reading at night, without touching the file.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fullscreen-dark.webp">
  <img alt="Full screen: two pages of a chapter side by side filling the screen, with the page, zoom and annotation tools floating over them at the bottom" src="docs/images/fullscreen-light.webp">
</picture>

### Documents side by side

Drag a tab to the edge of the pages to read up to four documents side by side in one tab, or show one document twice to read two parts of it at once. They can scroll and zoom together, keeping the same pages beside each other.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/side-by-side-dark.webp">
  <img alt="Two chapters, on the Sun and on the Milky Way, side by side in one window" src="docs/images/side-by-side-light.webp">
</picture>

### Present from a PDF

**View > Presentation** (F5) shows one page at a time, as large as the screen allows, with the transitions and timings a deck exported from PowerPoint or Beamer comes with. With a projector or a second screen, the audience sees the pages and you see the presenter view: the next page, the page's notes and a timer.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/presenter-dark.webp">
  <img alt="The presenter view: the page on screen, the next page, the notes from the page’s annotations and a timer" src="docs/images/presenter-light.webp">
</picture>

### Make all kinds of annotations

Highlight, underline, strike out or squiggle text, leave a note, draw with the pen, add lines, arrows, rectangles and ellipses, or type in a text box. Select text and a small bar offers the tools you use most, with no need to pick one first. Every tool has 18 preset colours, a colour of your own and an opacity.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/annotations-dark.webp">
  <img alt="A page with highlights, an underline, a text box and an arrow; the quick tools over selected text; and the list of the document’s annotations beside it" src="docs/images/annotations-light.webp">
</picture>

### Keep track of every comment

The annotation list shows every comment in a document. Search, sort and filter them by type, colour or author, and the pages show only what the list shows. Reply to a comment or edit it right in the list, or select several and change or delete them together.

### Organise a document with bookmarks

Press **Ctrl+B** to add a bookmark where you are; selected text becomes its title. Rename bookmarks, drag them into order, nest them, give them colours, and point one at another place.

### Number pages as the book does

Give the front matter roman numerals, start the body at 1, add a prefix to the appendices. The page box then understands the book's own numbers: type `iv` to go to page iv.

### Organise pages

**Document > Organize pages** shows the pages as a grid. Drag them into another order, rotate, crop or delete them, drop in pages from other files or blank ones, replace pages with another file's, extract them into a new document, or split the document into files by page count, chapter, selected page or file size. Links, bookmarks and page labels stay with the pages they belong to, and every change can be undone.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/organize-dark.webp">
  <img alt="Organize pages: the pages of a chapter as a grid, two of them selected, and a bar over the page under the pointer" src="docs/images/organize-light.webp">
</picture>

### Combine files

Add several PDFs, pictures or e-books, see all their pages together in one grid, then reorder, rotate or remove pages before combining them into a new file. Bookmarks and page numbering come along.

### Make a PDF of pictures and e-books

Turn photos, scans, screenshots and EPUB, FB2 and MOBI books into a PDF, on their own or with PDFs among them. Each picture becomes a page of its own size or is fitted on the paper you choose, phone photos stand upright, and photos keep their quality unless you ask for a smaller file. An e-book is laid out on pages of the size you pick, with its contents as bookmarks and its links working.

### Compare two versions

**Compare** finds what changed between two versions of a document, word by word, and marks it on both, side by side: inserted, deleted and changed text each in its own colour. Pages without text, such as scans, are compared as pictures. Save either document with the differences marked, or a report listing them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/compare-dark.webp">
  <img alt="Compare: two versions of a section side by side with their differences marked, and the list of differences grouped into body text and headers and footers" src="docs/images/compare-light.webp">
</picture>

### Compress, protect and unlock

**Compress** makes a file smaller, without losing a pixel or by recompressing its pictures, and shows a page before and after before anything is saved. **Protect** gives a file a password, limits on printing, changing and copying, or both, with AES-256 encryption. **Unlock** removes them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/compress-dark.webp">
  <img alt="Compress: a file 83% smaller, with a page as it was and as it will be side by side" src="docs/images/compress-light.webp">
</picture>

### Print and export

Print with or without annotations, choosing pages by their number or their label, with a preview of every sheet. Save pages as PNG, JPEG or TIFF images, copy a page or any part of it to paste elsewhere, or save the pictures inside a document as files, JPEG pictures without losing any quality.

### Annotations that work everywhere

What you write in Lectrix opens as you made it in Acrobat, in Edge, Chrome and Firefox, and in Foxit. **Document > Repair annotations** fixes annotations made in other apps that show wrongly, or not at all, elsewhere.


## How Lectrix compares

### Tools

| | Lectrix | Acrobat Pro | FineReader PDF | Foxit PDF Editor | PDF-XChange Editor | Okular | SumatraPDF⁶ | PdfCraft⁷ |
| --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **The app** | | | | | | | | |
| Price | Free | $19.99 a month¹ | $99 a year² | From $10.99 a month, or $209.99 once | Free³, or $62 once | Free | Free | Free |
| Open source | ✅ | ❌ | ❌ | ❌ | ❌ | ✅ | ✅ | ✅ |
| Windows | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| macOS | ✅ | ✅ | Fewer tools² | ✅ | ❌ | Test builds only⁴ | ❌ | ✅ |
| Linux | ✅ | ❌ | ❌ | ❌ | ❌ | ✅ | ❌ | ✅ |
| Windows download | 9.0 MB | 1.7 GB | Not published⁵ | Not published⁵ | 402 MB | 164 MB⁴ | 11 MB | 130 MB |
| **What Lectrix does** | | | | | | | | |
| Annotations | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Edit bookmarks | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ |
| Page labels | ✅ | ✅ | ❌ | ✅ | ✅ | ❌ | ❌ | ✅ |
| Combine files | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ |
| Create PDFs from pictures | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ |
| Organise pages | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ |
| Compress | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ |
| Compare documents | ✅ | ✅ | Corporate² | ✅ | Plus³ | ❌ | ❌ | ✅ |
| Add and remove passwords | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ |
| Fill forms | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ |
| Make forms | ✅ | ✅ | ✅ | ✅ | Plus³ | ❌ | ❌ | ✅ |
| **What Lectrix doesn't do yet** | | | | | | | | |
| Recognise text in scans (OCR) | Planned | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ |
| Digital signatures | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ |
| Edit the text on a page | Planned | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ |
| Redaction | Planned | ✅ | ✅ | ✅ | ✅ | ❌ | ❌ | ✅ |

1. On a yearly plan. Acrobat Reader is free: it reads, annotates, fills forms and signs.
2. Standard edition for Windows. The Corporate edition, which adds Compare, is $165 a year. The macOS version is $69 a year and has fewer PDF tools.
3. The free version puts a watermark on files changed with paid tools. Compare and making forms need Editor Plus, $79 once.
4. KDE's own Windows build; KDE recommends the Microsoft Store version. On macOS there are only untested nightly builds.
5. They ask for 1.6 GB (FineReader) and 7.5 GB (Foxit) of free disk space.
6. Version 3.6.1. Version 3.7, in pre-release, adds combining and organising pages, compression, passwords, form filling, digital signatures and redaction.
7. Version 0.23.2, an alpha. Its makers say that it can't yet edit existing text reliably or recognise text beyond the Latin script.

### Everyday use

Much of the work on Lectrix goes into how its tools feel, not only into what they do.

| | Lectrix | Acrobat Pro | FineReader PDF | Foxit PDF Editor | PDF-XChange Editor | Okular | SumatraPDF | PdfCraft⁷ |
| --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| First page of a 1,000-page book on screen⁸ | 0.7 s | 0.9 s | 1.2 s | Not tested¹¹ | 1.1 s | 1.8 s | 0.4 s | 1.4 s |
| Tools over selected text, of your choice | ✅ | A fixed set | ❌ | A fixed set | ❌ | ❌ | ❌ | A fixed set |
| Annotation toolbar at any edge of the window | ✅ | ❌ | ❌ | ❌ | Classic interface¹⁰ | ✅ | ❌ | ✅ |
| Change any keyboard shortcut | ✅ | ❌ | OCR Editor only⁹ | ✅ | ✅ | ✅ | ✅ | ❌ |
| Dark pages for reading at night | ✅ | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ | ✅ |
| Brightness, contrast and sepia | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| Documents side by side in one window | Up to four, scrolling and zooming together | One document split in two | ❌ | Not documented¹¹ | ✅ | ❌ | ❌ | Two |
| Presenter view on a second screen | ✅ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| No ads, upgrade prompts or sign-in | ✅ | ❌ | ✅ | ❌ | ❌ | ✅ | ✅ | ✅ |

8. From launch until the page is on screen, measured the same way for every app on one laptop: the median of three runs after a first one.
9. FineReader's PDF editor has fixed shortcuts; only its OCR Editor lets you change them.
10. In PDF-XChange's classic interface, toolbars can be docked at any edge; its default ribbon stays at the top.
11. Foxit was not installed for these tests, and its manual doesn't say.

Tested with Acrobat Pro 24.1, FineReader PDF 16, PDF-XChange Editor 11.1, Okular 26.08, SumatraPDF 3.6.1 and PdfCraft 0.23.2 on Windows 11. PdfCraft was run only for the speed test: the rest of its column comes from its documentation and source code.

Checked in October 2026 against each maker's website, and PdfCraft in December 2026; prices are in US dollars, for one user. Found something out of date? Please [open an issue](https://github.com/pan4ratte/lectrix/issues).


## Download and install

Get the latest version from the [releases page](https://github.com/pan4ratte/lectrix/releases/latest), and pick the file for your system:

| System | File | Requires |
| --- | --- | --- |
| Windows | `Lectrix_…_x64-setup.exe` | Windows 10, version 1809 or later, or Windows 11; 64-bit |
| macOS, Apple Silicon | `Lectrix_…_aarch64.dmg` | macOS 26 |
| macOS, Intel | `Lectrix_…_x64.dmg` | macOS 15 or later |
| Debian, Ubuntu and their relatives | `Lectrix_…_amd64.deb` | Debian 13, Ubuntu 24.04, or later |
| Fedora and its relatives | `Lectrix-….x86_64.rpm` | Fedora 40 or later |
| Any other Linux | `Lectrix_…_amd64.AppImage` | glibc 2.39 or later; 64-bit |

The builds are not signed with a Microsoft or Apple certificate yet, so the first install asks for one more step:

* **Windows:** if SmartScreen says "Windows protected your PC", choose **More info**, then **Run anyway**.
* **macOS:** the first launch is blocked. Allow it in **System Settings > Privacy & Security** with **Open Anyway**.

After that Lectrix updates itself: it tells you when a new version is out and shows what it brings before you install it. [CHANGELOG.md](CHANGELOG.md) lists the changes in every version.

Lectrix is developed on Windows first. The macOS and Linux builds are newer and less tested. On macOS, the versions above are the ones each build is made on: the Apple Silicon build has its automatic tests run there, the Intel build has none yet, and older versions of macOS are untried.


## Contributing

Found a bug, or something that looks wrong on your system? Please [open an issue](https://github.com/pan4ratte/lectrix/issues), and attach the PDF that shows the problem if you can share it.

Pull requests are welcome too. [CONTRIBUTING.md](CONTRIBUTING.md) explains how to build Lectrix, run its tests and find your way around the code.


## About the author

My name is Mark Ingrem. I build various tools for scientific research, and add-ons that make life easier for people using Obsidian and other programs. More of my projects can be found on my [GitHub](https://github.com/pan4ratte) page.

If Lectrix is useful to you, you can support its development on [Ko-fi](https://ko-fi.com/pan4ratte), or with a card issued in Russia on [CloudTips](https://pay.cloudtips.ru/p/c0e8eac4).


## Licence and third-party software

Lectrix is free software under the [GNU AGPL v3](LICENSE) or any later version. Its app icon and PDF file icon are not covered by that licence: they are © Mark Ingrem, all rights reserved.

* [MuPDF](https://mupdf.com) PDF engine — AGPL-3.0
* [Tauri](https://tauri.app) app shell — MIT or Apache-2.0
* [Svelte](https://svelte.dev), [Tailwind CSS](https://tailwindcss.com) and [Bits UI](https://bits-ui.com) — MIT
* [Lucide](https://lucide.dev) icons — ISC
* [Google Sans](https://github.com/googlefonts/googlesans) font — SIL OFL 1.1
* Colours adapted from [Neo](https://github.com/x0aa7i/obsidian-neo), a theme for Obsidian — MIT

The full list is in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

The screenshots show pages of [*Astronomy*](https://openstax.org/details/books/astronomy) by Andrew Fraknoi, David Morrison and Sidney C. Wolff (OpenStax, 2016), under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). For the screenshots, its bookmarks were tidied, page labels and annotations were added, and a few words were changed in the second version that Compare shows.
