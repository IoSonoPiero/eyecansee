//! The editor's page once its picture is read: Undo, Redo and the properties at the top, the
//! status at the bottom, the tools' column on the left or over the picture, the canvas in the
//! middle, and what their buttons and keys asked for.
//! Moved out of `App::edit_page` (audit 5.16).

use eframe::egui;

use super::{Ask, Window, canvas, tools};
use crate::App;

impl App {
    /// The page drawn with the picture `tex`; `true` when Close was asked for.
    pub(super) fn edit_page_shown(&mut self, ui: &mut egui::Ui, w: &mut Window, tex: crate::mipmap::Picture) -> bool {
        let mut close = false;
        w.refresh_previews(ui.input(|i| i.pointer.any_down()));
        let mut ask = self.edit_keys(ui.ctx(), w);
        let floor = w.props_floor(ui.available_width(), None);
        let top = egui::Panel::top("edit-tools").min_size(floor).show(ui, |ui| ask = self.edit_top_bar(ui, w).or(ask.take()));
        w.props_floor(ui.available_width(), Some(top.response.rect.height()));
        // I where the bar has no eyedropper (Select with nothing selected, a filter, Crop):
        // dropped, or it turned the eyedropper on later with a drawing tool, and a second I off
        // again ("only the +").
        w.ask_pick = None;
        let bar = egui::Frame::side_top_panel(ui.style()).fill(crate::theme::solid(ui.visuals()));
        let status = egui::Panel::bottom("edit-status").frame(bar).show(ui, |ui| self.edit_status(ui, w));
        // The keys of the tool in use: listed while the button is pointed at, or until it is
        // clicked again.
        if status.inner.clicked() {
            w.keys_open = !w.keys_open;
        }
        if w.keys_open || status.inner.hovered() {
            self.keys_window(ui.ctx(), &tools::keys_ids(w.tool), status.response.rect.top());
        }
        // Undo, Redo from the keys or the bars: the photo at the size they take it back to.
        w.follow_size(ui.ctx());
        let tex = match &w.original {
            Some(Ok((_, tex, _))) => tex.clone(),
            _ => tex,
        };
        let column = self.tools_column(ui, w);
        let area = ui.available_rect_before_wrap();
        let stage = egui::Frame::NONE.fill(crate::theme::stage(ui.visuals()));
        egui::CentralPanel::default().frame(stage).show(ui, |ui| canvas(ui, w, &tex, ui.available_size()));
        self.tools_palette(ui.ctx(), w, area, column);
        self.resize_window(ui.ctx(), w);
        match if std::mem::take(&mut w.save_as) { Some(Ask::SaveAs) } else { ask } {
            Some(Ask::Save) => self.edit_prepare(ui.ctx(), w, false),
            Some(Ask::Overwrite) => self.edit_prepare(ui.ctx(), w, true),
            Some(Ask::SaveAs) => w.saving_as = self.rotate_save_as(ui.ctx(), w),
            Some(Ask::Close) => close = true,
            Some(Ask::Options) => self.open_options(),
            None => {}
        }
        w.fit_bubbles();
        self.settle(ui.ctx(), w);
        close
    }
}
