//! Platform-specific services `pdf-core` needs, behind traits (AGENTS.md section 2), so
//! macOS and Linux can be added without touching the code that uses them. The app crate
//! has its own `platform` module for windowing; this one serves the PDF engine.

use crate::fonts::index::FontFace;
use crate::print::{PrintSetup, Sheet, Target};
use crate::signature::KeyKind;
use crate::signature::x509::Certificate;

#[cfg(any(unix, test))]
mod cups;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
mod windows_keys;
#[cfg(windows)]
mod windows_print;
#[cfg(windows)]
mod windows_trust;

/// Lists the fonts installed on the system (ADR 0005).
pub trait SystemFonts: Send + Sync {
    /// Every installed face, without opening font files where the platform allows it.
    fn installed_faces(&self) -> Result<Vec<FontFace>, String>;
}

/// The font source of the platform this build runs on.
pub fn system_fonts() -> &'static dyn SystemFonts {
    #[cfg(windows)]
    {
        &windows::DirectWrite
    }
    #[cfg(not(windows))]
    {
        &ScannedFonts
    }
}

/// Linux and macOS (ADR 0046): fontconfig's list where `fc-list` runs, else the font files
/// of the system's font folders, read for their names (`fonts::scan`).
#[cfg(not(windows))]
struct ScannedFonts;

#[cfg(not(windows))]
impl SystemFonts for ScannedFonts {
    fn installed_faces(&self) -> Result<Vec<FontFace>, String> {
        #[cfg(not(target_os = "macos"))]
        if let Some(faces) = fc_list() {
            return Ok(faces);
        }
        Ok(crate::fonts::scan::scan_dirs(&font_dirs()))
    }
}

/// The faces fontconfig knows, from its cache through `fc-list`; `None` without it.
#[cfg(all(not(windows), not(target_os = "macos")))]
fn fc_list() -> Option<Vec<FontFace>> {
    let out = std::process::Command::new("fc-list")
        .arg("--format")
        .arg(crate::fonts::scan::FC_LIST_FORMAT)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let faces = crate::fonts::scan::parse_fc_list(&String::from_utf8_lossy(&out.stdout));
    (!faces.is_empty()).then_some(faces)
}

/// The folders fonts are installed in: the system's, then the user's.
#[cfg(not(windows))]
fn font_dirs() -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let (system, user): (&[&str], &[&str]) = (
        &["/System/Library/Fonts", "/Library/Fonts"],
        &["Library/Fonts"],
    );
    #[cfg(not(target_os = "macos"))]
    let (system, user): (&[&str], &[&str]) = (
        &["/usr/share/fonts", "/usr/local/share/fonts"],
        &[".local/share/fonts", ".fonts"],
    );
    let mut dirs: Vec<PathBuf> = system.iter().map(PathBuf::from).collect();
    #[cfg(not(target_os = "macos"))]
    if let Some(data) = std::env::var_os("XDG_DATA_HOME") {
        dirs.push(PathBuf::from(data).join("fonts"));
    }
    if let Some(home) = home {
        dirs.extend(user.iter().map(|d| home.join(d)));
    }
    dirs
}

