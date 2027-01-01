//! Program windows: Options, update and About.

use std::sync::{Arc, OnceLock};

use eframe::egui::{self, TextureOptions};

use crate::{App, OptTab, confirm, decode, mtp, theme, thumbcache, update, version};
use crate::i18n::I18n;
use crate::loader::Msg;
use crate::settings::{AfterSave, Graphics, RemoteDelete, Settings, SmoothFilter, ThemeChoice, WindowStart};

/// The Options window: the width of a tab's page (the rows of Resize are the widest: name, kind,
/// two sizes) and the space between the column of tabs and the page.
const PAGE: f32 = 572.0;
const GAP: f32 = 14.0;
/// Its height, that of the column with the tabs of the PDFs and of the OCR (also without the `pdf`
/// feature: the longest tab, General, needs it since the time of a double click came, #464), the same
/// for every tab: changing tab does not resize the window.
pub(crate) const OPTIONS_HEIGHT: f32 = 357.0 + 2.0 * crate::options_tabs::ONE_MORE;

/// What the window of Check for updates says; `warning`: the check failed (the triangle).
pub(crate) struct UpdateNote {
    pub(crate) text: String,
    pub(crate) warning: bool,
}

impl From<String> for UpdateNote {
    fn from(text: String) -> Self {
        UpdateNote { text, warning: false }
    }
}

impl App {
    /// The answer on the count of the copies may have changed in another window: read again, so
    /// its box in General shows what is so (#443).
    pub(crate) fn open_options(&mut self) {
        self.settings.read_count();
        self.options = true;
    }

    /// Every change is saved immediately.
    pub(crate) fn options_window(&mut self, ctx: &egui::Context) {
        let mut open = self.options;
        let before = self.settings.clone();
        let mut purged = None;
        let (i18n, languages) = (&self.i18n, &self.languages);
        let tab = &mut self.options_tab;
        let confirm = &mut self.purge_confirm;
        let s = &mut self.settings;
        let (addons, downloads) = (&mut self.addons_tab, &mut self.downloads);
        let ocr = &mut self.ocr_tab;
        let mut download = None;
        let mut make_default = false;
        #[cfg_attr(not(feature = "pdf"), allow(unused_mut))]
        let mut pdf: Option<bool> = None;
        // Fixed id: changing language changes the title, and the window must not move.
        // One tab per subject, in a column on the left (eight or more tabs do not fit in a row in
        // every language; `options_tabs.rs`). Fixed size and in the middle, so changing tab does
        // not make it jump.
        let id = egui::Id::unique("options");
        in_ring(ctx, egui::LayerId::new(egui::Order::Middle, id), || egui::Window::new(i18n.t("options-title"))
            .id(id)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size([crate::options_tabs::WIDTH + GAP + PAGE, OPTIONS_HEIGHT])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_height(OPTIONS_HEIGHT);
                ui.horizontal_top(|ui| {
                    crate::options_tabs::column(ui, tab, i18n, OPTIONS_HEIGHT);
                    ui.add_space(GAP - ui.spacing().item_spacing.x);
                    ui.vertical(|ui| match tab {
                        OptTab::Slideshow => crate::slideshow::options_ui(ui, s, i18n),
                        OptTab::Video => crate::engine::options_ui(ui, s, i18n),
                        OptTab::General => make_default = general_tab(ui, s, i18n, languages, General::here()),
                        OptTab::Look => look_tab(ui, s, i18n),
                        OptTab::Viewer => viewer_tab(ui, s, i18n),
                        #[cfg(feature = "pdf")]
                        OptTab::Pdf => pdf = crate::pdf_options::tab(ui, s, i18n),
                        OptTab::Ocr => ocr.ui(ui, downloads, i18n),
                        OptTab::Deleting => deleting_tab(ui, s, i18n),
                        OptTab::Thumbnails => purged = thumbnails_tab(ui, s, i18n, confirm),
                        OptTab::Editor => editor_tab(ui, s, i18n),
                        OptTab::Resize => crate::presets::options_ui(ui, s, i18n),
                        OptTab::Diagnostics => crate::log_options::options_ui(ui, s, i18n),
                        OptTab::Addons => download = addons.ui(ui, downloads, i18n),
                    });
                });
            }));
        if self.options_tab != OptTab::Ocr {
            self.ocr_tab.left();
        }
        if !open {
            self.purge_confirm = None;
            // Read again at the next opening: something may have changed meanwhile.
            self.addons_tab = Default::default();
            self.ocr_tab = Default::default();
        }
        // The same download the red buttons and the first-start window start (#212).
        if let Some((c, what)) = download {
            self.downloads.pressed(c, what, ctx);
        }
        if purged == Some(Emptying::Thumbnails) {
            // The thumbnails in memory are still the old ones: the open folder redoes them once the
            // cache is empty (`Msg::Purged`); read before, the old ones came back from it (#326).
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            thumbcache::purge(move |purged| {
                let _ = tx.send(crate::loader::Msg::Purged(purged));
                ctx.request_repaint();
            });
        } else if purged == Some(Emptying::Copies)
            && let Some(line) = crate::open_copy::empty()
        {
            log!("{line}");
        }
        if make_default {
            self.make_default();
        }
        if let Some(on) = pdf {
            self.pdf_default_set(on);
        }
        self.options = open;
        self.options_changed(ctx, &before);
    }

    /// Before the pages read the keys: Esc with Options open is the window's, and reaches nothing
    /// under it (it closed the viewer and left Options open, #163). The question on emptying the
    /// thumbnail cache is answered No first, as its No button.
    /// With nothing focused Esc comes as `key_answer` (`asking_keys`, #311); under a modal window
    /// (Rename from the grid's menu) it is that window's.
    pub(crate) fn options_esc(&mut self, ctx: &egui::Context) {
        if !self.options || ctx.memory(|m| m.top_modal_layer().is_some()) {
            return;
        }
        let key = self.key_answer == Some(false);
        if key {
            self.key_answer = None;
        } else if !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            return;
        }
        if self.purge_confirm.take().is_none() {
            log!("options: closed with Esc");
            self.options = false;
        }
    }

    /// After the Options window: what a changed setting needs at once, then the settings saved.
    pub(crate) fn options_changed(&mut self, ctx: &egui::Context, before: &Settings) {
        if self.settings.language != before.language {
            log!("language {:?}", self.settings.language);
            self.i18n = I18n::detect(self.settings.language.as_deref());
            // The guide shows the pages of the new language.
            self.help.language(self.i18n.code);
        }
        if self.settings.theme != before.theme {
            theme::choose(ctx, self.settings.theme);
        }
        let copies = |s: &Settings| s.copies_unit.bytes(s.copies_space);
        if copies(&self.settings) != copies(before) {
            crate::open_copy::set_limit(copies(&self.settings));
        }
        if self.settings != *before {
            self.settings.save();
            if self.settings.count_copy != before.count_copy {
                // Only a yes reads, and once a day.
                crate::copy_count::read_now(&self.settings);
            }
            self.maintain();
        }
    }

    /// In the background; the answer comes as `Msg::Update`. `false` = this copy is not updated
    /// by EyeCanSee (Flatpak, RPM, development build). `by_user`: the ✕ asks during its download
    /// (`quit_jobs`); not for the check at startup.
    pub(crate) fn check_updates(&self, ctx: &egui::Context, by_user: bool) -> bool {
        let Some(kind) = update::Kind::detect() else { return false };
        let (tx, ctx, updating) = (self.tx.clone(), ctx.clone(), self.ending.quit_jobs.update_count(by_user));
        crate::logging::spawn_named("update-check", move || {
            if tx.send(Msg::Update(update::check(kind, version(), &updating))).is_ok() {
                ctx.request_repaint();
            }
        });
        true
    }

    /// Help > Check for updates: the outcome, until closed (also with Esc, and with Enter on Close,
    /// highlighted, as the other windows that tell how something went: issues #12, #311).
    /// Drawn as every message window (issue #11: one style for all of them).
    pub(crate) fn update_window(&mut self, ctx: &egui::Context) {
        let Some(UpdateNote { text, warning }) = &self.update_note else { return };
        let title = self.i18n.t("menu-check-updates");
        let id = "update";
        let mut open = crate::confirm::answer(ctx, &mut self.key_answer, id) != Some(false);
        let tip = self.i18n.t("notice-copy");
        crate::save_dialogs::message(ctx, id, crate::save_dialogs::Head { title: &title, warning: *warning }, text, &tip, |ui| {
            if crate::ask_look::buttons(ui, id, &[(self.i18n.t("notice-close"), true)], 0, &[]).is_some() {
                open = false;
            }
        });
        if !open {
            self.update_note = None;
        }
    }

    /// KDE holds the phone: terminating kiod frees it, but KDE also forgets the passwords of network
    /// folders, so the user decides. OK reads the folder again, which opens the phone.
    pub(crate) fn kiod_window(&mut self, ctx: &egui::Context) {
        if !self.kiod_ask {
            return;
        }
        // In the Flatpak the user must close Dolphin first: with the phone open there, KDE takes it back.
        let (ask, ok) = if crate::update::packaged() { ("kiod-ask-flatpak", "kiod-free") } else { ("kiod-ask", "kiod-ok") };
        let (text, ok, cancel) = (self.i18n.t(ask), self.i18n.t(ok), self.i18n.t("delete-no"));
        let answer = crate::confirm::answer(ctx, &mut self.key_answer, "kiod");
        match confirm::yes_no(ctx, "kiod", confirm::Ask::warning(self.i18n.t("kiod-title"), text), ok, true, cancel, answer, false) {
            Some(true) => {
                log!("kiod: allowed");
                mtp::allow_kiod();
                self.kiod_ask = false;
                self.refresh();
            }
            Some(false) => self.kiod_ask = false,
            None => {}
        }
    }

    /// First connection to an SFTP server (its key's fingerprint, as ssh shows it) or to an FTPS
    /// server whose certificate no known authority vouches for (its fingerprint, as browsers show it). Trusted, the
    /// key goes to known_hosts and the folder is read again (the server's starting folder if it
    /// had none).
    /// Also the warning, once per server, after a login with an RSA key (ed25519 suggested).
    pub(crate) fn host_window(&mut self, ctx: &egui::Context) {
        if self.notice.is_none()
            && let Some(host) = crate::sftp::rsa_login()
        {
            let text = self.i18n.t_args("sftp-rsa-key", &[("host", &crate::save_dialogs::md(&host))]);
            self.notice = Some(crate::save_dialogs::Notice { warning: true, ..crate::save_dialogs::Notice::new(self.i18n.t("sftp-rsa-title"), text) });
        }
        if !self.host_ask {
            return;
        }
        // An FTPS certificate or an SSH key, the same question.
        let Some(question) = &self.host_question else {
            self.host_ask = false;
            return;
        };
        let (cert, (host, fingerprint)) = (question.cert(), question.shown());
        let text = question.ask(&self.i18n, if cert { "cert-ask" } else { "host-ask" }, &[("host", &host), ("fingerprint", &fingerprint)]);
        let title = question.title(&self.i18n, if cert { "cert-title" } else { "host-title" });
        let (ok, cancel) = (self.i18n.t("host-ok"), self.i18n.t("delete-no"));
        let answer = crate::confirm::answer(ctx, &mut self.key_answer, "host");
        // Cancel highlighted: trusting a server is for good, its fingerprint is to be read (#311).
        // A first connection is a plain question; a changed certificate, a warning (FD). Wider
        // than the other questions, the fingerprint on one line (`Ask::wide`).
        let ask = confirm::Ask::signed(question.changed(), title, text).wide();
        match confirm::yes_no(ctx, "host", ask, ok, true, cancel, answer, true) {
            Some(true) => {
                if let Some(q) = self.host_question.take() {
                    q.trust();
                }
                crate::host_question::forget_all();
                self.host_ask = false;
                self.network_folders.trust_home = false;
                // The same connection again, with the password it was opened with: the address
                // never holds it, and the login went without it (audit 2.14).
                if self.dir.is_empty()
                    && let Some(loader) = &self.loader
                {
                    loader.home();
                }
                self.refresh();
            }
            Some(false) => {
                let question = self.host_question.take();
                crate::host_question::forget_all();
                self.host_ask = false;
                self.trust_refused(ctx, question);
            }
            None => {}
        }
    }

    /// Help > About: closes with Enter or Esc too, as the other windows.
    pub(crate) fn about_window(&mut self, ctx: &egui::Context) {
        // Never opened yet: nothing to draw, nor to fade out, and no icon made for it.
        if !self.about && self.about_icon.is_none() {
            return;
        }
        // Not a modal: it answers only with no modal over it (`answer`).
        let mut open = self.about && crate::confirm::answer(ctx, &mut self.key_answer, "about").is_none();
        let icon = self.about_icon.get_or_insert_with(|| {
            let img = decode::app_icon(96).unwrap_or_default();
            ctx.load_texture("about-icon", decode::to_color_image(img.into()), TextureOptions::LINEAR)
        });
        let card = crate::render_gpu::card_text(&self.i18n);
        let (i18n, icon) = (&self.i18n, icon.id());
        egui::Window::new(i18n.t("menu-about"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| about_body(ui, i18n, icon, card.as_deref()));
        self.about = open;
    }
}

