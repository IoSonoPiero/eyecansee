//! #311, #324: the boxes of the jobs under way (a copy, Convert): their Cancel is in the round
//! of Tab and reached with F6, and the questions asked meanwhile keep their keys.

use super::*;

/// #311: the box of a copy under way (and of Convert under way), in a corner while the program
/// is used: its Cancel could not be reached from the keyboard. It comes in the round of Tab
/// after the folders of the tree, before the grid (Piero, 24/11): Shift+Tab on the first item
/// of the grid goes to it, Tab on it to the grid, Shift+Tab on it to the tree; Enter presses it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_box_of_a_copy_is_in_the_round_of_tab() {
    use crate::Focus;
    if own_folder("window_keys::jobs::the_box_of_a_copy_is_in_the_round_of_tab") {
        return;
    }
    let mut h = on_grid("keys-copy-box");
    let p = std::sync::Arc::new(crate::transfer::Progress::default());
    h.app.transfer = Some((p.clone(), false, h.app.base.clone(), h.app.dir.clone()));
    h.frame(Vec::new());
    let in_box = |h: &Harness| focused(h).is_some_and(|(_, l)| l.order == egui::Order::Middle);
    h.key_with(Key::Tab, Modifiers::SHIFT);
    h.frame(Vec::new());
    assert!(in_box(&h), "Shift+Tab on the first item of the grid did not reach the box");
    h.key(Key::Tab);
    h.frame(Vec::new());
    assert!(!in_box(&h) && h.app.focus == Focus::Grid && (h.app.cursor, h.app.selected) == (true, 0), "Tab on the box did not go to the first item of the grid");
    h.key_with(Key::Tab, Modifiers::SHIFT);
    h.frame(Vec::new());
    assert!(in_box(&h), "Shift+Tab did not come back to the box");
    h.key_with(Key::Tab, Modifiers::SHIFT);
    h.frame(Vec::new());
    assert!(!in_box(&h) && h.app.focus == Focus::Tree, "Shift+Tab on the box did not go to the tree");
    h.app.focus = Focus::Grid;
    (h.app.cursor, h.app.selected) = (true, 0);
    h.key_with(Key::Tab, Modifiers::SHIFT);
    h.frame(Vec::new());
    assert!(in_box(&h), "Shift+Tab did not come back to the box");
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(p.cancel.load(std::sync::atomic::Ordering::Relaxed), "Enter on Cancel did not stop the copy");
}

/// #311: the box of a copy under way over a page (the viewer, the editor): Tab goes through its
/// Cancel as egui gives it, and on from there; the round of the grid (`box_keys`) moved the grid
/// and the folder hidden under the page.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_box_of_a_copy_over_a_page_leaves_the_grid() {
    if own_folder("window_keys::jobs::the_box_of_a_copy_over_a_page_leaves_the_grid") {
        return;
    }
    for editor in [false, true] {
        let mut h = if editor { in_editor("keys-box-editor") } else { on_grid("keys-box-viewer") };
        if !editor {
            h.app.activate(1);
            h.until(|a| a.zoom_of == Some(1), "b.png shown");
        }
        let p = std::sync::Arc::new(crate::transfer::Progress::default());
        h.app.transfer = Some((p, false, h.app.base.clone(), h.app.dir.clone()));
        h.frame(Vec::new());
        let state = |a: &App| format!("{:?}", (a.viewing, a.selected, a.cursor, a.focus, &a.dir, a.editor.is_some()));
        let before = state(&h.app);
        let mut reached = false;
        for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
            h.blur();
            for _ in 0..80 {
                h.key_with(Key::Tab, modifiers);
                h.frame(Vec::new());
                reached |= focused(&h).is_some_and(|(_, l)| l.order == egui::Order::Middle);
                assert_eq!(state(&h.app), before, "Tab {modifiers:?} moved what is under the page (editor {editor})");
            }
        }
        assert!(reached, "Tab never reached the box of the copy (editor {editor})");
    }
}

