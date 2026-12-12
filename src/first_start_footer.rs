//! The band at the bottom of the first-start window (`first_start_ui.rs`): the pages' dots and
//! their count, the buttons of each page, and the question on closing with ticked cards not
//! downloaded.

use eframe::egui;

use crate::first_start::{Answer, Page};
use crate::first_start_ui::{Open, SIDE, title};

/// Least size of the buttons at the bottom.
const BUTTON: egui::Vec2 = egui::vec2(88.0, 30.0);
/// Width of the question on closing; wider when its buttons need it.
const ASK: f32 = 460.0;

/// What a button at the bottom does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Press {
    Back,
    Next,
    Download,
    Close,
}

/// A button at the bottom: its text, what it does, whether it can be pressed and whether it is
/// the one to press now (drawn solid).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Button {
    pub(crate) text: &'static str,
    pub(crate) press: Press,
    pub(crate) enabled: bool,
    pub(crate) main: bool,
}

/// The buttons of page `n` of `of`, from the left: Skip (not on the last page), Back (not on the
/// first), Download on the add-ons page (`addons`), then Next, or on the last page `close`: Skip,
/// or Done once Download has been pressed (`Open::close_text`, Piero 6/12, after Piero, 21/11, had
/// one button there, Done).
/// The main one is the last; with an add-on ticked it is Download (`ticked`), and Skip then asks
/// before leaving the ticks behind (`Open::leave`). Next stays on also on a page that waits for an answer: there it says
/// to give one (`App::first_start_next`).
pub(crate) fn buttons((n, of): (usize, usize), addons: bool, ticked: bool, close: &'static str) -> Vec<Button> {
    let button = |text, press, enabled, main| Button { text, press, enabled, main };
    let mut all = Vec::new();
    if n < of {
        all.push(button("first-start-skip", Press::Close, true, false));
    }
    if n > 1 {
        all.push(button("first-start-back", Press::Back, true, false));
    }
    let download = addons && ticked;
    if addons {
        all.push(button("first-start-download", Press::Download, download, download));
    }
    let (text, press) = if n < of { ("first-start-next", Press::Next) } else { (close, Press::Close) };
    all.push(button(text, press, true, !download));
    all
}

/// The band at the bottom of a window of this family, for its buttons: the panels' colour to the
/// window's edges, a line above it; what `row` draws, on one row.
fn band(ui: &mut egui::Ui, row: impl FnOnce(&mut egui::Ui)) {
    let v = ui.visuals().clone();
    let round = v.window_corner_radius;
    let frame = egui::Frame::new().fill(v.panel_fill).corner_radius(egui::CornerRadius { nw: 0, ne: 0, ..round }).inner_margin(egui::Margin::symmetric(SIDE, 12));
    let rect = frame.show(ui, |ui| ui.horizontal(row)).response.rect;
    ui.painter().hline(rect.x_range(), rect.top(), v.widgets.noninteractive.bg_stroke);
}

/// The band at the bottom, on one of the `pages` shown now: their dots and "1 of 2" on the left, the buttons on the right.
/// Each page opens with its main button highlighted (#311): Enter and Space press the one
/// highlighted, Tab and the arrows move as egui moves them, in the order they are drawn: the
/// buttons from the left, as on screen, also to the choices of the page.
pub(crate) fn footer(ui: &mut egui::Ui, open: &mut Open, (pages, ready): (&[Page], bool), i18n: &crate::i18n::I18n) -> Option<Press> {
    let (n, of) = (open.page + 1, pages.len());
    let addons = pages[open.page] == Page::Addons;
    let mut press = None;
    band(ui, |ui| {
        if of > 1 {
            dots(ui, n, of);
            ui.weak(i18n.t_args("first-start-count", &[("n", &n.to_string()), ("of", &of.to_string())]));
        }
        let drawn = buttons((n, of), addons, ready, if addons { open.close_text() } else { "first-start-done" });
        // Update in place of Download when the page offers only updates (CU1).
        let download = crate::first_start::download_text(&open.plan);
        let make = |ui: &egui::Ui, b: &Button| {
            let text = i18n.t(if b.press == Press::Download { download } else { b.text });
            let button = if b.main { crate::theme::main_button(ui, text) } else { egui::Button::new(text) };
            button.min_size(BUTTON)
        };
        // Drawn from the left, at the right edge: first measured unseen (greyed, so they take no
        // keyboard and no pointer), then the room they leave before them.
        let mut probe = ui.new_child(egui::UiBuilder::new().layout(egui::Layout::left_to_right(egui::Align::Center)).invisible());
        let seen: Vec<egui::Rect> = drawn.iter().map(|b| probe.add(make(&probe, b)).rect).collect();
        let width = seen.last().zip(seen.first()).map_or(0.0, |(last, first)| last.right() - first.left());
        ui.add_space((ui.available_width() - width).max(0.0));
        let rows: Vec<egui::Response> = drawn.iter().map(|b| ui.push_id(b.text, |ui| ui.add_enabled(b.enabled, make(ui, b))).inner).collect();
        let main = drawn.iter().position(|b| b.main).unwrap_or(0);
        // A page shown anew: the button of the page before had the keyboard, its main one takes
        // it; so does a main button that changed (a card ticked), but not from the card itself.
        let now = (open.page, drawn[main].press);
        if open.shown != Some(now) {
            let anew = open.shown.is_none_or(|(page, _)| page != open.page);
            open.shown = Some(now);
            if let Some(focused) = ui.memory(egui::Memory::focused).filter(|f| anew || rows.iter().any(|r| r.id == *f)) {
                ui.memory_mut(|m| m.surrender_focus(focused));
            }
        }
        press = crate::confirm::keys(ui, PAGES_ID, &rows, main).map(|i| drawn[i].press);
    });
    press
}

