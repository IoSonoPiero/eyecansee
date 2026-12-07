use eframe::egui::{self, Event, Id, Modifiers, PointerButton, Pos2, Rect, Vec2, pos2, vec2};

use super::super::Tool;
use super::super::defects::{click, editor, white};
use super::*;
use crate::audit_family_1::{Harness, own_folder};
use crate::edit::geom::Kind;

/// The saved place at the opening: kept inside the area; attached when its point is no number,
/// left of or above the area, or past its right or bottom edge (a smaller window).
#[test]
fn place_checked_at_the_opening() {
    let area = vec2(1000.0, 700.0);
    for kept in [[0.0, 0.0], [40.0, 24.0], [999.0, 699.0]] {
        assert_eq!(opened(ToolsPlace::Detached(kept), area), ToolsPlace::Detached(kept), "{kept:?}");
    }
    for wrong in [[f32::NAN, 10.0], [10.0, f32::INFINITY], [-1.0, 10.0], [10.0, -0.5], [1000.0, 10.0], [10.0, 700.0], [5000.0, 5000.0]] {
        assert_eq!(opened(ToolsPlace::Detached(wrong), area), ToolsPlace::Attached, "{wrong:?}");
    }
    assert_eq!(opened(ToolsPlace::Attached, area), ToolsPlace::Attached);
}

/// The saved place is checked once the panel is measured and has room; attached, at once. Too low
/// for the panel, or not measured yet, it waits: the place below a low editor is kept.
#[test]
fn place_checked_when_the_panel_has_room() {
    let (size, area, low) = (vec2(90.0, 406.0), vec2(1000.0, 700.0), vec2(1000.0, 220.0));
    let below = ToolsPlace::Detached([500.0, 300.0]);
    assert!(checked_now(below, size, area));
    assert!(!checked_now(below, size, low), "too low: the place kept");
    assert!(!checked_now(below, Vec2::ZERO, area), "not measured yet");
    assert!(checked_now(ToolsPlace::Attached, Vec2::ZERO, low));
}

/// The column always inside the area: moved in from every side, at the top left when it is
/// larger than the area.
#[test]
fn column_kept_inside() {
    let (size, area) = (vec2(90.0, 400.0), vec2(1000.0, 700.0));
    assert_eq!(inside(vec2(300.0, 100.0), size, area), vec2(300.0, 100.0));
    assert_eq!(inside(vec2(-50.0, -9.0), size, area), vec2(0.0, 0.0));
    assert_eq!(inside(vec2(990.0, 650.0), size, area), vec2(910.0, 300.0));
    assert_eq!(inside(vec2(300.0, 100.0), vec2(90.0, 900.0), area), vec2(300.0, 0.0));
}

/// The detached panel has room when it is no wider and no taller than the area, also exactly as
/// large; a size not known yet counts as room (Piero, 7/12: else it is shown attached).
#[test]
fn the_detached_panel_needs_room() {
    let size = vec2(90.0, 406.0);
    assert!(has_room(size, vec2(1000.0, 700.0)));
    assert!(has_room(size, size));
    assert!(!has_room(size, vec2(1000.0, 405.0)), "lower than the panel");
    assert!(!has_room(size, vec2(89.0, 700.0)), "narrower than the panel");
    assert!(has_room(Vec2::ZERO, vec2(300.0, 120.0)), "the panel not drawn yet");
}

/// The top of the column (Piero, 7/12 evening): with room the grip moves it and the button
/// detaches or attaches it; with no room the grip moves nothing, Detach is off, and the panel shown
/// attached has no button.
#[test]
fn the_top_of_the_column_with_and_without_room() {
    assert_eq!(header(false, false), (true, Some(Button::Detach)));
    assert_eq!(header(false, true), (false, Some(Button::NoRoom)));
    assert_eq!(header(true, false), (true, Some(Button::Attach)));
    assert_eq!(header(true, true), (false, None));
}

