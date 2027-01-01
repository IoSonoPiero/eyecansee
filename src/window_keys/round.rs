//! Shift+Tab goes back through the controls Tab goes through, one by one, and Tab ahead stays as
//! it is: in the viewer, the grid, the editor, the pages and the windows (Piero, 25/12). The keys
//! come as the window gives them: Shift is a key of its own, held or let go between two presses.

use super::*;
use crate::audit_family_1::{Order, modifier_events, own_folder_with, tab_events};

/// Where the keys are: the control that has the keyboard, and the place in the grid (its item) or
/// in the panels.
pub(crate) type At = (Option<egui::Id>, String);

/// Every stop of `stops` has a name for a screen reader; the ones without are all told at once.
#[track_caller]
fn all_named(h: &mut Harness, what: &str, stops: &[egui::Id]) {
    let nameless = h.nameless(stops);
    assert!(nameless.is_empty(), "{what}: {} stops of Tab without a name for a screen reader:\n  {}", nameless.len(), nameless.join("\n  "));
}

fn at(h: &Harness) -> At {
    let a = &h.app;
    let item = if a.focus == crate::Focus::Grid { format!(" {:?}", a.cursor.then_some(a.selected)) } else { String::new() };
    (h.ctx.memory(|m| m.focused()), format!("{:?}{item}", a.focus))
}

/// Tab pressed until the keys are where they have been already: the round, from there.
#[track_caller]
fn round_ahead(h: &mut Harness, what: &str) -> Vec<At> {
    let mut seen: Vec<At> = Vec::new();
    loop {
        h.tab(false);
        let now = at(h);
        if let Some(first) = seen.iter().position(|s| *s == now) {
            seen.drain(..first);
            return seen;
        }
        seen.push(now);
        assert!(seen.len() < 400, "{what}: Tab never comes back where it has been");
    }
}

/// How Shift goes with the presses of Tab going back.
#[derive(Clone, Copy, Debug)]
enum Shift {
    /// Down before the first press, let go after the last.
    Held,
    /// Pressed and let go at every press.
    EachTime,
}

/// Shift+Tab `times` times: where the keys were after each.
fn back(h: &mut Harness, shift: Shift, order: Order, times: usize) -> Vec<At> {
    let mut seen = Vec::new();
    for i in 0..times {
        if i == 0 || matches!(shift, Shift::EachTime) {
            h.shift(true, order);
        }
        h.tab(true);
        if i + 1 == times || matches!(shift, Shift::EachTime) {
            h.shift(false, order);
        }
        seen.push(at(h));
    }
    seen
}

/// Shift held, and pressed anew each time, this as Linux and as Windows give it.
const SHIFTS: [(Shift, Order); 3] = [(Shift::Held, Order::Linux), (Shift::EachTime, Order::Linux), (Shift::EachTime, Order::Windows)];

