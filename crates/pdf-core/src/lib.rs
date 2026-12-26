//! All PDF logic for Lectrix. No Tauri dependency.

pub mod annot;
pub mod compare;
pub mod compress;
pub mod create;
pub mod crop;
pub mod docinfo;
pub mod error;
pub mod export;
pub mod ffi;
pub mod fillsign;
pub mod flatten;
pub mod fold;
pub mod fonts;
pub mod forms;
pub mod geometry;
pub mod labels;
mod legacy_cyrillic;
pub mod links;
pub mod merge;
pub mod objects;
pub mod ops;
pub mod organize;
pub mod outline;
pub mod pages;
pub mod platform;
pub mod presentation;
pub mod print;
pub mod properties;
pub mod protection;
pub mod render;
pub mod save;
pub mod session;
pub mod signature;
pub mod testgen;
pub mod text;
pub mod unprotect;

pub use error::{Error, Result};

// libjpeg, which Compress's encoder calls from the C shim (ADR 0027).
use mozjpeg_sys as _;
