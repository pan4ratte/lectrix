//! Scripts in forms (section 6.15, ADR 0039): MuPDF's JavaScript runs the form's
//! keystroke, validate, format and calculate scripts and its buttons' actions, and Lectrix
//! draws what they change.
//!
//! A script that sets a field's value marks the field for MuPDF's own appearance code,
//! which Lectrix never runs (ADR 0038). So every change that can run scripts takes a
//! [`Snapshot`] of the form first, and afterwards draws the fields whose dictionaries
//! changed ([`redraw_changed`]), in the same journal step: text and choice fields with
//! Lectrix's appearance writer, showing what their format script makes of the value;
//! checkboxes and radio buttons by switching their appearance states, their value written
//! as a name.
//!
//! What a script asks of the app (an alert, a web page, printing, mail, a menu item) goes
//! to the document's [`ScriptHost`]. MuPDF stops a script after ten million instructions
//! or 100 MB, so a script that never ends doesn't stop its document's actor.

use std::collections::HashMap;
use std::sync::Arc;

use mupdf::pdf::{PdfDocument, PdfObject};

use super::fill::set_button_state;
use super::{FieldKind, acro_form, ff, field_of, flags, kind, name_of, object_number, widgets_of};
use crate::error::Result;
use crate::ffi::scripts as js;
use crate::objects;

/// The icon an alert asks for (`app.alert`'s `nIcon`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertIcon {
    Error,
    Warning,
    Question,
    Status,
}

/// The buttons an alert asks for (`app.alert`'s `nType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertButtons {
    Ok,
    OkCancel,
    YesNo,
    YesNoCancel,
}