/// The round of Tab from where it closes, then Shift+Tab with Shift held, twice round, and pressed
/// anew each time, once round (as Windows gives it, three controls only) (`SHIFTS`): the same controls the other way round, and Tab ahead again as before. The round
/// has `least` controls at least, each with a name for a screen reader (`all_named`): it is given back.
#[track_caller]
pub(crate) fn both_ways(h: &mut Harness, what: &str, least: usize) -> Vec<At> {
    h.ctx.enable_accesskit();
    let ahead = round_ahead(h, what);
    let names = h.names();
    let named = |round: &[At]| {
        let name = |a: &At| a.0.map_or_else(|| format!("nothing ({})", a.1), |id| names.get(&id.accesskit_id()).cloned().unwrap_or_else(|| format!("{id:?}")));
        round.iter().map(name).collect::<Vec<_>>().join(" | ")
    };
    println!("ROUND {what}: {} stops\n  ahead: {}", ahead.len(), named(&ahead));
    let stops: Vec<_> = ahead.iter().filter_map(|a| a.0).collect();
    all_named(h, what, &stops);
    assert!(ahead.len() >= least, "{what}: Tab goes through {} controls, not {least}: {}", ahead.len(), named(&ahead));
    let mut wrong = Vec::new();
    for (shift, order) in SHIFTS {
        let times = match (shift, order) {
            (Shift::Held, _) => ahead.len() * 2,
            (Shift::EachTime, Order::Linux) => ahead.len(),
            (Shift::EachTime, Order::Windows) => ahead.len().min(3),
        };
        let reversed: Vec<At> = ahead[1..].iter().rev().chain(&ahead[..1]).cycle().take(times).cloned().collect();
        let gone = back(h, shift, order, times);
        println!("  back, Shift {shift:?}, {order:?}: {}", named(&gone));
        if gone != reversed {
            wrong.push(format!("{what}: Shift+Tab, Shift {shift:?}, {order:?}, does not go back through the round of Tab\n  ahead {}\n  back  {}\n  not   {}", named(&ahead), named(&gone), named(&reversed)));
        }
        // From the start of the round again, wherever Shift+Tab went.
        let again = round_ahead(h, what);
        let from = again.iter().position(|a| *a == ahead[0]);
        assert!(from.is_some_and(|n| again.len() == ahead.len() && again[n..].iter().chain(&again[..n]).eq(&ahead)), "{what}: Tab ahead goes another way now: {}", named(&again));
        for _ in 0..from.unwrap_or(0) {
            h.tab(false);
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    ahead
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn in_the_viewer() {
    if own_folder("window_keys::round::in_the_viewer") {
        return;
    }
    let mut h = on_grid("round-viewer");
    h.app.activate(1);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    both_ways(&mut h, "viewer, a picture", 5);
    // A copy under way: its box is drawn over the viewer, and its Cancel is in the round.
    let p = std::sync::Arc::new(crate::transfer::Progress::default());
    h.app.transfer = Some((p, false, h.app.base.clone(), h.app.dir.clone()));
    // A window new on screen is measured first, with its buttons off.
    (0..10).for_each(|_| h.frame(Vec::new()));
    assert_eq!(crate::box_keys::controls(&h.ctx).len(), 1, "the Cancel of the copy not drawn");
    both_ways(&mut h, "viewer, with the box of a copy", 5);
}

/// The file shown is in the round of Tab: a screen reader says its name.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_file_shown_has_its_name() {
    if own_folder("window_keys::round::the_file_shown_has_its_name") {
        return;
    }
    for name in ["b.png", "a.obj", "c.dxf"] {
        let mut h = crate::viewer_keys_tests::showing(&format!("round-named-{name}"), name);
        file_named(&mut h, name);
    }
}

/// One stop of the round of Tab is called `name`, the file shown, and none is without a name (it
/// would be called by its kind).
#[track_caller]
pub(crate) fn file_named(h: &mut Harness, name: &str) {
    h.ctx.enable_accesskit();
    let round = round_ahead(h, name);
    let names = h.names();
    let called: Vec<_> = round.iter().filter_map(|a| names.get(&a.0?.accesskit_id())).collect();
    assert_eq!(called.iter().filter(|n| **n == name).count(), 1, "{name}: not named once: {called:?}");
    assert!(called.iter().all(|n| !["Unknown", "Slider", "ScrollBar"].contains(&n.as_str())), "{name}: a control without a name: {called:?}");
}

/// egui names its own controls in English whatever the language, and leaves a link on two rows
/// with a stop without a name (`tab_order::name_egui_controls`): in Italian each stop of the
/// windows that have them is said in Italian.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn eguis_own_controls_in_italian() {
    if own_folder_with("window_keys::round::eguis_own_controls_in_italian", &[("EYECANSEE_LANG", std::ffi::OsStr::new("it"))]) {
        return;
    }
    let mut h = on_grid("round-italian-guide");
    h.key(Key::F1);
    assert!(h.app.help.open, "F1 did not open the guide");
    in_italian(&mut h, "guide", &["Chiudi", "Guida", "Ridimensiona il pannello"]);
    let mut h = on_grid("round-italian-new");
    h.app.new_image = Some(crate::new_image::Form::new());
    in_italian(&mut h, "New image", &["Colore"]);
}

/// The stops of the round of Tab in the window just opened: `wanted` among their names, none of
/// egui's own in English.
#[track_caller]
fn in_italian(h: &mut Harness, what: &str, wanted: &[&str]) {
    (0..3).for_each(|_| h.frame(Vec::new()));
    h.ctx.enable_accesskit();
    let stops: Vec<_> = round_ahead(h, what).into_iter().filter_map(|a| a.0).collect();
    all_named(h, what, &stops);
    let names = h.names();
    let said: Vec<_> = stops.iter().filter_map(|id| names.get(&id.accesskit_id()).map(String::as_str)).collect();
    for name in wanted {
        assert!(said.contains(name), "{what}: no stop called {name}: {said:?}");
    }
    let english: Vec<_> = said.iter().filter(|n| ["Close window", "Color", "Resize panel"].contains(n)).collect();
    assert!(english.is_empty(), "{what}: in English: {english:?}");
}

/// A 3D model and a drawing in the viewer, with their own bars; then Measure on.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn in_the_viewer_of_models_and_drawings() {
    if own_folder("window_keys::round::in_the_viewer_of_models_and_drawings") {
        return;
    }
    for name in ["a.obj", "c.dxf"] {
        let mut h = crate::viewer_keys_tests::showing(&format!("round-{name}"), name);
        both_ways(&mut h, &format!("viewer, {name}"), 5);
        h.key(Key::M);
        h.frame(Vec::new());
        assert!(h.app.model.measure.on, "M did not start Measure");
        both_ways(&mut h, &format!("viewer, {name} measured"), 5);
        h.key(Key::M);
        if name == "a.obj" {
            h.key(Key::S);
            h.frame(Vec::new());
            assert!(h.app.model.view.cut.is_some(), "S did not cut the model");
            both_ways(&mut h, "viewer, a model cut", 6);
        } else {
            h.key_with(Key::L, Modifiers::COMMAND);
            h.frame(Vec::new());
            // Its search, All on, All off, the box and the name of the one layer.
            both_ways(&mut h, "viewer, a drawing with its layers", 10);
        }
    }
}

