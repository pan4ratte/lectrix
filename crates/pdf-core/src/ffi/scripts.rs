//! MuPDF's JavaScript for forms (section 6.15, ADR 0039): wrappers over `scripts.c`.
//!
//! The document keeps the [`ScriptHost`] that answers its scripts' events (MuPDF holds it
//! as its event callback's data); what the scripts write to MuPDF's debug output (their
//! errors, `console.println`) goes to the host's log.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::Arc;

use mupdf::Context;
use mupdf::pdf::{PdfDocument, PdfObject};
use mupdf_sys::{fz_context, pdf_document, pdf_obj};

use super::{LectrixError, check};
use crate::error::Result;
use crate::forms::script::{
    AlertAnswer, AlertButton, AlertButtons, AlertIcon, RefusedAction, ScriptAlert, ScriptHost,
};

/// `lectrix_script_event` in `scripts.c`.
#[repr(C)]
struct RawEvent {
    kind: c_int,
    text: *const c_char,
    title: *const c_char,
    icon: c_int,
    buttons: c_int,
    has_check_box: c_int,
    check_box_message: *const c_char,
    checked: c_int,
    button_pressed: c_int,
    finally_checked: c_int,
}

type EventFn = unsafe extern "C" fn(data: *mut c_void, evt: *mut RawEvent);
type FreeFn = unsafe extern "C" fn(data: *mut c_void);

