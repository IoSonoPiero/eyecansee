//! Options > PDF (feature `pdf`), a card for each subject: the PDFs opened with EyeCanSee (Linux);
//! whether the rules a PDF's owner writes in it are kept (printing, PST; copying its text, choice
//! 10: `pdf_select::Selection::copy_anyway`; changing its pages, `pdf_pages`); the wheel on a PDF.
//! How its pages are scaled on paper is chosen in the print window (PS4, `print::window`).

use eframe::egui;

use crate::i18n::I18n;
use crate::settings::Settings;
use crate::theme::titled_card;

/// The space between two cards, as between the add-ons.
const BETWEEN: f32 = 8.0;

/// The tab, a card for each subject. `Some` when its first box was clicked: whether PDFs open with
/// EyeCanSee from now on (`App::pdf_default_set`). The box is as the system has it now, not
/// remembered: another program may have been chosen meanwhile; no box, and no card, where the
/// choice cannot be made (`pdf_default::shown`).
pub(crate) fn tab(ui: &mut egui::Ui, s: &mut Settings, i18n: &I18n) -> Option<bool> {
    let (t, width) = (|id| i18n.t(id), ui.available_width());
    let mut chosen = None;
    if let Some(mut on) = crate::pdf_default::shown() {
        titled_card(ui, width, &t("default-app-title"), |ui| {
            if ui.checkbox(&mut on, t("default-app-pdf")).changed() {
                chosen = Some(on);
            }
        });
        ui.add_space(BETWEEN - ui.spacing().item_spacing.y);
    }
    titled_card(ui, width, &t("opt-pdf-rules-title"), |ui| {
        ui.checkbox(&mut s.pdf_print_rule, t("opt-pdf-print-rule"));
        ui.checkbox(&mut s.pdf_copy_rule, t("opt-pdf-copy-rule"));
        let change = crate::pdf_pages::on();
        if change {
            ui.checkbox(&mut s.pdf_change_rule, t("opt-pdf-change-rule"));
        }
        ui.indent("pdf-rules-about", |ui| ui.weak(t(if change { "opt-pdf-rules-about-change" } else { "opt-pdf-rules-about" })));
    });
    ui.add_space(BETWEEN - ui.spacing().item_spacing.y);
    // The wheel always scrolls a PDF's pages (PDF35, choice 9): nothing to choose, so it is last.
    titled_card(ui, width, &t("opt-pdf-wheel-title"), |ui| ui.label(t("opt-wheel-pdf")));
    chosen
}

#[cfg(all(test, not(windows)))]
mod tests {
    use eframe::egui;

    use crate::audit_family_1::{Harness, folder, own_folder};

    /// SCHPDF: a card for each subject, one under the other, as wide as the page; the first only
    /// where the box is, the wheel's sentence last, in the colour of the text.
    #[test]
    fn a_card_for_each_subject() {
        if own_folder("pdf_options::tests::a_card_for_each_subject") {
            return;
        }
        crate::pdf_default::tests::in_the_menu();
        let mut h = Harness::new(&folder("pdf-cards", &["a.png"]));
        h.keep_painted = true;
        (h.app.options, h.app.options_tab) = (true, crate::OptTab::Pdf);
        // The window comes in by a fade: whole before its colours are read.
        for _ in 0..30 {
            h.frame(Vec::new());
        }
        for engine in [false, true] {
            if engine {
                crate::component::pretend_installed(&crate::component::PDF.unwrap());
            }
            crate::pdf_default::forget();
            for lang in ["it", "en"] {
                h.app.i18n = crate::i18n::I18n::new(lang);
                the_cards(&mut h, engine, false);
                let _on = crate::pdf_pages::pretend_on();
                the_cards(&mut h, engine, true);
            }
        }
    }

    /// The tab as shown now: with the box of the default app or not, with the rule on changing or not.
    fn the_cards(h: &mut Harness, default_app: bool, change: bool) {
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let state = format!("box {default_app}, change {change}");
        let window = h.ctx.memory(|m| m.area_rect(egui::Id::unique("options"))).expect("no Options window");
        let about = if change { "opt-pdf-rules-about-change" } else { "opt-pdf-rules-about" };
        let mut all = vec![vec!["opt-pdf-rules-title", "opt-pdf-print-rule", "opt-pdf-copy-rule"], vec!["opt-pdf-wheel-title", "opt-wheel-pdf"]];
        all[0].extend(change.then_some("opt-pdf-change-rule").into_iter().chain([about]));
        if default_app {
            all.insert(0, vec!["default-app-title", "default-app-pdf"]);
        }
        let at = |id: &str| h.painted.iter().find(|(t, _)| *t == h.app.i18n.t(id)).map(|(_, r)| *r);
        for (id, there) in [("default-app-title", default_app), ("default-app-pdf", default_app), ("opt-pdf-change-rule", change)] {
            assert_eq!(at(id).is_some(), there, "{state}: {id}");
        }
        let fill = crate::theme::card(&h.ctx.global_style().visuals).fill;
        let cards: Vec<egui::Rect> = h.shapes.iter().filter_map(|s| if let egui::Shape::Rect(r) = s { (r.fill == fill && r.rect.width() > 500.0 && window.contains_rect(r.rect) && r.rect.height() < 200.0).then_some(r.rect) } else { None }).collect();
        assert_eq!(cards.len(), all.len(), "{state}: {cards:?}");
        for (card, ids) in cards.iter().zip(&all) {
            assert_eq!(card.x_range(), cards[0].x_range(), "{state}: as wide as the others");
            let mut above = card.top();
            for id in ids {
                let text = at(id).unwrap_or_else(|| panic!("{state}: {id} not painted"));
                assert!(card.contains_rect(text) && text.top() > above, "{state}: {id} at {text:?} in {card:?}, under {above}");
                above = text.top();
            }
        }
        for two in cards.windows(2) {
            assert!((two[1].top() - two[0].bottom() - 8.0).abs() < 1.0, "{state}: {two:?}");
        }
        assert!(cards.last().unwrap().bottom() < window.bottom(), "{state}: {cards:?} in {window:?}");
        // The explanation goes with its boxes, under their words; the wheel's sentence is not grey.
        assert!(at(about).unwrap().left() > cards[all.len() - 2].left() + 20.0, "{state}: the explanation is not moved in");
        let colour = |id: &str| {
            let words = h.app.i18n.t(id);
            h.shapes.iter().find_map(|s| if let egui::Shape::Text(t) = s { (t.galley.text() == words).then(|| if t.galley.job.sections[0].format.color == egui::Color32::PLACEHOLDER { t.fallback_color } else { t.galley.job.sections[0].format.color }) } else { None })
        };
        assert_eq!(colour("opt-wheel-pdf"), Some(h.ctx.global_style().visuals.text_color()), "{state}");
        assert_ne!(colour(about), colour("opt-wheel-pdf"), "{state}");
    }
}
