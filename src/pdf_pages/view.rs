//! The page of `pdf_pages` drawn: the bar of its commands and the small pictures of the pages
//! (`small_pages`), asked by page of the file, turned here.

use eframe::egui;

use super::Page;
use crate::i18n::I18n;

pub(super) fn page(ui: &mut egui::Ui, _page: &mut Page, _i18n: &I18n) {
    egui::CentralPanel::default().show(ui, |_| {});
}
