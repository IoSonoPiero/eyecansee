//! The default app page of the first-start window (Windows, #325): its title, why Windows lets
//! only the user choose, the logo, and a large **Make EyeCanSee the default…** that opens the
//! Windows page where the types are chosen (`default_app.rs`). The button that closes never waits
//! for it. Shown as the last page in a copy Windows knows (`default_app::ask_at_start`). On Linux
//! the same place has a box for the PDF documents alone (`pdf_page`, #396, `pdf_default.rs`).

use eframe::egui;

use crate::first_start_desktop::{Line, line};
use crate::i18n::I18n;

/// Where the page is: Back and Next keep it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum State {
    /// The button not pressed yet.
    Ask,
    /// Settings was opened.
    Opened,
    /// Settings could not be opened: the reason, on hover and in the log.
    Failed(String),
}

/// Side of the logo: the size of its texture, so it is sharp.
const LOGO: f32 = 96.0;
/// Height of the button.
const BUTTON: f32 = 52.0;
/// Side of the box to tick, as on the add-ons' cards.
const TICK: f32 = 20.0;

/// The line under the button; `general`: Windows opens the general page (`default_app::general_page`).
fn look(d: &State, general: bool) -> Line<'_> {
    match d {
        State::Ask => Line::Weak("default-app-later"),
        State::Opened if general => Line::Plain("default-app-opened-w10"),
        State::Opened => Line::Plain("default-app-opened"),
        State::Failed(why) => Line::Failed("default-app-failed", why),
    }
}

/// The page of Windows. `logo`: the app's icon, 96 pixels; `pdfs`: the PDF engine is ticked or
/// here, so the page says to choose .pdf too.
pub(crate) fn page(ui: &mut egui::Ui, logo: egui::TextureId, d: &mut State, pdfs: bool, i18n: &I18n) {
    page_with(ui, logo, d, (pdfs, crate::default_app::general_page()), i18n, open_here);
}

/// The page of Linux: the box that makes EyeCanSee the app of the PDF documents, and where to
/// change it later. What it does is done once the window closes (`App::pdf_default_chosen`).
pub(crate) fn pdf_page(ui: &mut egui::Ui, logo: egui::TextureId, on: &mut bool, i18n: &I18n) {
    head(ui, logo, i18n.t("default-app-pdf-text"), i18n);
    tick_row(ui, &i18n.t("default-app-pdf"), on);
    // At the bottom, as the last lines of the add-ons page.
    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
        ui.add_space(16.0);
        crate::balanced::label(ui, egui::RichText::new(i18n.t("default-app-pdf-later")).weak());
    });
}

/// A card with `text` and a box to tick at its right, the whole card to click, as an add-on's.
pub(crate) fn tick_row(ui: &mut egui::Ui, text: &str, on: &mut bool) {
    let id = ui.scope_id().with(text);
    let over = ui.ctx().read_response(id).is_some_and(|r| r.hovered() || r.has_focus());
    let v = ui.visuals();
    let frame = match (*on, over) {
        (true, _) => crate::theme::card_chosen(v),
        (_, true) => crate::theme::card(v).stroke(v.widgets.hovered.bg_stroke),
        _ => crate::theme::card(v),
    };
    let card = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.style_mut().interaction.selectable_labels = false;
        ui.horizontal(|ui| {
            ui.set_min_height(TICK);
            ui.set_max_width(ui.available_width() - TICK - 12.0);
            ui.add(egui::Label::new(egui::RichText::new(text).family(egui::FontFamily::Name(crate::BOLD.into())).strong()).wrap());
        });
    });
    let response = ui.interact(card.response.rect, id, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, text));
    let right = card.response.rect.right() - frame.total_margin().sum().x / 2.0;
    crate::addons_ui::tick(ui, egui::Rect::from_center_size(egui::pos2(right - TICK / 2.0, card.response.rect.center().y), egui::Vec2::splat(TICK)), *on);
    *on ^= response.clicked();
}

/// The title, `text` under it and the logo.
fn head(ui: &mut egui::Ui, logo: egui::TextureId, text: String, i18n: &I18n) {
    ui.vertical_centered(|ui| {
        ui.add_space(24.0);
        ui.label(crate::first_start_ui::title(i18n.t("default-app-title")));
        ui.add_space(6.0);
        ui.add(egui::Label::new(crate::save_dialogs::rich(ui, &text)).wrap());
        ui.add_space(24.0);
        ui.image((logo, egui::vec2(LOGO, LOGO)));
        ui.add_space(24.0);
    });
}