/// Let go within `SNAP` points of the left edge it attaches; further, it stays where it was let go.
#[test]
fn let_go_near_the_left_edge_attaches() {
    assert_eq!(dropped(vec2(0.0, 300.0)), ToolsPlace::Attached);
    assert_eq!(dropped(vec2(SNAP, 10.0)), ToolsPlace::Attached);
    assert_eq!(dropped(vec2(SNAP + 1.0, 10.0)), ToolsPlace::Detached([SNAP + 1.0, 10.0]));
    assert!(!near_edge(vec2(DETACHED_AT[0], DETACHED_AT[1])), "detached with its button, it stays detached when let go there");
}

/// The column holds every tool once, in three groups in the order of `TOOLS`, and the texts of its
/// grip and button are in both languages.
#[test]
fn groups_and_texts() {
    let groups: Vec<Vec<Tool>> = TOOLS.chunk_by(|a, b| group(a.0) == group(b.0)).map(|g| g.iter().map(|t| t.0).collect()).collect();
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[0], [Tool::Select, Tool::Marquee]);
    assert_eq!(groups[2], [Tool::Crop]);
    assert_eq!(groups.iter().map(Vec::len).sum::<usize>(), TOOLS.len());
    for ftl in [include_str!("../../../locales/en.ftl"), include_str!("../../../locales/it.ftl")] {
        for id in ["edit-tools-grip", "edit-tools-detach", "edit-tools-attach", "edit-tools-no-room"] {
            assert!(ftl.lines().any(|l| l.starts_with(&format!("{id} = "))), "{id}");
        }
    }
}

fn button(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// A drag of the left button from `from` to `to` in a few frames, let go there.
fn drag(h: &mut Harness, from: Pos2, to: Pos2) {
    h.frame(vec![Event::PointerMoved(from)]);
    h.frame(vec![button(from, true)]);
    for i in 1..=6 {
        h.frame(vec![Event::PointerMoved(from + (to - from) * i as f32 / 6.0)]);
    }
    h.frame(vec![button(to, false)]);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
}

/// The objects drawn, and no drag held by the canvas.
fn drawn(h: &Harness) -> usize {
    let w = h.app.editor.as_ref().unwrap();
    assert!(w.hold.is_none() && w.drag.is_none(), "the canvas holds a drag");
    w.doc.objects.len()
}

/// The detached column, as drawn in the last frame.
fn palette(h: &Harness) -> Rect {
    h.ctx.memory(|m| m.area_rect(Id::unique(PALETTE))).expect("the detached column")
}

/// The grip, as drawn in the last frame.
fn grip(h: &Harness) -> Rect {
    h.ctx.read_response(grip_id()).expect("the grip").rect
}

/// The settings as saved on the disk.
fn saved() -> crate::settings::Settings {
    crate::settings::Settings::load_from(&crate::settings::config_path("settings.json").unwrap())
}

/// #423: with the tools detached over the picture and Step numbers chosen, a click on the panel
/// out of its buttons, and a drag of its grip across the picture, draw nothing: the canvas under it
/// gets neither. The panel ends where it was let go. Then attached again, a click at the same
/// point of the window draws a number: the point was on the picture.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_detached_tools_never_draw_on_the_picture() {
    if own_folder("edit_page::column::tests::the_detached_tools_never_draw_on_the_picture") {
        return;
    }
    let mut h = Harness::new(&white("column-no-draw"));
    h.app.settings.edit_tools = ToolsPlace::Detached([500.0, 150.0]);
    editor(&mut h, "a.png", Tool::Draw(Kind::Step));
    h.frame(Vec::new());
    let before = whole(&h, "at its place");
    // Out of its buttons: the frame's margins, at the top left and the bottom.
    let spots = [before.min + vec2(3.0, 3.0), pos2(before.center().x, before.bottom() - 3.0)];
    for at in spots {
        click(&mut h, at);
        assert_eq!(drawn(&h), 0, "a click at {at:?} on the panel {before:?}");
    }
    let from = grip(&h).center();
    drag(&mut h, from, from + vec2(200.0, 120.0));
    assert_eq!(drawn(&h), 0, "the drag of the grip");
    let after = palette(&h);
    assert!((after.min - (before.min + vec2(200.0, 120.0))).length() < 1.0, "{before:?} dragged to {after:?}");
    let [x, y] = match h.app.settings.edit_tools {
        ToolsPlace::Detached(at) => at,
        other => panic!("{other:?}"),
    };
    assert!((x - 700.0).abs() < 1.0 && (y - 270.0).abs() < 1.0, "{x} {y}");
    assert_eq!(saved().edit_tools, h.app.settings.edit_tools, "the place saved once let go");
    // The control: the same point with the tools attached is on the picture.
    h.app.settings.edit_tools = ToolsPlace::Attached;
    h.frame(Vec::new());
    click(&mut h, spots[0]);
    assert_eq!(drawn(&h), 1, "a click at {:?} with the tools attached", spots[0]);
}

