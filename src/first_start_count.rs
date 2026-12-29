//! The last page of the first-start window in a copy that is counted (#443, `copy_count.rs`): one
//! request, whether to count this copy among those in use, with its box off. Asked once: whoever
//! starts the first time after the other pages, whoever updates with the new add-ons or alone.
//! Yes is only the box ticked and Done; anything else is no. That no is kept as soon as the page
//! is shown (`count_shown`) and saved when the window closes, or EyeCanSee does, so closing it
//! there does not bring the question back; only a crash on that page does, with the box still
//! off. The same answer, to change at any time, is in Options > General.

use eframe::egui;

use crate::first_start::{Page, Plan};
use crate::i18n::I18n;
use crate::settings::Settings;

/// The privacy policy, in English only.
const PRIVACY: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/PRIVACY.md");

/// Side of the logo: the size of its texture, so it is sharp.
const LOGO: f32 = 96.0;

/// The plan of this start (`first_start::at_start`) with the question as its last page, or alone
/// when there was nothing else to show: only in a copy that asks it (`count`), not asked yet, and
/// not started with an address. As with the other pages, no tip of the day today.
pub(crate) fn plan(s: &mut Settings, plan: Option<Plan>, count: bool, opened_with_address: bool, today: u64) -> Option<Plan> {
    if !count || opened_with_address || s.count_copy.is_some() {
        return plan;
    }
    s.tips_day = Some(today);
    let mut plan = plan.unwrap_or(Plan { pages: Vec::new(), addons: Vec::new(), updates: Vec::new() });
    plan.pages.push(Page::Count);
    Some(plan)
}

impl Settings {
    /// The question is on screen, or its window closed before it: no, until Done says yes. An
    /// answer given meanwhile in another window is kept.
    pub(crate) fn count_shown(&mut self) {
        if self.count_copy.is_none() {
            self.read_count();
            self.count_copy.get_or_insert(false);
        }
    }

    /// The window closed, with the question among the pages of `plan`; `yes`: its box ticked and
    /// Done. True for that yes: once the settings are saved the caller counts this copy
    /// (`copy_count::read_now`).
    #[must_use]
    pub(crate) fn count_answered(&mut self, plan: &Plan, yes: bool) -> bool {
        if !plan.pages.contains(&Page::Count) {
            return false;
        }
        self.count_shown();
        if yes {
            self.count_copy = Some(true);
        }
        log!("first start: this copy counted: {:?}", self.count_copy);
        yes
    }
}

/// The page: the logo, the request in large letters, the box right under it, then, small and faint,
/// how the count works, and the link to the privacy policy.
pub(crate) fn page(ui: &mut egui::Ui, logo: egui::TextureId, on: &mut bool, i18n: &I18n) {
    ui.vertical_centered(|ui| {
        ui.add_space(24.0);
        ui.image((logo, egui::vec2(LOGO, LOGO)));
        ui.add_space(20.0);
        ui.label(crate::first_start_ui::title(i18n.t("count-copy-title")));
        ui.add_space(10.0);
    });
    ui.add(egui::Label::new(egui::RichText::new(i18n.t("count-copy-text")).size(16.0)).wrap());
    ui.add_space(18.0);
    crate::first_start_default::tick_row(ui, &i18n.t("count-copy-yes"), on);
    ui.add_space(18.0);
    let how = egui::RichText::new(i18n.t("count-copy-how")).size(12.0).color(crate::theme::faint(ui.visuals()));
    ui.add(egui::Label::new(how).wrap());
    ui.add_space(6.0);
    privacy(ui, i18n);
}

/// The link to the privacy policy.
fn privacy(ui: &mut egui::Ui, i18n: &I18n) {
    ui.hyperlink_to(i18n.t("count-copy-privacy"), PRIVACY);
}

/// The row of Options > General: the box and the link. Not answered yet (`None`) it shows off, and
/// stays not answered until it is clicked.
pub(crate) fn option(ui: &mut egui::Ui, answer: &mut Option<bool>, i18n: &I18n) {
    ui.horizontal(|ui| {
        let mut on = *answer == Some(true);
        if ui.checkbox(&mut on, i18n.t("opt-count-copy")).on_hover_text(i18n.t("opt-count-copy-hint")).changed() {
            *answer = Some(on);
        }
        privacy(ui, i18n);
    });
}

#[cfg(test)]
mod tests;
