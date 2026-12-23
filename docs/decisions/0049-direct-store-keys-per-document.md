# 0049: A direct object is a store key in its own document alone, and a font's character cache is filled under its lock

- Status: accepted
- Date: 2026-12-23

## Context

CI's Linux job (informational tests) had been failing `forms.rs` since Fill & Sign. One
test unwrapped a fill that a runner without a CJK font refuses. At c26600b the test
program also crashed (`SIGSEGV`). In WSL Ubuntu 24.04 the forms tests crashed with heap
corruption (`malloc(): unaligned tcache chunk`, or a segfault) in 7 of 200 runs at f42fbeb,
and in about 1 of 40 at c26600b. They never crashed on one test thread. The crash came from
the tests that only build the sample form, so neither Fill & Sign nor the e-book work
caused it.

Each text field's appearance asks MuPDF for the map of a standard font (`standard_font` in
`forms/appearance.rs`). Lectrix builds a direct font dictionary
(`<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>`) and
calls `pdf_load_font` with it. MuPDF keeps the loaded font in the store under that
dictionary. A context and its clones share one store, so every Lectrix thread uses the
same store. A direct object can't be hashed (`pdf_make_hash_key` takes only indirect
ones), so `fz_find_item` walks the store and compares keys by content
(`pdf_cmp_key`, `pdf_objcmp`). Every document's copy of the dictionary therefore matched the
first one stored. Documents on different threads got one `pdf_font_desc` and one
`fz_font`, and used them at the same time. The walk also read other documents'
dictionaries while their threads could change them. A font's caches are filled lazily,
some without a lock: `fz_encode_character` allocates a page of its character cache before
it takes the FreeType lock, so two threads can each allocate it, lose one, and read an
entry that hasn't been written yet. Giving each test's dictionary a unique dummy key
stopped the crashes (0 in 400 runs), which isolated the shared font as the cause.

The same happens to any direct object alike in two documents open at once: a font dictionary inline in
a page's or a form's resources, an inline colour space or function.

## Decision

1. **The fork's `mupdf-sys` patches `pdf_cmp_key` at build time** (`folio_patches.rs`, as
   ADR 0036 does; plain patch in
   `docs/upstream/mupdf-1.27.2-direct-keys-and-font-encoding-cache.patch`): two keys bound
   to different documents never match, and only then is their content compared. A lookup
   no longer reads another document's objects, and documents no longer share what is
   loaded from their direct objects. Keys bound to no document, such as names, match as
   before. A closed document's entries already leave the store (`pdf_empty_store` in
   `pdf_drop_document_imp`), so a new document at the same address can't find them.
2. **`fz_encode_character` reads and fills its cache under the FreeType lock**, as
   `fz_advance_glyph` already does. The cache page is allocated outside the lock, so the
   allocator never runs while the lock is held, and a page allocated for nothing is freed.
3. **Lectrix reads each standard font's map once for the process** (`standard_font`). The
   map is the same in every document, and loading the font again for each field only
   filled the store.
4. `text_in_other_scripts_is_written_with_fonts_that_have_it` allows the one refusal its
   comment allowed (the CJK address, on a system without a CJK font) and checks that only
   those characters are refused.

## Results

The forms tests in WSL Ubuntu 24.04 (debug build, 14 tests on as many threads):

- Before: 7 crashes in 200 runs at f42fbeb; about 1 in 40 at c26600b.
- The fork patch alone, without Lectrix's cache: 0 in 400.
- Lectrix's cache alone, on the old fork: 0 in 400.

## Alternatives considered

- **Only Lectrix's cache.** It ends the crash in the tests, but documents whose own inline
  font dictionaries are alike would still share fonts across threads.
- **Adding the font dictionary to the document as an indirect object.** Its store key would
  then be hashed per document, but every fill would add an object to the file, which is
  left behind when the field's own font is used.
- **A lock around every font load.** Doesn't stop the fonts being shared. It would
  serialize page drawing as well, since drawing loads fonts.
- **Atomic or locked fills of every lazily filled font cache.** The glyph box cache
  (`get_gid_bbox`) and the digest (`fz_font_digest`) are filled the same way. Nothing has
  been seen to fail from them, and the glyph box cache is on the drawing path, so they are
  left as a known gap (`docs/status/known-gaps.md`) until a measurement or a failure
  calls for them. (Closed by ADR 0050.)
