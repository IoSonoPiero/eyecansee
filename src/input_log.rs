//! What the program receives from the keyboard and the mouse, in the diagnostic log: keys
//! with their modifiers and physical key, buttons with where, the wheel, copy, cut and paste, the
//! window's focus. A shortcut that "does nothing" then shows whether its keys arrived at all
//! (29/11/2026: Ctrl+Shift+I had been pressed, not Ctrl+Alt+I). Never what is typed, in a field or to
//! find a name in the grid: a key that writes a character is named only as a shortcut with Ctrl, Alt
//! or Cmd outside the fields, and text only counts.

use eframe::egui::{self, Event, Key, Modifiers, PointerButton};

/// The lines of the log for `events`. `typing`: a text field has the keyboard (a name, a path, a
/// password), so keys that write a character are not named, not even with Ctrl or Alt.
pub(crate) fn lines(events: &[Event], typing: bool) -> Vec<String> {
    let text = events.iter().any(|e| matches!(e, Event::Text(_)));
    events.iter().filter_map(|e| line(e, typing, text)).collect()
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

/// `text`: these events write some text.
fn line(e: &Event, typing: bool, text: bool) -> Option<String> {
    Some(match e {
        Event::Key { key, physical_key, pressed, repeat, modifiers } => {
            // Without Ctrl or Alt it may be text also outside a field: the grid finds a name by its
            // letters, and a field has the keyboard only from the frame after. Its release never:
            // it comes when the field may have closed (Enter), or with a Ctrl pressed since. With
            // Alt, alone or with Ctrl (AltGr on Windows), a key can still be text, which then comes with it.
            let shortcut = *pressed && !typing && !(modifiers.alt && text) && (modifiers.ctrl || modifiers.command || modifiers.mac_cmd || modifiers.alt);
            let hidden = writes(*key) && !shortcut;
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
            Space | Colon | Comma | Minus | Period | Plus | Equals | Semicolon | Backslash | Slash | Pipe | Questionmark | Exclamationmark | OpenBracket | CloseBracket | OpenCurlyBracket | CloseCurlyBracket | Backtick | Quote | IntlBackslash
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
        let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
        assert_eq!(lines(&[key(Key::Z, Key::Y, ctrl), key(Key::C, Key::C, ctrl)], false), ["KEY Z (Y) down, ctrl", "KEY C down, ctrl"]);
        // Keys that write nothing keep their names, their release too.
        let f1 = |pressed| Event::Key { key: Key::F1, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        assert_eq!(lines(&[f1(true), f1(false)], false), ["KEY F1 down", "KEY F1 up"]);
    }

    /// Text is typed outside the fields too (a name found in the grid by its letters), and around
    /// them: the first letter before the field has the keyboard, the release of the last one after
    /// Enter closed it, also with a Ctrl pressed meanwhile.
    #[test]
    fn a_letter_typed_is_never_named() {
        let up = |k: Key, modifiers| Event::Key { key: k, physical_key: Some(k), pressed: false, repeat: false, modifiers };
        let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
        let events = [key(Key::Q, Key::W, Modifiers::NONE), key(Key::Q, Key::Q, Modifiers::SHIFT), up(Key::Q, Modifiers::NONE), up(Key::Q, ctrl)];
        assert_eq!(
            lines(&events, false),
            ["KEY a character key (a character key) down", "KEY a character key down, shift", "KEY a character key up", "KEY a character key up, ctrl"]
        );
        // The key of "<" and ">" beside the left Shift of a European keyboard.
        assert_eq!(lines(&[key(Key::IntlBackslash, Key::IntlBackslash, Modifiers::NONE)], false), ["KEY a character key down"]);
    }

    /// Alt with a letter finds a name in the grid too, when it writes the letter; a shortcut that
    /// writes nothing keeps its name.
    #[test]
    fn a_letter_with_alt_that_writes_is_not_named() {
        let alt = key(Key::A, Key::A, Modifiers::ALT);
        assert_eq!(lines(&[alt.clone(), Event::Text("a".into())], false), ["KEY a character key down, alt", "TEXT 1 characters"]);
        assert_eq!(lines(&[alt], false), ["KEY A down, alt"]);
    }

    /// Audit 30/12 S30.2: AltGr, which is Ctrl+Alt on Windows, writes a character outside a field too (a name
    /// looked for in the grid); a shortcut with Ctrl+Alt writes nothing, and keeps its name.
    #[test]
    fn a_character_of_alt_gr_is_not_named() {
        let q = key(Key::Q, Key::Q, Modifiers { ctrl: true, alt: true, command: true, ..Default::default() });
        assert_eq!(lines(&[q.clone(), Event::Text("@".into())], false), ["KEY a character key down, ctrl+alt", "TEXT 1 characters"]);
        assert_eq!(lines(&[q], false), ["KEY Q down, ctrl+alt"]);
    }

    /// In a field Alt with a number, and AltGr (Ctrl+Alt), write characters.
    #[test]
    fn nor_with_alt_in_a_field() {
        let alt_gr = Modifiers { ctrl: true, alt: true, command: true, ..Default::default() };
        let l = lines(&[key(Key::Num6, Key::Num6, Modifiers::ALT), key(Key::Q, Key::Q, Modifiers::ALT), key(Key::Q, Key::Q, alt_gr)], true);
        assert_eq!(l, ["KEY a character key down, alt", "KEY a character key down, alt", "KEY a character key down, ctrl+alt"]);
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
        // Keys that write nothing keep their names in a field too; of a shortcut only what is held.
        let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
        let l = lines(&[key(Key::A, Key::A, ctrl), key(Key::Enter, Key::Enter, Modifiers::NONE), key(Key::ArrowLeft, Key::ArrowLeft, Modifiers::NONE)], true);
        assert_eq!(l, ["KEY a character key down, ctrl", "KEY Enter down", "KEY Left down"]);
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
