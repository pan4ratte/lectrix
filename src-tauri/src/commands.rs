//! IPC commands: thin wrappers that call `pdf-core` through the document registry.
//!
//! The webview never supplies file paths (AGENTS.md section 2): files come from Rust-side
//! dialogs, drag-and-drop, the command line, or the recent-files list kept in Rust.
//! Commands that may block (dialogs, opening, saving, search) run off the main thread
//! (`async`).

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use pdf_core::merge::{LabelMode as CoreLabelMode, MergeOptions, PagePick};
use pdf_core::save::SaveKind;
use pdf_core::signature::revocation::{Off, Revocations};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

use crate::annotations::RepairSummary;
use crate::combine::{self, Progress};
use crate::ipc::{
    AppError, CompareOutcome, CompareProgress, CompareSaved, CompareSettings, CompareSide,
    CompressOutcome, CompressProgress, CompressSaved, CompressSettings, CompressStep, CopiedPage,
    CreateKind, CreateOutcome, CreatePaper, CreateRequest, CreateSettings, CreateSource,
    CropMargins, CropPreview, DocumentChange, DocumentInfo, DocumentSaved, DropTarget, ExportDone,
    ExportPreferences, ExportPreview, ExportProgress, ExportSettings, ExportTarget, ImageFormat,
    ImagesDone, ImagesFound, ImagesPreferences, ImagesSettings, LabelMode, LinkPlace, LookedUp,
    MenuEntry, MergeOutcome, MergePlan, MergeProgress, MergeRequest, MergeStage, MoveTarget,
    OpenResult, OperationInput, PageHits, PagePresentation, PageText, PaneLayout, PrintDone,
    PrintLayout, PrintProgress, PrintSettings, PrintStart, PrinterDetails, ProtectSaved,
    ProtectStep, ProtectionChangeInput, ProtectionInfo, ProtectionInput, RecentFile,
    RecoveredDocument, Reopened, SaveResult, SearchChunk, SearchWord, Settings, SettingsInput,
    SplitInput, SplitOutcome, StartupInfo, TabHandoff, UnprotectSaved, UnprotectStep,
    UnsavedSource, ViewState, WebLookup, WebPage, WindowChrome, WindowDocument, WindowEntry,
};
use crate::platform::Platform;
use crate::store::StoredSettings;
use crate::{AppState, MAIN_START, windows};

/// The most pages one `search_text` call visits; the frontend searches in chunks so it
/// can show progress and stop early.
const MAX_SEARCH_CHUNK: u32 = 64;

fn picked_path(picked: tauri_plugin_dialog::FilePath) -> Result<PathBuf, AppError> {
    picked.into_path().map_err(|_| {
        AppError::new(
            "That location can’t be used.",
            Some("Pick a file on a local or network drive."),
        )
    })
}

/// Answers file dialogs from the LECTRIX_DIALOG environment variable instead of showing
/// them, for automation (tests/e2e), like LECTRIX_OPEN: answers separated by `;`, one per
/// dialog in order, several files separated by `|`, an empty answer for Cancel. The paths
/// come from the environment the app was started with, never from the webview.
fn scripted_answer() -> Option<Option<Vec<PathBuf>>> {
    static ANSWERS: OnceLock<Option<Mutex<VecDeque<String>>>> = OnceLock::new();
    let answers = ANSWERS.get_or_init(|| {
        std::env::var("LECTRIX_DIALOG")
            .ok()
            .map(|v| Mutex::new(v.split(';').map(str::to_owned).collect()))
    });
    let answer = answers
        .as_ref()?
        .lock()
        .ok()?
        .pop_front()
        .unwrap_or_default();
    let paths: Vec<PathBuf> = answer
        .split('|')
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .collect();
    Some((!paths.is_empty()).then_some(paths))
}

/// Shows the Open dialog for PDFs. Returns no paths if the user cancels.
fn pick_pdfs(
    app: &AppHandle,
    title: Option<&str>,
    multiple: bool,
) -> Result<Vec<PathBuf>, AppError> {
    if let Some(answer) = scripted_answer() {
        return Ok(answer.unwrap_or_default());
    }
    let mut dialog = app.dialog().file().add_filter("PDF documents", &["pdf"]);
    if let Some(title) = title {
        dialog = dialog.set_title(title);
    }
    let picked = if multiple {
        dialog.blocking_pick_files().unwrap_or_default()
    } else {
        dialog.blocking_pick_file().into_iter().collect()
    };
    picked.into_iter().map(picked_path).collect()
}

/// The path of the recent file at `index`: the recent list's, never one from the webview.
fn recent_path(state: &AppState, index: u32) -> Result<PathBuf, AppError> {
    state
        .store
        .lock()
        .map_err(|_| AppError::bad_state())?
        .recent()
        .get(index as usize)
        .map(|e| e.path.clone())
        .ok_or_else(|| AppError::new("That file is no longer in the recent list.", None))
}

/// The PDF a tool works on: the recent file at `recent` (dropped on the tool, section 6.1),
/// or else the one picked in the Open dialog. None if the user cancels.
fn pick_pdf_or_recent(
    app: &AppHandle,
    state: &AppState,
    title: &str,
    recent: Option<u32>,
) -> Result<Option<PathBuf>, AppError> {
    match recent {
        Some(index) => recent_path(state, index).map(Some),
        None => Ok(pick_pdfs(app, Some(title), false)?.into_iter().next()),
    }
}

/// Shows the Save dialog for a PDF and returns the chosen path (with `.pdf` added if it
/// has no extension), or None if the user cancels.
fn pick_save_target(
    app: &AppHandle,
    title: Option<&str>,
    file_name: Option<String>,
    directory: Option<&Path>,
) -> Result<Option<PathBuf>, AppError> {
    let picked = match scripted_answer() {
        Some(answer) => answer.and_then(|paths| paths.into_iter().next()),
        None => {
            let mut dialog = app.dialog().file().add_filter("PDF documents", &["pdf"]);
            if let Some(title) = title {
                dialog = dialog.set_title(title);
            }
            if let Some(name) = file_name {
                dialog = dialog.set_file_name(name);
            }
            if let Some(dir) = directory {
                dialog = dialog.set_directory(dir);
            }
            dialog.blocking_save_file().map(picked_path).transpose()?
        }
    };
    Ok(picked.map(|mut target| {
        if target.extension().is_none() {
            target.set_extension("pdf");
        }
        target
    }))
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Shows the Open dialog (several files may be picked) and opens the chosen PDFs.
#[tauri::command(async)]
pub fn open_with_dialog(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Vec<OpenResult>, AppError> {
    Ok(pick_pdfs(&app, None, true)?
        .iter()
        .map(|p| windows::adopt(&app, window.label(), state.open(p)))
        .collect())
}

/// Opens the PDFs given on the command line (file association or `lectrix a.pdf b.pdf`),
/// and those macOS or a second launch handed over meanwhile, once.
#[tauri::command(async)]
pub fn open_startup_documents(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Vec<OpenResult> {
    // Taken once: files handed over later open by themselves (`hand_over`).
    let paths = state
        .startup_paths
        .lock()
        .ok()
        .and_then(|mut p| p.take())
        .unwrap_or_default();
    paths
        .iter()
        .map(|p| windows::adopt(&app, window.label(), state.open(p)))
        .collect()
}

#[tauri::command(async)]
pub fn open_recent(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    index: u32,
) -> Result<OpenResult, AppError> {
    let path = recent_path(&state, index)?;
    Ok(windows::adopt(&app, window.label(), state.open(&path)))
}

#[tauri::command]
pub fn remove_recent(state: State<'_, AppState>, index: u32) -> Result<(), AppError> {
    state
        .store
        .lock()
        .map_err(|_| AppError::bad_state())?
        .remove_recent(index as usize);
    Ok(())
}

/// Pins the recent file at `index` to the top of the list, or unpins it (section 6.1).
#[tauri::command]
pub fn set_recent_pinned(
    state: State<'_, AppState>,
    index: u32,
    pinned: bool,
) -> Result<(), AppError> {
    state
        .store
        .lock()
        .map_err(|_| AppError::bad_state())?
        .set_recent_pinned(index as usize, pinned);
    Ok(())
}

/// Shows the recent file at `index` in the system's file manager, selected in its folder;
/// the folder alone when the file is no longer there (section 6.1). The path is the recent
/// list's, never one from the webview.
#[tauri::command(async)]
pub fn show_recent_in_folder(state: State<'_, AppState>, index: u32) -> Result<(), AppError> {
    let path = recent_path(&state, index)?;
    show_in_folder(state.platform, &path)
}

/// What the system's file manager is called, for messages.
const FILE_MANAGER: &str = if cfg!(windows) {
    "File Explorer"
} else if cfg!(target_os = "macos") {
    "Finder"
} else {
    "your file manager"
};

/// The file selected in its folder, or the folder alone if the file is gone. With
/// LECTRIX_FOLDER_LOG set (automation, tests/e2e), what would be shown is written to that
/// file instead and nothing opens.
fn show_in_folder(platform: &dyn Platform, path: &std::path::Path) -> Result<(), AppError> {
    let folder = path.parent().filter(|f| f.is_dir()).ok_or_else(|| {
        AppError::new(
            "The file’s folder is no longer there.",
            Some("It may have been moved, renamed or deleted, or be on a drive that isn’t connected."),
        )
    })?;
    let file = path.is_file().then_some(path);
    if let Some(log) = std::env::var_os("LECTRIX_FOLDER_LOG") {
        use std::io::Write;
        let shown = file.unwrap_or(folder);
        return std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .and_then(|mut f| writeln!(f, "{}", shown.display()))
            .map_err(|e| {
                AppError::new("The folder log couldn’t be written.", Some(&e.to_string()))
            });
    }
    let shown = match file {
        Some(file) => platform.show_in_folder(file),
        None => platform.open_folder(folder),
    };
    shown.map_err(|e| {
        crate::applog::warn(format!(
            "could not show {} in its folder: {e}",
            path.display()
        ));
        AppError::new(
            "The file’s folder couldn’t be opened.",
            Some(&format!("Open it from {FILE_MANAGER} instead.")),
        )
    })
}

#[tauri::command]
pub fn list_recent_files(state: State<'_, AppState>) -> Result<Vec<RecentFile>, AppError> {
    let store = state.store.lock().map_err(|_| AppError::bad_state())?;
    Ok(store
        .recent()
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let size = std::fs::metadata(&e.path)
                .ok()
                .filter(std::fs::Metadata::is_file)
                .map(|m| m.len());
            RecentFile {
                index: u32::try_from(i).unwrap_or(u32::MAX),
                name: e
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                folder: e
                    .path
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                exists: size.is_some(),
                opened_at: e.opened_at.saturating_mul(1000),
                size,
                pinned: e.pinned,
            }
        })
        .collect())
}

/// Unsaved changes that a crash left behind (section 7), newest first.
#[tauri::command]
pub fn list_recovered(state: State<'_, AppState>) -> Vec<RecoveredDocument> {
    state
        .documents
        .recovery()
        .pending()
        .into_iter()
        .map(|p| RecoveredDocument {
            name: file_name(&p.path),
            folder: p
                .path
                .parent()
                .map(|f| f.display().to_string())
                .unwrap_or_default(),
            saved_at: p
                .saved_at
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs_f64() * 1000.0)
                .unwrap_or(0.0),
            exists: p.path.is_file(),
            slot: p.slot,
        })
        .collect()
}

/// Opens recovered documents as tabs, with their unsaved changes.
#[tauri::command(async)]
pub fn restore_recovered(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    slots: Vec<String>,
) -> Vec<OpenResult> {
    slots
        .iter()
        .map(|slot| {
            let restored = state.documents.restore(slot, state.platform, &state.store);
            windows::adopt(&app, window.label(), restored)
        })
        .collect()
}

/// Deletes recovered changes the user chose not to keep, and with them the working copies
/// of documents that had not been saved under a name.
#[tauri::command]
pub fn discard_recovered(state: State<'_, AppState>, slots: Vec<String>) {
    state.documents.recovery().discard_pending(&slots);
    state.documents.sweep_working_copies();
}

/// The user agreed to close the window (saved or chose not to save). If it is the last
/// one, Lectrix quits: this run's recovery copies go now, not only when the event loop
/// ends, so a quit cut short does not bring them back. With other windows open, only this
/// window's documents close, once it is gone (`windows::destroyed`).
#[tauri::command]
pub fn exit_confirmed(app: AppHandle, window: WebviewWindow, state: State<'_, AppState>) {
    if !crate::audience::app_windows(&app).any(|l| l != window.label()) {
        state.documents.recovery().close();
    }
}

/// Retries an encrypted document with the password the user typed.
#[tauri::command(async)]
pub fn unlock_document(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    token: u32,
    password: String,
) -> Result<OpenResult, AppError> {
    let result = state
        .documents
        .unlock(token, &password, state.platform, &state.store)?;
    Ok(windows::adopt(&app, window.label(), result))
}

#[tauri::command]
pub fn cancel_unlock(state: State<'_, AppState>, token: u32) {
    state.documents.cancel_unlock(token);
}

/// The start screen's Unlock (ADR 0025): asks for a PDF (or takes the recent file at
/// `recent`) and opens it to remove its password and restrictions.
#[tauri::command(async)]
pub fn unprotect_pick(
    app: AppHandle,
    state: State<'_, AppState>,
    recent: Option<u32>,
) -> Result<UnprotectStep, AppError> {
    let Some(path) = pick_pdf_or_recent(&app, &state, "Unlock a PDF", recent)? else {
        return Ok(UnprotectStep::Cancelled);
    };
    let token = state.documents.new_token();
    Ok(state.unprotect.inspect(token, path, None))
}

/// Tries the password the user typed for the file Unlock is waiting on.
#[tauri::command(async)]
pub fn unprotect_password(
    state: State<'_, AppState>,
    token: u32,
    password: String,
) -> Result<UnprotectStep, AppError> {
    state.unprotect.with_password(token, password)
}

/// Writes the file Unlock opened without its password and restrictions, and opens it in a
/// tab: over the file itself, or (`copy`) to a file the Save dialog names, the original
/// then only read. A Save dialog given up writes nothing and keeps the file waiting, so
/// the choice can be made again.
#[tauri::command(async)]
pub fn unprotect_save(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    token: u32,
    copy: bool,
) -> Result<UnprotectSaved, AppError> {
    let (path, password) = state.unprotect.ready(token)?;
    let target = if copy {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Document".into());
        let Some(target) = pick_save_target(
            &app,
            Some("Save an unlocked copy"),
            Some(format!("{stem} (unlocked).pdf")),
            path.parent(),
        )?
        else {
            return Ok(UnprotectSaved::Cancelled);
        };
        target
    } else {
        path.clone()
    };
    let replaced = state.platform.same_file(&path, &target);
    let write = || -> Result<(), AppError> {
        pdf_core::unprotect::remove_protection(&path, password.as_deref(), &target)?;
        // Written: the file waits no more. Until then a failure can be tried again.
        state.unprotect.cancel(token);
        crate::applog::info(format!(
            "unlocked {} into {}",
            path.display(),
            target.display()
        ));
        Ok(())
    };
    // A file open in a tab is read again there: its document has no restrictions now.
    let reloaded = match state.documents.clean_tab_of(&target, state.platform) {
        Some(id) => {
            state.image_cache.remove_document(id);
            Some(
                state
                    .documents
                    .rewrite(id, write, None, state.platform, &state.store)
                    .map(Box::new)?,
            )
        }
        None => {
            write()?;
            state.documents.protection_written(
                &target,
                pdf_core::session::ProtectionChange::Remove,
                state.platform,
            );
            None
        }
    };
    Ok(UnprotectSaved::Saved {
        name: file_name(&target),
        replaced,
        opened: windows::adopt(&app, window.label(), state.open(&target)),
        reloaded,
    })
}

/// Unlock for document `id`, open in a tab: its file, opened with the password the
/// document was opened with, if it had one. What follows is as for a picked file.
#[tauri::command(async)]
pub fn unprotect_document(state: State<'_, AppState>, id: u32) -> Result<UnprotectStep, AppError> {
    let (path, password) = state.documents.file_of(id)?;
    let token = state.documents.new_token();
    Ok(state.unprotect.inspect(token, path, password))
}

#[tauri::command]
pub fn unprotect_cancel(state: State<'_, AppState>, token: u32) {
    state.unprotect.cancel(token);
}