/// #423: the attached column dragged by its grip over the picture detaches there, drawing nothing;
/// dragged back to the left edge it attaches again; its button detaches it near the top left
/// corner, the other button attaches it. Every place is saved at once.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_grip_detaches_and_attaches_the_tools() {
    if own_folder("edit_page::column::tests::the_grip_detaches_and_attaches_the_tools") {
        return;
    }
    let mut h = Harness::new(&white("column-grip"));
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    h.frame(Vec::new());
    assert_eq!(h.app.settings.edit_tools, ToolsPlace::Attached);
    assert!(!h.app.editor.as_ref().unwrap().column.scrolls, "the column scrolls in a tall window: room for a bar");
    let estimate = h.app.editor.as_ref().unwrap().column.estimate;
    let from = grip(&h).center();
    assert!(from.x < 100.0, "the grip on the left: {from:?}");
    drag(&mut h, from, pos2(640.0, 400.0));
    assert_eq!(drawn(&h), 0, "the drag of the attached grip");
    assert!(matches!(h.app.settings.edit_tools, ToolsPlace::Detached(_)), "{:?}", h.app.settings.edit_tools);
    assert!(palette(&h).contains(pos2(640.0, 400.0)), "the panel under the pointer: {:?}", palette(&h));
    assert!((palette(&h).size() - estimate).length() < 1.0, "the panel {:?}, worked out from the column {estimate:?}", palette(&h));
    assert_eq!(saved().edit_tools, h.app.settings.edit_tools);
    let from = grip(&h).center();
    drag(&mut h, from, pos2(12.0, 300.0));
    assert_eq!((h.app.settings.edit_tools, saved().edit_tools), (ToolsPlace::Attached, ToolsPlace::Attached), "let go at the left edge");
    assert_eq!(drawn(&h), 0);
    // The button after the grip: detach, then attach.
    let g = grip(&h);
    click(&mut h, pos2(g.right() + 16.0, g.center().y));
    assert_eq!((h.app.settings.edit_tools, saved().edit_tools), (ToolsPlace::Detached(DETACHED_AT), ToolsPlace::Detached(DETACHED_AT)));
    h.frame(Vec::new());
    let g = grip(&h);
    click(&mut h, pos2(g.right() + 16.0, g.center().y));
    assert_eq!((h.app.settings.edit_tools, saved().edit_tools), (ToolsPlace::Attached, ToolsPlace::Attached));
    assert_eq!(drawn(&h), 0);
}

/// The square buttons of the attached column wholly in sight in the last frame (under the grip,
/// as far right as the button after it), with their place.
fn column_buttons(h: &Harness) -> Vec<(Id, Rect)> {
    let g = grip(h);
    let (below, right) = (g.bottom(), g.right() + 40.0);
    h.ctx.viewport(|v| {
        let all = v.prev_pass.widgets.layers().flat_map(|(_, ws)| ws.iter());
        all.filter(|w| w.sense.senses_click() && w.rect.width() < 40.0 && w.rect.height() > 20.0 && w.rect.center().x < right && w.rect.top() > below && w.interact_rect.height() >= w.rect.height() - 0.5).map(|w| (w.id, w.rect)).collect()
    })
}

