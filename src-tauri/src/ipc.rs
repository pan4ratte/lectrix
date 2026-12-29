//! IPC payloads. TypeScript types are generated from these by ts-rs into
//! `src/lib/ipc/generated/` (run `cargo test -p lectrix`); never write them by hand.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use pdf_core::session as core;

use crate::annotations::{AnnotationEditInput, NewAnnotationInput, PageAnnotations};
use crate::documents::Documents;

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
    /// The page's `/Rotate` (0, 90, 180 or 270); `width` and `height` are after it.
    pub rotation: u16,
}

impl From<core::PageSize> for PageSize {
    fn from(p: core::PageSize) -> Self {
        PageSize {
            width: p.width,
            height: p.height,
            rotation: p.rotation,
        }
    }
}

/// What the document allows and how it is saved (AGENTS.md section 5.4).
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DocumentFlags {
    pub encrypted: bool,
    /// Warn before the first edit: edits show as changes made after signing.
    pub signed: bool,
    /// The file was damaged and repaired on open; the next save is a full save.
    pub repaired: bool,
    /// Pages may be rotated.
    pub can_assemble: bool,
    pub can_annotate: bool,
    /// Form fields may be filled in (section 6.15).
    pub can_fill_forms: bool,
    /// Text may be copied.
    pub can_copy: bool,
    /// What printing the document allows (section 6.12).
    pub printing: PrintPermission,
    /// The PDF/A level the file claims, if any: it then opens for reading only, unless
    /// Settings says otherwise, until the user enables editing. A save that may have
    /// broken the standard takes the claim out of the file.
    pub pdfa: Option<PdfaLevel>,
    /// What the document's certification allows (section 6.17): 1 nothing, and it then
    /// opens for reading only until the user edits it anyway, 2 filling in and signing, 3
    /// comments too; `null` without one.
    pub edit_limit: Option<u8>,
}

/// What printing a document allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PrintPermission {
    NotAllowed,
    /// At low resolution only (150 dpi).
    LowResolution,
    HighResolution,
}

impl From<pdf_core::protection::Printing> for PrintPermission {
    fn from(p: pdf_core::protection::Printing) -> Self {
        use pdf_core::protection::Printing;
        match p {
            Printing::NotAllowed => PrintPermission::NotAllowed,
            Printing::LowResolution => PrintPermission::LowResolution,
            Printing::HighResolution => PrintPermission::HighResolution,
        }
    }
}

/// A PDF/A level as a file's XMP metadata claims it: PDF/A-1b is part 1, conformance B.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PdfaLevel {
    pub part: u8,
    /// In upper case; PDF/A-4 may have none.
    pub conformance: Option<char>,
}

impl From<pdf_core::docinfo::DocumentFlags> for DocumentFlags {
    fn from(f: pdf_core::docinfo::DocumentFlags) -> Self {
        DocumentFlags {
            encrypted: f.encrypted,
            signed: f.signed,
            repaired: f.repaired,
            can_assemble: f.can_assemble,
            can_annotate: f.can_annotate,
            can_fill_forms: f.can_fill_forms,
            can_copy: f.can_copy,
            printing: f.printing.into(),
            pdfa: f.pdfa.map(Into::into),
            edit_limit: f.edit_limit,
        }
    }
}

impl From<pdf_core::docinfo::PdfA> for PdfaLevel {
    fn from(level: pdf_core::docinfo::PdfA) -> Self {
        PdfaLevel {
            part: level.part,
            conformance: level.conformance,
        }
    }
}

/// Undo position and save state, returned by every command that can change them.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DocumentState {
    /// Content revision: part of every page-image URL, so images refresh on change.
    #[ts(type = "number")]
    pub revision: u64,
    pub dirty: bool,
    pub undo_name: Option<String>,
    pub redo_name: Option<String>,
    /// The protection the next save writes in place of the file's, if it was changed
    /// (section 6.9).
    pub protection: Option<PendingProtection>,
}

impl From<core::DocumentState> for DocumentState {
    fn from(s: core::DocumentState) -> Self {
        DocumentState {
            revision: s.revision,
            dirty: s.dirty,
            undo_name: s.undo_name,
            redo_name: s.redo_name,
            protection: s.protection.map(Into::into),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ZoomMode {
    FitWidth,
    FitPage,
    Custom,
}

/// How a document asks to be laid out when opened: its catalog's `/PageLayout`, by the
/// names the PDF format gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub enum PageLayout {
    SinglePage,
    OneColumn,
    TwoColumnLeft,
    TwoColumnRight,
    TwoPageLeft,
    TwoPageRight,
}

impl From<pdf_core::docinfo::PageLayout> for PageLayout {
    fn from(l: pdf_core::docinfo::PageLayout) -> Self {
        use pdf_core::docinfo::PageLayout as Core;
        match l {
            Core::SinglePage => PageLayout::SinglePage,
            Core::OneColumn => PageLayout::OneColumn,
            Core::TwoColumnLeft => PageLayout::TwoColumnLeft,
            Core::TwoColumnRight => PageLayout::TwoColumnRight,
            Core::TwoPageLeft => PageLayout::TwoPageLeft,
            Core::TwoPageRight => PageLayout::TwoPageRight,
        }
    }
}

/// How a document's pages are shown (AGENTS.md section 6.1, visual adjustments): on screen
/// only, never written to the file. Remembered per file with the rest of its view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct PageAdjustments {
    /// Percent, 100 as the pages are.
    pub brightness: u16,
    /// Percent, 100 as the pages are.
    pub contrast: u16,
    /// Dark pages with light text.
    pub invert: bool,
    pub grayscale: bool,
    /// How far the pages are toned sepia, percent: 0 as the pages are.
    pub sepia: u16,
}

impl PageAdjustments {
    /// The least and the most brightness and contrast, percent (mirrored by
    /// `ADJUST_MIN` and `ADJUST_MAX` in src/lib/features/viewer/adjustments.ts).
    pub const MIN: u16 = 50;
    pub const MAX: u16 = 150;
    /// The most sepia, percent (`SEPIA_MAX` there).
    pub const SEPIA_MAX: u16 = 100;

    /// With brightness, contrast and sepia inside their ranges.
    pub fn clamped(self) -> Self {
        Self {
            brightness: self.brightness.clamp(Self::MIN, Self::MAX),
            contrast: self.contrast.clamp(Self::MIN, Self::MAX),
            sepia: self.sepia.min(Self::SEPIA_MAX),
            ..self
        }
    }
}

impl Default for PageAdjustments {
    fn default() -> Self {
        Self {
            brightness: 100,
            contrast: 100,
            invert: false,
            grayscale: false,
            sepia: 0,
        }
    }
}

/// Where the user was in a document, and how its pages were shown; remembered per file in
/// app data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ViewState {
    /// Physical page index (0-based).
    pub page: u32,
    /// How far down the page the top of the view was, from 0 to 1.
    pub offset: f32,
    /// Zoom factor (1 = 100%).
    pub zoom: f32,
    pub zoom_mode: ZoomMode,
    /// View rotation in degrees (0, 90, 180, 270). Does not change the document.
    pub rotation: u16,
    /// The visual adjustments this document has of its own. Without them it is shown with
    /// the ones Settings give every document (`Settings::page_adjustments`).
    #[serde(default)]
    pub own_adjustments: Option<PageAdjustments>,
    /// Up to 1.1 every view had adjustments under this name, the pages as they are
    /// included. Read from such a view, and made the document's own if anything was
    /// adjusted (`normalized`); never written, and not the frontend's to send.
    #[serde(default, skip_serializing)]
    #[ts(skip)]
    pub adjustments: Option<PageAdjustments>,
    /// The pages turned as they are shown, on top of the view rotation: a page's index and
    /// its turn in degrees (90, 180 or 270). Never in the document either.
    #[serde(default)]
    pub page_turns: BTreeMap<u32, u16>,
}

impl ViewState {
    /// The view as it is stored and handed out: the document's own adjustments within
    /// their range (those of a view stored up to 1.1 among them, if anything was adjusted
    /// there), and only turns that are quarter turns.
    pub fn normalized(mut self) -> Self {
        let before = self.adjustments.take().map(PageAdjustments::clamped);
        self.own_adjustments = self
            .own_adjustments
            .map(PageAdjustments::clamped)
            .or(before.filter(|old| *old != PageAdjustments::default()));
        self.page_turns
            .retain(|_, degrees| matches!(*degrees, 90 | 180 | 270));
        self
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DocumentInfo {
    pub id: u32,
    /// File name shown in the tab.
    pub name: String,
    /// Full path, shown as the tab's tooltip.
    pub path: String,
    /// Not saved under a name yet (pages extracted into a new document, section 6.7):
    /// `path` is a working copy in Lectrix's own folder, Save asks where to save, and the
    /// document has unsaved changes until then.
    pub untitled: bool,
    pub pages: Vec<PageSize>,
    /// One label per page, or null when the document has no page labels.
    pub labels: Option<Vec<String>>,
    /// The label rules exactly as stored (empty when there are no labels).
    pub label_rules: Vec<LabelRule>,
    pub flags: DocumentFlags,
    /// Open for reading only (a file that claims PDF/A, section 5.4): Rust refuses every
    /// operation until `enable_editing`.
    pub read_only: bool,
    /// How the document asks to be laid out (its `/PageLayout`), if it does.
    pub page_layout: Option<PageLayout>,
    pub state: DocumentState,
    pub outline: Outline,
    /// The annotations of every page that has any.
    pub annotations: Vec<PageAnnotations>,
    /// Where the user left off last time, if this file was opened before.
    pub view: Option<ViewState>,
    /// Time to open the file and read page geometry, in milliseconds.
    pub open_ms: f64,
    /// Whether the document is an XFA form (a dynamic one gets a banner, section 6.15).
    pub xfa: crate::forms::XfaForm,
    /// Whether it has form fields (Edit > Clear form).
    pub has_form: bool,
    /// Whether a page of the form has an open or close action: the window tells Rust which
    /// page is shown (`form_page_shown`) while its scripts run.
    pub page_scripts: bool,
}

/// The outcome of opening one file.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum OpenResult {
    Opened {
        // Boxed: far larger than the other outcomes.
        document: Box<DocumentInfo>,
    },
    /// The file is already open in a tab; switch to it.
    AlreadyOpen {
        id: u32,
    },
    /// The file is encrypted. Ask for the password and call `unlock_document`.
    NeedsPassword {
        token: u32,
        name: String,
        /// True after a wrong password.
        retry: bool,
    },
    Failed {
        name: String,
        error: AppError,
    },
}

/// A file Compare saved (section 6.13: a copy with the differences marked, or the report):
/// its name, and the file opened in a tab of its own, as a file picked in the Open dialog is.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompareSaved {
    pub name: String,
    pub opened: OpenResult,
}

/// A step of the start screen's Unlock (ADR 0025): removing a file's password and
/// restrictions into a new file.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum UnprotectStep {
    /// No file was picked.
    Cancelled,
    /// The file has no password and no restrictions: there is nothing to remove.
    NotProtected {
        name: String,
    },
    /// Ask for the password and call `unprotect_password`. Its token is shared with the
    /// passwords asked for opening files, so the prompts never mix up.
    NeedsPassword {
        token: u32,
        name: String,
        /// True after a wrong password.
        retry: bool,
    },
    /// The file is open: ask whether to save it or a copy, then call `unprotect_save`, or
    /// `unprotect_cancel`.
    Ready {
        token: u32,
        name: String,
        /// Its signatures will not match the file written whole: say so when asking.
        signed: bool,
    },
    Failed {
        name: String,
        error: AppError,
    },
}

/// The outcome of `unprotect_save`.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum UnprotectSaved {
    /// The Save dialog was given up: nothing was written, and the file is still waiting.
    Cancelled,
    /// The file was written, and opened as `opened` says.
    Saved {
        name: String,
        /// The user saved it over the protected file itself.
        replaced: bool,
        opened: OpenResult,
        /// The file was open in a tab, with no unsaved changes: its document as read again.
        reloaded: Option<Box<DocumentInfo>>,
    },
}

/// What a file allows printing (section 6.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Printing {
    NotAllowed,
    LowResolution,
    HighResolution,
}

/// What a file allows changing, as the Protect dialog names it (section 6.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Changes {
    None,
    /// Inserting, deleting and rotating pages.
    PageAssembly,
    FormsAndSigning,
    CommentsFormsAndSigning,
    AnyExceptExtracting,
}

/// What a file allows to whoever opens it without its permissions password.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Restrictions {
    pub printing: Printing,
    pub changes: Changes,
    pub copying: bool,
}

impl From<pdf_core::protection::Restrictions> for Restrictions {
    fn from(r: pdf_core::protection::Restrictions) -> Self {
        use pdf_core::protection::{Changes as C, Printing as P};
        Restrictions {
            printing: match r.printing {
                P::NotAllowed => Printing::NotAllowed,
                P::LowResolution => Printing::LowResolution,
                P::HighResolution => Printing::HighResolution,
            },
            changes: match r.changes {
                C::None => Changes::None,
                C::PageAssembly => Changes::PageAssembly,
                C::FormsAndSigning => Changes::FormsAndSigning,
                C::CommentsFormsAndSigning => Changes::CommentsFormsAndSigning,
                C::AnyExceptExtracting => Changes::AnyExceptExtracting,
            },
            copying: r.copying,
        }
    }
}

impl From<Restrictions> for pdf_core::protection::Restrictions {
    fn from(r: Restrictions) -> Self {
        use pdf_core::protection::{Changes as C, Printing as P};
        pdf_core::protection::Restrictions {
            printing: match r.printing {
                Printing::NotAllowed => P::NotAllowed,
                Printing::LowResolution => P::LowResolution,
                Printing::HighResolution => P::HighResolution,
            },
            changes: match r.changes {
                Changes::None => C::None,
                Changes::PageAssembly => C::PageAssembly,
                Changes::FormsAndSigning => C::FormsAndSigning,
                Changes::CommentsFormsAndSigning => C::CommentsFormsAndSigning,
                Changes::AnyExceptExtracting => C::AnyExceptExtracting,
            },
            copying: r.copying,
        }
    }
}

/// Each permission a file sets, as its `/P` has it.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Allowed {
    pub print: bool,
    pub print_high_resolution: bool,
    pub modify: bool,
    pub copy: bool,
    pub annotate: bool,
    pub fill_forms: bool,
    pub assemble: bool,
}

/// The cipher a file is encrypted with.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Cipher {
    Aes,
    Rc4,
    Unknown,
}

/// The protection a file has (sections 6.9 and 6.10).
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProtectionInfo {
    /// It needs a password to open.
    pub open_password: bool,
    /// It restricts something to whoever opens it without its permissions password.
    pub restricted: bool,
    pub allowed: Allowed,
    /// The Protect dialog's choices nearest to what it sets.
    pub restrictions: Restrictions,
    pub cipher: Cipher,
    pub key_bits: u32,
    /// It was opened with its permissions password: nothing it restricts applies.
    pub unrestricted: bool,
}

