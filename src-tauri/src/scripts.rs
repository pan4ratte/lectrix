//! Scripts in forms (section 6.15, ADR 0039): what a document's scripts ask of the app,
//! handed to the window that shows the document, and the commands that turn them on and
//! answer them.
//!
//! An alert blocks the document's actor (the script waits for its answer) until the
//! window answers it (`answer_form_alert`); a web page opens only once the user agrees
//! (`open_form_link`), and only an http or https address. Mail, submit and menu items
//! other than Print are refused and the window told; what the scripts log goes to the
//! app log.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdf_core::forms::script::{
    AlertAnswer, AlertButton, AlertButtons, AlertIcon, RefusedAction, ScriptAlert, ScriptHost,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};
use ts_rs::TS;

use crate::AppState;
use crate::ipc::{AppError, DocumentChange};

const FORM_ALERT: &str = "form-alert";
const FORM_LINK: &str = "form-link";
const FORM_PRINT: &str = "form-print";
const FORM_REFUSED: &str = "form-refused";

/// How often a waiting alert checks that its window is still there.
const ALERT_CHECK: Duration = Duration::from_secs(1);

/// Alerts waiting for their answers and web pages waiting for the user's consent, by token.
#[derive(Default)]
pub struct FormScripts {
    alerts: Mutex<HashMap<u32, SyncSender<AlertAnswer>>>,
    links: Mutex<HashMap<u32, (u32, String)>>,
    next_token: AtomicU32,
}