/// Protect as a tool on a file (section 6.9, ADR 0026): asks for a PDF (or takes the recent
/// file at `recent`) and opens it, to give it a password, restrictions or both.
#[tauri::command(async)]
pub fn protect_pick(
    app: AppHandle,
    state: State<'_, AppState>,
    recent: Option<u32>,
) -> Result<ProtectStep, AppError> {
    let Some(path) = pick_pdf_or_recent(&app, &state, "Protect a PDF", recent)? else {
        return Ok(ProtectStep::Cancelled);
    };
    let token = state.documents.new_token();
    Ok(state.protect.inspect(token, path, None))
}

/// Tries the password the user typed for the file Protect is waiting on.
#[tauri::command(async)]
pub fn protect_password(
    state: State<'_, AppState>,
    token: u32,
    password: String,
) -> Result<ProtectStep, AppError> {
    state.protect.with_password(token, password)
}

/// Writes the file Protect opened with `protection` in place of any it had, and opens it
/// in a tab: over the file itself, or (`copy`) to a file the Save dialog names, the
/// original then only read. A Save dialog given up writes nothing and keeps the file
/// waiting, so the choice can be made again.
#[tauri::command(async)]
pub fn protect_save(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    token: u32,
    copy: bool,
    protection: ProtectionInput,
) -> Result<ProtectSaved, AppError> {
    let settings = pdf_core::protection::ProtectionSettings::from(protection);
    settings.validate()?;
    let (path, password) = state.protect.ready(token)?;
    let target = if copy {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Document".into());
        let Some(target) = pick_save_target(
            &app,
            Some("Save a protected copy"),
            Some(format!("{stem} (protected).pdf")),
            path.parent(),
        )?
        else {
            return Ok(ProtectSaved::Cancelled);
        };
        target
    } else {
        path.clone()
    };
    let replaced = state.platform.same_file(&path, &target);
    let mut pdfa_removed = None;
    let mut write = || -> Result<(), AppError> {
        pdfa_removed =
            pdf_core::protection::protect_file(&path, password.as_deref(), &settings, &target)?;
        // Written: the file waits no more. Until then a failure can be tried again.
        state.protect.cancel(token);
        crate::applog::info(format!(
            "protected {} into {}",
            path.display(),
            target.display()
        ));
        Ok(())
    };
    let reopen = settings.reopen_password().map(str::to_owned);
    // A file open in a tab is read again there, with its new password.
    let reloaded = match state.documents.clean_tab_of(&target, state.platform) {
        Some(id) => {
            state.image_cache.remove_document(id);
            Some(
                state
                    .documents
                    .rewrite(id, write, reopen.clone(), state.platform, &state.store)
                    .map(Box::new)?,
            )
        }
        None => {
            write()?;
            state.documents.protection_written(
                &target,
                pdf_core::session::ProtectionChange::Set(settings.clone()),
                state.platform,
            );
            None
        }
    };
    let opened = match reloaded {
        Some(_) => state.open(&target),
        None => state.open_with_password(&target, reopen.as_deref()),
    };
    Ok(ProtectSaved::Saved {
        name: file_name(&target),
        replaced,
        opened: windows::adopt(&app, window.label(), opened),
        reloaded,
        pdfa_removed: pdfa_removed.map(Into::into),
    })
}

#[tauri::command]
pub fn protect_cancel(state: State<'_, AppState>, token: u32) {
    state.protect.cancel(token);
}

/// The Compress dialog's settings used last.
fn remembered_compress(state: &AppState) -> Option<CompressSettings> {
    state.store.lock().ok().and_then(|s| s.compress_settings())
}

/// Compress (section 6.11, ADR 0027): asks for a PDF (or takes the recent file at `recent`),
/// opens it and reads what its size is made of.
#[tauri::command(async)]
pub fn compress_pick(
    app: AppHandle,
    state: State<'_, AppState>,
    recent: Option<u32>,
) -> Result<CompressStep, AppError> {
    let Some(path) = pick_pdf_or_recent(&app, &state, "Compress a PDF", recent)? else {
        return Ok(CompressStep::Cancelled);
    };
    let token = state.documents.new_token();
    Ok(state
        .compress
        .inspect(token, path, None, remembered_compress(&state)))
}

/// Tries the password the user typed for the file Compress is waiting on.
#[tauri::command(async)]
pub fn compress_password(
    state: State<'_, AppState>,
    token: u32,
    password: String,
) -> Result<CompressStep, AppError> {
    state
        .compress
        .with_password(token, password, remembered_compress(&state))
}

/// Compress for document `id`, open in a tab: its file as saved, opened with the password
/// the document was opened with.
#[tauri::command(async)]
pub fn compress_document(state: State<'_, AppState>, id: u32) -> Result<CompressStep, AppError> {
    let (path, password) = state.documents.file_of(id)?;
    let token = state.documents.new_token();
    Ok(state
        .compress
        .inspect(token, path, password, remembered_compress(&state)))
}

/// Compresses the file waiting under `token` with `settings` into a file of Lectrix's own,
/// reporting progress on `on_progress`, and remembers the settings. Stopped with
/// `compress_stop`, it fails with the `cancelled` code.
#[tauri::command(async)]
pub fn compress_run(
    state: State<'_, AppState>,
    token: u32,
    settings: CompressSettings,
    on_progress: Channel<CompressProgress>,
) -> Result<CompressOutcome, AppError> {
    if let Ok(mut store) = state.store.lock() {
        store.set_compress_settings(settings);
    }
    state.compress.run(token, settings, move |p| {
        // The webview may have gone away; compressing finishes regardless.
        let _ = on_progress.send(p);
    })
}

#[tauri::command]
pub fn compress_stop(state: State<'_, AppState>, token: u32) {
    state.compress.stop(token);
}

/// Writes the result made for `token` and opens it in a tab: over the file itself, or
/// (`copy`) to a file the Save dialog names, the original then only read. A Save dialog
/// given up writes nothing and keeps the result waiting.
#[tauri::command(async)]
pub fn compress_save(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    token: u32,
    copy: bool,
) -> Result<CompressSaved, AppError> {
    let (path, password) = state.compress.ready(token)?;
    let done = state.compress.result(token)?;
    let target = if copy {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Document".into());
        let Some(target) = pick_save_target(
            &app,
            Some("Save a compressed copy"),
            Some(format!("{stem} (compressed).pdf")),
            path.parent(),
        )?
        else {
            return Ok(CompressSaved::Cancelled);
        };
        target
    } else {
        path.clone()
    };
    let replaced = state.platform.same_file(&path, &target);
    let write = || -> Result<(), AppError> {
        pdf_core::save::replace_with_copy(&done.file, &target)?;
        crate::applog::info(format!(
            "compressed {} into {}",
            path.display(),
            target.display()
        ));
        Ok(())
    };
    // A file open in a tab is read again there.
    let reloaded = match state.documents.clean_tab_of(&target, state.platform) {
        Some(id) => {
            state.image_cache.remove_document(id);
            Some(
                state
                    .documents
                    .rewrite(id, write, password.clone(), state.platform, &state.store)
                    .map(Box::new)?,
            )
        }
        None => {
            write()?;
            None
        }
    };
    state.compress.cancel(token);
    let opened = match reloaded {
        Some(_) => state.open(&target),
        None => state.open_with_password(&target, password.as_deref()),
    };
    Ok(CompressSaved::Saved {
        name: file_name(&target),
        replaced,
        opened: windows::adopt(&app, window.label(), opened),
        reloaded,
        before: done.report.before,
        after: done.report.after,
        pdfa_removed: done.report.pdfa_removed.map(Into::into),
    })
}

/// Forgets the file waiting under `token`, and deletes its result.
#[tauri::command]
pub fn compress_cancel(state: State<'_, AppState>, token: u32) {
    state.compress.cancel(token);
}

// ----- comparing documents (section 6.13) -----

/// Shows the Open dialog for one of the two documents to compare (or takes the recent file
/// at `recent`) and opens it as a source (not a tab). `None` when no file was picked.
#[tauri::command(async)]
pub fn open_compare_source(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    second: bool,
    recent: Option<u32>,
) -> Result<Option<OpenResult>, AppError> {
    let title = if second {
        "Open the second document"
    } else {
        "Open the first document"
    };
    Ok(pick_pdf_or_recent(&app, &state, title, recent)?
        .as_ref()
        .map(|p| windows::adopt(&app, window.label(), state.open_source(p))))
}

/// Opens the file of document `id`, open in a tab, as a source to compare: the file as
/// saved, with the password that opened it.
#[tauri::command(async)]
pub fn open_compare_source_of(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: u32,
) -> Result<OpenResult, AppError> {
    let (path, password) = state.documents.file_of(id)?;
    let opened =
        state
            .documents
            .open_source(&path, password.as_deref(), state.platform, &state.store);
    Ok(windows::adopt(&app, window.label(), opened))
}

/// The Compare panel's options used last, or its defaults.
#[tauri::command]
pub fn compare_settings(state: State<'_, AppState>) -> CompareSettings {
    state
        .store
        .lock()
        .ok()
        .and_then(|s| s.compare_settings())
        .unwrap_or_default()
}

/// Compares document `old` with document `new` (both open as sources), reporting progress
/// on `on_progress`, and remembers the options. Stopped with `compare_stop`, it fails with
/// the `cancelled` code.
#[tauri::command(async)]
pub fn compare_run(
    state: State<'_, AppState>,
    old: u32,
    new: u32,
    settings: CompareSettings,
    on_progress: Channel<CompareProgress>,
) -> Result<CompareOutcome, AppError> {
    if let Ok(mut store) = state.store.lock() {
        store.set_compare_settings(settings);
    }
    let sessions = (state.documents.session(old)?, state.documents.session(new)?);
    state.compare.run((old, new), sessions, settings, move |p| {
        // The webview may have gone away; comparing finishes regardless.
        let _ = on_progress.send(p);
    })
}

#[tauri::command]
pub fn compare_stop(state: State<'_, AppState>, old: u32, new: u32) {
    state.compare.stop((old, new));
}

/// Forgets the comparison of two documents (the Compare view closed, or one of them
/// replaced). Their documents are closed with `close_document`.
#[tauri::command]
pub fn compare_forget(state: State<'_, AppState>, old: u32, new: u32) {
    state.compare.forget((old, new));
}

/// The file names of the two documents compared, and refuses `target` if it is one of
/// their files: those are only read.
fn compare_names(
    state: &AppState,
    old: u32,
    new: u32,
    target: &Path,
) -> Result<(String, String), AppError> {
    let (old_path, _) = state.documents.source(old)?;
    let (new_path, _) = state.documents.source(new)?;
    for path in [&old_path, &new_path] {
        if state.platform.same_file(path, target) {
            return Err(AppError::new(
                format!(
                    "{} is one of the documents being compared.",
                    file_name(path)
                ),
                Some("Save under another name."),
            ));
        }
    }
    Ok((file_name(&old_path), file_name(&new_path)))
}

/// Saves a copy of one of the two documents compared (`side`) with the differences marked
/// and commented, but those numbered in `skip` (ignored), to a file the Save dialog names,
/// and opens it in a tab of `window`. Returns the file's name and what opening it gave, or
/// `None` when the dialog was given up.
#[tauri::command(async)]
pub fn compare_save_annotated(
    window: WebviewWindow,
    state: State<'_, AppState>,
    old: u32,
    new: u32,
    side: CompareSide,
    skip: Vec<u32>,
) -> Result<Option<CompareSaved>, AppError> {
    let app = window.app_handle();
    let id = match side {
        CompareSide::Old => old,
        CompareSide::New => new,
    };
    let (path, password) = state.documents.source(id)?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Document".into());
    let Some(target) = pick_save_target(
        app,
        Some("Save the document with the differences"),
        Some(format!("{stem} (differences).pdf")),
        path.parent(),
    )?
    else {
        return Ok(None);
    };
    let (old_name, new_name) = compare_names(&state, old, new, &target)?;
    let other = match side {
        CompareSide::Old => new_name,
        CompareSide::New => old_name,
    };
    let author = author(&state)?;
    state.compare.save_annotated(
        (old, new),
        side,
        &skip,
        &path,
        password.as_deref(),
        &target,
        &other,
        &author,
    )?;
    crate::applog::info(format!("saved the differences in {}", target.display()));
    Ok(Some(CompareSaved {
        name: file_name(&target),
        opened: windows::adopt(app, window.label(), state.open(&target)),
    }))
}

/// Saves the comparison report (all differences but those numbered in `skip`, in their
/// groups if `grouped`; `when` is the time compared, as the webview's language writes it)
/// to a file the Save dialog names, and opens it in a tab of `window`. Returns the file's
/// name and what opening it gave, or `None` when the dialog was given up.
#[tauri::command(async)]
pub fn compare_save_report(
    window: WebviewWindow,
    state: State<'_, AppState>,
    old: u32,
    new: u32,
    skip: Vec<u32>,
    grouped: bool,
    when: String,
) -> Result<Option<CompareSaved>, AppError> {
    let app = window.app_handle();
    let (old_path, _) = state.documents.source(old)?;
    let (new_path, _) = state.documents.source(new)?;
    let stem = |p: &Path| {
        p.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Document".into())
    };
    let Some(target) = pick_save_target(
        app,
        Some("Save the comparison report"),
        Some(format!(
            "Comparison of {} and {}.pdf",
            stem(&old_path),
            stem(&new_path)
        )),
        new_path.parent(),
    )?
    else {
        return Ok(None);
    };
    let names = compare_names(&state, old, new, &target)?;
    let labels = |id: u32| -> Option<Vec<String>> {
        let info = state.documents.session(id).ok()?.info().ok()?;
        info.labels.map(|l| l.labels)
    };
    state.compare.save_report(
        (old, new),
        &skip,
        &target,
        (&names.0, &names.1),
        (labels(old), labels(new)),
        &when,
        grouped,
    )?;
    crate::applog::info(format!("saved the comparison report {}", target.display()));
    Ok(Some(CompareSaved {
        name: file_name(&target),
        opened: windows::adopt(app, window.label(), state.open(&target)),
    }))
}

/// Print (section 6.12, ADR 0028): the printers, and the dialog's choices used last.
#[tauri::command(async)]
pub fn print_start(state: State<'_, AppState>) -> Result<PrintStart, AppError> {
    Ok(PrintStart {
        printers: state.print.list()?,
        remembered: state.store.lock().ok().and_then(|s| s.print_preferences()),
    })
}

/// What `printer` takes and how it is set.
#[tauri::command(async)]
pub fn print_printer(
    state: State<'_, AppState>,
    printer: String,
) -> Result<PrinterDetails, AppError> {
    state.print.details(&printer)
}

/// Shows `printer`'s own settings dialog (its driver's, on Windows) over the window; its
/// details after, or null if the dialog was cancelled. The settings hold for the jobs that
/// follow while Lectrix runs.
#[tauri::command(async)]
pub fn print_printer_settings(
    window: WebviewWindow,
    state: State<'_, AppState>,
    printer: String,
) -> Result<Option<PrinterDetails>, AppError> {
    state.print.settings_dialog(&printer, handle(&window))
}

/// The window's handle, for a dialog of Windows' over it.
fn handle(window: &WebviewWindow) -> Option<isize> {
    #[cfg(windows)]
    return window.hwnd().ok().map(|h| h.0 as isize);
    #[cfg(not(windows))]
    {
        let _ = window;
        None
    }
}

/// Where each page `settings` asks for goes on its sheet: the dialog's preview.
#[tauri::command(async)]
pub fn print_layout(
    state: State<'_, AppState>,
    id: u32,
    settings: PrintSettings,
) -> Result<PrintLayout, AppError> {
    let session = state.documents.session(id)?;
    state.print.layout(&session, &settings)
}

/// Prints document `id` as `settings` asks, reporting progress on `on_progress`, and
/// remembers the choices. Stopped with `print_stop`, it fails with the `cancelled` code.
#[tauri::command(async)]
pub fn print_run(
    state: State<'_, AppState>,
    id: u32,
    settings: PrintSettings,
    on_progress: Channel<PrintProgress>,
) -> Result<PrintDone, AppError> {
    let session = state.documents.session(id)?;
    let title = state
        .documents
        .path(id)?
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Document".into());
    if let Ok(mut store) = state.store.lock() {
        store.set_print_preferences(settings.preferences());
    }
    state.print.run(id, session, title, settings, move |p| {
        // The webview may have gone away; printing finishes regardless.
        let _ = on_progress.send(p);
    })
}

