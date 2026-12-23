//! Options > PDF (feature `pdf`): the PDFs opened with EyeCanSee (Linux), the wheel on a PDF, whether the rules a PDF's owner writes in
//! it are kept (printing, PST; copying its text, choice 10: `pdf_select::Selection::copy_anyway`; changing its
//! pages, `pdf_pages`).
//! How its pages are scaled on paper is chosen in the print window (PS4, `print::window`).

use eframe::egui;

use crate::i18n::I18n;
use crate::settings::Settings;

/// The tab. `Some` when its first box was clicked: whether PDFs open with EyeCanSee from now on
/// (`App::pdf_default_set`). The box is as the system has it now, not remembered: another program
/// may have been chosen meanwhile; no box where the choice cannot be made (`pdf_default::shown`).
pub(crate) fn tab(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n) -> Option<bool> {
    let t = |id| i18n.t(id);
    let mut chosen = None;
    if let Some(mut on) = crate::pdf_default::shown() {
        if ui.checkbox(&mut on, t("default-app-pdf")).changed() {
            chosen = Some(on);
        }
        ui.add_space(6.0);
    }
    // The wheel always scrolls a PDF's pages (PDF35, choice 9), once under the Viewer tab's wheel.
    ui.weak(t("opt-wheel-pdf"));
    ui.add_space(6.0);
    ui.checkbox(&mut s.pdf_print_rule, t("opt-pdf-print-rule"));
    ui.checkbox(&mut s.pdf_copy_rule, t("opt-pdf-copy-rule"));
    if crate::pdf_pages::on() {
        ui.checkbox(&mut s.pdf_change_rule, t("opt-pdf-change-rule"));
        ui.weak(t("opt-pdf-rules-about-change"));
    } else {
        ui.weak(t("opt-pdf-rules-about"));
    }
    chosen
}
