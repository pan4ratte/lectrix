# 0050: A font's glyph boxes and digest are read and filled under the allocator's lock

- Status: accepted
- Date: 2026-12-24

## Context

ADR 0049 left one gap: MuPDF fills a font's cache of glyph boxes (`get_gid_bbox` in
`font.c`) and its digest (`fz_font_digest`) without a lock, while threads that draw a
document's pages share its fonts. It was thought to cost a leak or a wrong box at worst.

It is worse. `get_gid_bbox` publishes the table of the cache's parts before clearing it, so
another thread can follow a wild pointer. The callers then write each box in place, one
coordinate at a time. A test with eight threads asking for the boxes of a font just loaded
(`threads_sharing_a_font_read_whole_glyph_boxes` in `ffi/mod.rs`) failed in 16 of 20 runs
on Windows: 10 read a wrong box and 6 crashed. Nothing has been seen to fail in the app,
where interpreting a page has usually filled the cache before the page is drawn.

## Decision

The fork's `mupdf-sys` patches `font.c` at build time (`folio_patches.rs`, as ADR 0049
does; plain patch in `docs/upstream/mupdf-1.27.2-glyph-box-cache.patch`):

1. A box is computed into a local value, then copied into the cache under a lock, and read
   from it under the same lock. The cache's parts are allocated and cleared outside the
   lock, and one allocated for nothing is freed.
2. The digest is computed outside the lock and copied under it.
3. The lock is the allocator's (`FZ_LOCK_ALLOC`), not the FreeType lock ADR 0049 took. It
   is held for a copy of a few bytes, while the FreeType lock is held for as long as a
   glyph takes to render, and drawing asks for a box for every glyph. It is also the last
   in MuPDF's lock order, so it can be taken whatever else is held.

## Results

- The race test on Windows (release): 16 of 20 runs failed before, 0 of 20 after. On
  Linux (WSL Ubuntu 24.04, debug), with the patch: 0 of 15, and 0 of 30 runs of the forms
  tests.
- Drawing (`pdf-cli bench`, 60 pages, three runs each, old and new in turn): the mean
  render is 2.8 to 2.9 ms before and after on the generated 500-page file, and 3.2 to
  4.0 ms before against 3.2 to 3.3 ms after on the 2,881-page dictionary. It draws on one
  thread; drawing on several was not measured.
- One cached box costs 32 ns instead of 19 on one thread. When threads do nothing but ask
  for boxes, the lock is contended: 0.24 µs each on four threads and 0.9 µs on eight,
  instead of about 0.026. Even at that rate, a page of 5,000 glyphs would take 4.5 ms more.

## Alternatives considered

- **The FreeType lock,** as in ADR 0049: a lookup would wait for other threads' glyphs to
  render.
- **Atomic pointers and a lock only to fill.** Reads would not contend, but a box is four
  floats and is replaced in place, so each would need a flag published after it. MuPDF has
  no portable atomics to build that on.