impl From<pdf_core::protection::ProtectionInfo> for ProtectionInfo {
    fn from(p: pdf_core::protection::ProtectionInfo) -> Self {
        let a = p.allowed;
        ProtectionInfo {
            open_password: p.open_password,
            restricted: p.restricted,
            allowed: Allowed {
                print: a.print,
                print_high_resolution: a.print_high_resolution,
                modify: a.modify,
                copy: a.copy,
                annotate: a.annotate,
                fill_forms: a.fill_forms,
                assemble: a.assemble,
            },
            restrictions: p.restrictions.into(),
            cipher: match p.cipher {
                pdf_core::protection::Cipher::Aes => Cipher::Aes,
                pdf_core::protection::Cipher::Rc4 => Cipher::Rc4,
                pdf_core::protection::Cipher::Unknown => Cipher::Unknown,
            },
            key_bits: p.key_bits,
            unrestricted: p.unrestricted,
        }
    }
}

/// A document's protection as its next save writes it, when it was changed (section 6.9).
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum PendingProtection {
    /// Written without encryption.
    Remove,
    Set {
        open_password: bool,
        /// What the file allows without its permissions password, if it restricts anything.
        restrictions: Option<Restrictions>,
    },
}

impl From<core::PendingProtection> for PendingProtection {
    fn from(p: core::PendingProtection) -> Self {
        match p {
            core::PendingProtection::Remove => PendingProtection::Remove,
            core::PendingProtection::Set {
                open_password,
                restrictions,
            } => PendingProtection::Set {
                open_password,
                restrictions: restrictions.map(Into::into),
            },
        }
    }
}

/// A protection chosen in the Protect dialog (section 6.9): a password to open the file,
/// a permissions password with what the file allows without it, or both.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProtectionInput {
    pub open_password: Option<String>,
    pub permissions_password: Option<String>,
    /// Used only with a permissions password.
    pub restrictions: Restrictions,
}

impl From<ProtectionInput> for pdf_core::protection::ProtectionSettings {
    fn from(p: ProtectionInput) -> Self {
        pdf_core::protection::ProtectionSettings {
            open_password: p.open_password,
            restrict: p
                .permissions_password
                .map(|password| pdf_core::protection::Restrict {
                    password,
                    restrictions: p.restrictions.into(),
                }),
        }
    }
}

/// A change of a document's protection, written by its next save (section 6.9).
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ProtectionChangeInput {
    /// The file is written without encryption.
    Remove,
    Set {
        protection: ProtectionInput,
    },
}

impl From<ProtectionChangeInput> for core::ProtectionChange {
    fn from(c: ProtectionChangeInput) -> Self {
        match c {
            ProtectionChangeInput::Remove => core::ProtectionChange::Remove,
            ProtectionChangeInput::Set { protection } => {
                core::ProtectionChange::Set(protection.into())
            }
        }
    }
}

/// What the Description tab of a document's properties changes (section 6.10). An empty
/// value is one the document does not have.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DocumentDescription {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
}

impl From<pdf_core::properties::Description> for DocumentDescription {
    fn from(d: pdf_core::properties::Description) -> Self {
        DocumentDescription {
            title: d.title,
            author: d.author,
            subject: d.subject,
            keywords: d.keywords,
        }
    }
}

impl From<DocumentDescription> for pdf_core::properties::Description {
    fn from(d: DocumentDescription) -> Self {
        pdf_core::properties::Description {
            title: d.title,
            author: d.author,
            subject: d.subject,
            keywords: d.keywords,
        }
    }
}

/// A document's properties (section 6.10): its file, what it declares about itself, and
/// its protection.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DocumentProperties {
    /// The folder the file is in; null for a document that is no file yet.
    pub folder: Option<String>,
    /// The file's size in bytes, as it is on disk.
    #[ts(type = "number | null")]
    pub file_size: Option<u64>,
    /// "1.7".
    pub version: String,
    pub description: DocumentDescription,
    /// Milliseconds since the Unix epoch.
    #[ts(type = "number | null")]
    pub created: Option<i64>,
    #[ts(type = "number | null")]
    pub modified: Option<i64>,
    /// The application it was made with (`/Creator`).
    pub creator: Option<String>,
    /// What wrote the PDF (`/Producer`).
    pub producer: Option<String>,
    pub tagged: bool,
    /// Linearized ("fast web view").
    pub linearized: bool,
    /// How many signature fields hold a signature.
    pub signatures: u32,
    /// The protection its file has.
    pub protection: Option<ProtectionInfo>,
}

/// The kind of a font, as the Fonts tab names it (section 6.10).
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FontKind {
    Type1,
    Type1Compact,
    MultipleMaster,
    TrueType,
    OpenType,
    Type3,
    CidType0,
    CidTrueType,
    Unknown,
}

/// A font a document uses (section 6.10).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UsedFont {
    /// Its object number (0 for a font written directly into its resources).
    pub id: u32,
    /// Without a subset's prefix.
    pub name: String,
    pub subset: bool,
    pub kind: FontKind,
    pub embedded: bool,
    /// One of the 14 standard fonts every reader has, not embedded.
    pub standard: bool,
    /// Its `/Encoding` name; "Custom" for its own differences, null for the font's own.
    pub encoding: Option<String>,
    /// The first page (0-based) of those asked about that uses it.
    pub first_page: u32,
}

impl From<pdf_core::properties::UsedFont> for UsedFont {
    fn from(f: pdf_core::properties::UsedFont) -> Self {
        use pdf_core::properties::FontKind as K;
        UsedFont {
            id: f.id,
            name: f.name,
            subset: f.subset,
            kind: match f.kind {
                K::Type1 => FontKind::Type1,
                K::Type1Compact => FontKind::Type1Compact,
                K::MultipleMaster => FontKind::MultipleMaster,
                K::TrueType => FontKind::TrueType,
                K::OpenType => FontKind::OpenType,
                K::Type3 => FontKind::Type3,
                K::CidType0 => FontKind::CidType0,
                K::CidTrueType => FontKind::CidTrueType,
                K::Unknown => FontKind::Unknown,
            },
            embedded: f.embedded,
            standard: f.standard,
            encoding: f.encoding,
            first_page: u32::try_from(f.first_page).unwrap_or(u32::MAX),
        }
    }
}

/// A step of Protect as a tool on a file (section 6.9).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ProtectStep {
    /// No file was picked.
    Cancelled,
    /// Ask for the password and call `protect_password`.
    NeedsPassword {
        token: u32,
        name: String,
        /// True after a wrong password.
        retry: bool,
    },
    /// The file is open: show the Protect dialog, then ask whether to save it or a copy,
    /// and call `protect_save`, or `protect_cancel`.
    Ready {
        token: u32,
        name: String,
        /// The protection it has now, to start the dialog from.
        protection: Option<ProtectionInfo>,
        /// Its signatures will not match the file written whole: say so when asking.
        signed: bool,
        /// The PDF/A level it claims, which protection takes away.
        pdfa: Option<PdfaLevel>,
    },
    Failed {
        name: String,
        error: AppError,
    },
}

/// The outcome of `protect_save`.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum ProtectSaved {
    /// The Save dialog was given up: nothing was written, and the file is still waiting.
    Cancelled,
    /// The file was written, and opened as `opened` says.
    Saved {
        name: String,
        /// The user saved it over the file itself.
        replaced: bool,
        opened: OpenResult,
        /// The file was open in a tab, with no unsaved changes: its document as read again.
        reloaded: Option<Box<DocumentInfo>>,
        /// The PDF/A level the file no longer claims.
        pdfa_removed: Option<PdfaLevel>,
    },
}

/// What a tab keeps of its own, outside the document, and takes along when it moves to
/// another window (section 8): its page display (section 6.1), and that the warning about
/// editing a signed document was accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TabHandoff {
    /// One of the four scroll modes, not `document`.
    pub scroll_mode: ScrollMode,
    pub cover: bool,
    pub signed_warning_accepted: bool,
}

/// A document the asking window shows in a tab, with what its tab brought from the
/// window it was moved out of, if it was.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WindowDocument {
    pub document: DocumentInfo,
    pub handoff: Option<TabHandoff>,
}

/// Where a tab moves to (section 8).
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum MoveTarget {
    /// A new window beside the one it is in.
    New,
    /// Where the tab was dropped: the Lectrix window under the cursor, else (`or_new`) a
    /// new window there. Without `or_new` and with no window there, nothing moves: the
    /// tab is its window's only one, so a new window would be the same window elsewhere.
    Cursor { or_new: bool },
    /// Another window that is open.
    Window { label: String },
}

/// Another of Lectrix's windows, for "Move to window": named by its title.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WindowEntry {
    pub label: String,
    pub title: String,
}

/// Emitted as `document-saved` to the window that shows a document another window saved
/// (the Combine view's "Save and combine").
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DocumentSaved {
    pub id: u32,
    pub result: SaveResult,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChangedPage {
    pub index: u32,
    pub size: PageSize,
}

/// What a mutating command changed (AGENTS.md section 3).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DocumentChange {
    pub state: DocumentState,
    pub changed_pages: Vec<ChangedPage>,
    /// True when `labels` and `label_rules` hold new labels (`labels` may be null:
    /// labels removed).
    pub labels_changed: bool,
    pub labels: Option<Vec<String>>,
    pub label_rules: Vec<LabelRule>,
    /// The new bookmarks, when they changed.
    pub outline: Option<Outline>,
    /// The id of what the operation created (the new bookmark).
    pub created: Option<u32>,
    /// The number of pages: it changes when pages are inserted (or that is undone). Then
    /// `changed_pages` lists every index whose size differs from the page that was there
    /// before, including every new index.
    pub page_count: u32,
    /// What inserting pages did (renamed names, links left out).
    pub merge_report: Option<MergeReport>,
    /// Pages whose annotations changed, with all of their annotations now (a page with
    /// none left has an empty list).
    pub annotations: Vec<PageAnnotations>,
    /// Set when the pages are no longer the same ones in the same order (moved, deleted,
    /// inserted, or any of that undone): for each page now, the index it had before, or
    /// null for a page that was not there. What the frontend keeps by page index (the
    /// current page, the history of jumps) follows its page with this.
    pub page_map: Option<Vec<Option<u32>>>,
    /// What deleting pages took out with them.
    pub deleted: Option<DeleteReport>,
    /// Filling in a hybrid form took its XFA version out (section 6.15): the user is told
    /// once.
    pub xfa_removed: bool,
    /// The form widgets the operation made, which Prepare form selects.
    pub created_widgets: Vec<crate::forms::CreatedWidget>,
    /// What importing form data did.
    pub form_import: Option<crate::forms::FormImportReport>,
}

/// What deleting pages took out with them, for telling the user.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DeleteReport {
    pub pages: u32,
    /// Links on other pages that led to the deleted ones.
    pub links: u32,
    /// Bookmarks that led to them (ones with bookmarks inside stay as headings).
    pub bookmarks: u32,
    /// Form fields that were on them.
    pub fields: u32,
}

impl From<pdf_core::pages::DeleteReport> for DeleteReport {
    fn from(r: pdf_core::pages::DeleteReport) -> Self {
        let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        DeleteReport {
            pages: n(r.pages),
            links: n(r.links),
            bookmarks: n(r.bookmarks),
            fields: n(r.fields),
        }
    }
}

impl From<core::DocumentChange> for DocumentChange {
    fn from(c: core::DocumentChange) -> Self {
        let (labels_changed, labels) = match c.labels {
            Some(labels) => (true, labels),
            None => (false, None),
        };
        let (labels, label_rules) = split_labels(labels);
        let outline = c.outline.map(Outline::from);
        let created = c.created;
        let page_count = u32::try_from(c.page_count).unwrap_or(u32::MAX);
        let merge_report = c.merge_report.map(MergeReport::from);
        let page_map = c.page_map.map(|map| {
            map.into_iter()
                .map(|before| before.and_then(|i| u32::try_from(i).ok()))
                .collect()
        });
        DocumentChange {
            state: c.state.into(),
            changed_pages: c
                .changed_pages
                .into_iter()
                .map(|(index, size)| ChangedPage {
                    index: u32::try_from(index).unwrap_or(u32::MAX),
                    size: size.into(),
                })
                .collect(),
            labels_changed,
            labels,
            label_rules,
            outline,
            created,
            page_count,
            merge_report,
            annotations: crate::annotations::changed(c.annotations),
            page_map,
            deleted: c.deleted.map(DeleteReport::from),
            xfa_removed: c.xfa_removed,
            created_widgets: c
                .created_widgets
                .into_iter()
                .map(|(page, id)| crate::forms::CreatedWidget {
                    page: u32::try_from(page).unwrap_or(u32::MAX),
                    id,
                })
                .collect(),
            form_import: c.form_import.map(Into::into),
        }
    }
}

/// What combining files or inserting pages did, for telling the user (section 6.4).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MergeReport {
    pub pages: u32,
    /// Named destinations renamed because another file already used the name.
    pub renamed_destinations: u32,
    /// Form fields renamed for the same reason.
    pub renamed_fields: u32,
    /// Attached files renamed for the same reason.
    pub renamed_attachments: u32,
    /// Links left out because the page they lead to was not included.
    pub dropped_links: u32,
    /// Bookmarks left out for the same reason.
    pub dropped_bookmarks: u32,
    /// The document's bookmarks are damaged, so the inserted file's were not added.
    pub bookmarks_skipped: bool,
}

impl From<pdf_core::merge::MergeReport> for MergeReport {
    fn from(r: pdf_core::merge::MergeReport) -> Self {
        let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        MergeReport {
            pages: n(r.pages),
            renamed_destinations: n(r.renamed_destinations),
            renamed_fields: n(r.renamed_fields),
            renamed_attachments: n(r.renamed_attachments),
            dropped_links: n(r.dropped_links),
            dropped_bookmarks: n(r.dropped_bookmarks),
            bookmarks_skipped: r.bookmarks_skipped,
        }
    }
}

/// What happens to the sources' bookmarks when combining or inserting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum BookmarkMode {
    /// Each file's bookmarks under a new bookmark named after the file.
    Nest,
    /// All bookmarks at the top level.
    Flat,
    /// No bookmarks.
    Drop,
}

impl From<BookmarkMode> for pdf_core::merge::BookmarkMode {
    fn from(m: BookmarkMode) -> Self {
        use pdf_core::merge::BookmarkMode as M;
        match m {
            BookmarkMode::Nest => M::NestUnderSource,
            BookmarkMode::Flat => M::Flat,
            BookmarkMode::Drop => M::Drop,
        }
    }
}

/// A web page the About dialog or the Help menu opens in the default browser. The addresses are Rust's
/// own (`WebPage::url`), so the webview can't have any other page opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WebPage {
    /// Lectrix's source code (AGPL-3.0 section 6).
    Source,
    /// The author's GitHub profile.
    Author,
    /// Where bugs are reported (Help > Report a bug).
    Issues,
    /// Where features are suggested and anything else is discussed (Help > Suggestions
    /// and discussions).
    Discussions,
}

impl WebPage {
    pub fn url(self) -> &'static str {
        match self {
            WebPage::Source => "https://github.com/pan4ratte/lectrix",
            WebPage::Author => "https://github.com/pan4ratte",
            WebPage::Issues => "https://github.com/pan4ratte/lectrix/issues",
            WebPage::Discussions => "https://github.com/pan4ratte/lectrix/discussions",
        }
    }
}

/// A window button the app draws in its title bar (section 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WindowButton {
    Minimize,
    Maximize,
    Close,
}

/// The window buttons the app draws at each end of its title bar, in order from left to
/// right. Empty where the system draws them itself (macOS).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WindowChrome {
    pub left: Vec<WindowButton>,
    pub right: Vec<WindowButton>,
}

