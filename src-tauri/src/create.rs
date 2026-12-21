//! Create PDF (section 6.16, ADR 0047): files added to the Create view, and the documents
//! made from them.
//!
//! A PDF is opened as a source, as Combine opens one. A picture is made into a PDF of its
//! own first, a working copy in Lectrix's folder for documents without a file (ADR 0019),
//! and that is opened as a source under the picture's name; when the pictures' options
//! change, it is made again. An e-book is laid out on pages the same way (ADR 0048), which
//! takes seconds, so it tells how far it is and can be stopped. Creating combines the pages as Combine does (`combine.rs`),
//! into working copies that open as documents not saved yet.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pdf_core::create::{self as core, Quality, SourceKind};
use pdf_core::merge::{BookmarkMode, MergeOptions, PagePick};

use crate::combine::{self, Progress};
use crate::documents::{Converted, Documents};
use crate::ipc::{
    AppError, CreateKind, CreatePageSize, CreateSettings, CreateSource, ErrorCode, MergeReport,
    OpenResult,
};
use crate::platform::Platform;
use crate::store::Store;

/// The file extensions of the pictures Create PDF reads, for the Open dialog's filter and
/// to tell pictures dropped elsewhere.
pub const PICTURE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "jpe", "jfif", "png", "tif", "tiff", "bmp", "dib", "gif", "jp2", "j2k", "jpx",
    "jpf", "j2c", "pbm", "pgm", "ppm", "pnm", "pam", "psd", "jb2", "jbig2",
];

/// Picture kinds people have that Lectrix can't read, by extension, so that dropping one
/// is answered rather than ignored.
const UNREADABLE_EXTENSIONS: &[&str] = &["webp", "heic", "heif", "avif", "jxr", "wdp"];

/// The file extensions of the e-books Create PDF reads.
pub const EBOOK_EXTENSIONS: &[&str] = &["epub", "fb2", "fb2.zip", "mobi"];

/// E-books Lectrix can't read, or only some of, by extension.
const OTHER_EBOOK_EXTENSIONS: &[&str] = &["azw", "azw3", "azw4", "kf8", "kfx", "prc", "tpz"];

/// Whether `path` names a picture or an e-book (one Lectrix reads, or one it says it can't).
pub fn is_convertible_name(path: &Path) -> bool {
    if file_name(path).to_ascii_lowercase().ends_with(".fb2.zip") {
        return true;
    }
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|e| {
            [
                PICTURE_EXTENSIONS,
                UNREADABLE_EXTENSIONS,
                EBOOK_EXTENSIONS,
                OTHER_EBOOK_EXTENSIONS,
            ]
            .iter()
            .any(|known| known.contains(&e.as_str()))
        })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Pictures and e-books dropped where they couldn't go, kept by token until the user makes a
/// PDF of them from the notification (`open_create_dropped`) or drops more.
#[derive(Default)]
pub struct Drops {
    next: AtomicUsize,
    kept: Mutex<Vec<(u32, Vec<PathBuf>)>>,
}

impl Drops {
    /// How many sets of files are kept at most (older ones are forgotten).
    const KEPT: usize = 8;

    pub fn keep(&self, paths: Vec<PathBuf>) -> u32 {
        let token = u32::try_from(self.next.fetch_add(1, Ordering::Relaxed) + 1).unwrap_or(0);
        if let Ok(mut kept) = self.kept.lock() {
            kept.push((token, paths));
            if kept.len() > Self::KEPT {
                kept.remove(0);
            }
        }
        token
    }

    pub fn take(&self, token: u32) -> Option<Vec<PathBuf>> {
        let mut kept = self.kept.lock().ok()?;
        let at = kept.iter().position(|(t, _)| *t == token)?;
        Some(kept.remove(at).1)
    }
}

/// What became of one file, before it is opened.
enum Prepared {
    Pdf,
    /// A picture or an e-book made into the PDF at this working copy.
    Converted(PathBuf, Converted),
    /// The kind is what the file is, or seems to be.
    Failed(AppError, CreateKind),
}

/// How far the reading of some files is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    pub done: usize,
    pub total: usize,
    /// How much of the files not done yet is, in files.
    pub part: f32,
}

/// Adds up how far files read at once are. An e-book takes seconds, so it tells of its
/// parts; a picture is there or not.
struct Tally<'a> {
    report: &'a (dyn Fn(Reading) + Sync),
    state: Mutex<TallyState>,
}

struct TallyState {
    /// How much of each file is done, 0 to 1; 1 once it is.
    parts: Vec<f32>,
    told: Instant,
}

/// Progress within a file is told at most this often.
const PART_INTERVAL: Duration = Duration::from_millis(80);

impl<'a> Tally<'a> {
    fn new(total: usize, report: &'a (dyn Fn(Reading) + Sync)) -> Tally<'a> {
        report(Reading {
            done: 0,
            total,
            part: 0.0,
        });
        Tally {
            report,
            state: Mutex::new(TallyState {
                parts: vec![0.0; total],
                told: Instant::now(),
            }),
        }
    }

    /// File `i` is `part` done.
    fn part(&self, i: usize, part: f32) {
        self.set(i, part.clamp(0.0, 0.99), false);
    }

    fn done(&self, i: usize) {
        self.set(i, 1.0, true);
    }

    fn set(&self, i: usize, part: f32, always: bool) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if let Some(slot) = state.parts.get_mut(i) {
            *slot = part;
        }
        if !always && state.told.elapsed() < PART_INTERVAL {
            return;
        }
        state.told = Instant::now();
        let done = state.parts.iter().filter(|p| **p >= 1.0).count();
        // (Told while the state is held, so that the counts arrive in order.)
        (self.report)(Reading {
            done,
            total: state.parts.len(),
            part: state.parts.iter().filter(|p| **p < 1.0).sum(),
        });
    }
}