/// The slogan of About: a little larger and stronger than the rest (Piero, 20/12).
fn about_slogan(text: String) -> egui::RichText {
    egui::RichText::new(text).size(16.0).strong()
}

/// The room between the groups of About, and the margin the slogan keeps from the window's sides.
const ABOUT_GAP: f32 = 14.0;
const ABOUT_SIDE: f32 = 24.0;

/// The width of About's page: the slogan on one line with some room at its sides, and never
/// narrower than 460 points, so that every phrase of the warranty stays whole on its line, also
/// the longer Italian ones (Piero, 20/12: some air around them).
fn about_width(slogan: f32) -> f32 {
    (slogan + 2.0 * ABOUT_SIDE).ceil().max(460.0)
}

/// What About shows, in groups with room between them: name and version; the slogan; what the
/// program is; copyright and licence with its two links; the libraries; the graphics card. What
/// comes second is in the theme's faint colour, so the groups do not all weigh the same.
fn about_body(ui: &mut egui::Ui, i18n: &I18n, icon: egui::TextureId, card: Option<&str>) {
    let t = |id| i18n.t(id);
    let (faint, plain) = (theme::faint(ui.visuals()), ui.visuals().text_color());
    let slogan = egui::WidgetText::from(about_slogan(t("about-slogan")));
    let wide = slogan.clone().into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x;
    ui.set_width(about_width(wide));
    ui.vertical_centered(|ui| {
        ui.image((icon, egui::vec2(96.0, 96.0)));
        ui.heading(format!("EyeCanSee {}", version()));
        ui.add_space(ABOUT_GAP);
        ui.label(slogan);
        ui.add_space(ABOUT_GAP);
        about_paragraph(ui, &t("about-tagline"), faint);
        ui.add_space(ABOUT_GAP + 4.0);
        ui.label(t("about-copyright"));
        about_paragraph(ui, &t("about-license"), plain);
        ui.add_space(4.0);
        about_paragraph(ui, &t("about-warranty"), faint);
        ui.add_space(4.0);
        // Tab goes through the links and the copy of the card, Enter or Space opens or presses the
        // one highlighted; none is at first, so Enter closes (#311).
        confirm::join("about", &ui.hyperlink_to(t("about-license-link"), "https://www.gnu.org/licenses/gpl-3.0.html"));
        confirm::join("about", &ui.hyperlink_to(t("about-source"), env!("CARGO_PKG_REPOSITORY")));
        ui.add_space(ABOUT_GAP + 4.0);
        about_paragraph(ui, &t("about-third-party"), faint);
        // The file of the package (#262); a copy built from source has none.
        if let Some(file) = crate::licenses::find() {
            let link = ui.link(t("about-third-party-link"));
            confirm::join("about", &link);
            if link.clicked() {
                crate::kept::open_path(file);
            }
        }
        // The card the window is drawn with, to copy into a report of a problem (#319).
        if let Some(card) = card {
            ui.add_space(ABOUT_GAP + 4.0);
            ui.label(t("about-gpu"));
            ui.label(card);
            let copy = ui.button(t("about-gpu-copy"));
            confirm::join("about", &copy);
            if copy.clicked() {
                ui.ctx().copy_text(card.to_string());
            }
        }
        confirm::keys(ui, "about", &[], usize::MAX);
    });
}

/// A centred paragraph of About in `color`, its lines broken after a phrase where they can be
/// (`balanced::at_phrases`) and as even as can be.
fn about_paragraph(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let painter = ui.painter().clone();
    let text = crate::balanced::at_phrases(text, ui.available_width(), |s| painter.layout_no_wrap(s.to_string(), font.clone(), color).size().x);
    crate::balanced::label(ui, egui::RichText::new(text).color(color));
}

/// What Options > General shows only in some copies.
#[derive(Clone, Copy)]
struct General {
    /// The box of the updates: not in the Flatpak and the Fedora package, which the system updates;
    /// the Store copy asks the Store (`update::Kind::Store`).
    updates: bool,
    /// The box of the count of the copies in use (#443), also in those two.
    count: bool,
    /// The button of the default app: on Windows, in the copies that can have a desktop icon.
    default_app: bool,
}

impl General {
    /// In this copy.
    fn here() -> Self {
        General { updates: !crate::update::by_system(), count: crate::copy_count::offered(), default_app: crate::default_app::offered() }
    }
}

