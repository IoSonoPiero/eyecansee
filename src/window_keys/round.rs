//! Shift+Tab goes back through the controls Tab goes through, one by one, and Tab ahead stays as
//! it is: in the viewer, the grid, the editor, the pages and the windows (Piero, 25/12). The keys
//! come as the window gives them: Shift is a key of its own, held or let go between two presses.

use super::*;

/// Where the keys are: the control that has the keyboard, and the place in the grid (its item) or
/// in the panels.
type At = (Option<egui::Id>, String);

fn at(h: &Harness) -> At {
    let a = &h.app;
    let item = if a.focus == crate::Focus::Grid { format!(" {:?}", a.cursor.then_some(a.selected)) } else { String::new() };
    (h.ctx.memory(|m| m.focused()), format!("{:?}{item}", a.focus))
}

/// In the viewer a button reached with Tab keeps the keyboard when Shift, Ctrl, Alt or the Windows
/// key goes down alone: they come as keys of their own, and Shift+Tab started again from the last
/// control at every press. Any other key still lets it go (`App::viewer_bar_keys`).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_modifier_alone_leaves_the_button_its_keyboard() {
    if own_folder("window_keys::round::a_modifier_alone_leaves_the_button_its_keyboard") {
        return;
    }
    let mut h = on_grid("round-modifiers");
    h.app.activate(1);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    h.tab(false);
    let button = at(&h).0.expect("Tab gave the keyboard to nothing");
    let pressed = |key| egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: Modifiers::NONE };
    for key in [Key::ShiftLeft, Key::ShiftRight, Key::ControlLeft, Key::ControlRight, Key::AltLeft, Key::AltRight, Key::SuperLeft, Key::SuperRight] {
        h.frame(vec![pressed(key)]);
        assert_eq!(at(&h).0, Some(button), "{key:?} alone took the keyboard from the button");
    }
    h.frame(vec![pressed(Key::Plus)]);
    assert_eq!(at(&h).0, None, "+ left the keyboard to the button");
}

/// Ctrl + C and Ctrl + X in the viewer with a button of the bars reached with Tab, as the window
/// gives them (Ctrl as a key, then the copy or the cut, no key of its own): the image copied, the
/// file marked for a move, as with nothing focused.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn copy_and_cut_with_a_button_focused() {
    if own_folder("window_keys::round::copy_and_cut_with_a_button_focused") {
        return;
    }
    let ctrl = |pressed| {
        let (before, after) = if pressed { (Modifiers::NONE, Modifiers::COMMAND) } else { (Modifiers::COMMAND, Modifiers::NONE) };
        vec![egui::Event::Key { key: Key::ControlLeft, physical_key: Some(Key::ControlLeft), pressed, repeat: false, modifiers: before }, egui::Event::ModifiersChanged(after)]
    };
    for (event, cut) in [(egui::Event::Copy, false), (egui::Event::Cut, true)] {
        let mut h = on_grid(if cut { "round-cut" } else { "round-copy" });
        h.app.activate(1);
        h.until(|a| a.zoom_of == Some(1), "b.png shown");
        h.tab(false);
        assert!(at(&h).0.is_some(), "Tab gave the keyboard to nothing");
        h.frame(ctrl(true));
        h.frame(vec![event]);
        h.frame(ctrl(false));
        if cut {
            h.until(|a| a.clip.is_some(), "Ctrl + X marked the file");
        } else {
            h.until(|a| a.copy_image.own.is_some(), "Ctrl + C copied the image");
        }
    }
}
