//! Saving: incremental, full, or optimized, always through an atomic replace
//! (AGENTS.md sections 5.4 and 7).
//!
//! 1. Write the new file to a temporary file in the target's folder.
//! 2. Flush it to disk.
//! 3. Replace the target with one rename on the same volume (on Windows, retried for a
//!    moment while the file is locked).
//! 4. On failure, delete the temporary file and leave the target untouched.
//!
//! A failure also leaves the document untouched, so the user can save again: incremental
//! saves are written without moving the document on to the update (`ffi::save_incremental`),
//! and MuPDF records nothing when it writes a file whole.

use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use mupdf::pdf::{Encryption, PdfDocument, PdfWriteOptions};

use crate::error::{Error, Result};
use crate::protection::ProtectionSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveKind {
    /// Append changes; the original bytes stay intact. Needs the original file.
    Incremental,
    /// Rewrite the whole file, keeping all objects.
    Full,
    /// Rewrite with garbage collection and stream compression ("Save As (optimized)").
    /// Garbage collection renumbers the document's objects in memory: only for a document
    /// that is not used afterwards (a session optimizes a copy of its own).
    Optimized,
    /// Rewrite the whole file, keeping all objects, without its encryption: the password
    /// and the restrictions go (the start screen's Unlock, ADR 0025).
    Decrypted,
    /// Rewrite as small as MuPDF writes (Compress, ADR 0027): garbage collection, objects
    /// renumbered, uncompressed streams compressed at Flate's highest level, and objects in
    /// object streams if `object_streams`. Duplicates are merged before (MuPDF's merging
    /// compares every object with every other; `compress::dedupe`). Renumbers the
    /// document's objects in memory, as [`SaveKind::Optimized`] does.
    Compressed { object_streams: bool },
    /// Rewrite the whole file without the objects nothing refers to any more, objects
    /// renumbered and uncompressed streams compressed, duplicates left alone (a flattened
    /// copy, whose fields are gone from its pages). Renumbers the document's objects in
    /// memory, as [`SaveKind::Optimized`] does.
    Collected,
}

/// What a save does with the document's encryption.
#[derive(Debug, Clone, Copy)]
pub enum Encrypt<'a> {
    /// Writes the encryption the document has (none, if it has none).
    Keep,
    /// Writes it without encryption: its password and restrictions go.
    Remove,
    /// Writes it with this protection in place of any it had (Protect, ADR 0026). The file
    /// is opened again and checked before it replaces anything.
    Set(&'a ProtectionSettings),
}

/// What actually happened, so the UI can explain a fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveOutcome {
    pub kind: SaveKind,
    /// True when an incremental save was requested but the document could not be saved
    /// incrementally (for example because MuPDF repaired it on open).
    pub fell_back_to_full: bool,
}

/// Saves `doc` to `target` atomically. `original` is the file the document was opened
/// from; incremental saves copy it first and append to the copy.
pub fn save_atomic(
    doc: &PdfDocument,
    kind: SaveKind,
    original: Option<&Path>,
    target: &Path,
) -> Result<SaveOutcome> {
    save_atomic_checked(doc, kind, original, target, &mut || Ok(()))
}

/// Like [`save_atomic`], but calls `before_replace` once the new file is written and
/// flushed, just before it replaces the target. If that returns an error (the user
/// cancelled), the new file is deleted and the target is left as it was.
pub fn save_atomic_checked(
    doc: &PdfDocument,
    kind: SaveKind,
    original: Option<&Path>,
    target: &Path,
    before_replace: &mut dyn FnMut() -> Result<()>,
) -> Result<SaveOutcome> {
    save_atomic_encrypted(doc, kind, original, target, Encrypt::Keep, before_replace)
}

/// Like [`save_atomic_checked`], with `encrypt` saying what becomes of the document's
/// encryption. Anything but [`Encrypt::Keep`] writes the file whole: an incremental update
/// cannot change the encryption. [`SaveKind::Optimized`] stays optimized.
pub fn save_atomic_encrypted(
    doc: &PdfDocument,
    kind: SaveKind,
    original: Option<&Path>,
    target: &Path,
    encrypt: Encrypt<'_>,
    before_replace: &mut dyn FnMut() -> Result<()>,
) -> Result<SaveOutcome> {
    save_atomic_finished(doc, kind, original, target, encrypt, &mut |_| {
        before_replace()
    })
}