impl AlertButtons {
    /// The answer of an alert closed without a button, as Acrobat gives it.
    pub fn closed(self) -> AlertButton {
        match self {
            AlertButtons::Ok => AlertButton::Ok,
            AlertButtons::OkCancel | AlertButtons::YesNoCancel => AlertButton::Cancel,
            AlertButtons::YesNo => AlertButton::No,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertButton {
    Ok,
    Cancel,
    No,
    Yes,
}

/// A script's `app.alert`.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptAlert {
    pub message: String,
    /// The title the script gave, or MuPDF's "PDF alert".
    pub title: String,
    pub icon: AlertIcon,
    pub buttons: AlertButtons,
    /// A checkbox under the message, and whether it starts checked.
    pub check_box: Option<(String, bool)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlertAnswer {
    pub button: AlertButton,
    /// Whether the alert's checkbox was checked.
    pub checked: bool,
}

/// What a script asked that Lectrix doesn't let scripts do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusedAction {
    /// `doc.mailDoc`.
    Mail,
    /// Submitting the form.
    Submit,
    /// `app.execMenuItem` with an item other than Print.
    MenuItem(String),
}

/// What answers a document's scripts. Called on the document's actor thread, while a
/// script runs: [`ScriptHost::alert`] blocks it until the user answers.
pub trait ScriptHost: Send + Sync {
    fn alert(&self, alert: &ScriptAlert) -> AlertAnswer;
    /// `app.launchURL`: the app asks the user before opening it.
    fn launch_url(&self, url: &str);
    /// `doc.print`, or the Print menu item: the app shows its Print dialog.
    fn print(&self);
    fn refused(&self, action: &RefusedAction);
    /// A line the scripts wrote (an error, `console.println`), for the app's log.
    fn log(&self, line: &str);
}

/// Answers for a host while scripts run that the user didn't start and shouldn't see:
/// the document-level scripts again after a save reopens the file. Alerts get the answer
/// of an alert closed, everything else is dropped; the log still goes to the host.
struct QuietHost(Arc<dyn ScriptHost>);

impl ScriptHost for QuietHost {
    fn alert(&self, alert: &ScriptAlert) -> AlertAnswer {
        AlertAnswer {
            button: alert.buttons.closed(),
            checked: alert.check_box.as_ref().is_some_and(|c| c.1),
        }
    }
    fn launch_url(&self, _url: &str) {}
    fn print(&self) {}
    fn refused(&self, _action: &RefusedAction) {}
    fn log(&self, line: &str) {
        self.0.log(line);
    }
}

/// Turns the document's scripts on with `host` answering them, running its
/// document-level scripts (the caller wraps this in a journal step), or off (`None`).
pub fn start(doc: &mut PdfDocument, host: Option<Arc<dyn ScriptHost>>) -> Result<()> {
    match host {
        Some(host) => {
            js::set_host(doc, host)?;
            if !js::scripts_on(doc) {
                // The document-level scripts run as scripts come on; what they change
                // is drawn as any script's change is.
                let before = take_snapshot(doc)?;
                js::set_scripts(doc, true, Some(&prelude(doc)?))?;
                redraw_changed(doc, &before)?;
            }
        }
        None => {
            if js::scripts_on(doc) {
                js::set_scripts(doc, false, None)?;
            }
            js::clear_host(doc);
        }
    }
    Ok(())
}

/// Turns scripts on again in a document just reopened from the file it was saved to,
/// with `host`, without the user seeing it: the document-level scripts run quietly and
/// what they change is undone (the file is as it was saved).
pub fn restart_quietly(doc: &mut PdfDocument, host: Arc<dyn ScriptHost>) -> Result<()> {
    js::set_host(doc, Arc::new(QuietHost(host.clone())))?;
    let prelude = prelude(doc)?;
    doc.begin_operation("Form scripts")?;
    let started = js::set_scripts(doc, true, Some(&prelude));
    doc.abandon_operation()?;
    js::set_host(doc, host)?;
    started
}

/// Lectrix's versions of Acrobat's form functions, for the document (ADR 0041).
fn prelude(doc: &PdfDocument) -> Result<String> {
    Ok(super::format::prelude(&document_scripts(doc)?))
}

/// The text of the document's document-level scripts (the `/Names /JavaScript` tree), one
/// after another.
fn document_scripts(doc: &PdfDocument) -> Result<String> {
    let mut out = String::new();
    let Some(tree) = doc
        .catalog()?
        .get_dict("Names")?
        .and_then(|n| n.get_dict("JavaScript").ok().flatten())
    else {
        return Ok(out);
    };
    collect_scripts(&tree, 0, &mut out)?;
    Ok(out)
}

fn collect_scripts(node: &PdfObject, depth: usize, out: &mut String) -> Result<()> {
    if depth > super::MAX_DEPTH || !node.is_dict()? {
        return Ok(());
    }
    if let Some(names) = node.get_dict("Names")?
        && names.is_array()?
    {
        for (i, item) in crate::objects::array_items(&names)?.into_iter().enumerate() {
            if i % 2 == 1
                && item.is_dict()?
                && let Some(js) = item.get_dict("JS")?
                && let Some(code) = super::text_of(&js)?
            {
                out.push_str(&code);
                out.push('\n');
            }
        }
    }
    if let Some(kids) = node.get_dict("Kids")?
        && kids.is_array()?
    {
        for kid in crate::objects::array_items(&kids)? {
            collect_scripts(&kid, depth + 1, out)?;
        }
    }
    Ok(())
}

/// Whether the document's scripts are on.
pub fn scripts_on(doc: &PdfDocument) -> bool {
    js::scripts_on(doc)
}

/// Turns the scripts of a document about to be dropped off, and lets go of its host
/// (MuPDF doesn't when it drops a document).
pub(crate) fn stop(doc: &mut PdfDocument) {
    js::clear_host(doc);
}

/// Moves the scripts from `old`, a document being replaced, to `new`, the same file just
/// reopened (after a save or a reload): if they were on, they start again quietly in
/// `new` with the same host.
pub(crate) fn hand_over(old: &mut PdfDocument, new: &mut PdfDocument) {
    let host = if scripts_on(old) { js::host(old) } else { None };
    stop(old);
    if let Some(host) = host
        && let Err(e) = restart_quietly(new, host.clone())
    {
        host.log(&format!(
            "the form's scripts could not start again after a save: {e}"
        ));
    }
}

/// Whether a page of the document has an open or close action (`/AA /O`, `/C`).
pub(crate) fn has_page_actions(doc: &PdfDocument) -> Result<bool> {
    for page in 0..doc.page_count()? {
        if let Some(aa) = doc.find_page(page)?.get_dict("AA")?
            && (aa.get_dict("O")?.is_some() || aa.get_dict("C")?.is_some())
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What scripts may change of each field, as it stands.
pub(crate) struct Snapshot(HashMap<u32, String>);

/// Every field that has widgets, once.
fn all_fields(doc: &PdfDocument) -> Result<Vec<PdfObject>> {
    let Some(top) = acro_form(doc)?.and_then(|f| f.get_dict("Fields").ok().flatten()) else {
        return Ok(Vec::new());
    };
    let mut fields = Vec::new();
    let mut seen = Vec::new();
    for root in objects::array_items(&top)? {
        for widget in widgets_of(&root)? {
            let field = field_of(&widget)?;
            if let Some(n) = object_number(&field)? {
                if seen.contains(&n) {
                    continue;
                }
                seen.push(n);
                fields.push((n, field));
            }
        }
    }
    Ok(fields.into_iter().map(|(_, f)| f).collect())
}

/// A field's dictionary and its widgets' (their keys, with indirect objects as
/// references), which is where a script's changes land: `/V`, `/DA`, `/F`, `/MK`, `/AS`.
fn state_of(field: &PdfObject) -> Result<String> {
    let mut out = written(field)?;
    for widget in widgets_of(field)? {
        if object_number(&widget)? != object_number(field)? {
            out.push_str(&written(&widget)?);
        }
    }
    Ok(out)
}

/// An object as written, a reference resolved (its own keys, not "12 0 R").
fn written(obj: &PdfObject) -> Result<String> {
    Ok(match obj.resolve()? {
        Some(o) => o.to_string(),
        None => obj.to_string(),
    })
}

/// The form's fields as they stand, when its scripts are on (else an empty snapshot,
/// since nothing will run).
pub(crate) fn snapshot(doc: &PdfDocument) -> Result<Snapshot> {
    if !scripts_on(doc) {
        return Ok(Snapshot(HashMap::new()));
    }
    take_snapshot(doc)
}

fn take_snapshot(doc: &PdfDocument) -> Result<Snapshot> {
    let mut states = HashMap::new();
    for field in all_fields(doc)? {
        if let Some(n) = object_number(&field)? {
            states.insert(n, state_of(&field)?);
        }
    }
    Ok(Snapshot(states))
}

/// Runs the form's calculations, then draws every field changed since `before`.
pub(crate) fn calculate_and_redraw(doc: &mut PdfDocument, before: &Snapshot) -> Result<()> {
    if scripts_on(doc) {
        js::calculate(doc)?;
    }
    redraw_changed(doc, before)
}

/// After a script that may have changed fields (a button's, a page's): if it changed any
/// since `before`, the form's calculations run, as Acrobat runs them when a value changes,
/// and every field changed is drawn anew. A script that changed nothing changes nothing.
pub(crate) fn follow_script(doc: &mut PdfDocument, before: &Snapshot) -> Result<()> {
    if snapshot(doc)?.0 == before.0 {
        return js::settle(doc);
    }
    calculate_and_redraw(doc, before)
}

/// Draws the fields whose dictionaries changed since `before` (see the module
/// documentation).
pub(crate) fn redraw_changed(doc: &mut PdfDocument, before: &Snapshot) -> Result<()> {
    if !scripts_on(doc) {
        return Ok(());
    }
    for mut field in all_fields(doc)? {
        let Some(n) = object_number(&field)? else {
            continue;
        };
        if before.0.get(&n) == Some(&state_of(&field)?) {
            continue;
        }
        let Some(first) = widgets_of(&field)?.into_iter().next() else {
            continue;
        };
        match kind(&first)? {
            Some(FieldKind::Text | FieldKind::Combo | FieldKind::List) => redraw(doc, &field)?,
            Some(FieldKind::Checkbox | FieldKind::Radio) => {
                // MuPDF writes a button's value as a string and sets `/AS` where the
                // appearance has the state; Lectrix writes it as a name, and turns its
                // widgets on and off as filling in does.
                let state = match field.get_dict("V")? {
                    Some(v) if v.is_name()? => Some(v.as_name()?),
                    Some(v) => super::text_of(&v)?.map(String::into_bytes),
                    None => None,
                };
                match state {
                    Some(s) if !s.is_empty() && s != b"Off" => {
                        set_button_state(&mut field, &s, true)?;
                    }
                    _ => set_button_state(&mut field, b"Off", false)?,
                }
            }
            // A push button whose caption a script changed (`buttonSetCaption`).
            Some(FieldKind::Button) => {
                for mut widget in widgets_of(&field)? {
                    super::appearance::write_shown(doc, &mut widget, None)?;
                }
            }
            _ => {}
        }
    }
    js::settle(doc)
}

/// Draws the appearances of every widget of a text or choice field anew, with what its
/// format script makes of the value when scripts are on.
pub(crate) fn redraw(doc: &mut PdfDocument, field: &PdfObject) -> Result<()> {
    let widgets = widgets_of(field)?;
    let formatted = match widgets.first() {
        Some(first) if scripts_on(doc) && formats(first)? => js::format(doc, first)?,
        _ => None,
    };
    for mut widget in widgets {
        super::appearance::write_shown(doc, &mut widget, formatted.as_deref())?;
    }
    Ok(())
}

/// Whether a widget's field shows its value through a format script: a text field (not a
/// password field) or a dropdown that has one.
fn formats(widget: &PdfObject) -> Result<bool> {
    let shows = match kind(widget)? {
        Some(FieldKind::Text) => flags(widget)? & ff::PASSWORD == 0,
        Some(FieldKind::Combo) => true,
        _ => false,
    };
    Ok(shows && script_of(widget, "F")?.is_some())
}

/// The field's keystroke script (as on commit) and validate script on `value`, typed or
/// chosen in `widget`'s field: the value to write (a validate script may change it), or
/// [`crate::Error::ScriptRefused`]. An empty value skips the keystroke script, as in
/// Acrobat, where a formatted field can always be cleared.
pub(crate) fn check_value(
    doc: &mut PdfDocument,
    widget: &PdfObject,
    value: &str,
) -> Result<String> {
    if !scripts_on(doc) {
        return Ok(value.to_owned());
    }
    let value = if value.is_empty() {
        String::new()
    } else {
        js::commit_keystroke(doc, widget, value)?.ok_or(crate::Error::ScriptRefused)?
    };
    js::validate(doc, widget, &value)?.ok_or(crate::Error::ScriptRefused)
}

/// Runs a click's action on widget `id` of `page` (its mouse-up action), when scripts
/// are on.
pub(crate) fn click(doc: &mut PdfDocument, page: usize, id: u32) -> Result<()> {
    if scripts_on(doc) {
        js::mouse_up(doc, page, id)?;
    }
    Ok(())
}

/// Runs page `page`'s open action (`open`) or close action, when scripts are on, and draws
/// what it changed (the caller wraps this in a journal step).
pub fn page_event(doc: &mut PdfDocument, page: usize, open: bool) -> Result<()> {
    if !scripts_on(doc) {
        return Ok(());
    }
    let before = snapshot(doc)?;
    js::page_event(doc, page, open)?;
    follow_script(doc, &before)
}

/// The JavaScript of a widget's additional action `key` (`/AA /K`, `/F`…), inherited
/// from its field.
fn script_of(widget: &PdfObject, key: &str) -> Result<Option<String>> {
    let Some(aa) = widget.get_dict_inheritable("AA")? else {
        return Ok(None);
    };
    let Some(action) = aa.get_dict(key)? else {
        return Ok(None);
    };
    if name_of(&action, "S")?.as_deref() != Some(b"JavaScript") {
        return Ok(None);
    }
    match action.get_dict("JS")? {
        Some(code) => super::text_of(&code),
        None => Ok(None),
    }
}

/// What a text field accepts as it is typed in, from its keystroke script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyFilter {
    #[default]
    Any,
    /// A number (`AFNumber_Keystroke`, `AFPercent_Keystroke`): a sign, digits and a
    /// decimal point.
    Number,
    /// A number whose decimal mark may be a comma (separator styles 2 and 3).
    NumberComma,
}

/// Acrobat's old date formats, by `AFDate_Format`'s index (as MuPDF's `util.js`).
const OLD_DATE_FORMATS: [&str; 14] = [
    "m/d",
    "m/d/yy",
    "mm/dd/yy",
    "mm/yy",
    "d-mmm",
    "d-mmm-yy",
    "dd-mm-yy",
    "yy-mm-dd",
    "mmm-yy",
    "mmmm-yy",
    "mmm d, yyyy",
    "mmmm d, yyyy",
    "m/d/yy h:MM tt",
    "m/d/yy HH:MM",
];

/// The arguments of the first call of `function` in `code`, split at top-level commas,
/// each trimmed.
fn call_args(code: &str, function: &str) -> Option<Vec<String>> {
    let at = code.find(&format!("{function}("))? + function.len() + 1;
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in code[at..].chars() {
        match quote {
            Some(q) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                    continue;
                } else if c == q {
                    quote = None;
                }
                current.push(c);
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(c);
                    current.push(c);
                }
                ',' => args.push(std::mem::take(&mut current).trim().to_owned()),
                ')' => {
                    args.push(current.trim().to_owned());
                    return Some(args);
                }
                _ => current.push(c),
            },
        }
    }
    None
}

