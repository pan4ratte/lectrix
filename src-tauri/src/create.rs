//! Create PDF (section 6.16, ADR 0047): files added to the Create view, and the documents
//! made from them.
//!
//! A PDF is opened as a source, as Combine opens one. A picture is made into a PDF of its
//! own first, a working copy in Lectrix's folder for documents without a file (ADR 0019),
//! and that is opened as a source under the picture's name; when the pictures' options
//! change, it is made again. Creating combines the pages as Combine does (`combine.rs`),
//! into working copies that open as documents not saved yet.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use pdf_core::create::{self as core, Quality, SourceKind};
use pdf_core::merge::{MergeOptions, PagePick};

use crate::combine::{self, Progress};
use crate::documents::Documents;
use crate::ipc::{
    AppError, CreatePageSize, CreateSettings, CreateSource, ErrorCode, MergeReport, OpenResult,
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

/// Whether `path` names a picture (one Lectrix reads, or one it says it can't).
pub fn is_picture_name(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|e| {
            PICTURE_EXTENSIONS.contains(&e.as_str()) || UNREADABLE_EXTENSIONS.contains(&e.as_str())
        })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Pictures dropped where they couldn't go, kept by token until the user makes a PDF of
/// them from the notification (`open_create_dropped`) or drops more.
#[derive(Default)]
pub struct Drops {
    next: AtomicUsize,
    kept: Mutex<Vec<(u32, Vec<PathBuf>)>>,
}

impl Drops {
    /// How many sets of pictures are kept at most (older ones are forgotten).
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
    /// A picture made into the PDF at this working copy.
    Picture(PathBuf),
    Failed(AppError),
}

/// Makes the picture at `path` into a PDF at a new working copy.
fn convert(documents: &Documents, path: &Path, settings: &CreateSettings) -> Prepared {
    let kind = match core::source_kind(path) {
        Ok(kind) => kind,
        Err(e) => {
            crate::applog::warn(format!("could not read {}: {e:?}", path.display()));
            return Prepared::Failed(AppError::new(
                "Lectrix couldn’t read this file.",
                Some("Check that it is still there and that you may open it."),
            ));
        }
    };
    match kind {
        SourceKind::Pdf => Prepared::Pdf,
        SourceKind::UnreadablePicture(kind) => Prepared::Failed(AppError::new(
            format!("Lectrix can’t read {kind} pictures."),
            Some("Save it as JPEG or PNG in another app, then add that file."),
        )),
        SourceKind::Other => Prepared::Failed(AppError::new(
            "This file is neither a PDF nor a picture Lectrix can read.",
            Some("Add PDFs, or pictures in JPEG, PNG, TIFF, BMP, GIF or JPEG 2000."),
        )),
        SourceKind::Picture { .. } => {
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Picture".into());
            let work = match documents.new_working_copy(&stem) {
                Ok(work) => work,
                Err(e) => return Prepared::Failed(e),
            };
            match core::write_picture_pdf(path, settings.page_size(), &work) {
                Ok(_) => Prepared::Picture(work),
                Err(e) => {
                    crate::applog::warn(format!(
                        "could not make {} into a PDF: {e:?}",
                        path.display()
                    ));
                    documents.remove_working_copy(&work);
                    Prepared::Failed(AppError::new(
                        "Lectrix couldn’t read this picture.",
                        Some(
                            "It may be damaged. Open it in another app, save it again, then add that file.",
                        ),
                    ))
                }
            }
        }
    }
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
/// write), keeping their order.
fn prepare_all(
    documents: &Documents,
    paths: &[PathBuf],
    settings: &CreateSettings,
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Vec<Prepared> {
    let done = AtomicUsize::new(0);
    progress(0, paths.len());
    on_threads(paths.len(), |i| {
        if cancel.load(Ordering::Relaxed) {
            return Prepared::Failed(insertion_stopped());
        }
        let prepared = convert(documents, &paths[i], settings);
        progress(done.fetch_add(1, Ordering::Relaxed) + 1, paths.len());
        prepared
    })
    .into_iter()
    .map(|p| p.unwrap_or_else(|| Prepared::Failed(AppError::bad_state())))
    .collect()
}

/// Adds files to the Create view: PDFs opened as sources, pictures made into PDFs and
/// opened as sources, in the order given.
pub fn add(
    documents: &Documents,
    paths: &[PathBuf],
    settings: &CreateSettings,
    platform: &dyn Platform,
    store: &Mutex<Store>,
) -> Vec<CreateSource> {
    let go = AtomicBool::new(false);
    prepare_all(documents, paths, settings, &go, &|_, _| {})
        .into_iter()
        .zip(paths)
        .map(|(prepared, path)| open_prepared(documents, prepared, path, platform, store))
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
            picture: false,
        },
        Prepared::Picture(work) => CreateSource {
            result: documents.open_converted(&work, path, platform, store),
            picture: true,
        },
        Prepared::Failed(error) => CreateSource {
            result: OpenResult::Failed {
                name: file_name(path),
                error,
            },
            picture: true,
        },
    }
}

/// Opens files to insert their pages, as [`add`] does, the pictures at their own size (the
/// dialog's options come later, [`for_insertion`]). `progress` is told of the files read, of
/// how many. Stopped by `cancel`, it opens none and leaves nothing behind.
pub fn add_to_insert(
    documents: &Documents,
    paths: &[PathBuf],
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize, usize) + Sync),
    platform: &dyn Platform,
    store: &Mutex<Store>,
) -> Vec<CreateSource> {
    let settings = CreateSettings::default();
    let mut added = Vec::with_capacity(paths.len());
    let prepared = prepare_all(documents, paths, &settings, cancel, progress);
    for (prepared, path) in prepared.into_iter().zip(paths) {
        if !cancel.load(Ordering::Relaxed) {
            added.push(open_prepared(documents, prepared, path, platform, store));
        } else if let Prepared::Picture(work) = prepared {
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

/// Files being read to insert their pages, by the window that asked, so that its Stop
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

/// Makes the pictures of sources `ids` into PDFs again with `settings` (their pages
/// change size), each opened as a new source in place of the old one, which is closed.
/// A picture that can't be made again keeps its old source, and its result says why.
pub fn convert_again(
    documents: &Documents,
    ids: &[u32],
    settings: &CreateSettings,
    platform: &dyn Platform,
    store: &Mutex<Store>,
) -> Vec<CreateSource> {
    let pictures: Vec<(u32, Option<PathBuf>)> = ids
        .iter()
        .map(|&id| (id, documents.converted_from(id).ok().flatten()))
        .collect();
    let paths: Vec<PathBuf> = pictures
        .iter()
        .map(|(_, p)| p.clone().unwrap_or_default())
        .collect();
    let go = AtomicBool::new(false);
    prepare_all(documents, &paths, settings, &go, &|_, _| {})
        .into_iter()
        .zip(&pictures)
        .map(|(prepared, (id, picture))| {
            let name = picture.as_deref().map(file_name).unwrap_or_default();
            let result = match (prepared, picture) {
                (Prepared::Picture(work), Some(picture)) => {
                    let result = documents.open_converted(&work, picture, platform, store);
                    if matches!(result, OpenResult::Opened { .. }) {
                        documents.close(*id);
                    }
                    result
                }
                (Prepared::Failed(error), Some(picture)) if !picture.is_file() => {
                    crate::applog::info(format!("{}: {}", picture.display(), error.message));
                    OpenResult::Failed {
                        name: name.clone(),
                        error: AppError::new(
                            format!("{name} was moved or deleted."),
                            Some("Its pages stay as they were. Add it again from its new place to change them."),
                        ),
                    }
                }
                (Prepared::Failed(error), _) => OpenResult::Failed { name, error },
                _ => OpenResult::Failed {
                    name,
                    error: AppError::new("That file is not a picture.", None),
                },
            };
            CreateSource {
                result,
                picture: true,
            }
        })
        .collect()
}

/// Sources of an insertion with its pictures' pages made as `settings` say, to insert
/// instead of `ids`: a source for each, in their order. A PDF keeps its own; so does a
/// picture that is to be at its own size and quality, as it was made when it was opened.
/// The others are new sources, for the caller to close. `progress` is told of the pictures
/// done, of how many. A picture that fails, or `cancel`, leaves nothing behind.
pub fn for_insertion(
    documents: &Documents,
    ids: &[u32],
    settings: &CreateSettings,
    cancel: &AtomicBool,
    progress: &(dyn Fn(usize, usize) + Sync),
    platform: &dyn Platform,
    store: &Mutex<Store>,
) -> Result<Vec<u32>, AppError> {
    let as_opened = settings.page_size == CreatePageSize::Picture;
    let quality = Quality::from(settings.quality);
    if as_opened && quality == Quality::Original {
        return Ok(ids.to_vec());
    }
    let mut pictures: Vec<(usize, PathBuf)> = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        if let Some(picture) = documents.converted_from(id)? {
            pictures.push((i, picture));
        }
    }
    let total = pictures.len();
    if total == 0 {
        return Ok(ids.to_vec());
    }
    progress(0, total);

    // Each picture's PDF: the one it was opened as, or a working copy made now.
    let done = AtomicUsize::new(0);
    let mut made: Vec<Result<(PathBuf, bool), AppError>> = on_threads(total, |n| {
        if cancel.load(Ordering::Relaxed) {
            return Err(insertion_stopped());
        }
        let (i, picture) = &pictures[n];
        let result = if as_opened {
            documents.source(ids[*i]).map(|(path, _)| (path, false))
        } else {
            match convert(documents, picture, settings) {
                Prepared::Picture(work) => Ok((work, true)),
                prepared => Err(insertion_failed(picture, prepared)),
            }
        };
        if quality == Quality::Original {
            progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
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

    // Their images at the quality asked for, one picture at a time: several large ones
    // decoded at once would take a lot of memory.
    if quality != Quality::Original && made.iter().all(Result::is_ok) {
        for n in 0..total {
            let reduced = reduce(documents, &made[n], &pictures[n].1, quality, cancel);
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
            progress(n + 1, total);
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
    for (i, picture) in &pictures {
        let Some(work) = works.next() else { break };
        match documents.open_converted(&work, picture, platform, store) {
            OpenResult::Opened { document } => {
                sources[*i] = document.id;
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

/// Why the picture's pages could not be made, by its name.
fn insertion_failed(picture: &Path, prepared: Prepared) -> AppError {
    let name = file_name(picture);
    if !picture.is_file() {
        return AppError::new(
            format!("{name} was moved or deleted."),
            Some("Cancel, then insert it again from its new place."),
        );
    }
    match prepared {
        Prepared::Failed(e) => {
            AppError::new(format!("{name}: {}", e.message), e.suggestion.as_deref())
        }
        _ => AppError::new(format!("{name} is not a picture any more."), None),
    }
}

/// A file the new documents are made from.
pub struct JobSource {
    pub path: PathBuf,
    pub password: Option<String>,
    /// The picture it was made from, if it was.
    pub picture: Option<PathBuf>,
}

/// The name of a document made of several files (one of one file has its name).
const NEW_NAME: &str = "New PDF";

impl JobSource {
    /// The name the user knows it by, without the extension.
    fn stem(&self) -> String {
        self.picture
            .as_deref()
            .unwrap_or(&self.path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| NEW_NAME.into())
    }

    /// The folder its file is in, where the new document's Save dialog starts.
    fn folder(&self) -> Option<PathBuf> {
        self.picture
            .as_deref()
            .unwrap_or(&self.path)
            .parent()
            .map(Path::to_path_buf)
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
            .filter(|&s| job.sources[s].picture.is_some())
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
                    .map(|&s| job.sources[s].picture.is_some())
                    .collect(),
                picks,
                options: job.options,
                target,
                creator: Some(crate::APP_NAME),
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
    use crate::ipc::{CreatePaper, CreateQuality};
    use crate::recovery::Recovery;

    /// How many working copies there are.
    fn working_copies(dir: &Path) -> usize {
        std::fs::read_dir(dir.join("unsaved")).map_or(0, Iterator::count)
    }

    /// Copies of the test pictures in a folder of the test's own, opened to insert them.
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
                std::fs::copy(pictures.join(name), &path).unwrap();
                path
            })
            .collect();
        // (Working copies go into a folder of the test's own.)
        let documents = Documents::new(Recovery::new(Some(dir.join("recovery"))));
        let store = Mutex::new(Store::load(None));
        let platform = crate::platform::current();
        let settings = CreateSettings::default();
        let ids = add(&documents, &paths, &settings, platform, &store)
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
        let progress = |done: usize, total: usize| told.lock().unwrap().push((done, total));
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
        let told = Mutex::new(Vec::new());
        let added = readings.run("main", |cancel| {
            let progress = |done, total| told.lock().unwrap().push((done, total));
            add_to_insert(&documents, &paths, cancel, &progress, platform, &store)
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
                let progress = |done: usize, _| {
                    if done > 0 {
                        readings.stop(window);
                    }
                };
                add_to_insert(&documents, &paths, cancel, &progress, platform, &store)
            })
        };
        assert!(read("main").is_empty());
        assert_eq!(working_copies(&dir), 0);
        assert_eq!(read("window-2").len(), 2);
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
                &|_, _| {},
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
