//! PDF pages through the PDF engine (#396): a program of ours downloaded as an add-on
//! (`component::PDF`), with PDFium and, for the files PDFium cannot open, hayro. It runs on its
//! own, so a file that crashes it does not bring EyeCanSee down. Off in the public packages until
//! it is finished (feature `pdf`).
//!
//! The functions block: they are called from the loader's threads, with the path of a local file
//! (one from a phone or a server goes to a temporary copy first, as for the CAD engine). Errors
//! are `(Fluent id, detail)`.
#![allow(dead_code, reason = "called by the grid and the viewer, still to come (#396)")]

use std::path::Path;

/// The error without the engine: the grid and the viewer offer the download.
pub(crate) const MISSING: &str = "pdf-engine-missing";

/// The engine is installed and can be used.
pub(crate) fn available() -> bool {
    false
}

/// How many pages the PDF at `path` has.
pub(crate) fn page_count(_path: &Path) -> Result<u32, (String, String)> {
    Err((MISSING.to_string(), String::new()))
}

/// Page `page` (from 0) of the PDF at `path`, at most `max_side` pixels on its longer side.
pub(crate) fn render(_path: &Path, _page: u32, _max_side: u32) -> Result<image::RgbaImage, (String, String)> {
    Err((MISSING.to_string(), String::new()))
}
