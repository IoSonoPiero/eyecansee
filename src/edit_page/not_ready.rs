//! The editor's page while its image is being read, and when it cannot be: the wait, or why, with
//! Close.

use eframe::egui;

use super::{ANIMATED, Window};
use crate::{App, source};

impl App {
    /// Why the picture cannot be edited, when it could not be read and nothing was changed: the
    /// page closes and says it in the bar. Not when it is too large (`big_picture_page` asks).
    pub(super) fn edit_unreadable(&self, w: &Window) -> Option<String> {
        let Some(Err(e)) = &w.original else { return None };
        if w.changed() || crate::view_memory::need_of(e).is_some() {
            return None;
        }
        // Without the Markdown of the message windows: the bar showed its asterisks.
        let animated = || crate::save_dialogs::plain(&self.i18n.t_args("edit-animated", &[("name", source::name(&w.path))]));
        Some(if e == ANIMATED { animated() } else { self.i18n.cannot_load(source::name(&w.path), e) })
    }

    /// The image being read, or why it cannot be edited, with Close; `false` once Close is clicked.
    pub(super) fn edit_not_ready(&self, ui: &mut egui::Ui, w: &Window) -> bool {
        egui::Frame::central_panel(ui.style()).show(ui, |ui| self.not_ready_inside(ui, w)).inner
    }

    fn not_ready_inside(&self, ui: &mut egui::Ui, w: &Window) -> bool {
        // The whole page: the frame was only as tall as its lines, the rest of it left bare
        // (half the window white, half black, while loading).
        ui.set_min_size(ui.available_size());
        let mut open = true;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                open = !ui.add(crate::icons::button(ui, crate::icons::Line::Close)).on_hover_text(format!("{} (Esc)", self.i18n.t("rc-close"))).clicked();
            });
        });
        match &w.original {
            // Too large for the memory: the question is over the page (`edit_page`).
            Some(Err(e)) if crate::view_memory::need_of(e).is_some() => {}
            Some(Err(e)) if e == ANIMATED => {
                crate::error_bar::inline(ui, &crate::save_dialogs::plain(&self.i18n.t_args("edit-animated", &[("name", source::name(&w.path))])));
            }
            Some(Err(e)) => {
                crate::error_bar::inline(ui, &self.i18n.cannot_load(source::name(&w.path), e));
            }
            _ => {
                crate::theme::loading(ui, self.i18n.t("loading-file"), None);
            }
        }
        open
    }
}
