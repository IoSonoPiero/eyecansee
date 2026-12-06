//! The CAD engine (`component::OCCT`, for STEP, IGES and BREP) offered for download: a card in
//! the viewer on such a file, and a red button in the menu bar while the open folder has some.
//! Once downloaded it is used straight away: the thumbnails of those files are made again, and so
//! is the model open in the viewer.

use eframe::egui::{self, Color32};

use crate::App;

/// Where the download is.
pub(crate) enum State {
    Missing,
    Downloading(u64),
    Failed(String),
}

/// Where the download in `slot` is. When it has just ended well, `slot` is emptied and the second
/// value is true: the caller uses the engine straight away.
pub(crate) fn download_state(slot: &mut crate::downloads::Slot, ctx: &egui::Context) -> (State, bool) {
    let Some(d) = slot else { return (State::Missing, false) };
    let done = d.done.load(std::sync::atomic::Ordering::Relaxed);
    let result = d.result.lock().unwrap().clone();
    match result {
        None => {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
            (State::Downloading(done), false)
        }
        Some(Err(e)) => (State::Failed(e), false),
        Some(Ok(())) => {
            *slot = None;
            ctx.request_repaint();
            (State::Downloading(done), true)
        }
    }
}

impl App {
    fn cad_engine_state(&mut self, ctx: &egui::Context) -> State {
        let (state, ended) = download_state(&mut self.downloads.cad, ctx);
        if ended {
            // There now: the thumbnails that failed without it are made again, only those.
            // Redoing them all read every other file of the folder again (a phone, 2026-11-08).
            let models = self.files().iter().filter(|f| crate::occt::is_occt(&f.path)).map(|f| f.path.clone()).collect();
            self.on_forgotten(models);
            // The viewer kept its failed load and showed the old error (#102): read again.
            drop_missing(&mut self.full, crate::occt::MISSING);
        }
        state
    }

    fn cad_engine_download(&mut self, ctx: &egui::Context) {
        let Some(c) = crate::component::OCCT else { return };
        let ctx = ctx.clone();
        self.downloads.cad = Some(crate::component::start(c, move || ctx.request_repaint()));
    }

    /// In the viewer, on a STEP, IGES or BREP file without the engine.
    pub(crate) fn cad_engine_card(&mut self, ui: &mut egui::Ui) {
        let Some(c) = crate::component::OCCT else { return };
        let state = self.cad_engine_state(ui.ctx());
        let ask = crate::component::button_id(&c, "cad-engine-ask", "cad-engine-ask-update");
        let button = crate::component::button_id(&c, "cad-engine-button", "cad-engine-update-button");
        if self.offer_card(ui, &c, &state, ["cad-engine-title", ask, button]) {
            self.cad_engine_download(ui.ctx());
        }
    }

