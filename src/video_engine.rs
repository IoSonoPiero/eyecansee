//! The video engine where libmpv is missing: the card in the viewer, the button in the menu bar,
//! the note of the metadata panel. Split from `video.rs` on 2026-11-30, before #374.

use eframe::egui::{self, Color32};

use crate::{App, decode, mpv};

/// Where the video engine is, for the card shown in its place.
enum Engine {
    Missing,
    Downloading(u64),
    Failed(String),
    /// Downloaded, active after a restart; why the restart could not start, if it could not.
    Ready(Option<String>),
    /// The system's is too old and nothing is downloaded yet (`mpv::MIN_API`).
    TooOld { found: String, required: &'static str },
    /// The system's cannot play what phones record and nothing is downloaded yet (issue #67).
    Lacks { found: String, missing: String },
    /// The Options say "the system's only" and there is none: nothing to download.
    SystemOnly,
}

enum Click {
    Download,
    Restart,
}

/// The Fluent id of the metadata panel's note for a video or an audio file without the engine:
/// never the library's own error.
fn note_id(state: &Engine) -> &'static str {
    match state {
        Engine::Ready(_) => "video-component-restart-needed",
        Engine::SystemOnly => "video-engine-system-only",
        Engine::TooOld { .. } => "video-engine-old",
        Engine::Lacks { .. } => "video-engine-lacks",
        Engine::Missing | Engine::Downloading(_) | Engine::Failed(_) => "meta-video-engine",
    }
}

impl App {
    /// libmpv can play videos: also the engine just downloaded, at once, as FFmpeg and the CAD
    /// engine (the restart asked for on 2026-10-27 seemed slow). A restart is
    /// offered only when it cannot be loaded (`Engine::Ready`: the first load right after the
    /// download failed once on Windows, 2026-10-27).
    pub(crate) fn engine(&self) -> bool {
        mpv::available()
    }

    /// The engine just downloaded and loaded: the videos' thumbnails that failed without it are
    /// made again, and the download is done with.
    fn engine_arrived(&mut self) {
        let done = self.downloads.video.as_ref().is_some_and(|d| matches!(*d.result.lock().unwrap(), Some(Ok(()))));
        if !done || !self.engine() {
            return;
        }
        log!("video engine downloaded: used at once");
        self.downloads.video = None;
        let videos = self.files().iter().filter(|f| decode::is_played(&f.path)).map(|f| f.path.clone()).collect();
        self.on_forgotten(videos);
    }

    /// Without libmpv where it can be downloaded: what it is, its size and the button; then the
    /// progress; then the restart that activates it.
    pub(crate) fn component_ui(&mut self, ui: &mut egui::Ui, c: crate::component::Component) {
        let state = self.engine_state(ui.ctx(), c);
        if let Some(click) = self.engine_card(ui, c, &state) {
            self.engine_click(ui.ctx(), c, click);
        }
    }

