//! #311, #360, #423: the guide (F1) open over the grid, the viewer, the editor and a window:
//! Tab and the arrows stay in it, Esc closes it.

use super::*;

/// #311: the guide (F1) open over the grid or the viewer, with nothing focused: Tab moved the grid
/// under it. It goes into the guide, its search field, contents and page (Piero, 24/11).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_into_the_guide() {
    if own_folder("window_keys::guide::tab_goes_into_the_guide") {
        return;
    }
    into_the_guide("keys-guide", &[]);
}

/// #360: an arrow in the guide, in a frame egui runs in two passes (`request_discard`: a new grid,
/// a bar measured): the second pass, which has no keys, forgot the arrow of the first, and the
/// keyboard stayed on the grid or the viewer under the guide (`app_dialogs::in_ring`).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_arrow_in_two_passes_stays_in_the_guide() {
    if own_folder("window_keys::guide::an_arrow_in_two_passes_stays_in_the_guide") {
        return;
    }
    into_the_guide("keys-guide-passes", &[Key::ArrowDown, Key::ArrowUp, Key::ArrowRight, Key::ArrowLeft]);
}

/// WK (6/12): an arrow in the guide over the viewer, its page scrolled so that the viewer's zoom
/// slider was the nearest control that way: egui gave the slider the keyboard at the end of the
/// pass, the slider, drawn before the guide, let it go (Tab had not given it), and nothing had the
/// keyboard any more. Where egui goes depends on how far the page has scrolled, so on time (the
/// test above fell 2 times in 24 with 8 at once): here the keyboard is put on the slider as egui
/// did, after a frame of one pass, the next frame empty or with an arrow held down, and between
/// the two passes of a frame. It comes back to the guide, the viewer as it was.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_arrow_onto_the_zoom_slider_stays_in_the_guide() {
    if own_folder("window_keys::guide::an_arrow_onto_the_zoom_slider_stays_in_the_guide") {
        return;
    }
    for (case, next) in [("one pass", None), ("one pass, an arrow next", Some(Key::ArrowDown)), ("two passes", None)] {
        let mut h = guide_over_the_viewer(&format!("keys-guide-slider-{}", case.replace([' ', ','], "-")));
        let slider = h.ctx.data(|d| d.get_temp::<egui::Id>(egui::Id::unique(crate::zoom_bar::SLIDER_ID))).expect("the zoom slider not drawn");
        if case == "two passes" {
            (h.two_passes, h.focus_between) = (vec![Key::ArrowRight], Some(slider));
            h.key(Key::ArrowRight);
        } else {
            h.key(Key::ArrowRight);
            // Where egui's end of the frame put it.
            h.ctx.memory_mut(|m| m.request_focus(slider));
            if let Some(key) = next {
                h.key(key);
            }
        }
        h.frame(Vec::new());
        let now = focused(&h);
        assert!(now.is_some_and(|(_, l)| modal("help-window")(l)), "{case}: the keyboard left the guide for the zoom slider ({now:?}, {})", focus_said(&h));
        assert!(h.app.help.open && h.app.viewing == Some(1) && h.app.zoom_of == Some(1), "{case}: the guide closed or the viewer moved");
    }
}

/// #423: the guide (F1) open over the editor with its tools detached, a panel over the picture
/// on a layer above the page, under the guide's list of pages: Tab and the arrows stay in the
/// guide, they do not go to the panel, and the arrows go down the list and back up.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_stays_in_the_guide_over_the_detached_tools() {
    if own_folder("window_keys::guide::tab_stays_in_the_guide_over_the_detached_tools") {
        return;
    }
    let mut h = guide_over_the_tools("keys-guide-tools", true);
    tab_and_arrows(&mut h, modal("help-window"), &|a: &App| a.help.open && a.editor.is_some(), 3, true);
    arrows_go_through_the_list(&mut h, "detached");
    both_ways(&mut h, "guide", 20);
}

/// #423 (P20, steps 14-15): the guide (F1) open over the editor, its tools in their column on the
/// left, under the guide's list of pages: from the first page of the list the arrow down stayed
/// there. egui gave the keyboard to the button of the column under the guide nearest that way,
/// and the guide brought it back where it was. Down goes down the list, up back up.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_arrows_go_through_the_guide_over_the_tools() {
    if own_folder("window_keys::guide::the_arrows_go_through_the_guide_over_the_tools") {
        return;
    }
    let mut h = guide_over_the_tools("keys-guide-column", false);
    arrows_go_through_the_list(&mut h, "attached");
}

