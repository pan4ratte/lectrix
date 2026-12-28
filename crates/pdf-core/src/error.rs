use thiserror::Error;

/// Errors produced by `pdf-core`.
#[derive(Debug, Error)]
pub enum Error {
    #[error("MuPDF error: {0}")]
    MuPdf(#[from] mupdf::Error),
    /// An error raised inside the FFI shim (`code` is MuPDF's FZ_ERROR_* value).
    #[error("MuPDF error {code}: {message}")]
    Ffi { code: i32, message: String },
    #[error("the document is not a PDF")]
    NotPdf,
    #[error("page {0} does not exist")]
    PageOutOfRange(usize),
    /// Crop margins that leave less than a page may have of page (0-based) `.0`.
    #[error("the crop margins leave too little of page {}", .0 + 1)]
    CropLeavesNothing(usize),
    #[error("nothing to undo")]
    NothingToUndo,
    #[error("nothing to redo")]
    NothingToRedo,
    #[error("MuPDF version mismatch: headers {headers}, library {library}")]
    VersionMismatch { headers: String, library: String },
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    #[error("{} is open in another program", .0.display())]
    TargetLocked(std::path::PathBuf),
    #[error("the document's worker thread has stopped")]
    ActorGone,
    #[error("the document is encrypted and needs a password")]
    PasswordRequired,
    #[error("the password does not open the document")]
    WrongPassword,
    #[error("the document's permissions do not allow this change")]
    NotPermitted,
    /// The document is open for reading only (a file that claims PDF/A, section 5.4)
    /// until editing is enabled.
    #[error("the form field is read-only")]
    FieldReadOnly,
    /// Characters no font Lectrix can write with has, or that need shaping it does not do
    /// yet (form fields, ADR 0038).
    #[error("these characters can't be written into the form field: {0}")]
    UnwritableText(String),
    /// The field's keystroke or validate script refused the value (it has told the user
    /// why through its own alert, ADR 0039).
    /// Fill & Sign text with characters Lectrix can't write (shaping, or no font).
    #[error("these characters can't be written on the page: {0}")]
    UnwritableItemText(String),
    #[error("the form's script refused the value")]
    ScriptRefused,
    /// A name a field can't be given (Prepare form): the reason, in plain words for the
    /// user ("Another field of another type is named “Text1”.").
    #[error("{0}")]
    FieldName(String),
    /// A format, check or calculation a field can't be given (Prepare form): the reason,
    /// in plain words for the user ("No field is named “Price”.").
    #[error("{0}")]
    Calculation(String),
    /// A file picked to import form data from that is not FDF or XFDF, or holds no values:
    /// the reason, in plain words for the user.
    #[error("{0}")]
    FormData(String),
    #[error("the document is open for reading only")]
    ReadOnly,
    /// The outline is malformed (a cycle, a shared item, an item that is not an indirect
    /// object): it is shown, but edits are refused.
    #[error("the document's bookmarks are damaged and cannot be edited")]
    DamagedOutline,
    /// The page tree is malformed (a cycle, a page listed twice, a page that is not an
    /// indirect object): the pages are shown, but moving and deleting them is refused.
    #[error("the document's page tree is damaged and its pages cannot be rearranged")]
    DamagedPageTree,
    /// An e-book that can be read only with its shop's key (DRM), given to Create PDF.
    #[error("the e-book is protected")]
    ProtectedBook,
    /// An e-book that can't be made into pages: what is wrong, for the log.
    #[error("the e-book is damaged: {0}")]
    DamagedBook(String),
    /// A certificate that can't be signed with, or a certificate file that can't be opened
    /// (section 6.17).
    #[error("{0}")]
    SigningCertificate(crate::signature::identity::Problem),
    /// A file too large for a signature's byte range as Lectrix writes and checks it.
    #[error("the file is too large to sign")]
    TooLargeToSign,
    /// The time server that was to confirm when a document was signed (section 6.17) gave no
    /// stamp, or not a good one; nothing was signed. Which and why, for the log.
    #[error("no time stamp: {0}")]
    TimeServer(String),
    /// The signature field is signed already, is gone, or is not one.
    #[error("the signature field can't be signed")]
    FieldNotToSign,
    /// A signature doesn't allow the change (section 6.17): a certification's limit, or a
    /// lock on the field named. It can still be made, breaking the signature
    /// (`Session::break_signatures`).
    #[error("a signature does not allow this change")]
    SignatureLimits { field: Option<String> },
    /// The user stopped a long operation (combining files), or said no when the system asked
    /// for a PIN.
    #[error("cancelled")]
    Cancelled,
    /// A file's security settings do not allow copying its pages into another document.
    #[error("{0} does not allow copying its pages")]
    CopyNotPermitted(String),
    /// A printer is not there any more, or it or the system refused the job (section
    /// 6.12). `detail` is for the log.
    #[error("printing on {printer} failed: {detail}")]
    Printer { printer: String, detail: String },
    /// The document's permissions do not allow printing it.
    #[error("the document does not allow printing")]
    PrintNotAllowed,
    /// A page exported as an image would have more pixels than its format, or Lectrix,
    /// takes (section 6.14).
    #[error("page {page} would be {width} x {height} pixels, too large for {format}")]
    PageTooLarge {
        /// 0-based.
        page: usize,
        width: u32,
        height: u32,
        format: &'static str,
    },
    /// An image encoder failed. `detail` is for the log.
    #[error("the page couldn't be written as {format}: {detail}")]
    Encode {
        format: &'static str,
        detail: String,
    },
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