/// TrueType font files that systems of this platform keep in known places, for text
/// Lectrix writes where a document has no font for it (form fields, ADR 0038), tried after
/// the installed-font index. A font of `look` comes first; files that are missing are
/// passed over. Windows lists none: its index has every installed font.
pub fn fallback_font_files(look: crate::fonts::fallback::Look) -> Vec<&'static str> {
    #[cfg(unix)]
    use crate::fonts::fallback::Look;
    #[cfg(target_os = "macos")]
    let (by_look, rest): (&[&str], &[&str]) = (
        match look {
            Look::Sans => &[
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "/Library/Fonts/Arial.ttf",
            ],
            Look::Serif => &["/System/Library/Fonts/Supplemental/Times New Roman.ttf"],
            Look::Mono => &["/System/Library/Fonts/Supplemental/Courier New.ttf"],
        },
        &[
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            "/Library/Fonts/Arial Unicode.ttf",
            "/System/Library/Fonts/Supplemental/Tahoma.ttf",
        ],
    );
    #[cfg(all(unix, not(target_os = "macos")))]
    let (by_look, rest): (&[&str], &[&str]) = (
        match look {
            Look::Sans => &[
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
                "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
                "/usr/share/fonts/TTF/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
            ],
            Look::Serif => &[
                "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf",
                "/usr/share/fonts/liberation-serif-fonts/LiberationSerif-Regular.ttf",
                "/usr/share/fonts/liberation-serif/LiberationSerif-Regular.ttf",
                "/usr/share/fonts/TTF/LiberationSerif-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
                "/usr/share/fonts/dejavu-serif-fonts/DejaVuSerif.ttf",
                "/usr/share/fonts/TTF/DejaVuSerif.ttf",
            ],
            Look::Mono => &[
                "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
                "/usr/share/fonts/liberation-mono-fonts/LiberationMono-Regular.ttf",
                "/usr/share/fonts/liberation-mono/LiberationMono-Regular.ttf",
                "/usr/share/fonts/TTF/LiberationMono-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
                "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono.ttf",
                "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            ],
        },
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
            "/usr/share/fonts/google-droid-sans-fonts/DroidSansFallbackFull.ttf",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
            "/usr/share/fonts/wqy-microhei/wqy-microhei.ttc",
        ],
    );
    #[cfg(not(unix))]
    let (by_look, rest): (&[&str], &[&str]) = {
        let _ = look;
        (&[], &[])
    };
    by_look.iter().chain(rest).copied().collect()
}

/// A printer the system has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrinterEntry {
    pub name: String,
    /// The system's default printer.
    pub default: bool,
}

/// A paper size a printer takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Paper {
    /// The printer's own id for it.
    pub id: i32,
    pub name: String,
    /// In points, portrait.
    pub width: f32,
    pub height: f32,
}

/// What a printer can do, with its current settings.
#[derive(Debug, Clone, PartialEq)]
pub struct PrinterCapabilities {
    pub papers: Vec<Paper>,
    /// The paper it is set to.
    pub paper: Option<i32>,
    /// It prints on both sides.
    pub duplex: bool,
    /// It prints in colour.
    pub colour: bool,
    /// The printer was last set to print on both sides (its driver's settings).
    pub duplex_on: bool,
}

/// The printers of the system, and printing on them (section 6.12, ADR 0028).
pub trait Printers: Send + Sync {
    fn list(&self) -> crate::Result<Vec<PrinterEntry>>;
    fn capabilities(&self, printer: &str) -> crate::Result<PrinterCapabilities>;
    /// The sheet `paper` (the printer's current one for `None`) gives, in portrait or
    /// landscape: its size and its printable area.
    fn sheet(&self, printer: &str, paper: Option<i32>, landscape: bool) -> crate::Result<Sheet>;
    /// The printer's own settings dialog exists (a driver's, on Windows).
    fn has_settings_dialog(&self) -> bool {
        false
    }
    /// Shows the printer's own settings dialog over the window `parent` (a raw window
    /// handle); its settings are kept for the jobs that follow while Lectrix runs. False if
    /// it was cancelled.
    fn settings_dialog(&self, _printer: &str, _parent: Option<isize>) -> crate::Result<bool> {
        Ok(false)
    }
    /// Starts a job on `printer`.
    fn start(&self, printer: &str, setup: &PrintSetup) -> crate::Result<Box<dyn Target>>;
}

/// The printers of the platform this build runs on.
pub fn printers() -> &'static dyn Printers {
    #[cfg(windows)]
    {
        &windows_print::GDI
    }
    #[cfg(unix)]
    {
        &cups::Cups
    }
    #[cfg(not(any(windows, unix)))]
    {
        &NoPrinters
    }
}

#[cfg(not(any(windows, unix)))]
struct NoPrinters;

#[cfg(not(any(windows, unix)))]
impl Printers for NoPrinters {
    fn list(&self) -> crate::Result<Vec<PrinterEntry>> {
        Ok(Vec::new())
    }
    fn capabilities(&self, printer: &str) -> crate::Result<PrinterCapabilities> {
        Err(crate::Error::Printer {
            printer: printer.into(),
            detail: "no printing on this platform".into(),
        })
    }
    fn sheet(&self, printer: &str, _paper: Option<i32>, _landscape: bool) -> crate::Result<Sheet> {
        Err(crate::Error::Printer {
            printer: printer.into(),
            detail: "no printing on this platform".into(),
        })
    }
    fn start(&self, printer: &str, _setup: &PrintSetup) -> crate::Result<Box<dyn Target>> {
        Err(crate::Error::Printer {
            printer: printer.into(),
            detail: "no printing on this platform".into(),
        })
    }
}

