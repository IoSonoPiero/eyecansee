//! TD23: with the editor open the Options could not be opened. The editor covers the window
//! without the menu bar, and the Options have no key: nothing asked for them. They are in the
//! menu of the arrow next to Save copy; while they are open the editor's keys wait, as the grid's
//! and the viewer's do (`asking_keys`). On the whole app without a screen (`Harness`).

use eframe::egui::{self, Key};

use super::Tool;
use super::defects::{click, editor, white};
use crate::audit_family_1::{Harness, own_folder};
use crate::edit::geom::Kind;

/// The rightmost control of the editor's top bar in the last frame: the arrow next to Save copy.
fn save_arrow(h: &Harness) -> egui::Rect {
    h.ctx.viewport(|v| {
        let w = &v.prev_pass.widgets;
        w.layers().flat_map(|(_, ws)| ws.iter()).filter(|r| r.sense.senses_click() && r.rect.top() < 60.0).map(|r| r.rect).max_by(|a, b| a.right().total_cmp(&b.right())).expect("the controls of the top bar")
    })
}

/// Where `text` was painted in the last frame (`keep_painted`), if it was.
fn painted_at(h: &Harness, text: &str) -> Option<egui::Rect> {
    h.painted.iter().find(|(t, _)| t == text).map(|(_, r)| *r)
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn options_open_from_the_editor() {
    if own_folder("edit_page::options_open::options_open_from_the_editor") {
        return;
    }
    let mut h = Harness::new(&white("td23-menu"));
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    h.keep_painted = true;
    let arrow = save_arrow(&h);
    click(&mut h, arrow.center());
    let options = h.app.i18n.t("menu-options");
    let item = painted_at(&h, &options).unwrap_or_else(|| panic!("{options:?} not in the menu of Save copy's arrow"));
    click(&mut h, item.center());
    assert!(h.app.options, "the Options not open");
    assert!(h.app.editor.is_some(), "the editor closed");
    // Drawn over the editor, and closed by Esc without closing the editor.
    assert!(painted_at(&h, &h.app.i18n.t("options-title")).is_some(), "the Options window not drawn");
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(!h.app.options && h.app.editor.is_some(), "Esc: the Options closed, the editor still open");
}

/// A tool's letter typed with the Options open over the editor is not the editor's. Already so
/// before TD23 (the keys of a window open are held back by `asking_keys`, the Options included):
/// kept as a guard, now that the Options open over the editor.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn editor_keys_wait_under_the_options() {
    if own_folder("edit_page::options_open::editor_keys_wait_under_the_options") {
        return;
    }
    let mut h = Harness::new(&white("td23-keys"));
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    h.app.open_options();
    h.frame(Vec::new());
    // Nothing of the Options has the keyboard, as after a click on an empty part of the window:
    // a control with it already kept the letters from the editor.
    h.blur();
    h.key(Key::C);
    h.frame(Vec::new());
    assert_eq!(h.app.editor.as_ref().unwrap().tool, Tool::Draw(Kind::Arrow), "C chose Crop under the Options");
    // Closed, the letters are the editor's again.
    h.key(Key::Escape);
    h.frame(Vec::new());
    h.key(Key::C);
    h.frame(Vec::new());
    assert_eq!(h.app.editor.as_ref().unwrap().tool, Tool::Crop, "C after the Options closed");
}