    fn engine_state(&self, ctx: &egui::Context, c: crate::component::Component) -> Engine {
        let state = self.engine_now(c);
        if matches!(state, Engine::Downloading(_)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        state
    }

    /// Where the engine is now (`engine_state` also asks for repaints while it downloads).
    fn engine_now(&self, c: crate::component::Component) -> Engine {
        let result = self.downloads.video.as_ref().map(|d| (d.done.load(std::sync::atomic::Ordering::Relaxed), d.result.lock().unwrap().clone()));
        let on_disk = crate::component::path(&c).is_some_and(|p| p.is_file());
        // Downloaded, or on disk but not loadable: a restart activates it (`engine`).
        match &result {
            Some((done, None)) => Engine::Downloading(*done),
            Some((_, Some(Err(e)))) => Engine::Failed(e.clone()),
            _ if on_disk => Engine::Ready(self.restart_error.clone().or_else(mpv::load_error)),
            _ => match mpv::status() {
                crate::engine::Status::TooOld { found, required } => Engine::TooOld { found, required },
                crate::engine::Status::Lacks { found, missing } => Engine::Lacks { found, missing },
                crate::engine::Status::SystemOnly => Engine::SystemOnly,
                _ => Engine::Missing,
            },
        }
    }

    /// The metadata panel of a video or an audio file when the engine is missing: why, in words,
    /// with how to get it, in place of libmpv's raw "libmpv-2.dll not found".
    pub(crate) fn engine_note(&self) -> String {
        let Some(c) = crate::component::VIDEO else { return self.i18n.t("video-no-mpv") };
        let state = self.engine_now(c);
        match note_id(&state) {
            "video-engine-old" | "video-engine-lacks" => self.engine_ask(&state, c),
            id => self.i18n.t_args(id, &[("size", &self.human_size(c.size))]),
        }
    }

    fn engine_click(&mut self, ctx: &egui::Context, c: crate::component::Component, click: Click) {
        match click {
            Click::Download => {
                let ctx = ctx.clone();
                self.downloads.video = Some(crate::component::start(c, move || ctx.request_repaint()));
            }
            Click::Restart => self.engine_restarted(ctx, crate::update::restart()),
        }
    }

    /// After Restart: `Ok`, a new EyeCanSee is started, so this one closes from any page (`quit`:
    /// over the viewer the close went back to the grid, EyeCanSee open, CQ2).
    pub(crate) fn engine_restarted(&mut self, ctx: &egui::Context, r: Result<(), String>) {
        match r {
            Ok(()) => self.quit(ctx),
            Err(e) => {
                log!("restart: ERROR {e}");
                self.restart_error = Some(e);
            }
        }
    }

    /// In the menu bar, as the update button: the engine to download when the open folder has
    /// videos and libmpv is missing, then the restart that activates it. Nothing on a computer
    /// with libmpv or where there is no component to download.
    pub(crate) fn engine_bar(&mut self, ui: &mut egui::Ui) {
        let Some(c) = crate::component::VIDEO else { return };
        self.engine_arrived();
        if self.engine() {
            return;
        }
        let state = self.engine_state(ui.ctx(), c);
        let videos = self.listings.get(&self.dir).and_then(|l| l.as_ref().ok()).is_some_and(|l| l.files.iter().any(|f| decode::is_played(&f.path)));
        if matches!(state, Engine::SystemOnly) || (!videos && matches!(state, Engine::Missing | Engine::TooOld { .. } | Engine::Lacks { .. })) {
            return;
        }
        let t = |id: &str, args: &[(&str, &str)]| self.i18n.t_args(id, args);
        // Red, as the update button (see `menu_bar`).
        let red = crate::theme::alert_button;
        let click = match &state {
            Engine::Missing | Engine::Failed(_) | Engine::TooOld { .. } | Engine::Lacks { .. } => {
                let hover = self.engine_ask(&state, c);
                let id = crate::component::button_id(&c, "video-component-button", "video-component-update-button");
                let button = ui.add(red(t(id, &[("size", &self.human_size(c.size))]))).on_hover_text(hover);
                button.clicked().then_some(Click::Download)
            }
            Engine::SystemOnly => None,
            Engine::Downloading(done) => {
                let text = t("video-component-progress", &[("done", &self.human_size(*done)), ("total", &self.human_size(c.size))]);
                ui.add_enabled(false, egui::Button::new(text));
                None
            }
            Engine::Ready(_) => ui.add(red(t("video-component-restart", &[]))).clicked().then_some(Click::Restart),
        };
        if let Some(click) = click {
            self.engine_click(ui.ctx(), c, click);
        }
    }

    /// Why the engine is to be downloaded, with its size: for the card and the menu bar's button.
    fn engine_ask(&self, state: &Engine, c: crate::component::Component) -> String {
        let size = self.human_size(c.size);
        match state {
            Engine::TooOld { found, required } => self.i18n.t_args("video-engine-old", &[("found", found), ("required", required), ("size", &size)]),
            Engine::Lacks { found, missing } => self.i18n.t_args("video-engine-lacks", &[("found", found), ("missing", missing), ("size", &size)]),
            _ => self.i18n.t_args(crate::component::button_id(&c, "video-component-ask", "video-component-ask-update"), &[("size", &size)]),
        }
    }

    /// The card of `component_ui`, in the middle of the viewer, and what was clicked.
    fn engine_card(&self, ui: &mut egui::Ui, c: crate::component::Component, state: &Engine) -> Option<Click> {
        let t = |id: &str, args: &[(&str, &str)]| self.i18n.t_args(id, args);
        let light = Color32::from_gray(230);
        let mut click = None;
        let big = |text: String| egui::Button::new(egui::RichText::new(text).size(15.0)).min_size(egui::vec2(220.0, 34.0));
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() / 2.0 - 110.0).max(0.0));
            let card = egui::Frame::new().fill(Color32::from_gray(34)).stroke(egui::Stroke::new(1.0, Color32::from_gray(60))).corner_radius(10.0).inner_margin(24.0);
            card.show(ui, |ui| {
                ui.set_max_width(460.0);
                ui.vertical_centered(|ui| {
                    let title = egui::FontId::new(20.0, egui::FontFamily::Name(crate::BOLD.into()));
                    ui.label(egui::RichText::new(t("video-component-title", &[])).font(title).color(light));
                    ui.add_space(10.0);
                    let wrap = |ui: &mut egui::Ui, text: egui::RichText| ui.add(egui::Label::new(text).wrap());
                    match state {
                        Engine::SystemOnly => {
                            wrap(ui, egui::RichText::new(t("video-engine-system-only", &[])).color(light));
                        }
                        Engine::Missing | Engine::Failed(_) | Engine::TooOld { .. } | Engine::Lacks { .. } => {
                            wrap(ui, egui::RichText::new(self.engine_ask(state, c)).color(light));
                            if let Engine::Failed(e) = state {
                                ui.add_space(6.0);
                                crate::error_bar::inline_on_dark(ui, &t("video-component-error", &[("error", &crate::update::error_detail(&self.i18n, e))]));
                            }
                            ui.add_space(14.0);
                            let id = crate::component::VIDEO.as_ref().map_or("video-component-download", |c| crate::component::button_id(c, "video-component-download", "video-component-update"));
                            if ui.add(big(t(id, &[]))).clicked() {
                                click = Some(Click::Download);
                            }
                        }
                        Engine::Downloading(done) => {
                            let (d, total) = (self.human_size(*done), self.human_size(c.size));
                            wrap(ui, egui::RichText::new(t("video-component-progress", &[("done", &d), ("total", &total)])).color(light));
                            ui.add_space(10.0);
                            ui.add(egui::ProgressBar::new(*done as f32 / c.size as f32).desired_width(360.0));
                        }
                        Engine::Ready(error) => {
                            wrap(ui, egui::RichText::new(t("video-component-restart-needed", &[])).color(light));
                            if let Some(e) = error {
                                ui.add_space(6.0);
                                crate::error_bar::inline_on_dark(ui, e);
                            }
                            ui.add_space(14.0);
                            if ui.add(big(t("video-component-restart", &[]))).clicked() {
                                click = Some(Click::Restart);
                            }
                        }
                    }
                });
            });
        });
        click
    }
}