/// An entry of the app's menus, as the frontend lays them out (`src/lib/menus.svelte.ts`),
/// for the system's menu bar on macOS (section 8, `menu.rs`). The menus themselves are
/// submenus at the top level.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum MenuEntry {
    /// Runs the frontend's item `id` when chosen. With `checked`, it has a check mark that
    /// shows when true. `accelerator` is the shortcut it shows, as muda reads one
    /// ("Cmd+Shift+S").
    Item {
        id: String,
        label: String,
        enabled: bool,
        checked: Option<bool>,
        accelerator: Option<String>,
    },
    Separator,
    Submenu {
        label: String,
        enabled: bool,
        items: Vec<MenuEntry>,
    },
    /// An item the system provides and runs itself.
    System {
        item: SystemMenuItem,
    },
}

/// Items of macOS's own (`MenuEntry::System`): text editing in the focused field, and the
/// app and window commands every Mac app has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SystemMenuItem {
    Cut,
    Copy,
    Paste,
    SelectAll,
    Services,
    Hide,
    HideOthers,
    ShowAll,
    Minimize,
    Zoom,
    BringAllToFront,
}

/// Page labels of a combined file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LabelMode {
    /// Every page keeps the label it had in its file.
    Keep,
    /// 1, 2, 3… over the whole result.
    Continuous,
    /// No page labels.
    None,
}

/// Page labels of inserted pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum InsertLabelMode {
    /// The inserted pages keep their own labels (if their file has labels).
    Keep,
    /// The inserted pages continue the numbering around them.
    Follow,
}

/// One page of a combined file: page `page` of source number `source` (an index into
/// `MergeRequest.sources`), turned by `rotation` degrees (a multiple of 90).
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MergePage {
    pub source: u32,
    pub page: u32,
    pub rotation: i32,
}

/// "Combine": the sources (ids of documents opened with `open_merge_sources`), the pages
/// of the result in order, and the options.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MergeRequest {
    pub sources: Vec<u32>,
    pub pages: Vec<MergePage>,
    pub bookmarks: BookmarkMode,
    pub labels: LabelMode,
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum MergeStage {
    /// Files read, pictures and e-books made into pages (`done` of `total` files).
    Reading,
    /// Pictures and e-books made into pages with new options, or the pictures' images
    /// stored at the quality asked for (`done` of `total` files).
    Preparing,
    Copying,
    Writing,
}

/// Sent on `execute_merge`'s channel while combining.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MergeProgress {
    pub stage: MergeStage,
    /// Pages copied so far, or files done, of `total`.
    pub done: u32,
    pub total: u32,
    /// How much is done of the files being read (an e-book takes seconds), in files: 0.5 for
    /// half of one.
    pub part: f32,
}

/// A combined file, written and opened in a tab; or pages extracted into a new document,
/// opened in a tab and not saved yet.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MergeOutcome {
    pub opened: OpenResult,
    pub report: MergeReport,
    /// The new file's name (for extracted pages, the name the new document starts with).
    pub name: String,
}

/// How `split_document` splits a document (section 6.7).
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum SplitInput {
    /// A part every `pages` pages.
    PageCount { pages: u32 },
    /// A part for each top-level bookmark.
    Bookmarks,
    /// A part from each of these pages (0-based) on.
    AtPages { pages: Vec<u32> },
    /// Parts of at most `megabytes` (of 1,048,576 bytes) each.
    Size { megabytes: f64 },
}

/// What splitting a document made.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SplitOutcome {
    /// How many files.
    pub parts: u32,
    /// The name of the folder they are in.
    pub folder: String,
    /// The name of the first.
    pub first: String,
    /// How many took a number because their name was taken.
    pub renamed: u32,
    /// Links and bookmarks left out, because they lead to pages in another part.
    pub dropped: u32,
    /// Of a split by size, the files of a single page larger than the size asked for.
    pub over: u32,
    /// For `export_show_in_folder`.
    pub token: u32,
}

/// Distances in points from the edges of a page's MediaBox to its CropBox, as the page
/// shows them (`pdf_core::crop::Margins`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CropMargins {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl From<pdf_core::crop::Margins> for CropMargins {
    fn from(m: pdf_core::crop::Margins) -> Self {
        CropMargins {
            top: m.top,
            right: m.right,
            bottom: m.bottom,
            left: m.left,
        }
    }
}

impl From<CropMargins> for pdf_core::crop::Margins {
    fn from(m: CropMargins) -> Self {
        pdf_core::crop::Margins {
            top: m.top,
            right: m.right,
            bottom: m.bottom,
            left: m.left,
        }
    }
}

/// A page as the crop dialog shows it (`crop_view`): its whole MediaBox drawn, and its
/// margins now.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CropPreview {
    /// A PNG, as a `data:` URL.
    pub image: String,
    /// The MediaBox's size as the page shows it, in points.
    pub width: f32,
    pub height: f32,
    pub margins: CropMargins,
}

/// A source that is also open in a tab with unsaved changes: combining reads the file as
/// saved, without them.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UnsavedSource {
    /// The tab's document id.
    pub tab: u32,
    pub name: String,
}

/// Checks before combining (`plan_merge`).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MergePlan {
    pub unsaved: Vec<UnsavedSource>,
    /// Sources whose files were moved or deleted since they were added.
    pub missing: Vec<String>,
}

/// What size a picture's page is (Create PDF, section 6.16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CreatePageSize {
    /// The picture at its resolution.
    Picture,
    /// Fitted on paper, within margins.
    Paper,
}

/// The paper pictures are fitted on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CreatePaper {
    A3,
    A4,
    A5,
    Letter,
    Legal,
    /// The size in `CreateSettings::custom_width` and `custom_height`.
    Custom,
}

impl CreatePaper {
    /// The standard paper, none for a custom size.
    fn standard(self) -> Option<pdf_core::create::Paper> {
        use pdf_core::create::Paper;
        match self {
            CreatePaper::A3 => Some(Paper::A3),
            CreatePaper::A4 => Some(Paper::A4),
            CreatePaper::A5 => Some(Paper::A5),
            CreatePaper::Letter => Some(Paper::Letter),
            CreatePaper::Legal => Some(Paper::Legal),
            CreatePaper::Custom => None,
        }
    }
}

/// The page e-books are laid out on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum BookPage {
    A4,
    A5,
    Letter,
    /// The screen of a six-inch e-reader, 90 × 122 mm.
    Ereader,
    /// The size in `CreateSettings::book_width` and `book_height`.
    Custom,
}

/// How pictures' images are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CreateQuality {
    Original,
    Balanced,
    Compact,
}

impl From<CreateQuality> for pdf_core::create::Quality {
    fn from(q: CreateQuality) -> Self {
        use pdf_core::create::Quality;
        match q {
            CreateQuality::Original => Quality::Original,
            CreateQuality::Balanced => Quality::Balanced,
            CreateQuality::Compact => Quality::Compact,
        }
    }
}

/// The Create view's options (section 6.16), as they are remembered for the next time and
/// used for pictures and e-books added.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct CreateSettings {
    pub page_size: CreatePageSize,
    pub paper: CreatePaper,
    /// The custom paper's size, in points (either way round: the page is turned to suit
    /// each picture).
    pub custom_width: f32,
    pub custom_height: f32,
    /// The margin round a picture on paper, in points.
    pub margin: f32,
    pub quality: CreateQuality,
    /// The page e-books are laid out on.
    pub book_page: BookPage,
    /// The custom page's size, in points.
    pub book_width: f32,
    pub book_height: f32,
    /// The margin on every side of e-books' pages, in points.
    pub book_margin: f32,
    /// The size of e-books' normal text, in points.
    pub text_size: f32,
    /// A PDF for each file, rather than one for them all.
    pub per_file: bool,
}

impl Default for CreateSettings {
    fn default() -> Self {
        let book = pdf_core::create::Layout::default();
        CreateSettings {
            page_size: CreatePageSize::Picture,
            paper: CreatePaper::A4,
            custom_width: 595.28,
            custom_height: 841.89,
            margin: 0.0,
            quality: CreateQuality::Original,
            book_page: BookPage::A5,
            book_width: book.width,
            book_height: book.height,
            book_margin: book.margin,
            text_size: book.text_size,
            per_file: false,
        }
    }
}

impl CreateSettings {
    /// How e-books are laid out.
    pub fn book_layout(&self) -> pdf_core::create::Layout {
        use pdf_core::create::Paper;
        let mm = |v: f32| v * 72.0 / 25.4;
        let (width, height) = match self.book_page {
            BookPage::A4 => Paper::A4.size(),
            BookPage::A5 => Paper::A5.size(),
            BookPage::Letter => Paper::Letter.size(),
            BookPage::Ereader => (mm(90.0), mm(122.0)),
            BookPage::Custom => (self.book_width, self.book_height),
        };
        pdf_core::create::Layout {
            width,
            height,
            margin: self.book_margin,
            text_size: self.text_size,
        }
    }

    /// What size the pictures' pages are.
    pub fn page_size(&self) -> pdf_core::create::PageSize {
        match self.page_size {
            CreatePageSize::Picture => pdf_core::create::PageSize::Picture,
            CreatePageSize::Paper => {
                let margin = self.margin.clamp(0.0, 288.0);
                match self.paper.standard() {
                    Some(paper) => paper.page_size(margin),
                    None => pdf_core::create::PageSize::custom(
                        self.custom_width,
                        self.custom_height,
                        margin,
                    ),
                }
            }
        }
    }
}

/// How an e-book's pages are laid out, in points.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BookLayout {
    pub width: f32,
    pub height: f32,
    pub margin: f32,
    pub text_size: f32,
}

impl From<pdf_core::create::Layout> for BookLayout {
    fn from(l: pdf_core::create::Layout) -> BookLayout {
        BookLayout {
            width: l.width,
            height: l.height,
            margin: l.margin,
            text_size: l.text_size,
        }
    }
}

/// What a file added to the Create view is: pages of pictures and of e-books are made again
/// when their options change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CreateKind {
    Pdf,
    Picture,
    Ebook,
}

/// A file added to the Create view, or to insert its pages: opened as a source, and what it
/// was (a PDF, if it could not be opened).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CreateSource {
    pub result: OpenResult,
    pub kind: CreateKind,
    /// How an e-book's pages are laid out.
    pub book: Option<BookLayout>,
}

/// "Create": the sources (ids of documents opened with `open_create_sources`), the pages
/// of the result in order, and the options.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CreateRequest {
    pub sources: Vec<u32>,
    pub pages: Vec<MergePage>,
    pub bookmarks: BookmarkMode,
    pub labels: LabelMode,
    pub quality: CreateQuality,
    pub per_file: bool,
}

/// The new documents, opened in tabs and not saved yet: one, or one for each file.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CreateOutcome {
    pub opened: Vec<OpenResult>,
    /// Their names, as their tabs show them.
    pub names: Vec<String>,
    /// What combining did, summed over the documents.
    pub report: MergeReport,
}

/// Pictures dropped where they can't go (a document's tabs, the Combine view): Rust keeps
/// their paths under `token` for `open_create_dropped`, should the user make a PDF of them.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PicturesDropped {
    pub token: u32,
    pub names: Vec<String>,
}

/// Where files dropped on a window go (`set_drop_target`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DropTarget {
    /// Opened in tabs.
    Tabs,
    /// Opened as sources (the Compare view): reported as `merge-sources-added`.
    Sources,
    /// Opened as sources of the Combine view, pictures and e-books made into PDFs as files
    /// inserted into a document are (their own size, e-books laid out as the Create view
    /// last did): reported as `combine-sources-added`.
    Combine,
    /// Opened as sources to insert their pages into the document being organized, pictures
    /// made into PDFs: reported as `insert-sources-added`.
    Insert,
    /// Added to the Create view, pictures made into PDFs: reported as
    /// `create-sources-added`.
    Create,
}

/// How a page's label is numbered (AGENTS.md section 6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LabelStyle {
    /// The prefix only.
    None,
    /// 1, 2, 3
    Decimal,
    /// i, ii, iii
    LowerRoman,
    /// I, II, III
    UpperRoman,
    /// a, b, c … z, aa, bb
    LowerLetters,
    /// A, B, C … Z, AA, BB
    UpperLetters,
}

/// A page label rule: from `start_page` until the next rule, pages are labeled `prefix`
/// followed by `first_number`, `first_number + 1`… in `style`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LabelRule {
    /// Physical page index (0-based).
    pub start_page: u32,
    pub style: LabelStyle,
    pub prefix: String,
    /// 1 or higher.
    pub first_number: u32,
}

impl From<pdf_core::labels::LabelRule> for LabelRule {
    fn from(r: pdf_core::labels::LabelRule) -> Self {
        use pdf_core::labels::LabelStyle as S;
        LabelRule {
            start_page: u32::try_from(r.start_page).unwrap_or(u32::MAX),
            style: match r.style {
                S::None => LabelStyle::None,
                S::Decimal => LabelStyle::Decimal,
                S::LowerRoman => LabelStyle::LowerRoman,
                S::UpperRoman => LabelStyle::UpperRoman,
                S::LowerLetters => LabelStyle::LowerLetters,
                S::UpperLetters => LabelStyle::UpperLetters,
            },
            prefix: r.prefix,
            first_number: r.first_number,
        }
    }
}

impl From<LabelRule> for pdf_core::labels::LabelRule {
    fn from(r: LabelRule) -> Self {
        use pdf_core::labels::LabelStyle as S;
        pdf_core::labels::LabelRule {
            start_page: r.start_page as usize,
            style: match r.style {
                LabelStyle::None => S::None,
                LabelStyle::Decimal => S::Decimal,
                LabelStyle::LowerRoman => S::LowerRoman,
                LabelStyle::UpperRoman => S::UpperRoman,
                LabelStyle::LowerLetters => S::LowerLetters,
                LabelStyle::UpperLetters => S::UpperLetters,
            },
            prefix: r.prefix,
            first_number: r.first_number,
        }
    }
}

/// The per-page labels and the rules, as sent to the frontend.
pub fn split_labels(
    labels: Option<pdf_core::session::PageLabels>,
) -> (Option<Vec<String>>, Vec<LabelRule>) {
    match labels {
        Some(l) => (
            Some(l.labels),
            l.rules.into_iter().map(LabelRule::from).collect(),
        ),
        None => (None, Vec::new()),
    }
}

/// The document's bookmarks.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Outline {
    pub items: Vec<Bookmark>,
    /// The outline is malformed: shown as far as it can be read, but not editable.
    pub damaged: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Bookmark {
    /// Stable while the document is open; 0 only in damaged outlines.
    pub id: u32,
    pub title: String,
    /// Expanded in the panel.
    pub open: bool,
    pub target: BookmarkTarget,
    pub bold: bool,
    pub italic: bool,
    /// The bookmark's own color as #rrggbb, if it has one.
    pub color: Option<String>,
    pub children: Vec<Bookmark>,
}

/// What a bookmark, or a link on a page, does when clicked.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum BookmarkTarget {
    /// A heading without a destination.
    None,
    /// A place in this document: the point to show at the top-left of the view, in page
    /// points (view space at zoom 1); null keeps the current position on that axis.
    Page {
        page: u32,
        x: Option<f32>,
        y: Option<f32>,
        /// The named destination it goes through, if any.
        named: Option<String>,
    },
    /// The destination does not lead to a page of this document.
    Broken { named: Option<String> },
    /// A web link. Lectrix shows it and offers to copy it; it never opens it.
    Uri { uri: String },
    /// A link to another file.
    File { file: String },
    /// An action Lectrix does not run (JavaScript, named actions...).
    Action { action: String },
}

