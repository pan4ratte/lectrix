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
use crate::ipc::{AppError, CreateSettings, CreateSource, MergeReport, OpenResult};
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

/// Prepares `paths` on a few threads at once (a picture takes a moment to read and
/// write), keeping their order.
fn prepare_all(
    documents: &Documents,
    paths: &[PathBuf],
    settings: &CreateSettings,
) -> Vec<Prepared> {
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<Prepared>>> = paths.iter().map(|_| Mutex::new(None)).collect();
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, 4)
        .min(paths.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = paths.get(i) else { break };
                    let prepared = convert(documents, path, settings);
                    if let Ok(mut slot) = slots[i].lock() {
                        *slot = Some(prepared);
                    }
                }
            });
        }
    });
    slots
        .into_iter()
        .map(|slot| {
            slot.into_inner()
                .ok()
                .flatten()
                .unwrap_or_else(|| Prepared::Failed(AppError::bad_state()))
        })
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
    prepare_all(documents, paths, settings)
        .into_iter()
        .zip(paths)
        .map(|(prepared, path)| match prepared {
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
        })
        .collect()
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
    prepare_all(documents, &paths, settings)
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