#[cfg(test)]
mod tests {
    /// Without the engine the metadata panel says why in the user's language, never the
    /// library's error ("libmpv-2.dll not found"); every state has its message in both languages.
    #[test]
    fn engine_note_in_words() {
        use super::{Engine, note_id};
        let states = [
            Engine::Missing,
            Engine::Downloading(10),
            Engine::Failed("x".into()),
            Engine::Ready(None),
            Engine::TooOld { found: "mpv 0.32".into(), required: "1.109" },
            Engine::Lacks { found: "mpv 0.36".into(), missing: "HEVC".into() },
            Engine::SystemOnly,
        ];
        assert_eq!(note_id(&Engine::Missing), "meta-video-engine");
        assert_eq!(note_id(&Engine::SystemOnly), "video-engine-system-only");
        assert_eq!(note_id(&Engine::Ready(None)), "video-component-restart-needed");
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            for state in &states {
                let id = note_id(state);
                let text = i18n.t_args(id, &[("size", "10 MB"), ("found", "f"), ("required", "r"), ("missing", "m")]);
                assert!(text != id && !text.contains("not found") && !text.contains("libmpv-2.dll"), "{lang} {id}: {text}");
            }
        }
        let it = crate::i18n::I18n::new("it").t_args("meta-video-engine", &[("size", "10 MB")]);
        assert!(it.contains("motore video") && it.contains("10 MB"), "{it}");
    }

    /// CQ2: Restart of the video engine over the viewer: the close went back to the grid, and
    /// this EyeCanSee stayed open beside the one started. It closes.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn cq2_restart_closes_eyecansee_over_the_viewer() {
        if crate::audit_family_1::own_folder("video_engine::tests::cq2_restart_closes_eyecansee_over_the_viewer") {
            return;
        }
        let mut h = crate::window_close::tests::viewer("quit-restart-viewer");
        let ctx = h.ctx.clone();
        h.app.engine_restarted(&ctx, Ok(()));
        assert!(h.close(), "the close of Restart held back over the viewer");
        assert!(h.app.viewing.is_some(), "Restart closed the viewer");
    }
}
