//! #311: every window, page and question of EyeCanSee goes through with the keys (Piero, 24/11:
//! "Assicurati che TUTTE le finestre mi facciano navigare con i tasti"). Tests only: with nothing
//! focused Tab and Shift+Tab reach the window's controls and go on through them, the arrows move
//! between them, and none of these keys, nor a copy, reaches the grid or the viewer under it.

use eframe::egui::{self, Key, Modifiers};

use crate::App;
use crate::audit_family_1::{Harness, folder, own_folder};

mod dialogs;
mod guide;
mod jobs;
mod pages;
mod round;

pub(crate) use round::{both_ways, controls_named, file_named};

/// Where the keyboard is: the widget and its layer.
fn focused(h: &Harness) -> Option<(egui::Id, egui::LayerId)> {
    let id = h.ctx.memory(|m| m.focused())?;
    Some((id, h.ctx.read_response(id).map(|r| r.layer_id)?))
}

/// For a failure where `focused` is `None`: whether nothing has the keyboard, or a widget that
/// was not drawn in the last pass (R15, fallen twice in the CI and never seen here).
fn focus_said(h: &Harness) -> String {
    match h.ctx.memory(|m| m.focused()) {
        None => "nothing focused".into(),
        Some(id) => format!("focused {id:?}, drawn in the last pass: {}", h.ctx.read_response(id).is_some()),
    }
}

/// The layer of the modal window `id` (`egui::Modal::new(egui::Id::unique(id))`).
pub(crate) fn modal(id: &str) -> impl Fn(egui::LayerId) -> bool {
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(id));
    move |l| l == layer
}

/// What would move under a window: the grid, the folder, the viewer, what is copied.
fn under(a: &App) -> String {
    format!("{:?}", (a.cursor, a.selected, a.focus, a.viewing, &a.dir, a.clip.is_some()))
}

/// #311: the window `open` (its controls on a layer `on` accepts), with nothing focused (as it
/// opens, or after a click on its body): Tab gives the keyboard to one of its controls and goes on
/// through `least` of them at least, Shift+Tab the same the other way; then, from a control that
/// is not a text field, the arrows move the keyboard (`arrows`: the window has two such controls
/// or more), and Shift+Tab goes back through the round of Tab (`both_ways`). A copy (Ctrl+C) with
/// nothing focused copies nothing of the grid under it. The window stays open and nothing under
/// it moves.
#[track_caller]
pub(crate) fn tab_goes_through(h: &mut Harness, on: impl Fn(egui::LayerId) -> bool, open: impl Fn(&App) -> bool, least: usize, arrows: bool) {
    let before = under(&h.app);
    tab_and_arrows(h, on, &open, least, arrows);
    both_ways(h, &std::panic::Location::caller().to_string(), least);
    h.blur();
    h.frame(vec![egui::Event::Copy]);
    h.frame(Vec::new());
    assert!(open(&h.app), "the window closed");
    assert_eq!(under(&h.app), before, "the keys or the copy reached what is under the window");
}

/// `tab_goes_through` without the copy: for the guide, a window beside the app, where Ctrl+C
/// with nothing focused still copies the files of the grid.
#[track_caller]
fn tab_and_arrows(h: &mut Harness, on: impl Fn(egui::LayerId) -> bool, open: &impl Fn(&App) -> bool, least: usize, arrows: bool) {
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let before = under(&h.app);
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        h.blur();
        h.frame(Vec::new());
        let mut seen = std::collections::HashSet::new();
        for i in 1..=6 {
            h.key_with(Key::Tab, modifiers);
            h.frame(Vec::new());
            let now = focused(h);
            assert!(now.is_some_and(|(_, l)| on(l)), "Tab {modifiers:?} pressed {i} times with nothing focused: the keyboard is not in the window ({now:?})");
            seen.extend(now.map(|(id, _)| id));
            assert!(open(&h.app), "Tab {modifiers:?} closed the window");
        }
        assert!(seen.len() >= least, "Tab {modifiers:?} went through {} controls, not {least}", seen.len());
    }
    if arrows {
        // From a control that is not a text field: there the arrows move the cursor in the text.
        for _ in 0..10 {
            if !h.ctx.text_edit_focused() {
                break;
            }
            h.key(Key::Tab);
            h.frame(Vec::new());
        }
        assert!(!h.ctx.text_edit_focused(), "Tab reached no control that is not a text field");
        let start = focused(h);
        let mut moved = false;
        for key in [Key::ArrowDown, Key::ArrowUp, Key::ArrowRight, Key::ArrowLeft] {
            let was = focused(h);
            h.key(key);
            h.frame(Vec::new());
            let now = focused(h);
            assert!(now.is_some_and(|(_, l)| on(l)), "{key:?}: the keyboard left the window ({now:?}, {}, from {start:?}, before the key {was:?})", focus_said(h));
            moved |= now != was;
        }
        assert!(moved, "the arrows moved the keyboard nowhere");
    }
    assert!(open(&h.app), "the window closed");
    assert_eq!(under(&h.app), before, "the keys reached what is under the window");
}

/// The folder of a test, with three small pictures, the app open on it and the grid on the first.
fn on_grid(name: &str) -> Harness {
    let mut h = Harness::new(&folder(name, &["a.png", "b.png", "c.png"]));
    (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
    h
}

/// The editor open on a.png, its picture read.
fn in_editor(name: &str) -> Harness {
    let mut h = on_grid(name);
    let a = h.app.files()[0].path.clone();
    h.app.open_editor(Some(a), crate::edit_page::Tool::Select);
    h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the editor's picture read");
    h.frame(Vec::new());
    h
}