unsafe extern "C" {
    fn lectrix_pdf_set_script_events(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        on_event: EventFn,
        on_free: FreeFn,
        data: *mut c_void,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_pdf_clear_script_events(ctx: *mut fz_context, doc: *mut pdf_document);
    fn lectrix_pdf_script_events_data(ctx: *mut fz_context, doc: *mut pdf_document) -> *mut c_void;
    fn lectrix_pdf_js_on(ctx: *mut fz_context, doc: *mut pdf_document) -> c_int;
    fn lectrix_free_string(ctx: *mut fz_context, s: *mut c_char);
    fn lectrix_pdf_set_js(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        on: c_int,
        prelude: *const c_char,
        log: *mut *mut c_char,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_pdf_field_commit_keystroke(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        field: *mut pdf_obj,
        value: *const c_char,
        accepted: *mut c_int,
        changed: *mut *mut c_char,
        log: *mut *mut c_char,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_pdf_field_validate(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        field: *mut pdf_obj,
        value: *const c_char,
        accepted: *mut c_int,
        changed: *mut *mut c_char,
        log: *mut *mut c_char,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_pdf_field_format(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        field: *mut pdf_obj,
        shown: *mut *mut c_char,
        log: *mut *mut c_char,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_pdf_calculate_form(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        log: *mut *mut c_char,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_pdf_settle_form(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_pdf_page_event(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        number: c_int,
        open: c_int,
        log: *mut *mut c_char,
        err: *mut LectrixError,
    ) -> c_int;
    fn lectrix_pdf_widget_mouse_up(
        ctx: *mut fz_context,
        doc: *mut pdf_document,
        number: c_int,
        num: c_int,
        found: *mut c_int,
        log: *mut *mut c_char,
        err: *mut LectrixError,
    ) -> c_int;
}

// MuPDF's PDF_DOCUMENT_EVENT_* (event.h).
const EVENT_ALERT: c_int = 0;
const EVENT_PRINT: c_int = 1;
const EVENT_LAUNCH_URL: c_int = 2;
const EVENT_MAIL_DOC: c_int = 3;
const EVENT_SUBMIT: c_int = 4;
const EVENT_EXEC_MENU_ITEM: c_int = 5;

/// The host as MuPDF keeps it: a thin pointer to the `Arc`.
type HostBox = Box<Arc<dyn ScriptHost>>;

/// A string MuPDF gave (borrowed for the event), or empty.
///
/// # Safety
/// `s` is null or a NUL-terminated string alive for the call.
unsafe fn text(s: *const c_char) -> String {
    if s.is_null() {
        String::new()
    } else {
        // SAFETY: as the function requires.
        unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned()
    }
}

unsafe extern "C" fn on_event(data: *mut c_void, evt: *mut RawEvent) {
    // A panic must not unwind into MuPDF's C frames: an alert then gets its default
    // button, other events are dropped.
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `data` is the `HostBox` given to `set_host`, which MuPDF keeps until
        // `on_free`; `evt` is the event `scripts.c` filled in for this call.
        let (host, evt) = unsafe { (&*(data as *const Arc<dyn ScriptHost>), &mut *evt) };
        // SAFETY: the event's strings are MuPDF's, alive for the call (event.h).
        let (message, title) = unsafe { (text(evt.text), text(evt.title)) };
        match evt.kind {
            EVENT_ALERT => {
                let check_box = (evt.has_check_box != 0).then(|| {
                    // SAFETY: as above.
                    (unsafe { text(evt.check_box_message) }, evt.checked != 0)
                });
                let alert = ScriptAlert {
                    message,
                    title,
                    icon: match evt.icon {
                        1 => AlertIcon::Warning,
                        2 => AlertIcon::Question,
                        3 => AlertIcon::Status,
                        _ => AlertIcon::Error,
                    },
                    buttons: match evt.buttons {
                        1 => AlertButtons::OkCancel,
                        2 => AlertButtons::YesNo,
                        3 => AlertButtons::YesNoCancel,
                        _ => AlertButtons::Ok,
                    },
                    check_box,
                };
                let AlertAnswer { button, checked } = host.alert(&alert);
                evt.button_pressed = match button {
                    AlertButton::Ok => 1,
                    AlertButton::Cancel => 2,
                    AlertButton::No => 3,
                    AlertButton::Yes => 4,
                };
                evt.finally_checked = c_int::from(checked);
            }
            EVENT_PRINT => host.print(),
            EVENT_LAUNCH_URL => host.launch_url(&message),
            EVENT_MAIL_DOC => host.refused(&RefusedAction::Mail),
            EVENT_SUBMIT => host.refused(&RefusedAction::Submit),
            // "Print this form" buttons often go through the menu.
            EVENT_EXEC_MENU_ITEM if message.eq_ignore_ascii_case("Print") => host.print(),
            EVENT_EXEC_MENU_ITEM => host.refused(&RefusedAction::MenuItem(message)),
            other => host.log(&format!("an unknown script event ({other})")),
        }
    }));
}

unsafe extern "C" fn on_free(data: *mut c_void) {
    // SAFETY: `data` came from `Box::into_raw` in `set_host`, and MuPDF frees it once.
    drop(unsafe { Box::from_raw(data as *mut Arc<dyn ScriptHost>) });
}

fn raw(doc: &PdfDocument) -> (*mut fz_context, *mut pdf_document) {
    (Context::get().as_raw_ptr(), doc.as_raw_pdf_ptr())
}

/// Hands the document's script events to `host`, in place of any host it had.
pub fn set_host(doc: &mut PdfDocument, host: Arc<dyn ScriptHost>) -> Result<()> {
    let (ctx, pdf) = raw(doc);
    let data = Box::into_raw(HostBox::new(host)) as *mut c_void;
    let mut err = LectrixError::new();
    // SAFETY: `ctx` is this thread's context and `pdf` the live document it owns (borrowed
    // mutably); `data` is a leaked box MuPDF owns from here on, freed through `on_free`;
    // `err` is a live local.
    let rc = unsafe { lectrix_pdf_set_script_events(ctx, pdf, on_event, on_free, data, &mut err) };
    if rc != 0 {
        // SAFETY: MuPDF did not take `data` (scripts.c frees only its own wrapper).
        unsafe { on_free(data) };
    }
    check(rc, err)
}

/// Lets go of the document's host (MuPDF does not when the document is dropped).
pub fn clear_host(doc: &mut PdfDocument) {
    let (ctx, pdf) = raw(doc);
    // SAFETY: as in `set_host`; this never throws.
    unsafe { lectrix_pdf_clear_script_events(ctx, pdf) };
}

/// The document's host, if it has one.
pub fn host(doc: &PdfDocument) -> Option<Arc<dyn ScriptHost>> {
    let (ctx, pdf) = raw(doc);
    // SAFETY: as in `set_host`; reads a pointer and never throws.
    let data = unsafe { lectrix_pdf_script_events_data(ctx, pdf) };
    if data.is_null() {
        return None;
    }
    // SAFETY: the only event data Lectrix sets is a `HostBox` (`set_host`), alive while
    // MuPDF keeps it, which it does for this borrow of the document.
    Some(unsafe { &*(data as *const Arc<dyn ScriptHost>) }.clone())
}

/// Whether the document's scripts are on.
pub fn scripts_on(doc: &PdfDocument) -> bool {
    let (ctx, pdf) = raw(doc);
    // SAFETY: as in `set_host`; reads a pointer and never throws.
    unsafe { lectrix_pdf_js_on(ctx, pdf) != 0 }
}

/// Runs `f` with a fresh log slot and error slot, then gives what the scripts logged to
/// the document's host.
fn logged<T>(
    doc: &PdfDocument,
    f: impl FnOnce(*mut fz_context, *mut pdf_document, *mut *mut c_char, *mut LectrixError) -> c_int,
    then: impl FnOnce() -> T,
) -> Result<T> {
    let (ctx, pdf) = raw(doc);
    let mut log: *mut c_char = ptr::null_mut();
    let mut err = LectrixError::new();
    let rc = f(ctx, pdf, &mut log, &mut err);
    let text = take(ctx, log);
    if let Some(text) = text.filter(|t| !t.trim().is_empty())
        && let Some(host) = host(doc)
    {
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            host.log(line.trim_end());
        }
    }
    check(rc, err)?;
    Ok(then())
}

/// Copies and frees a string `scripts.c` allocated.
fn take(ctx: *mut fz_context, s: *mut c_char) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: `s` is a NUL-terminated string from fz_strdup, freed here once.
    let out = unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned();
    // SAFETY: as above.
    unsafe { lectrix_free_string(ctx, s) };
    Some(out)
}

fn c_string(s: &str) -> CString {
    // A NUL can't be passed to C; a value never holds one in practice.
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

/// Turns the document's scripts on, running its document-level scripts and then
/// `prelude` (Lectrix's own script, when they weren't on), or off.
pub fn set_scripts(doc: &mut PdfDocument, on: bool, prelude: Option<&str>) -> Result<()> {
    let prelude = prelude.map(c_string);
    let prelude_ptr = prelude.as_ref().map_or(ptr::null(), |p| p.as_ptr());
    logged(
        doc,
        // SAFETY: `ctx` is this thread's context and `pdf` the live document, borrowed
        // mutably; `prelude` is NULL or a NUL-terminated string alive for the call; `log`
        // and `err` are live slots.
        |ctx, pdf, log, err| unsafe {
            lectrix_pdf_set_js(ctx, pdf, c_int::from(on), prelude_ptr, log, err)
        },
        || (),
    )
}

/// `field`'s keystroke script on `value` as it is committed: `None` if it refuses it, else
/// the value to keep (the script may change it, as a mask puts in its dashes).
pub fn commit_keystroke(
    doc: &mut PdfDocument,
    field: &PdfObject,
    value: &str,
) -> Result<Option<String>> {
    let c_value = c_string(value);
    let mut accepted: c_int = 1;
    let mut changed: *mut c_char = ptr::null_mut();
    let (accepted_ptr, changed_ptr): (*mut c_int, *mut *mut c_char) = (&mut accepted, &mut changed);
    let ctx = Context::get().as_raw_ptr();
    let result = logged(
        doc,
        // SAFETY: as in `set_scripts`; `field` is a live object of the document, `value` a
        // NUL-terminated string, both alive for the call, and `changed` a live slot.
        |ctx, pdf, log, err| unsafe {
            lectrix_pdf_field_commit_keystroke(
                ctx,
                pdf,
                field.as_raw_ptr(),
                c_value.as_ptr(),
                accepted_ptr,
                changed_ptr,
                log,
                err,
            )
        },
        || (),
    );
    let changed = take(ctx, changed);
    result?;
    Ok((accepted != 0).then(|| changed.unwrap_or_else(|| value.to_owned())))
}

/// `field`'s validate script on `value`: `None` if it refuses it, else the value to keep
/// (the script may change it).
pub fn validate(doc: &mut PdfDocument, field: &PdfObject, value: &str) -> Result<Option<String>> {
    let c_value = c_string(value);
    let mut accepted: c_int = 1;
    let mut changed: *mut c_char = ptr::null_mut();
    let (accepted_ptr, changed_ptr): (*mut c_int, *mut *mut c_char) = (&mut accepted, &mut changed);
    let ctx = Context::get().as_raw_ptr();
    let result = logged(
        doc,
        // SAFETY: as in `commit_keystroke`; `changed` is a live slot.
        |ctx, pdf, log, err| unsafe {
            lectrix_pdf_field_validate(
                ctx,
                pdf,
                field.as_raw_ptr(),
                c_value.as_ptr(),
                accepted_ptr,
                changed_ptr,
                log,
                err,
            )
        },
        || (),
    );
    let changed = take(ctx, changed);
    result?;
    Ok((accepted != 0).then(|| changed.unwrap_or_else(|| value.to_owned())))
}

/// The text `field`'s format script makes of its value for display, if it has one.
pub fn format(doc: &mut PdfDocument, field: &PdfObject) -> Result<Option<String>> {
    let mut shown: *mut c_char = ptr::null_mut();
    let shown_ptr: *mut *mut c_char = &mut shown;
    let ctx = Context::get().as_raw_ptr();
    let result = logged(
        doc,
        // SAFETY: as in `commit_keystroke`; `shown` is a live slot.
        |ctx, pdf, log, err| unsafe {
            lectrix_pdf_field_format(ctx, pdf, field.as_raw_ptr(), shown_ptr, log, err)
        },
        || (),
    );
    let shown = take(ctx, shown);
    result?;
    Ok(shown)
}

/// Runs the form's calculations in its calculation order.
pub fn calculate(doc: &mut PdfDocument) -> Result<()> {
    logged(
        doc,
        // SAFETY: as in `set_scripts`.
        |ctx, pdf, log, err| unsafe { lectrix_pdf_calculate_form(ctx, pdf, log, err) },
        || (),
    )
}

/// Takes away the marks MuPDF leaves on fields a script changed, so that MuPDF neither
/// draws them anew over Lectrix's appearances nor calculates again on its own (see
/// `scripts.c`).
pub fn settle(doc: &mut PdfDocument) -> Result<()> {
    logged(
        doc,
        // SAFETY: as in `set_scripts`; the call logs nothing, so `log` stays empty.
        |ctx, pdf, _log, err| unsafe { lectrix_pdf_settle_form(ctx, pdf, err) },
        || (),
    )
}

/// Runs page `page`'s open action (`open`) or its close action.
pub fn page_event(doc: &mut PdfDocument, page: usize, open: bool) -> Result<()> {
    let number = c_int::try_from(page).map_err(|_| crate::Error::PageOutOfRange(page))?;
    logged(
        doc,
        // SAFETY: as in `set_scripts`; MuPDF checks `number` against the page count.
        |ctx, pdf, log, err| unsafe {
            lectrix_pdf_page_event(ctx, pdf, number, c_int::from(open), log, err)
        },
        || (),
    )
}

/// Runs the mouse-up action of widget `id` on `page`, as a click on it does. False if the
/// page has no such widget.
pub fn mouse_up(doc: &mut PdfDocument, page: usize, id: u32) -> Result<bool> {
    let number = c_int::try_from(page).map_err(|_| crate::Error::PageOutOfRange(page))?;
    let num =
        c_int::try_from(id).map_err(|_| crate::Error::InvalidArgument("no such widget".into()))?;
    let mut found: c_int = 0;
    let found_ptr: *mut c_int = &mut found;
    logged(
        doc,
        // SAFETY: as in `set_scripts`; `found` is a live slot.
        |ctx, pdf, log, err| unsafe {
            lectrix_pdf_widget_mouse_up(ctx, pdf, number, num, found_ptr, log, err)
        },
        || (),
    )?;
    Ok(found != 0)
}