impl From<pdf_core::outline::Outline> for Outline {
    fn from(o: pdf_core::outline::Outline) -> Self {
        Outline {
            items: o.items.into_iter().map(Bookmark::from).collect(),
            damaged: o.damaged,
        }
    }
}

impl From<pdf_core::outline::Target> for BookmarkTarget {
    fn from(target: pdf_core::outline::Target) -> Self {
        use pdf_core::outline::Target as T;
        match target {
            T::None => BookmarkTarget::None,
            T::Page { page, x, y, named } => BookmarkTarget::Page {
                page: u32::try_from(page).unwrap_or(u32::MAX),
                x,
                y,
                named,
            },
            T::Broken { named } => BookmarkTarget::Broken { named },
            T::Uri(uri) => BookmarkTarget::Uri { uri },
            T::File(file) => BookmarkTarget::File { file },
            T::Action(action) => BookmarkTarget::Action { action },
        }
    }
}

impl From<pdf_core::outline::Bookmark> for Bookmark {
    fn from(b: pdf_core::outline::Bookmark) -> Self {
        let color = b.color.map(|[r, g, b]| {
            let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            format!("#{:02x}{:02x}{:02x}", c(r), c(g), c(b))
        });
        Bookmark {
            id: b.id,
            title: b.title,
            open: b.open,
            target: b.target.into(),
            bold: b.bold,
            italic: b.italic,
            color,
            children: b.children.into_iter().map(Bookmark::from).collect(),
        }
    }
}

/// A place to point a bookmark at: the point at the top-left of the view, in page points
/// (view space at zoom 1).
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ViewDest {
    pub page: u32,
    pub x: f64,
    pub y: f64,
}

impl From<ViewDest> for pdf_core::outline::ViewDest {
    fn from(d: ViewDest) -> Self {
        pdf_core::outline::ViewDest {
            page: d.page as usize,
            x: d.x,
            y: d.y,
        }
    }
}

/// What reopening the tab a window closed last did (File > Reopen closed tab).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Reopened {
    /// None when the window had no closed tab to reopen.
    pub result: Option<OpenResult>,
    /// How many closed tabs the window can still reopen.
    pub remaining: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SaveResult {
    pub state: DocumentState,
    /// The document's file name and path after saving (they change with Save As).
    pub name: String,
    pub path: String,
    /// An incremental save was not possible (the file had been repaired), so the whole
    /// file was rewritten.
    pub fell_back_to_full: bool,
    /// The bookmarks, when their ids changed (Save As (optimized) renumbers objects).
    pub outline: Option<Outline>,
    /// Pages whose annotations read differently after saving (renumbered objects).
    pub annotations: Vec<PageAnnotations>,
    /// The PDF/A level the file claimed until this save took the claim out of it: what
    /// was saved (annotations, inserted pages) may not comply (section 5.4).
    pub pdfa_removed: Option<PdfaLevel>,
    /// What the document allows after the save: a change of its protection (section 6.9)
    /// changes it.
    pub flags: DocumentFlags,
    /// It is open for reading only now (section 5.4): still, or since it was certified
    /// with no changes allowed.
    pub read_only: bool,
}

/// An annotation named by its page and object number.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AnnotationTarget {
    pub page: u32,
    pub id: u32,
}

/// One annotation's change among several made together.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AnnotationUpdateInput {
    pub page: u32,
    pub id: u32,
    pub edit: AnnotationEditInput,
}

/// A change to a document, sent from the frontend.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum OperationInput {
    /// Turn pages by `degrees` (multiple of 90, positive is clockwise).
    RotatePages {
        pages: Vec<u32>,
        degrees: i32,
    },
    /// Crop pages to `margins` inside their MediaBox, as each shows it; all zero takes the
    /// crop away.
    CropPages {
        pages: Vec<u32>,
        margins: CropMargins,
    },
    /// Move pages (they keep their order) into the gap `to` of the current order: 0 is
    /// before the first page, the page count after the last. Page labels stay with the
    /// positions.
    MovePages {
        pages: Vec<u32>,
        to: u32,
    },
    /// Delete pages, with the links, bookmarks and form fields that lead to them or were
    /// on them. At least one page stays.
    DeletePages {
        pages: Vec<u32>,
    },
    /// Add a bookmark as child number `index` of `parent` (null: top level).
    AddBookmark {
        parent: Option<u32>,
        index: u32,
        title: String,
        dest: ViewDest,
    },
    RenameBookmark {
        id: u32,
        title: String,
    },
    /// Move a bookmark to child number `index` of `parent`, counted after it has left its
    /// old place.
    MoveBookmark {
        id: u32,
        parent: Option<u32>,
        index: u32,
    },
    /// Delete a bookmark with its children.
    DeleteBookmark {
        id: u32,
    },
    /// Point a bookmark at a new place ("Set destination to current view").
    SetBookmarkDestination {
        id: u32,
        dest: ViewDest,
    },
    /// Give a bookmark's title a colour (#rrggbb), or take it away (null).
    SetBookmarkColor {
        id: u32,
        color: Option<String>,
    },
    /// Replace the page labels (a rule at the first page is added if missing); an empty
    /// list removes them.
    SetPageLabels {
        rules: Vec<LabelRule>,
    },
    /// Insert pages of files opened with `open_insert_sources` (their document ids), one
    /// file after another, before page `at` (the page count appends), as one undo step.
    /// `pages` (0-based) are those of a file that comes alone; empty inserts all of them.
    InsertPages {
        sources: Vec<u32>,
        pages: Vec<u32>,
        at: u32,
        bookmarks: BookmarkMode,
        labels: InsertLabelMode,
    },
    /// Insert `count` blank pages of `width` × `height` points before page `at` (the page
    /// count appends), numbered with the pages before them.
    InsertBlankPages {
        at: u32,
        count: u32,
        width: f32,
        height: f32,
    },
    /// Put pages `with` (0-based, one for each) of the file opened with
    /// `open_insert_sources` as `source` over `pages`, which keep their places, labels,
    /// annotations and what leads to them.
    ReplacePages {
        pages: Vec<u32>,
        source: u32,
        with: Vec<u32>,
    },
    /// Create annotations (several: text selected across pages) as one undo step; their
    /// author is the name from Settings.
    AddAnnotation {
        annotations: Vec<NewAnnotationInput>,
    },
    /// Change annotation `id` on `page`.
    UpdateAnnotation {
        page: u32,
        id: u32,
        edit: AnnotationEditInput,
    },
    /// Delete annotation `id` on `page`, with its popup and replies.
    DeleteAnnotation {
        page: u32,
        id: u32,
    },
    /// Change several annotations (selected together) as one undo step.
    UpdateAnnotations {
        updates: Vec<AnnotationUpdateInput>,
    },
    /// Delete several annotations, each with its popup and replies, as one undo step.
    DeleteAnnotations {
        annotations: Vec<AnnotationTarget>,
    },
    /// Reply to annotation `parent` on `page`; the author is the name from Settings.
    AddReply {
        page: u32,
        parent: u32,
        text: String,
    },
    /// Change the document's title, author, subject and keywords (its properties, section
    /// 6.10); an empty one is taken out.
    SetDescription {
        description: DocumentDescription,
    },
    /// Fill in the field of widget `id` on `page` (section 6.15).
    SetFieldValue {
        page: u32,
        id: u32,
        value: crate::forms::FieldValueInput,
    },
    /// Clear the form: every field back to its default value.
    ResetForm,
    /// A click on push button `id` on `page`: its Reset Form action, or its JavaScript
    /// while the form's scripts run (ADR 0039).
    PressButton {
        page: u32,
        id: u32,
    },
    /// Make, change or delete form fields (Prepare form, ADR 0040).
    EditForm {
        edit: crate::forms::FormEditInput,
    },
    /// Fill the form in with a form data file's values, by name (section 6.15), as
    /// `pick_form_data` read them.
    ImportFormData {
        values: Vec<crate::forms::FormDataField>,
    },
    /// Place, change or delete Fill & Sign items (section 6.15, ADR 0045).
    FillSign {
        edit: crate::fillsign::FillSignEditInput,
    },
}

impl OperationInput {
    /// The operation, with document ids resolved to files and new annotations signed by
    /// `author`.
    pub fn into_operation(
        self,
        documents: &Documents,
        author: &str,
    ) -> Result<pdf_core::ops::Operation, AppError> {
        use pdf_core::ops::Operation as Op;
        Ok(match self {
            OperationInput::InsertPages {
                sources,
                pages,
                at,
                bookmarks,
                labels,
            } => {
                if sources.len() > 1 && !pages.is_empty() {
                    return Err(AppError::bad_state());
                }
                let pages: Vec<usize> = pages.into_iter().map(|p| p as usize).collect();
                let sources = sources
                    .into_iter()
                    .map(|id| {
                        let (path, password) = documents.source(id)?;
                        Ok(pdf_core::ops::InsertSource {
                            path,
                            password,
                            pages: pages.clone(),
                            picture: (documents.converted_from(id)?)
                                .is_some_and(|from| from.kind() == CreateKind::Picture),
                        })
                    })
                    .collect::<Result<_, AppError>>()?;
                Op::InsertPages {
                    sources,
                    at: at as usize,
                    options: pdf_core::merge::InsertOptions {
                        bookmarks: bookmarks.into(),
                        labels: match labels {
                            InsertLabelMode::Keep => pdf_core::merge::InsertLabels::KeepSource,
                            InsertLabelMode::Follow => {
                                pdf_core::merge::InsertLabels::FollowDocument
                            }
                        },
                    },
                }
            }
            OperationInput::ReplacePages {
                pages,
                source,
                with,
            } => {
                let (path, password) = documents.source(source)?;
                Op::ReplacePages {
                    pages: pages.into_iter().map(|p| p as usize).collect(),
                    source: pdf_core::ops::InsertSource {
                        path,
                        password,
                        pages: with.into_iter().map(|p| p as usize).collect(),
                        picture: (documents.converted_from(source)?)
                            .is_some_and(|from| from.kind() == CreateKind::Picture),
                    },
                }
            }
            OperationInput::AddAnnotation { annotations } => {
                let mut all = annotations
                    .into_iter()
                    .map(|a| a.into_core(author))
                    .collect::<Result<Vec<_>, _>>()?;
                match all.len() {
                    1 => Op::AddAnnotation {
                        annotation: all.remove(0),
                    },
                    _ => Op::AddAnnotations { annotations: all },
                }
            }
            OperationInput::AddReply { page, parent, text } => Op::AddReply {
                page: page as usize,
                parent,
                text,
                author: author.to_owned(),
            },
            other => other.into_edit()?,
        })
    }

    fn into_edit(self) -> Result<pdf_core::ops::Operation, AppError> {
        use pdf_core::ops::Operation as Op;
        Ok(match self {
            OperationInput::RotatePages { pages, degrees } => Op::RotatePages {
                pages: pages.into_iter().map(|p| p as usize).collect(),
                degrees,
            },
            OperationInput::CropPages { pages, margins } => Op::CropPages {
                pages: pages.into_iter().map(|p| p as usize).collect(),
                margins: margins.into(),
            },
            OperationInput::MovePages { pages, to } => Op::MovePages {
                pages: pages.into_iter().map(|p| p as usize).collect(),
                to: to as usize,
            },
            OperationInput::DeletePages { pages } => Op::DeletePages {
                pages: pages.into_iter().map(|p| p as usize).collect(),
            },
            OperationInput::InsertBlankPages {
                at,
                count,
                width,
                height,
            } => Op::InsertBlankPages {
                at: at as usize,
                count: count as usize,
                width,
                height,
            },
            OperationInput::AddBookmark {
                parent,
                index,
                title,
                dest,
            } => Op::AddBookmark {
                parent,
                index: index as usize,
                title,
                dest: dest.into(),
            },
            OperationInput::RenameBookmark { id, title } => Op::RenameBookmark { id, title },
            OperationInput::MoveBookmark { id, parent, index } => Op::MoveBookmark {
                id,
                parent,
                index: index as usize,
            },
            OperationInput::DeleteBookmark { id } => Op::DeleteBookmark { id },
            OperationInput::SetBookmarkDestination { id, dest } => Op::SetBookmarkDestination {
                id,
                dest: dest.into(),
            },
            OperationInput::SetBookmarkColor { id, color } => Op::SetBookmarkColor {
                id,
                color: match color {
                    Some(hex) => {
                        let c = crate::annotations::parse_hex(&hex)?;
                        Some([c.r, c.g, c.b])
                    }
                    None => None,
                },
            },
            OperationInput::SetPageLabels { rules } => Op::SetPageLabels {
                rules: rules.into_iter().map(Into::into).collect(),
            },
            OperationInput::SetDescription { description } => Op::SetDescription {
                description: description.into(),
            },
            OperationInput::SetFieldValue { page, id, value } => Op::SetFieldValue {
                page: page as usize,
                id,
                value: value.into(),
            },
            OperationInput::ResetForm => Op::ResetForm {
                names: Vec::new(),
                exclude: true,
            },
            OperationInput::PressButton { page, id } => Op::PressButton {
                page: page as usize,
                id,
            },
            OperationInput::EditForm { edit } => Op::EditForm {
                edit: edit.into_core()?,
            },
            OperationInput::ImportFormData { values } => Op::ImportFormData {
                values: values.into_iter().map(Into::into).collect(),
            },
            OperationInput::FillSign { edit } => Op::FillSign {
                edit: edit.into_core()?,
            },
            OperationInput::UpdateAnnotation { page, id, edit } => Op::UpdateAnnotation {
                page: page as usize,
                id,
                edit: edit.into_core()?,
            },
            OperationInput::DeleteAnnotation { page, id } => Op::DeleteAnnotation {
                page: page as usize,
                id,
            },
            OperationInput::UpdateAnnotations { updates } => Op::UpdateAnnotations {
                updates: updates
                    .into_iter()
                    .map(|u| {
                        Ok(pdf_core::ops::AnnotationUpdate {
                            page: u.page as usize,
                            id: u.id,
                            edit: u.edit.into_core()?,
                        })
                    })
                    .collect::<Result<_, AppError>>()?,
            },
            OperationInput::DeleteAnnotations { annotations } => Op::DeleteAnnotations {
                annotations: annotations
                    .into_iter()
                    .map(|a| (a.page as usize, a.id))
                    .collect(),
            },
            // Resolved by `into_operation`.
            OperationInput::InsertPages { .. }
            | OperationInput::ReplacePages { .. }
            | OperationInput::AddAnnotation { .. }
            | OperationInput::AddReply { .. } => {
                return Err(AppError::bad_state());
            }
        })
    }
}

/// One line of text with one box per character (`boxes` holds 4 numbers per character:
/// x0, y0, x1, y1 in points, view space at zoom 1).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TextLine {
    pub text: String,
    pub boxes: Vec<f32>,
    pub bbox: [f32; 4],
    pub block: u32,
    pub vertical: bool,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PageText {
    pub page: u32,
    #[ts(type = "number")]
    pub revision: u64,
    pub lines: Vec<TextLine>,
    /// The page's links, which the viewer follows when clicked (section 6.1). In the order
    /// they are drawn: a later one lies over an earlier one.
    pub links: Vec<PageLink>,
    /// The page's form fields, in the order Tab goes through them (section 6.15).
    pub fields: Vec<crate::forms::FormField>,
}

/// Where a web address that the user asked to open is in the document (`open_link`): Rust
/// opens only an address the document carries there.
#[derive(Debug, Clone, Copy, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum LinkPlace {
    /// A link on this page (0-based).
    Page { page: u32 },
    /// The bookmark with this id.
    Bookmark { bookmark: u32 },
}

