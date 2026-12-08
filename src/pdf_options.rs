//! Options > PDF (feature `pdf`): the wheel on a PDF, whether the rules a PDF's owner writes in it
//! are kept (printing, PST; copying its text, choice 10: `pdf_select::Selection::copy_anyway`), and
//! the PDF engine downloaded again (PMB).

use eframe::egui;

use crate::App;
use crate::addons_ui::State;
use crate::i18n::I18n;
use crate::settings::Settings;

/// What the tab needs that is not in the settings: the engine's size as the button says it
/// (`None`: no engine for this system) and in bytes, and where its download is: one under way
/// (started anywhere), or how the one of this tab ended.
pub(crate) struct Engine {
    pub(crate) size: Option<String>,
    pub(crate) total: u64,
    pub(crate) state: State,
}

/// The tab; true when "Download the PDF engine again" is clicked.
pub(crate) fn tab(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n, engine: &Engine) -> bool {
    let t = |id| i18n.t(id);
    // The wheel always scrolls a PDF's pages (PDF35, choice 9), once under the Viewer tab's wheel.
    ui.weak(t("opt-wheel-pdf"));
    ui.add_space(6.0);
    ui.checkbox(&mut s.pdf_print_rule, t("opt-pdf-print-rule"));
    ui.checkbox(&mut s.pdf_copy_rule, t("opt-pdf-copy-rule"));
    ui.weak(t("opt-pdf-rules-about"));
    let Some(size) = &engine.size else { return false };
    ui.add_space(6.0);
    // While it downloads, the bar of Options > Add-ons in the button's place; then under the
    // button how it went, as there (Piero, 9/12).
    let mut again = false;
    if let State::Running(done) = engine.state {
        crate::addons_ui::progress_line(ui, done, engine.total, i18n);
    } else {
        again = ui.button(i18n.t_args("opt-pdf-engine-again", &[("size", size)])).clicked();
        match &engine.state {
            State::Done => {
                ui.weak(t("addon-downloaded"));
            }
            State::Failed(e) => crate::addons_ui::failed_line(ui, e, i18n),
            State::Idle | State::Running(_) => {}
        }
    }
    ui.weak(t("opt-pdf-engine-again-about"));
    again
}

impl App {
    /// What `tab` needs, read before the Options window borrows the settings.
    pub(crate) fn pdf_options_engine(&self) -> Engine {
        let d = &self.downloads;
        let slot = if crate::downloads::running(&d.pdf) { &d.pdf } else { &d.pdf_again };
        let c = crate::component::PDF;
        Engine { size: c.map(|c| self.human_size(c.size)), total: c.map_or(0, |c| c.size), state: crate::addons_ui::state(slot) }
    }