/// A quoted string argument without its quotes.
fn unquote(arg: &str) -> Option<String> {
    let first = arg.chars().next()?;
    (matches!(first, '"' | '\'') && arg.len() >= 2 && arg.ends_with(first))
        .then(|| arg[1..arg.len() - 1].to_owned())
}

/// What a text field accepts as it is typed in, and the date format of a date field (for
/// the date picker), from its keystroke and format scripts. Only Acrobat's own `AF…`
/// calls are read; a field with a custom script accepts anything while typed, and its
/// script judges the value when it is committed.
pub(crate) fn text_format(widget: &PdfObject) -> Result<(KeyFilter, Option<String>)> {
    let keystroke = script_of(widget, "K")?.unwrap_or_default();
    let format = script_of(widget, "F")?.unwrap_or_default();
    let mut filter = KeyFilter::Any;
    for function in ["AFNumber_Keystroke", "AFPercent_Keystroke"] {
        if let Some(args) = call_args(&keystroke, function) {
            let style: i32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            filter = if style & 2 != 0 {
                KeyFilter::NumberComma
            } else {
                KeyFilter::Number
            };
        }
    }
    let mut date = None;
    for code in [&format, &keystroke] {
        if date.is_some() {
            break;
        }
        if let Some(args) =
            call_args(code, "AFDate_FormatEx").or_else(|| call_args(code, "AFDate_KeystrokeEx"))
        {
            date = args.first().and_then(|a| unquote(a));
        } else if let Some(args) =
            call_args(code, "AFDate_Format").or_else(|| call_args(code, "AFDate_Keystroke"))
        {
            date = args
                .first()
                .and_then(|a| a.parse::<usize>().ok())
                .and_then(|i| OLD_DATE_FORMATS.get(i))
                .map(|f| (*f).to_owned());
        }
    }
    Ok((filter, date.filter(|d| !d.is_empty())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_call_arguments() {
        assert_eq!(
            call_args(
                "AFNumber_Keystroke(2, 2, 0, 0, \"€\", true);",
                "AFNumber_Keystroke"
            ),
            Some(
                vec!["2", "2", "0", "0", "\"€\"", "true"]
                    .into_iter()
                    .map(String::from)
                    .collect()
            )
        );
        assert_eq!(
            call_args("AFDate_FormatEx(\"dd, mm (yyyy)\")", "AFDate_FormatEx")
                .and_then(|a| unquote(&a[0])),
            Some("dd, mm (yyyy)".to_owned())
        );
        assert_eq!(call_args("event.value = 1;", "AFDate_FormatEx"), None);
    }

    #[test]
    fn closed_alerts_answer_as_acrobat() {
        assert_eq!(AlertButtons::Ok.closed(), AlertButton::Ok);
        assert_eq!(AlertButtons::OkCancel.closed(), AlertButton::Cancel);
        assert_eq!(AlertButtons::YesNo.closed(), AlertButton::No);
        assert_eq!(AlertButtons::YesNoCancel.closed(), AlertButton::Cancel);
    }
}
