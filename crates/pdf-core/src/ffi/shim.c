/*
 * Lectrix FFI shim: MuPDF calls the `mupdf` crate does not wrap.
 *
 * MuPDF reports errors with setjmp/longjmp. A longjmp must never unwind through Rust
 * frames, so every call that can throw is wrapped here in fz_try/fz_catch and turned
 * into a return code plus a copied message.
 */
#include <stdint.h>
#include <string.h>
#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#else
#include <errno.h>
#include <unistd.h>
#endif
#include "mupdf/fitz.h"
#include "mupdf/pdf.h"
#include "shim.h"

int lectrix_caught(fz_context *ctx, lectrix_error *err)
{
	err->code = fz_caught(ctx);
	fz_strlcpy(err->message, fz_caught_message(ctx), sizeof err->message);
	/* Never 0, so callers can test for success with `== 0`. */
	return err->code ? err->code : -1;
}

const char *lectrix_mupdf_version(void)
{
	return FZ_VERSION;
}

/*
 * 1 if these headers match the linked library. fz_new_context passes the header
 * FZ_VERSION, and the library refuses (returns NULL) when it differs from its own.
 */
int lectrix_mupdf_headers_match_library(void)
{
	fz_context *ctx = fz_new_context(NULL, NULL, FZ_STORE_UNLIMITED);
	if (!ctx)
		return 0;
	fz_drop_context(ctx);
	return 1;
}