/// #423: in a window too low for the column not every button is in sight, and the wheel over the
/// column brings in the others: nothing is cut. 16 tools, two quarter turns, Resize, Filters.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_low_window_scrolls_the_tools() {
    if own_folder("edit_page::column::tests::a_low_window_scrolls_the_tools") {
        return;
    }
    let mut h = Harness::new(&white("column-low"));
    h.size = vec2(1000.0, 320.0);
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    h.frame(Vec::new());
    let first = column_buttons(&h);
    assert!(first.len() < 20, "all in sight in a low window: {first:?}");
    bar_beside_the_buttons(&mut h);
    let over = grip(&h).center() + vec2(0.0, 60.0);
    h.frame(vec![Event::PointerMoved(over)]);
    let mut seen: Vec<Id> = first.iter().map(|b| b.0).collect();
    // A little at a time, so every row comes wholly in sight once.
    for _ in 0..12 {
        let wheel = Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, -40.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE };
        h.frame(vec![wheel]);
        for _ in 0..10 {
            h.frame(Vec::new());
        }
        seen.extend(column_buttons(&h).iter().map(|b| b.0));
    }
    seen.sort_unstable_by_key(|id| id.value());
    seen.dedup();
    assert!(seen.len() >= 20, "{} buttons in sight, before and while the wheel turns", seen.len());
}

/// The picture's area as drawn in the last frame: the canvas takes all of it.
fn stage(h: &Harness) -> Rect {
    h.ctx.viewport(|v| {
        let all = v.prev_pass.widgets.layers().flat_map(|(_, ws)| ws.iter());
        all.filter(|w| w.sense.senses_click() && w.sense.senses_drag()).map(|w| w.rect).max_by(|a, b| a.area().total_cmp(&b.area())).expect("the canvas")
    })
}

/// The detached panel drawn in the last frame (its grip in it), inside the picture's area, with its
/// 20 buttons wholly in sight in it: no scroll bar, nothing cut (P20, P21). Its rectangle.
fn whole(h: &Harness, place: &str) -> Rect {
    let (p, area) = (palette(h), stage(h));
    assert!(p.contains_rect(grip(h)), "{place}: the panel {p:?} not drawn, the grip at {:?}", grip(h));
    assert!(area.expand(0.5).contains_rect(p), "{place}: the panel {p:?} out of the editor {area:?}");
    let inside = column_buttons(h).into_iter().filter(|b| p.contains_rect(b.1)).count();
    assert_eq!(inside, 20, "{place}: buttons wholly in sight in the panel {p:?}");
    p
}

/// The column shown attached on the left in the last frame.
fn attached(h: &Harness, what: &str) {
    assert!(grip(h).left() < MARGIN + 4.0, "{what}: the grip at {:?}, not on the left", grip(h));
}

/// The scroll bar of the attached column, once it has come in: a strip of its own right of every
/// button of the column, none of them under it (P20).
fn bar_beside_the_buttons(h: &mut Harness) {
    for _ in 0..20 {
        h.frame(Vec::new());
    }
    let bars: Vec<Rect> = h.ctx.viewport(|v| {
        let all = v.prev_pass.widgets.layers().flat_map(|(_, ws)| ws.iter());
        all.filter(|w| w.sense.senses_drag() && w.rect.width() <= 12.0 && w.rect.height() > 50.0 && w.rect.left() < 200.0).map(|w| w.rect).collect()
    });
    assert_eq!(bars.len(), 1, "the column's scroll bar: {bars:?}");
    let buttons = column_buttons(h);
    assert!(!buttons.is_empty());
    for (_, b) in buttons {
        assert!(b.right() <= bars[0].left() + 0.5, "a button {b:?} under the bar {:?}", bars[0]);
    }
}

/// #423 (P20 step 4): the detached panel at the top left, in the middle and dragged into the
/// bottom right corner shows its 20 buttons whole, inside the editor.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_detached_tools_are_whole_wherever_they_are() {
    if own_folder("edit_page::column::tests::the_detached_tools_are_whole_wherever_they_are") {
        return;
    }
    let mut h = Harness::new(&white("column-whole"));
    h.app.settings.edit_tools = ToolsPlace::Detached([SNAP + 8.0, 0.0]);
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    h.frame(Vec::new());
    let top = whole(&h, "top left");
    assert!((top.min - stage(&h).min).length() < SNAP + 10.0, "{top:?}");
    h.app.settings.edit_tools = ToolsPlace::Detached([500.0, 150.0]);
    h.frame(Vec::new());
    h.frame(Vec::new());
    whole(&h, "middle");
    let from = grip(&h).center();
    let to = h.size.to_pos2() - vec2(2.0, 2.0);
    drag(&mut h, from, to);
    let corner = whole(&h, "bottom right");
    assert!((corner.max - stage(&h).max).length() < 1.0, "{corner:?} not in the corner of {:?}", stage(&h));
}