/// A link on a page: where it is, and what it does when clicked.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PageLink {
    /// `[x0, y0, x1, y1]` in page points (view space at zoom 1), as text boxes are.
    pub rect: [f32; 4],
    pub target: BookmarkTarget,
    /// The push button's widget id, when the link is a push button: a click on one whose
    /// action is JavaScript or Reset Form presses it (`OperationInput::PressButton`).
    pub button: Option<u32>,
}

/// What a page asks of a presentation (section 6.1): its transition and how long it shows.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PagePresentation {
    /// How the page comes on screen (`/Trans`); null for at once.
    pub transition: Option<Transition>,
    /// How many seconds it shows before the next page comes by itself (`/Dur`).
    pub seconds: Option<f32>,
}

/// A page's transition (`/Trans`, ISO 32000-2 section 12.4.4.1).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Transition {
    pub style: TransitionStyle,
    /// How long it takes, in seconds.
    pub seconds: f32,
    /// Split and Blinds: horizontal lines (else vertical ones).
    pub horizontal: bool,
    /// Split, Box and Fly: inward from the edges (else outward from the middle).
    pub inward: bool,
    /// Wipe, Glitter, Fly, Cover, Uncover and Push: the direction, in degrees
    /// counter-clockwise from left to right; null for none (a Fly that only scales).
    pub direction: Option<u16>,
    /// Fly: the scale it starts at (in) or ends at (out).
    pub scale: f32,
    /// Fly: what moves is opaque.
    pub opaque: bool,
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TransitionStyle {
    Split,
    Blinds,
    Box,
    Wipe,
    Dissolve,
    Glitter,
    Fly,
    Push,
    Cover,
    Uncover,
    Fade,
}

impl From<pdf_core::presentation::PagePresentation> for PagePresentation {
    fn from(p: pdf_core::presentation::PagePresentation) -> Self {
        use pdf_core::presentation::TransitionStyle as S;
        PagePresentation {
            seconds: p.seconds,
            transition: p.transition.map(|t| Transition {
                style: match t.style {
                    S::Split => TransitionStyle::Split,
                    S::Blinds => TransitionStyle::Blinds,
                    S::Box => TransitionStyle::Box,
                    S::Wipe => TransitionStyle::Wipe,
                    S::Dissolve => TransitionStyle::Dissolve,
                    S::Glitter => TransitionStyle::Glitter,
                    S::Fly => TransitionStyle::Fly,
                    S::Push => TransitionStyle::Push,
                    S::Cover => TransitionStyle::Cover,
                    S::Uncover => TransitionStyle::Uncover,
                    S::Fade => TransitionStyle::Fade,
                },
                seconds: t.seconds,
                horizontal: t.horizontal,
                inward: t.inward,
                direction: t.direction,
                scale: t.scale,
                opaque: t.opaque,
            }),
        }
    }
}

impl PageText {
    pub fn new(
        page: usize,
        revision: u64,
        text: pdf_core::text::PageText,
        links: Vec<pdf_core::links::PageLink>,
        fields: Vec<pdf_core::forms::FormField>,
    ) -> Self {
        PageText {
            page: u32::try_from(page).unwrap_or(u32::MAX),
            revision,
            fields: fields.into_iter().map(Into::into).collect(),
            links: links
                .into_iter()
                .map(|l| PageLink {
                    rect: l.rect,
                    target: l.target.into(),
                    button: l.button,
                })
                .collect(),
            lines: text
                .lines
                .into_iter()
                .map(|l| TextLine {
                    text: l.text,
                    boxes: l.boxes.into_iter().flatten().collect(),
                    bbox: l.bbox,
                    block: l.block,
                    vertical: l.vertical,
                })
                .collect(),
        }
    }
}

/// Search hits on one page. Each hit is a list of quads (8 numbers each: upper-left,
/// upper-right, lower-left, lower-right corners, view space at zoom 1).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PageHits {
    pub page: u32,
    pub hits: Vec<Vec<f32>>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SearchChunk {
    #[ts(type = "number")]
    pub revision: u64,
    pub pages: Vec<PageHits>,
    /// The words of these pages that contain the query, as the text has them (each
    /// spelling once), for the search bar's suggestions (section 6.1).
    pub words: Vec<SearchWord>,
}

/// A word that contains a search's query, and how many times the pages searched have it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SearchWord {
    pub text: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecentFile {
    /// Position in the list; pass it to `open_recent`.
    pub index: u32,
    pub name: String,
    pub folder: String,
    /// False when the file is no longer where it was.
    pub exists: bool,
    /// When it was last opened, in milliseconds since the Unix epoch.
    #[ts(type = "number")]
    pub opened_at: u64,
    /// Its size in bytes; `None` when it is not found.
    #[ts(type = "number | null")]
    pub size: Option<u64>,
    /// Pinned to the top of the list (section 6.1).
    pub pinned: bool,
}

/// Unsaved changes a crash left behind, offered for restoring (section 7).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RecoveredDocument {
    /// Identifies the recovery copy; pass it to `restore_recovered` or `discard_recovered`.
    pub slot: String,
    pub name: String,
    pub folder: String,
    /// When the copy was written, in milliseconds since the Unix epoch.
    pub saved_at: f64,
    /// False when the document's file is no longer where it was.
    pub exists: bool,
}

/// How page images travel to the webview (ADR 0004).
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ImageFormat {
    /// Raw RGBA drawn with putImageData (AGENTS.md section 3; kept for measurements).
    Rgba,
    /// PNG decoded by the webview: the default (ADR 0004).
    Png,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct StartupInfo {
    /// The window Lectrix started with, not one made for a tab moved out of another: it
    /// offers crash recovery, opens the startup files and says what an update brought.
    pub first_window: bool,
    /// The window has documents to open as it starts (files from the command line, or a
    /// tab moved out of another window): the start screen waits until they are open.
    pub opens_documents: bool,
    /// Milliseconds from the start of `main` to the frontend's first mount.
    pub main_to_ready_ms: f64,
    /// Set by the LECTRIX_PERF environment variable: the frontend runs its scripted
    /// performance measurements (tests/perf/measure.ps1).
    pub perf_mode: bool,
    /// LECTRIX_PERF=scroll: only the scrolling measurements, without the image format
    /// comparison (which pushes large images through a canvas first).
    pub perf_scroll_only: bool,
    /// LECTRIX_PERF=watch: no scripted scrolling; records frames and blank pages while
    /// real input scrolls the document (tests/perf/wheel-linux.py).
    pub perf_watch: bool,
    /// Page image format: PNG (ADR 0004); LECTRIX_IMAGE_FORMAT=rgba switches to raw RGBA.
    pub image_format: ImageFormat,
    /// The side panes as the user left them.
    pub panes: PaneLayout,
    /// The first start since Lectrix was updated: the frontend offers What's new.
    pub updated: bool,
    /// Show the Debug menu, which rehearses notifications and notices: in development
    /// builds, or with LECTRIX_DEBUG=1 (LECTRIX_DEBUG=0 hides it).
    pub debug_menu: bool,
}

/// The side panes (section 8): which are open, how wide they are, which panels each holds
/// in which order, the panel each shows, and the size of page thumbnails; also how the start
/// screen shows recent files, and the panes of the tools' views: the files and the settings of
/// Combine files and Create PDF, the Compare view's panel and Prepare form's Fields pane.
/// Remembered in app data. Widths are CSS pixels; the frontend keeps them within its limits,
/// and puts each panel in exactly one pane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct PaneLayout {
    pub left_open: bool,
    pub left_width: u32,
    pub right_open: bool,
    pub right_width: u32,
    pub left_panels: Vec<PanelId>,
    pub right_panels: Vec<PanelId>,
    /// The panel each pane shows; none means its first one.
    pub left_active: Option<PanelId>,
    pub right_active: Option<PanelId>,
    /// The width of page thumbnails in the Pages panel, CSS pixels (at most the panel's).
    pub thumbnail_width: u32,
    /// Page thumbnails fill the Pages panel's width, and follow it as it changes.
    pub thumbnails_fit: bool,
    /// Page thumbnails in a grid of as many columns as fit, rather than one column.
    pub thumbnails_grid: bool,
    /// The start screen shows recent files as a grid of previews, rather than a table.
    pub recent_files_grid: bool,
    /// The left pane of Combine files and Create PDF (the files) is open, and its width in
    /// CSS pixels.
    pub files_pane_open: bool,
    pub files_pane_width: u32,
    /// Their right pane (the settings), likewise.
    pub settings_pane_open: bool,
    pub settings_pane_width: u32,
    /// The Compare view's panel (its options and differences), likewise.
    pub compare_open: bool,
    pub compare_width: u32,
    /// Prepare form's Fields pane (the fields and their properties), likewise.
    pub form_fields_open: bool,
    pub form_fields_width: u32,
}

impl Default for PaneLayout {
    fn default() -> Self {
        PaneLayout {
            left_open: true,
            left_width: 240,
            right_open: false,
            right_width: 300,
            left_panels: vec![PanelId::Pages, PanelId::Bookmarks],
            right_panels: vec![PanelId::Annotations, PanelId::Signatures],
            left_active: None,
            right_active: None,
            thumbnail_width: 112,
            thumbnails_fit: false,
            thumbnails_grid: false,
            recent_files_grid: false,
            files_pane_open: true,
            files_pane_width: 224,
            settings_pane_open: true,
            settings_pane_width: 288,
            compare_open: true,
            compare_width: 320,
            form_fields_open: true,
            form_fields_width: 300,
        }
    }
}

/// A panel the side panes hold; the user moves them between the two panes. (Page labels
/// had one up to 1.1; they are edited in the page organizing tool now, section 6.7.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PanelId {
    Pages,
    Bookmarks,
    Annotations,
    /// The document's digital signatures (section 6.17), shown for signed documents only.
    Signatures,
}

/// Light or dark: following the system, or forced (Settings, section 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// What the annotation list's rows are sorted by (section 6.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AnnotationSortKey {
    #[default]
    Page,
    Author,
    Created,
    Modified,
}

/// A to Z (first page, A, oldest first) or Z to A.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SortOrder {
    #[default]
    Asc,
    Desc,
}

/// How the annotation list is sorted (section 6.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AnnotationSort {
    pub sort: AnnotationSortKey,
    pub order: SortOrder,
}

/// How pages are laid out when a document opens (Settings, section 6.1): as the document
/// asks, or one of the four scroll modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ScrollMode {
    /// The document's own `/PageLayout`; single page, continuous when it has none.
    Document,
    SinglePage,
    #[default]
    SinglePageContinuous,
    TwoPage,
    TwoPageContinuous,
}

/// How the annotation toolbar looks (Settings, section 6.6): a panel docked beside the
/// page canvas (the default), or floating over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ToolbarStyle {
    Floating,
    #[default]
    Panel,
}

/// Which edge of the page canvas the floating annotation toolbar sits on (Settings,
/// section 6.6). At a side, its tools are stacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ToolbarPosition {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

/// Where the docked annotation toolbar is (Settings, section 6.6): in the bar above the
/// pages, or a bar of its own at a side of them, its tools stacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ToolbarDock {
    #[default]
    Top,
    Left,
    Right,
}

/// When the annotation toolbar is shown: always, or while the pointer is near its edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ToolbarVisibility {
    #[default]
    Always,
    OnHover,
}

/// How the start screen lays out the tools and the recent files (section 6.1): beside each
/// other in a wide window and the files under the tools in a narrow one, or the files
/// always under the tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum StartLayout {
    #[default]
    Adaptive,
    OneColumn,
}

/// How Fill & Sign's Add date writes today's date (section 6.15): the system's short or
/// long form, or a fixed one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DateFormat {
    /// The system's short form, with digits ("14/12/2026" or "12/14/2026").
    #[default]
    Short,
    /// The system's long form ("14 December 2026").
    Long,
    /// "2026-12-14".
    Iso,
    /// "14.12.2026".
    DayMonthYearDots,
    /// "14/12/2026".
    DayMonthYear,
    /// "12/14/2026".
    MonthDayYear,
}

/// A button of the bar shown over selected text (section 6.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum QuickTool {
    Highlight,
    Underline,
    StrikeOut,
    Squiggly,
    /// A highlight with the inspector open on its note.
    HighlightNote,
    Copy,
    Bookmark,
}

impl QuickTool {
    /// What the bar shows until the user picks.
    pub const DEFAULT: [QuickTool; 5] = [
        QuickTool::Highlight,
        QuickTool::Underline,
        QuickTool::StrikeOut,
        QuickTool::HighlightNote,
        QuickTool::Copy,
    ];
}

/// A website the right-click menu of selected text looks the text up on (section 6.1,
/// ADR 0037). Rust builds the address (`lookup.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum WebLookup {
    GoogleTranslate,
    Deepl,
    Google,
    DuckDuckGo,
    Wikipedia,
    GoogleScholar,
    SemanticScholar,
    Jstor,
}

impl WebLookup {
    /// What the menu offers until the user picks.
    pub const DEFAULT: [WebLookup; 3] = [
        WebLookup::Deepl,
        WebLookup::Google,
        WebLookup::GoogleScholar,
    ];
}

/// Whether looking text up shortened it to fit a web address.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LookedUp {
    /// Only the start of the text was sent.
    pub shortened: bool,
}