/// What the button does here: the address of this copy's page (`default_app::here`).
fn open_here() -> Result<(), String> {
    match crate::default_app::here() {
        Some(crate::default_app::Way::Open(uri)) => crate::default_app::open(&uri),
        _ => Err(crate::fault::said("default-app-unknown-copy", "")),
    }
}

/// `page`, with what the button does given: the tests open nothing.
fn page_with(ui: &mut egui::Ui, logo: egui::TextureId, d: &mut State, (pdfs, general): (bool, bool), i18n: &I18n, open: impl FnOnce() -> Result<(), String>) {
    head(ui, logo, i18n.t(if general { "default-app-text-w10" } else { "default-app-text" }), i18n);
    let text = egui::RichText::new(i18n.t("default-app-button")).font(egui::FontId::new(16.0, egui::FontFamily::Name(crate::BOLD.into())));
    let pressed = ui.add_sized([ui.available_width(), BUTTON], egui::Button::new(text)).clicked();
    if pdfs {
        ui.add_space(14.0);
        let text = egui::RichText::new(i18n.t("default-app-pdf-too")).family(egui::FontFamily::Name(crate::BOLD.into()));
        ui.vertical_centered(|ui| ui.add(egui::Label::new(text).wrap()));
    }
    line(ui, look(d, general), i18n);
    if pressed {
        *d = match open() {
            Ok(()) => State::Opened,
            Err(why) => State::Failed(why),
        };
        log!("first start: default app: {d:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons_ui::tests::{click, headless};

    /// Audit 2.30 (Q30): a copy Windows does not know, and an address of a Windows app off
    /// Windows, travel as words of the program (`fault::said`), put in the user's language where
    /// they are shown (the hint of the line under the button); they were English.
    #[cfg(not(windows))]
    #[test]
    fn q30_not_opened_said() {
        assert_eq!(open_here(), Err("default-app-unknown-copy\u{1}".to_string()));
        assert_eq!(crate::update::open_uri("ms-settings:defaultapps"), Err("default-app-bad-address\u{1}ms-settings:defaultapps".to_string()));
    }

    /// The line says what the button did: nothing yet, Settings opened, or why it failed.
    #[test]
    fn the_line_follows_the_button() {
        for general in [false, true] {
            assert_eq!(look(&State::Ask, general), Line::Weak("default-app-later"));
            assert_eq!(look(&State::Failed("no".into()), general), Line::Failed("default-app-failed", "no"));
        }
        assert_eq!(look(&State::Opened, false), Line::Plain("default-app-opened"));
        assert_eq!(look(&State::Opened, true), Line::Plain("default-app-opened-w10"));
    }

    /// The page drawn whole, in every state and both languages, with the texts of Windows 11 and
    /// the longer ones of Windows 10 (W10P), fits the body of the window: the
    /// buttons under it do not move. A click on the button opens Settings; after a failure it
    /// tries again.
    #[test]
    fn the_page_fits_and_opens() {
        let (ctx, area) = headless();
        let logo = egui::TextureId::default();
        let body = egui::vec2(512.0, crate::first_start_ui::BODY);
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            for (state, general) in [State::Ask, State::Opened, State::Failed("x".into())].into_iter().flat_map(|s| [(s.clone(), false), (s, true)]) {
                let mut used = egui::Rect::NOTHING;
                for _ in 0..2 {
                    crate::addons_ui::tests::frame(&ctx, Vec::new(), |ui| {
                        used = ui.allocate_ui(body, |ui| page_with(ui, logo, &mut state.clone(), (true, general), &i18n, || unreachable!())).response.rect;
                    });
                }
                assert!(used.height() <= body.y && used.width() <= body.x, "{lang} {state:?} {general}: {:?}", used.size());
            }
        }
        let i18n = I18n::new("en");
        let press = |d: &mut State, result: Result<(), String>| {
            let before = d.clone();
            for y in (0..body.y as usize).step_by(10) {
                let mut result = Some(result.clone());
                click(&ctx, area.min + egui::vec2(body.x / 2.0, y as f32), |ui| drop(ui.allocate_ui(body, |ui| page_with(ui, logo, d, (false, false), &i18n, || result.take().unwrap()))));
                if *d != before {
                    break;
                }
            }
        };
        let mut d = State::Ask;
        press(&mut d, Err("no Settings here".into()));
        assert_eq!(d, State::Failed("no Settings here".into()));
        press(&mut d, Ok(()));
        assert_eq!(d, State::Opened);
    }
}