/// The controls of the window under the menus, in the order they are drawn: the round of Tab once
/// one of them has the keyboard.
fn controls(h: &Harness) -> Vec<egui::Id> {
    controls_on(h, |l| l.order == egui::Order::Background)
}

/// The controls drawn on the layers `on` accepts, without the menus (the editor has none).
fn controls_on(h: &Harness, on: impl Fn(egui::LayerId) -> bool) -> Vec<egui::Id> {
    let menus = h.ctx.data(|d| d.get_temp::<Option<egui::Rect>>(egui::Id::unique("menu-bar-rect"))).flatten();
    let ids = |w: &[egui::WidgetRect]| w.iter().filter(|w| w.enabled && w.sense.is_focusable() && !menus.is_some_and(|m| m.contains_rect(w.rect))).map(|w| w.id).collect::<Vec<_>>();
    h.ctx.viewport(|v| v.prev_pass.widgets.layers().filter(|(l, _)| on(**l)).flat_map(|(_, w)| ids(w)).collect())
}

/// Every control on the layers `on` accepts (at least `least`) has a name, without going round
/// them with Tab: for what a window shows with each of its choices.
#[track_caller]
pub(crate) fn controls_named(h: &mut Harness, what: &str, on: impl Fn(egui::LayerId) -> bool, least: usize) {
    h.ctx.enable_accesskit();
    h.frame(Vec::new());
    let all = controls_on(h, on);
    assert!(all.len() >= least, "{what}: {} controls, not {least}", all.len());
    all_named(h, what, &all);
}

/// Where the round closes, from its first control: Shift+Tab goes to the last one and the one
/// before, Tab comes back. The whole round is not walked here: the folders of the tree are those
/// of this computer, and may change meanwhile.
#[track_caller]
fn ends_meet(h: &mut Harness, what: &str) {
    h.ctx.enable_accesskit();
    h.frame(Vec::new());
    all_named(h, what, &controls(h));
    for (shift, order) in SHIFTS {
        let all = controls(h);
        let (first, n) = (all[0], all.len());
        h.ctx.memory_mut(|m| m.request_focus(first));
        h.frame(Vec::new());
        let gone: Vec<_> = back(h, shift, order, 2).into_iter().map(|a| a.0).collect();
        assert_eq!(gone, [Some(all[n - 1]), Some(all[n - 2])], "{what}: Shift+Tab, Shift {shift:?}, from the first control {first:?}, not to the last ones");
        for to in [all[n - 1], first, all[1]] {
            h.tab(false);
            assert_eq!(at(h).0, Some(to), "{what}: Tab, after Shift {shift:?}");
        }
    }
}

/// The grid: the round of its items and of the panels (`App::tab`), and the one of the bars when
/// one of their controls has the keyboard, as after a click in the address bar.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn in_the_grid() {
    if own_folder("window_keys::round::in_the_grid") {
        return;
    }
    let mut h = on_grid("round-grid");
    let here = h.app.dir.clone();
    h.until(|a| a.tree_rows.iter().any(|(_, d)| *d == here), "the open folder in the tree");
    both_ways(&mut h, "grid", 4);
    ends_meet(&mut h, "grid, the bars");
    h.blur();
    h.key_with(Key::I, Modifiers::COMMAND);
    h.frame(Vec::new());
    ends_meet(&mut h, "grid, the bars and the filter");
}