/// Makes the picture or the e-book at `path` into a PDF at a new working copy. `progress`
/// is told how much is done, 0 to 1; `cancel` stops an e-book on its way.
fn convert(
    documents: &Documents,
    path: &Path,
    settings: &CreateSettings,
    cancel: &AtomicBool,
    progress: &(dyn Fn(f32) + Sync),
) -> Prepared {
    let failed = |message: &str, suggestion, kind| {
        Prepared::Failed(AppError::new(message, Some(suggestion)), kind)
    };
    let kind = match core::source_kind(path) {
        Ok(kind) => kind,
        Err(e) => {
            crate::applog::warn(format!("could not read {}: {e:?}", path.display()));
            return failed(
                "Lectrix couldn’t read this file.",
                "Check that it is still there and that you may open it.",
                CreateKind::Pdf,
            );
        }
    };
    match kind {
        SourceKind::Pdf => Prepared::Pdf,
        SourceKind::UnreadablePicture(kind) => failed(
            &format!("Lectrix can’t read {kind} pictures."),
            "Save it as JPEG or PNG in another app, then add that file.",
            CreateKind::Picture,
        ),
        SourceKind::ProtectedEbook => {
            Prepared::Failed(pdf_core::Error::ProtectedBook.into(), CreateKind::Ebook)
        }
        SourceKind::UnreadableEbook(kind) => failed(
            &format!("Lectrix can’t read {kind} e-books."),
            "Add the book as EPUB, FB2 or MOBI instead.",
            CreateKind::Ebook,
        ),
        SourceKind::Other => failed(
            "This file is neither a PDF nor a picture or an e-book Lectrix can read.",
            "Add PDFs, pictures in JPEG, PNG, TIFF, BMP, GIF or JPEG 2000, or e-books in EPUB, FB2 or MOBI.",
            CreateKind::Pdf,
        ),
        SourceKind::Picture { .. } => {
            let page = settings.page_size();
            let made = write_copy(documents, path, "Picture", |work| {
                core::write_picture_pdf(path, page, work)
            });
            match made {
                Ok(work) => Prepared::Converted(work, Converted::picture(path)),
                Err(e) => Prepared::Failed(
                    e.unwrap_or_else(|| {
                        AppError::new(
                            "Lectrix couldn’t read this picture.",
                            Some(
                                "It may be damaged. Open it in another app, save it again, then add that file.",
                            ),
                        )
                    }),
                    CreateKind::Picture,
                ),
            }
        }
        SourceKind::Ebook => {
            let layout = settings.book_layout();
            let made = write_copy(documents, path, "E-book", |work| {
                core::write_ebook_pdf(path, layout, work, &mut |part| {
                    progress(part);
                    !cancel.load(Ordering::Relaxed)
                })
            });
            match made {
                Ok(work) => Prepared::Converted(work, Converted::book(path, layout)),
                Err(e) => Prepared::Failed(
                    e.unwrap_or_else(|| {
                        pdf_core::Error::DamagedBook("see the line before".into()).into()
                    }),
                    CreateKind::Ebook,
                ),
            }
        }
    }
}

/// A working copy named after the file at `path` (`instead` if it has no name), written by
/// `write`; it is gone again if that fails. The error is `None` for a file that could not be
/// read, for the caller to word.
fn write_copy(
    documents: &Documents,
    path: &Path,
    instead: &str,
    write: impl FnOnce(&Path) -> pdf_core::Result<usize>,
) -> Result<PathBuf, Option<AppError>> {
    let stem = stem_of(path).unwrap_or_else(|| instead.to_owned());
    let work = documents.new_working_copy(&stem).map_err(Some)?;
    match write(&work) {
        Ok(_) => Ok(work),
        Err(e) => {
            documents.remove_working_copy(&work);
            if matches!(e, pdf_core::Error::Cancelled) {
                return Err(Some(insertion_stopped()));
            }
            crate::applog::warn(format!(
                "could not make {} into a PDF: {e:?}",
                path.display()
            ));
            Err(None)
        }
    }
}

/// A file's name without its extension (both of them, for `.fb2.zip`).
fn stem_of(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let inner = Path::new(&stem);
    let twice = inner
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("fb2"))
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    Some(match inner.file_stem() {
        Some(name) if twice => name.to_string_lossy().into_owned(),
        _ => stem,
    })
}

/// Runs `work` for 0 to `count` on a few threads at once; its results, in order (none for
/// one whose thread failed).
fn on_threads<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<Option<T>> {
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<T>>> = (0..count).map(|_| Mutex::new(None)).collect();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, 4)
        .min(count.max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(slot) = slots.get(i) else { break };
                    let done = work(i);
                    if let Ok(mut slot) = slot.lock() {
                        *slot = Some(done);
                    }
                }
            });
        }
    });
    slots
        .into_iter()
        .map(|slot| slot.into_inner().ok().flatten())
        .collect()
}

