//! Selecting and copying the text of a PDF in the viewer (PDF22, #425): the pointer over the text,
//! the selection painted over the pages, Ctrl+A and Ctrl+C, the right-click menu's Copy the text
//! and Select all the text. Called from the column (`pdf_column_view`), the PDF's keys
//! (`pdf_view::pdf_keys`), the keyboard before egui (`input_hook`), the viewer's double click and
//! menu (`viewer`, `browser::viewer_menu`, `Act::PdfCopyText`, `Act::PdfSelectAll`). To be written:
//! for now each call does nothing. The logic is in `pdf_select.rs` and `pdf_text.rs`.
#![allow(dead_code, reason = "selecting the text of a PDF, still to come (#425)")]

use eframe::egui;

use crate::App;
use crate::browser::MenuItem;
use crate::pdf_text::{TextAnswer, TextAsk};

/// The texts of selecting and copying (Piero, 7/12 20:15): a document without text (also for
/// Ctrl+F), copying forbidden by its author, the text copied, the gathering of Select all.
pub(crate) const NO_TEXT: &str = "pdf-no-text";
pub(crate) const COPY_DENIED: &str = "pdf-copy-denied";
pub(crate) const COPIED: &str = "pdf-copied";
pub(crate) const SELECT_ALL_BUSY: &str = "pdf-select-all-busy";
/// The right-click menu's entries (`pdf_menu_items`).
pub(crate) const COPY_TEXT: &str = "pdf-ctx-copy-text";
pub(crate) const SELECT_ALL: &str = "pdf-ctx-select-all";

impl App {
    /// In the column of the PDF at `path`, before it moves the pages: the pointer over the text
    /// (`pdf_view::Open::on_screen`, the pages as drawn in the last pass) selects, by dragging or
    /// with a double click on a word. True: the pointer is the selection's, the column does not
    /// move the pages with it.
    pub(crate) fn pdf_select_pointer(&mut self, _ui: &egui::Ui, _response: &egui::Response, _path: &str) -> bool {
        false
    }

    /// Over the pages of the PDF at `path` drawn in `view`, after them: the text selected.
    pub(crate) fn pdf_select_paint(&mut self, _ui: &egui::Ui, _view: egui::Rect, _path: &str) {}

    /// The keys of the PDF open in the viewer (from `pdf_keys`, the viewer having the keyboard):
    /// Ctrl+A selects all its text.
    pub(crate) fn pdf_select_keys(&mut self, _ctx: &egui::Context) {}

    /// What the keyboard gives before egui (`input_hook`), the viewer on a PDF or not: Ctrl+C with
    /// text selected copies it, taken out of `raw_input` so that it does not copy the file
    /// (`Act::Copy`); without a selection, or with a text box having the keyboard, it is left.
    pub(crate) fn pdf_select_input(&mut self, _ctx: &egui::Context, _raw_input: &mut egui::RawInput) {}

    /// The double click of the viewer was on the text, a word selected: not the viewer's (back to
    /// the grid or full screen).
    pub(crate) fn pdf_takes_double_click(&self) -> bool {
        false
    }

    /// The viewer's right-click menu on a PDF, after Full screen: Copy the text (`COPY_TEXT`, with
    /// text selected) and Select all the text (`SELECT_ALL`), `Act::PdfCopyText` and
    /// `Act::PdfSelectAll`. None until they work.
    pub(crate) fn pdf_menu_items(&self) -> Vec<MenuItem> {
        Vec::new()
    }

    /// Copy the text, from the right-click menu.
    pub(crate) fn pdf_copy_text(&mut self, _ctx: &egui::Context) {}

    /// Select all the text, from the right-click menu.
    pub(crate) fn pdf_select_all(&mut self) {}

    /// The answer to `ask` about the text of the PDF at `path` (`pdf_view::pdf_text_arrived`):
    /// selecting takes those it asked (`TextAsk::Text`), the others are for finding.
    pub(crate) fn pdf_select_got(&mut self, _path: &str, _ask: &TextAsk, _answer: &Result<TextAnswer, String>) {}
}
