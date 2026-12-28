//! Document sessions: one actor thread per open document.
//!
//! MuPDF documents are not `Send` (ADR 0001), so each open document lives on its own thread
//! that exclusively owns it. Callers talk to it through a channel. Display lists are
//! `Send + Sync`, so rendering, text extraction and search run on the caller's (worker)
//! thread.
//!
//! **Revisions.** Every distinct document content has a revision number. Applying an
//! operation creates a new revision; undo and redo return to the revision of that journal
//! position, so images rendered for it can be reused. The document is dirty when its
//! revision differs from the revision last saved.
//!
//! **Saving** writes through [`crate::save::save_atomic`] and then reopens the saved file
//! (ADR 0003): MuPDF's in-memory document still points at the old file's offsets after an
//! incremental save. The undo history therefore starts again after each save.
//!
//! **Recovery copies** (AGENTS.md section 7, crash recovery) are snapshots: the file the
//! document was opened from plus its unsaved changes as an incremental update, written
//! without disturbing the document or its undo history. A restored session reads from the
//! copy but belongs to the original file, and is dirty until saved. Its undo history
//! starts at the restore (ADR 0001: MuPDF 1.27.2 cannot load a saved journal).
//!
//! **Protection** (section 6.9, ADR 0026) is how the file is written, not what it holds: a
//! change of it waits in the actor, makes the document dirty without being an undo step,
//! and is written by the next save, which then writes the file whole. Its passwords are
//! never written anywhere else, so a recovery copy does not hold it.
//!
//! **Expanded bookmarks** are not edits: expanding or collapsing a bookmark in the panel
//! neither dirties the document nor adds an undo step. The actor keeps
//! the panel's states and writes them into the outline when the document is next saved.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use mupdf::DisplayList;
use mupdf::pdf::PdfDocument;

use crate::annot::read::{AnnotationInfo, read_all as read_annotations};
use crate::annot::repair::{self, RepairChange, RepairScan};
use crate::crop::{self, CropView, Margins};
use crate::docinfo::{self, DocumentFlags, PageLayout, PdfA, read_flags, read_page_layout};
use crate::error::{Error, Result};
use crate::export::embedded::{self, ImageFile, PageImage, Written};
use crate::ffi::{Journal, open_pdf_shared, save_snapshot};
use crate::forms::{self, FormField, script::ScriptHost, xfa::XfaForm};
use crate::geometry::{PageGeometry, read_page_boxes};
use crate::labels::{self, LabelRule};
use crate::links::{self, PageLink};
use crate::merge::{self, MergeReport};
use crate::ops::{NumberedDests, Operation, OutlineEffect};
use crate::organize;
use crate::outline::{self, Outline};
use crate::pages::DeleteReport;
use crate::presentation::{self, PagePresentation};
use crate::properties::{self, Properties, UsedFont};
use crate::protection::{self, ProtectionInfo, ProtectionSettings, Restrictions};
use crate::render::{self, Part, PixelRect, RgbaImage};
use crate::save::{
    Encrypt, SaveKind, SaveOutcome, save_atomic, save_atomic_checked, save_atomic_encrypted,
};
use crate::signature::limits::{self, EditLimits};
use crate::signature::{self, identity::SigningIdentity, write::Signed};
use crate::text::{self, FoundWord, PageText, SearchHit};

/// Size of a page in view space at zoom 1 (points), after rotation and cropping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
    /// The page's `/Rotate`, normalized (0, 90, 180 or 270): `width` and `height` are after it.
    pub rotation: u16,
}

/// Undo position and save state, returned by every command that can change them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentState {
    pub revision: u64,
    pub dirty: bool,
    /// Name of the step Undo would revert ("Rotate page").
    pub undo_name: Option<String>,
    /// Name of the step Redo would re-apply.
    pub redo_name: Option<String>,
    /// The protection the next save writes in place of the file's, if it was changed.
    pub protection: Option<PendingProtection>,
}

/// A change of the document's protection, written by its next save (section 6.9).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtectionChange {
    /// The file is written without encryption.
    Remove,
    /// The file is written with this protection in place of any it had.
    Set(ProtectionSettings),
}

/// A [`ProtectionChange`] without its passwords, for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingProtection {
    Remove,
    Set {
        open_password: bool,
        /// What the file allows without its permissions password, if it restricts anything.
        restrictions: Option<Restrictions>,
    },
}

impl ProtectionChange {
    fn pending(&self) -> PendingProtection {
        match self {
            ProtectionChange::Remove => PendingProtection::Remove,
            ProtectionChange::Set(settings) => PendingProtection::Set {
                open_password: settings.open_password.is_some(),
                restrictions: settings.restrict.as_ref().map(|r| r.restrictions),
            },
        }
    }
}

/// The document's page labels: the rules as stored, and the label they give each page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLabels {
    /// Sorted by start page; may lack a rule at the first page, or have rules past the
    /// last page, in files other apps wrote.
    pub rules: Vec<LabelRule>,
    /// One label per page.
    pub labels: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DocumentInfo {
    pub path: PathBuf,
    pub pages: Vec<PageSize>,
    /// `None` when the document has no `/PageLabels`.
    pub labels: Option<PageLabels>,
    pub flags: DocumentFlags,
    /// The document is open for reading only: every operation is refused until
    /// [`Session::enable_editing`] (a file that claims PDF/A, section 5.4, or one certified
    /// with no changes allowed, section 6.17).
    pub read_only: bool,
    /// How the document asks to be laid out (its `/PageLayout`), if it does.
    pub page_layout: Option<PageLayout>,
    pub state: DocumentState,
    /// The bookmarks, with the panel's expanded states.
    pub outline: Outline,
    /// Every page's annotations (index = page).
    pub annotations: Vec<Vec<AnnotationInfo>>,
    /// Time to open the file and read every page's geometry.
    pub open_time: Duration,
    /// Whether the document is an XFA form (a dynamic one gets a banner, section 6.15).
    pub xfa: XfaForm,
    /// Whether it has form fields (an AcroForm with any).
    pub has_form: bool,
    /// Whether a page of the form has an open or close action, which runs when the page
    /// is shown while its scripts are on ([`Session::page_shown`]).
    pub page_scripts: bool,
}

/// What a mutating command changed.
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentChange {
    pub state: DocumentState,
    /// Pages whose size (or rotation) changed, with their new size.
    pub changed_pages: Vec<(usize, PageSize)>,
    /// The new labels, if they changed (`Some(None)`: the labels were removed).
    pub labels: Option<Option<PageLabels>>,
    /// The new bookmarks, if they changed (targets move when pages rotate, too).
    pub outline: Option<Outline>,
    /// The id of the object the operation created (the new bookmark).
    pub created: Option<u32>,
    /// The number of pages (it changes when pages are inserted, or that is undone).
    pub page_count: usize,
    /// What inserting pages did (renamed names, links left out).
    pub merge_report: Option<MergeReport>,
    /// Pages whose annotations changed, with all of their annotations now.
    pub annotations: Vec<(usize, Vec<AnnotationInfo>)>,
    /// What repairing annotations changed (for the app log).
    pub repairs: Option<Vec<RepairChange>>,
    /// Where each page was before, when the pages are no longer the same ones in the same
    /// order (moved, deleted, inserted, or any of that undone): for each page now, its
    /// index before, or `None` for a page that was not there.
    pub page_map: Option<Vec<Option<usize>>>,
    /// What deleting pages took out with them.
    pub deleted: Option<DeleteReport>,
    /// Filling in a hybrid form took its XFA version out (`forms::xfa`).
    pub xfa_removed: bool,
    /// The form widgets the operation made (page, object number), as Prepare form selects
    /// them.
    pub created_widgets: Vec<(usize, u32)>,
    /// What importing form data did.
    pub form_import: Option<forms::data::ImportReport>,
}

/// What [`Session::write_recovery`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryWrite {
    /// The document has no unsaved changes: there is nothing to recover.
    Clean,
    /// The copy written earlier for this revision is still current.
    Unchanged,
    /// A copy of `revision` was written.
    Written { revision: u64 },
}

/// What [`Session::flatten_copy`] wrote.
#[derive(Debug, Clone, Copy)]
pub struct FlattenedCopy {
    pub flattened: crate::flatten::Flattened,
    /// The PDF/A level the copy no longer claims.
    pub pdfa_removed: Option<PdfA>,
}

#[derive(Debug, Clone)]
pub struct SaveResult {
    pub state: DocumentState,
    pub outcome: SaveOutcome,
    /// The file the document is now associated with (the Save As target, if any).
    pub path: PathBuf,
    /// The bookmarks, if their ids changed (an optimized save renumbers objects).
    pub outline: Option<Outline>,
    /// Pages whose annotations read differently after the save (renumbered objects).
    pub annotations: Vec<(usize, Vec<AnnotationInfo>)>,
    /// The PDF/A level the file claimed until this save took the claim out of it, because
    /// the changes saved may not comply (section 5.4).
    pub pdfa_removed: Option<PdfA>,
    /// The password the session now opens its file with, when the save changed the file's
    /// protection (`Some(None)`: it has none now).
    pub password: Option<Option<String>>,
    /// What the document allows and how it is saved, after the save: a change of
    /// protection changes them.
    pub flags: DocumentFlags,
    /// Whether the document is open for reading only after the save.
    pub read_only: bool,
}

/// What [`Session::sign`] did.
#[derive(Debug, Clone)]
pub struct SignResult {
    pub save: SaveResult,
    /// The name of the field signed.
    pub field: String,
    /// The XFA version of a hybrid form was taken out.
    pub xfa_removed: bool,
}

/// How [`Session::open_with`] opens a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OpenOptions {
    /// Open a file that claims PDF/A for reading only (section 5.4): operations are
    /// refused until [`Session::enable_editing`].
    pub pdfa_read_only: bool,
    /// Open any file for reading only, until [`Session::enable_editing`].
    pub read_only: bool,
}

/// Where [`Session::extract`] is. Its callback returns false to stop: nothing is written,
/// and the extraction fails with [`Error::Cancelled`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractStep {
    /// Pages are being copied.
    Copying { done: usize, total: usize },
    /// Every page is copied; the file is about to be written.
    Writing,
    /// The file is written and about to take its name.
    Replacing,
}

/// A part of a split by size, written ([`Session::extract_sized`]).
#[derive(Debug, Clone, PartialEq)]
pub struct SizedPart {
    /// The page after its last.
    pub end: usize,
    /// The size of its file, in bytes.
    pub size: u64,
    /// It is one page whose file is larger than the limit.
    pub over: bool,
    pub report: MergeReport,
}

/// Search results for one page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageHits {
    pub page: usize,
    pub hits: Vec<SearchHit>,
    /// The words of the page that contain the needle (`text::words_containing`).
    pub words: Vec<FoundWord>,
}

/// The display lists of a page's annotation layer ([`render::annotation_layer`]): its
/// content, its highlights and its other annotations, at one revision.
pub struct AnnotationLists {
    pub content: Arc<DisplayList>,
    pub highlights: Arc<DisplayList>,
    pub others: Arc<DisplayList>,
    pub revision: u64,
}

type Reply<T> = SyncSender<Result<T>>;