/// True when **Make EyeCanSee the default…** was pressed (Windows, #325).
fn general_tab(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n, languages: &[(&'static str, String)], shown: General) -> bool {
    let t = |id| i18n.t(id);
    ui.checkbox(&mut s.remember_location, t("opt-remember-location")).on_hover_text(t("opt-remember-location-hint"));
    ui.checkbox(&mut s.remember_scroll, t("opt-remember-scroll")).on_hover_text(t("opt-remember-scroll-hint"));
    ui.checkbox(&mut s.tips, t("opt-tips")).on_hover_text(t("opt-tips-hint"));
    ui.add_space(6.0);
    ui.label(t("opt-window"));
    ui.radio_value(&mut s.window_start, WindowStart::Normal, t("opt-window-normal"));
    ui.radio_value(&mut s.window_start, WindowStart::Maximized, t("opt-window-maximized"));
    ui.radio_value(&mut s.window_start, WindowStart::Remember, t("opt-window-remember"));
    ui.add_space(6.0);
    language_rows(ui, &mut s.language, i18n, languages);
    ui.add_space(6.0);
    crate::double_click::row(ui, &mut s.double_click_ms, i18n);
    if shown.updates || shown.count {
        ui.add_space(6.0);
    }
    if shown.updates {
        ui.checkbox(&mut s.check_updates, t("opt-check-updates")).on_hover_text(t("opt-check-updates-hint"));
    }
    if shown.count {
        crate::first_start_count::option(ui, &mut s.count_copy, i18n);
    }
    shown.default_app && {
        ui.add_space(10.0);
        let hint = crate::save_dialogs::rich(ui, &t(crate::default_app::hint(crate::default_app::general_page())));
        ui.button(t("default-app-button")).on_hover_text(hint).clicked()
    }
}

/// The language, as in Options > General.
pub(crate) fn language_rows(ui: &mut egui::Ui, language: &mut Option<String>, i18n: &I18n, languages: &[(&'static str, String)]) {
    ui.label(i18n.t("opt-language"));
    for (value, name) in language_choices(i18n, languages) {
        ui.radio_value(language, value, name);
    }
}

/// The languages to choose from, in Options > General and on the first-start window's welcome
/// page (#212): what the settings keep, and its name. "Same as the system" first.
pub(crate) fn language_choices(i18n: &I18n, languages: &[(&'static str, String)]) -> Vec<(Option<String>, String)> {
    let system = (None, i18n.t("opt-language-system"));
    std::iter::once(system).chain(languages.iter().map(|(code, name)| (Some(code.to_string()), name.clone()))).collect()
}

/// The colors, as in Options > Look.
pub(crate) fn theme_rows(ui: &mut egui::Ui, theme: &mut ThemeChoice, i18n: &I18n) {
    ui.label(i18n.t("opt-theme"));
    for (value, name) in theme_choices(i18n) {
        ui.radio_value(theme, value, name);
    }
}

/// The colors to choose from, in Options > Look and on the first-start window's welcome page
/// (#212).
pub(crate) fn theme_choices(i18n: &I18n) -> [(ThemeChoice, String); 3] {
    [(ThemeChoice::System, i18n.t("opt-theme-system")), (ThemeChoice::Light, i18n.t("opt-theme-light")), (ThemeChoice::Dark, i18n.t("opt-theme-dark"))]
}

fn look_tab(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n) {
    let t = |id| i18n.t(id);
    theme_rows(ui, &mut s.theme, i18n);
    ui.add_space(6.0);
    ui.checkbox(&mut s.smooth, t("opt-smooth")).on_hover_text(t("opt-smooth-hint"));
    ui.add_enabled_ui(s.smooth, |ui| {
        ui.indent("smooth-filter", |ui| {
            for (f, id) in [(SmoothFilter::Halves, "opt-smooth-halves"), (SmoothFilter::Whole, "opt-smooth-whole"), (SmoothFilter::Mitchell, "opt-smooth-mitchell")] {
                ui.radio_value(&mut s.smooth_filter, f, t(id)).on_hover_text(i18n.t(&format!("{id}-hint")));
            }
        });
    });
    // DirectX 12 or Vulkan: a choice only on Windows (#171).
    if cfg!(windows) {
        ui.add_space(6.0);
        let hint = t("opt-graphics-hint");
        ui.label(t("opt-graphics")).on_hover_text(&hint);
        ui.radio_value(&mut s.graphics, Graphics::Directx12, t("opt-graphics-directx12")).on_hover_text(&hint);
        ui.radio_value(&mut s.graphics, Graphics::Vulkan, t("opt-graphics-vulkan")).on_hover_text(&hint);
        ui.weak(t("opt-engine-restart"));
    }
}

fn viewer_tab(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n) {
    let t = |id| i18n.t(id);
    ui.checkbox(&mut s.wrap_around, t("opt-wrap-around")).on_hover_text(t("opt-wrap-around-hint"));
    ui.checkbox(&mut s.close_to_grid, t("opt-close-to-grid")).on_hover_text(t("opt-close-to-grid-hint"));
    ui.add_space(6.0);
    let wheel_hint = t("opt-wheel-hint");
    ui.label(t("opt-wheel")).on_hover_text(&wheel_hint);
    ui.radio_value(&mut s.wheel_zoom, true, t("opt-wheel-zoom")).on_hover_text(&wheel_hint);
    ui.radio_value(&mut s.wheel_zoom, false, t("opt-wheel-next")).on_hover_text(&wheel_hint);
    ui.add_space(6.0);
    let double_hint = t("opt-double-hint");
    ui.label(t("opt-double")).on_hover_text(&double_hint);
    ui.radio_value(&mut s.double_click_full, false, t("opt-double-grid")).on_hover_text(&double_hint);
    ui.radio_value(&mut s.double_click_full, true, t("opt-double-full")).on_hover_text(&double_hint);
    ui.add_space(6.0);
    let max_zoom_hint = t("opt-max-zoom-hint");
    ui.horizontal(|ui| {
        let label = ui.label(t("opt-max-zoom")).on_hover_text(&max_zoom_hint);
        ui.add(typed(egui::DragValue::new(&mut s.max_zoom).range(100..=10_000).speed(10).suffix(t("unit-percent")))).labelled_by(label.id).on_hover_text(&max_zoom_hint);
    });
}

/// A box of a number of the Options: what is typed counts on Enter or leaving the box (Tab, a
/// click elsewhere), not at each figure (Esc leaves it as it was). Each figure counted at once:
/// 2 and 20 on the way to 200 for the largest zoom came as 100%, the least, and brought the
/// picture behind down to it; every figure was saved (D11 of 16/12). Dragging still counts at once.
pub(crate) fn typed(field: egui::DragValue<'_>) -> egui::DragValue<'_> {
    field.update_while_editing(false)
}

/// After saving (issue #95) and the main save button (issue #96).
fn editor_tab(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n) {
    let t = |id| i18n.t(id);
    // How to save first, then what happens after saving.
    let hint = t("opt-edit-main-hint");
    ui.label(t("opt-edit-main")).on_hover_text(&hint);
    ui.radio_value(&mut s.edit_main_overwrite, false, t("edit-save-copy")).on_hover_text(&hint);
    ui.radio_value(&mut s.edit_main_overwrite, true, t("opt-edit-main-overwrite")).on_hover_text(&hint);
    ui.add_space(6.0);
    let hint = t("opt-edit-after-hint");
    ui.label(t("opt-edit-after")).on_hover_text(&hint);
    for (value, id) in [(AfterSave::Stay, "opt-edit-after-stay"), (AfterSave::Back, "opt-edit-after-back"), (AfterSave::Thumbnails, "opt-edit-after-grid")] {
        ui.radio_value(&mut s.edit_after_save, value, t(id)).on_hover_text(&hint);
    }
}

fn deleting_tab(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n) {
    let t = |id| i18n.t(id);
    ui.checkbox(&mut s.local_permanent, t("opt-local-permanent")).on_hover_text(t("opt-local-permanent-hint"));
    ui.add_space(6.0);
    ui.label(t("opt-remote-delete"));
    ui.radio_value(&mut s.remote_delete, RemoteDelete::TrashFolder, t("opt-remote-delete-folder"));
    ui.radio_value(&mut s.remote_delete, RemoteDelete::Permanent, t("opt-remote-delete-permanent"));
}

/// What an Empty button of the Thumbnails tab empties: the thumbnail cache, or the copies of the
/// files opened from phones and servers (#357).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Emptying {
    Thumbnails,
    Copies,
}

/// What an Empty button asks to be sure about, with its files and bytes once counted (`count`).
pub(crate) type Asked = (Emptying, Arc<OnceLock<(u64, u64)>>);

/// `confirm`: what Empty asks. What to empty, once answered.
fn thumbnails_tab(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n, confirm: &mut Option<Asked>) -> Option<Emptying> {
    let t = |id| i18n.t(id);
    // What goes under each thumbnail (#139).
    ui.label(t("opt-under-thumbs")).on_hover_text(t("opt-under-thumbs-hint"));
    let d = &mut s.thumb_details;
    ui.checkbox(&mut d.name, t("opt-under-name"));
    ui.checkbox(&mut d.pixels, t("opt-under-pixels")).on_hover_text(t("opt-under-pixels-hint"));
    ui.checkbox(&mut d.size, t("opt-under-size"));
    ui.checkbox(&mut d.date, t("opt-under-date")).on_hover_text(t("opt-under-date-hint"));
    ui.checkbox(&mut d.duration, t("opt-under-duration")).on_hover_text(t("opt-under-duration-hint"));
    ui.checkbox(&mut d.drawing, t("opt-under-drawing")).on_hover_text(t("opt-under-drawing-hint"));
    ui.add_space(6.0);
    ui.separator();
    ui.checkbox(&mut s.thumb_maintenance, t("opt-cache-maintenance")).on_hover_text(t("opt-cache-maintenance-hint"));
    ui.add_enabled_ui(s.thumb_maintenance, |ui| {
        ui.horizontal(|ui| {
            let label = ui.label(t("opt-cache-limit"));
            ui.add(typed(egui::DragValue::new(&mut s.thumb_cache_mb).range(16..=1_000_000).suffix(format!(" {}", t("unit-mb"))))).labelled_by(label.id);
        });
    });
    ui.add_space(6.0);
    let thumbnails = empty_button(ui, i18n, confirm, Emptying::Thumbnails);
    ui.add_space(6.0);
    ui.separator();
    // No space under it: with the thumbnails' question open the tab is as high as the window.
    copies_space(ui, s, i18n);
    thumbnails.or(empty_button(ui, i18n, confirm, Emptying::Copies))
}

/// The space of the copies of the files opened from phones and servers (#357), in MB or GB: a
/// change of unit keeps the space, as near as the new unit says it.
fn copies_space(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n) {
    use crate::confirm::FollowList;
    use crate::settings::SpaceUnit::{Gb, Mb};
    let hint = i18n.t("opt-copies-hint");
    let unit = |u| i18n.t(if u == Gb { "opt-unit-gb" } else { "opt-unit-mb" });
    ui.horizontal(|ui| {
        let label = ui.label(i18n.t("opt-copies-space")).on_hover_text(&hint);
        let most = if s.copies_unit == Gb { 1_000 } else { 1_000 * 1024 };
        ui.add(typed(egui::DragValue::new(&mut s.copies_space).range(0..=most))).labelled_by(label.id).on_hover_text(&hint);
        let was = s.copies_unit;
        egui::ComboBox::from_id_salt("copies-unit").width(60.0).selected_text(unit(was)).show_list(ui, |ui| {
            for u in [Mb, Gb] {
                crate::confirm::choice(ui, &mut s.copies_unit, u, unit(u));
            }
        })
        .response
        .labelled_by(label.id);
        s.copies_space = match (was, s.copies_unit) {
            (Gb, Mb) => s.copies_space.saturating_mul(1024),
            (Mb, Gb) => s.copies_space.div_ceil(1024),
            _ => s.copies_space,
        };
    });
}

/// The files and bytes of `what`. The thumbnails are counted in a thread of their own: a full cache
/// not in memory takes half a second also on a fast disk (audit 30/12 N43.d4).
fn count(ctx: &egui::Context, what: Emptying) -> Arc<OnceLock<(u64, u64)>> {
    if what == Emptying::Copies {
        return Arc::new(crate::open_copy::stats().into());
    }
    let found = Arc::new(OnceLock::new());
    let (to, ctx) = (found.clone(), ctx.clone());
    std::thread::spawn(move || {
        let _ = to.set(thumbcache::stats());
        ctx.request_repaint();
    });
    found
}

/// The button that empties `what`, greyed while its files are counted, or in its place the question
/// with them and their bytes (`confirm`) while it asks. `what` once answered Empty.
fn empty_button(ui: &mut egui::Ui, i18n: &I18n, confirm: &mut Option<Asked>, what: Emptying) -> Option<Emptying> {
    let (button, question) = match what {
        Emptying::Thumbnails => ("opt-purge", "opt-purge-confirm"),
        Emptying::Copies => ("opt-copies-empty", "opt-copies-empty-confirm"),
    };
    let asked = confirm.as_ref().filter(|(w, _)| *w == what);
    let Some(&(n, bytes)) = asked.and_then(|(_, found)| found.get()) else {
        if ui.add_enabled(asked.is_none(), egui::Button::new(i18n.t(button))).clicked() {
            *confirm = Some((what, count(ui.ctx(), what)));
        }
        return None;
    };
    ui.label(i18n.t_args(question, &[("n", &n.to_string()), ("size", &crate::human::size(i18n, bytes))]));
    // On Empty: the thumbnails are made again (#311).
    let labels = [(i18n.t("opt-purge-yes"), true), (i18n.t("opt-purge-no"), true)];
    let answer = ui.horizontal(|ui| crate::confirm::buttons(ui, "options", &labels, 0)).inner;
    if answer.is_some() {
        *confirm = None;
    }
    (answer == Some(0)).then_some(what)
}

/// Where the keyboard was at the end of a window's pass before and which of its controls take it
/// (in the order Tab goes) (`in_ring`).
#[derive(Clone, Default)]
struct Ring {
    pass: u64,
    was: Option<egui::Id>,
    ids: Vec<egui::Id>,
}

/// Where `in_ring` keeps the `Arrowed` of the last arrow on a window's control.
const ARROWED: &str = "focus-ring-arrow";

/// An arrow on a control of a window of `in_ring`: the pass, the control, the window's layer and
/// the arrow's way. The pass, not the frame: a frame egui runs in two passes (`request_discard`)
/// has one number, and its second pass, which gets no keys, forgot the arrow of the first (#360).
#[derive(Clone, Copy)]
struct Arrowed {
    pass: u64,
    was: egui::Id,
    layer: egui::LayerId,
    toward: egui::Vec2,
}

/// After an arrow on a control of a window of `in_ring`: egui moves the keyboard at the end of the
/// pass, to the nearest control that way, also to one under the window (`outside`). Back in the
/// window at the start of the next pass (`App::ui`) and before the keys of the next frame
/// (`App::raw_input`), before anything under the window is drawn or reads them: the viewer's zoom
/// slider, drawn before the guide, let go of a keyboard Tab had not given it, and nothing had the
/// keyboard any more (an arrow in the guide over the viewer, the page scrolled so that the slider
/// was the nearest control on the right; WK, 6/12). To the window's nearest control that way
/// (`nearest`), on the control of before only when there is none: from the first page of the
/// guide's list over the editor the arrow down went to a button of the tools under it, and
/// coming back to the same page it moved nothing (#423).
pub(crate) fn ring_back(ctx: &egui::Context) {
    let Some(a) = ctx.data(|d| d.get_temp::<Arrowed>(egui::Id::unique(ARROWED))) else { return };
    if a.pass + 1 != ctx.cumulative_pass_nr() || !ctx.memory(|m| m.focused()).is_some_and(|n| outside(ctx, a.layer, n)) {
        return;
    }
    let ids = ctx.data(|d| d.get_temp::<Ring>(a.layer.id.with("focus-ring"))).map(|r| r.ids).unwrap_or_default();
    let rect = |id| ctx.read_response(id).map(|r| r.rect);
    let others = ids.into_iter().filter(|id| *id != a.was).filter_map(|id| Some((id, rect(id)?)));
    let to = rect(a.was).and_then(|from| nearest(from, a.toward, others)).unwrap_or(a.was);
    ctx.memory_mut(|m| m.request_focus(to));
}

/// Of the `controls`, the nearest to `from` the way `toward` (a unit vector), as egui chooses it
/// for an arrow (`Memory::find_widget_in_direction`, egui 0.37): the distance between the centres,
/// along an axis 0 where the two overlap by half of the shorter, inside 45° of `toward`, divided
/// by the square of the cosine; on a tie the first.
fn nearest(from: egui::Rect, toward: egui::Vec2, controls: impl IntoIterator<Item = (egui::Id, egui::Rect)>) -> Option<egui::Id> {
    let apart = |a: egui::Rangef, b: egui::Rangef| if a.intersection(b).span() >= 0.5 * b.span().min(a.span()) { 0.0 } else { a.center() - b.center() };
    let score = |r: egui::Rect| {
        let to = egui::vec2(apart(r.x_range(), from.x_range()), apart(r.y_range(), from.y_range()));
        let cos = to.normalized().dot(toward);
        (0.5_f32.sqrt() <= cos).then(|| to.length() / (cos * cos))
    };
    let scored = controls.into_iter().filter_map(|(id, r)| Some((score(r)?, id)));
    scored.fold(None, |best: Option<(f32, egui::Id)>, (s, id)| if best.is_some_and(|(b, _)| b <= s) { best } else { Some((s, id)) }).map(|(_, id)| id)
}

/// A window that is not modal (New image, Options), drawn by `show` on `layer`: Tab past its last
/// control went on to the menus, the toolbar and the grid under it, and Enter pressed what it had
/// reached there; Shift+Tab before the first one and the arrows too (#311). The keyboard goes round
/// inside the window instead, as in a modal one, which would keep the mouse from what is under it.
pub(crate) fn in_ring<R>(ctx: &egui::Context, layer: egui::LayerId, show: impl FnOnce() -> R) -> R {
    use egui::Key::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Tab};
    let (key, pass) = (layer.id.with("focus-ring"), ctx.cumulative_pass_nr());
    let ring = ctx.data(|d| d.get_temp::<Ring>(key)).filter(|r| r.pass + 1 == pass).unwrap_or_default();
    // From the events: the harness of the tests gives Shift with the key only.
    let tab = |back: bool| ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Tab, pressed: true, modifiers, .. } if modifiers.shift == back)));
    let (next, back) = (tab(false), tab(true));
    let ways = [(ArrowDown, egui::Vec2::DOWN), (ArrowLeft, egui::Vec2::LEFT), (ArrowRight, egui::Vec2::RIGHT), (ArrowUp, egui::Vec2::UP)];
    let toward = ctx.input(|i| ways.into_iter().find(|(k, _)| i.key_pressed(*k))).map(|(_, way)| way);
    let now = ctx.memory(|m| m.focused());
    // Shift+Tab on the first control goes to the last, as if it were drawn just before it.
    if back && now.is_some() && now == ring.ids.first().copied() && let Some(&last) = ring.ids.last() {
        ctx.memory_mut(|m| m.interested_in_focus(last, layer));
    }
    let shown = show();
    let ids: Vec<egui::Id> = ctx.viewport(|v| v.this_pass.widgets.get_layer(layer).filter(|w| w.enabled && w.sense.is_focusable()).map(|w| w.id).collect());
    let now = ctx.memory(|m| m.focused());
    if let (Some(&first), Some(&last)) = (ids.first(), ids.last()) {
        // A row of buttons may have taken it back meanwhile (`confirm::keys`, nothing focused).
        let from_last = ring.was.is_some() && ring.was == ring.ids.last().copied();
        if next && (now.is_none() || from_last) {
            // Tab on the last control: egui gives the keyboard to the next one drawn, the first.
            ctx.memory_mut(|m| m.interested_in_focus(first, layer));
        } else if (next || back) && now.is_some_and(|n| under(ctx, n)) {
            ctx.memory_mut(|m| m.request_focus(if next { first } else { last }));
        }
    }
    let now = ctx.memory(|m| m.focused());
    if let (Some(was), Some(toward)) = (now.filter(|n| ids.contains(n)), toward) {
        // egui moves it at the end of the pass: the next one, right away, brings it back (`ring_back`).
        ctx.request_repaint();
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(ARROWED), Arrowed { pass, was, layer, toward }));
    }
    ctx.data_mut(|d| d.insert_temp(key, Ring { pass, was: now, ids }));
    shown
}

