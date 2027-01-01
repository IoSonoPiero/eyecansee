//! The time of a double click (Options > General, #464): from 0.2 to 0.6 seconds, 0.3 at first as
//! egui's own. egui is told here alone, at every frame, so the grid, the list, the viewer, the
//! editor and the windows all follow it, at once; so does the click on a video that waits for a
//! possible double click (`video_click`). The distance of a click (`max_click_dist`) is not
//! touched: every drag starts from it.

use std::ops::RangeInclusive;

use eframe::egui;

use crate::i18n::I18n;
use crate::input_hook::{finger_press, pressed_by_finger};

/// The limits and the value at first, in milliseconds: whole numbers in settings.json.
pub(crate) const LIMITS: RangeInclusive<u32> = 200..=600;
pub(crate) const AT_FIRST: u32 = 300;
/// The step of the slider, in seconds.
const STEP: f64 = 0.1;

/// `ms` inside the limits (settings.json is edited by hand too).
pub(crate) fn within(ms: u32) -> u32 {
    ms.clamp(*LIMITS.start(), *LIMITS.end())
}

fn seconds(ms: u32) -> f64 {
    f64::from(ms) / 1000.0
}

/// The last click egui counted: when, where, whether it ended a double click (or a triple one), and
/// whether it was a finger's.
#[derive(Clone, Copy)]
struct Last {
    time: f64,
    pos: egui::Pos2,
    double: bool,
    finger: bool,
}

/// Before each frame reads its clicks: egui counts the double clicks with `ms`.
///
/// It counts a click as the third when those before it are each within that time, and a third
/// click opens nothing: with a time longer than at first, two double clicks in a row on "..", or a
/// click on a photo and then a double click on another, lost the last one. So a press that starts
/// anew, later than the time at first after the click before it, finds no click before it. Sooner,
/// all is egui's own: a triple click still selects a line; and with 0.3 seconds or less this never
/// does anything. The time given to egui is always the one chosen.
///
/// The mouse pressed elsewhere after a tap starts anew at once, whatever the time: a double click
/// just after the finger was a third click too, and opened nothing.
pub(crate) fn before_frame(ctx: &egui::Context, raw: &egui::RawInput, ms: u32) {
    ctx.options_mut(|o| o.input_options.max_double_click_delay = seconds(ms));
    let id = egui::Id::unique("double-click-last");
    // The input is still that of the frame before, and so is the last press (`note_press` comes after).
    let finger = pressed_by_finger(ctx);
    let clicked = ctx.input(|i| {
        let p = &i.pointer;
        let left = egui::PointerButton::Primary;
        let double = p.button_double_clicked(left) || p.button_triple_clicked(left);
        p.any_click().then(|| p.interact_pos()).flatten().map(|pos| Last { time: i.time, pos, double, finger })
    });
    if let Some(last) = clicked {
        ctx.data_mut(|d| d.insert_temp(id, last));
    }
    let press = raw.events.iter().find_map(|e| if let egui::Event::PointerButton { pos, pressed: true, .. } = e { Some(*pos) } else { None });
    let (Some(at), Some(last)) = (press, ctx.data(|d| d.get_temp::<Last>(id))) else { return };
    let since = raw.time.unwrap_or_else(|| ctx.input(|i| i.time)) - last.time;
    let far = last.pos.distance(at) >= ctx.options(|o| o.input_options.max_click_dist);
    let anew = since >= seconds(AT_FIRST) && (last.double || far);
    let after_a_tap = last.finger && far && finger_press(&raw.events) == Some(false);
    if since < seconds(ms) && (anew || after_a_tap) && !ctx.input(|i| i.pointer.any_down()) {
        ctx.input_mut(|i| i.pointer = egui::PointerState::default());
    }
}

/// The slider, with its name before it and its seconds after it.
pub(crate) fn row(ui: &mut egui::Ui, ms: &mut u32, i18n: &I18n) {
    let hint = i18n.t("opt-double-time-hint");
    let (shown, typed) = (i18n.t("decimal-separator"), i18n.t("decimal-separator"));
    let range = seconds(*LIMITS.start())..=seconds(*LIMITS.end());
    let marks = crate::ticked::Marks::new(&range, Some(STEP));
    let mut secs = seconds(*ms);
    ui.horizontal(|ui| {
        let label = ui.label(i18n.t("opt-double-time")).on_hover_text(&hint);
        // Moved only by the user: by default egui rounds the value to a step each time it is drawn.
        let slider = egui::Slider::new(&mut secs, range)
            .clamping(egui::SliderClamping::Edits)
            .update_while_editing(false)
            .suffix(crate::human::suffix(i18n, "unit-seconds"))
            .custom_formatter(move |v, _| ((v * 1000.0).round() / 1000.0).to_string().replace('.', &shown))
            .custom_parser(move |s| crate::human::parse_decimal(s, &typed).filter(|v| v.is_finite()));
        if crate::ticked::add(ui, slider, &marks).labelled_by(label.id).on_hover_text(&hint).changed() {
            *ms = within((secs * 1000.0).round() as u32);
        }
    });
}

#[cfg(test)]
#[path = "double_click_tests.rs"]
mod tests;
