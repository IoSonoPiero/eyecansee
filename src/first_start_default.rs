//! The default app page of the first-start window (Windows, #325): its title, why Windows lets
//! only the user choose, the logo, and a large **Make EyeCanSee the default…** that opens the
//! Windows page where the types are chosen (`default_app.rs`). Next never waits for it. Shown on
//! the first start in a copy Windows knows (`default_app::ask_at_start`), after the desktop icon.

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

/// The line under the button.
fn look(d: &State) -> Line<'_> {
    match d {
        State::Ask => Line::Weak("default-app-later"),
        State::Opened => Line::Plain("default-app-opened"),
        State::Failed(why) => Line::Failed("default-app-failed", why),
    }
}

/// The page. `logo`: the app's icon, 96 pixels.
pub(crate) fn page(ui: &mut egui::Ui, logo: egui::TextureId, d: &mut State, i18n: &I18n) {
    page_with(ui, logo, d, i18n, open_here);
}

/// What the button does here: the address of this copy's page (`default_app::here`).
fn open_here() -> Result<(), String> {
    match crate::default_app::here() {
        Some(crate::default_app::Way::Open(uri)) => crate::default_app::open(&uri),
        _ => Err(crate::fault::said("default-app-unknown-copy", "")),
    }
}

/// `page`, with what the button does given: the tests open nothing.
fn page_with(ui: &mut egui::Ui, logo: egui::TextureId, d: &mut State, i18n: &I18n, open: impl FnOnce() -> Result<(), String>) {
    ui.vertical_centered(|ui| {
        ui.add_space(24.0);
        ui.label(crate::first_start_ui::title(i18n.t("default-app-title")));
        ui.add_space(6.0);
        ui.add(egui::Label::new(i18n.t("default-app-text")).wrap());
        ui.add_space(24.0);
        ui.image((logo, egui::vec2(LOGO, LOGO)));
        ui.add_space(24.0);
    });
    let text = egui::RichText::new(i18n.t("default-app-button")).font(egui::FontId::new(16.0, egui::FontFamily::Name(crate::BOLD.into())));
    let pressed = ui.add_sized([ui.available_width(), BUTTON], egui::Button::new(text)).clicked();
    line(ui, look(d), i18n);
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
        assert_eq!(look(&State::Ask), Line::Weak("default-app-later"));
        assert_eq!(look(&State::Opened), Line::Plain("default-app-opened"));
        assert_eq!(look(&State::Failed("no".into())), Line::Failed("default-app-failed", "no"));
    }

    /// The page drawn whole, in every state and both languages, fits the body of the window: the
    /// buttons under it do not move. A click on the button opens Settings; after a failure it
    /// tries again.
    #[test]
    fn the_page_fits_and_opens() {
        let (ctx, area) = headless();
        let logo = egui::TextureId::default();
        let body = egui::vec2(512.0, crate::first_start_ui::BODY);
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            for state in [State::Ask, State::Opened, State::Failed("x".into())] {
                let mut used = egui::Rect::NOTHING;
                for _ in 0..2 {
                    crate::addons_ui::tests::frame(&ctx, Vec::new(), |ui| {
                        used = ui.allocate_ui(body, |ui| page_with(ui, logo, &mut state.clone(), &i18n, || unreachable!())).response.rect;
                    });
                }
                assert!(used.height() <= body.y && used.width() <= body.x, "{lang} {state:?}: {:?}", used.size());
            }
        }
        let i18n = I18n::new("en");
        let press = |d: &mut State, result: Result<(), String>| {
            let before = d.clone();
            for y in (0..body.y as usize).step_by(10) {
                let mut result = Some(result.clone());
                click(&ctx, area.min + egui::vec2(body.x / 2.0, y as f32), |ui| drop(ui.allocate_ui(body, |ui| page_with(ui, logo, d, &i18n, || result.take().unwrap()))));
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