#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn in_the_editor() {
    if own_folder("window_keys::round::in_the_editor") {
        return;
    }
    let mut h = in_editor("round-editor");
    use crate::edit_page::Tool;
    for tool in [Tool::Select, Tool::Crop] {
        let a = h.app.files()[0].path.clone();
        h.app.editor = None;
        h.app.open_editor(Some(a), tool);
        h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the editor's picture read");
        both_ways(&mut h, &format!("editor, {}", if tool == Tool::Crop { "Crop" } else { "Select" }), 5);
    }
}

/// The tip of the day and Server manager.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn in_the_tip_and_the_server_manager() {
    if own_folder("window_keys::round::in_the_tip_and_the_server_manager") {
        return;
    }
    let mut h = on_grid("round-tip");
    h.frame(Vec::new());
    h.app.tip_show(2);
    h.frame(Vec::new());
    both_ways(&mut h, "tip of the day", 5);
    assert!(h.app.tip.is_some(), "the tip closed");
    let mut h = on_grid("round-servers");
    h.app.server_manager = Some(crate::address::AddressForm::manager_on(None));
    h.frame(Vec::new());
    both_ways(&mut h, "Server manager", 3);
    // What it shows with a choice: the key of SFTP, a new master password.
    let form = h.app.server_manager.as_mut().unwrap();
    (form.scheme, form.master) = (2, crate::vault_page::Change::New { first: String::new(), again: String::new() });
    h.frame(Vec::new());
    both_ways(&mut h, "Server manager, SFTP and a new master password", 10);
    assert!(h.app.server_manager.is_some(), "Server manager closed");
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
    let (shift, ctrl, alt, none) = (Modifiers::SHIFT, CTRL, Modifiers::ALT, Modifiers::NONE);
    let keys = [(Key::ShiftLeft, shift), (Key::ShiftRight, shift), (Key::ControlLeft, ctrl), (Key::ControlRight, ctrl), (Key::AltLeft, alt), (Key::AltRight, alt), (Key::SuperLeft, none), (Key::SuperRight, none)];
    for order in [Order::Linux, Order::Windows] {
        for (key, held) in keys {
            h.frame(modifier_events(key, held, true, order));
            assert_eq!(at(&h).0, Some(button), "{key:?} alone, {order:?}, took the keyboard from the button");
            // Something else before it is let go: Alt alone would light the menus.
            h.frame(vec![egui::Event::WindowFocused(true)]);
            h.frame(modifier_events(key, held, false, order));
            assert_eq!(at(&h).0, Some(button), "{key:?} let go, {order:?}, took the keyboard from the button");
        }
    }
    h.key(Key::Plus);
    assert_eq!(at(&h).0, None, "+ left the keyboard to the button");
}

/// Ctrl as the window gives it on Linux and Windows.
const CTRL: Modifiers = Modifiers { ctrl: true, ..Modifiers::COMMAND };

/// b.png in the viewer, the middle one of three, the keyboard to nothing, to the first button (Back
/// to the grid) or to the zoom slider, reached with Tab.
fn on_b(h: &mut Harness, stop: Stop) {
    h.app.close_viewer();
    h.app.activate(1);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    h.blur();
    h.frame(Vec::new());
    match stop {
        Stop::Nothing => {}
        Stop::Button => h.tab(false),
        Stop::Slider => {
            let most = controls(h).len();
            (0..most).any(|_| {
                h.tab(false);
                crate::zoom_bar::slider_focused(&h.ctx)
            });
            assert!(crate::zoom_bar::slider_focused(&h.ctx), "Tab did not reach the zoom slider");
        }
    }
    assert_eq!(at(h).0.is_some(), !matches!(stop, Stop::Nothing), "{stop:?}");
}

#[derive(Clone, Copy, Debug)]
enum Stop {
    Nothing,
    Button,
    Slider,
}