/// #423 (P21 step 14): the panel in the bottom right corner, the window made low: shown attached on
/// the left, where it scrolls with its bar beside the buttons, the place saved unchanged; the
/// window tall again: the panel back where it was, as large as before, whole.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_detached_tools_come_back_in_a_tall_window() {
    if own_folder("edit_page::column::tests::the_detached_tools_come_back_in_a_tall_window") {
        return;
    }
    let mut h = Harness::new(&white("column-low-tall"));
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    h.frame(Vec::new());
    let from = grip(&h).center();
    let to = h.size.to_pos2() - vec2(2.0, 2.0);
    drag(&mut h, from, to);
    let before = whole(&h, "bottom right");
    let place = h.app.settings.edit_tools;
    assert!(matches!(place, ToolsPlace::Detached(_)), "{place:?}");
    h.size = vec2(1280.0, 320.0);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    attached(&h, "in a low window");
    assert_eq!((h.app.settings.edit_tools, saved().edit_tools), (place, place), "the place kept");
    bar_beside_the_buttons(&mut h);
    h.size = vec2(1280.0, 800.0);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let after = whole(&h, "tall again");
    assert!((after.min - before.min).length() < 1.0 && (after.size() - before.size()).length() < 1.0, "{before:?} came back as {after:?}");
    assert_eq!((h.app.settings.edit_tools, saved().edit_tools), (place, place));
}

/// #423: the editor opened in a window too low for the detached panel, never drawn before: the
/// column attached, the place saved kept; its grip moves nothing there. Its button attaches it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_low_editor_opens_with_the_detached_tools_attached() {
    if own_folder("edit_page::column::tests::a_low_editor_opens_with_the_detached_tools_attached") {
        return;
    }
    let mut h = Harness::new(&white("column-low-open"));
    h.size = vec2(1000.0, 320.0);
    let place = ToolsPlace::Detached([300.0, 20.0]);
    h.app.settings.edit_tools = place;
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    attached(&h, "opened low");
    assert_eq!(h.app.settings.edit_tools, place);
    let from = grip(&h).center();
    drag(&mut h, from, pos2(600.0, 150.0));
    attached(&h, "after a drag of the grip");
    assert_eq!(h.app.settings.edit_tools, place, "the grip moved the place");
    assert_eq!(drawn(&h), 0);
    // Piero, 7/12 evening: no Attach button until there is room, and the grip not pointed out.
    assert_eq!(small_button(&h), None, "a button after the grip with no room for the panel");
    let g = grip(&h);
    click(&mut h, pos2(g.right() + 16.0, g.center().y));
    assert_eq!(h.app.settings.edit_tools, place, "a click after the grip changed the place");
    assert!(!grip_hinted(&h), "the grip invites a drag that moves nothing");
    h.size = vec2(1280.0, 800.0);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    assert_eq!(small_button(&h), Some(true), "the Attach button back with the room");
    assert!(grip_hinted(&h));
    let g = grip(&h);
    click(&mut h, pos2(g.right() + 16.0, g.center().y));
    assert_eq!((h.app.settings.edit_tools, saved().edit_tools), (ToolsPlace::Attached, ToolsPlace::Attached));
}

/// The button after the grip, as drawn in the last frame: whether it is on; none when there is
/// none.
fn small_button(h: &Harness) -> Option<bool> {
    let g = grip(h);
    let at = pos2(g.right() + 16.0, g.center().y);
    h.ctx.viewport(|v| {
        let all = v.prev_pass.widgets.layers().flat_map(|(_, ws)| ws.iter());
        let mut found = all.filter(|w| w.sense.senses_click() && w.rect.width() < 40.0 && w.rect.contains(at));
        found.next().map(|w| w.enabled)
    })
}

/// The grip senses a drag in the last frame, so it shows its hint and the hand.
fn grip_hinted(h: &Harness) -> bool {
    h.ctx.read_response(grip_id()).is_some_and(|r| r.sense.senses_drag())
}