/// #311: a question asked while Convert works in its box (About, a deletion): the keys are the
/// question's, as at any other time. The work under way counted as Convert's window open: Tab in
/// About went to the menus under it, and with a button of the deletion focused Esc did nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn questions_during_convert_keep_their_keys() {
    if own_folder("window_keys::jobs::questions_during_convert_keep_their_keys") {
        return;
    }
    let mut h = on_grid("keys-during-convert");
    let a = h.app.files()[0].path.clone();
    h.app.open_batch(Some(a));
    h.frame(Vec::new());
    h.app.batch.as_mut().unwrap().work_forever();
    h.frame(Vec::new());
    h.app.about = true;
    // The layer of a window is its title's (`egui::Window::new`).
    let title = h.app.i18n.t("menu-about");
    let about = egui::LayerId::new(egui::Order::Middle, egui::Id::unique(Some(title.as_str())));
    tab_goes_through(&mut h, |l| l == about, |a| a.about, 2, true);
    h.key(Key::Escape);
    assert!(!h.app.about, "Esc did not close About");
    h.key(Key::Delete);
    assert!(h.app.delete_restore.delete_confirm.is_some(), "Del did not ask");
    h.key(Key::Tab);
    h.key(Key::Escape);
    assert!(h.app.delete_restore.delete_confirm.is_none(), "Esc with a button focused did not cancel the deletion");
}

/// A few frames, until `n` boxes under way have their Cancel ready (a window new on screen
/// is measured first, with its buttons off).
fn boxes_up(h: &mut Harness, n: usize) {
    for _ in 0..10 {
        h.frame(Vec::new());
        if crate::box_keys::controls(&h.ctx).len() == n {
            return;
        }
    }
    panic!("the Cancel of {n} boxes never ready");
}

/// #324: F6 takes the keyboard to Cancel of a job under way, from the grid and from the viewer;
/// with a copy and a conversion it goes from one to the other, and their boxes do not overlap.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn f6_goes_to_cancel_of_the_jobs() {
    if own_folder("window_keys::jobs::f6_goes_to_cancel_of_the_jobs") {
        return;
    }
    let mut h = Harness::new(&folder("keys-f6", &["a.png", "b.png"]));
    // No job: F6 does nothing.
    h.key(Key::F6);
    h.frame(Vec::new());
    assert!(h.ctx.memory(|m| m.focused()).is_none(), "F6 with no job took the keyboard");
    let copy = std::sync::Arc::new(crate::transfer::Progress::default());
    h.app.transfer = Some((copy.clone(), false, h.app.base.clone(), h.app.dir.clone()));
    boxes_up(&mut h, 1);
    let of_the_copy = crate::box_keys::controls(&h.ctx)[0];
    let (w, convert) = crate::batch_page::running(&h.app.dir.clone(), vec![format!("{}a.png", h.app.dir)]);
    h.app.batch = Some(w);
    boxes_up(&mut h, 2);
    let boxes = crate::box_keys::controls(&h.ctx);
    let area = |h: &Harness, id: egui::Id| h.ctx.read_response(id).and_then(|r| h.ctx.memory(|m| m.area_rect(r.layer_id.id))).expect("box drawn");
    assert!(!area(&h, boxes[0]).intersects(area(&h, boxes[1])), "the two boxes overlap");
    // Pressed and let go in two frames, as on a real keyboard: the release moved it on again
    // (Piero, 24/11: the second F6 went to the other box and back to the first).
    let f6 = |h: &mut Harness| {
        let ev = |pressed| egui::Event::Key { key: Key::F6, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        h.frame(vec![ev(true)]);
        h.frame(vec![ev(false)]);
        h.frame(Vec::new());
        h.ctx.memory(|m| m.focused())
    };
    let first = f6(&mut h).expect("F6 from the grid took the keyboard nowhere");
    assert!(boxes.contains(&first), "F6 went elsewhere than a Cancel");
    let second = f6(&mut h).expect("F6 again lost the keyboard");
    assert!(boxes.contains(&second) && second != first, "F6 again did not go to the other job");
    assert_eq!(f6(&mut h), Some(first), "F6 a third time did not come back");
    // The Tab of the grid is unchanged; Enter stops the job focused.
    h.key(Key::Enter);
    h.frame(Vec::new());
    let stopped = [&copy.cancel, &convert.cancel].map(|c| c.load(std::sync::atomic::Ordering::Relaxed));
    assert!(boxes.contains(&of_the_copy), "the box of the copy is another one");
    assert_eq!(stopped, [first == of_the_copy, first != of_the_copy], "Enter on Cancel stopped nothing, or the other job");
}