/// The certificates this system trusts (section 6.17, ADR 0051).
pub fn trust_store() -> &'static dyn crate::signature::trust::TrustStore {
    #[cfg(windows)]
    {
        &windows_trust::WindowsStore
    }
    #[cfg(not(windows))]
    {
        &NativeRoots
    }
}

/// The certificates the system keeps with their private keys, and signing with them (section
/// 6.17, ADR 0053). A key never enters Lectrix.
pub trait KeyStore: Send + Sync {
    /// The certificates with a private key. Asks the user for nothing, so whether a key can
    /// be used now (its card is there) isn't known.
    fn list(&self) -> Vec<Certificate>;
    /// The certificates between `certificate` and the one at the top, as far as the system
    /// knows them offline.
    fn issuers(&self, certificate: &Certificate, at: i64) -> Vec<Certificate>;
    /// Signs `digest`, a hash by `kind.hash()`: an RSA signature (PKCS #1 v1.5), or ECDSA's
    /// two numbers one after the other. The system may ask the user for a PIN or permission,
    /// over `window` (a raw window handle), and this waits: [`crate::Error::Cancelled`] if
    /// they say no.
    fn sign(
        &self,
        certificate: &Certificate,
        kind: KeyKind,
        digest: &[u8],
        window: Option<isize>,
    ) -> crate::Result<Vec<u8>>;
}

/// The keys of the platform this build runs on: Windows' certificate store; elsewhere none.
pub fn key_store() -> &'static dyn KeyStore {
    #[cfg(windows)]
    {
        &windows_keys::WindowsKeys
    }
    #[cfg(not(windows))]
    {
        &NoKeys
    }
}

/// Signs as with a key only the older CryptoAPI knows, which a computer that runs the tests
/// may not have.
#[cfg(windows)]
#[doc(hidden)]
pub fn sign_through_cryptoapi(
    certificate: &Certificate,
    kind: KeyKind,
    digest: &[u8],
) -> crate::error::Result<Vec<u8>> {
    windows_keys::through_cryptoapi(certificate, kind, digest)
}

#[cfg(not(windows))]
struct NoKeys;

#[cfg(not(windows))]
impl KeyStore for NoKeys {
    fn list(&self) -> Vec<Certificate> {
        Vec::new()
    }
    fn issuers(&self, _: &Certificate, _: i64) -> Vec<Certificate> {
        Vec::new()
    }
    fn sign(
        &self,
        _: &Certificate,
        _: KeyKind,
        _: &[u8],
        _: Option<isize>,
    ) -> crate::Result<Vec<u8>> {
        Err(crate::signature::identity::Problem::NoKey.into())
    }
}

/// Linux and macOS: the roots the system lists, followed by Lectrix's own chain building.
#[cfg(not(windows))]
struct NativeRoots;

#[cfg(not(windows))]
impl NativeRoots {
    fn reach(
        leaf: &Certificate,
        others: &[Certificate],
        at: i64,
    ) -> crate::signature::trust::Judged {
        static ROOTS: std::sync::OnceLock<Vec<Certificate>> = std::sync::OnceLock::new();
        let roots = ROOTS.get_or_init(|| {
            rustls_native_certs::load_native_certs()
                .certs
                .iter()
                .filter_map(|der| Certificate::parse(der.as_ref()))
                .collect()
        });
        crate::signature::trust::reach(leaf, others, at, roots)
    }
}

#[cfg(not(windows))]
impl crate::signature::trust::TrustStore for NativeRoots {
    fn judge(
        &self,
        leaf: &Certificate,
        others: &[Certificate],
        at: i64,
    ) -> crate::signature::trust::Identity {
        NativeRoots::reach(leaf, others, at).identity
    }

    fn path(&self, leaf: &Certificate, others: &[Certificate], at: i64) -> Vec<Certificate> {
        NativeRoots::reach(leaf, others, at).path
    }
}
