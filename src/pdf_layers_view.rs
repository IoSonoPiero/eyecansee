//! The layers panel of a PDF in the viewer (PDF38), on the right of the pages: the layers in the
//! order the file gives, under their titles, a box each (none for a locked layer, nor for a file
//! the engine cannot change), All on and All off; opened and closed with the status bar's Layers
//! button and Ctrl+L, as a drawing's. What is chosen is kept while EyeCanSee stays open; the file
//! is not changed. A PDF without layers has neither button nor panel. The logic is in
//! `pdf_layers.rs`.

use eframe::egui;

use crate::App;
use crate::pdf_layers::{Known, Layers};

/// How far in a row goes for each step of depth.
const INDENT: f32 = 16.0;

impl App {
    /// The layers of the PDF open in the viewer, when it has them (or seems to, `OldEngine`).
    pub(crate) fn pdf_layers(&self) -> Option<&Known> {
        let path = self.pdf_open()?;
        self.pdf.docs.get(&path)?.layers.as_ref()
    }

    /// The panel is on screen: one panel at the right at a time, so not while the search and its
    /// results are open; it comes back when the search closes.
    pub(crate) fn pdf_layers_shown(&self) -> bool {
        self.pdf.layers_panel && self.pdf_layers().is_some() && !self.pdf_find_open()
    }

    /// The Layers button, Ctrl+L or the View menu on the PDF open: its panel shown or closed (the
    /// search closed when it hides the panel); false when the PDF open has no layers (a drawing's
    /// then, `layers_clicked`).
    pub(crate) fn pdf_layers_toggle(&mut self) -> bool {
        if self.pdf_layers().is_none() {
            return false;
        }
        let shown = self.pdf_layers_shown();
        if !shown && self.pdf_find_open() {
            self.pdf_find_stop();
        }
        self.pdf.layers_panel = !shown;
        true
    }

    /// Ctrl+L on a PDF with layers: the panel.
    pub(crate) fn pdf_layers_keys(&mut self, ctx: &egui::Context) {
        if self.pdf_layers().is_some() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::L)) {
            self.pdf_layers_toggle();
        }
    }

    /// The panel, while shown on a PDF with layers: drawn, what is changed drawn again.
    pub(crate) fn pdf_layers_panel(&mut self, ui: &mut egui::Ui) {
        let (Some(path), Some(known)) = (self.pdf_open(), self.pdf_layers().cloned()) else { return };
        if !self.pdf_layers_shown() {
            return;
        }
        let (mut close, mut changed) = (false, None);
        let range = egui::Rangef::new(crate::pdf_find_list::PANEL_LEAST, crate::pdf_find_list::panel_most(ui.available_width()));
        egui::Panel::right("pdf-layers").resizable(true).default_size(240.0).size_range(range).show(ui, |ui| close = self.pdf_layers_ui(ui, &known, &mut changed));
        if close {
            self.pdf.layers_panel = false;
        }
        if let Some(l) = changed {
            self.pdf_layers_set(&path, l);
            ui.ctx().request_repaint();
        }
    }

    /// The layers of `path` now `l`: its pages drawn again when other layers are hidden, those
    /// drawn kept on screen until then (P70). The first page shown with the file's picture
    /// (`pdf_paint`, only with the file's layers) keeps it as its own until its new one comes.
    fn pdf_layers_set(&mut self, path: &str, l: Layers) {
        self.pdf.layers_chosen.insert((self.base.clone(), path.to_string()), l.clone());
        let file = self.viewing.and_then(|i| self.full.get(&i)).and_then(|p| p.as_ref().ok()).cloned();
        let Some(open) = self.pdf.docs.get_mut(path) else { return };
        let before = open.hidden();
        open.layers = Some(Known::Some(l));
        if open.hidden() != before {
            if before.is_none()
                && let Some(p) = file
            {
                open.pages.entry(0).or_default().picture.get_or_insert(p);
            }
            open.layers_changed();
        }
    }

    /// The panel's title and rows; true when closed with its ✕. A row changed puts the layers as
    /// they are then in `changed`.
    fn pdf_layers_ui(&self, ui: &mut egui::Ui, known: &Known, changed: &mut Option<Layers>) -> bool {
        let t = |id: &str| self.i18n.t(id);
        let mut close = false;
        ui.horizontal(|ui| {
            ui.strong(t("cad-layers-title"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = ui.small_button("✕").on_hover_text(t("cad-layers-close")).clicked();
            });
        });
        let l = match known {
            Known::OldEngine => {
                ui.label(t(crate::pdf_layers::OLD));
                return close;
            }
            Known::Some(l) => l,
        };
        if l.changeable {
            ui.horizontal(|ui| {
                for (label, on) in [("cad-layers-all-on", true), ("cad-layers-all-off", false)] {
                    if ui.button(t(label)).clicked() {
                        let mut l = l.clone();
                        l.all(on);
                        *changed = Some(l);
                    }
                }
            });
        } else {
            ui.weak(t("pdf-layers-fixed"));
        }
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for r in &l.rows {
                ui.horizontal(|ui| {
                    ui.add_space(r.depth as f32 * INDENT);
                    let Some(ocg) = r.ocg else {
                        ui.strong(&r.name);
                        return;
                    };
                    let mut on = r.on;
                    let free = l.changeable && !r.locked;
                    let box_ = ui.add_enabled(free, egui::Checkbox::new(&mut on, &r.name));
                    let box_ = if r.locked { box_.on_disabled_hover_text(t("pdf-layers-locked")) } else { box_ };
                    if box_.changed() {
                        let mut l = l.clone();
                        l.set(ocg, on);
                        *changed = Some(l);
                    }
                });
            }
        });
        close
    }
}

#[cfg(test)]
#[path = "pdf_layers_view_tests.rs"]
mod tests;