#[tauri::command]
pub fn print_stop(state: State<'_, AppState>, id: u32) {
    state.print.stop(id);
}

/// Export as images (section 6.14, ADR 0034): the dialog's choices used last.
#[tauri::command]
pub fn export_start(state: State<'_, AppState>) -> Option<ExportPreferences> {
    state.store.lock().ok().and_then(|s| s.export_preferences())
}

/// Page `page` of document `id` as `settings` export it, for the dialog's preview, served
/// at `/export/{token}`. A preview asked for later stops this one (the `cancelled` code).
#[tauri::command(async)]
pub fn export_preview(
    state: State<'_, AppState>,
    id: u32,
    page: u32,
    settings: ExportSettings,
) -> Result<ExportPreview, AppError> {
    let session = state.documents.session(id)?;
    state.export.preview(id, &session, page as usize, &settings)
}

/// Shows the Save dialog for document `id`'s export as `settings` ask, in the document's
/// folder, and plans the export to where it says: the files it writes, and those already
/// there. `None` when the dialog was given up.
#[tauri::command(async)]
pub fn export_pick(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: u32,
    settings: ExportSettings,
) -> Result<Option<ExportTarget>, AppError> {
    use pdf_core::export::names::{self, Naming};
    let session = state.documents.session(id)?;
    let info = session.info()?;
    let labels = info.labels.map(|l| l.labels);
    let count = info.pages.len();
    let (name, folder) = state.documents.save_suggestion(id)?;
    let stem = name
        .as_deref()
        .map(Path::new)
        .and_then(|n| n.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Document".into());
    let format: pdf_core::export::Format = settings.format.into();
    let pages: Vec<usize> = settings.pages.iter().map(|&p| p as usize).collect();
    let naming = match settings.naming {
        crate::ipc::FileNaming::Numbers => Naming::Numbers,
        crate::ipc::FileNaming::Labels => Naming::Labels,
    };
    let suggested = names::suggested(
        &stem,
        &pages,
        count,
        naming,
        labels.as_deref(),
        format.extension(),
    );
    let title = if settings.area.is_some() {
        "Save the area as an image"
    } else if pages.len() == 1 {
        "Export the page as an image"
    } else if settings.one_tiff() {
        "Export the pages as one TIFF file"
    } else {
        "Export the pages as images"
    };
    let picked = match scripted_answer() {
        Some(answer) => answer.and_then(|paths| paths.into_iter().next()),
        None => {
            let mut dialog = window
                .app_handle()
                .dialog()
                .file()
                .set_parent(&window)
                .set_title(title)
                .add_filter(format.name(), format.extensions())
                .set_file_name(suggested);
            if let Some(dir) = folder.as_deref() {
                dialog = dialog.set_directory(dir);
            }
            dialog.blocking_save_file().map(picked_path).transpose()?
        }
    };
    let Some(picked) = picked else {
        state.export.unplan(id);
        return Ok(None);
    };
    state
        .export
        .plan(id, settings, &picked, count, labels.as_deref())
        .map(Some)
}

/// Exports document `id` as `export_pick` planned, without the pages whose files are there
/// already if `skip_existing`, reporting progress on `on_progress`, and remembers the
/// dialog's choices. Stopped with `export_stop`, it fails with the `cancelled` code.
#[tauri::command(async)]
pub fn export_run(
    state: State<'_, AppState>,
    id: u32,
    skip_existing: bool,
    on_progress: Channel<ExportProgress>,
) -> Result<ExportDone, AppError> {
    let session = state.documents.session(id)?;
    if let (Ok(mut store), Some(settings)) = (state.store.lock(), state.export.planned_settings(id))
    {
        store.set_export_preferences(settings.preferences());
    }
    state.export.run(id, &session, skip_existing, move |p| {
        // The webview may have gone away; exporting finishes regardless.
        let _ = on_progress.send(p);
    })
}

/// Puts page `page` of document `id`, or its `area` (the area tool's), on the clipboard as
/// an image (section 6.14): drawn as it shows, annotations and all, at the resolution
/// Settings gives (lower for a large page). Like exporting, it doesn't check the
/// document's copy permission (ADR 0034).
#[tauri::command(async)]
pub fn copy_page_image(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u32,
    page: u32,
    area: Option<crate::ipc::ExportArea>,
) -> Result<CopiedPage, AppError> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    let session = state.documents.session(id)?;
    let dpi = state
        .store
        .lock()
        .map_err(|_| AppError::bad_state())?
        .settings()
        .copy_image_dpi;
    let page = page as usize;
    let list = session.export_list(page, true)?;
    let what = if area.is_some() { "area" } else { "page" };
    let copied = pdf_core::export::copy::copy_image(&list, page, dpi, area.map(Into::into))
        .map_err(|e| match e {
            pdf_core::Error::PageTooLarge { .. } if area.is_some() => AppError::new(
                "This area is too large to copy as an image.",
                Some("Save it as an image instead, or select a smaller area."),
            ),
            pdf_core::Error::PageTooLarge { .. } => AppError::new(
                "This page is too large to copy as an image.",
                Some("Export it with File > Export > Pages as images instead."),
            ),
            e => e.into(),
        })?;
    drop(list);
    let image = tauri::image::Image::new_owned(copied.rgba, copied.width, copied.height);
    app.clipboard().write_image(&image).map_err(|e| {
        crate::applog::warn(format!("copy {what} image: {e}"));
        AppError::new(
            format!("The {what} couldn’t be copied to the clipboard."),
            Some("Try again. If another app is using the clipboard, close it first."),
        )
    })?;
    Ok(CopiedPage {
        width: copied.width,
        height: copied.height,
        dpi: copied.dpi,
    })
}

#[tauri::command]
pub fn export_stop(state: State<'_, AppState>, id: u32) {
    state.export.stop(id);
}

/// Forgets document `id`'s planned export: the dialog closed without exporting.
#[tauri::command]
pub fn export_forget(state: State<'_, AppState>, id: u32) {
    state.export.forget(id);
}

/// Shows the first file of the export `token` names in its folder.
#[tauri::command(async)]
pub fn export_show_in_folder(state: State<'_, AppState>, token: u32) -> Result<(), AppError> {
    let path = state
        .export
        .exported(token)
        .ok_or_else(|| AppError::new("Lectrix no longer knows where those images went.", None))?;
    show_in_folder(state.platform, &path)
}

/// Images in the document (section 6.14, ADR 0035): the dialog's choices used last.
#[tauri::command]
pub fn images_start(state: State<'_, AppState>) -> Option<ImagesPreferences> {
    state.store.lock().ok().and_then(|s| s.images_preferences())
}

/// The images on `settings`' pages of document `id`, each once, as they are exported,
/// telling `on_progress` how many pages were read. A search asked for later stops this one
/// (the `cancelled` code). Like exporting pages, it doesn't check the document's copy
/// permission (ADR 0035).
#[tauri::command(async)]
pub fn images_find(
    state: State<'_, AppState>,
    id: u32,
    settings: ImagesSettings,
    on_progress: Channel<ExportProgress>,
) -> Result<ImagesFound, AppError> {
    let session = state.documents.session(id)?;
    state.images.find(id, &session, &settings, move |p| {
        // The webview may have gone away.
        let _ = on_progress.send(p);
    })
}

/// Shows the Save dialog for document `id`'s images as `settings` ask, in the document's
/// folder, and plans the export to where it says: the files it writes, and those already
/// there. `None` when the dialog was given up.
#[tauri::command(async)]
pub fn images_pick(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: u32,
    settings: ImagesSettings,
) -> Result<Option<ExportTarget>, AppError> {
    let session = state.documents.session(id)?;
    let info = session.info()?;
    let labels = info.labels.map(|l| l.labels);
    let count = info.pages.len();
    let (name, folder) = state.documents.save_suggestion(id)?;
    let stem = name
        .as_deref()
        .map(Path::new)
        .and_then(|n| n.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Document".into());
    let (plan, suggested) =
        state
            .images
            .suggestion(id, &session, &settings, &stem, count, labels.as_deref())?;
    let title = if plan.images.len() == 1 {
        "Export the image"
    } else {
        "Export the images"
    };
    let picked = match scripted_answer() {
        Some(answer) => answer.and_then(|paths| paths.into_iter().next()),
        None => {
            let mut dialog = window
                .app_handle()
                .dialog()
                .file()
                .set_parent(&window)
                .set_title(title)
                .add_filter("Images", &["png", "jpg", "jp2", "j2k"])
                .set_file_name(suggested);
            if let Some(dir) = folder.as_deref() {
                dialog = dialog.set_directory(dir);
            }
            dialog.blocking_save_file().map(picked_path).transpose()?
        }
    };
    let Some(picked) = picked else {
        state.images.unplan(id);
        return Ok(None);
    };
    state
        .images
        .plan(id, settings, &plan, &picked, count, labels.as_deref())
        .map(Some)
}

/// Exports document `id`'s images as `images_pick` planned, without those whose files are
/// there already if `skip_existing`, reporting progress on `on_progress`, and remembers the
/// dialog's choices. Stopped with `images_stop`, it fails with the `cancelled` code.
#[tauri::command(async)]
pub fn images_run(
    state: State<'_, AppState>,
    id: u32,
    skip_existing: bool,
    on_progress: Channel<ExportProgress>,
) -> Result<ImagesDone, AppError> {
    let session = state.documents.session(id)?;
    if let (Ok(mut store), Some(settings)) = (state.store.lock(), state.images.planned_settings(id))
    {
        store.set_images_preferences(settings.preferences());
    }
    let export = &state.export;
    state.images.run(
        id,
        &session,
        skip_existing,
        move |p| {
            // The webview may have gone away; exporting finishes regardless.
            let _ = on_progress.send(p);
        },
        |first| export.remember(first),
    )
}

#[tauri::command]
pub fn images_stop(state: State<'_, AppState>, id: u32) {
    state.images.stop(id);
}

/// Forgets what was found and planned for document `id`'s images: the dialog closed.
#[tauri::command]
pub fn images_forget(state: State<'_, AppState>, id: u32) {
    state.images.forget(id);
}

/// Sets the protection document `id` is saved with next (section 6.9): `null` for its
/// file's own. Not an undo step.
#[tauri::command(async)]
pub fn set_document_protection(
    state: State<'_, AppState>,
    id: u32,
    protection: Option<ProtectionChangeInput>,
) -> Result<crate::ipc::DocumentState, AppError> {
    let session = state.documents.session(id)?;
    Ok(session.set_protection(protection.map(Into::into))?.into())
}

/// Document `id`'s properties (section 6.10): its file, what it declares, its protection.
#[tauri::command(async)]
pub fn get_document_properties(
    state: State<'_, AppState>,
    id: u32,
) -> Result<crate::ipc::DocumentProperties, AppError> {
    let session = state.documents.session(id)?;
    let properties = session.properties()?;
    let protection = session.protection()?.map(Into::into);
    let file = state.documents.saved_file(id)?;
    Ok(crate::ipc::DocumentProperties {
        folder: file
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.display().to_string()),
        file_size: file
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len()),
        version: properties.version,
        description: properties.description.into(),
        created: properties.created,
        modified: properties.modified,
        creator: properties.creator,
        producer: properties.producer,
        tagged: properties.tagged,
        linearized: properties.linearized,
        signatures: properties.signatures,
        protection,
    })
}

/// The fonts pages `from` to `to` (0-based, `to` not included) of document `id` use, each
/// once (section 6.10): asked for a few pages at a time.
#[tauri::command(async)]
pub fn get_document_fonts(
    state: State<'_, AppState>,
    id: u32,
    from: u32,
    to: u32,
) -> Result<Vec<crate::ipc::UsedFont>, AppError> {
    let session = state.documents.session(id)?;
    let fonts = session.fonts(from as usize..to as usize)?;
    Ok(fonts.into_iter().map(Into::into).collect())
}

/// The protection document `id`'s file has, `null` if none (sections 6.9 and 6.10).
#[tauri::command(async)]
pub fn get_document_protection(
    state: State<'_, AppState>,
    id: u32,
) -> Result<Option<ProtectionInfo>, AppError> {
    let session = state.documents.session(id)?;
    Ok(session.protection()?.map(Into::into))
}

/// Closes document `id`. With `remember`, a tab the user closed: the window keeps its file
/// to reopen (File > Reopen closed tab). Returns how many closed tabs the window can reopen.
#[tauri::command]
pub fn close_document(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: u32,
    remember: Option<bool>,
) -> u32 {
    if remember == Some(true)
        && let Some(path) = state.documents.reopenable(id)
    {
        state.windows.remember_closed(window.label(), path);
    }
    if state.documents.close(id).is_some() {
        state.image_cache.remove_document(id);
    }
    state.windows.release(id);
    u32::try_from(state.windows.closed_count(window.label())).unwrap_or(u32::MAX)
}