/// Like [`save_atomic_encrypted`], but hands `finish` the new file, written and flushed,
/// to complete (a digital signature is filled in, `signature::write`) before it replaces
/// the target. What `finish` writes it flushes itself; if it fails, the new file is deleted
/// and the target is left as it was.
pub fn save_atomic_finished(
    doc: &PdfDocument,
    kind: SaveKind,
    original: Option<&Path>,
    target: &Path,
    encrypt: Encrypt<'_>,
    finish: &mut dyn FnMut(&Path) -> Result<()>,
) -> Result<SaveOutcome> {
    let mut outcome = SaveOutcome {
        kind,
        fell_back_to_full: false,
    };
    if kind == SaveKind::Incremental && !matches!(encrypt, Encrypt::Keep) {
        outcome.kind = SaveKind::Full;
    } else if kind == SaveKind::Incremental
        && (original.is_none() || !doc.can_be_saved_incrementally())
    {
        outcome = SaveOutcome {
            kind: SaveKind::Full,
            fell_back_to_full: true,
        };
    }
    if let Encrypt::Set(settings) = encrypt {
        settings.validate()?;
    }

    let temp = temp_path_for(target)?;
    let result = write_to(doc, outcome.kind, original, &temp, encrypt).and_then(|()| {
        // FlushFileBuffers on Windows needs a handle with write access.
        OpenOptions::new().write(true).open(&temp)?.sync_all()?;
        if let Encrypt::Set(settings) = encrypt {
            crate::protection::verify(&temp, settings)?;
        }
        finish(&temp)?;
        replace(&temp, target)
    });
    if result.is_err() {
        // Best effort: the temp file may not exist if writing failed early.
        let _ = fs::remove_file(&temp);
    }
    result.map(|()| outcome)
}

fn write_to(
    doc: &PdfDocument,
    kind: SaveKind,
    original: Option<&Path>,
    temp: &Path,
    encrypt: Encrypt<'_>,
) -> Result<()> {
    let mut options = PdfWriteOptions::default();
    match kind {
        SaveKind::Incremental => {
            let original = original.ok_or_else(|| {
                Error::InvalidArgument("an incremental save needs the original file".into())
            })?;
            fs::copy(original, temp)?;
            // Written so that the document stays as it was: the file is still to replace
            // the target, and if that fails the next save must not build on this one.
            return crate::ffi::save_incremental(doc, temp);
        }
        SaveKind::Full => {}
        SaveKind::Decrypted => {
            options.set_encryption(Encryption::None);
        }
        SaveKind::Optimized => {
            options
                .set_garbage_level(3)
                .set_compress(true)
                .set_compress_images(true)
                .set_compress_fonts(true);
        }
        SaveKind::Collected => {
            options.set_garbage_level(2).set_compress(true);
        }
        SaveKind::Compressed { object_streams } => {
            options
                .set_garbage_level(2)
                .set_compress(true)
                .set_compress_images(true)
                .set_compress_fonts(true)
                .set_compression_effort(100)
                .set_use_object_streams(object_streams);
        }
    }
    match encrypt {
        Encrypt::Keep => {}
        Encrypt::Remove => {
            options.set_encryption(Encryption::None);
        }
        Encrypt::Set(settings) => settings.apply(&mut options),
    }
    let temp_str = temp.to_str().ok_or_else(|| {
        Error::InvalidArgument(format!("path is not valid Unicode: {}", temp.display()))
    })?;
    doc.save_with_options(temp_str, options)?;
    Ok(())
}