int lectrix_pdf_enable_journal(fz_context *ctx, pdf_document *doc, lectrix_error *err)
{
	fz_try(ctx)
		pdf_enable_journal(ctx, doc);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

int lectrix_pdf_undo(fz_context *ctx, pdf_document *doc, lectrix_error *err)
{
	fz_try(ctx)
		pdf_undo(ctx, doc);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

int lectrix_pdf_redo(fz_context *ctx, pdf_document *doc, lectrix_error *err)
{
	fz_try(ctx)
		pdf_redo(ctx, doc);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * Starts an operation with no name. Its changes are folded into the previous journal
 * step when it ends, or kept out of the history when there is none: they are not an undo
 * step of their own. End it with pdf_end_operation.
 */
int lectrix_pdf_begin_implicit_operation(fz_context *ctx, pdf_document *doc, lectrix_error *err)
{
	fz_try(ctx)
		pdf_begin_implicit_operation(ctx, doc);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* Writes the current position (0 = original document) and the step count. */
int lectrix_pdf_undoredo_state(fz_context *ctx, pdf_document *doc, int *current, int *steps, lectrix_error *err)
{
	fz_try(ctx)
		*current = pdf_undoredo_state(ctx, doc, steps);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* Copies the name of journal step `step` into `buf` (empty if the step has no name). */
int lectrix_pdf_undoredo_step(fz_context *ctx, pdf_document *doc, int step, char *buf, size_t len, lectrix_error *err)
{
	fz_try(ctx)
	{
		const char *name = pdf_undoredo_step(ctx, doc, step);
		fz_strlcpy(buf, name ? name : "", len);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * Sets the data of stream object `num` to `data` (raw: still encoded, so its /Filter stays
 * valid), like pdf_update_stream(..., compressed = 1). The object must have been created
 * in the journal operation in progress, or the document must have no journal.
 *
 * MuPDF records the first change to each object in an operation by scanning every change
 * already recorded in it, so copying thousands of objects in one undo step is quadratic
 * (inserting a 2,881-page book took minutes). An object created in the operation needs no
 * record of later changes: undo removes it whole, with its stream. So the journal is set
 * aside for this one write.
 */
int lectrix_pdf_set_new_stream(fz_context *ctx, pdf_document *doc, int num, const unsigned char *data, size_t len, lectrix_error *err)
{
	pdf_journal *journal = doc->journal;
	fz_buffer *buf = NULL;
	pdf_obj *ref = NULL;
	fz_var(buf);
	fz_var(ref);
	doc->journal = NULL;
	fz_try(ctx)
	{
		buf = fz_new_buffer_from_copied_data(ctx, data, len);
		ref = pdf_new_indirect(ctx, doc, num, 0);
		pdf_update_stream(ctx, doc, ref, buf, 1);
	}
	fz_always(ctx)
	{
		doc->journal = journal;
		pdf_drop_obj(ctx, ref);
		fz_drop_buffer(ctx, buf);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * Asks MuPDF to write a new appearance stream for `annot` at its next pdf_update_annot.
 * Without this, an annotation that has no appearance only gets a local one for display,
 * which is never saved (repair needs a saved one, AGENTS.md section 5.3).
 */
int lectrix_pdf_dirty_annot(fz_context *ctx, pdf_annot *annot, lectrix_error *err)
{
	fz_try(ctx)
		pdf_dirty_annot(ctx, annot);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * 1 in `*incremental` if `obj` (indirect) was created or changed since the document was
 * opened: it is in the incremental section, so no object from the file shares it.
 */
int lectrix_pdf_obj_is_incremental(fz_context *ctx, pdf_obj *obj, int *incremental, lectrix_error *err)
{
	fz_try(ctx)
		*incremental = pdf_obj_is_incremental(ctx, obj);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * Draws one annotation on `dev`, as pdf_run_page_annots draws each of a page's: so a page
 * can be drawn without some of its annotations (the ones the annotation list filters out).
 */
int lectrix_pdf_run_annot(fz_context *ctx, pdf_annot *annot, fz_device *dev, lectrix_error *err)
{
	fz_try(ctx)
		pdf_run_annot(ctx, annot, dev, fz_identity, NULL);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * Draws a page as it prints (section 6.12): its contents, its annotations (unless
 * `annots` is 0) and its form fields, each with the 'Print' usage, so annotations without
 * the Print flag and optional content hidden for printing are left out.
 */
int lectrix_pdf_run_page_for_print(fz_context *ctx, pdf_page *page, fz_device *dev, int annots, lectrix_error *err)
{
	fz_try(ctx)
	{
		pdf_run_page_contents_with_usage(ctx, page, dev, fz_identity, "Print", NULL);
		if (annots)
			pdf_run_page_annots_with_usage(ctx, page, dev, fz_identity, "Print", NULL);
		pdf_run_page_widgets_with_usage(ctx, page, dev, fz_identity, "Print", NULL);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * A read-only fz_stream over an operating-system file handle that the caller opened.
 *
 * MuPDF's own file stream (fz_open_file) opens files without FILE_SHARE_DELETE on
 * Windows, so the file cannot be replaced while the document is open. Lectrix opens the
 * handle itself with read and delete sharing (crates/pdf-core/src/ffi/stream.rs), which
 * lets an atomic save rename the new file over the open one (ADR 0003). The callbacks
 * mirror MuPDF's file stream (source/fitz/stream-open.c).
 */
typedef struct lectrix_os_stream
{
#ifdef _WIN32
	HANDLE handle;
#else
	int fd;
#endif
	/* The file ends here for the reader, though it goes on (a signed revision); -1 to
	 * read all of it. */
	int64_t limit;
	unsigned char buffer[65536];
} lectrix_os_stream;

static int lectrix_os_next(fz_context *ctx, fz_stream *stm, size_t max)
{
	lectrix_os_stream *state = stm->state;
	size_t n, most = sizeof state->buffer;
	(void)max; /* only a hint */
	if (state->limit >= 0)
	{
		if (stm->pos >= state->limit)
			return EOF;
		if ((int64_t)most > state->limit - stm->pos)
			most = (size_t)(state->limit - stm->pos);
	}
#ifdef _WIN32
	DWORD got = 0;
	if (!ReadFile(state->handle, state->buffer, (DWORD)most, &got, NULL))
		fz_throw(ctx, FZ_ERROR_SYSTEM, "read error (Windows error %lu)", GetLastError());
	n = got;
#else
	ssize_t got;
	do
		got = read(state->fd, state->buffer, most);
	while (got < 0 && errno == EINTR);
	if (got < 0)
		fz_throw(ctx, FZ_ERROR_SYSTEM, "read error: %s", strerror(errno));
	n = (size_t)got;
#endif
	stm->rp = state->buffer;
	stm->wp = state->buffer + n;
	stm->pos += (int64_t)n;
	if (n == 0)
		return EOF;
	return *stm->rp++;
}

/* fz_seek has already turned SEEK_CUR into SEEK_SET, so whence is 0 or 2 here. */
static void lectrix_os_seek(fz_context *ctx, fz_stream *stm, int64_t offset, int whence)
{
	lectrix_os_stream *state = stm->state;
	if (state->limit >= 0 && whence == SEEK_END)
	{
		offset += state->limit;
		whence = SEEK_SET;
	}
#ifdef _WIN32
	LARGE_INTEGER distance, position;
	DWORD method = whence == SEEK_END ? FILE_END : whence == SEEK_CUR ? FILE_CURRENT : FILE_BEGIN;
	distance.QuadPart = offset;
	if (!SetFilePointerEx(state->handle, distance, &position, method))
		fz_throw(ctx, FZ_ERROR_SYSTEM, "cannot seek (Windows error %lu)", GetLastError());
	stm->pos = position.QuadPart;
#else
	off_t position = lseek(state->fd, (off_t)offset, whence);
	if (position < 0)
		fz_throw(ctx, FZ_ERROR_SYSTEM, "cannot seek: %s", strerror(errno));
	stm->pos = (int64_t)position;
#endif
	stm->rp = state->buffer;
	stm->wp = state->buffer;
}

static void lectrix_os_close(intptr_t handle)
{
#ifdef _WIN32
	CloseHandle((HANDLE)handle);
#else
	close((int)handle);
#endif
}

static void lectrix_os_drop(fz_context *ctx, void *state_)
{
	lectrix_os_stream *state = state_;
#ifdef _WIN32
	lectrix_os_close((intptr_t)state->handle);
#else
	lectrix_os_close((intptr_t)state->fd);
#endif
	fz_free(ctx, state);
}

/*
 * Opens a PDF from `handle` (a Windows HANDLE or a POSIX file descriptor, opened for
 * reading). Ownership of the handle always passes to this function: it is closed when
 * the document is dropped, or here on failure. With `limit` 0 or more, the file is read as
 * if it ended there: an incrementally saved file up to an earlier save.
 */
int lectrix_pdf_open_os_handle(fz_context *ctx, intptr_t handle, int64_t limit, pdf_document **out, lectrix_error *err)
{
	lectrix_os_stream *state = NULL;
	fz_stream *stm = NULL;
	int stream_owns_handle = 0;
	fz_var(state);
	fz_var(stm);
	fz_var(stream_owns_handle);
	*out = NULL;
	fz_try(ctx)
	{
		state = fz_malloc_struct(ctx, lectrix_os_stream);
		state->limit = limit;
#ifdef _WIN32
		state->handle = (HANDLE)handle;
#else
		state->fd = (int)handle;
#endif
		/* From here on the state (and the handle) is released by lectrix_os_drop, even if
		 * fz_new_stream fails. */
		stream_owns_handle = 1;
		stm = fz_new_stream(ctx, state, lectrix_os_next, lectrix_os_drop);
		stm->seek = lectrix_os_seek;
		*out = pdf_open_document_with_stream(ctx, stm);
	}
	fz_always(ctx)
		fz_drop_stream(ctx, stm); /* the document keeps its own reference */
	fz_catch(ctx)
	{
		if (!stream_owns_handle)
			lectrix_os_close(handle);
		return lectrix_caught(ctx, err);
	}
	return 0;
}

/*
 * Rebuilds the cross-reference table from the objects in the file, as MuPDF does by itself
 * when it cannot read the table (pdf_repair_xref is what its own on-demand repair calls).
 * For files whose table reads without an error but leads nowhere: a last section that names
 * itself as the previous one is read alone (pdf_read_xref_sections stops at the recursion
 * with a warning), so the catalog is missing and the document has no pages. Afterwards the
 * document counts as repaired (pdf_was_repaired), so it is saved in full.
 */
int lectrix_pdf_repair(fz_context *ctx, pdf_document *doc, lectrix_error *err)
{
	fz_try(ctx)
		pdf_repair_xref(ctx, doc);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* 1 if MuPDF had to repair the file's cross-reference table when opening it. */
int lectrix_pdf_was_repaired(fz_context *ctx, pdf_document *doc, int *repaired, lectrix_error *err)
{
	fz_try(ctx)
		*repaired = pdf_was_repaired(ctx, doc);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * The PDF version the file's header declares (17 for 1.7), and whether the file starts
 * with a linearization dictionary ("fast web view").
 */
int lectrix_pdf_file_facts(fz_context *ctx, pdf_document *doc, int *version, int *linearized, lectrix_error *err)
{
	fz_try(ctx)
	{
		*version = doc->version;
		*linearized = pdf_doc_was_linearized(ctx, doc);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * How the file is encrypted, as its security handler says: *encrypted 0 for a file
 * without encryption (the rest is then left alone). `permissions` is the file's own /P,
 * whichever password opened it (pdf_document_permissions grants everything to the owner
 * password), and `method` the streams' cipher ("AES", "RC4", "None" or "Unknown"), the
 * strings' where the streams have none.
 */
int lectrix_pdf_crypt_info(fz_context *ctx, pdf_document *doc, int *encrypted, int *revision, int *length, int *permissions, char *method, size_t method_len, lectrix_error *err)
{
	fz_try(ctx)
	{
		pdf_crypt *crypt = doc->crypt;
		*encrypted = crypt != NULL;
		if (crypt)
		{
			const char *name = pdf_crypt_stream_method(ctx, crypt);
			if (!strcmp(name, "None"))
				name = pdf_crypt_string_method(ctx, crypt);
			*revision = pdf_crypt_revision(ctx, crypt);
			*length = pdf_crypt_length(ctx, crypt);
			*permissions = pdf_crypt_permissions(ctx, crypt);
			fz_strlcpy(method, name, method_len);
		}
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}


int lectrix_pdf_trim_unused_objects(pdf_document *doc);

/*
 * Writes `doc` with do_snapshot (`opts`, or as pdf_save_snapshot does when NULL) so that
 * nothing of the write stays in the document, the undo history included.
 *
 * MuPDF wraps a save in an operation, "Save document". For a file with a classic
 * cross-reference table the operation changes no object and is dropped. For one with a
 * cross-reference stream, the stream is an object that the save creates and, with
 * do_snapshot, deletes again (writexrefstream): two changes, so the operation stays in
 * the journal as a step, and Undo would undo "Save document" (nothing) while the session
 * counts it as the user's last edit. So the journal is set aside for the write: every
 * journal function returns at once without one (pdf_begin_operation, pdf_end_operation,
 * pdf_abandon_operation, pdf_add_journal_fragment in pdf-object.c). The object number the
 * stream took is left as a never-used entry at the end of the edit section
 * (pdf_delete_object), which lectrix_pdf_trim_unused_objects drops, as after an undo.
 */
static int lectrix_save_untouched(fz_context *ctx, pdf_document *doc, const char *path, const pdf_write_options *opts, lectrix_error *err)
{
	pdf_journal *journal = doc->journal;
	int failed = 0;

	doc->journal = NULL;
	fz_try(ctx)
	{
		if (opts)
			pdf_save_document(ctx, doc, path, opts);
		else
			pdf_save_snapshot(ctx, doc, path);
	}
	fz_always(ctx)
		doc->journal = journal;
	fz_catch(ctx)
		failed = lectrix_caught(ctx, err);
	lectrix_pdf_trim_unused_objects(doc);
	return failed;
}

/*
 * Crash recovery (AGENTS.md section 7). A snapshot is the document's file followed by its
 * unsaved changes as an incremental section, written without finalizing that section in
 * memory, so the document carries on as if nothing was written (undo history included).
 * The path is UTF-8; MuPDF converts it for Windows (fz_fopen_utf8).
 *
 * MuPDF's saved journals (pdf_save_journal / pdf_load_journal) would bring the undo
 * history back too, but 1.27.2 cannot load a journal that records any change:
 * pdf_deserialise_journal links its entries into the history while
 * pdf_add_journal_fragment only appends to a pending operation, so the first change throws
 * "Can't add a journal fragment absent an operation". ADR 0001 has the details.
 */
int lectrix_pdf_save_snapshot(fz_context *ctx, pdf_document *doc, const char *path, lectrix_error *err)
{
	return lectrix_save_untouched(ctx, doc, path, NULL, err);
}

/*
 * An incremental save (sections 5.4 and 7) that leaves the document as it was, as a
 * snapshot does: the file MuPDF has open, then the unsaved changes as one update.
 *
 * MuPDF's ordinary incremental save (pdf_save_document with do_incremental) moves the
 * document on to the update it wrote: doc->startxref becomes that update's
 * cross-reference offset, and with a cross-reference stream the stream's object stays in
 * the document (writexref and writexrefstream in pdf-write.c). That is right only if the
 * file written becomes the document's file. Lectrix writes to a temporary file and then
 * replaces the target, which can fail (the target is locked, or the user cancels); the
 * document then described a file that does not exist, and the next save wrote an update
 * whose /Prev was its own offset, which readers follow in a loop: no pages. After a save
 * that succeeds, the session opens the saved file anew (ADR 0003), so nothing needs the
 * document moved on.
 *
 * So this writes with do_snapshot, which makes exactly those differences in 1.27.2 (every
 * use of the flag in pdf-write.c): startxref is left alone, the cross-reference stream's
 * object is deleted again, and unsaved signatures are neither sized nor completed (Lectrix
 * makes none). Unlike pdf_save_snapshot, the second half of /ID is regenerated, as for any
 * save (dont_regenerate_id stays 0; the snapshot check in pdf_save_document allows it).
 * The header says to reach do_snapshot through the snapshot functions; they have no
 * variant that renews /ID, so check these uses again when MuPDF is upgraded
 * (journal_and_save.rs tests the behaviour).
 */
int lectrix_pdf_save_incremental(fz_context *ctx, pdf_document *doc, const char *path, lectrix_error *err)
{
	pdf_write_options opts = pdf_default_write_options;

	opts.do_incremental = 1;
	opts.do_snapshot = 1;
	return lectrix_save_untouched(ctx, doc, path, &opts, err);
}

/*
 * Drops never-used entries from the end of the document's edit section (the in-memory
 * incremental xref) and returns how many it dropped.
 *
 * Undoing a step marks the objects it created as never used (type 0), but they stay in
 * the section's length. An incremental save writes that length as the trailer's /Size
 * while writing none of those entries, so /Size runs past the highest object in the file
 * and qpdf warns. Never-used entries at the end carry nothing (no object, no stream), and
 * the section never shrinks below the older sections, so the file says the same with or
 * without them. If a redo or a new object needs them again, MuPDF grows the section back,
 * zero-filled (pdf_get_incremental_xref_entry, resize_xref_sub in pdf-xref.c).
 *
 * Nothing here can throw: it only reads and shortens MuPDF's own structures (public in
 * pdf/document.h and pdf/xref.h, checked against the library at startup).
 */
int lectrix_pdf_trim_unused_objects(pdf_document *doc)
{
	pdf_xref *xref;
	pdf_xref_subsec *sub;
	int floor = 0;
	int n, i;

	/* Only the edit section, outside any operation and when viewing the latest version. */
	if (doc->num_incremental_sections == 0 || doc->xref_base != 0 || doc->local_xref_nesting > 0)
		return 0;
	xref = &doc->xref_sections[0];
	sub = xref->subsec;
	if (sub == NULL || sub->next != NULL || sub->start != 0 || sub->len != xref->num_objects)
		return 0;
	for (i = 1; i < doc->num_xref_sections; i++)
		if (doc->xref_sections[i].num_objects > floor)
			floor = doc->xref_sections[i].num_objects;

	n = xref->num_objects;
	while (n > floor && sub->table[n - 1].type == 0 && sub->table[n - 1].obj == NULL && sub->table[n - 1].stm_buf == NULL)
		n--;
	i = xref->num_objects - n;
	sub->len = n;
	xref->num_objects = n;
	return i;
}

/* 1 if the document has changes that a save would write. */
int lectrix_pdf_has_unsaved_changes(fz_context *ctx, pdf_document *doc, int *changed, lectrix_error *err)
{
	fz_try(ctx)
		*changed = pdf_has_unsaved_changes(ctx, doc);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * Lays HTML out on pages of `width` by `height` points, `margin` from each edge, and
 * writes them to a new PDF at `path` (Compare's report). MuPDF's story engine does the
 * layout, with its built-in fonts.
 */
int lectrix_write_html_pdf(fz_context *ctx, const char *path, const char *html, const char *css,
	float width, float height, float margin, lectrix_error *err)
{
	fz_buffer *buf = NULL;
	fz_story *story = NULL;
	fz_document_writer *writer = NULL;
	fz_rect mediabox = fz_make_rect(0, 0, width, height);
	fz_rect where = fz_make_rect(margin, margin, width - margin, height - margin);

	fz_var(buf);
	fz_var(story);
	fz_var(writer);
	fz_try(ctx)
	{
		int more;
		buf = fz_new_buffer_from_copied_data(ctx, (const unsigned char *)html, strlen(html));
		story = fz_new_story(ctx, buf, css, 10, NULL);
		writer = fz_new_pdf_writer(ctx, path, "compress");
		do
		{
			fz_rect filled;
			fz_device *dev = fz_begin_page(ctx, writer, mediabox);
			more = fz_place_story(ctx, story, where, &filled);
			fz_draw_story(ctx, story, dev, fz_identity);
			fz_end_page(ctx, writer);
		}
		while (more);
		fz_close_document_writer(ctx, writer);
	}
	fz_always(ctx)
	{
		fz_drop_document_writer(ctx, writer);
		fz_drop_story(ctx, story);
		fz_drop_buffer(ctx, buf);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * What a simple (one-byte) font draws for each code, as MuPDF reads it: in ucs[code] the
 * Unicode character (0 for none, or for a glyph an embedded font lacks), in widths[code]
 * the advance in glyph space (1/1000 em). *simple is 0, and nothing is read, for any
 * other kind of font (Type0, Type3).
 */
int lectrix_pdf_simple_font_map(fz_context *ctx, pdf_document *doc, pdf_obj *font, int *simple,
	unsigned short ucs[256], float widths[256], lectrix_error *err)
{
	pdf_font_desc *desc = NULL;

	fz_var(desc);
	fz_try(ctx)
	{
		pdf_obj *subtype = pdf_dict_get(ctx, font, PDF_NAME(Subtype));
		*simple = subtype == PDF_NAME(Type1) || subtype == PDF_NAME(MMType1) || subtype == PDF_NAME(TrueType);
		if (*simple)
		{
			int i;
			desc = pdf_load_font(ctx, doc, NULL, font);
			for (i = 0; i < 256; i++)
			{
				unsigned short u = (size_t)i < desc->cid_to_ucs_len ? desc->cid_to_ucs[i] : 0;
				if (u == 0xFFFD || (desc->is_embedded && i > 0 && pdf_font_cid_to_gid(ctx, desc, i) == 0))
					u = 0;
				ucs[i] = u;
				widths[i] = (float)pdf_lookup_hmtx(ctx, desc, i).w;
			}
		}
	}
	fz_always(ctx)
		pdf_drop_font(ctx, desc);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * How many 'q' must come before a page's contents (`prepend`: they have more 'Q' than 'q')
 * and how many 'Q' after them (`append`: 'q' left open), so that what is drawn after them
 * starts from the page's initial graphics state (a flattened copy, section 6.15).
 */
int lectrix_pdf_count_q_balance(fz_context *ctx, pdf_document *doc, pdf_obj *res, pdf_obj *contents, int *prepend, int *append, lectrix_error *err)
{
	fz_try(ctx)
		pdf_count_q_balance(ctx, doc, res, contents, prepend, append);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * Draws a page's contents as pdf_run_page_contents does ("View" usage), but without the
 * form XObjects whose object numbers are in `skip` (sorted), wherever they are drawn from:
 * Fill & Sign's items being dragged (section 6.15), which the page shows lifted off it.
 * With `form` set, draws that form XObject's own content alone instead of the page's
 * (its /Matrix applied, as a Do would), on a transparent page: the items by themselves.
 *
 * The run processor draws a form XObject through its op_Do_form, also for forms inside
 * forms, so that one function pointer is swapped for a filter that calls the original.
 * The filter finds the skip list through a thread-local: rendering is synchronous on the
 * calling thread.
 */
typedef struct lectrix_skip
{
	const int *numbers;
	int count;
	void (*original)(fz_context *ctx, pdf_processor *proc, const char *name, pdf_obj *form);
} lectrix_skip;

#ifdef _MSC_VER
static __declspec(thread) const lectrix_skip *lectrix_current_skip;
#else
static _Thread_local const lectrix_skip *lectrix_current_skip;
#endif

static int lectrix_skipped(const lectrix_skip *skip, int num)
{
	int lo = 0, hi = skip->count - 1;
	while (lo <= hi)
	{
		int mid = lo + (hi - lo) / 2;
		if (skip->numbers[mid] == num)
			return 1;
		if (skip->numbers[mid] < num)
			lo = mid + 1;
		else
			hi = mid - 1;
	}
	return 0;
}

static void lectrix_skip_Do_form(fz_context *ctx, pdf_processor *proc, const char *name, pdf_obj *form)
{
	const lectrix_skip *skip = lectrix_current_skip;
	if (skip && lectrix_skipped(skip, pdf_to_num(ctx, form)))
		return;
	if (skip && skip->original)
		skip->original(ctx, proc, name, form);
}

int lectrix_pdf_run_page_skipping(fz_context *ctx, pdf_page *page, fz_device *dev, pdf_obj *form, const int *skip_numbers, int skip_count, lectrix_error *err)
{
	pdf_document *doc = page->doc;
	pdf_processor *proc = NULL;
	fz_default_colorspaces *default_cs = NULL;
	fz_path *path = NULL;
	lectrix_skip skip = { skip_numbers, skip_count, NULL };
	const lectrix_skip *before = lectrix_current_skip;
	fz_matrix ctm;
	fz_rect mediabox, cropbox, fitzbox;
	int clipped = 0, grouped = 0;

	fz_var(proc);
	fz_var(default_cs);
	fz_var(path);

	fz_try(ctx)
	{
		pdf_obj *resources, *contents;
		default_cs = pdf_load_default_colorspaces(ctx, doc, page);
		if (default_cs)
			fz_set_default_colorspaces(ctx, dev, default_cs);
		pdf_page_transform(ctx, page, &fitzbox, &ctm);
		fitzbox = fz_transform_rect(fitzbox, ctm);
		if (form)
		{
			ctm = fz_concat(pdf_dict_get_matrix(ctx, form, PDF_NAME(Matrix)), ctm);
			resources = pdf_dict_get(ctx, form, PDF_NAME(Resources));
			contents = form;
		}
		else
		{
			resources = pdf_page_resources(ctx, page);
			contents = pdf_page_contents(ctx, page);
		}
		/* As pdf-run.c reads them (its helpers are static there). */
		mediabox = pdf_dict_get_inheritable_rect(ctx, page->obj, PDF_NAME(MediaBox));
		{
			pdf_obj *box = pdf_dict_get_inheritable(ctx, page->obj, PDF_NAME(CropBox));
			cropbox = box ? pdf_to_rect(ctx, box) : mediabox;
		}
		clipped = cropbox.x0 > mediabox.x0 || cropbox.x1 < mediabox.x1 || cropbox.y0 > mediabox.y0 || cropbox.y1 < mediabox.y1;
		if (clipped)
		{
			fz_matrix page_ctm;
			pdf_page_transform(ctx, page, NULL, &page_ctm);
			path = fz_new_path(ctx);
			fz_rectto(ctx, path, cropbox.x0, cropbox.y0, cropbox.x1, cropbox.y1);
			fz_clip_path(ctx, dev, path, 1, page_ctm, fz_infinite_rect);
		}
		/* A page with transparency is drawn in a group, as MuPDF draws it (in the output
		 * intent's colour space: a page group's own /CS is left aside). */
		grouped = !form && page->transparency;
		if (grouped)
			fz_begin_group(ctx, dev, fitzbox, fz_default_output_intent(ctx, default_cs), 1, 0, 0, 1);
		proc = pdf_new_run_processor(ctx, doc, dev, ctm, -1, "View", NULL, default_cs, NULL, NULL, NULL);
		skip.original = proc->op_Do_form;
		proc->op_Do_form = lectrix_skip_Do_form;
		lectrix_current_skip = &skip;
		pdf_process_contents(ctx, proc, doc, resources, contents, NULL, NULL);
		pdf_close_processor(ctx, proc);
		if (grouped)
			fz_end_group(ctx, dev);
		if (clipped)
			fz_pop_clip(ctx, dev);
	}
	fz_always(ctx)
	{
		lectrix_current_skip = before;
		fz_drop_path(ctx, path);
		pdf_drop_processor(ctx, proc);
		fz_drop_default_colorspaces(ctx, default_cs);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/*
 * Where object `num` is in the file: its entry's type ('n' in the file itself, 'o' in an
 * object stream, 'f' free, 0 for none), generation (or place in the object stream), and
 * offset (or the object stream's number). Two revisions of a file that agree on an object's
 * entry have the same object.
 */
int lectrix_pdf_object_place(fz_context *ctx, pdf_document *doc, int num, int *type, int *gen, int64_t *offset, lectrix_error *err)
{
	*type = 0;
	*gen = 0;
	*offset = 0;
	fz_try(ctx)
	{
		if (num > 0 && num < pdf_xref_len(ctx, doc))
		{
			pdf_xref_entry *entry = pdf_get_xref_entry_no_change(ctx, doc, num);
			if (entry)
			{
				*type = entry->type;
				*gen = entry->gen;
				*offset = entry->ofs;
			}
		}
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}