enum Command {
    Info {
        reply: Reply<DocumentInfo>,
    },
    Source {
        reply: Reply<(PathBuf, Option<String>)>,
    },
    DisplayList {
        page: usize,
        /// Object numbers of annotations to leave out (sorted, without repeats).
        hidden: Vec<u32>,
        part: Part,
        cache: bool,
        reply: Reply<(Arc<DisplayList>, u64)>,
    },
    Apply {
        op: Operation,
        reply: Reply<DocumentChange>,
    },
    Undo {
        reply: Reply<DocumentChange>,
    },
    Redo {
        reply: Reply<DocumentChange>,
    },
    SetBookmarkOpen {
        id: u32,
        open: bool,
        reply: Reply<()>,
    },
    EnableEditing {
        reply: Reply<()>,
    },
    BreakSignatures {
        reply: Reply<()>,
    },
    CheckLimits {
        op: Operation,
        reply: Reply<()>,
    },
    CheckSigning {
        place: signature::write::Place,
        reply: Reply<()>,
    },
    SetScripts {
        host: Option<Arc<dyn ScriptHost>>,
        reply: Reply<Option<DocumentChange>>,
    },
    PageShown {
        page: usize,
        reply: Reply<Option<DocumentChange>>,
    },
    ScanAnnotations {
        reply: Reply<RepairScan>,
    },
    Links {
        page: usize,
        reply: Reply<(Vec<PageLink>, u64)>,
    },
    Fields {
        page: usize,
        reply: Reply<(Vec<FormField>, u64)>,
    },
    FormDesign {
        reply: Reply<(forms::design::FormDesign, u64)>,
    },
    FillSignItems {
        reply: Reply<(Vec<crate::fillsign::Item>, u64)>,
    },
    CopyFillSign {
        items: Vec<(usize, u32)>,
        reply: Reply<crate::fillsign::Clip>,
    },
    FormValues {
        reply: Reply<Vec<forms::data::FieldData>>,
    },
    FlattenCount {
        reply: Reply<crate::flatten::Flattened>,
    },
    FlattenCopy {
        target: PathBuf,
        annotations: bool,
        reply: Reply<FlattenedCopy>,
    },
    Presentation {
        reply: Reply<(Vec<PagePresentation>, u64)>,
    },
    Save {
        kind: SaveKind,
        target: Option<PathBuf>,
        reply: Reply<SaveResult>,
    },
    Sign {
        identity: Arc<SigningIdentity>,
        request: Box<signature::write::Request>,
        target: PathBuf,
        reply: Reply<SignResult>,
    },
    SetProtection {
        change: Option<ProtectionChange>,
        reply: Reply<DocumentState>,
    },
    ProtectionWritten {
        change: ProtectionChange,
        reply: Reply<DocumentState>,
    },
    Protection {
        reply: Reply<Option<ProtectionInfo>>,
    },
    Properties {
        reply: Reply<Properties>,
    },
    Fonts {
        pages: Range<usize>,
        reply: Reply<Vec<UsedFont>>,
    },
    WriteRecovery {
        target: PathBuf,
        written: Option<u64>,
        reply: Reply<RecoveryWrite>,
    },
    Extract {
        pages: Vec<usize>,
        target: PathBuf,
        step: Box<dyn FnMut(ExtractStep) -> bool + Send>,
        reply: Reply<MergeReport>,
    },
    Reload {
        /// The password to open the file with from now on, if it changed.
        password: Option<Option<String>>,
        reply: Reply<DocumentInfo>,
    },
    PrintFacts {
        reply: Reply<PrintFacts>,
    },
    ExtractSized {
        start: usize,
        limit: u64,
        guess: usize,
        target: PathBuf,
        step: Box<dyn FnMut(ExtractStep) -> bool + Send>,
        reply: Reply<SizedPart>,
    },
    CropView {
        page: usize,
        width: u32,
        reply: Reply<CropView>,
    },
    WhiteMargins {
        page: usize,
        reply: Reply<Option<Margins>>,
    },
    PageImages {
        pages: Vec<usize>,
        reply: Reply<Vec<PageImage>>,
    },
    ImageThumbnail {
        num: i32,
        side: u32,
        reply: Reply<Vec<u8>>,
    },
    WriteImages {
        files: Vec<ImageFile>,
        stop: Arc<AtomicBool>,
        progress: Box<dyn FnMut(usize, usize) + Send>,
        reply: Reply<Written>,
    },
    Close,
}

/// What printing a document needs to know of it (section 6.12).
#[derive(Debug, Clone)]
pub struct PrintFacts {
    /// Every page's size as shown, after its `/Rotate` and crop.
    pub pages: Vec<PageSize>,
    /// What printing the document allows.
    pub printing: crate::protection::Printing,
}

/// Handle to a document actor. Cheap to clone; the actor stops on [`Session::close`] or
/// when every handle is dropped.
#[derive(Clone)]
pub struct Session {
    tx: Sender<Command>,
}

impl Session {
    /// Opens `path` on a new actor thread and returns once the document is loaded.
    /// Encrypted documents need `password` ([`Error::PasswordRequired`] without one,
    /// [`Error::WrongPassword`] if it does not fit).
    pub fn open(path: &Path, password: Option<&str>) -> Result<(Session, DocumentInfo)> {
        Self::open_with(path, password, OpenOptions::default())
    }

    /// Opens `path` as [`Session::open`] does, with `options`.
    pub fn open_with(
        path: &Path,
        password: Option<&str>,
        options: OpenOptions,
    ) -> Result<(Session, DocumentInfo)> {
        Self::spawn(Origin {
            file: path.to_path_buf(),
            path: path.to_path_buf(),
            password: password.map(str::to_owned),
            restored: false,
            options,
        })
    }

    /// Opens a recovery copy written by [`Session::write_recovery`] as the document of
    /// `path`, the file it is a copy of. The session reads from `copy`, which must stay
    /// until the session is saved, reloaded or closed. It saves to `path`, and it is dirty
    /// until then. Its undo history starts here. It is being edited, so it is never opened
    /// for reading only; what its unsaved changes are is not known, so if it claims PDF/A,
    /// saving it takes the claim out.
    pub fn restore(
        copy: &Path,
        path: &Path,
        password: Option<&str>,
    ) -> Result<(Session, DocumentInfo)> {
        Self::spawn(Origin {
            file: copy.to_path_buf(),
            path: path.to_path_buf(),
            password: password.map(str::to_owned),
            restored: true,
            options: OpenOptions::default(),
        })
    }

    /// Opens `file` as a document that has no file of its own yet: a working copy of
    /// something just made (pages extracted from another document), which the user has
    /// not saved under a name. It has unsaved changes from the start and until it is saved
    /// to another file with [`Session::save`], which it then belongs to; undoing every
    /// change leaves it unsaved all the same. `file` must stay until then, or until the
    /// session is closed. Never opened for reading only.
    pub fn open_unsaved(file: &Path) -> Result<(Session, DocumentInfo)> {
        Self::spawn(Origin {
            file: file.to_path_buf(),
            path: file.to_path_buf(),
            password: None,
            restored: true,
            options: OpenOptions::default(),
        })
    }

    /// Opens `file`, an earlier version of a document (as it was signed), for reading only
    /// until it is saved under a name of its own. Nothing in it is unsaved.
    pub fn open_version(file: &Path, password: Option<&str>) -> Result<(Session, DocumentInfo)> {
        Self::spawn(Origin {
            file: file.to_path_buf(),
            path: file.to_path_buf(),
            password: password.map(str::to_owned),
            restored: false,
            options: OpenOptions {
                read_only: true,
                ..OpenOptions::default()
            },
        })
    }

    /// The file the document is read from and the password that opens it: what its
    /// signatures are checked in, away from this document's thread.
    pub fn source(&self) -> Result<(PathBuf, Option<String>)> {
        self.call(|reply| Command::Source { reply })
    }

