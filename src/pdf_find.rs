//! Ctrl+F in a PDF (PDF22, #425), without the interface: the search under way, its results and the
//! one shown. To be written; the interface is in `pdf_find_view.rs`, the engine's answers in
//! `pdf_text.rs` (`FoundBlock`, asked as `TextAsk::Find`).
#![allow(dead_code, reason = "searching the text of a PDF, still to come (#425)")]

/// The search in the PDF open in the viewer (`pdf_view::State::find`): nothing yet.
#[derive(Default)]
pub(crate) struct Find {}