/// The modal of the question on closing: Enter and Esc reach it by this name (`confirm::answer`).
pub(crate) const ASK_ID: &str = "first-start-leave";
/// The modal of the pages.
pub(crate) const PAGES_ID: &str = "first-start";

/// What the question on closing shows: the icons of the add-ons chosen and not downloaded, its
/// title and sentence, and its buttons from the left, the last one the main one.
pub(crate) struct Question {
    pub(crate) icons: Vec<crate::icons::Icon>,
    pub(crate) title: String,
    pub(crate) text: String,
    pub(crate) buttons: [(String, Answer); 3],
}

/// The question on closing, over the window and of its family: the icons of the add-ons chosen,
/// the title and the sentence in the middle, and the band of the buttons, Back at its left, the
/// two that close at its right. As wide as its buttons need in any language: no text is cut.
/// The button pressed, by the mouse or the keys (`confirm::keys`: the main one highlighted).
pub(crate) fn ask(ctx: &egui::Context, q: &Question) -> Option<Answer> {
    let mut answer = None;
    let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(0);
    egui::Modal::new(egui::Id::unique(ASK_ID)).frame(frame).show(ctx, |ui| {
        // Air at the sides of the long texts of its buttons, and at least some between Back and
        // the other two.
        ui.spacing_mut().button_padding.x = 12.0;
        let buttons: f32 = q.buttons.iter().map(|b| crate::theme::hint_width(ui, &b.0).max(BUTTON.x)).sum();
        ui.set_width(ASK.max(buttons + 2.0 * ui.spacing().item_spacing.x + 24.0 + 2.0 * f32::from(SIDE)));
        ui.spacing_mut().item_spacing.y = 0.0;
        egui::Frame::new().inner_margin(egui::Margin::symmetric(SIDE, 0)).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(26.0);
                let (side, gap) = (40.0, 10.0);
                let (row, _) = ui.allocate_exact_size(egui::vec2(q.icons.len() as f32 * (side + gap) - gap, side), egui::Sense::hover());
                for (i, icon) in q.icons.iter().enumerate() {
                    let at = row.min + egui::vec2(i as f32 * (side + gap), 0.0);
                    crate::icons::paint(ui.painter(), *icon, egui::Rect::from_min_size(at, egui::Vec2::splat(side)));
                }
                ui.add_space(16.0);
                ui.label(title(q.title.clone()).size(18.0));
                ui.add_space(8.0);
                crate::balanced::label(ui, q.text.as_str());
                ui.add_space(26.0);
            });
        });
        let [back, close, main] = &q.buttons;
        let mut rows = Vec::new();
        band(ui, |ui| {
            rows.push(ui.add(egui::Button::new(&back.0).min_size(BUTTON)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                rows.push(ui.add(crate::theme::main_button(ui, main.0.clone()).min_size(BUTTON)));
                rows.push(ui.add(egui::Button::new(&close.0).min_size(BUTTON)));
            });
        });
        answer = crate::confirm::keys(ui, ASK_ID, &rows, 1).map(|i| [back.1, main.1, close.1][i]);
    });
    answer
}

/// One dot a page, the one shown in the accent.
fn dots(ui: &mut egui::Ui, n: usize, of: usize) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(of as f32 * 13.0 - 6.0, BUTTON.y), egui::Sense::hover());
    let v = ui.visuals();
    for i in 0..of {
        let colour = if i + 1 == n { crate::theme::accent(v) } else { crate::theme::tile(v).1.gamma_multiply(0.5) };
        ui.painter().circle_filled(egui::pos2(rect.left() + 3.5 + i as f32 * 13.0, rect.center().y), 3.5, colour);
    }
}