    fn spawn(origin: Origin) -> Result<(Session, DocumentInfo)> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let name = origin
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        thread::Builder::new()
            .name(format!("doc:{name}"))
            .spawn(move || actor(origin, rx, ready_tx))?;
        let info = ready_rx.recv().map_err(|_| Error::ActorGone)??;
        Ok((Session { tx }, info))
    }

    fn call<T>(&self, make: impl FnOnce(Reply<T>) -> Command) -> Result<T> {
        let (reply, rx) = mpsc::sync_channel(1);
        self.tx.send(make(reply)).map_err(|_| Error::ActorGone)?;
        rx.recv().map_err(|_| Error::ActorGone)?
    }

    pub fn info(&self) -> Result<DocumentInfo> {
        self.call(|reply| Command::Info { reply })
    }

    /// The display list of `page` and the revision it shows. Cached on the actor.
    pub fn display_list(&self, page: usize) -> Result<(Arc<DisplayList>, u64)> {
        self.display_list_hiding(page, &[])
    }

    /// The display list of `page` without the annotations whose object numbers are in
    /// `hidden` (the ones the annotation list filters out), and the revision it shows.
    /// Cached on the actor.
    pub fn display_list_hiding(
        &self,
        page: usize,
        hidden: &[u32],
    ) -> Result<(Arc<DisplayList>, u64)> {
        self.display_list_part(page, hidden, Part::Whole)
    }

    /// The display list of `part` of `page`, without the annotations in `hidden`, and the
    /// revision it shows. Cached on the actor.
    pub fn display_list_part(
        &self,
        page: usize,
        hidden: &[u32],
        part: Part,
    ) -> Result<(Arc<DisplayList>, u64)> {
        let mut hidden = hidden.to_vec();
        hidden.sort_unstable();
        hidden.dedup();
        self.call(|reply| Command::DisplayList {
            page,
            hidden,
            part,
            cache: true,
            reply,
        })
    }

    /// The display list of `page` as it prints ([`Part::Print`]), and the revision it shows.
    /// Not cached: a print job goes through every page once, and would push the pages on
    /// screen out of the cache.
    pub fn print_list(&self, page: usize, annotations: bool) -> Result<(Arc<DisplayList>, u64)> {
        self.call(|reply| Command::DisplayList {
            page,
            hidden: Vec::new(),
            part: Part::Print { annotations },
            cache: false,
            reply,
        })
    }

    /// The display list of `page` as it shows (section 6.14, pages exported as images):
    /// content, annotations (unless `annotations` is false) and form fields, every
    /// annotation whatever the annotation list filters out. Not kept on the actor.
    pub fn export_list(&self, page: usize, annotations: bool) -> Result<Arc<DisplayList>> {
        let part = if annotations {
            Part::Whole
        } else {
            Part::Content
        };
        self.call(|reply| Command::DisplayList {
            page,
            hidden: Vec::new(),
            part,
            cache: false,
            reply,
        })
        .map(|(list, _)| list)
    }

    /// The page sizes and the print permission (section 6.12).
    pub fn print_facts(&self) -> Result<PrintFacts> {
        self.call(|reply| Command::PrintFacts { reply })
    }

    /// The display lists an annotation layer of `page` is made from
    /// ([`render::annotation_layer`]), all of the same revision.
    pub fn annotation_lists(&self, page: usize, hidden: &[u32]) -> Result<AnnotationLists> {
        // The document may change between the calls; it changes seldom, so asking again
        // soon gets three of one revision.
        for _ in 0..4 {
            let (content, revision) = self.display_list_part(page, &[], Part::Content)?;
            let (highlights, a) = self.display_list_part(page, hidden, Part::Highlights)?;
            let (others, b) = self.display_list_part(page, hidden, Part::OtherAnnotations)?;
            if a == revision && b == revision {
                return Ok(AnnotationLists {
                    content,
                    highlights,
                    others,
                    revision,
                });
            }
        }
        Err(Error::InvalidArgument(
            "the document kept changing while its page was drawn".into(),
        ))
    }

    /// Renders `page` (or one tile of it) to RGBA on the calling thread, without the
    /// annotations in `hidden`.
    pub fn render_rgba(
        &self,
        page: usize,
        scale: f32,
        tile: Option<PixelRect>,
        hidden: &[u32],
    ) -> Result<(RgbaImage, u64)> {
        self.render_part(page, scale, tile, hidden, Part::Whole)
    }

    /// Renders `part` of `page` (or one tile of it) to RGBA on the calling thread, without
    /// the annotations in `hidden`.
    pub fn render_part(
        &self,
        page: usize,
        scale: f32,
        tile: Option<PixelRect>,
        hidden: &[u32],
        part: Part,
    ) -> Result<(RgbaImage, u64)> {
        let (list, revision) = self.display_list_part(page, hidden, part)?;
        if part == Part::FillSignAlone {
            return Ok((
                render::render_rgba_transparent(&list, scale, tile)?,
                revision,
            ));
        }
        Ok((render::render_rgba(&list, scale, tile)?, revision))
    }

    /// Renders `page` at `scale` to PNG: display list on the actor, raster and encode on
    /// the calling thread.
    pub fn render_png(&self, page: usize, scale: f32) -> Result<render::RenderedPng> {
        let t0 = Instant::now();
        let (list, _) = self.display_list(page)?;
        let t1 = Instant::now();
        let pixmap = render::rasterize(&list, scale)?;
        let t2 = Instant::now();
        let png = render::encode_png(&pixmap)?;
        let t3 = Instant::now();
        Ok(render::RenderedPng {
            width: pixmap.width(),
            height: pixmap.height(),
            png,
            timings: render::RenderTimings {
                display_list: t1 - t0,
                raster: t2 - t1,
                encode: t3 - t2,
            },
        })
    }

    /// Text geometry of `page` and the revision it belongs to.
    pub fn page_text(&self, page: usize) -> Result<(PageText, u64)> {
        let (list, revision) = self.display_list(page)?;
        Ok((text::page_text(&list)?, revision))
    }

    /// Text geometry of `page` without its annotations (the page's own text: what Compare
    /// compares, section 6.13), from a display list made for this alone and not cached, so
    /// reading every page does not push the pages on screen out of the cache.
    pub fn content_text(&self, page: usize) -> Result<PageText> {
        let (list, _) = self.content_list(page)?;
        text::page_text(&list)
    }

    /// The display list of `page` without its annotations, not cached, and the revision it
    /// shows.
    pub fn content_list(&self, page: usize) -> Result<(Arc<DisplayList>, u64)> {
        self.call(|reply| Command::DisplayList {
            page,
            hidden: Vec::new(),
            part: Part::Content,
            cache: false,
            reply,
        })
    }

    /// Searches `pages` for `needle` (a range past the last page stops at the last page).
    /// Pages are visited one by one, so callers search large documents in chunks and can
    /// stop between them. Display lists built for the
    /// search are not cached, so a search does not evict the pages on screen.
    pub fn search(&self, needle: &str, pages: Range<usize>) -> Result<(Vec<PageHits>, u64)> {
        let mut out = Vec::new();
        let mut revision = 0;
        for page in pages {
            let (list, rev) = match self.call(|reply| Command::DisplayList {
                page,
                hidden: Vec::new(),
                part: Part::Whole,
                cache: false,
                reply,
            }) {
                Ok(found) => found,
                // The range may run past the last page; stop there.
                Err(Error::PageOutOfRange(_)) => break,
                Err(e) => return Err(e),
            };
            revision = rev;
            let (hits, words) = text::search_page_words(&list, needle)?;
            if !hits.is_empty() || !words.is_empty() {
                out.push(PageHits { page, hits, words });
            }
        }
        Ok((out, revision))
    }

    pub fn apply(&self, op: Operation) -> Result<DocumentChange> {
        self.call(|reply| Command::Apply { op, reply })
    }

    pub fn undo(&self) -> Result<DocumentChange> {
        self.call(|reply| Command::Undo { reply })
    }

    pub fn redo(&self) -> Result<DocumentChange> {
        self.call(|reply| Command::Redo { reply })
    }

    /// Records that a bookmark was expanded or collapsed in the panel. Not an edit: the
    /// state is written into the outline at the next save.
    pub fn set_bookmark_open(&self, id: u32, open: bool) -> Result<()> {
        self.call(|reply| Command::SetBookmarkOpen { id, open, reply })
    }

    /// Lets a document that was opened for reading only be changed. Bookmarks expanded
    /// or collapsed meanwhile are written at the next save, as in any document. For one
    /// certified with no changes allowed, this is [`Self::break_signatures`] too.
    pub fn enable_editing(&self) -> Result<()> {
        self.call(|reply| Command::EnableEditing { reply })
    }

    /// Makes changes from now on even if a signature doesn't allow them (section 6.17), as
    /// the user chose: it will show as broken. Until then such an operation is refused
    /// ([`Error::SignatureLimits`]). It holds until the document is signed again.
    pub fn break_signatures(&self) -> Result<()> {
        self.call(|reply| Command::BreakSignatures { reply })
    }

    /// Whether a signature allows `op` ([`Error::SignatureLimits`] if not), as far as that is
    /// known before it is done: a form's scripts can still reach a field that is locked.
    pub fn check_limits(&self, op: Operation) -> Result<()> {
        self.call(|reply| Command::CheckLimits { op, reply })
    }

    /// Whether the signatures there are allow another one at `place`
    /// ([`Error::SignatureLimits`] if not).
    pub fn check_signing(&self, place: signature::write::Place) -> Result<()> {
        self.call(|reply| Command::CheckSigning { place, reply })
    }

    /// Turns the form's scripts on with `host` answering them, or off (`None`), as
    /// Settings says (ADR 0039). Turning them on runs the document-level scripts, as one
    /// journal step ("Form script") if they change anything, which is returned.
    pub fn set_scripts(&self, host: Option<Arc<dyn ScriptHost>>) -> Result<Option<DocumentChange>> {
        self.call(|reply| Command::SetScripts { host, reply })
    }

    /// Tells the session that `page` is the page shown now: with the form's scripts on,
    /// the close action of the page shown before runs, then `page`'s open action, as one
    /// journal step if they change anything, which is returned.
    pub fn page_shown(&self, page: usize) -> Result<Option<DocumentChange>> {
        self.call(|reply| Command::PageShown { page, reply })
    }

    /// The links on `page` and what each does when clicked (`links.rs`), and the revision
    /// they were read at.
    pub fn page_links(&self, page: usize) -> Result<(Vec<PageLink>, u64)> {
        self.call(|reply| Command::Links { page, reply })
    }

    /// The form fields on `page`, in Tab order (`forms::read`), and the revision they were
    /// read at.
    pub fn page_fields(&self, page: usize) -> Result<(Vec<FormField>, u64)> {
        self.call(|reply| Command::Fields { page, reply })
    }

    /// Every widget of the form with its properties, as Prepare form shows them
    /// (`forms::design`), and the revision they were read at.
    pub fn form_design(&self) -> Result<(forms::design::FormDesign, u64)> {
        self.call(|reply| Command::FormDesign { reply })
    }

    /// The Fill & Sign items of every page, Lectrix's and Acrobat's (`fillsign`), and the
    /// revision they were read at.
    pub fn fill_sign_items(&self) -> Result<(Vec<crate::fillsign::Item>, u64)> {
        self.call(|reply| Command::FillSignItems { reply })
    }

    /// Fill & Sign items copied, for pasting into any document (`fillsign::copy_items`).
    pub fn copy_fill_sign(&self, items: Vec<(usize, u32)>) -> Result<crate::fillsign::Clip> {
        self.call(|reply| Command::CopyFillSign { items, reply })
    }

    /// Every field's value, as form data exports them (section 6.15, `forms::data`).
    pub fn form_values(&self) -> Result<Vec<forms::data::FieldData>> {
        self.call(|reply| Command::FormValues { reply })
    }

    /// How many form fields and annotations a flattened copy would draw into its pages.
    pub fn flatten_count(&self) -> Result<crate::flatten::Flattened> {
        self.call(|reply| Command::FlattenCount { reply })
    }

    /// Writes a flattened copy of the document as it is now, unsaved changes included, to
    /// `target` (section 6.15, [`crate::flatten`]): its form fields, and with `annotations`
    /// its annotations, drawn into the pages as they print. The document itself is not
    /// changed. The copy keeps the document's protection; a PDF/A claim is taken out of
    /// it. Refused: the document's own file as target.
    pub fn flatten_copy(&self, target: &Path, annotations: bool) -> Result<FlattenedCopy> {
        self.call(|reply| Command::FlattenCopy {
            target: target.to_path_buf(),
            annotations,
            reply,
        })
    }

    /// Find fields (section 6.15): the fields proposed for `pages` (a range past the last
    /// page stops at the last page), none where the form has a field, and the revision
    /// they were found at. Each page's content is read from a display list not cached, and
    /// looked at on the caller's thread, not the document's.
    pub fn find_fields(&self, pages: Range<usize>) -> Result<(Vec<forms::find::Found>, u64)> {
        let (design, mut revision) = self.form_design()?;
        let mut out = Vec::new();
        for page in pages {
            let (list, rev) = match self.call(|reply| Command::DisplayList {
                page,
                hidden: Vec::new(),
                part: Part::PageOnly,
                cache: false,
                reply,
            }) {
                Ok(found) => found,
                Err(Error::PageOutOfRange(_)) => break,
                Err(e) => return Err(e),
            };
            revision = rev;
            let existing: Vec<[f64; 4]> = design
                .widgets
                .iter()
                .filter(|w| w.page == page)
                .map(|w| w.rect.map(f64::from))
                .collect();
            out.extend(forms::find::find_fields(&list, page, &existing)?);
        }
        Ok((out, revision))
    }

    /// Fill & Sign (section 6.15): the lines to write on that page `page` draws, and the
    /// revision they were read at. Looked at on the caller's thread, as [`Self::find_fields`].
    pub fn writing_lines(&self, page: usize) -> Result<(Vec<forms::find::WritingLine>, u64)> {
        let (list, revision) = self.call(|reply| Command::DisplayList {
            page,
            hidden: Vec::new(),
            part: Part::PageOnly,
            cache: false,
            reply,
        })?;
        Ok((forms::find::writing_lines(&list)?, revision))
    }

    /// What each page asks of a presentation, its transition and display duration
    /// (`presentation.rs`), and the revision they were read at.
    pub fn page_presentation(&self) -> Result<(Vec<PagePresentation>, u64)> {
        self.call(|reply| Command::Presentation { reply })
    }

    /// Counts annotation problems that "Repair annotations" would fix (section 5.3).
    pub fn scan_annotations(&self) -> Result<RepairScan> {
        self.call(|reply| Command::ScanAnnotations { reply })
    }

    /// Saves to the document's own file (`target: None`) or to `target` (Save As). After
    /// a Save As, the session belongs to `target`.
    pub fn save(&self, kind: SaveKind, target: Option<PathBuf>) -> Result<SaveResult> {
        self.call(|reply| Command::Save {
            kind,
            target,
            reply,
        })
    }

    /// Signs the document with a certificate (section 6.17) and saves it as `target`, with
    /// its unsaved changes: like [`Session::save`], but what is written ends with the
    /// signature. If anything fails, nothing is written and the document stays as it was.
    pub fn sign(
        &self,
        identity: Arc<SigningIdentity>,
        request: signature::write::Request,
        target: PathBuf,
    ) -> Result<SignResult> {
        self.call(|reply| Command::Sign {
            identity,
            request: Box::new(request),
            target,
            reply,
        })
    }

    /// Sets the protection the next save writes (section 6.9): `None` for the file's own,
    /// as it was opened. Not an undo step; the document is dirty while a change waits.
    /// Removing the protection of a file that has none changes nothing. Refused while the
    /// document is open for reading only. Its own restrictions do not refuse it: whatever
    /// password opened it is enough, as for Unlock (ADR 0025).
    pub fn set_protection(&self, change: Option<ProtectionChange>) -> Result<DocumentState> {
        self.call(|reply| Command::SetProtection { change, reply })
    }

    /// Protect or Unlock as a tool on the document's file (sections 6.8, 6.9) wrote it
    /// with `change` while the document has unsaved changes, which it keeps: its next save
    /// writes the same protection rather than the old one back, and a reload opens the
    /// file with its new password. The document in memory keeps the password it has.
    pub fn protection_written(&self, change: ProtectionChange) -> Result<DocumentState> {
        self.call(|reply| Command::ProtectionWritten { change, reply })
    }

    /// The protection the document's file has, `None` if it has none.
    pub fn protection(&self) -> Result<Option<ProtectionInfo>> {
        self.call(|reply| Command::Protection { reply })
    }

    /// What the document declares about itself, as it is now (section 6.10).
    pub fn properties(&self) -> Result<Properties> {
        self.call(|reply| Command::Properties { reply })
    }

    /// The fonts `pages` use, each once (section 6.10). Asked for a few pages at a time,
    /// so that a long document keeps rendering meanwhile.
    pub fn fonts(&self, pages: Range<usize>) -> Result<Vec<UsedFont>> {
        self.call(|reply| Command::Fonts { pages, reply })
    }

    /// Writes a recovery copy to `target` if the document has unsaved changes and
    /// `written` (the revision of the last copy) is not the current revision. The document
    /// and its undo history stay as they were. Documents MuPDF repaired on open are copied
    /// in full instead.
    pub fn write_recovery(&self, target: &Path, written: Option<u64>) -> Result<RecoveryWrite> {
        self.call(|reply| Command::WriteRecovery {
            target: target.to_path_buf(),
            written,
            reply,
        })
    }

    /// Copies `pages` (0-based, in this order, each once) into a new file at `target`, as
    /// the document is now, unsaved changes included ([`merge::extract`] says what comes
    /// along). The document itself is not changed, so this works while it is open for
    /// reading only. `step` is told how far it is and can stop it. The document renders
    /// nothing new meanwhile. Refused: a document whose permissions do not allow copying
    /// its content ([`Error::CopyNotPermitted`]), and the document's own file as target.
    pub fn extract(
        &self,
        pages: Vec<usize>,
        target: &Path,
        step: impl FnMut(ExtractStep) -> bool + Send + 'static,
    ) -> Result<MergeReport> {
        self.call(|reply| Command::Extract {
            pages,
            target: target.to_path_buf(),
            step: Box::new(step),
            reply,
        })
    }

    /// Writes the part of a split by size that starts at page `start` to `target`: the
    /// most pages from there whose file is at most `limit` bytes, or the page alone if
    /// even its file is larger ([`organize::fit_part`], trying `guess` pages first). Each
    /// part tried is made as [`Session::extract`] makes a file, and written in memory to
    /// know its size; the one that fits is the file written. Refused as `extract` refuses.
    pub fn extract_sized(
        &self,
        start: usize,
        limit: u64,
        guess: usize,
        target: &Path,
        step: impl FnMut(ExtractStep) -> bool + Send + 'static,
    ) -> Result<SizedPart> {
        self.call(|reply| Command::ExtractSized {
            start,
            limit,
            guess,
            target: target.to_path_buf(),
            step: Box::new(step),
            reply,
        })
    }

    /// Page `page` drawn whole, MediaBox and all, `width` pixels wide, with its crop
    /// margins now ([`crop::crop_view`]).
    pub fn crop_view(&self, page: usize, width: u32) -> Result<CropView> {
        self.call(|reply| Command::CropView { page, width, reply })
    }

    /// The margins that crop page `page` to what it shows ([`crop::white_margins`]).
    pub fn white_margins(&self, page: usize) -> Result<Option<Margins>> {
        self.call(|reply| Command::WhiteMargins { page, reply })
    }

    /// The images drawn on `pages` (0-based, in order), as the document is now (section
    /// 6.14, [`embedded::page_images`]). Asked for a few pages at a time, so that a long
    /// document keeps rendering meanwhile.
    pub fn page_images(&self, pages: Vec<usize>) -> Result<Vec<PageImage>> {
        self.call(|reply| Command::PageImages { pages, reply })
    }

    /// Image object `num` as a PNG at most `side` pixels a side ([`embedded::thumbnail`]).
    pub fn image_thumbnail(&self, num: i32, side: u32) -> Result<Vec<u8>> {
        self.call(|reply| Command::ImageThumbnail { num, side, reply })
    }

    /// Writes the images `files` name ([`embedded::write_images`]), telling `progress`
    /// (done, total) as it goes; stopped once `stop` is set. The document renders nothing
    /// new meanwhile.
    pub fn write_images(
        &self,
        files: Vec<ImageFile>,
        stop: Arc<AtomicBool>,
        progress: impl FnMut(usize, usize) + Send + 'static,
    ) -> Result<Written> {
        self.call(|reply| Command::WriteImages {
            files,
            stop,
            progress: Box::new(progress),
            reply,
        })
    }

    /// Discards the in-memory document and opens the file again (after it changed on
    /// disk).
    pub fn reload(&self) -> Result<DocumentInfo> {
        self.call(|reply| Command::Reload {
            password: None,
            reply,
        })
    }

    /// [`Session::reload`] for a file whose protection changed (Protect, section 6.9): it
    /// opens with `password` from now on.
    pub fn reload_with(&self, password: Option<String>) -> Result<DocumentInfo> {
        self.call(|reply| Command::Reload {
            password: Some(password),
            reply,
        })
    }

    pub fn close(&self) {
        // The actor may already be gone; nothing to do then.
        let _ = self.tx.send(Command::Close);
    }
}