/// The Settings dialog's values.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Settings {
    /// The author name new annotations get.
    pub author: String,
    /// What `author` is when the user has not set one (the Windows user name).
    pub default_author: String,
    pub appearance: Appearance,
    /// How pages are laid out when a document opens.
    pub scroll_mode: ScrollMode,
    pub toolbar_style: ToolbarStyle,
    pub toolbar_dock: ToolbarDock,
    pub toolbar_position: ToolbarPosition,
    pub toolbar_visibility: ToolbarVisibility,
    /// How the start screen lays out the tools and the recent files.
    pub start_layout: StartLayout,
    /// Whether the bar of quick tools shows over selected text (section 6.5).
    pub quick_bar: bool,
    /// The buttons of that bar, kept while it is switched off; empty: no bar.
    pub quick_tools: Vec<QuickTool>,
    /// The websites the right-click menu of selected text offers (section 6.1).
    pub web_lookups: Vec<WebLookup>,
    /// The language those translate into and the Wikipedia searched: a language tag
    /// ("ru", "zh-TW"), or "system" for the system's.
    pub lookup_language: String,
    /// Whether a notification says when only the start of a text could be looked up.
    pub lookup_shortened_notice: bool,
    /// Whether Lectrix looks for a new release once a day (ADR 0011).
    pub check_for_updates: bool,
    /// Whether, as a signed document opens, the issuers of trusted signers' certificates are
    /// asked if they withdrew them (section 6.17, ADR 0054).
    pub check_certificates_online: bool,
    /// The address of the time server that confirms when a document was signed, for
    /// certificates that name none (section 6.17); empty for none.
    pub time_server: String,
    /// Whether zooming in or out a step glides instead of jumping (section 6.1).
    pub smooth_zoom: bool,
    /// Whether picking an annotation in the list scrolls to it smoothly (section 6.5).
    pub smooth_annotation_scroll: bool,
    /// Whether the Previous page and Next page buttons glide to the page (section 6.1).
    pub smooth_page_turn: bool,
    /// Whether following a bookmark or a link in the text glides to its place (sections
    /// 6.1 and 6.2).
    pub smooth_bookmark_scroll: bool,
    /// Whether going to the next or previous match of a search glides there (section
    /// 6.1).
    pub smooth_search_scroll: bool,
    /// Whether the matches of a search are marked beside the pages' scrollbar (section
    /// 6.1).
    pub search_markers: bool,
    /// Whether the search's counter follows the view: next and previous go on from what is
    /// on screen (section 6.1).
    pub search_follows_view: bool,
    /// How long the pointer rests on an annotation before its comment shows, in ms.
    pub tooltip_delay_ms: u32,
    /// Whether marking text up selects the new annotation and opens the inspector on its
    /// comment (section 6.5); otherwise nothing is selected.
    pub open_comment_after_markup: bool,
    /// Whether new annotations get the colour and opacity last given to one of their type
    /// (section 6.5); otherwise the defaults, and the toolbar's choice until Lectrix closes.
    pub remember_annotation_style: bool,
    /// Whether the annotation list is sorted as it was last sorted, in every document and
    /// after a restart (section 6.5); otherwise each document starts sorted by page.
    pub remember_annotation_sort: bool,
    /// The sort last picked in the annotation list, while it is remembered.
    pub annotation_sort: AnnotationSort,
    /// Whether selected text shows a handle at its start and at its end, to drag it from
    /// (section 6.1); its sides can be dragged either way.
    pub selection_handles: bool,
    /// Whether a file that claims PDF/A opens for reading only, until the user enables
    /// editing (section 5.4); otherwise it opens ready to edit, as any file.
    pub pdfa_read_only: bool,
    /// Whether a link on a page is tinted while the pointer is on it (section 6.1).
    pub highlight_links: bool,
    /// Whether a tooltip on the link under the pointer says where it leads (section 6.1).
    pub link_previews: bool,
    /// Whether form fields are tinted, so they can be told apart from the page (section
    /// 6.15).
    pub highlight_fields: bool,
    /// Whether forms' scripts run (section 6.15, ADR 0039).
    pub run_form_scripts: bool,
    /// How Fill & Sign's Add date writes today's date (section 6.15).
    pub fill_sign_date_format: DateFormat,
    /// Whether a presentation plays the transitions the document gives its pages (section
    /// 6.1); otherwise pages change at once.
    pub presentation_transitions: bool,
    /// Whether a presentation turns to the next page by itself after the time the document
    /// gives a page (section 6.1).
    pub presentation_timing: bool,
    /// Whether, with a second screen, a presentation shows the pages there and the
    /// presenter view on the window's screen (section 6.1).
    pub presenter_view: bool,
    /// The resolution Copy page as image draws a page at, dots per inch (section 6.14).
    pub copy_image_dpi: u16,
    /// The visual adjustments every document is shown with, unless it has its own
    /// (section 6.1): the pages as they are until changed in Settings.
    pub page_adjustments: PageAdjustments,
    /// How far the pages are toned sepia while the dark theme is on, percent, at least
    /// `page_adjustments`' own (section 6.1): 0, not at all.
    pub dark_theme_sepia: u16,
    /// Whether the pages are inverted while the dark theme is on, as well as when
    /// `page_adjustments` inverts them (section 6.1).
    pub dark_theme_invert: bool,
    /// Whether a colour button opens its panel when the pointer rests on it (section
    /// 6.5); otherwise only when it is clicked.
    pub color_panel_on_hover: bool,
    /// The colour panel's presets that differ from the defaults (section 6.5): a preset's
    /// place in the panel, from 0, and its colour ("#rrggbb"). The frontend knows the
    /// defaults (`PRESET_COLORS` in `tools.ts`).
    pub preset_colors: BTreeMap<u8, String>,
    /// Keyboard shortcuts that differ from the defaults (section 6.6): a command's name
    /// and its keys ("Ctrl+Shift+S"); no keys, no shortcut. The frontend knows the
    /// commands and their defaults (`src/lib/shortcuts.ts`).
    pub shortcuts: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SettingsInput {
    /// Empty: use the default (the Windows user name).
    pub author: String,
    pub appearance: Appearance,
    pub scroll_mode: ScrollMode,
    pub toolbar_style: ToolbarStyle,
    pub toolbar_dock: ToolbarDock,
    pub toolbar_position: ToolbarPosition,
    pub toolbar_visibility: ToolbarVisibility,
    pub start_layout: StartLayout,
    pub quick_bar: bool,
    pub quick_tools: Vec<QuickTool>,
    pub web_lookups: Vec<WebLookup>,
    pub lookup_language: String,
    pub lookup_shortened_notice: bool,
    pub check_for_updates: bool,
    pub check_certificates_online: bool,
    pub time_server: String,
    pub smooth_zoom: bool,
    pub smooth_annotation_scroll: bool,
    pub smooth_page_turn: bool,
    pub smooth_bookmark_scroll: bool,
    pub smooth_search_scroll: bool,
    pub search_markers: bool,
    pub search_follows_view: bool,
    pub tooltip_delay_ms: u32,
    pub open_comment_after_markup: bool,
    pub remember_annotation_style: bool,
    pub remember_annotation_sort: bool,
    pub annotation_sort: AnnotationSort,
    pub selection_handles: bool,
    pub pdfa_read_only: bool,
    pub highlight_links: bool,
    pub link_previews: bool,
    pub highlight_fields: bool,
    pub run_form_scripts: bool,
    pub fill_sign_date_format: DateFormat,
    pub presentation_transitions: bool,
    pub presentation_timing: bool,
    pub presenter_view: bool,
    pub copy_image_dpi: u16,
    pub page_adjustments: PageAdjustments,
    pub dark_theme_sepia: u16,
    pub dark_theme_invert: bool,
    pub color_panel_on_hover: bool,
    pub preset_colors: BTreeMap<u8, String>,
    pub shortcuts: BTreeMap<String, Vec<String>>,
}

/// A newer release of Lectrix, found when it started (ADR 0011).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateInfo {
    pub version: String,
    pub current_version: String,
    /// The latest versions' changes, as CHANGELOG.md has them (latest.json's notes), for
    /// What's new before updating. Releases before 1.1.0 carry only "Lectrix <version>".
    pub notes: Option<String>,
}

/// How far downloading an update has got.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateProgress {
    pub downloaded: u32,
    /// None when the server does not say how big the file is.
    pub total: Option<u32>,
}

/// A downloaded update, checked against Lectrix's signing key.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateReady {
    /// True when the new version is already installed and starts with the next launch
    /// (macOS, Linux). False on Windows, where the installer runs when Lectrix restarts or
    /// closes, because it cannot replace the running app.
    pub installed: bool,
}

/// Emitted as `file-changed` when an open document's file changes on disk.

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FileChangedEvent {
    pub id: u32,
    /// False when the file was moved or deleted.
    pub exists: bool,
}

/// Emitted as `touchpad-pinch` where the webview would apply a touchpad pinch to the whole
/// app instead of handing it to the page (WebKitGTK; `Platform::route_touchpad_pinch`).
/// The frontend zooms the document with it, as with Ctrl+wheel.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
// Only Linux emits it; the type is exported for the frontend everywhere.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct TouchpadPinch {
    /// A new pinch: `scale` counts from 1 again.
    pub begin: bool,
    /// How far the fingers have spread since the pinch began (2 = twice as far apart).
    pub scale: f64,
    /// Where the fingers are, in the webview's CSS pixels.
    pub x: f64,
    pub y: f64,
}

/// Errors shown to the user: plain language plus a suggested next step (section 8).
#[derive(Debug, Clone, Serialize, TS, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
#[error("{message}")]
pub struct AppError {
    pub message: String,
    pub suggestion: Option<String>,
    /// A machine-readable reason the UI can act on (for example offering Save As).
    pub code: ErrorCode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ErrorCode {
    General,
    /// The target file is locked by another program.
    FileLocked,
    /// A certificate file's password is wrong: its field says so.
    WrongPassword,
    NotPermitted,
    NothingToUndo,
    NothingToRedo,
    DocumentClosed,
    /// The user stopped a long operation; nothing to show.
    Cancelled,
    /// A form's script refused a value and has said why in its own alert; nothing more to
    /// show.
    ScriptRefused,
    /// A signature doesn't allow the change (section 6.17): the user may make it anyway.
    SignatureLimits,
    /// The time server gave no stamp, so the document wasn't signed: the user may try again,
    /// or sign without one.
    TimeServer,
}

impl AppError {
    pub fn new(message: impl Into<String>, suggestion: Option<&str>) -> Self {
        AppError {
            message: message.into(),
            suggestion: suggestion.map(str::to_owned),
            code: ErrorCode::General,
        }
    }

    pub fn with_code(mut self, code: ErrorCode) -> Self {
        self.code = code;
        self
    }

    pub fn document_closed() -> Self {
        AppError::new(
            "This document is no longer open.",
            Some("Open it again from File > Open."),
        )
        .with_code(ErrorCode::DocumentClosed)
    }

    pub fn bad_state() -> Self {
        AppError::new("The app is in a bad state.", Some("Restart Lectrix."))
    }
}

impl From<pdf_core::Error> for AppError {
    fn from(e: pdf_core::Error) -> Self {
        use pdf_core::Error as E;
        // Details go to the log; the user sees a plain sentence.
        crate::applog::warn(format!("{e:?}"));
        match e {
            E::NotPdf => AppError::new(
                "This file isn’t a PDF, or it is too damaged to open.",
                Some("Check that you picked the right file."),
            ),
            E::ProtectedBook => AppError::new(
                "This e-book is protected by its shop, so only that shop’s app can open it.",
                Some("Add a copy without protection, if the shop or the publisher offers one."),
            ),
            E::DamagedBook(_) => AppError::new(
                "Lectrix couldn’t read this e-book.",
                Some("It may be damaged. If another app opens it, save it there as EPUB, then add that file."),
            ),
            E::Io(_) => AppError::new(
                "The file couldn’t be read or written.",
                Some("Check that it still exists and that you have permission to change it."),
            ),
            E::TargetLocked(path) => AppError::new(
                format!(
                    "{} is open in another program.",
                    path.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                ),
                Some(
                    "Close it there and try again, or save under another name.",
                ),
            )
            .with_code(ErrorCode::FileLocked),
            E::NotPermitted => AppError::new(
                "This document’s security settings don’t allow that change.",
                Some("Unlock it to remove its restrictions (File > Unlock…)."),
            )
            .with_code(ErrorCode::NotPermitted),
            E::ReadOnly => AppError::new(
                "This document is open for reading only.",
                Some("The bar above the pages says why, and lets you change it."),
            )
            .with_code(ErrorCode::NotPermitted),
            E::NothingToUndo => {
                AppError::new("There is nothing to undo.", None).with_code(ErrorCode::NothingToUndo)
            }
            E::NothingToRedo => {
                AppError::new("There is nothing to redo.", None).with_code(ErrorCode::NothingToRedo)
            }
            E::PasswordRequired | E::WrongPassword => AppError::new(
                "This document needs a password.",
                Some("Open it again and enter the password."),
            ),
            E::ActorGone => AppError::document_closed(),
            E::Cancelled => AppError::new("Combining was stopped. No file was written.", None)
                .with_code(ErrorCode::Cancelled),
            E::CopyNotPermitted(name) => AppError::new(
                format!("{name} doesn’t allow copying its pages into another document."),
                Some("Its security settings forbid it. Unlock it first (File > Unlock…), then try again."),
            )
            .with_code(ErrorCode::NotPermitted),
            E::CropLeavesNothing(page) => AppError::new(
                format!("Those margins leave too little of page {}.", page + 1),
                Some("Make them smaller, or crop that page on its own."),
            ),
            E::DamagedOutline => AppError::new(
                "This document’s bookmarks are damaged, so Lectrix can show them but not change them.",
                Some(
                    "Save a copy with File > Save as (optimized) in another app that can repair it, or leave the bookmarks as they are.",
                ),
            ),
            E::Printer { printer, .. } if printer.is_empty() => AppError::new(
                "Lectrix couldn’t get the list of printers.",
                Some("Try again. If it keeps happening, check your printers in the system’s settings."),
            ),
            E::Printer { printer, .. } => AppError::new(
                format!("Lectrix couldn’t print on {printer}."),
                Some("Check that the printer is on and connected, then try again, or pick another printer."),
            ),
            E::PrintNotAllowed => AppError::new(
                "This document’s security settings don’t allow printing it.",
                Some("Ask its author for a copy that can be printed."),
            )
            .with_code(ErrorCode::NotPermitted),
            E::PageTooLarge {
                page,
                width,
                height,
                format,
            } => AppError::new(
                format!(
                    "Page {} would be {width} × {height} pixels, too large for {format}.",
                    page + 1
                ),
                Some("Choose a lower resolution, or another format."),
            ),
            E::Encode { format, .. } => AppError::new(
                format!("Lectrix couldn’t write the page as {format}."),
                Some("Try another format. If it keeps happening, the app log has details."),
            ),
            E::DamagedPageTree => AppError::new(
                "This document’s page structure is damaged, so its pages can’t be moved or deleted here.",
                Some(
                    "Save a copy with File > Save as (optimized), open the copy, and try again there.",
                ),
            ),
            E::FieldReadOnly => AppError::new(
                "This form field is read-only: the form doesn’t let it be filled in.",
                None,
            )
            .with_code(ErrorCode::NotPermitted),
            E::UnwritableText(chars) => AppError::new(
                format!("Lectrix can’t write these characters into the form field: {chars}"),
                Some(
                    "Form fields can’t hold Arabic, Hebrew or Indic text in Lectrix yet. For other characters, install a font that has them and try again.",
                ),
            ),
            E::UnwritableItemText(chars) => AppError::new(
                format!("Lectrix can’t write these characters on the page: {chars}"),
                Some(
                    "Lectrix can’t write Arabic, Hebrew or Indic text yet. For other characters, install a font that has them and try again.",
                ),
            ),
            // The script's own alert has said why; the field goes back to its value.
            E::ScriptRefused => AppError::new("The form didn’t accept this value.", None)
                .with_code(ErrorCode::ScriptRefused),
            E::FieldName(reason) => AppError::new(reason, Some("Give the field another name.")),
            // The reason says what to change.
            E::Calculation(reason) => AppError::new(reason, None),
            E::SignatureLimits { field: Some(name) } => AppError::new(
                format!("A signature locks the form field “{name}”."),
                None,
            )
            .with_code(ErrorCode::SignatureLimits),
            E::SignatureLimits { field: None } => AppError::new(
                "This document’s certification doesn’t allow this change.",
                None,
            )
            .with_code(ErrorCode::SignatureLimits),
            E::SigningCertificate(problem) => crate::signing::problem(problem),
            E::TimeServer(_) => AppError::new(
                "The time server didn’t confirm when the document was signed.",
                Some("Check your internet connection, then try again, or sign without a time stamp."),
            )
            .with_code(ErrorCode::TimeServer),
            E::TooLargeToSign => AppError::new(
                "This file is too large to sign: a signed file can have 2 GB at most.",
                Some("Compress it first (File > Compress…), or split it."),
            ),
            E::FieldNotToSign => AppError::new(
                "This signature field can’t be signed: it is signed already, or gone.",
                Some("Drag a box where the signature should go instead."),
            ),
            E::FormData(reason) => AppError::new(
                reason,
                Some("Pick a file that Acrobat or another app exported as form data (.fdf or .xfdf)."),
            ),
            _ => AppError::new(
                "Something went wrong while working with this document.",
                Some("Try again. If it keeps happening, the app log has details."),
            ),
        }
    }
}

// ----- Print (section 6.12, ADR 0028) -----

/// A printer of the system.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrinterEntry {
    pub name: String,
    /// The system's default printer.
    pub default: bool,
}