impl FormScripts {
    fn token(&self) -> u32 {
        self.next_token.fetch_add(1, Ordering::Relaxed) + 1
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FormAlertIcon {
    Error,
    Warning,
    Question,
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FormAlertButtons {
    Ok,
    OkCancel,
    YesNo,
    YesNoCancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FormAlertButton {
    Ok,
    Cancel,
    No,
    Yes,
}

/// A form's script shows a message (`app.alert`); the script waits for the answer.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FormAlert {
    pub token: u32,
    pub document: u32,
    pub message: String,
    /// The title the script gave, if it gave one.
    pub title: Option<String>,
    pub icon: FormAlertIcon,
    pub buttons: FormAlertButtons,
    /// A checkbox under the message ("Do not show this message again"), if any.
    pub check_box: Option<String>,
    pub checked: bool,
}

/// A form's script asks to open a web page; it opens if the user agrees.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FormLink {
    pub token: u32,
    pub document: u32,
    pub url: String,
    /// The site, as the question names it ("example.com").
    pub site: String,
}

/// What a form's script asked that Lectrix doesn't let scripts do.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum FormRefusal {
    Mail,
    Submit,
    MenuItem {
        item: String,
    },
    /// A web address other than http or https.
    Link {
        url: String,
    },
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FormRefused {
    pub document: u32,
    pub action: FormRefusal,
}

/// Answers document `doc`'s scripts through the window that shows it.
struct WindowHost {
    app: AppHandle,
    doc: u32,
}

impl WindowHost {
    /// The label of the window showing the document, if it still exists.
    fn owner(&self) -> Option<String> {
        let state = self.app.state::<AppState>();
        let owner = state.windows.owner(self.doc)?;
        self.app.get_webview_window(&owner).map(|_| owner)
    }

    fn emit<T: Serialize + Clone>(&self, event: &str, payload: T) -> bool {
        let Some(owner) = self.owner() else {
            return false;
        };
        match self.app.emit_to(owner.as_str(), event, payload) {
            Ok(()) => true,
            Err(e) => {
                crate::applog::warn(format!("could not tell window {owner} of {event}: {e}"));
                false
            }
        }
    }
}

impl ScriptHost for WindowHost {
    fn alert(&self, alert: &ScriptAlert) -> AlertAnswer {
        let closed = AlertAnswer {
            button: alert.buttons.closed(),
            checked: alert.check_box.as_ref().is_some_and(|c| c.1),
        };
        let state = self.app.state::<AppState>();
        let token = state.form_scripts.token();
        let (tx, rx) = mpsc::sync_channel(1);
        if let Ok(mut alerts) = state.form_scripts.alerts.lock() {
            alerts.insert(token, tx);
        } else {
            return closed;
        }
        let payload = FormAlert {
            token,
            document: self.doc,
            message: alert.message.clone(),
            // MuPDF's own title when the script gives none.
            title: Some(alert.title.clone()).filter(|t| !t.is_empty() && t != "PDF alert"),
            icon: match alert.icon {
                AlertIcon::Error => FormAlertIcon::Error,
                AlertIcon::Warning => FormAlertIcon::Warning,
                AlertIcon::Question => FormAlertIcon::Question,
                AlertIcon::Status => FormAlertIcon::Status,
            },
            buttons: match alert.buttons {
                AlertButtons::Ok => FormAlertButtons::Ok,
                AlertButtons::OkCancel => FormAlertButtons::OkCancel,
                AlertButtons::YesNo => FormAlertButtons::YesNo,
                AlertButtons::YesNoCancel => FormAlertButtons::YesNoCancel,
            },
            check_box: alert.check_box.as_ref().map(|c| c.0.clone()),
            checked: closed.checked,
        };
        let answer = if self.emit(FORM_ALERT, payload) {
            // Wait for the answer while the window is there to give it.
            loop {
                match rx.recv_timeout(ALERT_CHECK) {
                    Ok(answer) => break answer,
                    Err(RecvTimeoutError::Timeout) if self.owner().is_some() => {}
                    Err(_) => break closed,
                }
            }
        } else {
            closed
        };
        if let Ok(mut alerts) = state.form_scripts.alerts.lock() {
            alerts.remove(&token);
        }
        answer
    }

    fn launch_url(&self, url: &str) {
        let Some(url) = crate::commands::web_address(url) else {
            crate::applog::info(format!(
                "document {}: a form's script asked to open {url:?}, which isn't a web address",
                self.doc
            ));
            self.emit(
                FORM_REFUSED,
                FormRefused {
                    document: self.doc,
                    action: FormRefusal::Link {
                        url: url.chars().take(200).collect(),
                    },
                },
            );
            return;
        };
        let state = self.app.state::<AppState>();
        let token = state.form_scripts.token();
        if let Ok(mut links) = state.form_scripts.links.lock() {
            links.insert(token, (self.doc, url.to_owned()));
        }
        self.emit(
            FORM_LINK,
            FormLink {
                token,
                document: self.doc,
                url: url.to_owned(),
                site: site_of(url),
            },
        );
    }

    fn print(&self) {
        self.emit(FORM_PRINT, self.doc);
    }

    fn refused(&self, action: &RefusedAction) {
        crate::applog::info(format!(
            "document {}: refused a form script's request: {action:?}",
            self.doc
        ));
        let action = match action {
            RefusedAction::Mail => FormRefusal::Mail,
            RefusedAction::Submit => FormRefusal::Submit,
            RefusedAction::MenuItem(item) => FormRefusal::MenuItem { item: item.clone() },
        };
        self.emit(
            FORM_REFUSED,
            FormRefused {
                document: self.doc,
                action,
            },
        );
    }

    fn log(&self, line: &str) {
        crate::applog::info(format!("document {}: form script: {line}", self.doc));
    }
}

/// The host part of a web address, without credentials or port ("example.com").
fn site_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    // A port follows the last colon; an IPv6 address's own colons are inside brackets.
    let host = match host.rsplit_once(':') {
        Some((h, port)) if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host,
    };
    host.trim_start_matches("www.").to_ascii_lowercase()
}

/// Turns document `id`'s form scripts on (`on`) or off, as Settings > Forms and signatures >
/// Run scripts in forms says. Turning them on runs the document-level scripts; what they
/// changed comes back.
#[tauri::command(async)]
pub fn set_form_scripts(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u32,
    on: bool,
) -> Result<Option<DocumentChange>, AppError> {
    let session = state.documents.session(id)?;
    let host: Option<Arc<dyn ScriptHost>> = on.then(|| Arc::new(WindowHost { app, doc: id }) as _);
    Ok(session.set_scripts(host)?.map(Into::into))
}

/// Tells Rust which page of document `id` is shown, so its open and close actions run.
#[tauri::command(async)]
pub fn form_page_shown(
    state: State<'_, AppState>,
    id: u32,
    page: u32,
) -> Result<Option<DocumentChange>, AppError> {
    let session = state.documents.session(id)?;
    Ok(session.page_shown(page as usize)?.map(Into::into))
}

/// The answer to a form's alert.
#[tauri::command]
pub fn answer_form_alert(
    state: State<'_, AppState>,
    token: u32,
    button: FormAlertButton,
    checked: bool,
) -> Result<(), AppError> {
    let sender = state
        .form_scripts
        .alerts
        .lock()
        .map_err(|_| AppError::bad_state())?
        .remove(&token);
    if let Some(sender) = sender {
        let button = match button {
            FormAlertButton::Ok => AlertButton::Ok,
            FormAlertButton::Cancel => AlertButton::Cancel,
            FormAlertButton::No => AlertButton::No,
            FormAlertButton::Yes => AlertButton::Yes,
        };
        let _ = sender.send(AlertAnswer { button, checked });
    }
    Ok(())
}

/// The user's answer to a form's request to open a web page: it opens with `open`.
#[tauri::command]
pub fn open_form_link(state: State<'_, AppState>, token: u32, open: bool) -> Result<(), AppError> {
    let link = state
        .form_scripts
        .links
        .lock()
        .map_err(|_| AppError::bad_state())?
        .remove(&token);
    let Some((doc, url)) = link else {
        return Ok(());
    };
    if !open {
        return Ok(());
    }
    crate::commands::open_in_browser(&url).map_err(|e| {
        crate::applog::warn(format!("could not open {url}: {e}"));
        AppError::new(
            "The browser couldn’t be opened.",
            Some("Copy the address and open it in your browser."),
        )
    })?;
    crate::applog::info(format!("document {doc}: opened {url} for a form's script"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_site() {
        assert_eq!(site_of("https://www.Example.com/a?b"), "example.com");
        assert_eq!(site_of("http://user:pw@example.org:8080/"), "example.org");
        assert_eq!(site_of("https://[::1]:443/x"), "[::1]");
    }
}