/// Prepares `paths` on a few threads at once (a picture takes a moment to read and
/// write, an e-book seconds), keeping their order.
fn prepare_all(
    documents: &Documents,
    paths: &[PathBuf],
    settings: &CreateSettings,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Reading) + Sync),
) -> Vec<Prepared> {
    let tally = Tally::new(paths.len(), progress);
    on_threads(paths.len(), |i| {
        if cancel.load(Ordering::Relaxed) {
            return Prepared::Failed(insertion_stopped(), CreateKind::Pdf);
        }
        let prepared = convert(documents, &paths[i], settings, cancel, &|part| {
            tally.part(i, part);
        });
        tally.done(i);
        prepared
    })
    .into_iter()
    .map(|p| p.unwrap_or_else(|| Prepared::Failed(AppError::bad_state(), CreateKind::Pdf)))
    .collect()
}

fn open_prepared(
    documents: &Documents,
    prepared: Prepared,
    path: &Path,
    platform: &dyn Platform,
    store: &Mutex<Store>,
) -> CreateSource {
    match prepared {
        Prepared::Pdf => CreateSource {
            result: documents.open_source(path, None, platform, store),
            kind: CreateKind::Pdf,
            book: None,
        },
        Prepared::Converted(work, from) => CreateSource {
            kind: from.kind(),
            book: from.book.map(Into::into),
            result: documents.open_converted(&work, from, platform, store),
        },
        Prepared::Failed(error, kind) => CreateSource {
            result: OpenResult::Failed {
                name: file_name(path),
                error,
            },
            kind,
            book: None,
        },
    }
}

/// Adds files to the Create view, or to insert their pages: PDFs opened as sources, pictures
/// and e-books made into PDFs as `settings` say and opened as sources, in the order given.
/// `progress` is told of the files read, of how many. Stopped by `cancel`, it opens none and
/// leaves nothing behind.
pub fn add(
    documents: &Documents,
    paths: &[PathBuf],
    settings: &CreateSettings,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Reading) + Sync),
    platform: &dyn Platform,
    store: &Mutex<Store>,
) -> Vec<CreateSource> {
    let mut added = Vec::with_capacity(paths.len());
    let prepared = prepare_all(documents, paths, settings, cancel, progress);
    for (prepared, path) in prepared.into_iter().zip(paths) {
        if !cancel.load(Ordering::Relaxed) {
            added.push(open_prepared(documents, prepared, path, platform, store));
        } else if let Prepared::Converted(work, _) = prepared {
            documents.remove_working_copy(&work);
        }
    }
    if cancel.load(Ordering::Relaxed) {
        for source in added.drain(..) {
            match source.result {
                OpenResult::Opened { document } => {
                    documents.close(document.id);
                }
                OpenResult::NeedsPassword { token, .. } => documents.cancel_unlock(token),
                _ => {}
            }
        }
    }
    added
}

/// The options files to insert are read with, before the dialog's are known: pictures at
/// their own size, as they are, which costs least; e-books as `last` time, so that they
/// need not be laid out twice.
pub fn insertion_settings(last: Option<CreateSettings>) -> CreateSettings {
    CreateSettings {
        page_size: CreatePageSize::Picture,
        quality: crate::ipc::CreateQuality::Original,
        ..last.unwrap_or_default()
    }
}

/// Files being read into the Create view or to insert their pages, by the window that asked, so that its Stop
/// reaches them.
#[derive(Default)]
pub struct Readings(Mutex<Vec<(String, Arc<AtomicBool>)>>);

impl Readings {
    /// Runs `work` with a flag that [`Readings::stop`] sets for the window `label`.
    pub fn run<T>(&self, label: &str, work: impl FnOnce(&AtomicBool) -> T) -> T {
        let cancel = Arc::new(AtomicBool::new(false));
        if let Ok(mut readings) = self.0.lock() {
            readings.push((label.to_owned(), cancel.clone()));
        }
        let done = work(&cancel);
        if let Ok(mut readings) = self.0.lock() {
            readings.retain(|(_, c)| !Arc::ptr_eq(c, &cancel));
        }
        done
    }

    pub fn stop(&self, label: &str) {
        if let Ok(readings) = self.0.lock() {
            for (_, cancel) in readings.iter().filter(|(l, _)| l == label) {
                cancel.store(true, Ordering::Relaxed);
            }
        }
    }
}

/// Makes the pictures and the e-books of sources `ids` into PDFs again with `settings`,
/// each opened as a new source in place of the old one, which is closed. One that can't be
/// made again keeps its old source, and its result says why. Stopped by `cancel`, all keep
/// theirs, and the error has the `Cancelled` code.
pub fn convert_again(
    documents: &Documents,
    ids: &[u32],
    settings: &CreateSettings,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Reading) + Sync),
    platform: &dyn Platform,
    store: &Mutex<Store>,
) -> Result<Vec<CreateSource>, AppError> {
    let from: Vec<Option<Converted>> = ids
        .iter()
        .map(|&id| documents.converted_from(id).ok().flatten())
        .collect();
    let paths: Vec<PathBuf> = from
        .iter()
        .map(|f| f.as_ref().map(|f| f.file.clone()).unwrap_or_default())
        .collect();
    let prepared = prepare_all(documents, &paths, settings, cancel, progress);
    if cancel.load(Ordering::Relaxed) {
        for p in prepared {
            if let Prepared::Converted(work, _) = p {
                documents.remove_working_copy(&work);
            }
        }
        return Err(
            AppError::new("That was stopped. The pages are as before.", None)
                .with_code(ErrorCode::Cancelled),
        );
    }
    Ok(prepared
        .into_iter()
        .zip(from.iter().zip(ids))
        .map(|(prepared, (from, id))| {
            let path = from.as_ref().map_or(Path::new(""), |f| f.file.as_path());
            let name = file_name(path);
            let failed = |error| CreateSource {
                result: OpenResult::Failed {
                    name: name.clone(),
                    error,
                },
                kind: from.as_ref().map_or(CreateKind::Pdf, Converted::kind),
                book: None,
            };
            match prepared {
                Prepared::Converted(..) if from.is_some() => {
                    let source = open_prepared(documents, prepared, path, platform, store);
                    if matches!(source.result, OpenResult::Opened { .. }) {
                        documents.close(*id);
                    }
                    source
                }
                Prepared::Failed(error, _) if from.is_some() && !path.is_file() => {
                    crate::applog::info(format!("{}: {}", path.display(), error.message));
                    failed(AppError::new(
                        format!("{name} was moved or deleted."),
                        Some("Its pages stay as they were. Add it again from its new place to change them."),
                    ))
                }
                Prepared::Failed(error, _) => failed(error),
                _ => failed(AppError::new(
                    "That file is neither a picture nor an e-book.",
                    None,
                )),
            }
        })
        .collect())
}

