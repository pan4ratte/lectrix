//! Prepare form's fields and Fill & Sign's items on the system clipboard (section 6.15,
//! ADR 0040, ADR 0045).
//!
//! Copied fields go on the clipboard as HTML: one element whose attribute carries the
//! fields as the frontend described them (JSON, opaque here), around their names as plain
//! text, which is also the clipboard's text, so pasting into another app gives the names.
//! Pasting reads the HTML back and finds that element; anything else on the clipboard is
//! no fields. Fill & Sign's items go the same way under their own attribute, carrying
//! a small PDF with the items (`pdf_core::fillsign::copy_items`), around their text.

use crate::ipc::AppError;
use tauri::AppHandle;

/// The attribute that marks Lectrix's fields in the clipboard's HTML.
const MARK: &str = "data-lectrix-form-fields";
/// The attribute that marks Fill & Sign's items.
pub const FILL_SIGN_MARK: &str = "data-lectrix-fill-sign";

/// Puts fields on the clipboard: `data` is what the frontend made of them, `names` their
/// names, one to a line.
#[tauri::command]
pub fn copy_form_fields(app: AppHandle, data: String, names: String) -> Result<(), AppError> {
    write(&app, MARK, &data, names).map_err(|e| {
        crate::applog::warn(format!("copy form fields: {e}"));
        AppError::new(
            "The fields couldn’t be copied to the clipboard.",
            Some("Try again. If another app is using the clipboard, close it first."),
        )
    })
}

/// Puts `data` on the clipboard under attribute `mark`, around `text`, which is also the
/// clipboard's plain text.
pub fn write(app: &AppHandle, mark: &str, data: &str, text: String) -> Result<(), String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    // Through the plugin, whose clipboard lives as long as the app: on X11 what's copied
    // stays only while the program that copied it keeps its clipboard.
    app.clipboard()
        .write_html(to_html_marked(mark, data, &text), Some(text))
        .map_err(|e| e.to_string())
}

/// What `write` put on the clipboard under `mark`, or `None`.
pub fn read(mark: &str) -> Option<String> {
    let html = arboard::Clipboard::new()
        .and_then(|mut c| c.get().html())
        .ok()?;
    from_html_marked(mark, &html)
}

/// The fields on the clipboard, as `copy_form_fields` was given them, or `None` when the
/// clipboard holds something else (or can't be read: there's nothing to paste either way).
#[tauri::command]
pub fn paste_form_fields() -> Option<String> {
    read(MARK)
}

#[cfg(test)]
fn to_html(data: &str, names: &str) -> String {
    to_html_marked(MARK, data, names)
}

fn to_html_marked(mark: &str, data: &str, names: &str) -> String {
    format!(
        "<div {mark}=\"{}\">{}</div>",
        escape(data, true),
        escape(names, false).replace('\n', "<br>")
    )
}

#[cfg(test)]
fn from_html(html: &str) -> Option<String> {
    from_html_marked(MARK, html)
}

fn from_html_marked(mark: &str, html: &str) -> Option<String> {
    let at = html.find(mark)?;
    let rest = html[at + mark.len()..].trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let rest = &rest[1..];
    let end = rest.find(quote)?;
    Some(unescape(&rest[..end]))
}

fn escape(s: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\'' if attribute => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Undoes `escape`, and the entities another program may have written in its place when
/// the HTML went through it.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = rest
            .find(';')
            .filter(|end| *end <= 10)
            .and_then(|end| decode(&rest[1..end]).map(|c| (c, end)));
        match entity {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_come_back_as_they_went() {
        let data = r#"{"version":1,"widgets":[{"name":"A & B <\"x\"> 'y'","tip":"&amp;"}]}"#;
        let html = to_html(data, "A & B\nC");
        assert!(html.contains("A &amp; B<br>C</div>"));
        assert!(!html[..html.find('>').unwrap()].contains("\"x"));
        assert_eq!(from_html(&html).as_deref(), Some(data));
    }

    #[test]
    fn found_inside_a_whole_page_of_html() {
        // As Windows' CF_HTML or a browser may hand it back: the fragment inside a page,
        // with entities spelled another way.
        let html = "<html><body><!--StartFragment--><div data-lectrix-form-fields='{&#34;a&#x22;:1}'>a</div><!--EndFragment--></body></html>";
        assert_eq!(from_html(html).as_deref(), Some(r#"{"a":1}"#));
    }

    #[test]
    fn other_html_is_no_fields() {
        assert_eq!(from_html("<p>Hello</p>"), None);
        assert_eq!(from_html("<p data-lectrix-form-fields>x</p>"), None);
        assert_eq!(from_html(""), None);
    }

    #[test]
    fn a_stray_ampersand_stays() {
        assert_eq!(unescape("a & b &unknown; &amp"), "a & b &unknown; &amp");
    }
}