/// The printers, and the Print dialog's choices used last.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrintStart {
    pub printers: Vec<PrinterEntry>,
    pub remembered: Option<PrintPreferences>,
}

/// A paper size a printer takes.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrintPaper {
    /// The printer's own id for it.
    pub id: i32,
    pub name: String,
    /// In points, portrait.
    pub width: f32,
    pub height: f32,
}

/// What a printer can do, as it is set now.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrinterDetails {
    pub papers: Vec<PrintPaper>,
    /// The paper it is set to.
    pub paper: Option<i32>,
    pub duplex: bool,
    /// Its settings ask for both sides.
    pub duplex_on: bool,
    pub colour: bool,
    /// It has settings of its own to show (a driver's dialog, on Windows).
    pub settings_dialog: bool,
}

impl PrinterDetails {
    pub fn new(c: pdf_core::platform::PrinterCapabilities, settings_dialog: bool) -> Self {
        PrinterDetails {
            papers: c
                .papers
                .into_iter()
                .map(|p| PrintPaper {
                    id: p.id,
                    name: p.name,
                    width: p.width,
                    height: p.height,
                })
                .collect(),
            paper: c.paper,
            duplex: c.duplex,
            duplex_on: c.duplex_on,
            colour: c.colour,
            settings_dialog,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PrintSizing {
    Fit,
    ActualSize,
    ShrinkOversized,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PrintOrientation {
    Auto,
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PrintDuplex {
    OneSided,
    LongEdge,
    ShortEdge,
}

impl From<PrintDuplex> for pdf_core::print::Duplex {
    fn from(d: PrintDuplex) -> Self {
        match d {
            PrintDuplex::OneSided => pdf_core::print::Duplex::OneSided,
            PrintDuplex::LongEdge => pdf_core::print::Duplex::LongEdge,
            PrintDuplex::ShortEdge => pdf_core::print::Duplex::ShortEdge,
        }
    }
}

/// What the Print dialog asks for.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrintSettings {
    pub printer: String,
    /// The pages, in the order they print (0-based).
    pub pages: Vec<u32>,
    pub sizing: PrintSizing,
    /// Percent, for `custom` sizing.
    pub scale: u16,
    pub orientation: PrintOrientation,
    /// The printer's id of the paper; null for the one it is set to.
    pub paper: Option<i32>,
    pub duplex: PrintDuplex,
    pub annotations: bool,
    pub grey: bool,
    pub copies: u16,
    pub collate: bool,
}

/// Smallest and largest custom scale, percent.
pub const PRINT_SCALE: (u16, u16) = (10, 1000);

impl PrintSettings {
    pub fn sizing(&self) -> pdf_core::print::Sizing {
        use pdf_core::print::Sizing;
        match self.sizing {
            PrintSizing::Fit => Sizing::Fit,
            PrintSizing::ActualSize => Sizing::ActualSize,
            PrintSizing::ShrinkOversized => Sizing::ShrinkOversized,
            PrintSizing::Custom => {
                Sizing::Scale(f32::from(self.scale.clamp(PRINT_SCALE.0, PRINT_SCALE.1)) / 100.0)
            }
        }
    }

    pub fn orientation(&self) -> pdf_core::print::Orientation {
        use pdf_core::print::Orientation;
        match self.orientation {
            PrintOrientation::Auto => Orientation::Auto,
            PrintOrientation::Portrait => Orientation::Portrait,
            PrintOrientation::Landscape => Orientation::Landscape,
        }
    }

    /// What the dialog keeps for next time: not the pages or the copies.
    pub fn preferences(&self) -> PrintPreferences {
        PrintPreferences {
            printer: Some(self.printer.clone()),
            sizing: self.sizing,
            scale: self.scale,
            orientation: self.orientation,
            duplex: self.duplex,
            annotations: self.annotations,
            grey: self.grey,
            collate: self.collate,
        }
    }
}

/// The Print dialog's choices used last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrintPreferences {
    pub printer: Option<String>,
    pub sizing: PrintSizing,
    pub scale: u16,
    pub orientation: PrintOrientation,
    pub duplex: PrintDuplex,
    pub annotations: bool,
    pub grey: bool,
    pub collate: bool,
}

/// A rectangle on a sheet, in points from its top-left corner.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetArea {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl From<pdf_core::print::Area> for SheetArea {
    fn from(a: pdf_core::print::Area) -> Self {
        SheetArea {
            x: a.x,
            y: a.y,
            width: a.width,
            height: a.height,
        }
    }
}

/// Which way a page is turned on its sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PrintTurn {
    Upright,
    /// A quarter to the left: its top along the sheet's left edge.
    Left,
    /// A quarter to the right.
    Right,
}

impl From<pdf_core::print::Turn> for PrintTurn {
    fn from(t: pdf_core::print::Turn) -> Self {
        match t {
            pdf_core::print::Turn::Upright => PrintTurn::Upright,
            pdf_core::print::Turn::Left => PrintTurn::Left,
            pdf_core::print::Turn::Right => PrintTurn::Right,
        }
    }
}

/// Where a page goes on its sheet.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SheetPlacement {
    pub page: u32,
    pub turn: PrintTurn,
    /// The page's box on the sheet.
    pub area: SheetArea,
}

/// The sheets a job prints (one copy), for the preview.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrintLayout {
    /// The paper, in the job's orientation.
    pub width: f32,
    pub height: f32,
    pub printable: SheetArea,
    pub landscape: bool,
    pub sheets: Vec<SheetPlacement>,
    /// The document allows printing at low resolution only.
    pub low_resolution: bool,
}

#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrintProgress {
    /// Sheets sent to the printer.
    pub done: u32,
    pub total: u32,
}

/// A job sent to the printer.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrintDone {
    /// The document's pages printed, once each: what the notification counts.
    pub pages: u32,
    /// Sheets sent, with the copies Lectrix made and blank backs.
    pub sheets: u32,
}

// ----- Compress (section 6.11, ADR 0027) -----

/// The dialog's presets; `Custom` once a setting differs from the one chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CompressPreset {
    Lossless,
    HighQuality,
    Balanced,
    Smallest,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ResampleMethod {
    Bicubic,
    Average,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ImageCompression {
    Keep,
    Jpeg,
    Jpeg2000,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ImageColorMode {
    Keep,
    Gray,
    BlackAndWhite,
}

/// Downsampling: images drawn finer than `aboveDpi` go to `toDpi`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DownsampleSettings {
    pub enabled: bool,
    pub to_dpi: u32,
    pub above_dpi: u32,
    pub method: ResampleMethod,
}

/// How colour or greyscale images are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImageSettings {
    pub downsample: DownsampleSettings,
    pub compression: ImageCompression,
    /// 1 to 100.
    pub quality: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompressRemovals {
    pub thumbnails: bool,
    pub private_data: bool,
    pub attachments: bool,
    pub javascript: bool,
    pub tags: bool,
}

/// The Compress dialog's settings, as it sends them to `compress_run` and as they are
/// remembered for the next time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompressSettings {
    pub preset: CompressPreset,
    /// The separate settings for colour, greyscale and black-and-white images are shown.
    pub separate: bool,
    pub color: ImageSettings,
    pub gray: ImageSettings,
    /// Black-and-white images: always lossless.
    pub mono: DownsampleSettings,
    pub color_mode: ImageColorMode,
    pub subset_fonts: bool,
    pub object_streams: bool,
    pub remove: CompressRemovals,
}

impl From<pdf_core::compress::Resample> for ResampleMethod {
    fn from(m: pdf_core::compress::Resample) -> Self {
        match m {
            pdf_core::compress::Resample::Bicubic => ResampleMethod::Bicubic,
            pdf_core::compress::Resample::Average => ResampleMethod::Average,
        }
    }
}

impl From<ResampleMethod> for pdf_core::compress::Resample {
    fn from(m: ResampleMethod) -> Self {
        match m {
            ResampleMethod::Bicubic => pdf_core::compress::Resample::Bicubic,
            ResampleMethod::Average => pdf_core::compress::Resample::Average,
        }
    }
}

impl DownsampleSettings {
    /// Settings for `d`; one turned off keeps the preset's numbers to show.
    fn from_core(d: Option<pdf_core::compress::Downsample>, shown: u32) -> Self {
        match d {
            Some(d) => DownsampleSettings {
                enabled: true,
                to_dpi: d.to_dpi,
                above_dpi: d.above_dpi,
                method: d.method.into(),
            },
            None => DownsampleSettings {
                enabled: false,
                to_dpi: shown,
                above_dpi: shown * 3 / 2,
                method: ResampleMethod::Bicubic,
            },
        }
    }

    fn to_core(self) -> Option<pdf_core::compress::Downsample> {
        self.enabled.then_some(pdf_core::compress::Downsample {
            to_dpi: self.to_dpi,
            above_dpi: self.above_dpi,
            method: self.method.into(),
        })
    }
}

impl ImageSettings {
    fn from_core(s: pdf_core::compress::ImageSettings, shown: u32) -> Self {
        use pdf_core::compress::Compression;
        ImageSettings {
            downsample: DownsampleSettings::from_core(s.downsample, shown),
            compression: match s.compression {
                Compression::Keep => ImageCompression::Keep,
                Compression::Jpeg => ImageCompression::Jpeg,
                Compression::Jpeg2000 => ImageCompression::Jpeg2000,
            },
            quality: s.quality,
        }
    }

    fn to_core(self) -> pdf_core::compress::ImageSettings {
        use pdf_core::compress::Compression;
        pdf_core::compress::ImageSettings {
            downsample: self.downsample.to_core(),
            compression: match self.compression {
                ImageCompression::Keep => Compression::Keep,
                ImageCompression::Jpeg => Compression::Jpeg,
                ImageCompression::Jpeg2000 => Compression::Jpeg2000,
            },
            quality: self.quality,
        }
    }
}

impl CompressSettings {
    /// The settings of `preset`, which must not be `Custom`.
    pub fn of_preset(preset: CompressPreset) -> CompressSettings {
        use pdf_core::compress::{ColorMode, Preset};
        let core = match preset {
            CompressPreset::Lossless => Preset::Lossless,
            CompressPreset::HighQuality => Preset::HighQuality,
            CompressPreset::Balanced | CompressPreset::Custom => Preset::Balanced,
            CompressPreset::Smallest => Preset::Smallest,
        }
        .options();
        CompressSettings {
            preset,
            separate: false,
            color: ImageSettings::from_core(core.color, 150),
            gray: ImageSettings::from_core(core.gray, 150),
            mono: DownsampleSettings::from_core(core.mono, 300),
            color_mode: match core.color_mode {
                ColorMode::Keep => ImageColorMode::Keep,
                ColorMode::Gray => ImageColorMode::Gray,
                ColorMode::BlackAndWhite => ImageColorMode::BlackAndWhite,
            },
            subset_fonts: core.subset_fonts,
            object_streams: core.object_streams,
            remove: CompressRemovals {
                thumbnails: core.remove.thumbnails,
                private_data: core.remove.private_data,
                attachments: core.remove.attachments,
                javascript: core.remove.javascript,
                tags: core.remove.tags,
            },
        }
    }

    pub fn to_core(self) -> pdf_core::compress::CompressOptions {
        use pdf_core::compress::{ColorMode, CompressOptions, Removals};
        CompressOptions {
            color: self.color.to_core(),
            gray: self.gray.to_core(),
            mono: self.mono.to_core(),
            color_mode: match self.color_mode {
                ImageColorMode::Keep => ColorMode::Keep,
                ImageColorMode::Gray => ColorMode::Gray,
                ImageColorMode::BlackAndWhite => ColorMode::BlackAndWhite,
            },
            subset_fonts: self.subset_fonts,
            object_streams: self.object_streams,
            remove: Removals {
                thumbnails: self.remove.thumbnails,
                private_data: self.remove.private_data,
                attachments: self.remove.attachments,
                javascript: self.remove.javascript,
                tags: self.remove.tags,
            },
        }
    }
}

/// The settings of each preset, so the dialog has them from Rust (`pdf_core::compress`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompressPresets {
    pub lossless: CompressSettings,
    pub high_quality: CompressSettings,
    pub balanced: CompressSettings,
    pub smallest: CompressSettings,
}

impl CompressPresets {
    pub fn new() -> Self {
        CompressPresets {
            lossless: CompressSettings::of_preset(CompressPreset::Lossless),
            high_quality: CompressSettings::of_preset(CompressPreset::HighQuality),
            balanced: CompressSettings::of_preset(CompressPreset::Balanced),
            smallest: CompressSettings::of_preset(CompressPreset::Smallest),
        }
    }
}

/// Bytes, and how many objects hold them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SizeUsage {
    #[ts(type = "number")]
    pub bytes: u64,
    pub count: u32,
}

impl From<pdf_core::compress::Usage> for SizeUsage {
    fn from(u: pdf_core::compress::Usage) -> Self {
        SizeUsage {
            bytes: u.bytes,
            count: u32::try_from(u.count).unwrap_or(u32::MAX),
        }
    }
}

/// What the file has that Compress can remove (the dialog offers only these).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompressFound {
    pub thumbnails: u32,
    pub private_data: u32,
    pub attachments: u32,
    pub javascript: u32,
    pub tags: bool,
}

/// What a file's size is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompressAnalysis {
    #[ts(type = "number")]
    pub file_size: u64,
    pub pages: u32,
    pub images: SizeUsage,
    pub fonts: SizeUsage,
    pub content: SizeUsage,
    pub attachments: SizeUsage,
    pub thumbnails: SizeUsage,
    pub private_data: SizeUsage,
    pub metadata: SizeUsage,
    #[ts(type = "number")]
    pub other: u64,
    pub found: CompressFound,
}

impl From<pdf_core::compress::Analysis> for CompressAnalysis {
    fn from(a: pdf_core::compress::Analysis) -> Self {
        let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        CompressAnalysis {
            file_size: a.file_size,
            pages: n(a.pages),
            images: a.images.into(),
            fonts: a.fonts.into(),
            content: a.content.into(),
            attachments: a.attachments.into(),
            thumbnails: a.thumbnails.into(),
            private_data: a.private_data.into(),
            metadata: a.metadata.into(),
            other: a.other,
            found: CompressFound {
                thumbnails: n(a.found.thumbnails),
                private_data: n(a.found.private_data),
                attachments: n(a.found.attachments),
                javascript: n(a.found.javascript),
                tags: a.found.tags,
            },
        }
    }
}

/// What follows picking a file to compress, or typing its password.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum CompressStep {
    /// No file was picked.
    Cancelled,
    /// Ask for the password and call `compress_password`.
    NeedsPassword {
        token: u32,
        name: String,
        /// True after a wrong password.
        retry: bool,
    },
    /// The file is open: show the dialog, then call `compress_run`, `compress_save` and
    /// `compress_cancel`.
    Ready {
        token: u32,
        name: String,
        analysis: CompressAnalysis,
        /// Its signatures will not match the file written whole: say so.
        signed: bool,
        /// The PDF/A level it claims, which compressing takes away.
        pdfa: Option<PdfaLevel>,
        presets: Box<CompressPresets>,
        /// The settings used last, to start from.
        remembered: Option<Box<CompressSettings>>,
    },
    Failed {
        name: String,
        error: AppError,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CompressStage {
    Reading,
    Images,
    Fonts,
    Writing,
}

/// Sent on `compress_run`'s channel while compressing.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompressProgress {
    pub stage: CompressStage,
    /// Pages read or images done so far, of `total` (0 for the stages without a count).
    pub done: u32,
    pub total: u32,
}

