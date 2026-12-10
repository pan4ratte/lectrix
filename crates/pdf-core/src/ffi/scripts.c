/*
 * Scripts in forms (section 6.15, ADR 0039): MuPDF's JavaScript turned on for a document,
 * its events (alerts, links, print, mail, menu items) handed to Lectrix, and the field
 * events Lectrix runs (keystroke on commit, validate, format, calculate, mouse up, page
 * open and close).
 *
 * Every call that runs a script catches MuPDF's errors (shim.c explains why), and
 * gathers what the scripts write to MuPDF's debug output (their errors, console.println)
 * into `log`, a string the caller frees with lectrix_free_string, for Lectrix's log.
 */
#include <string.h>
#include "mupdf/fitz.h"
#include "mupdf/pdf.h"
#include "shim.h"

/* One event of a document's scripts, flattened for Rust. */
typedef struct lectrix_script_event {
	int type; /* PDF_DOCUMENT_EVENT_* */
	/* An alert's message, a link's address, a menu item's name. */
	const char *text;
	/* An alert's title, icon (PDF_ALERT_ICON_*) and buttons (PDF_ALERT_BUTTON_GROUP_*). */
	const char *title;
	int icon;
	int buttons;
	/* An alert's checkbox ("Do not show this message again"), if it has one. */
	int has_check_box;
	const char *check_box_message;
	int checked;
	/* What Rust answers to an alert: the button (PDF_ALERT_BUTTON_*) and the checkbox. */
	int button_pressed;
	int finally_checked;
} lectrix_script_event;

typedef void (lectrix_script_event_fn)(void *data, lectrix_script_event *evt);
typedef void (lectrix_script_free_fn)(void *data);

/* What MuPDF keeps as the callback's data: Rust's function and its data. */
typedef struct script_events {
	lectrix_script_event_fn *on_event;
	lectrix_script_free_fn *on_free;
	void *data;
} script_events;

static void script_event(fz_context *ctx, pdf_document *doc, pdf_doc_event *evt, void *data)
{
	script_events *events = data;
	lectrix_script_event out;
	memset(&out, 0, sizeof out);
	out.type = evt->type;
	switch (evt->type)
	{
	case PDF_DOCUMENT_EVENT_ALERT:
	{
		pdf_alert_event *alert = pdf_access_alert_event(ctx, evt);
		out.text = alert->message;
		out.title = alert->title;
		out.icon = alert->icon_type;
		out.buttons = alert->button_group_type;
		out.has_check_box = alert->has_check_box;
		out.check_box_message = alert->check_box_message;
		out.checked = alert->initially_checked;
		out.button_pressed = alert->button_pressed;
		out.finally_checked = alert->initially_checked;
		events->on_event(events->data, &out);
		alert->button_pressed = out.button_pressed;
		alert->finally_checked = out.finally_checked;
		return;
	}
	case PDF_DOCUMENT_EVENT_LAUNCH_URL:
		out.text = pdf_access_launch_url_event(ctx, evt)->url;
		break;
	case PDF_DOCUMENT_EVENT_EXEC_MENU_ITEM:
		out.text = pdf_access_exec_menu_item_event(ctx, evt);
		break;
	default:
		break;
	}
	events->on_event(events->data, &out);
}

static void script_free(fz_context *ctx, void *data)
{
	script_events *events = data;
	if (!events)
		return;
	events->on_free(events->data);
	fz_free(ctx, events);
}

/*
 * Hands the document's script events to `on_event` with `data`, which MuPDF keeps until
 * the document is dropped or this is called again; then `on_free` is called with it.
 */
int lectrix_pdf_set_script_events(fz_context *ctx, pdf_document *doc,
	lectrix_script_event_fn *on_event, lectrix_script_free_fn *on_free, void *data,
	lectrix_error *err)
{
	script_events *events = NULL;
	fz_var(events);
	fz_try(ctx)
	{
		events = fz_malloc_struct(ctx, script_events);
		events->on_event = on_event;
		events->on_free = on_free;
		events->data = data;
		pdf_set_doc_event_callback(ctx, doc, script_event, script_free, events);
	}
	fz_catch(ctx)
	{
		/* MuPDF did not take it: the caller still owns `data`. */
		fz_free(ctx, events);
		return lectrix_caught(ctx, err);
	}
	return 0;
}

/*
 * Stops handing the document's script events on, and frees what was set (MuPDF does not
 * when it drops a document). Never throws.
 */
void lectrix_pdf_clear_script_events(fz_context *ctx, pdf_document *doc)
{
	pdf_set_doc_event_callback(ctx, doc, NULL, NULL, NULL);
}

/* The `data` given to lectrix_pdf_set_script_events, or NULL. */
void *lectrix_pdf_script_events_data(fz_context *ctx, pdf_document *doc)
{
	script_events *events = pdf_get_doc_event_callback_data(ctx, doc);
	return events ? events->data : NULL;
}