/// #423 (Piero, 7/12 evening): the column attached in a window too low for the detached panel,
/// the panel never drawn: Detach is off (its hint says why), a click on it and a drag of the grip
/// save nothing; the window tall again, Detach works.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn no_room_to_detach_in_a_low_window() {
    if own_folder("edit_page::column::tests::no_room_to_detach_in_a_low_window") {
        return;
    }
    let mut h = Harness::new(&white("column-no-room"));
    h.size = vec2(1000.0, 320.0);
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    attached(&h, "opened low");
    assert_eq!(small_button(&h), Some(false), "Detach on with no room for the panel");
    assert!(!grip_hinted(&h));
    let g = grip(&h);
    click(&mut h, pos2(g.right() + 16.0, g.center().y));
    let from = grip(&h).center();
    drag(&mut h, from, pos2(600.0, 150.0));
    attached(&h, "after a click on Detach and a drag of the grip");
    assert_eq!(h.app.settings.edit_tools, ToolsPlace::Attached);
    let file = crate::settings::config_path("settings.json").unwrap();
    assert!(!file.exists() || saved().edit_tools == ToolsPlace::Attached, "a place saved with no room");
    assert_eq!(drawn(&h), 0);
    h.size = vec2(1280.0, 800.0);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    assert_eq!(small_button(&h), Some(true));
    let g = grip(&h);
    click(&mut h, pos2(g.right() + 16.0, g.center().y));
    assert_eq!((h.app.settings.edit_tools, saved().edit_tools), (ToolsPlace::Detached(DETACHED_AT), ToolsPlace::Detached(DETACHED_AT)));
}

/// #423 (Piero, 7/12, 17:29: the place saved does not change): the editor closed with the panel in
/// the bottom right corner and opened again in a window too low for it, its place below the
/// picture's area there: the column attached, the place kept; the window tall again: the panel
/// back at its place, whole. The same opened for the first time in a low window. In a tall window a
/// place out of the editor still attaches the column (BS1).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_low_editor_keeps_a_place_below_it() {
    if own_folder("edit_page::column::tests::a_low_editor_keeps_a_place_below_it") {
        return;
    }
    let mut h = Harness::new(&white("column-low-reopen"));
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    h.frame(Vec::new());
    let from = grip(&h).center();
    let to = h.size.to_pos2() - vec2(2.0, 2.0);
    drag(&mut h, from, to);
    let before = whole(&h, "bottom right");
    let place = h.app.settings.edit_tools;
    h.app.editor = None;
    h.frame(Vec::new());
    h.size = vec2(1280.0, 320.0);
    h.frame(Vec::new());
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let ToolsPlace::Detached([_, y]) = place else { panic!("{place:?}") };
    assert!(y > stage(&h).height(), "the place {place:?} not below the low editor {:?}", stage(&h));
    attached(&h, "opened again in a low window");
    assert_eq!((h.app.settings.edit_tools, saved().edit_tools), (place, place), "the place kept");
    h.size = vec2(1280.0, 800.0);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let after = whole(&h, "tall again");
    assert!((after.min - before.min).length() < 1.0, "{before:?} came back at {after:?}");
    assert_eq!((h.app.settings.edit_tools, saved().edit_tools), (place, place));
    // Opened for the first time in a low window, the panel never measured.
    let mut h = Harness::new(&white("column-low-first"));
    h.size = vec2(1280.0, 320.0);
    h.app.settings.edit_tools = place;
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    attached(&h, "opened low for the first time");
    assert_eq!(h.app.settings.edit_tools, place, "the place kept, never measured");
    h.size = vec2(1280.0, 800.0);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let first = whole(&h, "tall, after a first opening low");
    assert!((first.min - before.min).length() < 1.0, "{before:?} came at {first:?}");
    // BS1 still: in a window with room, a place out of the editor attaches the column.
    let mut h = Harness::new(&white("column-out-tall"));
    h.app.settings.edit_tools = ToolsPlace::Detached([1190.0, 900.0]);
    editor(&mut h, "a.png", Tool::Draw(Kind::Arrow));
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    attached(&h, "a place out of a tall editor");
    assert_eq!(h.app.settings.edit_tools, ToolsPlace::Attached);
}