/// A source of an insertion whose pages are to be made again.
struct Again {
    /// Its place among the insertion's sources.
    at: usize,
    from: Converted,
    /// Made into pages again; if not, only its images change.
    pages: bool,
    /// Its images are stored at the quality asked for.
    reduce: bool,
}

/// Sources of an insertion with the pages of its pictures and e-books made as `settings`
/// say, to insert instead of `ids`: a source for each, in their order. A PDF keeps its own;
/// so does a picture that is to be at its own size and quality, and an e-book laid out so
/// already. The others are new sources, for the caller to close. `progress` is told of
/// the files done, of how many. A file that fails, or `cancel`, leaves nothing behind.
pub fn for_insertion(
    documents: &Documents,
    ids: &[u32],
    settings: &CreateSettings,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Reading) + Sync),
    platform: &dyn Platform,
    store: &Mutex<Store>,
) -> Result<Vec<u32>, AppError> {
    let quality = Quality::from(settings.quality);
    let layout = settings.book_layout();
    let mut again: Vec<Again> = Vec::new();
    for (at, &id) in ids.iter().enumerate() {
        let Some(from) = documents.converted_from(id)? else {
            continue;
        };
        let pages = match from.book {
            Some(laid_out) => laid_out != layout,
            None => settings.page_size != CreatePageSize::Picture,
        };
        let reduce = from.kind() == CreateKind::Picture && quality != Quality::Original;
        if pages || reduce {
            again.push(Again {
                at,
                from,
                pages,
                reduce,
            });
        }
    }
    if again.is_empty() {
        return Ok(ids.to_vec());
    }
    let tally = Tally::new(again.len(), progress);

    // Each one's PDF: the one it was opened as, or a working copy made now.
    let mut made: Vec<Result<(PathBuf, bool), AppError>> = on_threads(again.len(), |n| {
        if cancel.load(Ordering::Relaxed) {
            return Err(insertion_stopped());
        }
        let one = &again[n];
        let result = if one.pages {
            let part = |part| tally.part(n, part);
            match convert(documents, &one.from.file, settings, cancel, &part) {
                Prepared::Converted(work, from) if from.kind() == one.from.kind() => {
                    Ok((work, true))
                }
                prepared => {
                    if let Prepared::Converted(work, _) = &prepared {
                        documents.remove_working_copy(work);
                    }
                    Err(insertion_failed(&one.from.file, prepared))
                }
            }
        } else {
            documents.source(ids[one.at]).map(|(path, _)| (path, false))
        };
        if !one.reduce {
            tally.done(n);
        }
        result
    })
    .into_iter()
    .map(|r| r.unwrap_or_else(|| Err(AppError::bad_state())))
    .collect();
    let discard = |made: &[Result<(PathBuf, bool), AppError>]| {
        for (work, _) in made.iter().flatten().filter(|(_, own)| *own) {
            documents.remove_working_copy(work);
        }
    };

    // Pictures' images at the quality asked for, one picture at a time: several large ones
    // decoded at once would take a lot of memory.
    if made.iter().all(Result::is_ok) {
        for (n, one) in again.iter().enumerate().filter(|(_, one)| one.reduce) {
            let reduced = reduce(documents, &made[n], &one.from.file, quality, cancel);
            if let (Ok((work, true)), true) = (&made[n], reduced.is_ok()) {
                documents.remove_working_copy(work);
            }
            match reduced {
                Ok(work) => made[n] = Ok((work, true)),
                Err(e) => {
                    discard(&made);
                    return Err(e);
                }
            }
            tally.done(n);
        }
    }
    if cancel.load(Ordering::Relaxed) {
        discard(&made);
        return Err(insertion_stopped());
    }
    if let Some(Err(e)) = made.iter().find(|m| m.is_err()) {
        discard(&made);
        return Err(e.clone());
    }

    let mut sources = ids.to_vec();
    let mut opened: Vec<u32> = Vec::new();
    let mut works = made.into_iter().flatten().map(|(work, _)| work);
    for one in again {
        let Some(work) = works.next() else { break };
        let from = Converted {
            book: one.from.book.map(|_| layout),
            ..one.from
        };
        match documents.open_converted(&work, from, platform, store) {
            OpenResult::Opened { document } => {
                sources[one.at] = document.id;
                opened.push(document.id);
            }
            result => {
                for id in opened {
                    documents.close(id);
                }
                for work in works {
                    documents.remove_working_copy(&work);
                }
                return Err(match result {
                    OpenResult::Failed { error, .. } => error,
                    _ => AppError::bad_state(),
                });
            }
        }
    }
    Ok(sources)
}