/* Whether the document's scripts are on. */
int lectrix_pdf_js_on(fz_context *ctx, pdf_document *doc)
{
	return pdf_js_supported(ctx, doc);
}

void lectrix_free_string(fz_context *ctx, char *s)
{
	fz_free(ctx, s);
}

/* Debug output gathered while a script runs. */
typedef struct gathered {
	fz_buffer *buf;
	fz_output *out;
} gathered;

static void gather_start(fz_context *ctx, gathered *g)
{
	g->buf = fz_new_buffer(ctx, 256);
	fz_try(ctx)
		g->out = fz_new_output_with_buffer(ctx, g->buf);
	fz_catch(ctx)
	{
		fz_drop_buffer(ctx, g->buf);
		g->buf = NULL;
		fz_rethrow(ctx);
	}
	fz_set_stddbg(ctx, g->out);
}

/* Puts MuPDF's debug output back and gives what was gathered to `log` (NULL if none).
 * Never throws. */
static void gather_end(fz_context *ctx, gathered *g, char **log)
{
	fz_set_stddbg(ctx, NULL);
	if (log)
		*log = NULL;
	if (!g->buf)
		return;
	fz_try(ctx)
	{
		fz_close_output(ctx, g->out);
		if (log && fz_buffer_storage(ctx, g->buf, NULL) > 0)
			*log = fz_strdup(ctx, fz_string_from_buffer(ctx, g->buf));
	}
	fz_always(ctx)
	{
		fz_drop_output(ctx, g->out);
		fz_drop_buffer(ctx, g->buf);
	}
	fz_catch(ctx)
		fz_report_error(ctx);
	g->buf = NULL;
	g->out = NULL;
}

/*
 * Turns the document's scripts on (running its document-level scripts, then `prelude`, if
 * not NULL: Lectrix's own script, run once as scripts come on) or off.
 */
int lectrix_pdf_set_js(fz_context *ctx, pdf_document *doc, int on, const char *prelude,
	char **log, lectrix_error *err)
{
	gathered g = { NULL, NULL };
	int rc = 0;
	fz_try(ctx)
	{
		gather_start(ctx, &g);
		if (on)
		{
			int was_on = doc->js != NULL;
			pdf_enable_js(ctx, doc);
			if (!was_on && prelude && doc->js)
				pdf_js_execute(doc->js, "Lectrix", prelude, NULL);
		}
		else
			pdf_disable_js(ctx, doc);
	}
	fz_catch(ctx)
		rc = lectrix_caught(ctx, err);
	gather_end(ctx, &g, log);
	return rc;
}

/*
 * The field's keystroke script, as it runs when a value is committed (willCommit): sets
 * `accepted` to 0 if the script refuses `value`, else `changed` to the value the script
 * made of it (freed with lectrix_free_string; NULL if none). A field without one accepts
 * it.
 */
int lectrix_pdf_field_commit_keystroke(fz_context *ctx, pdf_document *doc, pdf_obj *field,
	const char *value, int *accepted, char **changed, char **log, lectrix_error *err)
{
	gathered g = { NULL, NULL };
	pdf_keystroke_event evt;
	int rc = 0;
	memset(&evt, 0, sizeof evt);
	evt.value = value;
	evt.change = "";
	evt.selStart = 0;
	evt.selEnd = 0;
	evt.willCommit = 1;
	*accepted = 1;
	*changed = NULL;
	fz_try(ctx)
	{
		gather_start(ctx, &g);
		*accepted = pdf_field_event_keystroke(ctx, doc, field, &evt);
		if (*accepted)
		{
			*changed = evt.newValue;
			evt.newValue = NULL;
		}
	}
	fz_always(ctx)
	{
		fz_free(ctx, evt.newChange);
		fz_free(ctx, evt.newValue);
	}
	fz_catch(ctx)
		rc = lectrix_caught(ctx, err);
	gather_end(ctx, &g, log);
	return rc;
}

/*
 * The field's validate script: sets `accepted` to 0 if it refuses `value`, and `changed`
 * to the value the script made of it, if any (freed with lectrix_free_string).
 */
int lectrix_pdf_field_validate(fz_context *ctx, pdf_document *doc, pdf_obj *field,
	const char *value, int *accepted, char **changed, char **log, lectrix_error *err)
{
	gathered g = { NULL, NULL };
	int rc = 0;
	*accepted = 1;
	*changed = NULL;
	fz_try(ctx)
	{
		gather_start(ctx, &g);
		*accepted = pdf_field_event_validate(ctx, doc, field, value, changed);
	}
	fz_catch(ctx)
		rc = lectrix_caught(ctx, err);
	gather_end(ctx, &g, log);
	return rc;
}