/// The editor open on a.png of three in the folder `name`, the guide opened over it (at the top
/// left, over the column of the tools). `detached`: then the tools in their panel, its top at the
/// guide's list of pages, so that its buttons are under the list.
fn guide_over_the_tools(name: &str, detached: bool) -> Harness {
    let mut h = in_editor(name);
    h.key(Key::F1);
    assert!(h.app.help.open, "F1 did not open the guide");
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let first = first_of_the_list(&mut h);
    let guide = h.ctx.memory(|m| m.area_rect(egui::Id::unique("help-window"))).expect("no guide window");
    let column = tools(&h);
    assert!(column.iter().any(|r| guide.contains_rect(*r)), "the guide does not cover the column of the tools ({guide:?}, {column:?})");
    if detached {
        h.app.settings.edit_tools = crate::settings::ToolsPlace::Detached([0.0, 0.0]);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let panel = h.ctx.memory(|m| m.area_rect(egui::Id::unique("edit-tools-palette"))).expect("the panel of the tools not shown");
        h.app.settings.edit_tools = crate::settings::ToolsPlace::Detached([0.0, (first.top() - panel.top()).max(0.0)]);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let panel = tools(&h);
        assert!(panel.iter().any(|r| guide.contains_rect(*r) && r.top() > first.top()), "the panel of the tools is not under the guide's list ({guide:?}, {panel:?}, first page {first:?})");
    }
    h.blur();
    h
}

/// The rects of the buttons of the editor's tools: on the page (`Background`) or on the panel
/// (`Middle`).
fn tools(h: &Harness) -> Vec<egui::Rect> {
    let guide = modal("help-window");
    h.ctx.viewport(|v| v.prev_pass.widgets.layers().filter(|(l, _)| !guide(**l)).flat_map(|(_, w)| w.iter().filter(|w| w.enabled && w.sense.is_focusable()).map(|w| w.rect).collect::<Vec<_>>()).collect())
}

/// With nothing focused, Tab to the guide's search field, then once more, to the first page of
/// its list; its rect.
fn first_of_the_list(h: &mut Harness) -> egui::Rect {
    h.blur();
    h.frame(Vec::new());
    for _ in 0..10 {
        h.key(Key::Tab);
        h.frame(Vec::new());
        if h.ctx.text_edit_focused() {
            break;
        }
    }
    assert!(h.ctx.text_edit_focused(), "Tab did not reach the guide's search field ({})", focus_said(h));
    h.key(Key::Tab);
    h.frame(Vec::new());
    let now = focused(h);
    assert!(now.is_some_and(|(_, l)| modal("help-window")(l)) && !h.ctx.text_edit_focused(), "Tab after the search field did not reach the list ({now:?})");
    h.ctx.read_response(now.expect("checked").0).expect("checked").rect
}

/// From the first page of the guide's list (`first_of_the_list`), every arrow down gives the
/// keyboard to another control of the guide, lower; then every arrow up back to the one before.
#[track_caller]
fn arrows_go_through_the_list(h: &mut Harness, case: &str) {
    first_of_the_list(h);
    let mut path = vec![focused(h).expect("checked").0];
    let top = |h: &Harness, id| h.ctx.read_response(id).map_or(f32::NAN, |r| r.rect.top());
    for i in 1..=4 {
        h.key(Key::ArrowDown);
        h.frame(Vec::new());
        let (now, was) = (focused(h), *path.last().expect("one at least"));
        assert!(now.is_some_and(|(_, l)| modal("help-window")(l)), "{case}: ArrowDown {i}: the keyboard left the guide ({now:?}, {})", focus_said(h));
        let now = now.expect("checked").0;
        assert!(now != was, "{case}: ArrowDown {i}: the keyboard stayed on the same control of the list");
        assert!(top(h, now) > top(h, was), "{case}: ArrowDown {i}: the keyboard went up, to {} from {}", top(h, now), top(h, was));
        path.push(now);
    }
    for i in (0..path.len() - 1).rev() {
        h.key(Key::ArrowUp);
        h.frame(Vec::new());
        assert_eq!(focused(h).map(|(id, _)| id), Some(path[i]), "{case}: ArrowUp did not go back to the control {i} of the way down");
    }
    assert!(h.app.help.open && h.app.editor.is_some(), "{case}: the guide or the editor closed");
}

