# Lectrix patches to the vendored `mupdf` crate

Base: messense/mupdf-rs @ `537d50556ee8e4abf2435f81357dfef3c145d883` (crate version 0.8.0,
MuPDF 1.27.2). Rationale: `docs/decisions/0001-mupdf-binding-coverage.md`.

Only the `mupdf` crate is vendored (Rust source only). `mupdf-sys` and MuPDF's C sources
are fetched from upstream at the same commit.

| # | Files | Change |
|---|-------|--------|
| 1 | `src/raw.rs` (new), `src/lib.rs` (one `pub mod raw;` line) | Public raw-pointer accessors (`as_raw_ptr`) on `Context`, `Device`, `Document`, `Page`, `PdfDocument`, `PdfPage`, `PdfAnnotation`, `PdfObject`, so Lectrix's `pdf-core/src/ffi/` can call MuPDF APIs the wrapper lacks. |
| 2 | `Cargo.toml` | Standalone manifest; features trimmed (no JS, OCR, HTML/EPUB/XPS/CBZ/SVG, DOCX output). Lectrix builds it without `system-fonts` (ADR 0005). |
| 3 | `src/raw.rs` | `PdfDocument::from_raw_owned`, so `pdf-core/src/ffi/stream.rs` can wrap a document it opened from its own file stream (ADR 0003). |
| 4 | `src/font.rs` | `Font::from_static_bytes_with_index` public and available without `system-fonts`, so Lectrix's font index (ADR 0005) can hand installed fonts to MuPDF without copying them. |
| 5 | `src/pdf/document.rs` | `PdfDocument::permissions` and `PdfWriteOptions::permissions` keep the named bits of `/P` (`from_bits_truncate`). Upstream used `from_bits`, which refuses the reserved bits every real file sets: `PdfDocument::permissions` then granted every permission, so restricted files were editable, and `PdfWriteOptions::permissions` panicked. |
| 6 | `src/pdf/document.rs` | `PdfWriteOptions::set_use_object_streams` and `set_compression_effort` (with their getters), for Compress's save (ADR 0027). |
| 7 | `src/text_page.rs` (`TextChar::inner` `pub(crate)`), `src/raw.rs` | `TextChar::font_ptr`, the character's `fz_font` without taking a reference, so `pdf-core/src/text.rs` can tell a page's fonts apart cheaply (ADR 0043). |

To rebase onto a newer upstream: copy upstream `src/`, `LICENSE`, `README.md`, re-apply
the rows above, update both commit hashes, and bump `third_party/mupdf-include/` to the
matching MuPDF headers.