/// #324: in the viewer F6 reaches Cancel of a copy, and Space presses it without changing picture.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn f6_in_the_viewer() {
    if own_folder("window_keys::jobs::f6_in_the_viewer") {
        return;
    }
    let mut h = Harness::new(&folder("keys-f6-viewer", &["a.png", "b.png"]));
    h.app.activate(0);
    h.until(|app| app.zoom_of == Some(0), "a.png shown");
    let copy = std::sync::Arc::new(crate::transfer::Progress::default());
    h.app.transfer = Some((copy.clone(), false, h.app.base.clone(), h.app.dir.clone()));
    boxes_up(&mut h, 1);
    h.key(Key::F6);
    h.frame(Vec::new());
    assert!(h.ctx.memory(|m| m.focused()).is_some_and(|f| crate::box_keys::controls(&h.ctx).contains(&f)), "F6 in the viewer did not reach Cancel");
    h.key(Key::Space);
    h.frame(Vec::new());
    assert!(copy.cancel.load(std::sync::atomic::Ordering::Relaxed), "Space on Cancel did not stop the copy");
    assert_eq!(h.app.viewing, Some(0), "Space on Cancel changed picture");
}

/// A copy under way, its box drawn and nothing focused; F6, pressed and let go as on a real
/// keyboard, takes the keyboard to its Cancel; then `key` presses it: the copy stops.
fn f6_then(h: &mut Harness, key: Key, page: &str) {
    let copy = std::sync::Arc::new(crate::transfer::Progress::default());
    h.app.transfer = Some((copy.clone(), false, h.app.base.clone(), h.app.dir.clone()));
    boxes_up(h, 1);
    h.blur();
    let ev = |pressed| egui::Event::Key { key: Key::F6, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    h.frame(vec![ev(true)]);
    h.frame(vec![ev(false)]);
    h.frame(Vec::new());
    assert!(h.ctx.memory(|m| m.focused()).is_some_and(|f| crate::box_keys::controls(&h.ctx).contains(&f)), "F6 {page} did not reach Cancel");
    h.key(key);
    h.frame(Vec::new());
    assert!(copy.cancel.load(std::sync::atomic::Ordering::Relaxed), "{key:?} on Cancel {page} did not stop the copy");
}

/// #324, #331: F6 reaches Cancel of a job under way also from the editor and from the results of
/// Find duplicates, and Enter or Space there stops the job, not the page's own key (the crop
/// applied, a copy ticked): the Keys of those pages can list F6.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn f6_from_the_editor_and_the_duplicates() {
    if own_folder("window_keys::jobs::f6_from_the_editor_and_the_duplicates") {
        return;
    }
    let mut h = on_grid("keys-f6-editor");
    let a = h.app.files()[0].path.clone();
    h.app.open_editor(Some(a), crate::edit_page::Tool::Crop);
    h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the editor's picture read");
    h.frame(Vec::new());
    let crop = |a: &App| a.editor.as_ref().is_some_and(|w| w.tool() == crate::edit_page::Tool::Crop);
    assert!(crop(&h.app), "the editor not open on Crop");
    for key in [Key::Enter, Key::Space] {
        f6_then(&mut h, key, "in the editor");
        assert!(crop(&h.app), "{key:?} on Cancel in the editor also applied the crop, or closed the editor");
    }

    // a.png, b.png and c.png are the same picture: one group of three copies.
    let mut h = on_grid("keys-f6-duplicates");
    h.app.open_duplicates(None);
    h.frame(Vec::new());
    h.key(Key::Enter);
    h.until(App::dup_page_shown, "the results of Find duplicates");
    // On the second copy, ticked: Space there would untick it (the first one, kept, cannot be).
    h.key(Key::ArrowDown);
    h.frame(Vec::new());
    let ticks = h.app.duplicates.as_ref().unwrap().ticks();
    for key in [Key::Space, Key::Enter] {
        f6_then(&mut h, key, "over Find duplicates");
        assert!(h.app.dup_page_shown(), "{key:?} on Cancel closed Find duplicates");
        assert_eq!(h.app.duplicates.as_ref().unwrap().ticks(), ticks, "{key:?} on Cancel also ticked or unticked a copy");
    }
}