/// What a cached display list shows: a part of a page, without the annotations with these
/// object numbers.
type ListKey = (usize, Vec<u32>, Part);

/// Display lists kept per document. Small: a display list for a scanned page holds a
/// reference to its decoded image.
const DISPLAY_LIST_CACHE: usize = 24;

/// Where an actor's document comes from.
struct Origin {
    /// The file MuPDF reads.
    file: PathBuf,
    /// The file the document belongs to (saved to).
    path: PathBuf,
    password: Option<String>,
    /// The document differs from what `path` holds from the start: `file` is a recovery
    /// copy of `path`, or a working copy of a document not saved under a name yet.
    restored: bool,
    options: OpenOptions,
}

struct Actor {
    doc: PdfDocument,
    /// The file the document belongs to: where it is saved.
    path: PathBuf,
    /// The file MuPDF reads: `path`, or a recovery copy of it after a restore.
    file: PathBuf,
    /// The password that opened the document in memory: what authenticates it again
    /// (its protection read) and what opens a copy written with its encryption.
    password: Option<String>,
    /// The password `path` opens with when it is not `password`: a save wrote a new
    /// protection but could not open the file again, so the document in memory still has
    /// the old one. The next reload opens the file with it.
    file_password: Option<Option<String>>,
    flags: DocumentFlags,
    /// Open for reading only: operations are refused and nothing but what the file
    /// already holds is written.
    read_only: bool,
    /// What the document's signatures allow to change (section 6.17).
    limits: EditLimits,
    /// The user chose to make changes the signatures don't allow.
    breaks_signatures: bool,
    pages: Vec<PageSize>,
    /// Each page's object number: what tells a page from another when their order changes.
    page_ids: Vec<i32>,
    labels: Option<PageLabels>,
    /// The outline as the document has it, kept up to date after each change as far as
    /// the change can have touched it ([`Actor::refresh_outline`]).
    outline: Outline,
    /// The outline was written without being read again (the bookmarks' expanded states,
    /// for a save that then failed), so the next change reads all of it.
    outline_stale: bool,
    /// Every page's annotations as last read (index = page).
    annotations: Vec<Vec<AnnotationInfo>>,
    /// Bookmarks expanded or collapsed in the panel since the last save (id to open).
    open_states: HashMap<u32, bool>,
    /// Revision of the content at each journal position (index 0: as opened or saved).
    history: Vec<u64>,
    /// Whether the step that led to each journal position may have broken a PDF/A claim
    /// (index 0: the changes a restored document came with, which are not known).
    breaks_pdfa: Vec<bool>,
    /// What the step that led to each journal position can have done to the bookmarks
    /// (index 0 stands for no step). A position the session did not make counts as
    /// anything.
    effects: Vec<OutlineEffect>,
    /// The journal position from which on no destination in the document is written with
    /// a page number, once a move or a deletion has gone through them all (`pages.rs`);
    /// moves skip that while it holds. Undoing to before it forgets it.
    by_reference_since: Option<usize>,
    /// The journal position from which on Fill & Sign items go into `/excludedFields`: a
    /// signature was placed in the step that led to it, since the document was opened or
    /// saved, as Acrobat does (`fillsign::seal`). A step made after undoing to before it
    /// forgets it.
    fill_sign_sealed_since: Option<usize>,
    position: usize,
    saved_revision: u64,
    next_revision: u64,
    lists: VecDeque<(ListKey, Arc<DisplayList>)>,
    /// Set when a save succeeded but the saved file could not be reopened: the in-memory
    /// document no longer matches the file, so only a full save is safe.
    needs_full_save: bool,
    /// The protection the next save writes in place of the file's (section 6.9).
    protection: Option<ProtectionChange>,
    /// The page last shown, whose close action runs when another is shown (form scripts).
    shown_page: Option<usize>,
}