/// What compressing made, waiting to be saved or given up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompressOutcome {
    #[ts(type = "number")]
    pub before: u64,
    #[ts(type = "number")]
    pub after: u64,
    pub images: u32,
    pub images_replaced: u32,
    pub images_downsampled: u32,
    pub images_skipped: u32,
    pub fonts_subset: u32,
    pub removed: CompressFound,
    /// The page to preview first (0-based).
    pub preview_page: u32,
    pub pages: u32,
}

/// The outcome of `compress_save`.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum CompressSaved {
    /// The Save dialog was given up: nothing was written, and the result is still waiting.
    Cancelled,
    /// The result was written, and opened as `opened` says.
    Saved {
        name: String,
        /// The user saved it over the file itself.
        replaced: bool,
        opened: OpenResult,
        /// The file was open in a tab, with no unsaved changes: its document as read again.
        reloaded: Option<Box<DocumentInfo>>,
        #[ts(type = "number")]
        before: u64,
        #[ts(type = "number")]
        after: u64,
        /// The PDF/A level the file no longer claims.
        pdfa_removed: Option<PdfaLevel>,
    },
}

// ----- Compare (section 6.13) -----

/// How pages are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CompareMode {
    /// By their text, and as images where a page has none.
    Automatic,
    Text,
    Visual,
}

/// The Compare panel's options, as it sends them to `compare_run` and as they are
/// remembered for the next time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompareSettings {
    pub punctuation: bool,
    pub one_letter: bool,
    /// Headers and footers found automatically.
    pub margins: bool,
    pub mode: CompareMode,
}

impl Default for CompareSettings {
    fn default() -> Self {
        CompareSettings {
            punctuation: true,
            one_letter: true,
            margins: true,
            mode: CompareMode::Automatic,
        }
    }
}

impl CompareSettings {
    pub fn options(self) -> pdf_core::compare::Options {
        pdf_core::compare::Options {
            punctuation: self.punctuation,
            one_letter: self.one_letter,
            margins: self.margins,
        }
    }

    pub fn mode(self) -> pdf_core::compare::Mode {
        match self.mode {
            CompareMode::Automatic => pdf_core::compare::Mode::Automatic,
            CompareMode::Text => pdf_core::compare::Mode::Text,
            CompareMode::Visual => pdf_core::compare::Mode::Visual,
        }
    }
}

/// Sent on `compare_run`'s channel while comparing.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(tag = "stage", rename_all = "camelCase")]
#[ts(export)]
pub enum CompareProgress {
    /// Pages of both documents read, of how many they have together.
    Reading {
        done: u32,
        total: u32,
    },
    Comparing,
    /// Pages compared as images.
    Images {
        done: u32,
        total: u32,
    },
}

impl From<pdf_core::compare::Progress> for CompareProgress {
    fn from(p: pdf_core::compare::Progress) -> Self {
        let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        match p {
            pdf_core::compare::Progress::Reading { done, total } => CompareProgress::Reading {
                done: n(done),
                total: n(total),
            },
            pdf_core::compare::Progress::Comparing => CompareProgress::Comparing,
            pdf_core::compare::Progress::Images { done, total } => CompareProgress::Images {
                done: n(done),
                total: n(total),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DifferenceKind {
    Inserted,
    Deleted,
    Changed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum DifferenceGroup {
    Body,
    /// Headers and footers.
    Margins,
    Numbering,
}

/// A rectangle on a page: view space at zoom 1 (`[x0, y0, x1, y1]`).
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DifferenceRect {
    pub page: u32,
    pub rect: [f32; 4],
}

/// Where the other document's text would go: a line at `x` from `y0` to `y1`.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DifferenceCaret {
    pub page: u32,
    pub x: f32,
    pub y0: f32,
    pub y1: f32,
}

/// A difference as one document has it.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DifferenceSide {
    /// Its text there (cut short past a few hundred characters); empty when it has none.
    pub text: String,
    /// The text was cut short.
    pub cut: bool,
    /// The page it is on, or would be.
    pub page: u32,
    pub rects: Vec<DifferenceRect>,
    pub caret: Option<DifferenceCaret>,
}

/// The longest text a difference sends; the list shows less, the report more.
const DIFFERENCE_TEXT_MAX: usize = 400;

impl From<&pdf_core::compare::Side> for DifferenceSide {
    fn from(s: &pdf_core::compare::Side) -> Self {
        let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        let cut = s.text.chars().count() > DIFFERENCE_TEXT_MAX;
        DifferenceSide {
            text: s.text.chars().take(DIFFERENCE_TEXT_MAX).collect(),
            cut,
            page: n(s.page()),
            rects: s
                .rects
                .iter()
                .map(|r| DifferenceRect {
                    page: n(r.page),
                    rect: r.rect,
                })
                .collect(),
            caret: s.caret.map(|c| DifferenceCaret {
                page: n(c.page),
                x: c.x,
                y0: c.y0,
                y1: c.y1,
            }),
        }
    }
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Difference {
    pub kind: DifferenceKind,
    pub group: DifferenceGroup,
    /// As the first document has it.
    pub old: DifferenceSide,
    /// As the second document has it.
    pub new: DifferenceSide,
}

impl From<&pdf_core::compare::Difference> for Difference {
    fn from(d: &pdf_core::compare::Difference) -> Self {
        use pdf_core::compare::{Group, Kind};
        Difference {
            kind: match d.kind {
                Kind::Inserted => DifferenceKind::Inserted,
                Kind::Deleted => DifferenceKind::Deleted,
                Kind::Changed => DifferenceKind::Changed,
            },
            group: match d.group {
                Group::Body => DifferenceGroup::Body,
                Group::Margins => DifferenceGroup::Margins,
                Group::Numbering => DifferenceGroup::Numbering,
            },
            old: (&d.old).into(),
            new: (&d.new).into(),
        }
    }
}

/// A place the two documents line up at, as pages from the start with the part of a page
/// as a fraction: what scrolling them together follows.
#[derive(Debug, Clone, Copy, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompareAnchor {
    pub old: f64,
    pub new: f64,
}

/// What comparing found.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CompareOutcome {
    pub differences: Vec<Difference>,
    pub anchors: Vec<CompareAnchor>,
    /// How many words each document has.
    pub old_words: u32,
    pub new_words: u32,
}

/// One of the two documents compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CompareSide {
    Old,
    New,
}

// ----- Pages exported as images (section 6.14, ADR 0034) -----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ExportFormat {
    Png,
    Jpeg,
    Tiff,
}

impl From<ExportFormat> for pdf_core::export::Format {
    fn from(f: ExportFormat) -> Self {
        use pdf_core::export::Format;
        match f {
            ExportFormat::Png => Format::Png,
            ExportFormat::Jpeg => Format::Jpeg,
            ExportFormat::Tiff => Format::Tiff,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ImageColour {
    Colour,
    Grey,
    BlackAndWhite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TiffCompression {
    Lzw,
    Deflate,
}

/// What each page's file is named by, when there are several.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FileNaming {
    Numbers,
    Labels,
}

/// An area of a page framed with the area tool (section 6.14): a rectangle in the page's
/// points as the page is, unturned (`AnnotationBox` space), and the quarter turn the viewer
/// shows the page with, which the image takes too.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportArea {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// 0, 90, 180 or 270 degrees, clockwise.
    pub turn: u16,
}

impl From<ExportArea> for pdf_core::export::Area {
    fn from(a: ExportArea) -> Self {
        pdf_core::export::Area {
            x0: a.x0,
            y0: a.y0,
            x1: a.x1,
            y1: a.y1,
            turn: a.turn,
        }
    }
}

/// What the Export as images dialog asks for.
#[derive(Debug, Clone, PartialEq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportSettings {
    /// The pages, in order (0-based).
    pub pages: Vec<u32>,
    pub format: ExportFormat,
    pub dpi: u16,
    pub colour: ImageColour,
    /// 1 to 100, for JPEG.
    pub quality: u8,
    pub tiff: TiffCompression,
    /// Every page in one TIFF file.
    pub one_file: bool,
    pub naming: FileNaming,
    pub annotations: bool,
    /// Only this area of the page (one page), from the Snapshot tool.
    pub area: Option<ExportArea>,
}

impl ExportSettings {
    pub fn options(&self) -> pdf_core::export::Options {
        pdf_core::export::Options {
            format: self.format.into(),
            dpi: self.dpi,
            colour: match self.colour {
                ImageColour::Colour => pdf_core::export::Colour::Colour,
                ImageColour::Grey => pdf_core::export::Colour::Grey,
                ImageColour::BlackAndWhite => pdf_core::export::Colour::BlackAndWhite,
            },
            quality: self.quality,
            tiff: match self.tiff {
                TiffCompression::Lzw => pdf_core::export::TiffCompression::Lzw,
                TiffCompression::Deflate => pdf_core::export::TiffCompression::Deflate,
            },
            annotations: self.annotations,
            area: self.area.map(Into::into),
        }
    }

    /// Every page in one file: one TIFF of many pages.
    pub fn one_tiff(&self) -> bool {
        self.one_file && self.format == ExportFormat::Tiff && self.pages.len() > 1
    }

    /// What the dialog keeps for next time: not the pages.
    pub fn preferences(&self) -> ExportPreferences {
        ExportPreferences {
            format: self.format,
            dpi: self.dpi,
            colour: self.colour,
            quality: self.quality,
            tiff: self.tiff,
            one_file: self.one_file,
            naming: self.naming,
            annotations: self.annotations,
        }
    }
}

/// The Export as images dialog's choices used last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportPreferences {
    pub format: ExportFormat,
    pub dpi: u16,
    pub colour: ImageColour,
    pub quality: u8,
    pub tiff: TiffCompression,
    pub one_file: bool,
    pub naming: FileNaming,
    pub annotations: bool,
}

/// A page as it will be exported, for the dialog's preview.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportPreview {
    /// Names the image the page protocol serves (`/export/{token}`).
    pub token: u32,
    /// Its size in pixels.
    pub width: u32,
    pub height: u32,
    /// The page's file, in bytes; estimated for a page previewed at a lower resolution.
    #[ts(type = "number")]
    pub bytes: u64,
    /// The resolution the preview is drawn at: the one asked for, or lower for a page
    /// too large to preview at it.
    pub dpi: u16,
}

/// A page put on the clipboard as an image (section 6.14).
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CopiedPage {
    /// Its size in pixels.
    pub width: u32,
    pub height: u32,
    /// The resolution it was drawn at: the one Settings gives, or lower for a page too
    /// large to copy at it.
    pub dpi: u16,
}

/// Where the Save dialog said an export goes.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportTarget {
    /// The folder's name, as the dialog says it.
    pub folder: String,
    /// The files written: the first and the last, and how many.
    pub first: String,
    pub last: String,
    pub files: u32,
    /// Those already there, which the export would replace: up to three of their names,
    /// and how many.
    pub existing: Vec<String>,
    pub existing_count: u32,
}

/// Pages written so far.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportProgress {
    pub done: u32,
    pub total: u32,
}

/// An export done.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ExportDone {
    pub pages: u32,
    pub files: u32,
    /// The folder's name, and the first file's.
    pub folder: String,
    pub first: String,
    /// Names the first file for `export_show_in_folder`.
    pub token: u32,
}

/// What an exported image's file is (section 6.14, ADR 0035).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum EmbeddedKind {
    /// The image's own JPEG, copied.
    Jpeg,
    /// The image's own JPEG 2000, copied.
    Jpeg2000,
    /// The image decoded and written as PNG.
    Png,
}

impl From<pdf_core::export::embedded::ImageKind> for EmbeddedKind {
    fn from(k: pdf_core::export::embedded::ImageKind) -> Self {
        use pdf_core::export::embedded::ImageKind;
        match k {
            ImageKind::Jpeg => EmbeddedKind::Jpeg,
            ImageKind::Jpeg2000 { .. } => EmbeddedKind::Jpeg2000,
            ImageKind::Png => EmbeddedKind::Png,
        }
    }
}

/// An image the Images in the document dialog exports.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FoundImage {
    /// The page it is first drawn on (0-based), and which of that page's images it is
    /// (from 1).
    pub page: u32,
    pub index: u32,
    /// Its object number, and what tells it from other images: they name its thumbnail
    /// (`/embedded/{doc}/{num}/{key}`).
    pub num: i32,
    pub key: String,
    /// Its size in pixels, as written.
    pub width: u32,
    pub height: u32,
    pub kind: EmbeddedKind,
    /// Its file's size: exact for a copy, estimated for PNG.
    #[ts(type = "number")]
    pub bytes: u64,
}

/// The images on the pages chosen, as the dialog exports them.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImagesFound {
    pub images: Vec<FoundImage>,
    /// Times an image is drawn again, or an image alike: each is exported once.
    pub repeats: u32,
    /// Images smaller than the size asked for, left out (each counted once).
    pub small: u32,
}

/// What the Images in the document dialog asks for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImagesSettings {
    /// The pages, in order (0-based).
    pub pages: Vec<u32>,
    /// Leave out images narrower or lower than `min_side` pixels.
    pub skip_small: bool,
    pub min_side: u32,
    pub naming: FileNaming,
}

impl ImagesSettings {
    /// The smallest side an image exported has, if small ones are left out.
    pub fn min_side(&self) -> Option<u32> {
        self.skip_small.then_some(self.min_side)
    }

    /// What the dialog keeps for next time: not the pages.
    pub fn preferences(&self) -> ImagesPreferences {
        ImagesPreferences {
            skip_small: self.skip_small,
            min_side: self.min_side,
            naming: self.naming,
        }
    }
}

/// The Images in the document dialog's choices used last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImagesPreferences {
    pub skip_small: bool,
    pub min_side: u32,
    pub naming: FileNaming,
}

/// Images exported.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImagesDone {
    /// Files written.
    pub files: u32,
    /// Images that couldn't be read, left out.
    pub unreadable: u32,
    /// The folder's name, and the first file's.
    pub folder: String,
    pub first: String,
    /// Names the first file for `export_show_in_folder`.
    pub token: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Compress dialog's simple form sets black-and-white images from the colour
    /// settings (`simpleMono` in src/lib/features/compress/compress.ts): twice their
    /// resolution, at least 300 dpi, above one and a half times that. The presets agree, so
    /// choosing one in the simple form keeps its name.
    #[test]
    fn presets_are_what_the_simple_form_makes_of_them() {
        for preset in [
            CompressPreset::Lossless,
            CompressPreset::HighQuality,
            CompressPreset::Balanced,
            CompressPreset::Smallest,
        ] {
            let s = CompressSettings::of_preset(preset);
            assert_eq!(s.gray, s.color, "{preset:?}");
            let to = (s.color.downsample.to_dpi * 2).max(300);
            assert_eq!(s.mono.enabled, s.color.downsample.enabled, "{preset:?}");
            assert_eq!(s.mono.to_dpi, to, "{preset:?}");
            assert_eq!(s.mono.above_dpi, to * 3 / 2, "{preset:?}");
            assert_eq!(s.mono.method, s.color.downsample.method, "{preset:?}");
            pdf_core::compress::validate(&s.to_core()).unwrap();
        }
    }
}