/*
 * The field's format script: sets `shown` to the text it makes of the field's value for
 * display (freed with lectrix_free_string), or NULL if the field has none.
 */
int lectrix_pdf_field_format(fz_context *ctx, pdf_document *doc, pdf_obj *field,
	char **shown, char **log, lectrix_error *err)
{
	gathered g = { NULL, NULL };
	int rc = 0;
	*shown = NULL;
	fz_try(ctx)
	{
		gather_start(ctx, &g);
		*shown = pdf_field_event_format(ctx, doc, field);
	}
	fz_catch(ctx)
		rc = lectrix_caught(ctx, err);
	gather_end(ctx, &g, log);
	return rc;
}

/* Runs the calculation scripts of the fields in the form's calculation order (/CO). */
int lectrix_pdf_calculate_form(fz_context *ctx, pdf_document *doc, char **log, lectrix_error *err)
{
	gathered g = { NULL, NULL };
	int rc = 0;
	fz_try(ctx)
	{
		gather_start(ctx, &g);
		pdf_calculate_form(ctx, doc);
	}
	fz_catch(ctx)
		rc = lectrix_caught(ctx, err);
	gather_end(ctx, &g, log);
	return rc;
}

static void clean_fields(fz_context *ctx, pdf_obj *fields, int depth)
{
	int i, n;
	if (depth > 32)
		return;
	n = pdf_array_len(ctx, fields);
	for (i = 0; i < n; i++)
	{
		pdf_obj *field = pdf_array_get(ctx, fields, i);
		pdf_clean_obj(ctx, field);
		clean_fields(ctx, pdf_dict_get(ctx, field, PDF_NAME(Kids)), depth + 1);
	}
}

/*
 * Takes away what MuPDF keeps to do after scripts changed fields: the dirty mark on each
 * field and widget a script set, which would have MuPDF draw the widget anew (over the
 * appearance Lectrix drew, ADR 0038) the next time its page is loaded or the file saved,
 * and the flag that would have it run the calculations again then.
 */
int lectrix_pdf_settle_form(fz_context *ctx, pdf_document *doc, lectrix_error *err)
{
	int rc = 0;
	fz_try(ctx)
	{
		clean_fields(ctx, pdf_dict_getp(ctx, pdf_trailer(ctx, doc), "Root/AcroForm/Fields"), 0);
		doc->recalculate = 0;
	}
	fz_catch(ctx)
		rc = lectrix_caught(ctx, err);
	return rc;
}

/*
 * Runs page `number`'s open (`open` nonzero) or close action.
 */
int lectrix_pdf_page_event(fz_context *ctx, pdf_document *doc, int number, int open,
	char **log, lectrix_error *err)
{
	gathered g = { NULL, NULL };
	pdf_page *page = NULL;
	int rc = 0;
	fz_var(page);
	fz_try(ctx)
	{
		gather_start(ctx, &g);
		page = pdf_load_page(ctx, doc, number);
		if (open)
			pdf_page_event_open(ctx, page);
		else
			pdf_page_event_close(ctx, page);
	}
	fz_always(ctx)
		fz_drop_page(ctx, (fz_page *)page);
	fz_catch(ctx)
		rc = lectrix_caught(ctx, err);
	gather_end(ctx, &g, log);
	return rc;
}

/*
 * Runs the mouse-up action of the widget with object number `num` on page `number` (its
 * /A, else /AA /U), as a click on it does. Sets `found` to 0 if the page has no such
 * widget.
 */
int lectrix_pdf_widget_mouse_up(fz_context *ctx, pdf_document *doc, int number, int num,
	int *found, char **log, lectrix_error *err)
{
	gathered g = { NULL, NULL };
	pdf_page *page = NULL;
	int rc = 0;
	*found = 0;
	fz_var(page);
	fz_try(ctx)
	{
		pdf_annot *widget;
		gather_start(ctx, &g);
		page = pdf_load_page(ctx, doc, number);
		for (widget = pdf_first_widget(ctx, page); widget; widget = pdf_next_widget(ctx, widget))
		{
			if (pdf_to_num(ctx, pdf_annot_obj(ctx, widget)) == num)
			{
				pdf_obj *obj = pdf_annot_obj(ctx, widget);
				*found = 1;
				/* MuPDF runs a Mouse Up action without setting up the event, so
				 * event.target would be whatever the last event left (or undefined);
				 * Acrobat has it be the field clicked, with its value. */
				pdf_js_event_init(doc->js, obj, pdf_field_value(ctx, obj), 0);
				pdf_annot_event_up(ctx, widget);
				break;
			}
		}
	}
	fz_always(ctx)
		fz_drop_page(ctx, (fz_page *)page);
	fz_catch(ctx)
		rc = lectrix_caught(ctx, err);
	gather_end(ctx, &g, log);
	return rc;
}
