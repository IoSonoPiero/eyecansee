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
        for id in ["edit-tools-grip", "edit-tools-detach", "edit-tools-attach"] {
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
    let before = palette(&h);
    assert!(before.width() > 50.0 && before.height() > 200.0, "{before:?}");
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
    let from = grip(&h).center();
    assert!(from.x < 100.0, "the grip on the left: {from:?}");
    drag(&mut h, from, pos2(640.0, 400.0));
    assert_eq!(drawn(&h), 0, "the drag of the attached grip");
    assert!(matches!(h.app.settings.edit_tools, ToolsPlace::Detached(_)), "{:?}", h.app.settings.edit_tools);
    assert!(palette(&h).contains(pos2(640.0, 400.0)), "the panel under the pointer: {:?}", palette(&h));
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
