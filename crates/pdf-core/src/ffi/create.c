/*
 * Pictures made into pages (Create PDF, section 6.16, ADR 0047): the MuPDF calls behind
 * crates/pdf-core/src/create/picture.rs. A picture file is read as MuPDF's image document
 * reads it (source/cbz/muimg.c): TIFF, PNM, BMP and JBIG2 files page by page, every other
 * kind as one image. Where each page's picture goes is decided in Rust; here it is loaded,
 * and drawn on a new page of the document with pdf_add_image, which keeps JPEG, JPEG 2000
 * and fax data as the file has it and stores everything else uncompressed, for the save to
 * compress.
 *
 * Every function catches MuPDF's errors (fz_try), so its longjmp never crosses a Rust frame.
 */
#include "mupdf/fitz.h"
#include "mupdf/pdf.h"
#include "shim.h"

typedef struct
{
	/* Pixels. */
	int w, h;
	/* The resolution MuPDF gives it (fz_image_resolution): its own, or a default. */
	int xres, yres;
	/* MuPDF's orientation (fz_image_orientation: 0 or 1 upright, 2 to 4 turned, 5 to 8
	 * mirrored), and the matrix that turns the unit square so (y down). */
	int orientation;
	float orient[6];
} lectrix_picture_facts;

/* The subimage loader of a kind read page by page, as muimg.c chooses it. */
typedef fz_pixmap *(subimage_fn)(fz_context *, const unsigned char *, size_t, int);

static subimage_fn *subimage_loader(fz_context *ctx, int format, const unsigned char *data, size_t len, int *count)
{
	switch (format)
	{
	case FZ_IMAGE_TIFF:
		*count = fz_load_tiff_subimage_count(ctx, data, len);
		return fz_load_tiff_subimage;
	case FZ_IMAGE_PNM:
		*count = fz_load_pnm_subimage_count(ctx, data, len);
		return fz_load_pnm_subimage;
	case FZ_IMAGE_JBIG2:
		*count = fz_load_jbig2_subimage_count(ctx, data, len);
		return *count > 1 ? fz_load_jbig2_subimage : NULL;
	case FZ_IMAGE_BMP:
		*count = fz_load_bmp_subimage_count(ctx, data, len);
		return fz_load_bmp_subimage;
	default:
		*count = 1;
		return NULL;
	}
}

/* The kind of picture `data` is (enum fz_image_type, FZ_IMAGE_UNKNOWN if none MuPDF
 * knows), and how many pages it has. */
int lectrix_picture_count(fz_context *ctx, const unsigned char *data, size_t len, int *format, int *count, lectrix_error *err)
{
	*format = FZ_IMAGE_UNKNOWN;
	*count = 0;
	fz_try(ctx)
	{
		if (len >= 8)
			*format = fz_recognize_image_format(ctx, (unsigned char *)data);
		if (*format != FZ_IMAGE_UNKNOWN)
			(void)subimage_loader(ctx, *format, data, len, count);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* Loads page `index` of the picture in `data`, with its facts; lectrix_image_drop
 * (images.c) lets it go. A TIFF of one page is loaded whole, so its orientation is kept. */
int lectrix_picture_load(fz_context *ctx, const unsigned char *data, size_t len, int index, fz_image **out, lectrix_picture_facts *facts, lectrix_error *err)
{
	fz_buffer *buffer = NULL;
	fz_pixmap *pixmap = NULL;
	fz_image *image = NULL;
	fz_matrix m;
	int format, count;
	subimage_fn *load;

	*out = NULL;
	fz_var(buffer);
	fz_var(pixmap);
	fz_var(image);
	fz_try(ctx)
	{
		if (len < 8)
			fz_throw(ctx, FZ_ERROR_FORMAT, "not a picture");
		format = fz_recognize_image_format(ctx, (unsigned char *)data);
		load = subimage_loader(ctx, format, data, len, &count);
		if (index < 0 || index >= count)
			fz_throw(ctx, FZ_ERROR_ARGUMENT, "the picture has no page %d", index);
		if (load && count > 1)
		{
			pixmap = load(ctx, data, len, index);
			image = fz_new_image_from_pixmap(ctx, pixmap, NULL);
		}
		else
		{
			buffer = fz_new_buffer_from_copied_data(ctx, data, len);
			image = fz_new_image_from_buffer(ctx, buffer);
		}
		facts->w = image->w;
		facts->h = image->h;
		fz_image_resolution(image, &facts->xres, &facts->yres);
		facts->orientation = fz_image_orientation(ctx, image);
		m = fz_image_orientation_matrix(ctx, image);
		facts->orient[0] = m.a;
		facts->orient[1] = m.b;
		facts->orient[2] = m.c;
		facts->orient[3] = m.d;
		facts->orient[4] = m.e;
		facts->orient[5] = m.f;
		*out = image;
		image = NULL;
	}
	fz_always(ctx)
	{
		fz_drop_image(ctx, image);
		fz_drop_pixmap(ctx, pixmap);
		fz_drop_buffer(ctx, buffer);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}

/* Adds a page of `w` x `h` points at the end of `doc` that draws `image` with the matrix
 * `m` (PDF user space, from the image's unit square). */
int lectrix_picture_add_page(fz_context *ctx, pdf_document *doc, fz_image *image, float w, float h, const float m[6], lectrix_error *err)
{
	pdf_obj *ref = NULL;
	pdf_obj *resources = NULL;
	pdf_obj *page = NULL;
	fz_buffer *contents = NULL;

	fz_var(ref);
	fz_var(resources);
	fz_var(page);
	fz_var(contents);
	fz_try(ctx)
	{
		ref = pdf_add_image(ctx, doc, image);
		/* MuPDF's device colour spaces are ICC profiles in this build, which
		 * pdf_add_image would embed in every picture's image. A picture without a profile
		 * of its own gets the device colour space, as Acrobat writes it; one with its own
		 * profile keeps it. */
		if (image->colorspace == fz_device_rgb(ctx))
			pdf_dict_put(ctx, ref, PDF_NAME(ColorSpace), PDF_NAME(DeviceRGB));
		else if (image->colorspace == fz_device_gray(ctx))
			pdf_dict_put(ctx, ref, PDF_NAME(ColorSpace), PDF_NAME(DeviceGray));
		else if (image->colorspace == fz_device_cmyk(ctx))
			pdf_dict_put(ctx, ref, PDF_NAME(ColorSpace), PDF_NAME(DeviceCMYK));
		resources = pdf_new_dict(ctx, doc, 1);
		pdf_dict_puts(ctx, pdf_dict_put_dict(ctx, resources, PDF_NAME(XObject), 1), "Im0", ref);
		contents = fz_new_buffer(ctx, 64);
		fz_append_printf(ctx, contents, "q %g %g %g %g %g %g cm /Im0 Do Q\n", m[0], m[1], m[2], m[3], m[4], m[5]);
		page = pdf_add_page(ctx, doc, fz_make_rect(0, 0, w, h), 0, resources, contents);
		/* Upright pages carry no /Rotate, as Acrobat writes them. */
		pdf_dict_del(ctx, page, PDF_NAME(Rotate));
		pdf_insert_page(ctx, doc, -1, page);
	}
	fz_always(ctx)
	{
		pdf_drop_obj(ctx, page);
		pdf_drop_obj(ctx, resources);
		pdf_drop_obj(ctx, ref);
		fz_drop_buffer(ctx, contents);
	}
	fz_catch(ctx)
		return lectrix_caught(ctx, err);
	return 0;
}