/// The widget `id` is under the windows: the menus, the toolbar, the tree, the grid.
fn under(ctx: &egui::Context, id: egui::Id) -> bool {
    ctx.read_response(id).is_some_and(|r| r.layer_id.order == egui::Order::Background)
}

/// The widget `id` is outside the window on `ring` and not over it: on the page (`under`), but
/// also on another window or panel of the same order or lower, as the editor's detached tools
/// under the guide (#423). Not a list opened from the window, which is over it.
fn outside(ctx: &egui::Context, ring: egui::LayerId, id: egui::Id) -> bool {
    ctx.read_response(id).is_some_and(|r| r.layer_id != ring && r.layer_id.order <= ring.order)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eframe::egui::Key;

    use super::{General, OPTIONS_HEIGHT, PAGE, general_tab};
    use crate::OptTab;
    use crate::audit_family_1::{Harness, folder, keys_stay_in_window, own_folder};
    use eframe::egui;

    /// #423: the arrow on a control of a window goes to its nearest control that way, as egui
    /// would without what is under the window: pages in a column (a heading between the first and
    /// the second), beside them a page of links, the buttons of the tools left over elsewhere.
    #[test]
    fn nearest_goes_to_the_next_entry_of_the_window() {
        use egui::{Id, Rect, Vec2, pos2, vec2};
        let entry = |y: f32| Rect::from_min_size(pos2(24.0, y), vec2(240.0, 22.0));
        let entries = [(Id::unique("e0"), entry(120.0)), (Id::unique("e1"), entry(167.0)), (Id::unique("e2"), entry(189.0)), (Id::unique("e3"), entry(211.0))];
        let link = (Id::unique("e9"), Rect::from_min_size(pos2(320.0, 600.0), vec2(80.0, 18.0)));
        let ring = |from: usize| entries.iter().copied().filter(move |(id, _)| *id != entries[from].0).chain([link]);
        let way = |from: usize, toward: Vec2| super::nearest(entries[from].1, toward, ring(from));
        assert_eq!(way(0, Vec2::DOWN), Some(Id::unique("e1")), "down from the first, over the heading");
        assert_eq!(way(1, Vec2::DOWN), Some(Id::unique("e2")));
        assert_eq!(way(2, Vec2::UP), Some(Id::unique("e1")));
        assert_eq!(way(1, Vec2::UP), Some(Id::unique("e0")));
        assert_eq!(way(0, Vec2::UP), None, "nothing over the first");
        assert_eq!(way(3, Vec2::DOWN), Some(Id::unique("e9")), "after the last, the link far down on the right, as egui");
        assert_eq!(super::nearest(entries[3].1, Vec2::DOWN, entries.iter().copied().filter(|(id, _)| *id != Id::unique("e3"))), None, "nothing under the last");
        assert_eq!(way(1, Vec2::RIGHT), None, "the link is too far down to be on the right");
        // Two at the same distance: the first, in the order of the window.
        let (a, b) = ((Id::unique("e5"), entry(300.0).translate(vec2(-100.0, 0.0))), (Id::unique("e6"), entry(300.0).translate(vec2(100.0, 0.0))));
        assert_eq!(super::nearest(entry(250.0), Vec2::DOWN, [b, a]), Some(Id::unique("e6")));
    }

    /// Options open on the folder `name`, with nothing focused (a click on its body).
    fn options(name: &str) -> Harness {
        let mut h = Harness::new(&folder(name, &["a.png", "b.png", "c.png"]));
        h.app.options = true;
        h.frame(Vec::new());
        h
    }

    /// #357: the Thumbnails tab, with the copies of the files from phones and servers under the
    /// thumbnail cache, and the PDF tab (PST) fit the window (as high for every tab) in both languages, with
    /// either Empty asking: its controls are inside, and the window as large as with General.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_thumbnails_tab_fits_with_its_questions() {
        if own_folder("app_dialogs::tests::the_thumbnails_tab_fits_with_its_questions") {
            return;
        }
        let mut h = options("opt-fits");
        let window = |h: &Harness| h.ctx.memory(|m| m.area_rect(egui::Id::unique("options"))).expect("no Options window");
        // The lowest and the rightmost edge of the window's controls.
        let edges = |h: &Harness| {
            let rects = h.ctx.viewport(|v| v.prev_pass.widgets.layers().filter(|(l, _)| l.order == egui::Order::Middle).flat_map(|(_, w)| w.iter().map(|w| w.rect)).collect::<Vec<_>>());
            rects.into_iter().fold((f32::MIN, f32::MIN), |(b, r), w| (b.max(w.bottom()), r.max(w.right())))
        };
        for lang in ["en", "it"] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            h.app.options_tab = OptTab::General;
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            let general = window(&h);
            h.app.options_tab = OptTab::Thumbnails;
            for asking in [None, Some(super::Emptying::Thumbnails), Some(super::Emptying::Copies)] {
                h.app.purge_confirm = asking.map(|what| (what, Arc::new((1234, 567 << 20).into())));
                for _ in 0..3 {
                    h.frame(Vec::new());
                }
                let (rect, (low, right)) = (window(&h), edges(&h));
                assert!(rect.height() <= general.height() + 0.5, "{lang} {asking:?}: the window grew to {} points (General {})", rect.height(), general.height());
                assert!(rect.width() <= general.width() + 0.5, "{lang} {asking:?}: the window widened to {} points (General {})", rect.width(), general.width());
                assert!(low <= rect.bottom(), "{lang} {asking:?}: a control at {low}, under the window's bottom {}", rect.bottom());
                assert!(right <= rect.right(), "{lang} {asking:?}: a control up to {right}, past the window's right edge {}", rect.right());
            }
            // The PDF tab, with its rules (PST).
            #[cfg(feature = "pdf")]
            {
                h.app.purge_confirm = None;
                h.app.options_tab = OptTab::Pdf;
                for _ in 0..3 {
                    h.frame(Vec::new());
                }
                let (rect, (low, right)) = (window(&h), edges(&h));
                assert!(rect.height() <= general.height() + 0.5 && rect.width() <= general.width() + 0.5, "{lang} PDF: the window grew to {rect:?}");
                assert!(low <= rect.bottom() && right <= rect.right(), "{lang} PDF: a control at {low}, {right}, out of {rect:?}");
            }
        }
    }

    /// #443: General with all it can show (the box of the updates, that of the count with its link,
    /// the button of Windows) stays in the page of the window, in every language.
    #[test]
    fn general_fits_with_everything() {
        use crate::addons_ui::tests::{frame, headless};
        let (ctx, _) = headless();
        for (lang, _) in crate::i18n::languages() {
            let (i18n, mut s) = (crate::i18n::I18n::new(lang), crate::settings::Settings::default());
            let height = |count: bool, s: &mut crate::settings::Settings| {
                let mut used = egui::Vec2::ZERO;
                for _ in 0..3 {
                    frame(&ctx, Vec::new(), |ui| {
                        ui.set_max_width(PAGE);
                        used = ui.scope(|ui| general_tab(ui, s, &i18n, &crate::i18n::languages(), General { updates: true, count, default_app: true })).response.rect.size();
                    });
                }
                used
            };
            let (without, with) = (height(false, &mut s), height(true, &mut s));
            assert!(with.y > without.y && with.y < without.y + 30.0, "{lang}: one row more, {without:?} {with:?}");
            assert!(with.y <= OPTIONS_HEIGHT && with.x <= PAGE, "{lang}: {with:?} in {PAGE} x {OPTIONS_HEIGHT}");
            assert_eq!(s.count_copy, None, "{lang}: drawn only, not answered");
        }
    }

    /// #389: on Windows the Add-ons page has four rows and the last one went under the window's
    /// bottom (a window of 1200 × 835 points on Windows 11, 6/12): the list scrolled, but egui's
    /// floating bar is not drawn until the pointer is over it, so nothing showed there was more.
    /// With the four rows of Windows (the additional formats too) the bar is there with the
    /// pointer away, and the wheel brings the whole last row inside the page, in both languages.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn every_addon_can_be_reached() {
        use crate::component::{Have, MAGICK_WINDOWS, addons_with};
        if own_folder("app_dialogs::tests::every_addon_can_be_reached") {
            return;
        }
        let mut h = options("opt-addons-reach");
        h.size = egui::vec2(1200.0, 835.0);
        h.keep_painted = true;
        let addons = addons_with(Some(MAGICK_WINDOWS));
        // And the PDF engine (#396), and the OCR engine (#507).
        assert!(addons.len() >= 4, "the four add-ons of Windows");
        let last = *addons.last().unwrap();
        for lang in ["en", "it"] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            h.app.addons_tab = crate::addons_ui::Tab::with(addons.iter().map(|a| (*a, Have::Downloaded)).collect());
            h.app.options_tab = OptTab::Addons;
            // The pointer far from the window, then the frames that settle its size.
            h.frame(vec![egui::Event::PointerMoved(egui::pos2(5.0, 5.0))]);
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            let window = h.ctx.memory(|m| m.area_rect(egui::Id::unique("options"))).expect("no Options window");
            // The bar: a narrow handle, not transparent, at the right of the page.
            let bar = h.shapes.iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.fill.a() > 0 && r.rect.width() <= 12.0 && r.rect.height() >= 12.0 && r.rect.right() <= window.right() && r.rect.left() > window.right() - 40.0));
            // The wheel over the list, far down; then where the last row's texts are.
            let over = window.right_bottom() - egui::vec2(120.0, 40.0);
            let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -3000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
            h.frame(vec![egui::Event::PointerMoved(over)]);
            h.frame(vec![wheel]);
            // egui scrolls in steps over a few frames.
            for _ in 0..20 {
                h.frame(Vec::new());
            }
            let i18n = &h.app.i18n;
            let (title, about) = (format!("{} {}", i18n.t(last.name), last.component.shown), i18n.t(last.about));
            // "Downloaded." is in every row: the lowest one is the last row's.
            let downloaded = i18n.t("addon-downloaded");
            let lowest = h.painted.iter().zip(&h.painted_clip).filter(|((t, _), _)| *t == downloaded).max_by(|a, b| a.0.1.bottom().total_cmp(&b.0.1.bottom()));
            let seen = lowest.is_some_and(|((_, r), clip)| clip.expand(0.5).contains_rect(*r) && r.bottom() > window.center().y);
            assert!(h.visible(&title) && h.visible(&about) && seen, "{lang}: the last row is not all inside the page after the wheel ({title:?} {}, {about:?} {}, its status {seen})", h.visible(&title), h.visible(&about));
            assert!(bar, "{lang}: the list goes under the window's bottom and no scroll bar shows it");
            // Back to the top for the next language.
            let up = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, 3000.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
            h.frame(vec![up]);
        }
    }

    /// Help > About, in both languages (#359): the lines on the warranty under the licence and the
    /// name of the link to the libraries' licences; the slogan on one line and the window about 460
    /// points wide, no line of it broken in the middle of a phrase (Piero, 20/12), and as high as a
    /// screen 768 pixels high allows.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn about_says_no_warranty() {
        if own_folder("app_dialogs::tests::about_says_no_warranty") {
            return;
        }
        let mut h = Harness::new(&folder("about-warranty", &["a.png"]));
        h.keep_painted = true;
        for (lang, line, link) in [("en", "It comes with no warranty", "Licences of the libraries"), ("it", "È distribuito senza alcuna garanzia", "Licenze delle librerie")] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            assert!(h.app.i18n.t("about-warranty").starts_with(line), "{lang}");
            assert_eq!(h.app.i18n.t("about-third-party-link"), link, "{lang}");
            h.app.about = true;
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            // The layer of a window is its title's (`egui::Window::new`), as in `window_keys`.
            let title = h.app.i18n.t("menu-about");
            let rect = h.ctx.memory(|m| m.area_rect(egui::Id::unique(Some(title.as_str())))).expect("no About window");
            let slogan = h.app.i18n.t("about-slogan");
            let (_, line) = h.painted.iter().find(|(t, _)| *t == slogan).expect("no slogan in About");
            // One line of 16 points (its letters 15 high; two lines would be about 34), and the
            // window about 460 points wide, its margins included.
            assert!(line.height() < 26.0, "{lang}: the slogan wraps ({} points high)", line.height());
            assert!((460.0..=480.0).contains(&rect.width()) && rect.height() <= 600.0, "{lang}: About is {} × {} points", rect.width(), rect.height());
            // Every line of the window that has one after it ends a phrase (`balanced::at_phrases`).
            for shape in &h.shapes {
                let egui::Shape::Text(text) = shape else { continue };
                if !rect.contains_rect(text.visual_bounding_rect()) {
                    continue;
                }
                let rows = &text.galley.rows;
                for row in rows.iter().take(rows.len().saturating_sub(1)) {
                    let row = row.text();
                    assert!(row.trim_end().ends_with([',', ':', ';', '.']), "{lang}: a line of About broken in the middle of a phrase: {row:?}");
                }
            }
            h.key(Key::Escape);
            assert!(!h.app.about, "{lang}: Esc did not close About");
        }
    }

    /// #311: with Options open the keys never reach the grid, the viewer or the shortcuts under
    /// it, also with nothing focused; Esc still closes it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn options_keep_their_keys() {
        if own_folder("app_dialogs::tests::options_keep_their_keys") {
            return;
        }
        let mut h = options("opt-keys");
        keys_stay_in_window(&mut h, |a| a.options);
        h.blur();
        h.key(Key::Enter);
        assert!(h.app.options && h.app.viewing.is_none(), "Enter in Options opened the picture under it");
        h.blur();
        h.key(Key::Escape);
        assert!(!h.app.options, "Esc did not close Options");
    }

    /// #311: Tab past the last control of Options went on to the menus under it, and Enter pressed
    /// what it reached there; Shift+Tab and the arrows too. The keyboard goes round inside.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn tab_goes_round_options() {
        if own_folder("app_dialogs::tests::tab_goes_round_options") {
            return;
        }
        let mut h = options("opt-round");
        // Every page: its first and last controls differ (lists, fields, buttons greyed out).
        #[allow(unused_mut)]
        let mut tabs = vec![OptTab::General, OptTab::Look, OptTab::Viewer, OptTab::Slideshow, OptTab::Video, OptTab::Ocr, OptTab::Editor, OptTab::Resize, OptTab::Deleting, OptTab::Thumbnails, OptTab::Diagnostics, OptTab::Addons];
        #[cfg(feature = "pdf")]
        tabs.push(OptTab::Pdf);
        for tab in tabs {
            h.app.options_tab = tab;
            if tab == OptTab::Ocr {
                // Four of its languages' files: all of them are more than the presses of this test.
                h.app.ocr_tab = crate::ocr_options::Tab::filtered("ital");
                h.until(|a| a.ocr_tab.read(), "the languages read");
            }
            h.blur();
            crate::audit_family_1::focus_stays_in_window(&mut h);
            crate::window_keys::both_ways(&mut h, &format!("Options, {tab:?}"), 4);
            assert!(h.app.options && h.app.options_tab == tab, "Options closed, or left the page {tab:?}");
        }
    }

    /// #311: Options open with nothing focused (as they open, or after a click on their body): Tab
    /// gives the keyboard to their first control, Shift+Tab to their last one. Both did nothing:
    /// the keys of the window went to rows of buttons, and Options have none.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn tab_enters_options() {
        use eframe::egui::{Modifiers, Order};
        if own_folder("app_dialogs::tests::tab_enters_options") {
            return;
        }
        let mut h = options("opt-enter");
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
        let layer = |h: &Harness| h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).map(|r| r.layer_id);
        for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
            h.blur();
            h.frame(Vec::new());
            h.key_with(Key::Tab, modifiers);
            h.frame(Vec::new());
            assert_eq!(layer(&h).map(|l| l.order), Some(Order::Middle), "Tab {modifiers:?} with nothing focused did not reach Options");
            let a = &h.app;
            assert!(a.options && a.viewing.is_none() && (a.cursor, a.selected, a.focus) == (true, 0, crate::Focus::Grid), "Options closed, or the grid under them moved");
        }
        // With the guide over them, the guide has the keys first: Tab does not go into Options.
        h.key(Key::F1);
        assert!(h.app.help.open, "F1 did not open the guide");
        h.blur();
        h.key(Key::Tab);
        h.frame(Vec::new());
        let options = eframe::egui::Id::unique("options");
        assert!(layer(&h).is_none_or(|l| l.id != options), "Tab under the guide went into Options");
    }

    /// #311: in Server manager, with nothing focused (as it opens, or after a click on a button),
    /// Tab gives the keyboard to its first control and goes on through them; the arrows too. Tab
    /// did nothing: it went to a row of buttons that the manager has not (Piero, 24/11).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn tab_goes_through_the_server_manager() {
        use eframe::egui::Key;
        if own_folder("app_dialogs::tests::tab_goes_through_the_server_manager") {
            return;
        }
        let mut h = Harness::new(&folder("srv-tab", &["a.png"]));
        h.app.server_manager = Some(crate::address::AddressForm::manager_on(None));
        h.frame(Vec::new());
        h.blur();
        h.frame(Vec::new());
        let focused = |h: &Harness| h.ctx.memory(|m| m.focused());
        let mut seen = std::collections::HashSet::new();
        for i in 1..=4 {
            h.key(Key::Tab);
            h.frame(Vec::new());
            let now = focused(&h);
            assert!(now.is_some(), "Tab pressed {i} times: nothing has the keyboard");
            seen.extend(now);
        }
        assert!(seen.len() >= 3, "Tab went through {} controls", seen.len());
        let before = focused(&h);
        h.key(Key::ArrowDown);
        h.frame(Vec::new());
        assert!(focused(&h).is_some() && focused(&h) != before, "the arrow moved nothing");
        assert!(h.app.server_manager.is_some(), "the manager closed");
    }

    /// #311: Options over the viewer keep the keys of the viewer and the shortcuts, with the
    /// keyboard nowhere or on a control: the picture, its zoom, its turn not saved and full screen
    /// stay as they were.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn options_over_the_viewer_keep_their_keys() {
        if own_folder("app_dialogs::tests::options_over_the_viewer_keep_their_keys") {
            return;
        }
        let mut h = crate::audit_family_1::turned_middle("opt-viewer");
        h.app.options = true;
        h.frame(Vec::new());
        h.frame(Vec::new());
        let window = h.ctx.top_layer_id().expect("no window");
        let first = h.ctx.viewport(|v| v.prev_pass.widgets.get_layer(window).find(|w| w.enabled && w.sense.is_focusable()).map(|w| w.id));
        for focus in [None, first] {
            crate::audit_family_1::keys_stay_over_viewer(&mut h, |a| a.options, focus);
        }
    }

    /// #311: "Empty the thumbnail cache?" opens on Empty: Enter empties it. Esc cancels the
    /// question first, then closes Options.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn emptying_the_cache_opens_on_empty() {
        if own_folder("app_dialogs::tests::emptying_the_cache_opens_on_empty") {
            return;
        }
        let mut h = options("opt-purge");
        h.until(|_| crate::thumbcache::stats().0 == 3, "the thumbnails in the cache");
        // Gone from the disk: emptying the cache reads the folder again and must make none anew.
        for f in ["a.png", "b.png", "c.png"] {
            std::fs::remove_file(crate::audit_family_1::guard().join("opt-purge").join(f)).unwrap();
        }
        h.app.options_tab = OptTab::Thumbnails;
        // The cache writes in a thread of its own (`thumbcache::purge` only sends the order): what
        // was sent is in once `forget` is done. Read before, the count raced the writer.
        let settled = || {
            let (tx, rx) = std::sync::mpsc::channel();
            crate::thumbcache::forget("", Vec::new(), move || {
                let _ = tx.send(());
            });
            rx.recv().expect("the cache did not write");
        };
        let ask = |h: &mut Harness| {
            h.focus_somewhere();
            h.app.purge_confirm = Some((super::Emptying::Thumbnails, super::count(&h.ctx, super::Emptying::Thumbnails)));
            h.until(|a| a.purge_confirm.as_ref().is_some_and(|(_, found)| found.get().is_some_and(|f| f.0 == 3)), "the thumbnails counted");
            h.frame(Vec::new());
        };
        // Not counted yet: nothing is asked, Enter empties nothing and Esc only gives up (N43.d4).
        h.app.purge_confirm = Some((super::Emptying::Thumbnails, Arc::default()));
        h.frame(Vec::new());
        h.blur();
        h.key(Key::Enter);
        assert!(h.app.purge_confirm.is_some(), "Enter answered before the question");
        h.key(Key::Escape);
        settled();
        assert!(h.app.options && h.app.purge_confirm.is_none() && crate::thumbcache::stats().0 == 3, "Esc did not give up the count only");
        ask(&mut h);
        h.blur();
        h.key(Key::Escape);
        settled();
        assert!(h.app.options && h.app.purge_confirm.is_none() && crate::thumbcache::stats().0 > 0, "Esc did not cancel the question only");
        ask(&mut h);
        h.key(Key::Enter);
        assert!(h.app.options && h.app.purge_confirm.is_none() && h.app.viewing.is_none(), "Enter did not answer the question, or reached the grid");
        settled();
        assert_eq!(crate::thumbcache::stats().0, 0, "Enter did not empty the cache");
        h.blur();
        h.key(Key::Escape);
        assert!(!h.app.options, "Esc did not close Options");
    }

    /// What the grid shows right after "Empty the thumbnail cache". The cache holds an old
    /// thumbnail (5x5) for each picture (8x6): emptying it must make the grid show thumbnails made
    /// again from the files. `hold`: the cache's writer is kept busy (a `forget` whose `done`
    /// waits) while the grid reads again; `busy`: thumbnails of another folder queued before.
    fn stale_after_emptying(name: &str, hold: bool, busy: usize) -> Vec<[usize; 2]> {
        let mut h = options(name);
        h.until(|_| crate::thumbcache::stats().0 == 3, "the thumbnails in the cache");
        let settled = || {
            let (tx, rx) = std::sync::mpsc::channel();
            crate::thumbcache::forget("", Vec::new(), move || {
                let _ = tx.send(());
            });
            rx.recv().expect("the cache did not write");
        };
        // The oracle: the grid shows the thumbnails made from the files, 8x6.
        h.until(|a| (0..3).all(|i| matches!(a.thumbs.get(&i), Some(Ok(_)))), "the three thumbnails shown");
        let shown: Vec<[usize; 2]> = (0..3).map(|i| h.app.thumbs[&i].as_ref().unwrap().texture_at(1.0).resolution()).collect();
        assert_eq!(shown, vec![[8, 6]; 3], "the thumbnails of the files are not 8x6");
        let old = image::DynamicImage::new_rgb8(5, 5);
        for f in h.app.files().to_vec() {
            crate::thumbcache::save(&h.app.base, &f, &old);
        }
        settled();
        let (release, held) = std::sync::mpsc::channel::<()>();
        if hold {
            crate::thumbcache::forget("", Vec::new(), move || {
                let _ = held.recv();
            });
        }
        h.app.options_tab = OptTab::Thumbnails;
        h.focus_somewhere();
        h.app.purge_confirm = Some((super::Emptying::Thumbnails, Arc::new(crate::thumbcache::stats().into())));
        // The writer busy with ordinary work: thumbnails of another folder still being saved.
        for i in 0..busy {
            let f = crate::source::File { path: format!("other/{i}.jpg"), size: 1, modified: "0".into() };
            crate::thumbcache::save_data("test-busy://", &f, vec![7; 64 << 10]);
        }
        h.frame(Vec::new());
        let before = h.app.generation;
        h.key(Key::Enter);
        assert!(h.app.purge_confirm.is_none(), "Enter did not empty the cache");
        h.until(|a| (0..3).all(|i| matches!(a.thumbs.get(&i), Some(Ok(_)))), "the three thumbnails still shown");
        let _ = release.send(());
        settled();
        // Read again once the cache is empty (`Msg::Purged`), not before (audit 30/12 N25.3).
        h.until(|a| a.generation != before && (0..3).all(|i| matches!(a.thumbs.get(&i), Some(Ok(_)))), "the three thumbnails made again");
        (0..3).map(|i| h.app.thumbs[&i].as_ref().unwrap().texture_at(1.0).resolution()).collect()
    }

    /// #326: after "Empty the thumbnail cache" the grid shows thumbnails made again from the
    /// files, also while the cache's writer is busy: it got the old ones back from the cache.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn emptying_the_cache_shows_new_thumbnails_writer_busy() {
        if own_folder("app_dialogs::tests::emptying_the_cache_shows_new_thumbnails_writer_busy") {
            return;
        }
        let sizes = stale_after_emptying("opt-stale-held", true, 0);
        assert_eq!(sizes, vec![[8, 6]; 3], "after emptying the cache the grid shows the old thumbnails");
    }

    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn emptying_the_cache_shows_new_thumbnails() {
        if own_folder("app_dialogs::tests::emptying_the_cache_shows_new_thumbnails") {
            return;
        }
        assert_eq!(stale_after_emptying("opt-stale", false, 0), vec![[8, 6]; 3], "after emptying the cache the grid shows the old thumbnails");
    }

    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn emptying_the_cache_shows_new_thumbnails_writer_saving() {
        if own_folder("app_dialogs::tests::emptying_the_cache_shows_new_thumbnails_writer_saving") {
            return;
        }
        assert_eq!(stale_after_emptying("opt-stale-busy", false, 300), vec![[8, 6]; 3], "after emptying the cache the grid shows the old thumbnails");
    }

    /// #311: the outcome of Check for updates opens with Close highlighted, which Enter presses;
    /// Esc closes it too.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn update_note_opens_on_close() {
        if own_folder("app_dialogs::tests::update_note_opens_on_close") {
            return;
        }
        let mut h = Harness::new(&folder("update-note", &["a.png"]));
        for key in [Key::Enter, Key::Escape] {
            h.frame(Vec::new());
            h.app.update_note = Some("EyeCanSee is up to date.".to_string().into());
            h.frame(Vec::new());
            h.frame(Vec::new());
            assert!(h.ctx.memory(|m| m.focused()).is_some(), "Close not highlighted");
            h.key(key);
            assert!(h.app.update_note.is_none(), "{key:?} did not close the window");
        }
        // FINOP: the triangle when the check failed, not on the other outcomes.
        for (r, failed) in [(Ok(None), false), (Err("made-up error".to_string()), true)] {
            h.app.update_note = Some("Checking".to_string().into());
            h.app.tx.send(crate::loader::Msg::Update(r)).unwrap();
            h.frame(Vec::new());
            assert_eq!(h.app.update_note.as_ref().map(|n| n.warning), Some(failed));
        }
    }

    /// D11 of 16/12: a photo at 800%, then 200 typed in Options > Viewer for the largest zoom
    /// (2000%). Each figure was the largest at once: 2 and 20 came as 100% (the least), the photo
    /// went down to 100% and stayed there. The largest changes only once Enter or leaving the box
    /// says so: the photo comes down to 200%, and stays at 800% while the figures are typed.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_largest_zoom_changes_once_typed() {
        if own_folder("app_dialogs::tests::the_largest_zoom_changes_once_typed") {
            return;
        }
        let dir = folder("opt-max-zoom", &[]);
        // Large enough that fitted is under 200%.
        image::DynamicImage::new_rgb8(2000, 1500).save(dir.join("photo.png")).unwrap();
        let mut h = Harness::new(&dir);
        h.app.activate(0);
        h.until(|a| a.zoom_of == Some(0) && a.full.contains_key(&0), "the photo shown");
        h.app.zoom = Some(8.0);
        h.frame(Vec::new());
        assert_eq!((h.app.settings.max_zoom, h.app.zoom), (2000, Some(8.0)), "the photo not at 800%");
        h.app.options = true;
        h.app.options_tab = OptTab::Viewer;
        h.keep_painted = true;
        h.frame(Vec::new());
        h.frame(Vec::new());
        let label = h.app.i18n.t("opt-max-zoom");
        let (at, field) = box_beside(&h, &label, true);
        h.click(field);
        assert!(h.ctx.memory(|m| m.focused()).is_some(), "the box is not being typed in");
        // All selected on the click: the figures typed take the place of 2000.
        for figure in ["2", "0", "0"] {
            h.frame(vec![egui::Event::Text(figure.into())]);
            h.frame(Vec::new());
            assert_eq!((h.app.settings.max_zoom, h.app.zoom), (2000, Some(8.0)), "{figure} typed: the largest or the zoom changed before Enter");
        }
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert_eq!((h.app.settings.max_zoom, h.app.zoom), (200, Some(2.0)), "after Enter");
        // Leaving the box with a click elsewhere says so too.
        h.click(field);
        h.frame(vec![egui::Event::Text("150".into())]);
        h.frame(Vec::new());
        assert_eq!((h.app.settings.max_zoom, h.app.zoom), (200, Some(2.0)), "150 typed: changed before leaving the box");
        h.click(at.center());
        h.frame(Vec::new());
        assert_eq!((h.app.settings.max_zoom, h.app.zoom), (150, Some(1.5)), "after a click on the label");
    }

    /// The label `text` painted in Options (`keep_painted`), and the middle of the box of a number
    /// on its row: the first on its right (`right`), or the nearest on its left.
    fn box_beside(h: &Harness, text: &str, right: bool) -> (egui::Rect, egui::Pos2) {
        let at = h.painted.iter().find(|(t, _)| *t == text).map(|(_, r)| *r).unwrap_or_else(|| panic!("{text:?} not painted"));
        let field = h.ctx.viewport(|v| {
            let row = v.prev_pass.widgets.layers().filter(|(l, _)| l.order == egui::Order::Middle).flat_map(|(_, w)| w.iter()).filter(|w| w.enabled && w.sense.is_focusable() && (w.rect.center().y - at.center().y).abs() < 4.0);
            if right {
                row.filter(|w| w.rect.min.x >= at.max.x).min_by(|a, b| a.rect.min.x.total_cmp(&b.rect.min.x)).map(|w| w.rect)
            } else {
                row.filter(|w| w.rect.max.x <= at.min.x).max_by(|a, b| a.rect.max.x.total_cmp(&b.rect.max.x)).map(|w| w.rect)
            }
        });
        (at, field.unwrap_or_else(|| panic!("no box beside {text:?}")).center())
    }

    /// D11 of 16/12: every box of a number of the Options counts what is typed on Enter, not at
    /// each figure. 500 typed for the cache limit (1024 MB) went 5 (16 MB, the least), 50 (16
    /// again), then 500, each saved; the same with the space of the copies, the seconds of the
    /// slideshow and the measures of a preset of Resize.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_numbers_of_the_options_change_once_typed() {
        use crate::settings::Settings;
        if own_folder("app_dialogs::tests::the_numbers_of_the_options_change_once_typed") {
            return;
        }
        let mut h = options("opt-numbers");
        h.app.settings.thumb_maintenance = true;
        // A made-up preset: its one measure is the box beside the unit.
        h.app.settings.resize_presets = Some(vec![crate::presets::Preset { name: "Made-up".into(), size: crate::batch::Size::Long(1920) }]);
        h.keep_painted = true;
        type Number = fn(&Settings) -> f64;
        let preset: Number = |s| match s.resize_presets.as_deref() {
            Some([p]) => match p.size {
                crate::batch::Size::Long(n) => n as f64,
                _ => -1.0,
            },
            _ => -1.0,
        };
        let boxes: [(OptTab, &str, bool, Number, f64, f64); 4] = [
            (OptTab::Thumbnails, "opt-cache-limit", true, |s| s.thumb_cache_mb as f64, 1024.0, 500.0),
            (OptTab::Thumbnails, "opt-copies-space", true, |s| s.copies_space as f64, h.app.settings.copies_space as f64, 500.0),
            (OptTab::Slideshow, "opt-show-secs", true, |s| s.slideshow_secs as f64, h.app.settings.slideshow_secs as f64, 500.0),
            (OptTab::Resize, "batch-px", false, preset, 1920.0, 500.0),
        ];
        for (tab, label, right, number, was, typed) in boxes {
            assert_eq!(number(&h.app.settings), was, "{label}: not as at first");
            h.app.options_tab = tab;
            h.frame(Vec::new());
            h.frame(Vec::new());
            let (_, field) = box_beside(&h, &h.app.i18n.t(label), right);
            h.click(field);
            assert!(h.ctx.memory(|m| m.focused()).is_some(), "{label}: the box is not being typed in");
            for figure in ["5", "0", "0"] {
                h.frame(vec![egui::Event::Text(figure.into())]);
                h.frame(Vec::new());
                assert_eq!(number(&h.app.settings), was, "{label}: changed with {figure} typed, before Enter");
            }
            h.key(Key::Enter);
            h.frame(Vec::new());
            assert_eq!(number(&h.app.settings), typed, "{label}: after Enter");
        }
    }

    /// Audit 30/12 A30.d3: the most in GB is taken in MB too: 1000 GB chosen in MB went down by themselves.
    #[test]
    fn the_most_space_of_the_copies_in_mb() {
        use crate::settings::{Settings, SpaceUnit};
        let i18n = crate::i18n::I18n::new("en");
        for (unit, most) in [(SpaceUnit::Gb, 1000), (SpaceUnit::Mb, 1000 * 1024)] {
            let mut s = Settings { copies_unit: unit, copies_space: most, ..Settings::default() };
            crate::theme::tests::texts_pointed(egui::pos2(0.0, 0.0), |ui| super::copies_space(ui, &mut s, &i18n));
            assert_eq!(s.copies_space, most, "{unit:?}");
        }
    }

    /// G1: the Empty questions say the size as every other size, in GB from 1 GB on (the copies
    /// have 2 GB by default: "2048.0 MB" before, and with a point in Italian too).
    #[test]
    fn empty_questions_say_gb() {
        for (lang, size) in [("en", "2.0 GB"), ("it", "2,0 GB")] {
            let size = size.replace(' ', &crate::human::NBSP.to_string());
            let i18n = crate::i18n::I18n::new(lang);
            let said = crate::human::size(&i18n, 2 << 30);
            assert_eq!(said, size);
            for question in ["opt-purge-confirm", "opt-copies-empty-confirm"] {
                let text = i18n.t_args(question, &[("n", "3"), ("size", &said)]);
                assert!(text.contains(&format!("({size})?")) && !text.contains("MB"), "{lang} {question}: {text}");
            }
        }
    }
}
