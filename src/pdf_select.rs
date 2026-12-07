//! Selecting and copying the text of a PDF's pages (PDF22, #425), without the interface: what is
//! selected in an open PDF. To be written; the interface is in `pdf_select_view.rs`, the text of
//! the pages and the logic it rests on (character under a point, word, text to copy) in
//! `pdf_text.rs`.
#![allow(dead_code, reason = "selecting the text of a PDF, still to come (#425)")]

/// What is selected in an open PDF (`pdf_view::Open::select`): nothing yet.
#[derive(Default)]
pub(crate) struct Selection {}
