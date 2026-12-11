//! Options > PDF (feature `pdf`): the wheel on a PDF, whether the rules a PDF's owner writes in
//! it are kept (printing, PST; copying its text, choice 10: `pdf_select::Selection::copy_anyway`),
//! and how its pages are scaled on paper (Print scaling, PSV: `print_layout::place_scaled`).

use eframe::egui;

use crate::i18n::I18n;
use crate::settings::{PrintScaling, Settings};

/// The tab.
pub(crate) fn tab(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n) {
    let t = |id| i18n.t(id);
    // The wheel always scrolls a PDF's pages (PDF35, choice 9), once under the Viewer tab's wheel.
    ui.weak(t("opt-wheel-pdf"));
    ui.add_space(6.0);
    ui.checkbox(&mut s.pdf_print_rule, t("opt-pdf-print-rule"));
    ui.checkbox(&mut s.pdf_copy_rule, t("opt-pdf-copy-rule"));
    ui.weak(t("opt-pdf-rules-about"));
    ui.add_space(6.0);
    ui.label(t("opt-pdf-print-scaling"));
    ui.radio_value(&mut s.pdf_print_scaling, PrintScaling::None, t("opt-pdf-print-scaling-none"));
    ui.radio_value(&mut s.pdf_print_scaling, PrintScaling::Shrink, t("opt-pdf-print-scaling-shrink"));
    ui.radio_value(&mut s.pdf_print_scaling, PrintScaling::Fit, t("opt-pdf-print-scaling-fit"));
    ui.weak(t("opt-pdf-print-scaling-about"));
}
