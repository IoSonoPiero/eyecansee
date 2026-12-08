//! Options > PDF (feature `pdf`): the wheel on a PDF, whether the rules a PDF's owner writes in it
//! are kept (printing, PST; copying its text, choice 10: `pdf_select::Selection::copy_anyway`), and
//! the PDF engine downloaded again (PMB).

use eframe::egui;

use crate::App;
use crate::i18n::I18n;
use crate::settings::Settings;

/// What the tab needs that is not in the settings: the engine's size as the button says it
/// (`None`: no engine for this system), and a download of it under way.
pub(crate) struct Engine {
    pub(crate) size: Option<String>,
    pub(crate) busy: bool,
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
    let again = ui.add_enabled(!engine.busy, egui::Button::new(i18n.t_args("opt-pdf-engine-again", &[("size", size)]))).clicked();
    ui.weak(t("opt-pdf-engine-again-about"));
    again
}

impl App {
    /// What `tab` needs, read before the Options window borrows the settings.
    pub(crate) fn pdf_options_engine(&self) -> Engine {
        Engine { size: crate::component::PDF.map(|c| self.human_size(c.size)), busy: crate::downloads::running(&self.downloads.pdf) }
    }

    /// After the Options window: the engine downloaded again when asked, even if it is there, with
    /// the same download and check of its SHA-256 as the first time.
    pub(crate) fn pdf_engine_again(&mut self, ctx: &egui::Context, again: bool) {
        let Some(c) = crate::component::PDF.filter(|_| again) else { return };
        // The running engine holds its files; downloaded again even where they are (`install_in`).
        crate::pdf_engine::stop();
        crate::component::broke(c.kind);
        if self.downloads.start(c, ctx) {
            log!("options: downloading the PDF engine again");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// Download the PDF engine again (PMB): the same download as the first one, also when the
    /// engine is there (`install_in` downloads a broken add-on again); the rules on at first.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_engine_downloaded_again() {
        if own_folder("pdf_options::tests::the_engine_downloaded_again") {
            return;
        }
        let c = crate::component::PDF.unwrap();
        crate::component::pretend_installed(&c);
        let mut h = Harness::new(&folder("pdf-options-again", &["a.png"]));
        assert!(h.app.settings.pdf_print_rule && h.app.settings.pdf_copy_rule);
        let engine = h.app.pdf_options_engine();
        assert_eq!((engine.size, engine.busy), (Some(h.app.human_size(c.size)), false));
        let ctx = h.ctx.clone();
        h.app.pdf_engine_again(&ctx, false);
        assert!(h.app.downloads.pdf.is_none() && !crate::component::broken(c.kind), "not without the click");
        h.app.pdf_engine_again(&ctx, true);
        assert!(h.app.downloads.pdf.is_some(), "downloading");
        assert!(crate::component::broken(c.kind), "downloaded again even though it is there");
    }
}