/// Puts a copy of the finished file `source` in place of `target`, atomically: copied
/// beside the target, flushed, then renamed over it (Compress's result, written to a
/// folder of Lectrix's own first, ADR 0027). On failure the target is left as it was.
pub fn replace_with_copy(source: &Path, target: &Path) -> Result<()> {
    let temp = temp_path_for(target)?;
    let result = fs::copy(source, &temp).map_err(Error::from).and_then(|_| {
        OpenOptions::new().write(true).open(&temp)?.sync_all()?;
        replace(&temp, target)
    });
    if result.is_err() {
        // Best effort: the copy may not exist if copying failed early.
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Writes `bytes` in place of `target`, atomically: written beside it, flushed, then
/// renamed over it (form data, section 6.15). On failure the target is left as it was.
pub fn write_bytes_atomic(target: &Path, bytes: &[u8]) -> Result<()> {
    let temp = temp_path_for(target)?;
    let result = fs::write(&temp, bytes).map_err(Error::from).and_then(|()| {
        OpenOptions::new().write(true).open(&temp)?.sync_all()?;
        replace(&temp, target)
    });
    if result.is_err() {
        // Best effort: it may not exist if writing failed early.
        let _ = fs::remove_file(&temp);
    }
    result
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A temporary file next to `target` (same folder, so the final rename stays on one volume).
pub(crate) fn temp_path_for(target: &Path) -> Result<PathBuf> {
    let name = target
        .file_name()
        .ok_or_else(|| Error::InvalidArgument(format!("not a file path: {}", target.display())))?;
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp_name = format!(
        ".{}.{}-{n}.lectrix-tmp",
        name.to_string_lossy(),
        std::process::id()
    );
    Ok(target.with_file_name(temp_name))
}

/// How long a replace on Windows keeps trying while the temporary file or the target is
/// locked. Antivirus scanners and the search indexer open a file that was just written for
/// a moment, without letting it be renamed; a program that keeps the target open (Acrobat)
/// still holds it when this runs out.
const LOCKED_RETRY_FOR: Duration = Duration::from_secs(1);

/// Renames `temp` over `target`, retrying on Windows while either is locked.
fn replace(temp: &Path, target: &Path) -> Result<()> {
    let started = Instant::now();
    let mut pause = Duration::from_millis(10);
    loop {
        let error = match fs::rename(temp, target) {
            Ok(()) => return Ok(()),
            Err(e) => replace_error(e, target),
        };
        let retry = cfg!(windows)
            && matches!(error, Error::TargetLocked(_))
            && started.elapsed() + pause < LOCKED_RETRY_FOR;
        if !retry {
            return Err(error);
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(200));
    }
}

/// Maps a failed replace to a clear error. Sharing violations usually mean another program
/// (often Acrobat) has the file open.
fn replace_error(e: io::Error, target: &Path) -> Error {
    // ERROR_SHARING_VIOLATION (32) and ERROR_LOCK_VIOLATION (33) on Windows; EACCES and
    // EBUSY elsewhere surface as PermissionDenied / ResourceBusy.
    let locked = matches!(e.raw_os_error(), Some(32 | 33))
        || matches!(
            e.kind(),
            io::ErrorKind::PermissionDenied | io::ErrorKind::ResourceBusy
        );
    if locked {
        Error::TargetLocked(target.to_path_buf())
    } else {
        Error::Io(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temp_file_is_hidden_sibling() {
        let t = temp_path_for(Path::new("C:/docs/report.pdf")).unwrap();
        assert_eq!(t.parent(), Some(Path::new("C:/docs")));
        let name = t.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(".report.pdf."));
        assert!(name.ends_with(".lectrix-tmp"));
        assert_ne!(t, temp_path_for(Path::new("C:/docs/report.pdf")).unwrap());
    }

    #[test]
    fn a_refused_replace_leaves_the_target_and_no_temp_file() {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-output/save-checked");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("out.pdf");
        fs::write(&target, b"previous").unwrap();
        let doc = crate::testgen::sample_document(&crate::testgen::SampleSpec::default()).unwrap();
        let result = save_atomic_checked(&doc, SaveKind::Full, None, &target, &mut || {
            Err(Error::Cancelled)
        });
        assert!(matches!(result, Err(Error::Cancelled)));
        assert_eq!(fs::read(&target).unwrap(), b"previous");
        assert_eq!(
            fs::read_dir(&dir).unwrap().count(),
            1,
            "the temporary file is gone"
        );
    }

    #[test]
    fn rejects_paths_without_file_name() {
        assert!(temp_path_for(Path::new("/")).is_err());
    }
}