/// The picture's PDF at a lower quality, in a working copy of its own.
fn reduce(
    documents: &Documents,
    made: &Result<(PathBuf, bool), AppError>,
    picture: &Path,
    quality: Quality,
    cancel: &AtomicBool,
) -> Result<PathBuf, AppError> {
    let (from, _) = made.as_ref().map_err(Clone::clone)?;
    let stem = picture.file_stem().unwrap_or_default().to_string_lossy();
    let target = documents.new_working_copy(&stem)?;
    let applied = core::apply_quality(from, quality, &target, &mut || {
        !cancel.load(Ordering::Relaxed)
    });
    applied.map(|_| target.clone()).map_err(|e| {
        documents.remove_working_copy(&target);
        match e {
            pdf_core::Error::Cancelled => insertion_stopped(),
            e => e.into(),
        }
    })
}

fn insertion_stopped() -> AppError {
    AppError::new("Inserting was stopped. No pages were inserted.", None)
        .with_code(ErrorCode::Cancelled)
}

/// Why the pages of the picture or the e-book could not be made, by its name.
fn insertion_failed(file: &Path, prepared: Prepared) -> AppError {
    let name = file_name(file);
    if !file.is_file() {
        return AppError::new(
            format!("{name} was moved or deleted."),
            Some("Cancel, then insert it again from its new place."),
        );
    }
    match prepared {
        Prepared::Failed(e, _) if matches!(e.code, ErrorCode::Cancelled) => e,
        Prepared::Failed(e, _) => {
            AppError::new(format!("{name}: {}", e.message), e.suggestion.as_deref())
        }
        _ => AppError::new(
            format!("{name} has changed."),
            Some("Cancel, then insert it again."),
        ),
    }
}

/// A file the new documents are made from.
pub struct JobSource {
    pub path: PathBuf,
    pub password: Option<String>,
    /// The picture or the e-book it was made from, if it was.
    pub from: Option<Converted>,
}

/// The name of a document made of several files (one of one file has its name).
const NEW_NAME: &str = "New PDF";

impl JobSource {
    /// The name the user knows it by, without the extension.
    fn stem(&self) -> String {
        stem_of(self.file()).unwrap_or_else(|| NEW_NAME.into())
    }

    /// The file the user knows it by.
    fn file(&self) -> &Path {
        self.from.as_ref().map_or(&self.path, |f| &f.file)
    }

    fn is(&self, kind: CreateKind) -> bool {
        self.from.as_ref().is_some_and(|f| f.kind() == kind)
    }

    /// The folder its file is in, where the new document's Save dialog starts.
    fn folder(&self) -> Option<PathBuf> {
        self.file().parent().map(Path::to_path_buf)
    }
}

pub struct Job {
    pub sources: Vec<JobSource>,
    pub picks: Vec<PagePick>,
    pub options: MergeOptions,
    pub quality: Quality,
    pub per_file: bool,
}

/// A document made: its working copy, and the folder its Save dialog starts in.
pub struct Made {
    pub path: PathBuf,
    pub folder: Option<PathBuf>,
}

/// Makes the documents: the pictures' images stored at the quality asked for, then the
/// pages combined into one working copy, or one for each file. Progress goes to
/// `progress`; `cancel` stops it, leaving nothing behind.
pub fn run(
    documents: &Documents,
    job: Job,
    cancel: Arc<AtomicBool>,
    progress: Arc<dyn Fn(Progress) + Send + Sync>,
    preparing: &dyn Fn(usize, usize),
) -> Result<(Vec<Made>, MergeReport), pdf_core::Error> {
    let mut temporary = Vec::new();
    let mut made: Vec<Made> = Vec::new();
    let result = run_steps(
        documents,
        job,
        &cancel,
        progress,
        preparing,
        &mut temporary,
        &mut made,
    );
    for path in temporary {
        documents.remove_working_copy(&path);
    }
    if result.is_err() {
        for m in &made {
            documents.remove_working_copy(&m.path);
        }
    }
    result.map(|report| (made, report))
}