    /// A card in the middle of the viewer that offers the download of `c`: its title, why it is
    /// asked (with its size), then the progress or the button; `texts` are the Fluent ids of the
    /// three. True when the button is clicked.
    pub(crate) fn offer_card(&self, ui: &mut egui::Ui, c: &crate::component::Component, state: &State, [title, ask, button]: [&str; 3]) -> bool {
        let t = |id: &str, args: &[(&str, &str)]| self.i18n.t_args(id, args);
        let (size, light) = (self.human_size(c.size), Color32::from_gray(230));
        let mut download = false;
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 2.0 - 110.0).max(0.0));
            let card = egui::Frame::new().fill(Color32::from_gray(34)).stroke(egui::Stroke::new(1.0, Color32::from_gray(60))).corner_radius(10.0).inner_margin(24.0);
            card.show(ui, |ui| {
                ui.set_max_width(460.0);
                ui.vertical_centered(|ui| {
                    let font = egui::FontId::new(20.0, egui::FontFamily::Name(crate::BOLD.into()));
                    ui.label(egui::RichText::new(t(title, &[])).font(font).color(light));
                    ui.add_space(10.0);
                    ui.add(egui::Label::new(egui::RichText::new(t(ask, &[("size", &size)])).color(light)).wrap());
                    download = self.offer_tail(ui, c, state, button, true);
                });
            });
        });
        download
    }

    /// Under an offer of component `c`: the progress of its download, or the error of the last
    /// try and the button that starts it (`button`, with the size); true when it is clicked. In
    /// the card (`card`) larger, with a bar; under a picture's error (`magick_try`) plainer.
    pub(crate) fn offer_tail(&self, ui: &mut egui::Ui, c: &crate::component::Component, state: &State, button: &str, card: bool) -> bool {
        let t = |id: &str, args: &[(&str, &str)]| self.i18n.t_args(id, args);
        let (size, light) = (self.human_size(c.size), Color32::from_gray(230));
        match state {
            State::Downloading(done) => {
                let text = t("video-component-progress", &[("done", &self.human_size(*done)), ("total", &size)]);
                if card {
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new(text).color(light));
                    ui.add(egui::ProgressBar::new(*done as f32 / c.size as f32).desired_width(360.0));
                } else {
                    ui.label(text);
                }
                false
            }
            State::Missing | State::Failed(_) => {
                if let State::Failed(e) = state {
                    if card {
                        ui.add_space(6.0);
                    }
                    crate::error_bar::inline_on_dark(ui, &t("video-component-error", &[("error", &crate::update::error_detail(&self.i18n, e))]));
                    if !card {
                        ui.add_space(6.0);
                    }
                }
                let text = t(button, &[("size", &size)]);
                if card {
                    ui.add_space(14.0);
                    ui.add(egui::Button::new(egui::RichText::new(text).size(15.0)).min_size(egui::vec2(220.0, 34.0))).clicked()
                } else {
                    ui.button(text).clicked()
                }
            }
        }
    }

    /// In the menu bar, as the video engine's: only while the open folder has STEP, IGES or BREP
    /// files and the engine is missing.
    pub(crate) fn cad_engine_bar(&mut self, ui: &mut egui::Ui) {
        let Some(c) = crate::component::OCCT else { return };
        // Every frame (the menu bar is always there): the end of the download makes the folder
        // read again, also when nothing on screen asks for the engine any more.
        if self.downloads.cad.is_some() {
            self.cad_engine_state(ui.ctx());
        }
        // The folder's files looked at once, not at every frame (audit 6/12 P.1).
        let cad = self.listings.get(&self.dir).and_then(|l| l.as_ref().ok()).is_some_and(|l| l.kinds().occt);
        if !cad || crate::occt::available() {
            return;
        }
        let state = self.cad_engine_state(ui.ctx());
        let ask = crate::component::button_id(&c, "cad-engine-ask", "cad-engine-ask-update");
        let button = crate::component::button_id(&c, "cad-engine-button", "cad-engine-update-button");
        if self.offer_bar(ui, &c, state, ask, button) {
            self.cad_engine_download(ui.ctx());
        }
    }

    /// The red button in the menu bar that offers the download of `c` (`button`, with its size;
    /// `ask` when hovered), or its progress. True when clicked.
    pub(crate) fn offer_bar(&self, ui: &mut egui::Ui, c: &crate::component::Component, state: State, ask: &str, button: &str) -> bool {
        let size = self.human_size(c.size);
        match state {
            State::Downloading(done) => {
                let text = self.i18n.t_args("video-component-progress", &[("done", &self.human_size(done)), ("total", &size)]);
                ui.add_enabled(false, egui::Button::new(text));
                false
            }
            State::Missing | State::Failed(_) => {
                let hover = self.i18n.t_args(ask, &[("size", &size)]);
                ui.add(crate::theme::alert_button(self.i18n.t_args(button, &[("size", &size)]))).on_hover_text(hover).clicked()
            }
        }
    }
}

/// The viewer's loads that failed only for want of an engine (`missing`: `occt::MISSING`,
/// `decode::MAGICK_MISSING`): dropped, so that the viewer asks for them again (`prefetch_full`).
pub(crate) fn drop_missing<T>(full: &mut std::collections::HashMap<usize, Result<T, String>>, missing: &str) {
    full.retain(|_, r| !matches!(r, Err(e) if e == missing));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_missing_engine_dropped() {
        let mut full = std::collections::HashMap::from([(0, Ok(())), (1, Err(crate::occt::MISSING.to_string())), (2, Err("broken file".to_string()))]);
        drop_missing(&mut full, crate::occt::MISSING);
        let mut left: Vec<usize> = full.into_keys().collect();
        left.sort_unstable();
        assert_eq!(left, [0, 2]);
    }
}
