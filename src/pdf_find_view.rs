//! Ctrl+F in a PDF in the viewer (PDF22, #425): its box at the top of the viewer, Enter and
//! Shift+Enter, Esc, what was found painted over the pages. Called from the bar of the PDF
//! (`pdf_view::pdf_bar`), its keys (`pdf_keys`), the keyboard before egui (`input_hook`), the
//! column (`pdf_column_view`) and the Keys list ("Now", `keys_list`). To be written: for now each
//! call does nothing. The logic is in `pdf_find.rs`.
//!
//! egui's traps (checked on 7/12): Esc takes the keyboard from a text box before the viewer reads
//! the keys, so it is caught in `pdf_find_input`, as the address bar's (`address_complete::keys`);
//! Enter takes it from a box of one line, also with Shift, so the box takes it back.
#![allow(dead_code, reason = "searching the text of a PDF, still to come (#425)")]

use eframe::egui;

use crate::App;
use crate::pdf_text::{TextAnswer, TextAsk};

/// The texts of the search (Piero, 7/12 20:15); "no text" is selecting's (`pdf_select_view::NO_TEXT`).
pub(crate) const HINT: &str = "pdf-find-hint";
pub(crate) const COUNT: &str = "pdf-find-count";
pub(crate) const SEARCHING: &str = "pdf-find-searching";
pub(crate) const NONE: &str = "pdf-find-none";
pub(crate) const PREV: &str = "pdf-find-prev";
pub(crate) const NEXT: &str = "pdf-find-next";
pub(crate) const CLOSE: &str = "pdf-find-close";

impl App {
    /// The keys of the PDF open in the viewer (from `pdf_keys`): Ctrl+F opens the box.
    pub(crate) fn pdf_find_keys(&mut self, _ctx: &egui::Context) {}

    /// What the keyboard gives before egui (`input_hook`): with the box open, Esc closes it, Enter
    /// and Shift+Enter go to the next and the previous result.
    pub(crate) fn pdf_find_input(&mut self, _ctx: &egui::Context, _raw_input: &mut egui::RawInput) {}

    /// The box, at the top of the viewer's rectangle `rect`, while it is open.
    pub(crate) fn pdf_find_box(&mut self, _ui: &egui::Ui, _rect: egui::Rect) {}

    /// Over the pages of the PDF at `path` drawn in `view`, before the selection: what was found.
    pub(crate) fn pdf_find_paint(&mut self, _ui: &egui::Ui, _view: egui::Rect, _path: &str) {}

    /// The box is open: its keys in the Keys list, under "Now".
    pub(crate) fn pdf_find_open(&self) -> bool {
        false
    }

    /// The answer to `ask` about the text of the PDF at `path` (`pdf_view::pdf_text_arrived`):
    /// finding takes those it asked (`TextAsk::Find`).
    pub(crate) fn pdf_find_got(&mut self, _path: &str, _ask: &TextAsk, _answer: &Result<TextAnswer, String>) {}
}
