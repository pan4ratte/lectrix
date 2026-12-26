# Third-party notices

Lectrix is licensed under AGPL-3.0-or-later (see `LICENSE`). It includes or links the
following third-party components. Every one has an AGPL-compatible license,
but for some of the hyphenation patterns, which are data under the LPPL (below).

| Component | License | Use |
| --- | --- | --- |
| MuPDF 1.27.2 (Artifex Software) and its bundled third-party libraries (freetype, harfbuzz, jbig2dec, lcms2mt, openjpeg, zlib, brotli, gumbo, extract, mujs; its libjpeg is replaced by libjpeg-turbo, below) | AGPL-3.0 (MuPDF); FTL/MIT/BSD-style/zlib/ISC (third-party; mujs, the JavaScript of forms, ISC, ADR 0039) | PDF engine, statically linked via `mupdf-sys` |
| Hyphenation patterns of the tex-hyphen project (CTAN 2025.06.02; their authors, language by language), bundled in MuPDF | MIT, BSD or similar for most; LPPL 1.x for Russian, Turkish, Swedish, Thai, Catalan and Icelandic; LGPL (or MPL or GPL, by choice) for Hungarian, Armenian and Latvian (each file's own notice: `resources/hyphen/license` in MuPDF) | dividing words of e-books at line ends (section 6.16, ADR 0048). Data, used unchanged; in earlier releases too, unused |
| MuPDF public headers (`third_party/mupdf-include/`) | AGPL-3.0 | compiling the FFI shim |
| `mupdf`, `mupdf-sys` crates (messense/mupdf-rs) | AGPL-3.0 | Rust bindings; `mupdf` vendored with patches in `third_party/mupdf-rs/`; `mupdf-sys` built from Lectrix's fork (pan4ratte/mupdf-rs), which patches MuPDF's JPEG 2000 and JPEG decoding and its reading of text from fonts without a ToUnicode map, and its layout of e-books, at build time (ADR 0008, ADR 0024, ADR 0029, ADR 0048) |
| libjpeg-turbo's decoder and MozJPEG's encoder, as MozJPEG 4 (the libjpeg-turbo Project, Mozilla and others; built by the `mozjpeg-sys` crate) | IJG AND BSD-3-Clause AND Zlib | JPEG decoding in MuPDF, statically linked in place of MuPDF's bundled libjpeg (ADR 0024), and JPEG encoding in Compress (ADR 0027). This software is based in part on the work of the Independent JPEG Group. |
| Tauri, tauri-build, tauri-plugin-dialog, tauri-plugin-single-instance | MIT OR Apache-2.0 | app shell |
| tauri-plugin-updater, and through it reqwest, hyper, rustls, ring, rustls-platform-verifier, minisign-verify and zip | MIT, Apache-2.0, ISC (ring: Apache-2.0 AND ISC) | updates from GitHub releases (ADR 0011); ring also checks and makes digital signatures (section 6.17, ADR 0051, 0052) |
| des, rc2, and through them cipher and inout; zeroize | MIT OR Apache-2.0 | reading certificate files with old encryption, and wiping keys and passwords from memory (section 6.17, ADR 0052) |
| rustls-native-certs | Apache-2.0 OR ISC OR MIT | the certificates Linux and macOS trust, to check digital signatures (section 6.17); already in the app through the updater |
| tauri-plugin-clipboard-manager, and through it arboard, image (its PNG and BMP codecs), clipboard-win and error-code (Windows), x11rb and wl-clipboard-rs (Linux) | MIT OR Apache-2.0; BSL-1.0 (clipboard-win, error-code) | Copy page as image (section 6.14, ADR 0034); Prepare form's copy and paste (section 6.15, ADR 0040) |
| windows | MIT OR Apache-2.0 | DirectWrite installed-font index (`pdf-core` `platform` module, ADR 0005) |
| webview2-com, windows-core | MIT OR Apache-2.0 | WebView2 memory target level while minimized (app `platform` module, ADR 0002) |
| thiserror | MIT OR Apache-2.0 | error types |
| serde, serde_json | MIT OR Apache-2.0 | IPC serialization |
| semver | MIT OR Apache-2.0 | comparing versions, to tell the first start after an update |
| ts-rs | MIT | generated TypeScript IPC types (build/test time) |
| uuid | MIT OR Apache-2.0 | annotation `/NM` identifiers |
| unicode-normalization | (MIT OR Apache-2.0) AND Unicode-3.0 | search without accents (`pdf-core` `fold` module) |
| png | MIT OR Apache-2.0 | page image encoding, and pages exported as PNG (section 6.14) |
| tiff, and through it weezl and flate2 | MIT; MIT OR Apache-2.0 | pages exported as TIFF (section 6.14, ADR 0034) |
| quick-xml | MIT | reading XFDF form data (section 6.15, ADR 0044) and e-books (section 6.16, ADR 0048); already in the app through Tauri's plist reader |
| clap | MIT OR Apache-2.0 | `pdf-cli` argument parsing |
| cc | MIT OR Apache-2.0 | build-time C compilation |
| Svelte, SvelteKit, Vite | MIT | frontend |
| Tailwind CSS | MIT | styling |
| Bits UI | MIT | headless UI primitives |
| Lucide icons (`@lucide/svelte`) | ISC | icons |
| The GitHub mark from Simple Icons 16.34.0 | CC0-1.0 (the mark is GitHub's trademark) | About dialog's source code button, copied into `AboutDialog.svelte` |
| Google Sans 14.000 (The Google Sans Project Authors), Latin, Cyrillic and Greek build | OFL-1.1 | UI font, bundled into the frontend (ADR 0009); license text in `src/lib/assets/fonts/OFL.txt` |

Test-only tools (not distributed): pdfjs-dist (Apache-2.0), @napi-rs/canvas (MIT),
pypdfium2 (Apache-2.0 / BSD-3-Clause), pyHanko (MIT), numpy (BSD-3-Clause), Pillow (MIT-CMU), qpdf
(Apache-2.0), webdriverio (MIT), tauri-driver (Apache-2.0 / MIT), Microsoft Edge WebDriver
(downloaded at test time, Microsoft license).

Build-only tools (not distributed): NASM (BSD-2-Clause), which assembles libjpeg-turbo's
SIMD code; `nasm-rs` and `dunce` (MIT OR Apache-2.0), which `mozjpeg-sys` builds with.

`THIRD_PARTY_LICENSES.md` lists every Rust crate compiled into `lectrix.exe` and every npm
package bundled into its frontend, with their license texts. It is generated by
`python tests/licenses/notices.py` (which also checks that each license is
AGPL-compatible; CI runs it with `--check`) and installed next to the app.

The Lectrix app icon, PDF file icon and file symbol (the drawing in
`src/lib/components/FileSymbol.svelte`) are © 2026 Mark Ingrem, all rights reserved. They
are not covered by the AGPL-3.0-or-later licence, and are included in Lectrix's builds and
installers by permission (`design/README.md`).

Design sources (not distributed): `design/yaru/` holds versions of Lectrix's app icon and
PDF file icon derived from the Yaru icon theme (the Yaru authors, CC BY-SA 4.0); its
`LICENSE.md` names the originals and the changes (ADR 0013).

The app's colours (`src/app.css`) are adapted from Neo, a theme for Obsidian by ABDO
(x0aa7i/obsidian-neo, MIT, Copyright (c) 2023): its light and Midnight palettes, retinted
to Lectrix blue (ADR 0014).

`src-tauri/windows/installer.nsi` is a modified copy of the Tauri bundler's NSIS template
(Tauri, MIT OR Apache-2.0; ADR 0007).