/// With a button of the bars, or the zoom slider, reached with Tab: Shift, Ctrl or Alt with Enter,
/// Space, the arrows, Home and End do what they do with nothing focused. They do not press the
/// button nor move the slider, whose keys are Tab, Enter, Space (← and →) alone.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn keys_with_a_modifier_are_the_viewers() {
    if own_folder("window_keys::round::keys_with_a_modifier_are_the_viewers") {
        return;
    }
    let mut h = on_grid("round-with-modifiers");
    let mut did = |stop, order, modifier, held, key| {
        on_b(&mut h, stop);
        h.frame(modifier_events(modifier, held, true, order));
        h.key_with(key, held);
        let focused = at(&h).0;
        h.frame(modifier_events(modifier, held, false, order));
        h.frame(Vec::new());
        (h.app.viewing, h.app.zoom, focused)
    };
    assert_eq!(did(Stop::Nothing, Order::Linux, Key::ShiftLeft, Modifiers::SHIFT, Key::Space).0, Some(2), "Shift + Space: the next file");
    let mut wrong = Vec::new();
    for order in [Order::Linux, Order::Windows] {
        for (modifier, held) in [(Key::ShiftLeft, Modifiers::SHIFT), (Key::ControlLeft, CTRL), (Key::AltLeft, Modifiers::ALT)] {
            for key in [Key::Enter, Key::Space, Key::ArrowLeft, Key::ArrowRight, Key::Home, Key::End] {
                let free = did(Stop::Nothing, order, modifier, held, key);
                for stop in [Stop::Button, Stop::Slider] {
                    let now = did(stop, order, modifier, held, key);
                    if now != free {
                        wrong.push(format!("{order:?}, {modifier:?} + {key:?}, {stop:?}: {now:?}, not {free:?}"));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Alone they stay the button's and the slider's.
    on_b(&mut h, Stop::Button);
    h.key(Key::Space);
    h.frame(Vec::new());
    assert_eq!(h.app.viewing, None, "Space did not press Back to the grid");
    on_b(&mut h, Stop::Slider);
    let zoom = h.app.zoom;
    h.key(Key::ArrowRight);
    h.frame(Vec::new());
    assert!(h.app.viewing == Some(1) && h.app.zoom != zoom, "→ did not move the zoom slider");
}

/// Alt pressed and let go alone, or F10, lights the bar of the menus, which takes the keys: the
/// button that had the keyboard is not lit too.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_menus_lit_take_the_keyboard_from_the_button() {
    if own_folder("window_keys::round::the_menus_lit_take_the_keyboard_from_the_button") {
        return;
    }
    let mut h = on_grid("round-menus-lit");
    for order in [Some(Order::Linux), Some(Order::Windows), None] {
        on_b(&mut h, Stop::Button);
        match order {
            Some(order) => [true, false].into_iter().for_each(|down| h.frame(modifier_events(Key::AltLeft, Modifiers::ALT, down, order))),
            None => h.key(Key::F10),
        }
        assert!(crate::menu::keys_ui::nav(&h.ctx).on, "{order:?}: the menus not lit");
        assert_eq!(at(&h).0, None, "{order:?}: the button still lit with the menus");
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(!crate::menu::keys_ui::nav(&h.ctx).on && h.app.viewing == Some(1), "{order:?}: Esc did not let the menus go");
    }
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
    let ctrl = |down| modifier_events(Key::ControlLeft, CTRL, down, Order::Linux);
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

/// Shift+Tab from the first control of the viewer goes to the last one, and from the second to the
/// first (the last one is also where it goes with nothing focused), whenever Shift is let go: in
/// the frame of Tab itself, or some frames later. egui moves the keyboard back a frame after
/// the press, and the menus asked then whether Shift was still down.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn shift_let_go_early_or_late() {
    if own_folder("window_keys::round::shift_let_go_early_or_late") {
        return;
    }
    let mut h = on_grid("round-let-go");
    h.app.activate(1);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    let all = controls(&h);
    let last = *all.last().unwrap();
    let shift = |down, order| modifier_events(Key::ShiftLeft, Modifiers::SHIFT, down, order);
    for (from, to) in [(all[0], last), (all[1], all[0])] {
        for order in [Order::Linux, Order::Windows] {
            for after in [None, Some(0), Some(1), Some(2), Some(5)] {
                h.ctx.memory_mut(|m| m.request_focus(from));
                h.frame(Vec::new());
                let mut events = shift(true, order);
                events.extend(tab_events(true));
                match after {
                    None => {
                        events.extend(shift(false, order));
                        h.frame(events);
                    }
                    Some(n) => {
                        h.frame(events);
                        (0..n).for_each(|_| h.frame(Vec::new()));
                        h.shift(false, order);
                    }
                }
                for frame in 0..5 {
                    h.frame(Vec::new());
                    assert_eq!(at(&h).0, Some(to), "from {from:?}, {order:?}, Shift let go {after:?} frames after Tab, {frame} frames later");
                }
            }
        }
    }
}
