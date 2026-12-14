# 0046: Linux and macOS list installed fonts with fc-list and by reading font files

- Status: accepted (amends ADR 0005, point 4)
- Date: 2026-12-14

## Context

ADR 0005 built an index of installed fonts. On Windows, DirectWrite's system font set fills
it. Other platforms listed no fonts "until Phase 6, which adds fontconfig (Linux) and Core
Text (macOS)" behind the `SystemFonts` trait. Without it, on Linux and macOS:

- non-embedded fonts other than the base 14 render with MuPDF's substitutes;
- non-embedded CJK text has no glyphs;
- form fields (ADR 0038) fall back to a short list of well-known font files;
- a typed signature in Fill & Sign (ADR 0045) can't use a handwriting font, because none
  is found.

The user asked for the last of these to be closed (2026-12-14), and it can only be closed
by the index.

Binding fontconfig needs `fontconfig-sys` or hand-written FFI, plus the library's headers
at build time. Core Text needs `core-text` and `core-foundation`, or Objective-C FFI. Both
are new dependencies for three properties per face (names, weight and width, style) and a
path.

## Decision

`platform` gets one implementation for both systems, `ScannedFonts`:

- **Linux:** `fc-list --format` with the file, face index, PostScript name, weight, width,
  slant and families of every face, read from fontconfig's cache. Fontconfig's weights
  and widths are mapped to OpenType's as fontconfig's `FcWeightToOpenType` does. Named
  instances of variable fonts are left out, since their index is past the file's faces;
  the file's own face stands for them. When `fc-list` is missing or fails, Lectrix falls
  back to the scan below.
- **macOS, and Linux without fontconfig:** the font files of the system's and the user's
  font folders are read: `/System/Library/Fonts` and `/Library/Fonts`, and
  `~/Library/Fonts` on macOS; `/usr/share/fonts`, `/usr/local/share/fonts`,
  `$XDG_DATA_HOME/fonts`, `~/.local/share/fonts` and `~/.fonts` on Linux. Each face of a
  `.ttf`, `.otf`, `.ttc` or `.otc` file gives:
  - its families from the `name` table: the typographic family (16), else the legacy one
    (1), English first;
  - its PostScript name (6);
  - weight and width from `OS/2`;
  - its style from `OS/2`'s `fsSelection`, else `head`'s `macStyle`.

  Only the table directory and these three tables are read, never the glyphs.

`fonts/scan.rs` holds the scan and the `fc-list` parser. Both are portable and tested on
every platform: on Windows, the scan of `C:\Windows\Fonts` finds Arial, its bold italic
and Times New Roman's PostScript name as DirectWrite does. The index, its matching and
everything that uses it are unchanged. Windows keeps DirectWrite.

## Consequences

- Linux and macOS render non-embedded fonts with the installed fonts, as Windows does.
  Their non-embedded CJK text shows. Form fields and Fill & Sign find their fonts there,
  and typed signatures can use the handwriting fonts installed.
- No new dependency, and nothing needed at build time.
- On Linux, `fc-list` costs a process start, tens of milliseconds, on the warm-up thread.
  The scan on macOS reads a few kilobytes from each of some hundreds of files, also on the
  warm-up thread; a first page that needs a font waits for it, as on Windows.
- Fonts that fontconfig's configuration adds outside the usual folders are found on Linux
  through `fc-list`, not by the scan. Fonts that macOS downloads on demand (in its asset
  store) are not found.

## Alternatives considered

- **fontconfig and Core Text through their libraries,** as ADR 0005 planned: exact, but
  two new dependencies and their headers at build time, for what `fc-list` and three
  tables give.
- **The scan on Linux too:** no process, but it misses fonts fontconfig's configuration
  adds elsewhere, and a system with thousands of fonts reads them all at every start
  where fontconfig keeps a cache.
- **Bundling a handwriting font** for typed signatures, which would close only that gap:
  the user chose installed fonts only (2026-12-13).