    /// After the Options window: the engine downloaded again when asked, even if it is there, with
    /// the same download and check of its SHA-256 as the first time.
    pub(crate) fn pdf_engine_again(&mut self, ctx: &egui::Context, again: bool) {
        let Some(c) = crate::component::PDF.filter(|_| again) else { return };
        // The running engine holds its files; downloaded again even where they are, and kept if
        // the download fails (`component::install_over`).
        crate::pdf_engine::stop();
        if self.downloads.start_again(c, ctx) {
            log!("options: downloading the PDF engine again");
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::component::{Download, Have};

    /// The PDF tab of Options, open, its texts kept.
    fn pdf_tab(name: &str) -> Harness {
        let mut h = Harness::new(&folder(name, &["a.png"]));
        h.keep_painted = true;
        h.app.options = true;
        h.app.options_tab = crate::OptTab::Pdf;
        // The frames that settle the window's size: drawn, not only measured.
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        h
    }

    /// Where the PDF engine is for Options > Add-ons.
    fn have() -> Have {
        crate::component::addons().iter().find(|a| a.component.kind == "pdf-engine").map(crate::component::have).unwrap()
    }

    /// Download the PDF engine again (PMB): the same download as the first one, also when the
    /// engine is there (`component::install_over`); the rules on at first. When it fails, the
    /// engine there stays: downloaded for Options > Add-ons and in use, not missing until the
    /// program closes (it was taken as broken).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_engine_downloaded_again() {
        if own_folder("pdf_options::tests::the_engine_downloaded_again") {
            return;
        }
        let c = crate::component::PDF.unwrap();
        crate::component::pretend_installed(&c);
        // Options open: once it closes, how the download ended is forgotten.
        let mut h = pdf_tab("pdf-options-again");
        assert!(h.app.settings.pdf_print_rule && h.app.settings.pdf_copy_rule);
        let engine = h.app.pdf_options_engine();
        assert_eq!((engine.size, engine.total), (Some(h.app.human_size(c.size)), c.size));
        assert!(matches!(engine.state, crate::addons_ui::State::Idle));
        let ctx = h.ctx.clone();
        h.app.pdf_engine_again(&ctx, false);
        assert!(h.app.downloads.pdf.is_none(), "not without the click");
        h.app.pdf_engine_again(&ctx, true);
        assert!(h.app.downloads.pdf.is_some() && h.app.downloads.pdf_again.is_some(), "downloading");
        // In the tests a download fails at once.
        h.until(|app| app.downloads.pdf_again.as_ref().is_some_and(|d| d.result.lock().unwrap().is_some()), "the download's end");
        assert!(matches!(h.app.pdf_options_engine().state, crate::addons_ui::State::Failed(_)));
        assert!(!crate::component::broken(c.kind), "the engine there not taken as broken");
        assert_eq!(have(), Have::Downloaded, "Options > Add-ons: still downloaded");
        assert!(crate::pdf_engine::available(), "the engine there still in use");
    }

    /// The tab while the engine downloads again (Piero, 9/12): the bar of Options > Add-ons in the
    /// button's place; at the end "Downloaded." under the button, also once the download's place
    /// is emptied (the PDFs made again); if it fails, the error of Options > Add-ons. Closing
    /// Options forgets how it ended.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_tab_says_how_the_download_goes() {
        if own_folder("pdf_options::tests::the_tab_says_how_the_download_goes") {
            return;
        }
        let c = crate::component::PDF.unwrap();
        crate::component::pretend_installed(&c);
        let mut h = pdf_tab("pdf-options-says");
        let (button, downloaded) = (h.app.i18n.t_args("opt-pdf-engine-again", &[("size", &h.app.human_size(c.size))]), h.app.i18n.t("addon-downloaded"));
        assert!(h.visible(&button) && !h.visible(&downloaded), "at first the button only: {:?}", h.painted);
        // Under way: the bar and how far it is, no button.
        let d = std::sync::Arc::new(Download::default());
        d.done.store(c.size / 2, std::sync::atomic::Ordering::Relaxed);
        (h.app.downloads.pdf, h.app.downloads.pdf_again) = (Some(d.clone()), Some(d.clone()));
        h.frame(Vec::new());
        let progress = crate::addons_ui::progress_text(&h.app.i18n, c.size / 2, c.size);
        assert!(h.visible(&progress) && !h.visible(&button), "the bar in the button's place");
        assert!(h.shapes.iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.fill == crate::theme::accent(&h.ctx.global_style().visuals))), "the bar drawn");
        // Arrived: the download's place emptied at once, "Downloaded." stays.
        *d.result.lock().unwrap() = Some(Ok(()));
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(h.app.downloads.pdf.is_none(), "emptied once arrived");
        assert!(h.visible(&button) && h.visible(&downloaded) && !h.visible(&progress), "Downloaded. under the button");
        // Failed: the error of Options > Add-ons.
        let d = std::sync::Arc::new(Download::default());
        *d.result.lock().unwrap() = Some(Err("no downloads in tests".into()));
        (h.app.downloads.pdf, h.app.downloads.pdf_again) = (Some(d.clone()), Some(d));
        h.frame(Vec::new());
        let failed = crate::addons_ui::failed_text(&h.app.i18n, "no downloads in tests");
        assert!(h.visible(&button) && !h.visible(&downloaded), "the button again");
        assert!(h.painted.iter().any(|(t, _)| *t == failed), "the error of Options > Add-ons");
        // Options closed: how it ended forgotten.
        h.app.options = false;
        h.frame(Vec::new());
        assert!(h.app.downloads.pdf_again.is_none());
    }
}
