/*
 * E-books laid out on pages (Create PDF, section 6.16, ADR 0048): the MuPDF calls behind
 * crates/pdf-core/src/create/ebook. A book is a set of files: those of the zip it came as,
 * if it came as one, under the files Rust made or corrected, which win. MuPDF lays it out
 * as an EPUB, and its PDF device draws each page into the new document, so text stays text.
 *
 * Every function catches MuPDF's errors (fz_try), so its longjmp never crosses a Rust frame.
 */
#include "mupdf/fitz.h"
#include "mupdf/pdf.h"
#include "shim.h"
#include <string.h>

/* The zip file at `path`; lectrix_zip_drop lets it go. */
int lectrix_zip_open(fz_context *ctx, const char *path, fz_archive **out, lectrix_error *err)
{
	*out = NULL;
	fz_try(ctx)
		*out = fz_open_zip_archive(ctx, path);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

void lectrix_zip_drop(fz_context *ctx, fz_archive *zip)
{
	fz_drop_archive(ctx, zip);
}

int lectrix_zip_count(fz_context *ctx, fz_archive *zip, int *count, lectrix_error *err)
{
	fz_try(ctx)
		*count = fz_count_archive_entries(ctx, zip);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* The name of entry `index`, the zip's own; NULL if it has none. */
int lectrix_zip_name(fz_context *ctx, fz_archive *zip, int index, const char **name, lectrix_error *err)
{
	fz_try(ctx)
		*name = fz_list_archive_entry(ctx, zip, index);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* What the entry `name` holds, for lectrix_buffer_drop to let go; NULL if there is none. */
int lectrix_zip_read(fz_context *ctx, fz_archive *zip, const char *name, fz_buffer **out, unsigned char **data, size_t *len, lectrix_error *err)
{
	*out = NULL;
	*data = NULL;
	*len = 0;
	fz_try(ctx)
	{
		*out = fz_try_read_archive_entry(ctx, zip, name);
		if (*out)
			*len = fz_buffer_storage(ctx, *out, data);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

void lectrix_buffer_drop(fz_context *ctx, fz_buffer *buffer)
{
	fz_drop_buffer(ctx, buffer);
}

/* `text` of `len` bytes in `encoding` (an IANA name MuPDF knows, or an error) as UTF-8, a
 * NUL-terminated string in a buffer for lectrix_buffer_drop. */
int lectrix_text_decode(fz_context *ctx, const char *encoding, const unsigned char *text, int len, fz_buffer **out, unsigned char **data, size_t *size, lectrix_error *err)
{
	fz_buffer *buffer = NULL;

	*out = NULL;
	fz_var(buffer);
	fz_try(ctx)
	{
		fz_text_decoder decoder;
		int bound;
		fz_init_text_decoder(ctx, &decoder, encoding);
		bound = decoder.decode_bound(&decoder, (unsigned char *)text, len);
		buffer = fz_new_buffer(ctx, (size_t)bound + 1);
		(void)fz_buffer_storage(ctx, buffer, data);
		decoder.decode(&decoder, (char *)*data, (unsigned char *)text, len);
		*size = strlen((const char *)*data);
		*out = buffer;
		buffer = NULL;
	}
	fz_always(ctx)
		fz_drop_buffer(ctx, buffer);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* Opens the book of `count` files (`names`, `data`, `lens`; copied) over those of `zip`
 * (NULL for none, kept while the book is open). fz_drop_document lets it go. */
int lectrix_ebook_open(fz_context *ctx, fz_archive *zip, int count, const char **names, const unsigned char **data, const size_t *lens, fz_document **out, lectrix_error *err)
{
	fz_archive *all = NULL;
	fz_archive *own = NULL;
	int i;

	*out = NULL;
	fz_var(all);
	fz_var(own);
	fz_try(ctx)
	{
		all = fz_new_multi_archive(ctx);
		if (zip)
			fz_mount_multi_archive(ctx, all, zip, NULL);
		own = fz_new_tree_archive(ctx, NULL);
		for (i = 0; i < count; i++)
			fz_tree_archive_add_data(ctx, own, names[i], data[i], lens[i]);
		/* (The archive mounted last is asked first.) */
		fz_mount_multi_archive(ctx, all, own, NULL);
		*out = fz_open_document_with_stream_and_dir(ctx, "application/epub+zip", NULL, all);
	}
	fz_always(ctx)
	{
		fz_drop_archive(ctx, own);
		fz_drop_archive(ctx, all);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

void lectrix_ebook_drop(fz_context *ctx, fz_document *book)
{
	fz_drop_document(ctx, book);
}

/* Says how pages are to be: `w` x `h` points, text of `em` points. */
int lectrix_ebook_layout(fz_context *ctx, fz_document *book, float w, float h, float em, lectrix_error *err)
{
	fz_try(ctx)
		fz_layout_document(ctx, book, w, h, em);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* Lays a chapter out, and says how many pages it has. */
int lectrix_ebook_count_pages(fz_context *ctx, fz_document *book, int chapter, int *pages, lectrix_error *err)
{
	fz_try(ctx)
		*pages = fz_count_chapter_pages(ctx, book, chapter);
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* What letters may stand out of their line, in points. */
#define SLACK 3

typedef void (lectrix_link_fn)(void *arg, float x0, float y0, float x1, float y1, const char *uri);

/* Draws a page of the book on a new page at the end of `pdf`, and tells `link` of every
 * link on it (its rectangle from the page's top left corner). Nothing is drawn in the
 * `margin` at the top and the bottom: MuPDF draws the background of a paragraph that goes on
 * over the page's end into it. */
int lectrix_ebook_add_page(fz_context *ctx, fz_document *book, int chapter, int number, float margin, pdf_document *pdf, lectrix_link_fn *link, void *arg, lectrix_error *err)
{
	fz_page *page = NULL;
	fz_device *dev = NULL;
	pdf_obj *resources = NULL;
	pdf_obj *obj = NULL;
	fz_buffer *contents = NULL;
	fz_link *links = NULL;
	fz_link *l;
	fz_path *room = NULL;

	fz_var(room);
	fz_var(page);
	fz_var(dev);
	fz_var(resources);
	fz_var(obj);
	fz_var(contents);
	fz_var(links);
	fz_try(ctx)
	{
		fz_rect box;
		page = fz_load_chapter_page(ctx, book, chapter, number);
		box = fz_bound_page(ctx, page);
		dev = pdf_page_write(ctx, pdf, box, &resources, &contents);
		if (margin > SLACK)
		{
			room = fz_new_path(ctx);
			fz_rectto(ctx, room, box.x0, box.y0 + margin - SLACK, box.x1, box.y1 - margin + SLACK);
			fz_clip_path(ctx, dev, room, 0, fz_identity, fz_infinite_rect);
		}
		fz_run_page_contents(ctx, page, dev, fz_identity, NULL);
		if (margin > SLACK)
			fz_pop_clip(ctx, dev);
		fz_close_device(ctx, dev);
		obj = pdf_add_page(ctx, pdf, box, 0, resources, contents);
		/* Upright pages carry no /Rotate, as the pictures' pages (create.c). */
		pdf_dict_del(ctx, obj, PDF_NAME(Rotate));
		pdf_insert_page(ctx, pdf, -1, obj);
		links = fz_load_links(ctx, page);
		for (l = links; l; l = l->next)
			link(arg, l->rect.x0, l->rect.y0, l->rect.x1, l->rect.y1, l->uri);
	}
	fz_always(ctx)
	{
		fz_drop_link(ctx, links);
		fz_drop_path(ctx, room);
		fz_drop_device(ctx, dev);
		pdf_drop_obj(ctx, obj);
		pdf_drop_obj(ctx, resources);
		fz_drop_buffer(ctx, contents);
		fz_drop_page(ctx, page);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* Where `uri`, a place in the book ("chapter.xhtml#id"), is: its chapter (-1 if there is no
 * such place), the page of the chapter, and how far down that page's text it is. */
int lectrix_ebook_find(fz_context *ctx, fz_document *book, const char *uri, int *chapter, int *page, float *y, lectrix_error *err)
{
	fz_try(ctx)
	{
		fz_link_dest dest = fz_resolve_link_dest(ctx, book, uri);
		*chapter = dest.loc.chapter;
		*page = dest.loc.page;
		*y = dest.y;
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* Gives the images of `pdf` that MuPDF wrote with one of its device profiles, having none
 * of their own, the device colour space instead (as create.c does for pictures). */
int lectrix_plain_image_colours(fz_context *ctx, pdf_document *pdf, lectrix_error *err)
{
	pdf_obj *spaces[3] = { NULL, NULL, NULL };
	pdf_obj *names[3];
	pdf_obj *obj = NULL;
	int i, k, n;

	names[0] = PDF_NAME(DeviceGray);
	names[1] = PDF_NAME(DeviceRGB);
	names[2] = PDF_NAME(DeviceCMYK);
	fz_var(obj);
	fz_try(ctx)
	{
		/* (The profile already written, if it was; or one no object refers to, which the
		 * save leaves out.) */
		spaces[0] = pdf_add_colorspace(ctx, pdf, fz_device_gray(ctx));
		spaces[1] = pdf_add_colorspace(ctx, pdf, fz_device_rgb(ctx));
		spaces[2] = pdf_add_colorspace(ctx, pdf, fz_device_cmyk(ctx));
		n = pdf_count_objects(ctx, pdf);
		for (i = 1; i < n; i++)
		{
			obj = pdf_load_object(ctx, pdf, i);
			if (pdf_name_eq(ctx, pdf_dict_get(ctx, obj, PDF_NAME(Subtype)), PDF_NAME(Image)))
			{
				pdf_obj *space = pdf_dict_get(ctx, obj, PDF_NAME(ColorSpace));
				for (k = 0; k < 3; k++)
				{
					if (pdf_is_indirect(ctx, space) && pdf_is_indirect(ctx, spaces[k]) && pdf_to_num(ctx, space) == pdf_to_num(ctx, spaces[k]))
					{
						pdf_dict_put(ctx, obj, PDF_NAME(ColorSpace), names[k]);
						break;
					}
				}
			}
			pdf_drop_obj(ctx, obj);
			obj = NULL;
		}
	}
	fz_always(ctx)
	{
		pdf_drop_obj(ctx, obj);
		for (k = 0; k < 3; k++)
			pdf_drop_obj(ctx, spaces[k]);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}