fn run_steps(
    documents: &Documents,
    mut job: Job,
    cancel: &Arc<AtomicBool>,
    progress: Arc<dyn Fn(Progress) + Send + Sync>,
    preparing: &dyn Fn(usize, usize),
    temporary: &mut Vec<PathBuf>,
    made: &mut Vec<Made>,
) -> Result<MergeReport, pdf_core::Error> {
    let working_copy = |name: &str| {
        documents
            .new_working_copy(name)
            .map_err(|e| pdf_core::Error::Io(std::io::Error::other(e.message)))
    };

    // The pictures' images at the quality asked for (only the sources with pages in the
    // result).
    let used: Vec<usize> = (0..job.sources.len())
        .filter(|&s| job.picks.iter().any(|p| p.source == s))
        .collect();
    if job.quality != Quality::Original {
        let pictures: Vec<usize> = used
            .iter()
            .copied()
            .filter(|&s| job.sources[s].is(CreateKind::Picture))
            .collect();
        for (done, &s) in pictures.iter().enumerate() {
            preparing(done, pictures.len());
            let target = working_copy(&job.sources[s].stem())?;
            temporary.push(target.clone());
            let applied =
                core::apply_quality(&job.sources[s].path, job.quality, &target, &mut || {
                    !cancel.load(Ordering::Relaxed)
                })?;
            if applied {
                job.sources[s].path = target;
            }
        }
        preparing(pictures.len(), pictures.len());
    }

    // One document, or one for each file in the order its first page comes.
    let groups: Vec<Vec<usize>> = if job.per_file {
        let mut order: Vec<usize> = Vec::new();
        for p in &job.picks {
            if !order.contains(&p.source) {
                order.push(p.source);
            }
        }
        order.into_iter().map(|s| vec![s]).collect()
    } else {
        vec![used.clone()]
    };

    let total = job.picks.len();
    let mut offset = 0;
    let mut report = pdf_core::merge::MergeReport::default();
    for group in groups {
        let index = |s: usize| group.iter().position(|&g| g == s);
        let picks: Vec<PagePick> = job
            .picks
            .iter()
            .filter_map(|p| {
                index(p.source).map(|source| PagePick {
                    source,
                    page: p.page,
                    rotate: p.rotate,
                })
            })
            .collect();
        let first = &job.sources[group[0]];
        let name = if group.len() == 1 {
            first.stem()
        } else {
            NEW_NAME.to_owned()
        };
        let target = working_copy(&name)?;
        made.push(Made {
            path: target.clone(),
            folder: first.folder(),
        });
        let count = picks.len();
        // A document of one e-book is that book: its title and author, and its contents as
        // the bookmarks, not under one that names the file.
        let book = group.len() == 1 && first.is(CreateKind::Ebook);
        let mut options = job.options;
        if book && options.bookmarks == BookmarkMode::NestUnderSource {
            options.bookmarks = BookmarkMode::Flat;
        }
        let sink = progress.clone();
        let base = offset;
        let one = combine::run(
            combine::Job {
                sources: group
                    .iter()
                    .map(|&s| (job.sources[s].path.clone(), job.sources[s].password.clone()))
                    .collect(),
                pictures: group
                    .iter()
                    .map(|&s| job.sources[s].is(CreateKind::Picture))
                    .collect(),
                picks,
                options,
                target,
                creator: Some(crate::APP_NAME),
                about_book: book,
            },
            cancel.clone(),
            move |p| {
                sink(match p {
                    Progress::Copying { done, .. } => Progress::Copying {
                        done: base + done,
                        total,
                    },
                    Progress::Writing => Progress::Writing,
                })
            },
        )?;
        offset += count;
        report.pages += one.pages;
        report.renamed_destinations += one.renamed_destinations;
        report.renamed_fields += one.renamed_fields;
        report.renamed_attachments += one.renamed_attachments;
        report.dropped_links += one.dropped_links;
        report.dropped_bookmarks += one.dropped_bookmarks;
    }
    Ok(report.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::BookPage;
    use crate::ipc::{CreatePaper, CreateQuality};
    use crate::recovery::Recovery;
    use pdf_core::testgen::books;

    /// How many working copies there are.
    fn working_copies(dir: &Path) -> usize {
        std::fs::read_dir(dir.join("unsaved")).map_or(0, Iterator::count)
    }

    /// Copies of the test pictures (and sample books, for names of e-books) in a folder of
    /// the test's own, opened to insert them.
    fn opened(test: &str, names: &[&str]) -> (PathBuf, Documents, Mutex<Store>, Vec<u32>) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let dir = root.join("target/test-output/insert-pictures").join(test);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pictures = root.join("crates/pdf-core/tests/fixtures/pictures");
        let paths: Vec<PathBuf> = names
            .iter()
            .map(|name| {
                let path = dir.join(name);
                if name.ends_with(".epub") {
                    std::fs::write(&path, books::epub().unwrap()).unwrap();
                } else {
                    std::fs::copy(pictures.join(name), &path).unwrap();
                }
                path
            })
            .collect();
        // (Working copies go into a folder of the test's own.)
        let documents = Documents::new(Recovery::new(Some(dir.join("recovery"))));
        let store = Mutex::new(Store::load(None));
        let platform = crate::platform::current();
        let settings = CreateSettings::default();
        let go = AtomicBool::new(false);
        let quiet = |_: Reading| {};
        let ids = add(&documents, &paths, &settings, &go, &quiet, platform, &store)
            .into_iter()
            .map(|s| match s.result {
                OpenResult::Opened { document } => document.id,
                other => panic!("expected Opened, got {other:?}"),
            })
            .collect();
        (dir, documents, store, ids)
    }

    fn page_size(documents: &Documents, id: u32) -> (f32, f32) {
        let page = documents.session(id).unwrap().info().unwrap().pages[0];
        (page.width, page.height)
    }

    fn on_letter() -> CreateSettings {
        CreateSettings {
            page_size: CreatePageSize::Paper,
            paper: CreatePaper::Letter,
            ..CreateSettings::default()
        }
    }

    #[test]
    fn pictures_to_insert_are_made_again_only_for_other_options() {
        let (dir, documents, store, ids) = opened("options", &["quad.png", "pages.tif"]);
        let platform = crate::platform::current();
        let told = Mutex::new(Vec::new());
        let progress = |r: Reading| told.lock().unwrap().push((r.done, r.total));
        let go = AtomicBool::new(false);
        let prepare = |settings: &CreateSettings| {
            for_insertion(&documents, &ids, settings, &go, &progress, platform, &store).unwrap()
        };
        // At their own size, as they are: as they were opened.
        assert_eq!(prepare(&CreateSettings::default()), ids);
        assert!(told.lock().unwrap().is_empty());

        let letter = prepare(&on_letter());
        assert_eq!(letter.len(), 2);
        assert!(letter.iter().all(|id| !ids.contains(id)));
        assert_eq!(page_size(&documents, letter[0]), (792.0, 612.0));
        assert_eq!(page_size(&documents, letter[1]), (612.0, 792.0));
        assert!(documents.converted_from(letter[0]).unwrap().is_some());
        assert!(told.lock().unwrap().contains(&(2, 2)));
        // The ones opened first are still there, for another try.
        assert_eq!(page_size(&documents, ids[0]), (96.0, 64.0));

        let compact = prepare(&CreateSettings {
            quality: CreateQuality::Compact,
            ..CreateSettings::default()
        });
        assert!(compact.iter().all(|id| !ids.contains(id)));
        assert_eq!(page_size(&documents, compact[0]), (96.0, 64.0));
        assert_eq!(working_copies(&dir), 6);
        for id in ids.iter().chain(&letter).chain(&compact) {
            documents.close(*id);
        }
    }

    #[test]
    fn files_to_insert_are_counted_as_they_are_read_and_stop_when_asked() {
        let (dir, documents, store, ids) = opened("reading", &["quad.png", "pages.tif"]);
        for id in ids {
            documents.close(id);
        }
        let paths = [dir.join("quad.png"), dir.join("pages.tif")];
        let platform = crate::platform::current();
        let readings = Readings::default();
        let settings = insertion_settings(Some(on_letter()));
        let told = Mutex::new(Vec::new());
        let added = readings.run("main", |cancel| {
            let progress = |r: Reading| told.lock().unwrap().push((r.done, r.total));
            add(
                &documents, &paths, &settings, cancel, &progress, platform, &store,
            )
        });
        assert_eq!(added.len(), 2);
        let mut told = told.into_inner().unwrap();
        told.sort_unstable();
        assert_eq!(told, [(0, 2), (1, 2), (2, 2)]);
        for source in added {
            let OpenResult::Opened { document } = source.result else {
                panic!("expected Opened");
            };
            documents.close(document.id);
        }

        // Stopped once a file is read: none is opened, and no working copy stays. Another
        // window's Stop does nothing.
        let read = |window: &str| {
            readings.run("main", |cancel| {
                let progress = |r: Reading| {
                    if r.done > 0 {
                        readings.stop(window);
                    }
                };
                add(
                    &documents, &paths, &settings, cancel, &progress, platform, &store,
                )
            })
        };
        assert!(read("main").is_empty());
        assert_eq!(working_copies(&dir), 0);
        assert_eq!(read("window-2").len(), 2);
    }

    /// Names Rust says it takes, or answers when they are dropped.
    #[test]
    fn pictures_and_ebooks_are_told_by_their_names() {
        for name in [
            "a.JPG",
            "a.webp",
            "a.epub",
            "a.FB2",
            "a.fb2.zip",
            "a.mobi",
            "a.azw3",
        ] {
            assert!(is_convertible_name(Path::new(name)), "{name}");
        }
        for name in ["a.zip", "a.docx", "a.pdf", "fb2.zip", "epub"] {
            assert!(!is_convertible_name(Path::new(name)), "{name}");
        }
        assert_eq!(stem_of(Path::new("d/War.fb2.zip")).as_deref(), Some("War"));
        assert_eq!(
            stem_of(Path::new("d/Vol. 1.epub")).as_deref(),
            Some("Vol. 1")
        );
        assert_eq!(stem_of(Path::new("d/a.fb2")).as_deref(), Some("a"));
    }

    fn on_reader(settings: CreateSettings) -> CreateSettings {
        CreateSettings {
            book_page: BookPage::Ereader,
            book_margin: 18.0,
            ..settings
        }
    }

    #[test]
    fn ebooks_to_insert_are_laid_out_again_only_for_another_layout() {
        let (dir, documents, store, ids) = opened("books", &["quad.png", "book.epub"]);
        let platform = crate::platform::current();
        let go = AtomicBool::new(false);
        let prepare = |settings: &CreateSettings| {
            for_insertion(&documents, &ids, settings, &go, &|_| {}, platform, &store).unwrap()
        };
        assert_eq!(
            documents.converted_from(ids[1]).unwrap().unwrap().kind(),
            CreateKind::Ebook
        );
        let (width, height) = page_size(&documents, ids[1]);
        assert!((width - 419.53).abs() < 0.1 && (height - 595.28).abs() < 0.1);

        // The same layout: as they were opened. The pictures' options are not the book's.
        assert_eq!(prepare(&CreateSettings::default()), ids);
        let letter = prepare(&on_letter());
        assert_ne!(letter[0], ids[0]);
        assert_eq!(letter[1], ids[1]);
        // Another layout: the picture as it was opened, the book again.
        let reader = prepare(&on_reader(CreateSettings::default()));
        assert_eq!(reader[0], ids[0]);
        assert_ne!(reader[1], ids[1]);
        assert!((page_size(&documents, reader[1]).0 - 255.12).abs() < 0.1);
        // At another quality, only the picture's images change.
        let compact = prepare(&CreateSettings {
            quality: CreateQuality::Compact,
            ..CreateSettings::default()
        });
        assert_ne!(compact[0], ids[0]);
        assert_eq!(compact[1], ids[1]);

        for id in ids.iter().chain(&letter).chain(&reader).chain(&compact) {
            documents.close(*id);
        }
        assert_eq!(working_copies(&dir), 0);
    }

    #[test]
    fn an_ebook_tells_how_far_it_is_and_stops_with_its_pages_as_they_were() {
        let (dir, documents, store, ids) = opened("again", &["book.epub"]);
        let platform = crate::platform::current();
        let settings = on_reader(CreateSettings::default());
        let parts = Mutex::new(Vec::new());
        let go = AtomicBool::new(false);
        let again = |cancel: &AtomicBool, progress: &(dyn Fn(Reading) + Sync)| {
            convert_again(
                &documents, &ids, &settings, cancel, progress, platform, &store,
            )
        };
        let stopped = again(&AtomicBool::new(true), &|_| {}).unwrap_err();
        assert_eq!(stopped.code, ErrorCode::Cancelled);
        assert_eq!(working_copies(&dir), 1);
        assert!(page_size(&documents, ids[0]).0 > 400.0);

        let made = again(&go, &|r| parts.lock().unwrap().push(r)).unwrap();
        let OpenResult::Opened { document } = &made[0].result else {
            panic!("expected Opened");
        };
        assert_eq!(made[0].kind, CreateKind::Ebook);
        assert_eq!(made[0].book.map(|b| b.margin), Some(18.0));
        assert!((page_size(&documents, document.id).0 - 255.12).abs() < 0.1);
        // The old source is closed, with its copy.
        assert!(documents.source(ids[0]).is_err());
        assert_eq!(working_copies(&dir), 1);
        let parts = parts.into_inner().unwrap();
        assert_eq!((parts[0].done, parts[0].total), (0, 1));
        assert_eq!(parts.last().map(|r| (r.done, r.part)), Some((1, 0.0)));
        documents.close(document.id);
    }

    /// Creates a document of all the pages of `ids`' files, and opens it.
    fn created(documents: &Documents, ids: &[u32], per_file: bool) -> Vec<mupdf_info::Info> {
        let sources: Vec<JobSource> = ids
            .iter()
            .map(|&id| {
                let (path, password) = documents.source(id).unwrap();
                JobSource {
                    path,
                    password,
                    from: documents.converted_from(id).unwrap(),
                }
            })
            .collect();
        let picks = ids
            .iter()
            .enumerate()
            .flat_map(|(source, &id)| {
                let pages = documents.session(id).unwrap().info().unwrap().pages.len();
                (0..pages).map(move |page| PagePick {
                    source,
                    page,
                    rotate: 0,
                })
            })
            .collect();
        let job = Job {
            sources,
            picks,
            options: MergeOptions::default(),
            quality: Quality::Original,
            per_file,
        };
        let go = Arc::new(AtomicBool::new(false));
        let (made, _) = run(documents, job, go, Arc::new(|_| {}), &|_, _| {}).unwrap();
        made.iter().map(|m| mupdf_info::read(&m.path)).collect()
    }

    #[test]
    fn a_document_of_one_ebook_is_that_book() {
        let (_, documents, _, ids) = opened("one-book", &["quad.png", "book.epub"]);
        // By itself: its title, and its contents as the bookmarks.
        let made = created(&documents, &ids, true);
        assert_eq!(made[1].title.as_deref(), Some(books::TITLE));
        assert_eq!(made[1].bookmarks[0], "One: The Stairs");
        // With another file: a new document, with a bookmark for the book, by its title.
        let made = created(&documents, &ids, false);
        assert_eq!(made[0].title, None);
        assert_eq!(made[0].bookmarks, [books::TITLE]);
        for id in ids {
            documents.close(id);
        }
    }

    /// What a new document says about itself.
    mod mupdf_info {
        use std::path::Path;

        pub struct Info {
            pub title: Option<String>,
            /// The titles of the bookmarks at the top level.
            pub bookmarks: Vec<String>,
        }

        pub fn read(path: &Path) -> Info {
            let opened = pdf_core::merge::MergeSource::open(path, None).unwrap();
            let outline = pdf_core::outline::read_bookmarks(&opened.doc).unwrap();
            let title = pdf_core::properties::read(&opened.doc)
                .unwrap()
                .description
                .title;
            Info {
                title: Some(title).filter(|t| !t.is_empty()),
                bookmarks: outline.items.into_iter().map(|b| b.title).collect(),
            }
        }
    }

    #[test]
    fn an_insertion_stopped_or_missing_a_picture_makes_no_sources() {
        let (dir, documents, store, ids) = opened("stopped", &["quad.png", "quad.jpg"]);
        let platform = crate::platform::current();
        let prepare = |stop: bool| {
            for_insertion(
                &documents,
                &ids,
                &on_letter(),
                &AtomicBool::new(stop),
                &|_| {},
                platform,
                &store,
            )
        };
        let stopped = prepare(true).unwrap_err();
        assert_eq!(stopped.code, ErrorCode::Cancelled);
        assert_eq!(working_copies(&dir), 2);

        std::fs::remove_file(dir.join("quad.jpg")).unwrap();
        let missing = prepare(false).unwrap_err();
        assert_eq!(missing.message, "quad.jpg was moved or deleted.");
        // The one that could be made is gone again, and those opened stay.
        assert_eq!(page_size(&documents, ids[1]), (96.0, 64.0));
        assert_eq!(working_copies(&dir), 2);
        for id in ids {
            documents.close(id);
        }
    }
}
