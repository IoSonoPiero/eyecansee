//! The bars of the pages that change a file, the editor (`edit_page`) and the pages of a PDF
//! (`pdf_pages`): at the right end of the top one the ✕ and the save button with its arrow, whose
//! menu has the other saves; at the bottom the blue one, with the Keys button. How the top one is
//! laid out: `edit_page::bar_fit`.

use eframe::egui::{self, Color32};

use crate::edit_page::bar_fit::{ARROW_ICON, ARROW_MIN, SAVE_GAP};
use crate::i18n::I18n;
use crate::icons::{self, Line};

/// "Name (key)".
pub(crate) fn tip(i18n: &I18n, id: &str, key: &str) -> String {
    format!("{} ({key})", i18n.t(id))
}

/// A button of a bar: on hover its name and key, when off also why.
pub(crate) fn bar_button(ui: &mut egui::Ui, button: egui::Button, tip: String, off: Option<String>) -> bool {
    let r = ui.add_enabled(off.is_none(), button).on_hover_text(&tip);
    match off {
        Some(why) => r.on_disabled_hover_text(format!("{tip}\n{why}")).clicked(),
        None => r.clicked(),
    }
}

/// The save button and at its right the arrow of the menu with the other saves (`menu`), drawn right
/// to left; `true` when the button is clicked. `label`, `tip` and `off` are the button's
/// (`bar_button`).
pub(crate) fn save_split(ui: &mut egui::Ui, i18n: &I18n, (label, tip, off): (String, String, Option<String>), menu: impl FnOnce(&mut egui::Ui)) -> bool {
    let solid = crate::theme::solid(ui.visuals());
    ui.spacing_mut().item_spacing.x = SAVE_GAP;
    let arrow = egui::Button::image(icons::line_in(ui.ctx(), Line::Down, ARROW_ICON, Color32::WHITE)).fill(solid).min_size(egui::vec2(ARROW_MIN, icons::BUTTON.y));
    let (r, _) = egui::containers::menu::MenuButton::from_button(arrow).ui(ui, menu);
    r.on_hover_text(i18n.t("edit-save-more"));
    let main = crate::theme::main_button(ui, label).min_size(egui::vec2(0.0, icons::BUTTON.y));
    let clicked = bar_button(ui, main, tip, off);
    ui.spacing_mut().item_spacing.x = 8.0;
    clicked
}

/// The ✕ that closes the page, as Esc.
pub(crate) fn close_button(ui: &mut egui::Ui, i18n: &I18n) -> bool {
    bar_button(ui, icons::button(ui, Line::Close), tip(i18n, "rc-close", &i18n.t("key-esc")), None)
}

/// The blue bar at the bottom, `id`, its texts white.
pub(crate) fn status<R>(ui: &mut egui::Ui, id: &'static str, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    let bar = egui::Frame::side_top_panel(ui.style()).fill(crate::theme::solid(ui.visuals()));
    egui::Panel::bottom(id).frame(bar).show(ui, |ui| {
        ui.visuals_mut().override_text_color = Some(Color32::WHITE);
        add(ui)
    })
}

/// The Keys button of that bar. Blue on white, as the viewer's: the bar makes every text white.
pub(crate) fn keys_button(ui: &mut egui::Ui, i18n: &I18n) -> egui::Response {
    ui.add(icons::bar_text(ui, i18n.t("keys-button")))
}
