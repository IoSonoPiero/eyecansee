//! What the program receives from the keyboard and the mouse, in the diagnostic log: keys
//! with their modifiers and physical key, buttons with where, the wheel, copy, cut and paste, the
//! window's focus. A shortcut that "does nothing" then shows whether its keys arrived at all
//! (29/11/2026: Ctrl+Shift+I had been pressed, not Ctrl+Alt+I). Never what is typed: while a text
//! field has the keyboard, keys that make a character are not named, and text only counts.

use eframe::egui::{self, Event, Key, Modifiers, PointerButton};

/// The lines of the log for `events`. `typing`: a text field has the keyboard (a name, a path, a
/// password), so keys that write a character are not named.
pub(crate) fn lines(events: &[Event], typing: bool) -> Vec<String> {
    events.iter().filter_map(|e| line(e, typing)).collect()
}

/// Writes the lines of this frame's input, when the log is on.
pub(crate) fn write(ctx: &egui::Context, raw: &egui::RawInput) {
    if !crate::logging::log_enabled() || raw.events.is_empty() {
        return;
    }
    for l in lines(&raw.events, ctx.text_edit_focused()) {
        crate::logging::log_line(&l);
    }
}

fn line(e: &Event, typing: bool) -> Option<String> {
    Some(match e {
        Event::Key { key, physical_key, pressed, repeat, modifiers } => {
            let hidden = typing && writes(*key) && !modifiers.ctrl && !modifiers.alt && !modifiers.command;
            let name = |k: Key| if hidden { "a character key".to_string() } else { k.name().to_string() };
            let physical = physical_key.filter(|p| p != key).map(|p| format!(" ({})", name(p))).unwrap_or_default();
            format!("KEY {}{physical} {}{}{}", name(*key), if *pressed { "down" } else { "up" }, if *repeat { " repeat" } else { "" }, held(modifiers))
        }
        Event::PointerButton { pos, button, pressed, modifiers } => {
            format!("CLICK {} {} at {:.0},{:.0}{}", button_name(*button), if *pressed { "down" } else { "up" }, pos.x, pos.y, held(modifiers))
        }
        Event::MouseWheel { unit, delta, modifiers, .. } => format!("WHEEL {:.1},{:.1} {unit:?}{}", delta.x, delta.y, held(modifiers)),
        Event::Zoom(z) => format!("ZOOM {z:.3}"),
        Event::Text(t) => format!("TEXT {} characters", t.chars().count()),
        Event::Paste(t) => format!("PASTE {} characters", t.chars().count()),
        Event::PasteImage(img) => format!("PASTE an image {}×{}", img.resolution()[0], img.resolution()[1]),
        Event::MiddleClickPaste { text, .. } => format!("PASTE (middle button) {} characters", text.chars().count()),
        Event::Copy => "COPY".to_string(),
        Event::Cut => "CUT".to_string(),
        Event::WindowFocused(f) => format!("WINDOW {}", if *f { "focused" } else { "not focused" }),
        Event::PointerGone => "POINTER left the window".to_string(),
        // Moves are too many to write; the rest says nothing about a shortcut or a click.
        _ => return None,
    })
}

/// Keys that write a character into a text field: letters, digits, signs, Space.
fn writes(key: Key) -> bool {
    use Key::*;
    key.name().chars().count() == 1
        || matches!(
            key,
            Space | Colon | Comma | Minus | Period | Plus | Equals | Semicolon | Backslash | Slash | Pipe | Questionmark | Exclamationmark | OpenBracket | CloseBracket | OpenCurlyBracket | CloseCurlyBracket | Backtick | Quote
        )
}

/// ", ctrl+alt" for the keys held, nothing when none.
fn held(m: &Modifiers) -> String {
    let names: Vec<&str> = [(m.ctrl, "ctrl"), (m.alt, "alt"), (m.shift, "shift"), (m.mac_cmd, "cmd")].into_iter().filter(|(on, _)| *on).map(|(_, n)| n).collect();
    if names.is_empty() { String::new() } else { format!(", {}", names.join("+")) }
}

fn button_name(b: PointerButton) -> &'static str {
    match b {
        PointerButton::Primary => "primary",
        PointerButton::Secondary => "secondary",
        PointerButton::Middle => "middle",
        PointerButton::Extra1 => "back",
        PointerButton::Extra2 => "forward",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Modifiers, pos2, vec2};

    fn key(key: Key, physical: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: Some(physical), pressed: true, repeat: false, modifiers }
    }

    #[test]
    fn a_shortcut_with_its_keys() {
        let ctrl_alt = Modifiers { ctrl: true, alt: true, command: true, ..Default::default() };
        let ctrl_shift = Modifiers { ctrl: true, shift: true, command: true, ..Default::default() };
        let l = lines(&[key(Key::I, Key::I, ctrl_alt), key(Key::I, Key::I, ctrl_shift)], false);
        assert_eq!(l, ["KEY I down, ctrl+alt", "KEY I down, ctrl+shift"]);
        // The key the layout gives, and the physical one when it differs.
        assert_eq!(lines(&[key(Key::Z, Key::Y, Modifiers::NONE)], false), ["KEY Z (Y) down"]);
    }

    #[test]
    fn nothing_typed_in_a_field_is_written() {
        let events = [
            key(Key::P, Key::P, Modifiers::NONE),
            key(Key::Num4, Key::Num4, Modifiers::SHIFT),
            key(Key::Space, Key::Space, Modifiers::NONE),
            Event::Text("p4ss word".into()),
            Event::Paste("secret".into()),
        ];
        let l = lines(&events, true).join("\n");
        for word in ["P", "4", "p4ss", "secret", "Space"] {
            assert!(!l.split(|c: char| !c.is_alphanumeric()).any(|w| w == word), "{word:?} in the log:\n{l}");
        }
        assert!(l.contains("TEXT 9 characters") && l.contains("PASTE 6 characters"), "{l}");
        // A shortcut, and keys that write nothing, keep their names in a field too.
        let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
        let l = lines(&[key(Key::A, Key::A, ctrl), key(Key::Enter, Key::Enter, Modifiers::NONE), key(Key::ArrowLeft, Key::ArrowLeft, Modifiers::NONE)], true);
        assert_eq!(l, ["KEY A down, ctrl", "KEY Enter down", "KEY Left down"]);
    }

    #[test]
    fn clicks_wheel_and_focus() {
        let events = [
            Event::PointerButton { pos: pos2(535.4, 373.0), button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
            Event::PointerButton { pos: pos2(10.0, 20.0), button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::SHIFT },
            Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, -3.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE },
            Event::PointerMoved(pos2(1.0, 1.0)),
            Event::Copy,
            Event::WindowFocused(false),
        ];
        assert_eq!(
            lines(&events, false),
            ["CLICK primary down at 535,373", "CLICK secondary up at 10,20, shift", "WHEEL 0.0,-3.0 Line", "COPY", "WINDOW not focused"]
        );
    }
}
