//! #311: the pages that cover the window (Save as, Find duplicates), the editor and the viewer:
//! Tab and the arrows go through their controls and bars, the viewer keeps its keys.

use super::*;

/// Save as has its picture: until then the page is a spinner, with no control for Tab to reach
/// (it is read, or made from the editor's result, in the background; with the whole suite the
/// three frames of `tab_goes_through` were not always enough, 9 runs in 32 of 32 copies at once).
fn save_as_read(a: &App) -> bool {
    a.convert.as_ref().is_some_and(|w| w.read().is_some())
}

/// A page covering the window (Save as, Find duplicates): its controls are on the bottom layer.
fn page(l: egui::LayerId) -> bool {
    l.order == egui::Order::Background
}

/// #311: the pages that cover the window, Save as (opened from the grid, the viewer and the
/// editor) and the results of Find duplicates: with nothing focused Tab went to the grid hidden
/// under them, and Ctrl+C copied its files. Tab goes through the page's controls, the arrows too.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_through_the_pages() {
    if own_folder("window_keys::pages::tab_goes_through_the_pages") {
        return;
    }
    let saving = |a: &App| a.convert.is_some();
    let mut h = on_grid("keys-save-as");
    let a = h.app.files()[0].path.clone();
    h.app.open_convert(Some(a));
    h.until(save_as_read, "the picture of Save as read");
    tab_goes_through(&mut h, page, saving, 3, true);

    let mut h = on_grid("keys-save-as-viewer");
    h.app.activate(1);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    let b = h.app.files()[1].path.clone();
    h.app.open_convert(Some(b));
    h.until(save_as_read, "the picture of Save as read");
    tab_goes_through(&mut h, page, saving, 3, true);

    let mut h = in_editor("keys-save-as-editor");
    h.key_with(Key::S, Modifiers::COMMAND | Modifiers::SHIFT);
    h.frame(Vec::new());
    assert!(saving(&h.app), "Ctrl+Shift+S did not open Save as from the editor");
    // Made from the editor's result in the background, as the others are read.
    h.until(save_as_read, "the picture of Save as made from the editor");
    tab_goes_through(&mut h, page, saving, 3, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(!saving(&h.app) && h.app.editor.is_some(), "Esc did not go back to the editor");

    // a.png, b.png and c.png are the same picture: one group of three copies.
    let mut h = on_grid("keys-duplicates");
    h.app.open_duplicates(None);
    h.frame(Vec::new());
    h.key(Key::Enter);
    h.until(App::dup_page_shown, "the results of Find duplicates");
    tab_goes_through(&mut h, page, App::dup_page_shown, 3, true);
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(h.app.duplicates.is_none(), "Esc did not close Find duplicates");
}

/// #311: the editor's page and the viewer, with nothing focused: Tab and Shift+Tab go through
/// their bars and do not stop. The zoom slider of the status bar let the keyboard go when it
/// had it, so Tab was lost there and started again from the first button: what comes after it
/// (the image of the editor, its Keys) could not be reached, and Shift+Tab went round three
/// controls only.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_through_the_editor_and_the_viewer() {
    if own_folder("window_keys::pages::tab_goes_through_the_editor_and_the_viewer") {
        return;
    }
    let mut h = in_editor("keys-editor");
    tab_round(&mut h);
    tab_goes_through(&mut h, page, |a| a.editor.is_some() && a.convert.is_none(), 3, true);

    let mut h = on_grid("keys-viewer");
    h.app.activate(1);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    tab_round(&mut h);
    tab_and_arrows(&mut h, page, &|a: &App| a.viewing == Some(1), 3, false);
}

/// Tab, then Shift+Tab, pressed many times from nothing focused: the keyboard is never lost.
fn tab_round(h: &mut Harness) {
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        h.blur();
        h.frame(Vec::new());
        for i in 1..=60 {
            h.key_with(Key::Tab, modifiers);
            h.frame(Vec::new());
            assert!(focused(h).is_some(), "Tab {modifiers:?} pressed {i} times: the keyboard was lost");
        }
    }
}

/// #311 (Piero, 24/11): in the viewer, with a button of the bars holding the keyboard (reached
/// with Tab), the keys of the viewer work all the same: → goes to the next picture, Esc goes back
/// to the grid. Before, with any button focused the viewer read none of its keys.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_viewer_keys_work_with_a_bar_button_focused() {
    if own_folder("window_keys::pages::the_viewer_keys_work_with_a_bar_button_focused") {
        return;
    }
    let mut h = Harness::new(&folder("viewer-bar-keys", &["a.png", "b.png", "c.png"]));
    h.app.activate(0);
    h.until(|app| app.zoom_of == Some(0), "a.png shown");
    let tab = |h: &mut Harness| {
        h.key(Key::Tab);
        h.frame(Vec::new());
        assert!(focused(h).is_some(), "Tab gave the keyboard to no button of the bars");
    };
    tab(&mut h);
    h.key(Key::ArrowRight);
    h.until(|app| app.viewing == Some(1), "→ with a button focused went to the next picture");
    tab(&mut h);
    h.key(Key::Escape);
    h.until(|app| app.viewing.is_none(), "Esc with a button focused went back to the grid");
}

/// #311: Tab and Shift+Tab in the viewer skip the menus of the bar (they will come with Alt and
/// F10, #322): the first Tab went to File, then through every menu (Piero's tests W5.1 and W6.1,
/// 24/11).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_skips_the_menus() {
    if own_folder("window_keys::pages::tab_skips_the_menus") {
        return;
    }
    let mut h = Harness::new(&folder("viewer-menus-tab", &["a.png", "b.png"]));
    h.app.activate(0);
    h.until(|app| app.zoom_of == Some(0), "a.png shown");
    let menu = h.ctx.data(|d| d.get_temp::<Option<egui::Rect>>(egui::Id::unique("menu-bar-rect"))).flatten().expect("menu bar drawn");
    for shift in [false, true] {
        for n in 0..12 {
            h.key_with(Key::Tab, if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE });
            h.frame(Vec::new());
            let at = h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).map(|r| r.rect);
            assert!(at.is_some(), "Tab {n} (shift {shift}) gave the keyboard to nothing");
            assert!(!at.is_some_and(|r| menu.contains_rect(r)), "Tab {n} (shift {shift}) went to a menu");
        }
    }
}
