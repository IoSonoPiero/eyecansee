//! The keys and the wheel of the viewer, from the events of a pass.

use eframe::egui::{self, Key};

use crate::actions::Act;

/// The wheel and the pinch over the viewer: notches that zoom (up positive), notches that change
/// image (with `wheel_zoom` off and without Ctrl; forward positive), and the pinch's factor.
pub(crate) fn wheel_input(ui: &egui::Ui, response: &egui::Response, wheel_zoom: bool) -> (f32, f32, f32) {
    if !response.hovered() {
        return (0.0, 0.0, 1.0);
    }
    ui.input(|i| wheel_events(&i.events, wheel_zoom))
}

/// `wheel_input` over the viewer, from this pass's events.
pub(crate) fn wheel_events(events: &[egui::Event], wheel_zoom: bool) -> (f32, f32, f32) {
    let (mut wheel, mut next, mut pinch) = (0.0, 0.0, 1.0);
    for e in events {
        match e {
            egui::Event::MouseWheel { unit, delta, modifiers, .. } => {
                let notches = notches(*unit, *delta);
                if wheel_zoom || modifiers.command {
                    wheel += notches;
                } else {
                    next -= notches;
                }
            }
            egui::Event::Zoom(f) => pinch *= f,
            _ => {}
        }
    }
    (wheel, next, pinch)
}

/// The presses of `key` in this pass, each with Ctrl, Shift and Alt as they were at the press: at
/// the end of a slow frame (`InputState::modifiers`) they may be up already, or down for the next key.
pub(crate) fn presses(i: &egui::InputState, key: Key) -> impl Iterator<Item = egui::Modifiers> {
    i.events.iter().filter_map(move |e| match e {
        egui::Event::Key { key: k, pressed: true, modifiers, .. } if *k == key => Some(*modifiers),
        _ => None,
    })
}

/// `key` of the zoom (+, −, 0) pressed in this pass: with Ctrl, when the file takes it
/// (`App::ctrl_plus_of`); without, when no control has the keyboard. Not inside `ctx.input`.
pub(crate) fn zoom_press(ctx: &egui::Context, key: Key) -> bool {
    let (file, typing) = (!ctx.options(|o| o.zoom_with_keyboard), ctx.egui_wants_keyboard_input());
    ctx.input(|i| presses(i, key).any(|m| if m.command { file } else { !typing }))
}

/// `key` pressed in this pass without Ctrl, which with +, − and 0 may be the size of the interface.
pub(crate) fn plain_press(i: &egui::InputState, key: Key) -> bool {
    presses(i, key).any(|m| !m.command)
}

/// Notches of a wheel event, up positive: a mouse gives lines, a touchpad points. Fifty at most, and
/// none of what is no number: `wheel_go` counts them down one by one (audit V30b.d8).
pub(crate) fn notches(unit: egui::MouseWheelUnit, delta: egui::Vec2) -> f32 {
    let n = match unit {
        egui::MouseWheelUnit::Line => delta.y,
        egui::MouseWheelUnit::Point => delta.y / 50.0,
        egui::MouseWheelUnit::Page => delta.y * 3.0,
    };
    if n.is_nan() { 0.0 } else { n.clamp(-50.0, 50.0) }
}

/// Ctrl+S (Save) or Ctrl+Shift+S (Save copy) pressed this pass, taken from the input: the same
/// acts as the toolbar's buttons, for an image and for a video.
pub(crate) fn take_save(i: &mut egui::InputState) -> Option<Act> {
    // With Shift first: Ctrl+S would match Ctrl+Shift+S too.
    let save_copy = i.consume_key(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, Key::S);
    let save = i.consume_key(egui::Modifiers::COMMAND, Key::S);
    match (save, save_copy) {
        (true, _) => Some(Act::Save),
        (false, true) => Some(Act::Convert(None)),
        _ => None,
    }
}

/// Ctrl+arrows pressed this pass, taken from the input: right forward, left back. Each press by
/// its own modifiers, not by those at the end of the pass: Ctrl let go in the same pass as the
/// arrow made Ctrl+right a move to the next file (seen with keys in quick succession, 2026-11-13).
pub(crate) fn take_jumps(i: &mut egui::InputState) -> i32 {
    let on = i.count_and_consume_key(egui::Modifiers::COMMAND, Key::ArrowRight);
    let back = i.count_and_consume_key(egui::Modifiers::COMMAND, Key::ArrowLeft);
    on as i32 - back as i32
}

/// Shift + . and Shift + , (#374), whatever character the keyboard gives with them: steps faster
/// (more than 0) and slower. Where egui has no key for that character (> and < of the US keyboard)
/// it says Period and Comma with Shift; where it is : and ; (Italian, German keyboards) Colon and
/// Semicolon, from the keys of . and , (`physical_key`: Shift + ; of the US keyboard, also Colon,
/// is not one of them).
pub(crate) fn take_speed_keys(i: &mut egui::InputState) -> i32 {
    let mut steps = 0;
    i.events.retain(|e| {
        let step = match e {
            egui::Event::Key { key, physical_key, pressed: true, modifiers, .. } if modifiers.shift && !modifiers.command && !modifiers.alt => speed_key(*key, *physical_key),
            _ => 0,
        };
        steps += step;
        step == 0
    });
    steps
}

/// One step faster (1), slower (-1), or not a key of the speed (0): see `take_speed_keys`.
pub(crate) fn speed_key(key: Key, physical: Option<Key>) -> i32 {
    match (key, physical) {
        (Key::Period, _) | (Key::Colon, Some(Key::Period) | None) => 1,
        (Key::Comma, _) | (Key::Semicolon, Some(Key::Comma) | None) => -1,
        _ => 0,
    }
}
