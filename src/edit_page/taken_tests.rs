//! The colours taken: how many are kept and in which order, and their list in the bar used as a
//! person does, by the names a screen reader says. Colours made up.

use eframe::egui::{Key, Pos2};

use super::names_tests::object;
use super::taken::{MOST, push};
use super::{Tool, Window};
use crate::audit_family_1::{Harness, own_folder};
use crate::edit::geom::Kind;

const NEW: [u8; 3] = [26, 43, 60];
const OLD: [u8; 3] = [200, 100, 50];

/// The last ten, the newest first, each once: one taken again goes back to the top.
#[test]
fn the_last_ten_each_once() {
    let mut list = Vec::new();
    (0..12).for_each(|g| push(&mut list, [g; 3]));
    assert_eq!(list, (2..12).rev().map(|g| [g; 3]).collect::<Vec<_>>());
    push(&mut list, [5; 3]);
    assert_eq!((list.len(), list[0], list[1]), (MOST, [5; 3], [11; 3]));
    assert_eq!(list.iter().filter(|c| **c == [5; 3]).count(), 1);
}

fn editor(h: &mut Harness) -> &mut Window {
    h.app.editor.as_mut().unwrap()
}

/// Where each control called `name` is, top to bottom.
fn places(h: &mut Harness, name: &str) -> Vec<Pos2> {
    let nodes = h.nodes();
    let named = nodes.iter().filter(|n| n.label().or(n.value()) == Some(name)).filter_map(|n| n.bounds());
    let mut all: Vec<Pos2> = named.map(|b| Pos2::new((b.x0 + b.x1) as f32 / 2.0, (b.y0 + b.y1) as f32 / 2.0)).collect();
    all.sort_by(|a, b| a.y.total_cmp(&b.y));
    all
}

/// A click on the first control called `name`, and the frames a list needs to open or close.
fn press(h: &mut Harness, name: &str) {
    let at = *places(h, name).first().unwrap_or_else(|| panic!("no {name:?}"));
    h.click(at);
    (0..2).for_each(|_| h.frame(Vec::new()));
}

/// One object of `kind` selected, NEW and OLD taken, their list open.
fn listed(h: &mut Harness, kind: Kind) {
    let w = editor(h);
    w.choose(Tool::Select);
    w.doc.objects = vec![object(w, kind)];
    (w.selected, w.taken) = (Some(0), vec![NEW, OLD]);
    (0..3).for_each(|_| h.frame(Vec::new()));
    let button = h.app.i18n.t("edit-taken");
    press(h, &button);
}

/// A value copied as it is written, the list still open; a button for each colour of the object
/// uses it there, in one step of Undo, and closes the list; Clear empties it, in the settings too.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_list_copies_uses_and_clears() {
    if own_folder("edit_page::taken_tests::the_list_copies_uses_and_clears") {
        return;
    }
    let mut h = Harness::new(&super::defects::white("taken"));
    super::defects::editor(&mut h, "a.png", Tool::Select);
    h.ctx.enable_accesskit();
    let t = |h: &Harness, id: &str| h.app.i18n.t(id);
    listed(&mut h, Kind::Rect);
    assert_eq!(h.app.settings.edit_colours, [NEW, OLD], "kept in the settings");
    for code in ["#1A2B3C", "RGB 26, 43, 60", "HSL 210°, 40%, 17%"] {
        let name = h.app.i18n.t_args("edit-taken-copy", &[("value", code)]);
        let at = places(&mut h, &name)[0];
        let button = |pressed| eframe::egui::Event::PointerButton { pos: at, button: eframe::egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        h.frame(vec![eframe::egui::Event::PointerMoved(at)]);
        h.frame(vec![button(true)]);
        h.frame(vec![button(false)]);
        assert_eq!(h.copied.as_deref(), Some(code));
        let note = h.app.i18n.t_args("edit-taken-copied", &[("value", code)]);
        assert_eq!(editor(&mut h).note.as_ref().map(|n| &n.0), Some(&note));
        assert_eq!(places(&mut h, &name).len(), 1, "the list closed by a copy");
    }
    let (fill, border, only) = (t(&h, "edit-use-fill"), t(&h, "edit-use-border"), t(&h, "edit-use"));
    assert_eq!((places(&mut h, &fill).len(), places(&mut h, &border).len(), places(&mut h, &only).len()), (2, 2, 0));
    let before = editor(&mut h).doc.objects[0].style;
    press(&mut h, &fill);
    let now = editor(&mut h).doc.objects[0].style;
    assert_eq!((now.color, now.fill), (before.color, Some(NEW)), "the fill alone");
    assert!(places(&mut h, &fill).is_empty(), "the list still open");
    editor(&mut h).undo();
    assert_eq!(editor(&mut h).doc.objects[0].style, before, "one step of Undo");
    // An only colour: one button. Esc closes the list alone.
    listed(&mut h, Kind::Arrow);
    assert_eq!((places(&mut h, &only).len(), places(&mut h, &border).len()), (2, 0));
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(places(&mut h, &only).is_empty() && editor(&mut h).selected == Some(0), "Esc");
    let (button, clear) = (t(&h, "edit-taken"), t(&h, "edit-taken-clear"));
    press(&mut h, &button);
    press(&mut h, &only);
    assert_eq!(editor(&mut h).doc.objects[0].style.color, NEW);
    press(&mut h, &button);
    press(&mut h, &clear);
    assert!(editor(&mut h).taken.is_empty() && h.app.settings.edit_colours.is_empty(), "emptied");
    press(&mut h, &button);
    assert!(places(&mut h, &clear).is_empty(), "nothing to open");
}