fn actor(origin: Origin, rx: Receiver<Command>, ready: SyncSender<Result<DocumentInfo>>) {
    let start = Instant::now();
    let mut actor = match Actor::open(origin) {
        Ok(actor) => actor,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    let info = actor.info(start.elapsed());
    if ready.send(Ok(info)).is_err() {
        return;
    }
    while let Ok(command) = rx.recv() {
        match command {
            Command::Info { reply } => {
                let _ = reply.send(Ok(actor.info(Duration::ZERO)));
            }
            Command::Source { reply } => {
                let _ = reply.send(Ok((actor.file.clone(), actor.password.clone())));
            }
            Command::DisplayList {
                page,
                hidden,
                part,
                cache,
                reply,
            } => {
                let _ = reply.send(actor.display_list(page, hidden, part, cache));
            }
            Command::Apply { op, reply } => {
                let _ = reply.send(actor.apply(&op));
            }
            Command::PrintFacts { reply } => {
                let _ = reply.send(Ok(PrintFacts {
                    pages: actor.pages.clone(),
                    printing: actor.flags.printing,
                }));
            }
            Command::Undo { reply } => {
                let _ = reply.send(actor.step(false));
            }
            Command::Redo { reply } => {
                let _ = reply.send(actor.step(true));
            }
            Command::SetBookmarkOpen { id, open, reply } => {
                actor.set_bookmark_open(id, open);
                let _ = reply.send(Ok(()));
            }
            Command::EnableEditing { reply } => {
                actor.read_only = false;
                actor.breaks_signatures |= actor.limits.permission == Some(1);
                let _ = reply.send(Ok(()));
            }
            Command::BreakSignatures { reply } => {
                actor.breaks_signatures = true;
                let _ = reply.send(Ok(()));
            }
            Command::CheckLimits { op, reply } => {
                let _ = reply.send(actor.check_limits(&op));
            }
            Command::CheckSigning { place, reply } => {
                let _ = reply.send(actor.check_signing(place));
            }
            Command::SetScripts { host, reply } => {
                let _ = reply.send(actor.set_scripts(host));
            }
            Command::PageShown { page, reply } => {
                let _ = reply.send(actor.page_shown(page));
            }
            Command::ScanAnnotations { reply } => {
                let _ = reply.send(repair::scan(&actor.doc));
            }
            Command::Links { page, reply } => {
                let links = links::page_links(&actor.doc, page);
                let _ = reply.send(links.map(|links| (links, actor.revision())));
            }
            Command::Fields { page, reply } => {
                let fields = forms::page_fields(&actor.doc, page);
                let _ = reply.send(fields.map(|fields| (fields, actor.revision())));
            }
            Command::FormDesign { reply } => {
                let design = forms::design::form_design(&actor.doc);
                let _ = reply.send(design.map(|d| (d, actor.revision())));
            }
            Command::FillSignItems { reply } => {
                let items = crate::fillsign::items(&actor.doc);
                let _ = reply.send(items.map(|items| (items, actor.revision())));
            }
            Command::CopyFillSign { items, reply } => {
                let _ = reply.send(crate::fillsign::copy_items(&actor.doc, &items));
            }
            Command::FormValues { reply } => {
                let _ = reply.send(forms::data::read_values(&actor.doc));
            }
            Command::FlattenCount { reply } => {
                let _ = reply.send(crate::flatten::count(&actor.doc));
            }
            Command::FlattenCopy {
                target,
                annotations,
                reply,
            } => {
                let _ = reply.send(actor.flatten_copy(&target, annotations));
            }
            Command::Presentation { reply } => {
                let pages = presentation::page_presentation(&actor.doc);
                let _ = reply.send(pages.map(|pages| (pages, actor.revision())));
            }
            Command::Save {
                kind,
                target,
                reply,
            } => {
                let _ = reply.send(actor.save(kind, target));
            }
            Command::Sign {
                identity,
                request,
                target,
                reply,
            } => {
                let _ = reply.send(actor.sign(&identity, &request, target));
            }
            Command::SetProtection { change, reply } => {
                let _ = reply.send(actor.set_protection(change));
            }
            Command::ProtectionWritten { change, reply } => {
                let _ = reply.send(actor.protection_written(change));
            }
            Command::Protection { reply } => {
                let password = actor.password.clone();
                let _ = reply.send(protection::read(&mut actor.doc, password.as_deref()));
            }
            Command::Properties { reply } => {
                let _ = reply.send(properties::read(&actor.doc));
            }
            Command::Fonts { pages, reply } => {
                let end = pages.end.min(actor.pages.len());
                let _ = reply.send(properties::fonts(&actor.doc, pages.start.min(end)..end));
            }
            Command::WriteRecovery {
                target,
                written,
                reply,
            } => {
                let _ = reply.send(actor.write_recovery(&target, written));
            }
            Command::Extract {
                pages,
                target,
                mut step,
                reply,
            } => {
                let _ = reply.send(actor.extract(&pages, &target, &mut *step));
            }
            Command::ExtractSized {
                start,
                limit,
                guess,
                target,
                mut step,
                reply,
            } => {
                let _ = reply.send(actor.extract_sized(start, limit, guess, &target, &mut *step));
            }
            Command::CropView { page, width, reply } => {
                let result = match page < actor.pages.len() {
                    true => crop::crop_view(&actor.doc, page, width),
                    false => Err(Error::PageOutOfRange(page)),
                };
                let _ = reply.send(result);
            }
            Command::WhiteMargins { page, reply } => {
                let result = match page < actor.pages.len() {
                    true => crop::white_margins(&actor.doc, page),
                    false => Err(Error::PageOutOfRange(page)),
                };
                let _ = reply.send(result);
            }
            Command::PageImages { pages, reply } => {
                let count = actor.pages.len();
                let result = match pages.iter().find(|&&p| p >= count) {
                    Some(&p) => Err(Error::PageOutOfRange(p)),
                    None => embedded::page_images(&actor.doc, &pages),
                };
                let _ = reply.send(result);
            }
            Command::ImageThumbnail { num, side, reply } => {
                let _ = reply.send(embedded::thumbnail(&actor.doc, num, side));
            }
            Command::WriteImages {
                files,
                stop,
                mut progress,
                reply,
            } => {
                let _ = reply.send(embedded::write_images(
                    &actor.doc,
                    &files,
                    &stop,
                    &mut *progress,
                ));
            }
            Command::Reload { password, reply } => {
                let start = Instant::now();
                let _ = reply.send(actor.reload(password).map(|()| actor.info(start.elapsed())));
            }
            Command::Close => break,
        }
    }
    // MuPDF doesn't let go of the scripts' host when it drops the document.
    forms::script::stop(&mut actor.doc);
}

/// Opens a document through the share-delete stream and unlocks it if needed.
fn load(path: &Path, password: Option<&str>) -> Result<PdfDocument> {
    let mut doc = open_pdf_shared(path)?;
    if doc.needs_password()? {
        let Some(password) = password else {
            return Err(Error::PasswordRequired);
        };
        if !doc.authenticate(password)? {
            return Err(Error::WrongPassword);
        }
    }
    repair_if_without_pages(&mut doc)?;
    Journal::new(&mut doc).enable()?;
    Ok(doc)
}

/// A file can have a cross-reference table that MuPDF reads without an error but that
/// leads nowhere: its last section names itself as the previous one (Lectrix wrote such
/// files up to version 1.0.0, when saving again after a save that failed), so that section is read alone
/// and the catalog is not found. MuPDF repairs a table it cannot read; this one it reads,
/// and the document has no pages. Then the table is rebuilt from the objects in the file,
/// which brings back everything in it; the document counts as repaired, so its next save
/// is a full one (section 5.4). A file that still has no pages cannot be shown.
pub fn repair_if_without_pages(doc: &mut PdfDocument) -> Result<()> {
    let has_pages = |doc: &PdfDocument| matches!(doc.page_count(), Ok(n) if n > 0);
    if has_pages(doc) {
        return Ok(());
    }
    if !crate::ffi::was_repaired(doc)? {
        // If the repair fails too, the file has no pages either way.
        let _ = crate::ffi::repair(doc);
    }
    if has_pages(doc) {
        Ok(())
    } else {
        Err(Error::NotPdf)
    }
}

impl Actor {
    fn open(origin: Origin) -> Result<Actor> {
        let Origin {
            file,
            path,
            password,
            restored,
            options,
        } = origin;
        let doc = load(&file, password.as_deref())?;
        let flags = read_flags(&doc)?;
        let limits = EditLimits::read(&doc)?;
        // What a restored document was changed by, the user had agreed to.
        let breaks_signatures = restored && limits.permission == Some(1);
        let read_only = options.read_only
            || options.pdfa_read_only && flags.pdfa.is_some() && !restored
            || limits.permission == Some(1) && !breaks_signatures;
        let pages = page_sizes(&doc)?;
        let page_ids = page_ids(&doc)?;
        let labels = page_labels(&doc, pages.len())?;
        let outline = outline::read_bookmarks(&doc)?;
        let annotations = read_annotations(&doc)?;
        // A restored document differs from its file until it is saved. The file's revision
        // (0) is at no journal position, so undoing back to the restore leaves it dirty.
        let (history, next_revision) = if restored { (vec![1], 2) } else { (vec![0], 1) };
        Ok(Actor {
            doc,
            path,
            file,
            password,
            file_password: None,
            flags,
            read_only,
            limits,
            breaks_signatures,
            pages,
            page_ids,
            labels,
            outline,
            outline_stale: false,
            annotations,
            open_states: HashMap::new(),
            history,
            breaks_pdfa: vec![restored],
            effects: vec![OutlineEffect::Any],
            by_reference_since: None,
            fill_sign_sealed_since: None,
            position: 0,
            saved_revision: 0,
            next_revision,
            lists: VecDeque::new(),
            needs_full_save: false,
            protection: None,
            shown_page: None,
        })
    }

    fn revision(&self) -> u64 {
        // `position` is always a valid index: it moves only within `history`.
        self.history.get(self.position).copied().unwrap_or(0)
    }

    fn state(&mut self) -> DocumentState {
        let journal = Journal::new(&mut self.doc).state().ok();
        let revision = self.revision();
        DocumentState {
            revision,
            dirty: revision != self.saved_revision || self.protection.is_some(),
            undo_name: journal.as_ref().and_then(|j| j.undo_name.clone()),
            redo_name: journal.and_then(|j| j.redo_name),
            protection: self.protection.as_ref().map(ProtectionChange::pending),
        }
    }

    fn set_protection(&mut self, change: Option<ProtectionChange>) -> Result<DocumentState> {
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        if let Some(ProtectionChange::Set(settings)) = &change {
            settings.validate()?;
        }
        self.protection = match change {
            Some(ProtectionChange::Remove) if !self.flags.encrypted => None,
            change => change,
        };
        Ok(self.state())
    }

    fn protection_written(&mut self, change: ProtectionChange) -> Result<DocumentState> {
        self.file_password = Some(match &change {
            ProtectionChange::Remove => None,
            ProtectionChange::Set(settings) => settings.reopen_password().map(str::to_owned),
        });
        self.set_protection(Some(change))
    }

    fn info(&mut self, open_time: Duration) -> DocumentInfo {
        DocumentInfo {
            path: self.path.clone(),
            pages: self.pages.clone(),
            labels: self.labels.clone(),
            flags: self.flags,
            read_only: self.read_only,
            // A value that can't be read counts as none: it only picks the first view.
            page_layout: read_page_layout(&self.doc).ok().flatten(),
            state: self.state(),
            outline: self.outline_view(),
            annotations: self.annotations.clone(),
            open_time,
            // One that can't be read counts as none: it only shows a banner.
            xfa: forms::xfa::xfa_form(&self.doc).unwrap_or_default(),
            has_form: forms::has_fields(&self.doc).unwrap_or(false),
            page_scripts: forms::has_fields(&self.doc).unwrap_or(false)
                && forms::script::has_page_actions(&self.doc).unwrap_or(false),
        }
    }

    /// The outline with the panel's expanded states.
    fn outline_view(&self) -> Outline {
        self.outline.clone().with_open_states(&self.open_states)
    }

    fn set_bookmark_open(&mut self, id: u32, open: bool) {
        let mut stored = None;
        self.outline.for_each(|b| {
            if b.id == id {
                stored = Some(b.open);
            }
        });
        match stored {
            Some(s) if s == open => {
                self.open_states.remove(&id);
            }
            Some(_) => {
                self.open_states.insert(id, open);
            }
            None => {}
        }
    }

    /// Forgets panel states of bookmarks that are gone or already stored that way.
    fn prune_open_states(&mut self) {
        let mut stored = HashMap::new();
        self.outline.for_each(|b| {
            stored.insert(b.id, b.open);
        });
        self.open_states
            .retain(|id, open| stored.get(id).is_some_and(|s| s != open));
    }

    /// Writes the panel's expanded states into the outline, as an unnamed journal change so
    /// they are not an undo step of their own. Skipped where writing them would be an edit
    /// the user did not ask for: a signed document (no signature allows the bookmarks to
    /// change), one whose permissions do not allow outline changes, or one open for reading
    /// only (they wait until editing is enabled).
    fn write_open_states(&mut self) -> Result<()> {
        if self.open_states.is_empty()
            || self.read_only
            || !self.flags.can_assemble
            || self.flags.signed
        {
            return Ok(());
        }
        let states: Vec<(u32, bool)> = self.open_states.iter().map(|(&k, &v)| (k, v)).collect();
        Journal::new(&mut self.doc).begin_implicit()?;
        match outline::edit::set_open(&mut self.doc, &states) {
            Ok(_) => self.doc.end_operation()?,
            Err(e) => {
                self.doc.abandon_operation()?;
                return Err(e);
            }
        }
        Ok(())
    }

    fn display_list(
        &mut self,
        page: usize,
        hidden: Vec<u32>,
        part: Part,
        cache: bool,
    ) -> Result<(Arc<DisplayList>, u64)> {
        let revision = self.revision();
        let key = (page, hidden, part);
        if let Some(i) = self.lists.iter().position(|(k, _)| *k == key) {
            // Move to the back (most recently used).
            if let Some(entry) = self.lists.remove(i) {
                let list = entry.1.clone();
                self.lists.push_back(entry);
                return Ok((list, revision));
            }
        }
        let list = Arc::new(match part {
            Part::Whole => render::display_list_hiding(&self.doc, page, &key.1)?,
            _ => render::display_list_part(&self.doc, page, &key.1, part)?,
        });
        if cache {
            if self.lists.len() >= DISPLAY_LIST_CACHE {
                self.lists.pop_front();
            }
            self.lists.push_back((key, list.clone()));
        }
        Ok((list, revision))
    }

    /// Reads what the signatures allow again, after the file was written or read anew. A
    /// document nobody may change is for reading only, unless the user chose to break that; one
    /// that was for reading only stays so while its file claims PDF/A.
    fn refresh_limits(&mut self) -> Result<()> {
        self.limits = EditLimits::read(&self.doc)?;
        self.read_only = self.read_only && self.flags.pdfa.is_some()
            || self.limits.permission == Some(1) && !self.breaks_signatures;
        Ok(())
    }

    fn check_signing(&self, place: signature::write::Place) -> Result<()> {
        if self.breaks_signatures {
            return Ok(());
        }
        self.limits.check(place.change())
    }

    fn check_limits(&self, op: &Operation) -> Result<()> {
        if self.breaks_signatures || self.limits.is_empty() {
            return Ok(());
        }
        self.limits.check(op.change_kind())?;
        if let Operation::SetFieldValue { page, id, .. } = op {
            let widget = forms::design::find_widget(&self.doc, *page, *id)?;
            self.limits.check_field(&forms::full_name(&widget)?)?;
        }
        Ok(())
    }

    fn apply(&mut self, op: &Operation) -> Result<DocumentChange> {
        op.validate(self.pages.len())?;
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        if (!self.flags.can_assemble && op.needs_assemble())
            || (!self.flags.can_annotate && op.needs_annotate())
            || (!self.flags.can_fill_forms && op.needs_fill())
        {
            return Err(Error::NotPermitted);
        }
        self.check_limits(op)?;
        // Scripts and calculations can change fields the user didn't.
        let fields = if !self.breaks_signatures && !self.limits.is_empty() && op.needs_fill() {
            Some(limits::Fields::read(&self.doc)?)
        } else {
            None
        };
        let before = Journal::new(&mut self.doc).state()?.current;
        let name = op.step_name(&self.doc);
        self.doc.begin_operation(&name)?;
        let sealed = self
            .fill_sign_sealed_since
            .is_some_and(|since| self.position >= since);
        let applied = op
            .apply(&mut self.doc, self.by_reference_since.is_some(), sealed)
            .and_then(|applied| {
                if let Some(fields) = &fields {
                    fields.check(&self.doc, &self.limits)?;
                }
                Ok(applied)
            });
        let applied = match applied {
            Ok(applied) => {
                self.doc.end_operation()?;
                applied
            }
            Err(e) => {
                self.doc.abandon_operation()?;
                return Err(e);
            }
        };
        let mut change = self.record(
            before,
            op.outline_effect(),
            op.may_break_pdfa(),
            applied.numbered_dests,
        )?;
        change.created = applied.created;
        change.merge_report = applied.report;
        change.repairs = applied.repairs;
        change.deleted = applied.deleted;
        change.xfa_removed = applied.xfa_removed;
        change.created_widgets = applied.created_widgets;
        change.form_import = applied.form_import;
        if applied.fill_sign_sealed {
            self.fill_sign_sealed_since.get_or_insert(self.position);
        }
        Ok(change)
    }

    /// Records the journal step a change just made, if it made one (it started at journal
    /// position `before`), and reports what changed.
    fn record(
        &mut self,
        before: usize,
        effect: OutlineEffect,
        may_break_pdfa: bool,
        numbered_dests: NumberedDests,
    ) -> Result<DocumentChange> {
        let after = Journal::new(&mut self.doc).state()?.current;
        // After steps the session did not make, the outline it holds may not be the
        // document's.
        let mut effect = if before < self.effects.len() {
            effect
        } else {
            OutlineEffect::Any
        };
        if after != before {
            let revision = self.next_revision;
            self.next_revision += 1;
            self.history.truncate(before + 1);
            self.history.resize(after + 1, revision);
            self.breaks_pdfa.truncate(before + 1);
            self.breaks_pdfa.resize(after + 1, may_break_pdfa);
            // One operation is one step; any others between are not known.
            if after != before + 1 {
                effect = OutlineEffect::Any;
            }
            self.effects.truncate(before + 1);
            self.effects.resize(after, OutlineEffect::Any);
            self.effects.push(effect);
            self.position = after;
            // The steps that were undone are gone, a signature placed in them too.
            if self
                .fill_sign_sealed_since
                .is_some_and(|since| since > before)
            {
                self.fill_sign_sealed_since = None;
            }
            match numbered_dests {
                NumberedDests::AsBefore => {}
                NumberedDests::NoneBefore => {
                    self.by_reference_since.get_or_insert(before);
                }
                NumberedDests::NoneNow => {
                    self.by_reference_since.get_or_insert(after);
                }
                NumberedDests::Unknown => self.by_reference_since = None,
            }
        }
        self.changed(effect)
    }

    /// Runs form scripts the user didn't start with an edit (the document-level scripts as
    /// scripts are turned on, pages' open and close actions) as one journal step, "Form
    /// script", and reports what changed if they changed anything. Their changes are kept
    /// only where an edit could be: not in a document open for reading only, signed, or
    /// whose permissions don't allow filling in its form (ADR 0039).
    fn run_scripts(
        &mut self,
        run: impl FnOnce(&mut PdfDocument) -> Result<()>,
    ) -> Result<Option<DocumentChange>> {
        let keep = !self.read_only && self.flags.can_fill_forms && !self.flags.signed;
        let before = Journal::new(&mut self.doc).state()?.current;
        self.doc.begin_operation("Form script")?;
        let result = run(&mut self.doc);
        if result.is_ok() && keep {
            self.doc.end_operation()?;
        } else {
            self.doc.abandon_operation()?;
        }
        result?;
        if Journal::new(&mut self.doc).state()?.current == before {
            return Ok(None);
        }
        self.record(before, OutlineEffect::None, true, NumberedDests::AsBefore)
            .map(Some)
    }

    fn set_scripts(&mut self, host: Option<Arc<dyn ScriptHost>>) -> Result<Option<DocumentChange>> {
        // A new host for scripts already on (the document's tab moved to another window)
        // leaves them as they are; scripts turned on anew run the shown page's open
        // action when they are told which page that is.
        if host.is_none() || !forms::script::scripts_on(&self.doc) {
            self.shown_page = None;
        }
        self.run_scripts(|doc| forms::script::start(doc, host))
    }

    fn page_shown(&mut self, page: usize) -> Result<Option<DocumentChange>> {
        if page >= self.pages.len() {
            return Err(Error::PageOutOfRange(page));
        }
        let previous = self.shown_page.replace(page);
        if previous == Some(page) || !forms::script::scripts_on(&self.doc) {
            return Ok(None);
        }
        self.run_scripts(|doc| {
            if let Some(p) = previous {
                forms::script::page_event(doc, p, false)?;
            }
            forms::script::page_event(doc, page, true)
        })
    }

    /// Undo (`forward: false`) or redo.
    fn step(&mut self, forward: bool) -> Result<DocumentChange> {
        let mut journal = Journal::new(&mut self.doc);
        let state = journal.state()?;
        let from = state.current;
        if forward {
            if state.current >= state.steps {
                return Err(Error::NothingToRedo);
            }
            journal.redo()?;
        } else {
            if state.current == 0 {
                return Err(Error::NothingToUndo);
            }
            journal.undo()?;
        }
        let current = journal.state()?.current;
        if current >= self.history.len() {
            // The journal knows steps we have not seen (should not happen): give them a
            // fresh revision so nothing stale is reused.
            let revision = self.next_revision;
            self.next_revision += 1;
            self.history.resize(current + 1, revision);
        }
        // What an unseen step did is not known.
        if current >= self.breaks_pdfa.len() {
            self.breaks_pdfa.resize(current + 1, true);
        }
        self.position = current;
        if self.by_reference_since.is_some_and(|since| current < since) {
            self.by_reference_since = None;
        }
        // The steps undone or redone are the ones that led to the positions between.
        let effect = (from.min(current) + 1..=from.max(current))
            .map(|p| self.effects.get(p).copied().unwrap_or(OutlineEffect::Any))
            .fold(OutlineEffect::None, OutlineEffect::and);
        self.changed(effect)
    }

    /// Re-reads page geometry, labels and annotations after a change, and the bookmarks
    /// as far as `effect` says the change can have touched them, and reports the
    /// differences.
    fn changed(&mut self, effect: OutlineEffect) -> Result<DocumentChange> {
        self.lists.clear();
        let pages = page_sizes(&self.doc)?;
        let changed_pages: Vec<(usize, PageSize)> = pages
            .iter()
            .enumerate()
            .filter(|(i, p)| self.pages.get(*i) != Some(p))
            .map(|(i, p)| (i, *p))
            .collect();
        self.pages = pages;
        let page_ids = page_ids(&self.doc)?;
        let page_map = (page_ids != self.page_ids).then(|| {
            let before: HashMap<i32, usize> = self
                .page_ids
                .iter()
                .enumerate()
                .map(|(i, &id)| (id, i))
                .collect();
            page_ids.iter().map(|id| before.get(id).copied()).collect()
        });
        self.page_ids = page_ids;
        let labels = page_labels(&self.doc, self.pages.len())?;
        let labels = if labels != self.labels {
            self.labels = labels.clone();
            Some(labels)
        } else {
            None
        };
        let outline = self.refresh_outline(effect, page_map.as_deref(), &changed_pages)?;
        let annotations = self.reread_annotations()?;
        Ok(DocumentChange {
            state: self.state(),
            changed_pages,
            labels,
            outline,
            created: None,
            page_count: self.pages.len(),
            merge_report: None,
            annotations,
            repairs: None,
            page_map,
            deleted: None,
            xfa_removed: false,
            created_widgets: Vec::new(),
            form_import: None,
        })
    }

    /// Brings the bookmarks up to date after a change, and returns them if they differ.
    /// Reading the whole outline takes a tenth of a second in a file with thousands of
    /// bookmarks, so that is done only after a step that can have changed anything in it.
    /// After pages changed places, the bookmarks take their pages' new numbers from
    /// `page_map` (the destinations in the file name the pages themselves, `pages.rs`).
    /// After pages were turned, the bookmarks that lead to `changed_pages` are read again.
    fn refresh_outline(
        &mut self,
        effect: OutlineEffect,
        page_map: Option<&[Option<usize>]>,
        changed_pages: &[(usize, PageSize)],
    ) -> Result<Option<Outline>> {
        // A damaged outline is shown as far as it can be read, and never edited: it does
        // not follow its pages, and its items may not be objects of their own.
        if self.outline.damaged || self.outline_stale {
            return self.reread_outline();
        }
        let changed = match (effect, page_map) {
            (OutlineEffect::None, _) | (OutlineEffect::PageOrder, None) => false,
            (OutlineEffect::PageOrder, Some(map)) => {
                let mut now = Vec::new();
                for (to, from) in map.iter().enumerate() {
                    if let Some(from) = *from {
                        if now.len() <= from {
                            now.resize(from + 1, None);
                        }
                        now[from] = Some(to);
                    }
                }
                let mut outline = self.outline.clone();
                match outline.follow_pages(&now) {
                    Some(true) => {
                        self.outline = outline;
                        true
                    }
                    Some(false) => false,
                    // A page that is gone: not what moving pages does.
                    None => return self.reread_outline(),
                }
            }
            (OutlineEffect::PageGeometry, None) => {
                let pages: HashSet<usize> = changed_pages.iter().map(|(page, _)| *page).collect();
                !pages.is_empty() && self.outline.refresh_on_pages(&self.doc, &pages)?
            }
            (OutlineEffect::PageGeometry, Some(_)) | (OutlineEffect::Any, _) => {
                return self.reread_outline();
            }
        };
        Ok(changed.then(|| self.outline_view()))
    }

    /// Reads the whole outline again, and returns the bookmarks if they differ.
    fn reread_outline(&mut self) -> Result<Option<Outline>> {
        let outline = outline::read_bookmarks(&self.doc)?;
        self.outline_stale = false;
        if outline == self.outline {
            return Ok(None);
        }
        self.outline = outline;
        self.prune_open_states();
        Ok(Some(self.outline_view()))
    }

    /// Reads every page's annotations again and returns the pages whose list differs from
    /// the last read (including pages that are new or now empty).
    fn reread_annotations(&mut self) -> Result<Vec<(usize, Vec<AnnotationInfo>)>> {
        let now = read_annotations(&self.doc)?;
        let changed = now
            .iter()
            .enumerate()
            .filter(|(i, a)| self.annotations.get(*i) != Some(*a))
            .map(|(i, a)| (i, a.clone()))
            .collect();
        self.annotations = now;
        Ok(changed)
    }

    fn save(&mut self, kind: SaveKind, target: Option<PathBuf>) -> Result<SaveResult> {
        let target = target.unwrap_or_else(|| self.path.clone());
        self.save_signed(kind, target, None).map(|(saved, _)| saved)
    }

    fn sign(
        &mut self,
        identity: &SigningIdentity,
        request: &signature::write::Request,
        target: PathBuf,
    ) -> Result<SignResult> {
        request.validate()?;
        if self.read_only {
            return Err(Error::ReadOnly);
        }
        // Signing a field that is there is filling it in; a new field is a new annotation.
        let permitted = match request.place {
            signature::write::Place::Field { .. } => self.flags.can_fill_forms,
            _ => self.flags.can_annotate,
        };
        if !permitted {
            return Err(Error::NotPermitted);
        }
        if !request.anyway {
            self.check_signing(request.place)?;
        }
        let (save, signed) =
            self.save_signed(SaveKind::Incremental, target, Some((identity, request)))?;
        let signed = signed.ok_or(Error::FieldNotToSign)?;
        Ok(SignResult {
            save,
            field: signed.field,
            xfa_removed: signed.xfa_removed,
        })
    }

    /// Writes the document as `kind` says to a file beside `target`, and that file with a
    /// signature as `target`; a document with nothing to save is signed from its own file.
    fn write_signed(
        &self,
        kind: SaveKind,
        target: &Path,
        encrypt: Encrypt<'_>,
        (identity, request): (&SigningIdentity, &signature::write::Request),
    ) -> Result<(SaveOutcome, Signed)> {
        let sign = |source: &Path, password: Option<&str>| {
            signature::write::sign_file(source, password, identity, request, target)
        };
        if kind == SaveKind::Incremental
            && self.doc.can_be_saved_incrementally()
            && !crate::ffi::has_unsaved_changes(&self.doc)?
        {
            let signed = sign(&self.file, self.password.as_deref())?;
            return Ok((signed.save, signed));
        }
        let password = match &encrypt {
            Encrypt::Keep => self.password.clone(),
            Encrypt::Remove => None,
            Encrypt::Set(settings) => settings.reopen_password().map(str::to_owned),
        };
        let staging = crate::save::temp_path_for(target)?;
        let result = save_atomic_encrypted(
            &self.doc,
            kind,
            Some(&self.file),
            &staging,
            encrypt,
            &mut || Ok(()),
        )
        .and_then(|outcome| Ok((outcome, sign(&staging, password.as_deref())?)));
        // Best effort: it may not exist if writing failed early.
        let _ = std::fs::remove_file(&staging);
        result
    }

    /// [`Self::save`], and [`Self::sign`] with a signature.
    fn save_signed(
        &mut self,
        kind: SaveKind,
        target: PathBuf,
        sign: Option<(&SigningIdentity, &signature::write::Request)>,
    ) -> Result<(SaveResult, Option<Signed>)> {
        let protection = self.protection.clone();
        // A signed document is always saved incrementally (section 5.4), so the original
        // signed bytes stay intact; unless its protection changes, which can only be
        // written whole (the user was warned).
        let kind = if protection.is_some() {
            if kind == SaveKind::Optimized {
                SaveKind::Optimized
            } else {
                SaveKind::Full
            }
        } else if self.needs_full_save && kind == SaveKind::Incremental {
            SaveKind::Full
        } else if self.flags.signed {
            SaveKind::Incremental
        } else {
            kind
        };
        let encrypt = match &protection {
            None => Encrypt::Keep,
            Some(ProtectionChange::Remove) => Encrypt::Remove,
            Some(ProtectionChange::Set(settings)) => Encrypt::Set(settings),
        };
        // Until the saved file is read back, the outline held is not the one written.
        self.outline_stale |= !self.open_states.is_empty();
        self.write_open_states()?;
        let breaks = sign.is_some_and(|(_, request)| {
            request.visible() || !self.flags.pdfa.is_some_and(signature::write::keeps_claim)
        });
        let claim = self.remove_broken_pdfa_claim(breaks)?;
        let mut signed = None;
        let saved = if let Some(sign) = sign {
            self.write_signed(kind, &target, encrypt, sign)
                .map(|(outcome, done)| {
                    signed = Some(done);
                    outcome
                })
        } else if kind == SaveKind::Optimized {
            self.save_optimized(&target, encrypt)
        } else {
            save_atomic_encrypted(
                &self.doc,
                kind,
                Some(&self.file),
                &target,
                encrypt,
                &mut || Ok(()),
            )
        };
        let outcome = match saved {
            Ok(outcome) => outcome,
            Err(e) => {
                // Nothing was written: the document in memory claims again what its file
                // does (best effort; the next save would take the claim out again).
                if let Some(claim) = &claim {
                    let _ = self
                        .rewrite_metadata(|doc| docinfo::restore_metadata(doc, &claim.metadata));
                }
                return Err(e);
            }
        };
        let pdfa_removed = claim.map(|claim| claim.level);
        // The file is written with its new protection: it opens with the new password.
        let password = protection.as_ref().map(|change| match change {
            ProtectionChange::Remove => None,
            ProtectionChange::Set(settings) => settings.reopen_password().map(str::to_owned),
        });
        let reopen = password.clone().unwrap_or_else(|| self.password.clone());
        self.saved_revision = self.revision();
        let mut outline = None;
        let mut annotations = Vec::new();
        // The saved file is now the document's file. Reopen it so later incremental saves
        // append to the right bytes (ADR 0003).
        match load(&target, reopen.as_deref()) {
            Ok(doc) => {
                let mut old = std::mem::replace(&mut self.doc, doc);
                forms::script::hand_over(&mut old, &mut self.doc);
                self.password = reopen;
                self.file_password = None;
                self.file = target.clone();
                self.needs_full_save = false;
                self.protection = None;
                self.flags = read_flags(&self.doc)?;
                self.lists.clear();
                // A signature shows on its page and fills its field: neither is as it was
                // before the save.
                if signed.is_some() {
                    // What it allows holds, whatever was done to those before it.
                    self.breaks_signatures = false;
                    self.saved_revision = self.next_revision;
                    self.next_revision += 1;
                }
                self.history = vec![self.saved_revision];
                self.breaks_pdfa = vec![false];
                self.effects = vec![OutlineEffect::Any];
                // The file holds what the document did: what was known of it still is.
                self.by_reference_since = self.by_reference_since.map(|_| 0);
                self.fill_sign_sealed_since = None;
                self.position = 0;
                // An optimized save numbers the objects anew.
                self.page_ids = page_ids(&self.doc)?;
                outline = self.reread_outline()?;
                annotations = self.reread_annotations()?;
            }
            // The file is saved; keep working on the old in-memory document, which still
            // opens with its old password. A protection change stays waiting: the old
            // document would write its old encryption back.
            Err(_) => {
                if password.is_some() {
                    self.file_password = password.clone();
                }
                self.needs_full_save = true;
                if pdfa_removed.is_some() {
                    self.flags.pdfa = None;
                }
            }
        }
        self.refresh_limits()?;
        self.path = target;
        let saved = SaveResult {
            state: self.state(),
            outcome,
            path: self.path.clone(),
            outline,
            annotations,
            pdfa_removed,
            password,
            flags: self.flags,
            read_only: self.read_only,
        };
        Ok((saved, signed))
    }

    /// Refuses to extract pages of a document whose permissions do not allow copying its
    /// content, or into the document's own file.
    fn check_extract(&self, target: &Path) -> Result<()> {
        if !self.flags.can_copy {
            let name = self.path.file_name().map(|n| n.to_string_lossy());
            return Err(Error::CopyNotPermitted(
                name.unwrap_or_default().into_owned(),
            ));
        }
        let same = |a: &Path| match (std::fs::canonicalize(a), std::fs::canonicalize(target)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if same(&self.path) || same(&self.file) {
            return Err(Error::InvalidArgument(
                "pages are extracted into a new file, not into the document's own".into(),
            ));
        }
        Ok(())
    }

    fn extract_sized(
        &self,
        start: usize,
        limit: u64,
        guess: usize,
        target: &Path,
        step: &mut dyn FnMut(ExtractStep) -> bool,
    ) -> Result<SizedPart> {
        self.check_extract(target)?;
        let fitted = organize::fit_part(start, self.pages.len(), limit, guess, |range| {
            let pages: Vec<usize> = range.collect();
            let (doc, report) = merge::extract(&self.doc, &pages, &mut |done, total| {
                step(ExtractStep::Copying { done, total })
            })?;
            // Written as `extract` writes its file (a plain full save).
            let mut bytes = Vec::new();
            doc.write_to(&mut bytes)?;
            Ok((bytes.len() as u64, (bytes, report)))
        })?;
        if !step(ExtractStep::Writing) || !step(ExtractStep::Replacing) {
            return Err(Error::Cancelled);
        }
        let (bytes, report) = fitted.value;
        crate::save::write_bytes_atomic(target, &bytes)?;
        Ok(SizedPart {
            end: fitted.end,
            size: fitted.size,
            over: fitted.over,
            report,
        })
    }

    fn extract(
        &self,
        pages: &[usize],
        target: &Path,
        step: &mut dyn FnMut(ExtractStep) -> bool,
    ) -> Result<MergeReport> {
        self.check_extract(target)?;
        let (doc, report) = merge::extract(&self.doc, pages, &mut |done, total| {
            step(ExtractStep::Copying { done, total })
        })?;
        if !step(ExtractStep::Writing) {
            return Err(Error::Cancelled);
        }
        // Copied streams keep their compression and nothing is left unreferenced, so a
        // plain full save is enough.
        save_atomic_checked(&doc, SaveKind::Full, None, target, &mut || {
            if step(ExtractStep::Replacing) {
                Ok(())
            } else {
                Err(Error::Cancelled)
            }
        })?;
        Ok(report)
    }

    /// Writes a flattened copy (see [`Session::flatten_copy`]): the document written whole
    /// to a file beside the target and opened from there, so this one stays as it was,
    /// then flattened and written without the objects its fields leave behind.
    fn flatten_copy(&self, target: &Path, annotations: bool) -> Result<FlattenedCopy> {
        let same = |a: &Path| match (std::fs::canonicalize(a), std::fs::canonicalize(target)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if same(&self.path) || same(&self.file) {
            return Err(Error::InvalidArgument(
                "a flattened copy is a new file, not the document's own".into(),
            ));
        }
        let staging = crate::save::temp_path_for(target)?;
        let result = save_atomic(&self.doc, SaveKind::Full, None, &staging).and_then(|_| {
            let mut copy = load(&staging, self.password.as_deref())?;
            copy.begin_operation("Flatten")?;
            let flattened = crate::flatten::flatten(&mut copy, annotations);
            let pdfa_removed = match &flattened {
                Ok(_) if self.flags.pdfa.is_some() => docinfo::remove_pdfa_claim(&mut copy),
                _ => Ok(None),
            };
            copy.end_operation()?;
            let flattened = flattened?;
            let pdfa_removed = pdfa_removed?;
            save_atomic_encrypted(
                &copy,
                SaveKind::Collected,
                None,
                target,
                Encrypt::Keep,
                &mut || Ok(()),
            )?;
            Ok(FlattenedCopy {
                flattened,
                pdfa_removed,
            })
        });
        // Best effort: it may not exist if writing failed early.
        let _ = std::fs::remove_file(&staging);
        result
    }

    /// Takes the PDF/A claim out of the metadata if the changes about to be saved may have
    /// broken it (section 5.4): a file must not say it complies when Lectrix cannot vouch
    /// for what it wrote. Changes that were undone do not count. Like the bookmarks'
    /// expanded states, this is written as an unnamed journal change. Returns what was
    /// removed, with the metadata as it was.
    /// `breaks`: what is written along breaks the claim, whatever was changed.
    fn remove_broken_pdfa_claim(&mut self, breaks: bool) -> Result<Option<RemovedClaim>> {
        // PDF/A forbids encryption, so new protection breaks the claim too.
        let broken = breaks
            || self
                .breaks_pdfa
                .iter()
                .take(self.position + 1)
                .any(|&breaks| breaks)
            || matches!(self.protection, Some(ProtectionChange::Set(_)));
        if self.flags.pdfa.is_none() || !broken {
            return Ok(None);
        }
        let Some(metadata) = docinfo::metadata_bytes(&self.doc) else {
            return Ok(None);
        };
        let level = self.rewrite_metadata(docinfo::remove_pdfa_claim)?;
        Ok(level.map(|level| RemovedClaim { level, metadata }))
    }

    /// Runs `write`, which changes the metadata, as an unnamed journal change.
    fn rewrite_metadata<T>(
        &mut self,
        write: impl FnOnce(&mut PdfDocument) -> Result<T>,
    ) -> Result<T> {
        Journal::new(&mut self.doc).begin_implicit()?;
        match write(&mut self.doc) {
            Ok(value) => {
                self.doc.end_operation()?;
                Ok(value)
            }
            Err(e) => {
                self.doc.abandon_operation()?;
                Err(e)
            }
        }
    }

    /// "Save As (optimized)": garbage collection renumbers and merges the objects of the
    /// document it is given, in memory, whether or not the file it writes is kept. If the
    /// replace then failed, this session went on with a document that no longer matched its
    /// file, and its next incremental save lost changes. So the optimizing is done on a
    /// second document: this one written whole (which changes nothing in it) to a file
    /// beside the target, and opened from there.
    fn save_optimized(&self, target: &Path, encrypt: Encrypt<'_>) -> Result<SaveOutcome> {
        let staging = crate::save::temp_path_for(target)?;
        let result = save_atomic(&self.doc, SaveKind::Full, None, &staging).and_then(|_| {
            let copy = load(&staging, self.password.as_deref())?;
            save_atomic_encrypted(
                &copy,
                SaveKind::Optimized,
                None,
                target,
                encrypt,
                &mut || Ok(()),
            )
        });
        // Best effort: it may not exist if writing failed early.
        let _ = std::fs::remove_file(&staging);
        result
    }

    /// Writes a recovery copy (see [`Session::write_recovery`]).
    fn write_recovery(&mut self, target: &Path, written: Option<u64>) -> Result<RecoveryWrite> {
        let revision = self.revision();
        if revision == self.saved_revision {
            return Ok(RecoveryWrite::Clean);
        }
        if written == Some(revision) {
            return Ok(RecoveryWrite::Unchanged);
        }
        if self.needs_full_save || !self.doc.can_be_saved_incrementally() {
            // A repaired file (or one the in-memory document no longer matches) can only be
            // written whole. A full save leaves the document and its journal as they were:
            // MuPDF records no changes while saving.
            save_atomic(&self.doc, SaveKind::Full, None, target)?;
        } else {
            save_snapshot(&mut self.doc, target)?;
        }
        Ok(RecoveryWrite::Written { revision })
    }

    /// Reads `path` again, with `password` if given (its protection changed), else with the
    /// password it was last written with. Until it opens, the document in memory and its
    /// password stay as they were.
    fn reload(&mut self, password: Option<Option<String>>) -> Result<()> {
        let password = password
            .or_else(|| self.file_password.clone())
            .unwrap_or_else(|| self.password.clone());
        let doc = load(&self.path, password.as_deref())?;
        let mut old = std::mem::replace(&mut self.doc, doc);
        forms::script::hand_over(&mut old, &mut self.doc);
        self.password = password;
        self.file_password = None;
        self.file = self.path.clone();
        self.flags = read_flags(&self.doc)?;
        self.refresh_limits()?;
        self.pages = page_sizes(&self.doc)?;
        self.page_ids = page_ids(&self.doc)?;
        self.labels = page_labels(&self.doc, self.pages.len())?;
        self.outline = outline::read_bookmarks(&self.doc)?;
        self.outline_stale = false;
        self.annotations = read_annotations(&self.doc)?;
        self.open_states.clear();
        self.lists.clear();
        self.needs_full_save = false;
        self.protection = None;

        let revision = self.next_revision;
        self.next_revision += 1;
        self.history = vec![revision];
        self.breaks_pdfa = vec![false];
        self.effects = vec![OutlineEffect::Any];
        self.by_reference_since = None;
        self.fill_sign_sealed_since = None;
        self.position = 0;
        self.saved_revision = revision;
        Ok(())
    }
}

/// A PDF/A claim taken out of a document for a save.
struct RemovedClaim {
    level: PdfA,
    /// The metadata as it was, to put back if the save fails.
    metadata: Vec<u8>,
}

/// Page sizes from the page dictionaries (no content parsing).
fn page_sizes(doc: &PdfDocument) -> Result<Vec<PageSize>> {
    let count = doc.page_count()?;
    let mut pages = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
    for i in 0..count {
        let obj = doc.find_page(i)?;
        let g = PageGeometry::new(&read_page_boxes(&obj)?);
        pages.push(PageSize {
            width: g.width as f32,
            height: g.height as f32,
            rotation: u16::try_from(g.rotation).unwrap_or(0),
        });
    }
    Ok(pages)
}

/// Every page's object number (0 for a page that is not an indirect object, in a damaged
/// file).
fn page_ids(doc: &PdfDocument) -> Result<Vec<i32>> {
    let count = doc.page_count()?;
    let mut ids = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
    for i in 0..count {
        let obj = doc.find_page(i)?;
        ids.push(if obj.is_indirect()? {
            obj.as_indirect()?
        } else {
            0
        });
    }
    Ok(ids)
}

/// The stored label rules and every page's label, or `None` if the document has no labels.
fn page_labels(doc: &PdfDocument, page_count: usize) -> Result<Option<PageLabels>> {
    let rules = labels::read_rules(doc)?;
    if rules.is_empty() {
        return Ok(None);
    }
    let labels = labels::labels_for_pages(&rules, page_count);
    Ok(Some(PageLabels { rules, labels }))
}