/// The viewer open on b.png of three in the folder `name`, the guide over it with the keyboard on
/// one of its controls that is not its search field.
fn guide_over_the_viewer(name: &str) -> Harness {
    let mut h = on_grid(name);
    h.app.activate(1);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    h.key(Key::F1);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    for _ in 0..10 {
        h.key(Key::Tab);
        h.frame(Vec::new());
        if !h.ctx.text_edit_focused() {
            break;
        }
    }
    let start = focused(&h);
    assert!(start.is_some_and(|(_, l)| modal("help-window")(l)) && !h.ctx.text_edit_focused(), "Tab reached no control of the guide that is not a text field ({start:?})");
    h
}

/// The guide open over the grid, then over the viewer, in the folder `name`: Tab and the arrows
/// stay in it, the frames of the keys `two_passes` run in two passes (`Harness::two_passes`).
fn into_the_guide(name: &str, two_passes: &[Key]) {
    // The guide's window is on the layer of its id, over the others (`help::window_id`).
    let guide = modal("help-window");
    let mut h = on_grid(name);
    h.two_passes = two_passes.to_vec();
    h.key(Key::F1);
    assert!(h.app.help.open, "F1 did not open the guide");
    tab_and_arrows(&mut h, &guide, &|a: &App| a.help.open, 3, true);

    let mut h = on_grid(&format!("{name}-viewer"));
    h.two_passes = two_passes.to_vec();
    h.app.activate(1);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    h.key(Key::F1);
    assert!(h.app.help.open, "F1 did not open the guide");
    tab_and_arrows(&mut h, &guide, &|a: &App| a.help.open && a.viewing == Some(1), 3, true);
}

/// #311: with the keyboard inside the guide (reached with Tab) and the pointer elsewhere, two Esc
/// close it, as everywhere; they were lost (Piero's test L1.5, 24/11).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn two_esc_close_the_guide_with_the_keyboard_inside() {
    if own_folder("window_keys::guide::two_esc_close_the_guide_with_the_keyboard_inside") {
        return;
    }
    let guide = modal("help-window");
    let mut h = on_grid("keys-guide-esc");
    h.key(Key::F1);
    assert!(h.app.help.open, "F1 did not open the guide");
    for _ in 0..3 {
        h.key(Key::Tab);
        h.frame(Vec::new());
    }
    assert!(focused(&h).is_some_and(|(_, l)| guide(l)), "Tab did not go into the guide");
    let esc = egui::Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    h.frame(vec![esc.clone()]);
    h.frame(vec![esc]);
    h.frame(Vec::new());
    assert!(!h.app.help.open, "two Esc with the keyboard in the guide did not close it");
}

/// #311: the guide opened with F1 over a window that asks (About): Tab goes into the guide, as
/// over the grid; it was lost (Piero's test W1.4 on Windows, 24/11, the same on Linux).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_into_the_guide_over_about() {
    if own_folder("window_keys::guide::tab_goes_into_the_guide_over_about") {
        return;
    }
    let guide = modal("help-window");
    let mut h = on_grid("keys-guide-over-about");
    h.app.about = true;
    h.frame(Vec::new());
    // As in the test: the keyboard first on a control of About (Tab), then F1.
    h.key(Key::Tab);
    h.frame(Vec::new());
    assert!(focused(&h).is_some(), "Tab in About reached nothing");
    h.key(Key::F1);
    assert!(h.app.help.open, "F1 did not open the guide over About");
    h.frame(Vec::new());
    // The guide opens with its search field focused: Tab must move on from it, inside the guide.
    let start = focused(&h).map(|(id, _)| id);
    let mut seen = std::collections::HashSet::new();
    for _ in 0..3 {
        h.key(Key::Tab);
        h.frame(Vec::new());
        assert!(focused(&h).is_some_and(|(_, l)| guide(l)), "Tab over About left the guide");
        seen.extend(focused(&h).map(|(id, _)| id));
    }
    assert!(seen.iter().any(|id| Some(*id) != start), "Tab over About did not move inside the guide (Piero's test W1.4)");
    assert!(h.app.about, "About closed");
}