/// Opens again the tab this window closed last (File > Reopen closed tab, Ctrl+Shift+T),
/// passing over files open in a tab again meanwhile. The path is the one Lectrix had the
/// file open from, never one from the webview.
#[tauri::command(async)]
pub fn reopen_closed_document(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Reopened {
    let label = window.label();
    let mut result = None;
    while let Some(path) = state.windows.take_closed(label) {
        if state
            .documents
            .tabs_showing(&path, state.platform)
            .is_empty()
        {
            result = Some(windows::adopt(&app, label, state.open(&path)));
            break;
        }
    }
    Reopened {
        result,
        remaining: u32::try_from(state.windows.closed_count(label)).unwrap_or(u32::MAX),
    }
}

#[tauri::command(async)]
pub fn get_document_info(state: State<'_, AppState>, id: u32) -> Result<DocumentInfo, AppError> {
    let session = state.documents.session(id)?;
    let path = state.documents.path(id)?;
    // A document not saved under a name yet has no view remembered for a file.
    let untitled = state.documents.is_unsaved(id);
    let view = if untitled {
        None
    } else {
        state
            .store
            .lock()
            .ok()
            .and_then(|s| s.view(&state.platform.file_key(&path)))
    };
    Ok(crate::documents::document_info(
        id,
        session.info()?,
        view,
        untitled,
    ))
}

/// The documents the asking window shows in tabs, for a page that loads after it got
/// them: a window made for a tab moved out of another, a window a tab was moved into
/// (`documents-moved`), or a webview that reloaded (after a renderer crash, or because a
/// test driver navigated it). A moved tab comes with what it kept of its own, once.
#[tauri::command(async)]
pub fn list_open_documents(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Vec<WindowDocument>, AppError> {
    let tabs = state.documents.ids()?;
    let documents = state
        .windows
        .owned_by(window.label())
        .into_iter()
        .filter(|id| tabs.contains(id))
        .filter_map(|id| {
            let document = get_document_info(state.clone(), id).ok()?;
            Some(WindowDocument {
                document,
                handoff: state.windows.take_handoff(id),
            })
        })
        .collect();
    // A window made for a tab has it now, and can ask about its unsaved changes.
    state.windows.set_ready(window.label());
    Ok(documents)
}

// ----- windows (section 8) -----

/// Moves the tab of document `id` out of the asking window: into a new window, or into
/// another one that is open. Returns the label of the window that has it now, or null
/// when it stays (`MoveTarget::Cursor` found nowhere to go). The document itself stays as
/// it is, unsaved changes and undo history included; `handoff` is what the tab keeps
/// outside it, for its new window.
#[tauri::command(async)]
pub fn move_document(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: u32,
    target: MoveTarget,
    handoff: TabHandoff,
) -> Result<Option<String>, AppError> {
    let from = window.label();
    if state.windows.owner(id).as_deref() != Some(from) || !state.documents.ids()?.contains(&id) {
        return Err(AppError::document_closed());
    }
    // An open window to move into, or a new one: under the cursor, or beside this one.
    let (existing, at_cursor) = match target {
        MoveTarget::New => (None, false),
        MoveTarget::Cursor { or_new } => match windows::under_cursor(&app, from) {
            Some(label) => (Some(label), true),
            None if or_new => (None, true),
            None => return Ok(None),
        },
        MoveTarget::Window { label } => {
            if label == from || app.get_webview_window(&label).is_none() {
                return Err(AppError::new(
                    "That window is no longer open.",
                    Some("Move the tab to a new window instead."),
                ));
            }
            (Some(label), false)
        }
    };
    state.windows.set_handoff(id, handoff);
    // A change to its file that this window was told about: the next one is told again.
    state.documents.report_again(id);
    if let Some(label) = existing {
        windows::move_into(&app, id, &label);
        crate::applog::info(format!("document {id} moved to window {label}"));
        return Ok(Some(label));
    }
    let label = windows::next_label(&app);
    // Before the window is made: it asks for its documents as soon as it starts.
    state.windows.own(id, &label);
    if let Err(e) = windows::create_for_tab(&app, &window, at_cursor, &label) {
        crate::applog::error(format!("could not make window {label}: {e}"));
        state.windows.own(id, from);
        state.windows.take_handoff(id);
        return Err(AppError::new(
            "A new window couldn’t be opened.",
            Some("The tab stays where it is. Try again."),
        ));
    }
    crate::applog::info(format!("document {id} moved to the new window {label}"));
    Ok(Some(label))
}

/// Lectrix's other windows, for "Move to window", in the order they were made.
#[tauri::command]
pub fn list_windows(app: AppHandle, window: WebviewWindow) -> Vec<WindowEntry> {
    let mut others: Vec<WindowEntry> = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| label != window.label() && !crate::audience::is_audience(label))
        .map(|(label, w)| WindowEntry {
            title: w.title().unwrap_or_default(),
            label,
        })
        .collect();
    // "main", then "window-2", "window-3"… by number.
    others.sort_by_key(|w| {
        w.label
            .rsplit('-')
            .next()
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(0)
    });
    others
}

/// File > Exit, or restarting into an update: asks every other window to close, as its
/// own close button would, so each asks about its unsaved changes first. The asking window
/// closes itself once they are gone (`list_windows` is then empty).
#[tauri::command(async)]
pub fn close_other_windows(app: AppHandle, window: WebviewWindow) {
    for (label, other) in app.webview_windows() {
        // An audience screen goes with its window.
        if label == window.label() || crate::audience::is_audience(&label) {
            continue;
        }
        // One made a moment ago can't ask yet.
        windows::wait_until_started(&app, &label);
        // Where the user can see what it asks.
        let _ = other.unminimize();
        if let Err(e) = other.close() {
            crate::applog::warn(format!("could not ask window {label} to close: {e}"));
        }
    }
}

#[tauri::command(async)]
pub fn get_page_text(state: State<'_, AppState>, id: u32, page: u32) -> Result<PageText, AppError> {
    let session = state.documents.session(id)?;
    let (text, revision) = session.page_text(page as usize)?;
    // A page whose links can't be read is still read and selected.
    let links = match session.page_links(page as usize) {
        Ok((links, _)) => links,
        Err(e) => {
            crate::applog::warn(format!("document {id}: links of page {page}: {e:?}"));
            Vec::new()
        }
    };
    // As are its fields.
    let fields = match session.page_fields(page as usize) {
        Ok((fields, _)) => fields,
        Err(e) => {
            crate::applog::warn(format!("document {id}: fields of page {page}: {e:?}"));
            Vec::new()
        }
    };
    Ok(PageText::new(page as usize, revision, text, links, fields))
}

/// Every widget of document `id`'s form with its properties, as Prepare form shows them
/// (ADR 0040).
#[tauri::command(async)]
pub fn get_form_design(
    state: State<'_, AppState>,
    id: u32,
) -> Result<crate::forms::FormDesign, AppError> {
    let (design, revision) = state.documents.session(id)?.form_design()?;
    Ok(crate::forms::FormDesign::new(design, revision))
}

/// Every Fill & Sign item of document `id`, Lectrix's and Acrobat's (section 6.15, ADR
/// 0045).
#[tauri::command(async)]
pub fn get_fill_sign_items(
    state: State<'_, AppState>,
    id: u32,
) -> Result<crate::fillsign::FillSignItems, AppError> {
    let (items, revision) = state.documents.session(id)?.fill_sign_items()?;
    Ok(crate::fillsign::FillSignItems {
        revision,
        items: items.into_iter().map(Into::into).collect(),
    })
}

/// Copies Fill & Sign items of document `id` to the system clipboard, for pasting into
/// any document (section 6.15): their text, if any, is the clipboard's plain text.
#[tauri::command(async)]
pub fn copy_fill_sign_items(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u32,
    items: Vec<crate::fillsign::FillSignRef>,
) -> Result<(), AppError> {
    let page = items.first().map_or(0, |r| r.page);
    let refs = items.iter().map(|r| (r.page as usize, r.id)).collect();
    let clip = state.documents.session(id)?.copy_fill_sign(refs)?;
    let data = crate::fillsign::FillSignClip {
        doc: id,
        page,
        rects: clip
            .items
            .iter()
            .map(|i| {
                [
                    i.rect.x0 as f32,
                    i.rect.y0 as f32,
                    i.rect.x1 as f32,
                    i.rect.y1 as f32,
                ]
            })
            .collect(),
        data: crate::fillsign::base64_encode(&clip.pdf),
    };
    let json = serde_json::to_string(&data).map_err(|_| AppError::bad_state())?;
    let text: Vec<String> = clip.items.into_iter().filter_map(|i| i.text).collect();
    crate::fieldclip::write(
        &app,
        crate::fieldclip::FILL_SIGN_MARK,
        &json,
        text.join("\n"),
    )
    .map_err(|e| {
        crate::applog::warn(format!("copy Fill & Sign items: {e}"));
        AppError::new(
            "The items couldn’t be copied to the clipboard.",
            Some("Try again. If another app is using the clipboard, close it first."),
        )
    })
}

/// The Fill & Sign items on the system clipboard, or null when it holds something else.
#[tauri::command(async)]
pub fn paste_fill_sign_items() -> Option<crate::fillsign::FillSignClip> {
    let json = crate::fieldclip::read(crate::fieldclip::FILL_SIGN_MARK)?;
    let mut clip: crate::fillsign::FillSignClip = serde_json::from_str(&json).ok()?;
    // What the items are is read from them, not from what the clipboard says of them.
    let pdf = crate::fillsign::base64_decode(&clip.data)?;
    let items = pdf_core::fillsign::read_clip(&pdf).ok()?;
    if items.is_empty() {
        return None;
    }
    clip.rects = items
        .iter()
        .map(|i| {
            [
                i.rect.x0 as f32,
                i.rect.y0 as f32,
                i.rect.x1 as f32,
                i.rect.y1 as f32,
            ]
        })
        .collect();
    Some(clip)
}

/// The lines to write on that page `page` of document `id` draws, where Fill & Sign puts
/// text clicked on them (section 6.15).
#[tauri::command(async)]
pub fn get_writing_lines(
    state: State<'_, AppState>,
    id: u32,
    page: u32,
) -> Result<crate::fillsign::WritingLines, AppError> {
    let (lines, revision) = state.documents.session(id)?.writing_lines(page as usize)?;
    Ok(crate::fillsign::WritingLines {
        revision,
        lines: lines
            .into_iter()
            .map(|l| [l.x0 as f32, l.x1 as f32, l.y as f32])
            .collect(),
    })
}

/// The digital signatures in document `id`'s file, checked (section 6.17): what is saved,
/// not changes that aren't yet. The file is read on this command's thread, so the document
/// can be read and changed meanwhile. With `online`, the issuers of trusted signers'
/// certificates are asked whether they withdrew them, if Settings allow it; without, a
/// signature that waits for that says so (`pending`).
#[tauri::command(async)]
pub fn check_signatures(
    state: State<'_, AppState>,
    id: u32,
    online: bool,
) -> Result<Vec<crate::signatures::SignatureInfo>, AppError> {
    let started = Instant::now();
    let (file, password) = state.documents.session(id)?.source()?;
    let own = state.certificates.own();
    // Measurement and test runs never go online.
    let allowed = std::env::var_os("LECTRIX_EPHEMERAL").is_none()
        && state
            .store
            .lock()
            .map_err(|_| AppError::bad_state())?
            .settings()
            .check_certificates_online;
    let check = |revocations: &dyn Revocations| {
        pdf_core::signature::check_file_with(&file, password.as_deref(), &own, revocations)
    };
    let found = match (allowed, online) {
        (false, _) => check(&Off),
        (true, false) => check(&state.issuers.known()),
        (true, true) => check(&state.issuers.asking()),
    }?;
    crate::applog::info(format!(
        "document {id}: {} signatures checked {}in {:.0} ms",
        found.len(),
        if allowed && online { "online " } else { "" },
        started.elapsed().as_secs_f64() * 1000.0
    ));
    Ok(state.certificates.report(found, &own))
}

/// The certificates the user signs with (section 6.17), the one used last first, then the
/// others Windows keeps.
#[tauri::command(async)]
pub fn list_signing_certificates(
    state: State<'_, AppState>,
) -> Vec<crate::signing::SigningCertificate> {
    state.signing.list()
}

/// Asks for a certificate file and remembers where it is, first in the list returned; null
/// if the user cancels.
#[tauri::command(async)]
pub fn pick_signing_certificate(
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Option<Vec<crate::signing::SigningCertificate>>, AppError> {
    let picked = match scripted_answer() {
        Some(answer) => answer.and_then(|paths| paths.into_iter().next()),
        None => window
            .app_handle()
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Sign with a certificate file")
            .add_filter("Certificates with a private key", &["pfx", "p12"])
            .blocking_pick_file()
            .map(picked_path)
            .transpose()?,
    };
    picked.map(|path| state.signing.add(&path)).transpose()
}

/// Forgets a certificate file, which stays where it is.
#[tauri::command(async)]
pub fn forget_signing_certificate(
    state: State<'_, AppState>,
    certificate: String,
) -> Vec<crate::signing::SigningCertificate> {
    state.signing.forget(&certificate)
}

/// Makes a self-signed certificate and saves it as a certificate file where the user picks,
/// first in the list returned; null if the user cancels.
#[tauri::command(async)]
pub fn create_signing_certificate(
    window: WebviewWindow,
    state: State<'_, AppState>,
    new: crate::signing::NewCertificateInput,
) -> Result<Option<Vec<crate::signing::SigningCertificate>>, AppError> {
    let (identity, file) = state.signing.make(new)?;
    // A name such as "A/B" is no file name.
    let name: String = identity
        .certificate
        .name()
        .chars()
        .map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    let picked = match scripted_answer() {
        Some(answer) => answer.and_then(|paths| paths.into_iter().next()),
        None => window
            .app_handle()
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Save your certificate")
            .add_filter("Certificates with a private key", &["pfx"])
            .set_file_name(format!("{name}.pfx"))
            .blocking_save_file()
            .map(picked_path)
            .transpose()?,
    };
    let Some(mut path) = picked else {
        return Ok(None);
    };
    if path.extension().is_none() {
        path.set_extension("pfx");
    }
    let list = state.signing.store(&path, &file, &identity)?;
    crate::applog::info("made a certificate to sign with");
    Ok(Some(list))
}

/// Opens a certificate file with its password, to say whose it is; returns the list, that
/// one first. Neither the password nor the key is kept.
#[tauri::command(async)]
pub fn open_signing_certificate(
    state: State<'_, AppState>,
    certificate: String,
    password: String,
) -> Result<Vec<crate::signing::SigningCertificate>, AppError> {
    state.signing.open(&certificate, &password.into(), None)?;
    Ok(state.signing.list())
}

/// How a signature with a certificate will look, `width` by `height` points, as a PNG in
/// base64; null for a certificate file until it was opened once.
#[tauri::command(async)]
pub fn preview_signature(
    state: State<'_, AppState>,
    certificate: String,
    look: crate::signing::SignLook,
    width: f64,
    height: f64,
    scale: f32,
) -> Result<Option<String>, AppError> {
    let Some(certificate) = state.signing.certificate(&certificate) else {
        return Ok(None);
    };
    let request = crate::signing::request(crate::signing::SignPlace::Invisible, look)?;
    // What the dialog shows is small: a sharp picture of it is too.
    let most = 2000.0 / width.max(height).max(1.0);
    let scale = f64::from(scale).min(most).max(0.01) as f32;
    let image = pdf_core::signature::write::preview(&certificate, &request, width, height, scale)
        .map_err(crate::signing::signing_error)?;
    let png = pdf_core::render::encode_rgba_png(&image)?;
    Ok(Some(crate::fillsign::base64_encode(&png)))
}

/// Signs document `id` and saves it, with its unsaved changes, where the user picks: the
/// Save dialog opens beside the document, offering a name of its own
/// ("contract-signed.pdf"). Null if the user cancels there; refusing Windows the PIN it asks
/// for is an error of its own (`Cancelled`), which leaves everything as it was, and so is a
/// time server that fails (`TimeServer`): asked `again` after it, it saves where the user
/// picked before.
#[tauri::command(async)]
pub fn sign_document(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: u32,
    request: crate::signing::SignRequestInput,
) -> Result<Option<crate::signing::SignedSave>, AppError> {
    // First what can be wrong: nobody wants to pick a name for nothing.
    let identity = Arc::new(state.signing.open(
        &request.certificate,
        &request.password.into(),
        handle(&window),
    )?);
    let before = state.signing.take_target(id).filter(|_| request.again);
    let target = match before {
        Some(target) => Some(target),
        None => pick_signed_target(&app, &state, id)?,
    };
    let Some(target) = target else {
        return Ok(None);
    };
    let time_server = request
        .time_stamp
        .then(|| {
            let store = state.store.lock().map_err(|_| AppError::bad_state())?;
            Ok::<_, AppError>(crate::signing::time_server(
                &identity.certificate,
                &store.settings().time_server,
            ))
        })
        .transpose()?
        .flatten();
    let stamped = time_server.is_some();
    // The time is now, not when the dialog opened.
    let request = pdf_core::signature::write::Request {
        certify: request.certify,
        anyway: request.anyway,
        time_server,
        ..crate::signing::request(request.place, request.look)?
    };
    let started = Instant::now();
    let signed = state.documents.save_with(
        id,
        Some(target.clone()),
        state.platform,
        &state.store,
        |session, _| {
            let signed = session
                .sign(identity, request, target.clone())
                .map_err(crate::signing::signing_error)?;
            Ok((signed.save, (signed.field, signed.xfa_removed)))
        },
    );
    if signed
        .as_ref()
        .is_err_and(|e| e.code == crate::ipc::ErrorCode::TimeServer)
    {
        state.signing.keep_target(id, target);
    }
    let (saved, (field, xfa_removed)) = signed?;
    crate::applog::info(format!(
        "document {id}: signed{} and saved in {:.0} ms",
        if stamped { ", time stamped" } else { "" },
        started.elapsed().as_secs_f64() * 1000.0
    ));
    Ok(Some(crate::signing::SignedSave {
        saved,
        field,
        xfa_removed,
    }))
}

/// Asks where to save document `id` once it is signed; `None` if the user cancels.
fn pick_signed_target(
    app: &AppHandle,
    state: &AppState,
    id: u32,
) -> Result<Option<PathBuf>, AppError> {
    let (name, folder) = state.documents.save_suggestion(id)?;
    let stem = name
        .as_deref()
        .and_then(|n| Path::new(n).file_stem())
        .map_or_else(
            || "Document".to_owned(),
            |s| s.to_string_lossy().into_owned(),
        );
    let stem = stem.strip_suffix("-signed").unwrap_or(&stem);
    pick_save_target(
        app,
        Some("Save the signed document"),
        Some(format!("{stem}-signed.pdf")),
        folder.as_deref(),
    )
}

/// Opens the version of document `id` that a signature is over, which ends at `end` in its
/// file, as a document of its own: for reading only, and without a file until it is saved.
#[tauri::command(async)]
pub fn open_signed_version(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: u32,
    end: u64,
) -> Result<OpenResult, AppError> {
    let (file, password) = state.documents.session(id)?.source()?;
    let (_, folder) = state.documents.save_suggestion(id)?;
    let name = file_name(&state.documents.path(id)?);
    let stem = Path::new(&name)
        .file_stem()
        .map_or(name.clone(), |s| s.to_string_lossy().into_owned());
    let target = state
        .documents
        .new_working_copy(&format!("{stem} (as signed).pdf"))?;
    if let Err(e) = pdf_core::signature::write_revision(&file, end, &target) {
        state.documents.remove_working_copy(&target);
        return Err(e.into());
    }
    let opened = state
        .documents
        .open_version(&target, password.as_deref(), folder);
    Ok(windows::adopt(&app, window.label(), opened))
}

/// The certificates the user trusts to sign documents, besides those the system does.
#[tauri::command]
pub fn list_trusted_certificates(
    state: State<'_, AppState>,
) -> Vec<crate::signatures::CertificateInfo> {
    state.certificates.list()
}

/// Trusts a certificate read from a document, by its fingerprint, or stops trusting it, and
/// tells every window.
#[tauri::command]
pub fn set_certificate_trusted(
    app: AppHandle,
    state: State<'_, AppState>,
    fingerprint: String,
    trusted: bool,
) -> Result<Vec<crate::signatures::CertificateInfo>, AppError> {
    let list = state.certificates.set(&fingerprint, trusted)?;
    crate::applog::info(format!(
        "a certificate is {} trusted",
        if trusted { "now" } else { "no longer" }
    ));
    if let Err(e) = app.emit(crate::signatures::TRUST_CHANGED, ()) {
        crate::applog::warn(format!("could not tell the windows of it: {e}"));
    }
    Ok(list)
}

/// The signature and initials kept for Fill & Sign.
#[tauri::command]
pub fn get_saved_signatures(state: State<'_, AppState>) -> crate::fillsign::SavedSignatures {
    state.signatures.get()
}

/// Keeps a signature or initials for the next document, or forgets them (`ink` null).
#[tauri::command]
pub fn keep_signature(
    state: State<'_, AppState>,
    slot: crate::fillsign::SignatureSlot,
    ink: Option<crate::fillsign::SignatureInkInput>,
) -> Result<crate::fillsign::SavedSignatures, AppError> {
    // A picture that can't be read back isn't kept.
    if let Some(ink) = &ink {
        ink.clone().into_core()?;
    }
    let saved = state.signatures.set(slot, ink.clone())?;
    crate::applog::info(format!(
        "{} {}",
        if ink.is_some() {
            "kept the"
        } else {
            "removed the kept"
        },
        match slot {
            crate::fillsign::SignatureSlot::Signature => "signature",
            crate::fillsign::SignatureSlot::Initials => "initials",
        }
    ));
    Ok(saved)
}

/// Shows the Open dialog for a picture of a signature and makes the picture picked a
/// signature (its paper transparent, cropped, scaled down). None if the user cancels.
#[tauri::command(async)]
pub fn pick_signature_image(
    window: WebviewWindow,
) -> Result<Option<crate::fillsign::SignaturePicture>, AppError> {
    const KINDS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff"];
    let picked = match scripted_answer() {
        Some(answer) => answer.and_then(|paths| paths.into_iter().next()),
        None => window
            .app_handle()
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Signature from a picture")
            .add_filter("Pictures", KINDS)
            .blocking_pick_file()
            .map(picked_path)
            .transpose()?,
    };
    let Some(path) = picked else {
        return Ok(None);
    };
    let bytes = std::fs::read(&path).map_err(pdf_core::Error::from)?;
    let image = pdf_core::fillsign::image::from_file(&bytes).map_err(|e| {
        crate::applog::warn(format!("signature picture {}: {e}", path.display()));
        match e {
            pdf_core::Error::InvalidArgument(reason) if reason.contains("no signature") => AppError::new(
                "Lectrix found no signature on that picture.",
                Some("Pick a picture of your signature in dark ink on light paper, or with a transparent background."),
            ),
            _ => AppError::new(
                "Lectrix can’t read that picture.",
                Some("Pick a PNG or JPEG picture of your signature."),
            ),
        }
    })?;
    let png = pdf_core::fillsign::image::to_png(&image)?;
    Ok(Some(crate::fillsign::SignaturePicture {
        png: crate::fillsign::base64_encode(&png),
        width: image.width,
        height: image.height,
    }))
}

/// The installed handwriting fonts a typed signature can be written in.
#[tauri::command(async)]
pub fn signature_fonts() -> Vec<String> {
    pdf_core::fonts::fallback::handwriting_families("AaBbCc")
}

/// The installed fonts Fill & Sign's text can be written in, by family, sorted: those that
/// may be embedded, with Latin letters (section 6.15). Found once a run.
#[tauri::command(async)]
pub fn fill_sign_fonts() -> Vec<String> {
    pdf_core::fonts::fallback::text_families().to_vec()
}

/// Shows the Open dialog for form data (FDF, XFDF) and reads the file picked (section
/// 6.15): its values, which `importFormData` then fills in. None if the user cancels.
#[tauri::command(async)]
pub fn pick_form_data(
    window: WebviewWindow,
) -> Result<Option<crate::forms::FormDataFile>, AppError> {
    let picked = match scripted_answer() {
        Some(answer) => answer.and_then(|paths| paths.into_iter().next()),
        None => window
            .app_handle()
            .dialog()
            .file()
            .set_parent(&window)
            .set_title("Import form data")
            .add_filter("Form data", &["fdf", "xfdf"])
            .blocking_pick_file()
            .map(picked_path)
            .transpose()?,
    };
    let Some(path) = picked else {
        return Ok(None);
    };
    let bytes = std::fs::read(&path).map_err(pdf_core::Error::from)?;
    let values = pdf_core::forms::data::read_file(&bytes)?;
    Ok(Some(crate::forms::FormDataFile {
        name: file_name(&path),
        values: values.into_iter().map(Into::into).collect(),
    }))
}

/// Writes every field's value of document `id` to a file the Save dialog names, as FDF or
/// XFDF by its extension (section 6.15). None if the user cancels.
#[tauri::command(async)]
pub fn export_form_data(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: u32,
) -> Result<Option<crate::forms::FormDataExported>, AppError> {
    use pdf_core::forms::data::{self, DataFormat};
    let values = state.documents.session(id)?.form_values()?;
    if values.is_empty() {
        return Err(AppError::new(
            "This document’s form has no fields with values to export.",
            Some(
                "Text fields, checkboxes, radio buttons, dropdowns and lists have values; buttons and signature fields don’t.",
            ),
        ));
    }
    let (name, folder) = state.documents.save_suggestion(id)?;
    let stem = name
        .as_deref()
        .and_then(|n| Path::new(n).file_stem())
        .map_or_else(|| "Form".to_owned(), |s| s.to_string_lossy().into_owned());
    let picked = match scripted_answer() {
        Some(answer) => answer.and_then(|paths| paths.into_iter().next()),
        None => {
            let mut dialog = window
                .app_handle()
                .dialog()
                .file()
                .set_parent(&window)
                .set_title("Export form data")
                .add_filter("Form data (FDF)", &["fdf"])
                .add_filter("Form data (XFDF)", &["xfdf"])
                .set_file_name(format!("{stem}.fdf"));
            if let Some(dir) = folder.as_deref() {
                dialog = dialog.set_directory(dir);
            }
            dialog.blocking_save_file().map(picked_path).transpose()?
        }
    };
    let Some(mut target) = picked else {
        return Ok(None);
    };
    let format = match target
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
    {
        Some(e) if e == "xfdf" => DataFormat::Xfdf,
        Some(e) if e == "fdf" => DataFormat::Fdf,
        _ => {
            let mut with = target.into_os_string();
            with.push(".fdf");
            target = PathBuf::from(with);
            DataFormat::Fdf
        }
    };
    let bytes = match format {
        DataFormat::Fdf => data::write_fdf(&values, name.as_deref()),
        DataFormat::Xfdf => data::write_xfdf(&values, name.as_deref()).into_bytes(),
    };
    pdf_core::save::write_bytes_atomic(&target, &bytes)?;
    crate::applog::info(format!(
        "exported {} field values as {}",
        values.len(),
        format.extension()
    ));
    Ok(Some(crate::forms::FormDataExported {
        name: file_name(&target),
        fields: u32::try_from(values.len()).unwrap_or(u32::MAX),
    }))
}

/// What a flattened copy of document `id` would draw into its pages (section 6.15).
#[tauri::command(async)]
pub fn flatten_info(
    state: State<'_, AppState>,
    id: u32,
) -> Result<crate::forms::FlattenInfo, AppError> {
    Ok(state.documents.session(id)?.flatten_count()?.into())
}

/// Writes a flattened copy of document `id` where the Save dialog says (its fields, and
/// with `annotations` its annotations, drawn into the pages as they print) and opens it in
/// a tab (section 6.15). The document itself is not changed. None if the user cancels.
#[tauri::command(async)]
pub fn save_flattened_copy(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: u32,
    annotations: bool,
) -> Result<Option<crate::forms::FlattenedSaved>, AppError> {
    let session = state.documents.session(id)?;
    let (name, folder) = state.documents.save_suggestion(id)?;
    let stem = name
        .as_deref()
        .and_then(|n| Path::new(n).file_stem())
        .map_or_else(
            || "Document".to_owned(),
            |s| s.to_string_lossy().into_owned(),
        );
    let Some(target) = pick_save_target(
        &app,
        Some("Save a flattened copy"),
        Some(format!("{stem} (flattened).pdf")),
        folder.as_deref(),
    )?
    else {
        return Ok(None);
    };
    if !state
        .documents
        .tabs_showing(&target, state.platform)
        .is_empty()
    {
        return Err(AppError::new(
            "That file is open in Lectrix.",
            Some("Save the flattened copy under another name, or close that file first."),
        ));
    }
    let started = Instant::now();
    let done = session.flatten_copy(&target, annotations)?;
    crate::applog::info(format!(
        "flattened copy: {} field widgets and {} annotations in {:.0} ms",
        done.flattened.fields,
        done.flattened.annotations,
        started.elapsed().as_secs_f64() * 1000.0
    ));
    let opened = windows::adopt(&app, window.label(), state.open(&target));
    Ok(Some(crate::forms::FlattenedSaved {
        name: file_name(&target),
        opened,
        flattened: done.flattened.into(),
        pdfa_removed: done.pdfa_removed.map(Into::into),
    }))
}

/// The most pages one call of `find_form_fields` looks at.
const MAX_FIND_CHUNK: u32 = 16;

/// Find fields (section 6.15): the fields proposed for pages `start .. start + count` of
/// document `id` (at most 16 per call, so the frontend shows progress and can stop), none
/// where its form has a field.
#[tauri::command(async)]
pub fn find_form_fields(
    state: State<'_, AppState>,
    id: u32,
    start: u32,
    count: u32,
) -> Result<crate::forms::FoundFields, AppError> {
    let start = start as usize;
    let end = start + count.min(MAX_FIND_CHUNK) as usize;
    let (found, revision) = state.documents.session(id)?.find_fields(start..end)?;
    Ok(crate::forms::FoundFields {
        revision,
        fields: found.into_iter().map(Into::into).collect(),
    })
}

/// What each page of document `id` asks of a presentation: its transition and how long
/// it shows (section 6.1).
#[tauri::command(async)]
pub fn get_page_presentation(
    state: State<'_, AppState>,
    id: u32,
) -> Result<Vec<PagePresentation>, AppError> {
    let (pages, _) = state.documents.session(id)?.page_presentation()?;
    Ok(pages.into_iter().map(PagePresentation::from).collect())
}

/// Searches pages `start .. start + count` (at most 64 per call).
#[tauri::command(async)]
pub fn search_text(
    state: State<'_, AppState>,
    id: u32,
    query: String,
    start: u32,
    count: u32,
) -> Result<SearchChunk, AppError> {
    let session = state.documents.session(id)?;
    let start = start as usize;
    let end = start + count.min(MAX_SEARCH_CHUNK) as usize;
    let (pages, revision) = session.search(&query, start..end)?;
    let mut words: Vec<SearchWord> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for word in pages.iter().flat_map(|p| &p.words) {
        match index.get(&word.text) {
            Some(&i) => words[i].count += word.count,
            None => {
                index.insert(word.text.clone(), words.len());
                words.push(SearchWord {
                    text: word.text.clone(),
                    count: word.count,
                });
            }
        }
    }
    Ok(SearchChunk {
        revision,
        words,
        pages: pages
            .into_iter()
            .map(|p| PageHits {
                page: u32::try_from(p.page).unwrap_or(u32::MAX),
                hits: p
                    .hits
                    .into_iter()
                    .map(|h| h.quads.into_iter().flatten().collect())
                    .collect(),
            })
            .collect(),
    })
}

#[tauri::command(async)]
pub fn apply_operation(
    state: State<'_, AppState>,
    id: u32,
    operation: OperationInput,
) -> Result<DocumentChange, AppError> {
    let author = author(&state)?;
    let operation = operation.into_operation(&state.documents, &author)?;
    let change = state.documents.session(id)?.apply(operation)?;
    Ok(change.into())
}

// ----- annotations (sections 5 and 6.5) -----

/// The author name new annotations get: from Settings, else the Windows user name.
fn author(state: &AppState) -> Result<String, AppError> {
    let stored = state
        .store
        .lock()
        .map_err(|_| AppError::bad_state())?
        .settings()
        .author
        .clone();
    Ok(stored.unwrap_or_else(|| default_author(state.platform)))
}

fn default_author(platform: &dyn Platform) -> String {
    platform
        .user_name()
        .unwrap_or_else(|| "Lectrix user".to_owned())
}

/// Counts the problems "Repair annotations" would fix (section 5.3).
#[tauri::command(async)]
pub fn scan_annotations_for_repair(
    state: State<'_, AppState>,
    id: u32,
) -> Result<RepairSummary, AppError> {
    Ok(state.documents.session(id)?.scan_annotations()?.into())
}

/// Fixes them, as one undo step, and logs every change with the annotation's object
/// number (section 5.3).
#[tauri::command(async)]
pub fn repair_annotations(state: State<'_, AppState>, id: u32) -> Result<DocumentChange, AppError> {
    let session = state.documents.session(id)?;
    let change = session.apply(pdf_core::ops::Operation::RepairAnnotations)?;
    let name = state
        .documents
        .path(id)
        .map(|p| file_name(&p))
        .unwrap_or_default();
    for c in change.repairs.iter().flatten() {
        crate::applog::info(format!("repair {name}: {c}"));
    }
    Ok(change.into())
}

// ----- settings -----

fn settings_of(stored: &StoredSettings, platform: &dyn Platform) -> Settings {
    let default_author = default_author(platform);
    Settings {
        author: stored
            .author
            .clone()
            .unwrap_or_else(|| default_author.clone()),
        default_author,
        appearance: stored.appearance,
        scroll_mode: stored.scroll_mode,
        toolbar_style: stored.toolbar_style,
        toolbar_dock: stored.toolbar_dock,
        toolbar_position: stored.toolbar_position,
        toolbar_visibility: stored.toolbar_visibility,
        start_layout: stored.start_layout,
        quick_bar: stored.quick_bar,
        quick_tools: stored.quick_tools.clone(),
        web_lookups: stored.web_lookups.clone(),
        lookup_language: stored.lookup_language.clone(),
        lookup_shortened_notice: stored.lookup_shortened_notice,
        check_for_updates: stored.check_for_updates,
        check_certificates_online: stored.check_certificates_online,
        time_server: stored.time_server.clone(),
        smooth_zoom: stored.smooth_zoom,
        smooth_annotation_scroll: stored.smooth_annotation_scroll,
        smooth_page_turn: stored.smooth_page_turn,
        smooth_bookmark_scroll: stored.smooth_bookmark_scroll,
        smooth_search_scroll: stored.smooth_search_scroll,
        search_markers: stored.search_markers,
        search_follows_view: stored.search_follows_view,
        tooltip_delay_ms: stored.tooltip_delay_ms,
        open_comment_after_markup: stored.open_comment_after_markup,
        remember_annotation_style: stored.remember_annotation_style,
        remember_annotation_sort: stored.remember_annotation_sort,
        annotation_sort: stored.annotation_sort,
        selection_handles: stored.selection_handles,
        pdfa_read_only: stored.pdfa_read_only,
        highlight_links: stored.highlight_links,
        link_previews: stored.link_previews,
        highlight_fields: stored.highlight_fields,
        run_form_scripts: stored.run_form_scripts,
        fill_sign_date_format: stored.fill_sign_date_format,
        presentation_transitions: stored.presentation_transitions,
        presentation_timing: stored.presentation_timing,
        presenter_view: stored.presenter_view,
        copy_image_dpi: stored.copy_image_dpi,
        page_adjustments: stored.page_adjustments,
        dark_theme_sepia: stored.dark_theme_sepia,
        dark_theme_invert: stored.dark_theme_invert,
        color_panel_on_hover: stored.color_panel_on_hover,
        preset_colors: stored.preset_colors.clone(),
        shortcuts: stored.shortcuts.clone(),
    }
}

/// The most commands with their own shortcuts, keys for one command, and characters in a
/// name or a key, that are stored: far more than the app has, so app data stays small
/// whatever the webview sends.
const MAX_SHORTCUT_COMMANDS: usize = 200;
const MAX_SHORTCUT_KEYS: usize = 4;
const MAX_SHORTCUT_CHARS: usize = 40;

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<Settings, AppError> {
    let store = state.store.lock().map_err(|_| AppError::bad_state())?;
    Ok(settings_of(store.settings(), state.platform))
}

/// Stores the settings and applies the appearance to the window at once.
#[tauri::command]
pub fn set_settings(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    settings: SettingsInput,
) -> Result<Settings, AppError> {
    let author = settings.author.trim();
    let stored = StoredSettings {
        // The default name is not stored, so it follows the Windows account.
        author: (!author.is_empty() && author != default_author(state.platform))
            .then(|| author.chars().take(200).collect()),
        appearance: settings.appearance,
        scroll_mode: settings.scroll_mode,
        toolbar_style: settings.toolbar_style,
        toolbar_dock: settings.toolbar_dock,
        toolbar_position: settings.toolbar_position,
        toolbar_visibility: settings.toolbar_visibility,
        start_layout: settings.start_layout,
        quick_bar: settings.quick_bar,
        quick_tools: settings
            .quick_tools
            .iter()
            .enumerate()
            .filter(|&(i, t)| !settings.quick_tools[..i].contains(t))
            .map(|(_, &t)| t)
            .collect(),
        web_lookups: settings
            .web_lookups
            .iter()
            .enumerate()
            .filter(|&(i, w)| !settings.web_lookups[..i].contains(w))
            .map(|(_, &w)| w)
            .collect(),
        lookup_language: crate::lookup::language_setting(&settings.lookup_language),
        lookup_shortened_notice: settings.lookup_shortened_notice,
        check_for_updates: settings.check_for_updates,
        check_certificates_online: settings.check_certificates_online,
        // As it is typed: the dialog says when it isn't an address, and so does signing.
        time_server: settings.time_server.trim().chars().take(500).collect(),
        smooth_zoom: settings.smooth_zoom,
        smooth_annotation_scroll: settings.smooth_annotation_scroll,
        smooth_page_turn: settings.smooth_page_turn,
        smooth_bookmark_scroll: settings.smooth_bookmark_scroll,
        smooth_search_scroll: settings.smooth_search_scroll,
        search_markers: settings.search_markers,
        search_follows_view: settings.search_follows_view,
        tooltip_delay_ms: settings
            .tooltip_delay_ms
            .min(crate::store::MAX_TOOLTIP_DELAY_MS),
        open_comment_after_markup: settings.open_comment_after_markup,
        remember_annotation_style: settings.remember_annotation_style,
        remember_annotation_sort: settings.remember_annotation_sort,
        // Not remembering it forgets it.
        annotation_sort: if settings.remember_annotation_sort {
            settings.annotation_sort
        } else {
            Default::default()
        },
        selection_handles: settings.selection_handles,
        pdfa_read_only: settings.pdfa_read_only,
        highlight_links: settings.highlight_links,
        link_previews: settings.link_previews,
        highlight_fields: settings.highlight_fields,
        run_form_scripts: settings.run_form_scripts,
        fill_sign_date_format: settings.fill_sign_date_format,
        presentation_transitions: settings.presentation_transitions,
        presentation_timing: settings.presentation_timing,
        presenter_view: settings.presenter_view,
        copy_image_dpi: settings
            .copy_image_dpi
            .clamp(pdf_core::export::DPI_RANGE.0, pdf_core::export::DPI_RANGE.1),
        page_adjustments: settings.page_adjustments.clamped(),
        dark_theme_sepia: settings
            .dark_theme_sepia
            .min(crate::ipc::PageAdjustments::SEPIA_MAX),
        dark_theme_invert: settings.dark_theme_invert,
        color_panel_on_hover: settings.color_panel_on_hover,
        // Only colours of presets the panel has, written one way.
        preset_colors: settings
            .preset_colors
            .iter()
            .filter(|&(&place, _)| place < crate::store::PRESET_COLOR_COUNT)
            .filter_map(|(&place, color)| Some((place, crate::store::preset_color(color)?)))
            .collect(),
        shortcuts: settings
            .shortcuts
            .iter()
            .take(MAX_SHORTCUT_COMMANDS)
            .map(|(command, keys)| {
                let short = |s: &String| s.chars().take(MAX_SHORTCUT_CHARS).collect::<String>();
                let keys = keys.iter().take(MAX_SHORTCUT_KEYS).map(short).collect();
                (short(command), keys)
            })
            .collect(),
    };
    store_settings(&app, &window, &state, stored)
}

/// Puts every setting back to its default, the shortcuts included (section 6.6).
#[tauri::command]
pub fn reset_settings(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<Settings, AppError> {
    store_settings(&app, &window, &state, StoredSettings::default())
}

/// Stores the settings, applies the appearance to every window, and tells the other
/// windows, which put the settings into effect as the asking one does.
fn store_settings(
    app: &AppHandle,
    window: &WebviewWindow,
    state: &State<'_, AppState>,
    stored: StoredSettings,
) -> Result<Settings, AppError> {
    let mut store = state.store.lock().map_err(|_| AppError::bad_state())?;
    store.set_settings(stored.clone());
    drop(store);
    crate::apply_appearance(app, stored.appearance);
    let settings = settings_of(&stored, state.platform);
    for label in crate::audience::app_windows(app) {
        if label != window.label()
            && let Err(e) = app.emit_to(label.as_str(), crate::SETTINGS_CHANGED, &settings)
        {
            crate::applog::warn(format!(
                "could not tell window {label} of the settings: {e}"
            ));
        }
    }
    Ok(settings)
}

// ----- combining files and inserting pages (section 6.4) -----

/// Shows the Open dialog for files to combine (or takes the recent file at `recent`) and
/// opens them as sources (not tabs).
#[tauri::command(async)]
pub fn open_merge_sources(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    recent: Option<u32>,
    on_progress: Channel<MergeProgress>,
) -> Result<Vec<CreateSource>, AppError> {
    let paths = match recent {
        Some(index) => vec![recent_path(&state, index)?],
        None => pick_files_to_convert(&app, "Add files to combine", true)?,
    };
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    // Pictures at their own size and e-books as the Create view lays them out: Create PDF
    // has the options of their pages (section 6.4).
    let settings = crate::create::insertion_settings(Some(create_settings_now(&state)));
    let progress = |reading| {
        let _ = on_progress.send(files_read(MergeStage::Reading, reading));
    };
    let added = state.readings.run(window.label(), |cancel| {
        crate::create::add(
            &state.documents,
            &paths,
            &settings,
            cancel,
            &progress,
            state.platform,
            &state.store,
        )
    });
    Ok(adopt_sources(&app, &window, added))
}

/// Shows the Open dialog for the files to insert pages from, PDFs, pictures and e-books (with
/// `replace`, for the one file to replace pages with), and opens them as sources. Pictures are made into pages of their own size, and e-books laid
/// out as last time, until the dialog's options are known (`prepare_insert_pictures`). How
/// far they are read goes to
/// `on_progress`; stopped with `stop_reading`, it opens none.
#[tauri::command(async)]
pub fn open_insert_sources(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    replace: Option<bool>,
    on_progress: Channel<MergeProgress>,
) -> Result<Vec<CreateSource>, AppError> {
    let paths = match replace {
        Some(true) => pick_files_to_convert(&app, "Replace pages with", false)?,
        _ => pick_files_to_convert(&app, "Insert pages from", true)?,
    };
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let last = (state.store.lock().ok()).and_then(|s| s.insert_picture_settings());
    let settings = crate::create::insertion_settings(last);
    let progress = |reading| {
        let _ = on_progress.send(files_read(MergeStage::Reading, reading));
    };
    let added = state.readings.run(window.label(), |cancel| {
        crate::create::add(
            &state.documents,
            &paths,
            &settings,
            cancel,
            &progress,
            state.platform,
            &state.store,
        )
    });
    Ok(adopt_sources(&app, &window, added))
}

/// Stops reading the files the asking window adds to its Create view, makes again there, or
/// is to insert pages from.
#[tauri::command]
pub fn stop_reading(window: WebviewWindow, state: State<'_, AppState>) {
    state.readings.stop(window.label());
}

/// How far files read or made again are, for the frontend.
pub fn files_read(stage: MergeStage, reading: crate::create::Reading) -> MergeProgress {
    let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
    MergeProgress {
        stage,
        done: n(reading.done),
        total: n(reading.total),
        part: reading.part,
    }
}

/// The options used last for pictures inserted into a document; null the first time.
#[tauri::command]
pub fn insert_picture_settings(state: State<'_, AppState>) -> Option<CreateSettings> {
    state
        .store
        .lock()
        .ok()
        .and_then(|s| s.insert_picture_settings())
}

/// Makes the pages of the pictures and the e-books among an insertion's sources `ids` as
/// `settings` say, and remembers those; for pictures on paper, `page_paper` is a width and
/// height in points used instead of the settings' paper (that of the page they go after),
/// and not remembered. The sources to insert come back in the same order: new ones for the
/// files made again (the caller closes them, and the ones it asked with), the same ones
/// otherwise. Progress goes to `on_progress`; stopped with `cancel_merge`, it fails with the
/// `cancelled` code and leaves nothing behind.
#[tauri::command(async)]
pub fn prepare_insert_pictures(
    window: WebviewWindow,
    state: State<'_, AppState>,
    ids: Vec<u32>,
    mut settings: CreateSettings,
    page_paper: Option<(f32, f32)>,
    on_progress: Channel<MergeProgress>,
) -> Result<Vec<u32>, AppError> {
    if let Ok(mut store) = state.store.lock() {
        store.set_insert_picture_settings(settings);
    }
    if let Some((width, height)) = page_paper {
        settings.paper = CreatePaper::Custom;
        settings.custom_width = width;
        settings.custom_height = height;
    }
    let cancel = start_page_job(&state)?;
    let result = crate::create::for_insertion(
        &state.documents,
        &ids,
        &settings,
        &cancel,
        &|reading| {
            let _ = on_progress.send(files_read(MergeStage::Preparing, reading));
        },
        state.platform,
        &state.store,
    );
    if let Ok(mut current) = state.merge_cancel.lock() {
        *current = None;
    }
    let sources = result?;
    for id in sources.iter().filter(|id| !ids.contains(id)) {
        state.windows.own(*id, window.label());
    }
    Ok(sources)
}

/// Where files dropped on the asking window go: into tabs; to the Combine or the Compare
/// view it shows (opened as sources and reported as `merge-sources-added`); to its Create
/// view (`create-sources-added`); or into the document whose pages it organizes
/// (`insert-sources-added`).
#[tauri::command]
pub fn set_drop_target(window: WebviewWindow, state: State<'_, AppState>, target: DropTarget) {
    state.windows.set_drop_target(window.label(), target);
}

/// Checks the sources before combining: files moved or deleted, and files open in a tab
/// with unsaved changes (combining reads files as saved).
#[tauri::command(async)]
pub fn plan_merge(state: State<'_, AppState>, sources: Vec<u32>) -> Result<MergePlan, AppError> {
    let mut plan = MergePlan {
        unsaved: Vec::new(),
        missing: Vec::new(),
    };
    for id in sources {
        let (path, _) = state.documents.source(id)?;
        if !path.is_file() {
            plan.missing.push(file_name(&path));
            continue;
        }
        for (tab, session) in state.documents.tabs_showing(&path, state.platform) {
            if session.info()?.state.dirty && !plan.unsaved.iter().any(|u| u.tab == tab) {
                plan.unsaved.push(UnsavedSource {
                    tab,
                    name: file_name(&path),
                });
            }
        }
    }
    Ok(plan)
}

/// Shows the Save dialog and combines the pages into the chosen file, reporting progress
/// on `on_progress`, then opens the result in a tab. Returns null if the user cancels the
/// dialog; a cancelled merge fails with the `cancelled` code and writes nothing.
#[tauri::command(async)]
pub fn execute_merge(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: MergeRequest,
    on_progress: Channel<MergeProgress>,
) -> Result<Option<MergeOutcome>, AppError> {
    if request.pages.is_empty() {
        return Err(AppError::new(
            "There are no pages to combine.",
            Some("Add files, or put back pages you removed."),
        ));
    }
    let sources = request
        .sources
        .iter()
        .map(|&id| state.documents.source(id))
        .collect::<Result<Vec<_>, _>>()?;
    // Pictures and e-books are made into PDFs as they are added: the files the user picked
    // are where those came from.
    let converted = request
        .sources
        .iter()
        .map(|&id| state.documents.converted_from(id))
        .collect::<Result<Vec<_>, _>>()?;
    let pictures: Vec<bool> = converted
        .iter()
        .map(|c| c.as_ref().is_some_and(|c| c.kind() == CreateKind::Picture))
        .collect();
    let first_folder = match (converted.first(), sources.first()) {
        (Some(Some(c)), _) => c.file.parent().map(Path::to_path_buf),
        (_, Some((p, _))) => p.parent().map(Path::to_path_buf),
        _ => None,
    };
    let Some(target) = pick_save_target(
        &app,
        Some("Save combined file"),
        Some("Combined.pdf".into()),
        first_folder.as_deref(),
    )?
    else {
        return Ok(None);
    };
    if let Some((path, _)) = sources
        .iter()
        .find(|(p, _)| state.platform.same_file(p, &target))
    {
        return Err(AppError::new(
            format!("{} is one of the files being combined.", file_name(path)),
            Some("Choose a new name: combining never changes the files it reads."),
        ));
    }
    if !state
        .documents
        .tabs_showing(&target, state.platform)
        .is_empty()
    {
        return Err(AppError::new(
            "That file is open in a tab.",
            Some("Close it there first, or choose a different name."),
        ));
    }

    let cancel = start_page_job(&state)?;
    let job = combine::Job {
        sources,
        pictures,
        picks: request
            .pages
            .iter()
            .map(|p| PagePick {
                source: p.source as usize,
                page: p.page as usize,
                rotate: p.rotation,
            })
            .collect(),
        options: MergeOptions {
            bookmarks: request.bookmarks.into(),
            labels: match request.labels {
                LabelMode::Keep => CoreLabelMode::KeepSources,
                LabelMode::Continuous => CoreLabelMode::Continuous,
                LabelMode::None => CoreLabelMode::None,
            },
        },
        target: target.clone(),
        creator: None,
        about_book: false,
    };
    let started = Instant::now();
    let result = combine::run(job, cancel, report_progress(on_progress));
    if let Ok(mut current) = state.merge_cancel.lock() {
        *current = None;
    }
    let report = result?;
    crate::applog::info(format!(
        "combined {} pages into {} in {:.0} ms",
        report.pages,
        target.display(),
        started.elapsed().as_secs_f64() * 1000.0
    ));
    Ok(Some(MergeOutcome {
        opened: windows::adopt(&app, window.label(), state.open(&target)),
        report: report.into(),
        name: file_name(&target),
    }))
}

/// Claims the one slot for a job that copies pages into a new file (combining,
/// extracting) and returns the flag that stops it. The caller empties the slot when the
/// job ends.
fn start_page_job(state: &AppState) -> Result<Arc<AtomicBool>, AppError> {
    let cancel = Arc::new(AtomicBool::new(false));
    let mut current = state
        .merge_cancel
        .lock()
        .map_err(|_| AppError::bad_state())?;
    if current.is_some() {
        return Err(AppError::new(
            "Lectrix is already combining files or extracting pages.",
            Some("Wait for it to finish, or stop it."),
        ));
    }
    *current = Some(cancel.clone());
    Ok(cancel)
}

/// Sends how many pictures are stored, of how many, to the frontend.
fn pictures_progress(on_progress: Channel<MergeProgress>) -> impl Fn(usize, usize) + Send + Sync {
    move |done, total| {
        let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        let _ = on_progress.send(MergeProgress {
            stage: MergeStage::Preparing,
            done: n(done),
            total: n(total),
            part: 0.0,
        });
    }
}

/// Sends a page job's progress to the frontend.
fn report_progress(on_progress: Channel<MergeProgress>) -> impl Fn(Progress) + Send + 'static {
    move |p| {
        let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        let message = match p {
            Progress::Copying { done, total } => MergeProgress {
                stage: MergeStage::Copying,
                done: n(done),
                total: n(total),
                part: 0.0,
            },
            Progress::Writing => MergeProgress {
                stage: MergeStage::Writing,
                done: 0,
                total: 0,
                part: 0.0,
            },
        };
        // The webview may have gone away; the job finishes regardless.
        let _ = on_progress.send(message);
    }
}

/// Copies `pages` (0-based, in this order) of document `id` into a new document, as the
/// document is now (unsaved changes included), reporting progress on `on_progress`; then
/// opens the new document in a tab. It is named "Pages from …" after the document, is not
/// saved under that name or any other yet (its file is a working copy of Lectrix's own),
/// and its Save dialog starts in the document's folder. The document itself is not
/// changed. An extraction stopped with `cancel_merge` fails with the `cancelled` code and
/// leaves nothing behind.
#[tauri::command(async)]
pub fn extract_pages(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: u32,
    pages: Vec<u32>,
    on_progress: Channel<MergeProgress>,
) -> Result<MergeOutcome, AppError> {
    if pages.is_empty() {
        return Err(AppError::new(
            "No pages are selected.",
            Some("Select the pages to extract first."),
        ));
    }
    let session = state.documents.session(id)?;
    let current = state.documents.path(id)?;
    let (_, folder) = state.documents.save_suggestion(id)?;
    let target = state
        .documents
        .new_working_copy(&format!("Pages from {}", file_name(&current)))?;

    let cancel = match start_page_job(&state) {
        Ok(cancel) => cancel,
        Err(e) => {
            state.documents.remove_working_copy(&target);
            return Err(e);
        }
    };
    let started = Instant::now();
    let result = combine::extract(
        &session,
        pages.into_iter().map(|p| p as usize).collect(),
        &target,
        cancel,
        report_progress(on_progress),
    );
    if let Ok(mut current) = state.merge_cancel.lock() {
        *current = None;
    }
    let report = match result {
        Ok(report) => report,
        Err(e) => {
            state.documents.remove_working_copy(&target);
            return Err(match e {
                pdf_core::Error::Cancelled => {
                    AppError::new("Extracting was stopped. No document was made.", None)
                        .with_code(crate::ipc::ErrorCode::Cancelled)
                }
                e => e.into(),
            });
        }
    };
    crate::applog::info(format!(
        "extracted {} pages into a new document in {:.0} ms",
        report.pages,
        started.elapsed().as_secs_f64() * 1000.0
    ));
    let opened = state.documents.open_unsaved(&target, folder);
    Ok(MergeOutcome {
        opened: windows::adopt(&app, window.label(), opened),
        report: report.into(),
        name: file_name(&target),
    })
}

/// Splits document `id` into parts as `by` says (section 6.7), each written as pages are
/// extracted (`extract_pages`), into a folder the user picks, which starts as the
/// document's. A part is named after the document ("report - part 2.pdf") or the
/// bookmark it starts at; a name taken already gets a number. The document is not
/// changed. Null if the folder dialog is cancelled; stopped with `cancel_merge`, it fails
/// with the `cancelled` code and leaves no part behind.
#[tauri::command(async)]
pub fn split_document(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u32,
    by: SplitInput,
    on_progress: Channel<MergeProgress>,
) -> Result<Option<SplitOutcome>, AppError> {
    let session = state.documents.session(id)?;
    let info = session.info()?;
    if !info.flags.can_copy {
        return Err(AppError::new(
            "This document’s security settings don’t allow copying its pages into other files.",
            Some("Unlock it first (File > Unlock…), then split it."),
        ));
    }
    use pdf_core::organize::{SplitBy, part_name, split_parts};
    let count = info.pages.len();
    let (by, megabytes) = match by {
        SplitInput::PageCount { pages } => (Some(SplitBy::PageCount(pages as usize)), None),
        SplitInput::Bookmarks => (Some(SplitBy::TopBookmarks), None),
        SplitInput::AtPages { pages } => (
            Some(SplitBy::AtPages(
                pages.into_iter().map(|p| p as usize).collect(),
            )),
            None,
        ),
        SplitInput::Size { megabytes } => (None, Some(megabytes)),
    };
    let one_part = || {
        AppError::new(
            "That would leave the document in one part.",
            Some("Pick where a new part starts, or fewer pages for each part."),
        )
    };
    // The parts, unless they are found as the files are written (by size).
    let parts = match &by {
        Some(by) => Some(split_parts(count, by, &info.outline.items).map_err(|_| one_part())?),
        None => None,
    };
    let limit = match megabytes {
        Some(megabytes) if !SPLIT_MEGABYTES.contains(&megabytes) => {
            return Err(AppError::new(
                "Files can be from 0.1 to 10,000 MB.",
                Some("Enter a size in that range."),
            ));
        }
        Some(megabytes) => Some((megabytes * 1024.0 * 1024.0) as u64),
        None => None,
    };
    let (name, folder) = state.documents.save_suggestion(id)?;
    let stem = name
        .as_deref()
        .and_then(|n| Path::new(n).file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Document".into());
    let Some(folder) = pick_folder(&app, "Split into folder", folder.as_deref())? else {
        return Ok(None);
    };

    let cancel = start_page_job(&state)?;
    let started = Instant::now();
    let progress = Arc::new(report_progress(on_progress));
    let mut written: Vec<PathBuf> = Vec::new();
    let mut renamed = 0;
    let mut dropped = 0;
    let mut over = 0;
    let mut result = Ok(());
    let mut offset = 0;
    let mut i = 0;
    while offset < count {
        let title = parts.as_ref().and_then(|p| p[i].title.as_deref());
        let (path, taken) = free_pdf_path(&folder, &part_name(&stem, i, title));
        renamed += usize::from(taken);
        let progress = progress.clone();
        // Pages copied, counted over the whole document; the files are written as they go.
        let copied = move |done: usize| {
            progress(Progress::Copying {
                done: (offset + done).min(count),
                total: count,
            })
        };
        let report = match (&parts, limit) {
            (Some(parts), _) => combine::extract(
                &session,
                parts[i].pages.clone(),
                &path,
                cancel.clone(),
                move |p| {
                    if let Progress::Copying { done, .. } = p {
                        copied(done);
                    }
                },
            )
            .map(|report| (report, offset + parts[i].pages.len())),
            (None, Some(limit)) => {
                // As many pages as the last part had, to begin with.
                let guess = offset.checked_div(i).unwrap_or(1);
                let cancel = cancel.clone();
                session
                    .extract_sized(offset, limit, guess, &path, move |s| {
                        if let pdf_core::session::ExtractStep::Copying { done, .. } = s {
                            copied(done);
                        }
                        !cancel.load(Ordering::Relaxed)
                    })
                    .map(|part| {
                        over += usize::from(part.over);
                        (part.report, part.end)
                    })
            }
            (None, None) => Err(pdf_core::Error::InvalidArgument("no way to split".into())),
        };
        match report {
            Ok((report, end)) => {
                dropped += report.dropped_links + report.dropped_bookmarks;
                written.push(path);
                offset = end;
            }
            Err(e) => {
                result = Err(e);
                break;
            }
        }
        i += 1;
    }
    if let Ok(mut current) = state.merge_cancel.lock() {
        *current = None;
    }
    // A whole document that fits in one file of that size is not split.
    let whole = result.is_ok() && written.len() < 2;
    if result.is_err() || whole {
        for path in &written {
            let _ = std::fs::remove_file(path);
        }
    }
    if whole {
        return Err(AppError::new(
            "The whole document fits in one file of that size.",
            Some("Enter a smaller size to split it."),
        ));
    }
    if let Err(e) = result {
        return Err(match e {
            pdf_core::Error::Cancelled => {
                AppError::new("Splitting was stopped. No files were made.", None)
                    .with_code(crate::ipc::ErrorCode::Cancelled)
            }
            e => e.into(),
        });
    }
    crate::applog::info(format!(
        "split {count} pages into {} files in {:.0} ms",
        written.len(),
        started.elapsed().as_secs_f64() * 1000.0
    ));
    let first = written.first().cloned().ok_or_else(AppError::bad_state)?;
    let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
    Ok(Some(SplitOutcome {
        parts: n(written.len()),
        folder: file_name(&folder),
        first: file_name(&first),
        renamed: n(renamed),
        dropped: n(dropped),
        over: n(over),
        token: state.export.remember(first),
    }))
}

/// Page `page` of document `id` as the crop dialog shows it (section 6.7): its whole
/// MediaBox drawn `width` pixels wide, and its margins now.
#[tauri::command(async)]
pub fn crop_view(
    state: State<'_, AppState>,
    id: u32,
    page: u32,
    width: u32,
) -> Result<CropPreview, AppError> {
    let view = state
        .documents
        .session(id)?
        .crop_view(page as usize, width)?;
    let png = pdf_core::render::encode_rgba_png(&view.image)?;
    Ok(CropPreview {
        image: format!(
            "data:image/png;base64,{}",
            crate::fillsign::base64_encode(&png)
        ),
        width: view.width,
        height: view.height,
        margins: view.margins.into(),
    })
}

/// The margins that crop page `page` to what it shows, leaving out the white around it;
/// None for a page that shows nothing.
#[tauri::command(async)]
pub fn white_margins(
    state: State<'_, AppState>,
    id: u32,
    page: u32,
) -> Result<Option<CropMargins>, AppError> {
    let margins = state.documents.session(id)?.white_margins(page as usize)?;
    Ok(margins.map(Into::into))
}

/// The sizes a split by size takes, in megabytes.
const SPLIT_MEGABYTES: std::ops::RangeInclusive<f64> = 0.1..=10_000.0;

/// `folder/name.pdf`, or "name (2).pdf" and on if that is taken; whether it was.
fn free_pdf_path(folder: &Path, name: &str) -> (PathBuf, bool) {
    let path = folder.join(format!("{name}.pdf"));
    if !path.exists() {
        return (path, false);
    }
    let mut n = 2;
    loop {
        let path = folder.join(format!("{name} ({n}).pdf"));
        if !path.exists() {
            return (path, true);
        }
        n += 1;
    }
}

/// Shows the dialog for a folder, starting in `start`. None if the user cancels.
fn pick_folder(
    app: &AppHandle,
    title: &str,
    start: Option<&Path>,
) -> Result<Option<PathBuf>, AppError> {
    if let Some(answer) = scripted_answer() {
        return Ok(answer.and_then(|paths| paths.into_iter().next()));
    }
    let mut dialog = app.dialog().file().set_title(title);
    if let Some(start) = start {
        dialog = dialog.set_directory(start);
    }
    dialog.blocking_pick_folder().map(picked_path).transpose()
}

// ----- creating PDFs (section 6.16) -----

/// The Create view's options used last; null the first time (the view then picks the
/// paper for the system's region).
#[tauri::command]
pub fn create_settings(state: State<'_, AppState>) -> Option<CreateSettings> {
    state.store.lock().ok().and_then(|s| s.create_settings())
}

/// Remembers the Create view's options; pictures added from now on are made with them.
#[tauri::command]
pub fn set_create_settings(state: State<'_, AppState>, settings: CreateSettings) {
    if let Ok(mut store) = state.store.lock() {
        store.set_create_settings(settings);
    }
}

fn create_settings_now(state: &AppState) -> CreateSettings {
    state
        .store
        .lock()
        .ok()
        .and_then(|s| s.create_settings())
        .unwrap_or_default()
}

/// Shows the Open dialog for PDFs, pictures and e-books.
fn pick_files_to_convert(
    app: &AppHandle,
    title: &str,
    multiple: bool,
) -> Result<Vec<PathBuf>, AppError> {
    use crate::create::{EBOOK_EXTENSIONS, PICTURE_EXTENSIONS};
    if let Some(answer) = scripted_answer() {
        return Ok(answer.unwrap_or_default());
    }
    let all = [&["pdf"], PICTURE_EXTENSIONS, EBOOK_EXTENSIONS].concat();
    let dialog = app
        .dialog()
        .file()
        .set_title(title)
        .add_filter("PDFs, pictures and e-books", &all)
        .add_filter("Pictures", PICTURE_EXTENSIONS)
        .add_filter("E-books", EBOOK_EXTENSIONS)
        .add_filter("PDF documents", &["pdf"]);
    let picked = if multiple {
        dialog.blocking_pick_files().unwrap_or_default()
    } else {
        dialog.blocking_pick_file().into_iter().collect()
    };
    picked.into_iter().map(picked_path).collect()
}

/// Adds files to the Create view, each opened as a source (a picture or an e-book made into
/// a PDF first, with the options remembered): those picked in the Open dialog, or the recent
/// file at `recent`. How far they are read goes to `on_progress`; stopped with
/// `stop_reading`, it adds none.
#[tauri::command(async)]
pub fn open_create_sources(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    recent: Option<u32>,
    on_progress: Channel<MergeProgress>,
) -> Result<Vec<CreateSource>, AppError> {
    let paths = match recent {
        Some(index) => vec![recent_path(&state, index)?],
        None => pick_files_to_convert(&app, "Add files", true)?,
    };
    Ok(add_create_sources(
        &app,
        &window,
        &state,
        &paths,
        &on_progress,
    ))
}

/// Adds the pictures and e-books dropped where they couldn't go (`pictures-dropped`) to the
/// Create view, as `open_create_sources` adds files.
#[tauri::command(async)]
pub fn open_create_dropped(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    token: u32,
    on_progress: Channel<MergeProgress>,
) -> Result<Vec<CreateSource>, AppError> {
    let paths = state.create_drops.take(token).ok_or_else(|| {
        AppError::new(
            "Those files are no longer at hand.",
            Some("Drop them on the Create PDF view, or add them with its Add files button."),
        )
    })?;
    Ok(add_create_sources(
        &app,
        &window,
        &state,
        &paths,
        &on_progress,
    ))
}

fn add_create_sources(
    app: &AppHandle,
    window: &WebviewWindow,
    state: &AppState,
    paths: &[PathBuf],
    on_progress: &Channel<MergeProgress>,
) -> Vec<CreateSource> {
    if paths.is_empty() {
        return Vec::new();
    }
    let settings = create_settings_now(state);
    let progress = |reading| {
        let _ = on_progress.send(files_read(MergeStage::Reading, reading));
    };
    let added = state.readings.run(window.label(), |cancel| {
        crate::create::add(
            &state.documents,
            paths,
            &settings,
            cancel,
            &progress,
            state.platform,
            &state.store,
        )
    });
    adopt_sources(app, window, added)
}

fn adopt_sources(
    app: &AppHandle,
    window: &WebviewWindow,
    sources: Vec<CreateSource>,
) -> Vec<CreateSource> {
    sources
        .into_iter()
        .map(|s| CreateSource {
            result: windows::adopt(app, window.label(), s.result),
            ..s
        })
        .collect()
}

/// Makes the pictures and the e-books of sources `ids` into PDFs again with the options
/// remembered. Each comes back as a new source in place of the old one, which is closed; one
/// that can't be made again keeps its old source and says why. How far they are goes to
/// `on_progress`; stopped with `stop_reading`, it fails with the `cancelled` code and all
/// keep their sources.
#[tauri::command(async)]
pub fn convert_create_sources(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    ids: Vec<u32>,
    on_progress: Channel<MergeProgress>,
) -> Result<Vec<CreateSource>, AppError> {
    let settings = create_settings_now(&state);
    let progress = |reading| {
        let _ = on_progress.send(files_read(MergeStage::Reading, reading));
    };
    let made = state.readings.run(window.label(), |cancel| {
        crate::create::convert_again(
            &state.documents,
            &ids,
            &settings,
            cancel,
            &progress,
            state.platform,
            &state.store,
        )
    })?;
    Ok(adopt_sources(&app, &window, made))
}

/// Makes the new documents from the Create view's pages, reporting progress on
/// `on_progress`, and opens them in tabs, not saved yet (ADR 0019): one, or one for each
/// file. Stopped with `cancel_merge`, it fails with the `cancelled` code and leaves
/// nothing behind.
#[tauri::command(async)]
pub fn execute_create(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    request: CreateRequest,
    on_progress: Channel<MergeProgress>,
) -> Result<CreateOutcome, AppError> {
    if request.pages.is_empty() {
        return Err(AppError::new(
            "There are no pages to make a PDF of.",
            Some("Add files, or put back pages you removed."),
        ));
    }
    let mut sources = Vec::with_capacity(request.sources.len());
    for &id in &request.sources {
        let (path, password) = state.documents.source(id)?;
        sources.push(crate::create::JobSource {
            path,
            password,
            from: state.documents.converted_from(id)?,
        });
    }
    let job = crate::create::Job {
        sources,
        picks: request
            .pages
            .iter()
            .map(|p| PagePick {
                source: p.source as usize,
                page: p.page as usize,
                rotate: p.rotation,
            })
            .collect(),
        options: MergeOptions {
            bookmarks: request.bookmarks.into(),
            labels: match request.labels {
                LabelMode::Keep => CoreLabelMode::KeepSources,
                LabelMode::Continuous => CoreLabelMode::Continuous,
                LabelMode::None => CoreLabelMode::None,
            },
        },
        quality: request.quality.into(),
        per_file: request.per_file,
    };

    let cancel = start_page_job(&state)?;
    let started = Instant::now();
    let preparing = pictures_progress(on_progress.clone());
    let result = crate::create::run(
        &state.documents,
        job,
        cancel,
        Arc::new(report_progress(on_progress)),
        &preparing,
    );
    if let Ok(mut current) = state.merge_cancel.lock() {
        *current = None;
    }
    let (made, report) = result.map_err(|e| match e {
        pdf_core::Error::Cancelled => AppError::new("Creating was stopped. No PDF was made.", None)
            .with_code(crate::ipc::ErrorCode::Cancelled),
        e => e.into(),
    })?;
    crate::applog::info(format!(
        "created {} documents of {} pages in {:.0} ms",
        made.len(),
        report.pages,
        started.elapsed().as_secs_f64() * 1000.0
    ));
    let names = made.iter().map(|m| file_name(&m.path)).collect();
    let opened = made
        .into_iter()
        .map(|m| {
            windows::adopt(
                &app,
                window.label(),
                state.documents.open_unsaved(&m.path, m.folder),
            )
        })
        .collect();
    Ok(CreateOutcome {
        opened,
        names,
        report,
    })
}

/// Stops the merge or extraction in progress, if any.
#[tauri::command]
pub fn cancel_merge(state: State<'_, AppState>) {
    if let Ok(current) = state.merge_cancel.lock()
        && let Some(cancel) = current.as_ref()
    {
        cancel.store(true, Ordering::Relaxed);
    }
}

/// Records that a bookmark was expanded or collapsed in the panel. Not an edit: the state
/// is written into the outline at the next save.
#[tauri::command(async)]
pub fn set_bookmark_open(
    state: State<'_, AppState>,
    id: u32,
    bookmark: u32,
    open: bool,
) -> Result<(), AppError> {
    Ok(state
        .documents
        .session(id)?
        .set_bookmark_open(bookmark, open)?)
}

/// Lets a document that was opened for reading only (a file that claims PDF/A, or is
/// certified with no changes allowed, section 5.4) be changed, for as long as it stays open.
#[tauri::command(async)]
pub fn enable_editing(state: State<'_, AppState>, id: u32) -> Result<(), AppError> {
    state.documents.session(id)?.enable_editing()?;
    crate::applog::info(format!("document {id}: editing enabled"));
    Ok(())
}

/// Whether the signatures in document `id` allow a change about to be made, null for
/// Repair annotations (section 6.17): refused with `SignatureLimits` if not. A form's
/// scripts can reach a locked field all the same, which refuses the change itself.
#[tauri::command(async)]
pub fn check_edit(
    state: State<'_, AppState>,
    id: u32,
    operation: Option<OperationInput>,
) -> Result<(), AppError> {
    let operation = match operation {
        Some(operation) => operation.into_operation(&state.documents, &author(&state)?)?,
        None => pdf_core::ops::Operation::RepairAnnotations,
    };
    Ok(state.documents.session(id)?.check_limits(operation)?)
}

/// Whether the signatures in document `id` allow another one at `place`: refused with
/// `SignatureLimits` if not.
#[tauri::command(async)]
pub fn check_signing(
    state: State<'_, AppState>,
    id: u32,
    place: crate::signing::SignPlace,
) -> Result<(), AppError> {
    Ok(state.documents.session(id)?.check_signing(place.into())?)
}

/// Makes changes from now on even if a signature doesn't allow them, as the user chose:
/// it will show as broken. Until the document is signed again, or closed.
#[tauri::command(async)]
pub fn break_signatures(state: State<'_, AppState>, id: u32) -> Result<(), AppError> {
    state.documents.session(id)?.break_signatures()?;
    crate::applog::info(format!(
        "document {id}: edited although a signature forbids it"
    ));
    Ok(())
}

#[tauri::command(async)]
pub fn undo(state: State<'_, AppState>, id: u32) -> Result<DocumentChange, AppError> {
    Ok(state.documents.session(id)?.undo()?.into())
}

#[tauri::command(async)]
pub fn redo(state: State<'_, AppState>, id: u32) -> Result<DocumentChange, AppError> {
    Ok(state.documents.session(id)?.redo()?.into())
}

/// Saves the document to its own file (incrementally where possible). Saved from a
/// window other than the one that shows it (the Combine view's "Save and combine"), that
/// window is told, so its tab is no longer marked unsaved.
#[tauri::command(async)]
pub fn save(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: u32,
) -> Result<SaveResult, AppError> {
    let result = state.documents.save(
        id,
        SaveKind::Incremental,
        None,
        state.platform,
        &state.store,
    )?;
    if let Some(owner) = state.windows.owner(id)
        && owner != window.label()
    {
        let saved = DocumentSaved {
            id,
            result: result.clone(),
        };
        if let Err(e) = app.emit_to(owner.as_str(), crate::DOCUMENT_SAVED, saved) {
            crate::applog::warn(format!("could not tell window {owner} of a save: {e}"));
        }
    }
    Ok(result)
}

/// Shows the Save As dialog and saves there. `optimized` rewrites the file with garbage
/// collection and compression ("Save As (optimized)"). Returns null if the user cancels.
/// This is also how a document not saved under a name yet is saved: the dialog starts
/// with its name, in the folder of the document its pages came from.
#[tauri::command(async)]
pub fn save_as(
    app: AppHandle,
    state: State<'_, AppState>,
    id: u32,
    optimized: bool,
) -> Result<Option<SaveResult>, AppError> {
    let current = state.documents.path(id)?;
    let (name, folder) = state.documents.save_suggestion(id)?;
    let Some(target) = pick_save_target(&app, None, name, folder.as_deref())? else {
        return Ok(None);
    };
    let kind = if optimized {
        SaveKind::Optimized
    } else if state.platform.same_file(&target, &current) {
        SaveKind::Incremental
    } else {
        SaveKind::Full
    };
    state
        .documents
        .save(id, kind, Some(target), state.platform, &state.store)
        .map(Some)
}

/// Reads the file again after another program changed it, discarding unsaved changes.
#[tauri::command(async)]
pub fn reload_document(state: State<'_, AppState>, id: u32) -> Result<DocumentInfo, AppError> {
    state.image_cache.remove_document(id);
    state.documents.reload(id, state.platform, &state.store)
}

/// Remembers where the user is in a document and how its pages are shown, for the next
/// time the file is opened.
#[tauri::command]
pub fn remember_view(state: State<'_, AppState>, id: u32, view: ViewState) -> Result<(), AppError> {
    // A document not saved under a name yet has no file to remember a view for.
    if state.documents.is_unsaved(id) {
        return Ok(());
    }
    let view = view.normalized();
    let path = state.documents.path(id)?;
    let key = state.platform.file_key(&path);
    state
        .store
        .lock()
        .map_err(|_| AppError::bad_state())?
        .set_view(key, view);
    Ok(())
}

/// Called by the frontend on first mount: startup time and how to start up.
#[tauri::command]
pub fn app_ready(app: AppHandle, window: WebviewWindow, state: State<'_, AppState>) -> StartupInfo {
    let elapsed = MAIN_START.get().map(Instant::elapsed).unwrap_or_default();
    let (panes, updated) = state
        .store
        .lock()
        .map(|mut s| (s.panes(), s.note_version(&app.package_info().version)))
        .unwrap_or_default();
    let opens_documents = windows::opens_documents(&state, window.label());
    StartupInfo {
        first_window: window.label() == windows::MAIN,
        opens_documents,
        main_to_ready_ms: elapsed.as_secs_f64() * 1000.0,
        perf_mode: std::env::var_os("LECTRIX_PERF").is_some(),
        perf_scroll_only: std::env::var("LECTRIX_PERF").as_deref() == Ok("scroll"),
        perf_watch: std::env::var("LECTRIX_PERF").as_deref() == Ok("watch"),
        image_format: match std::env::var("LECTRIX_IMAGE_FORMAT").as_deref() {
            Ok("rgba") => ImageFormat::Rgba,
            _ => ImageFormat::Png,
        },
        panes,
        updated,
        debug_menu: debug_menu(
            std::env::var("LECTRIX_DEBUG").ok().as_deref(),
            cfg!(debug_assertions),
        ),
    }
}

/// Whether to show the Debug menu: LECTRIX_DEBUG (`env`) says so, else development builds.
fn debug_menu(env: Option<&str>, debug_build: bool) -> bool {
    match env {
        Some("1") => true,
        Some("0") => false,
        _ => debug_build,
    }
}

/// Remembers which side panes are open and their widths.
#[tauri::command]
pub fn set_pane_layout(state: State<'_, AppState>, panes: PaneLayout) -> Result<(), AppError> {
    let mut store = state.store.lock().map_err(|_| AppError::bad_state())?;
    store.set_panes(panes);
    Ok(())
}

/// Prints a frontend timing to stdout as `[lectrix-metric] name=value`, for scripted
/// performance measurements (section 2 targets).
#[tauri::command]
pub fn log_metric(name: String, ms: f64) {
    let name: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(64)
        .collect();
    println!("[lectrix-metric] {name}={ms:.1}");
}

/// The address a link's web address is opened at, if Lectrix opens it: http or https with
/// something after it, of a sane length, and without spaces or control characters. Nothing
/// else is handed to the system, which would run a program or open a file as readily as
/// a web page.
pub(crate) fn web_address(uri: &str) -> Option<&str> {
    let lower = uri.get(..8).unwrap_or(uri).to_ascii_lowercase();
    let scheme = ["https://", "http://"]
        .into_iter()
        .find(|s| lower.starts_with(s))?;
    let plain = uri.chars().all(|c| !c.is_control() && !c.is_whitespace());
    (uri.len() > scheme.len() && uri.len() <= MAX_WEB_ADDRESS && plain).then_some(uri)
}

/// The longest web address opened (browsers take about this much).
const MAX_WEB_ADDRESS: usize = 2048;

/// Hands a web address to the default browser. With LECTRIX_BROWSER_LOG set (automation,
/// tests/e2e), the address is written to that file instead and nothing opens.
pub(crate) fn open_in_browser(url: &str) -> std::io::Result<()> {
    if let Some(log) = std::env::var_os("LECTRIX_BROWSER_LOG") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)?;
        return writeln!(file, "{url}");
    }
    crate::platform::current().open_web_page(url)
}

/// Opens the web address of a link on a page, or of a bookmark, in the default browser
/// (sections 6.1 and 6.2). The address must be one the document carries at `from`, so the
/// webview can have no other page opened, and a web address (`web_address`).
#[tauri::command(async)]
pub fn open_link(
    state: State<'_, AppState>,
    id: u32,
    from: LinkPlace,
    uri: String,
) -> Result<(), AppError> {
    use pdf_core::outline::Target;
    let session = state.documents.session(id)?;
    let carried = match from {
        LinkPlace::Page { page } => session
            .page_links(page as usize)?
            .0
            .iter()
            .any(|l| matches!(&l.target, Target::Uri(u) if *u == uri)),
        LinkPlace::Bookmark { bookmark } => {
            let mut found = false;
            session.info()?.outline.for_each(|b| {
                found |= b.id == bookmark && matches!(&b.target, Target::Uri(u) if *u == uri);
            });
            found
        }
    };
    let Some(url) = web_address(&uri).filter(|_| carried) else {
        return Err(AppError::new(
            "Lectrix doesn’t open this link.",
            Some("It opens web addresses only (http and https)."),
        ));
    };
    open_in_browser(url).map_err(|e| {
        crate::applog::warn(format!("could not open {url}: {e}"));
        AppError::new(
            "The browser couldn’t be opened.",
            Some("Copy the link and open it in your browser."),
        )
    })?;
    crate::applog::info(format!("document {id}: opened the link {url}"));
    Ok(())
}

/// The longest address a lookup opens: as SumatraPDF, well under the 32,767 characters of
/// the command line the shell hands the browser, and within what browsers take.
const MAX_LOOKUP_ADDRESS: usize = 8192;

/// Looks text up on a website in the default browser (section 6.1, ADR 0037): the
/// selected text, which the right-click menu offers to translate or search for. The
/// address is built in Rust (`lookup.rs`), so only the text and the language, which is
/// checked to be one, come from the webview. `language` is the one translations go into
/// and the Wikipedia searched (the system's).
#[tauri::command(async)]
pub fn look_up(service: WebLookup, text: String, language: String) -> Result<LookedUp, AppError> {
    let Some(lookup) = crate::lookup::lookup_url(service, &text, &language, MAX_LOOKUP_ADDRESS)
    else {
        return Err(AppError::new(
            "There is no text to look up.",
            Some("Select some text, and try again."),
        ));
    };
    open_in_browser(&lookup.url).map_err(|e| {
        crate::applog::warn(format!("could not open a {service:?} lookup: {e}"));
        AppError::new(
            "The browser couldn’t be opened.",
            Some("Copy the text and look it up in your browser."),
        )
    })?;
    // The text is the user's reading: the log names only the website.
    crate::applog::info(format!("looked text up: {service:?}"));
    Ok(LookedUp {
        shortened: lookup.shortened,
    })
}

/// Opens one of Lectrix's own pages in the default browser: the source code's or the
/// author's profile (About), the issues or the discussions (Help).
/// The addresses are fixed in Rust, so the webview can't have any other page opened.
#[tauri::command]
pub fn open_web_page(page: WebPage) -> Result<(), AppError> {
    let url = page.url();
    open_in_browser(url).map_err(|e| {
        crate::applog::warn(format!("could not open {url}: {e}"));
        let shown = url.trim_start_matches("https://");
        AppError::new(
            "The browser couldn’t be opened.",
            Some(&format!("Go to {shown} in your browser.")),
        )
    })
}

/// The window buttons the title bar draws, and where (section 8). Synchronous, so it runs
/// on the main thread, where GTK's settings are read on Linux.
#[tauri::command]
pub fn window_chrome() -> WindowChrome {
    crate::platform::current().window_chrome()
}

/// The window's menus, for the system's menu bar on macOS (section 8, `menu.rs`). Off the
/// main thread, since building menus waits for it.
#[tauri::command(async)]
pub fn set_menu(app: AppHandle, window: WebviewWindow, menus: Vec<MenuEntry>) {
    crate::menu::set(&app, window.label(), menus);
}

/// Records a frontend error in the app log (the user sees a plain message instead).
#[tauri::command]
pub fn log_error(message: String) {
    let message: String = message.chars().take(2000).collect();
    crate::applog::error(format!("frontend: {message}"));
}

#[cfg(test)]
mod tests {
    use super::debug_menu;
    use crate::ipc::WebPage;

    #[test]
    fn the_debug_menu_shows_in_development_builds_or_when_asked() {
        assert!(debug_menu(None, true));
        assert!(!debug_menu(None, false));
        assert!(debug_menu(Some("1"), false));
        assert!(!debug_menu(Some("0"), true));
        assert!(!debug_menu(Some("yes"), false));
    }

    #[test]
    fn only_web_addresses_are_opened() {
        use super::web_address;
        for ok in [
            "https://example.org/a?b=c#d",
            "http://example.org",
            "HTTPS://Example.org/",
        ] {
            assert_eq!(web_address(ok), Some(ok));
        }
        for refused in [
            "",
            "https://",
            "example.org",
            "file:///C:/Windows/System32/calc.exe",
            "C:\\Windows\\System32\\calc.exe",
            "javascript:alert(1)",
            "mailto:someone@example.org",
            "ftp://example.org/file",
            " https://example.org",
            "https://example.org/a b",
            "https://example.org/\u{7}",
            "httpsx://example.org",
        ] {
            assert_eq!(web_address(refused), None, "{refused:?}");
        }
        let long = format!("https://example.org/{}", "a".repeat(3000));
        assert_eq!(web_address(&long), None);
    }

    #[test]
    fn web_pages_match_the_frontend() {
        let config = include_str!("../../src/lib/config.ts");
        for (name, page) in [
            ("SOURCE_URL", WebPage::Source),
            ("AUTHOR_URL", WebPage::Author),
        ] {
            assert!(
                config.contains(&format!("{name} = '{}'", page.url())),
                "{name} differs between ipc.rs and src/lib/config.ts"
            );
        }
    }
}
