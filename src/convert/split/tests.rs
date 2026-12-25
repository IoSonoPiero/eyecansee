use egui::accesskit::{ActionRequest, Role, TreeId};
use egui::{Event, Modifiers, PointerButton, Pos2};

use super::*;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::convert::panel::tests::{made, opened, page, preview, still};
use crate::encode::Format;

/// The two images as drawn: where each goes, the part of it, and where it is seen (its clip).
fn images(h: &Harness) -> Vec<(Rect, Rect, Rect)> {
    let ground = preview(h);
    let quads = h.shapes.iter().zip(&h.shapes_clip).filter_map(|(s, clip)| match s {
        egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() && m.vertices.len() == 4 => {
            let points = |f: fn(&egui::epaint::Vertex) -> Pos2| Rect::from_points(&m.vertices.iter().map(f).collect::<Vec<_>>());
            Some((points(|v| v.pos), points(|v| v.uv), *clip))
        }
        _ => None,
    });
    quads.filter(|(at, ..)| ground.expand(1.0).contains_rect(*at) && at.width() > 1.0).collect()
}

/// The handle of the line: its middle, and the width of its edge.
fn handle(h: &Harness) -> Option<(Pos2, f32)> {
    h.shapes.iter().find_map(|s| if let egui::Shape::Circle(c) = s { (c.radius == measures::HANDLE).then_some((c.center, c.stroke.width)) } else { None })
}

fn button(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// The mouse from `from` to `to` with the button held.
fn drag(h: &mut Harness, from: Pos2, to: Pos2) {
    h.frame(vec![Event::PointerMoved(from)]);
    h.frame(vec![button(from, true)]);
    for i in 1..=4 {
        h.frame(vec![Event::PointerMoved(from + (to - from) * (i as f32 / 4.0))]);
    }
    h.frame(vec![button(to, false)]);
    h.frame(Vec::new());
}

/// At the left of the line the original, at its right the new file, each up to the line, the same
/// spot of both in the same place; an icon, reduced, is drawn as large as the original.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_two_images_meet_at_the_line() {
    if own_folder("convert::split::tests::the_two_images_meet_at_the_line") {
        return;
    }
    let mut h = opened("split-meet", (1200.0, 800.0), "en");
    for (format, split) in [(Format::Jpeg, 0.5), (Format::Ico, 0.5), (Format::Png, 0.25), (Format::Png, 0.0), (Format::Png, 1.0)] {
        page(&mut h).choose(format);
        page(&mut h).split = split;
        made(&mut h);
        let both = images(&h);
        assert_eq!(both.len(), 2, "{format:?}: {both:?}");
        let ((left, left_uv, left_clip), (right, right_uv, right_clip)) = (both[0], both[1]);
        assert!((left, left_uv) == (right, right_uv), "{format:?}: {both:?}");
        let (at, _) = handle(&h).unwrap();
        assert!((at.x - (left.left() + split * left.width())).abs() <= 0.5, "{format:?} {split}: {at:?} on {left:?}");
        assert!((left_clip.right() - at.x).abs() < 0.01 && (right_clip.left() - at.x).abs() < 0.01, "{format:?} {split}: {left_clip:?} {right_clip:?} at {at:?}");
        assert!((left.width() / left.height() - 1.5).abs() < 0.01 && left.width() > 700.0, "{format:?}: {left:?}");
    }
    let w = page(&mut h);
    let (Some(Ok((_, original, _))), Some(Ok((_, Some(new))))) = (&w.original, &w.result) else { panic!("an image missing") };
    assert_ne!(original.id(), new.id(), "the same picture twice");
}

/// The mouse moves the line by its handle and by any point of it, never past the picture; a double
/// click puts it back in the middle; the picture itself does not move the line.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_mouse_moves_the_line() {
    if own_folder("convert::split::tests::the_mouse_moves_the_line") {
        return;
    }
    let mut h = opened("split-mouse", (1200.0, 800.0), "en");
    let photo = images(&h)[0].0;
    let (at, _) = handle(&h).unwrap();
    drag(&mut h, at, at - vec2(photo.width() / 4.0, 90.0));
    assert!((page(&mut h).split - 0.25).abs() < 0.01, "by the handle: {}", page(&mut h).split);
    // By the line, near its top.
    let top = pos2(handle(&h).unwrap().0.x + 3.0, photo.top() + 50.0);
    drag(&mut h, top, pos2(photo.left() + 0.75 * photo.width(), top.y));
    assert!((page(&mut h).split - 0.75).abs() < 0.01, "by the line: {}", page(&mut h).split);
    let at = handle(&h).unwrap().0;
    drag(&mut h, at, pos2(1190.0, at.y));
    assert_eq!(page(&mut h).split, 1.0, "past the picture");
    let at = handle(&h).unwrap().0;
    for pressed in [true, false, true, false] {
        h.frame(vec![Event::PointerMoved(at), button(at, pressed)]);
    }
    h.frame(Vec::new());
    assert_eq!(page(&mut h).split, 0.5, "a double click");
    drag(&mut h, photo.min + vec2(100.0, 200.0), photo.min + vec2(200.0, 200.0));
    assert_eq!(page(&mut h).split, 0.5, "the picture dragged");
}

/// The keyboard on the line: ← and → by 2%, by 10% with Shift, Home and End to the edges, with its
/// ring seen; nothing else moves, not the photo of the viewer under the page, and ↑ and ↓ leave the
/// keyboard there. Without it the same keys do not move the line.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_keyboard_moves_the_line() {
    if own_folder("convert::split::tests::the_keyboard_moves_the_line") {
        return;
    }
    let mut h = Harness::new(&folder("split-keys", &["a.png", "b.png", "c.png"]));
    h.keep_painted = true;
    h.app.activate(1);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    let b = h.app.files()[1].path.clone();
    h.app.open_convert(Some(b));
    made(&mut h);
    let rest = |h: &mut Harness| (h.app.viewing, page(h).options, page(h).name.clone(), page(h).actual, page(h).pan);
    let before = rest(&mut h);
    assert_eq!(handle(&h).unwrap().1, 1.0, "the ring without the keyboard");
    h.blur();
    // The last stop of Tab.
    h.key_with(Key::Tab, Modifiers::SHIFT);
    still(&mut h);
    assert_eq!(handle(&h).unwrap().1, 3.0, "no ring");
    let on = h.ctx.memory(|m| m.focused());
    let keys = [(Key::ArrowRight, false, 0.52), (Key::ArrowRight, false, 0.54), (Key::ArrowLeft, false, 0.52), (Key::ArrowLeft, true, 0.42), (Key::ArrowRight, true, 0.52), (Key::ArrowUp, false, 0.52), (Key::ArrowDown, false, 0.52), (Key::End, false, 1.0), (Key::ArrowRight, false, 1.0), (Key::Home, false, 0.0), (Key::ArrowRight, false, 0.02)];
    for (key, shift, to) in keys {
        h.key_with(key, if shift { Modifiers::SHIFT } else { Modifiers::NONE });
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!((page(&mut h).split - to).abs() < 1e-4, "{key:?} {shift}: {} for {to}", page(&mut h).split);
        assert_eq!(h.ctx.memory(|m| m.focused()), on, "{key:?} took the keyboard elsewhere");
        assert_eq!(rest(&mut h), before, "{key:?} moved something else");
    }
    // Esc closes the page from there too.
    h.blur();
    h.frame(Vec::new());
    h.key(Key::Home);
    h.key(Key::End);
    assert!((page(&mut h).split - 0.02).abs() < 1e-4, "moved without the keyboard: {}", page(&mut h).split);
    h.key_with(Key::Tab, Modifiers::SHIFT);
    h.key(Key::Escape);
    assert!(h.app.convert.is_none() && h.app.viewing == Some(1), "Esc on the line");
}

/// A screen reader is told the line as a slider from 0 to 100 with its name, and moves it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_screen_reader_has_the_line() {
    if own_folder("convert::split::tests::a_screen_reader_has_the_line") {
        return;
    }
    let mut h = opened("split-reader", (1200.0, 800.0), "it");
    h.ctx.enable_accesskit();
    let name = "Linea di confronto: a sinistra l'originale, a destra l'immagine convertita. Trascinala, o usa i tasti freccia.";
    let line = |h: &mut Harness| h.nodes().into_iter().find(|n| n.label() == Some(name)).expect("the line not told");
    let told = line(&mut h);
    assert_eq!((told.role(), told.numeric_value(), told.min_numeric_value(), told.max_numeric_value()), (Role::Slider, Some(50.0), Some(0.0), Some(100.0)));
    h.blur();
    h.key_with(Key::Tab, Modifiers::SHIFT);
    h.frame(Vec::new());
    let id = h.ctx.memory(|m| m.focused()).expect("the line has the keyboard").accesskit_id();
    let ask = |action, data| vec![Event::AccessKitActionRequest(ActionRequest { action, target_tree: TreeId::ROOT, target_node: id, data })];
    h.frame(ask(Action::SetValue, Some(ActionData::NumericValue(30.0))));
    assert_eq!(line(&mut h).numeric_value(), Some(30.0));
    h.frame(ask(Action::Increment, None));
    assert_eq!(line(&mut h).numeric_value(), Some(32.0));
    h.frame(ask(Action::Decrement, None));
    assert_eq!(line(&mut h).numeric_value(), Some(30.0));
}

/// At 100% a pixel of the image is one of the screen, and the picture dragged moves both images
/// together under the line, which stays.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn at_full_size_both_images_move_under_the_line() {
    if own_folder("convert::split::tests::at_full_size_both_images_move_under_the_line") {
        return;
    }
    let mut h = opened("split-full", (1000.0, 500.0), "en");
    let fitted = handle(&h).unwrap().0;
    page(&mut h).actual = true;
    still(&mut h);
    let view = preview(&h);
    let (at, uv, _) = images(&h)[0];
    assert!((at.width() - uv.width() * 900.0).abs() < 1.0 && at.width() <= view.width() + 1.0, "{at:?} {uv:?}");
    let line = handle(&h).unwrap().0;
    assert_eq!(line.x, fitted.x);
    let from = view.min + vec2(60.0, 120.0);
    drag(&mut h, from, from - vec2(50.0, 30.0));
    let both = images(&h);
    assert_eq!((both[0].0, both[0].1), (both[1].0, both[1].1));
    assert!((both[0].1.left() - uv.left() - 50.0 / 900.0).abs() < 0.01, "moved from {uv:?} to {:?}", both[0].1);
    assert_eq!((handle(&h).unwrap().0, page(&mut h).split), (line, 0.5), "the line moved");
    // Fitted, nothing to drag.
    page(&mut h).actual = false;
    let pan = page(&mut h).pan;
    drag(&mut h, from, from - vec2(50.0, 30.0));
    assert_eq!(page(&mut h).pan, pan);
}

/// At 100% the picture dragged stops where the button is let go, also when its last move comes in one
/// frame with that and the pointer goes on: that move was lost.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn dragged_to_where_it_is_let_go_in_a_slow_frame() {
    if own_folder("convert::split::tests::dragged_to_where_it_is_let_go_in_a_slow_frame") {
        return;
    }
    let mut h = opened("split-slow", (1000.0, 500.0), "en");
    page(&mut h).actual = true;
    still(&mut h);
    let from = preview(&h).min + vec2(60.0, 120.0);
    let (start, to) = (page(&mut h).pan, from - vec2(50.0, 30.0));
    let [quick, slow] = [true, false].map(|apart| {
        page(&mut h).pan = start;
        for e in [Event::PointerMoved(from), button(from, true), Event::PointerMoved(from.lerp(to, 0.4))] {
            h.frame(vec![e]);
        }
        let last = vec![Event::PointerMoved(to), button(to, false), Event::PointerMoved(from)];
        match apart {
            true => last.into_iter().for_each(|e| h.frame(vec![e])),
            false => h.frame(last),
        }
        h.frame(Vec::new());
        page(&mut h).pan
    });
    assert!((quick - start - vec2(50.0, 30.0)).length() < 0.1, "a frame for each event: from {start:?} to {quick:?}");
    assert!((slow - quick).length() < 0.1, "in a slow frame to {slow:?}, not {quick:?}");
}

/// Of a format without a preview, and of a file that cannot be made, the original whole, without the
/// line; the first says that it can be saved all the same.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn no_line_without_the_new_image() {
    if own_folder("convert::split::tests::no_line_without_the_new_image") {
        return;
    }
    for (width, lang) in [(1200.0, "it"), (675.0, "en"), (675.0, "it")] {
        let mut h = opened(&format!("split-none-{width}-{lang}"), (width, 800.0), lang);
        let (view, photo) = (preview(&h), images(&h)[0].0);
        let t = |h: &Harness, id: &str| h.app.i18n.t(id);
        let whole = |h: &Harness| {
            let one = images(h);
            assert!(one.len() == 1 && one[0].0 == photo && one[0].2.contains_rect(photo), "{one:?}");
            assert!(handle(h).is_none() && preview(h) == view);
            assert!(h.visible(&t(h, "convert-original")) && !h.painted.iter().any(|(s, _)| *s == t(h, "convert-result") && view.contains(h.painted[0].1.min)));
        };
        if let Some(Ok((_, shown))) = &mut page(&mut h).result {
            *shown = None;
        }
        still(&mut h);
        whole(&h);
        let note = t(&h, "convert-no-preview");
        let at = h.painted.iter().find(|(s, _)| *s == note).expect("the note").1;
        assert!(h.visible(&note) && view.contains_rect(at), "{at:?} in {view:?}");
        let first = h.painted.iter().find(|(s, r)| *s == t(&h, "convert-original") && r.top() < view.bottom()).unwrap().1;
        assert!(!at.intersects(first), "{at:?} over {first:?}");
        // Save is on.
        assert!(page(&mut h).result_ready());
        page(&mut h).result = Some(Err("made-up".into()));
        still(&mut h);
        whole(&h);
        assert!(h.visible(&t(&h, "convert-error-other")) || h.painted.iter().any(|(s, _)| s.contains("made-up")), "{:?}", h.painted);
    }
}

/// While the new file is made again its name says so, beside the other or under it, and the first
/// name does not move, down to the narrowest window.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_names_while_working() {
    if own_folder("convert::split::tests::the_names_while_working") {
        return;
    }
    for (width, lang) in [(1200.0, "en"), (675.0, "en"), (675.0, "it")] {
        let mut h = opened(&format!("split-busy-{width}-{lang}"), (width, 800.0), lang);
        let view = preview(&h);
        let (original, working) = (h.app.i18n.t("convert-original"), h.app.i18n.t("convert-working"));
        let of = |h: &Harness, text: &str| h.painted.iter().find(|(s, r)| s.ends_with(text) && view.contains_rect(*r)).map(|(_, r)| *r);
        let first = of(&h, &original).expect("the name of the original");
        assert!(of(&h, &working).is_none());
        page(&mut h).grabbing = true;
        still(&mut h);
        let second = of(&h, &working).expect("the sign of the work");
        assert_eq!(of(&h, &original), Some(first), "{width} {lang}");
        assert!(!second.intersects(first), "{width} {lang}: {second:?} over {first:?}");
        assert_eq!(images(&h).len(), 2, "the images stay");
    }
}

/// An icon is seen whole: the handle is under it, the names in the corners of the preview.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_small_picture_is_not_hidden() {
    if own_folder("convert::split::tests::a_small_picture_is_not_hidden") {
        return;
    }
    let mut h = Harness::new(&folder("split-small", &["a.png"]));
    h.keep_painted = true;
    let a = h.app.files()[0].path.clone();
    h.app.open_convert(Some(a));
    made(&mut h);
    let (view, icon) = (preview(&h), images(&h)[0].0);
    assert_eq!(icon.size(), vec2(8.0, 6.0));
    let at = handle(&h).unwrap().0;
    assert!(at.y - measures::HANDLE > icon.bottom() && view.contains(at), "{at:?} over {icon:?}");
    assert!(!h.painted.iter().any(|(_, r)| r.expand(8.0).intersects(icon)), "{:?}", h.painted);
    drag(&mut h, at, at + vec2(40.0, 0.0));
    assert_eq!(page(&mut h).split, 1.0);
}

/// A long error, of a file that could not be written: in its box over the foot of the preview, whole
/// (scrolled, in a window too low for it), under the names, and nothing moves.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_long_error_is_read_whole() {
    if own_folder("convert::split::tests::a_long_error_is_read_whole") {
        return;
    }
    let error = format!("The made-up file could not be written: {}the made-up end.", "a made-up reason, long as those of a server; ".repeat(9));
    for size in [(2560.0, 1408.0), (1200.0, 800.0), (675.0, 800.0), (675.0, 420.0)] {
        let mut h = opened(&format!("split-error-{}-{}", size.0, size.1), size, "en");
        let (view, both) = (preview(&h), images(&h));
        page(&mut h).error = Some(error.clone());
        still(&mut h);
        assert_eq!((preview(&h), images(&h).len(), images(&h)[0].0), (view, 2, both[0].0), "{size:?}: moved");
        // The text is laid out in one or more labels: from the first line to the last.
        let box_of = |h: &Harness| h.painted.iter().zip(&h.painted_clip).filter(|((t, _), _)| t.contains("made-up")).map(|((_, r), c)| (*r, *c)).reduce(|a, b| (a.0.union(b.0), a.1.intersect(b.1))).expect("the error");
        let (text, clip) = box_of(&h);
        assert!(view.contains_rect(clip.intersect(text)) && text.left() >= clip.left() && text.right() <= clip.right() + 0.5, "{size:?}: {text:?} in {clip:?} of {view:?}");
        assert!(text.top() >= clip.top() - 0.5, "{size:?}: its start");
        if size.1 >= 800.0 {
            assert!(text.bottom() <= clip.bottom() + 0.5, "{size:?}: {text:?} in {clip:?}");
            let name = h.painted.iter().find(|(s, r)| s == "Original" && r.top() < view.center().y).expect("the name").1;
            assert!(!name.intersects(text), "{size:?}: {name:?} over {text:?}");
        }
        h.frame(vec![Event::PointerMoved(clip.intersect(text).center())]);
        for _ in 0..40 {
            h.frame(vec![Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -40.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE }]);
        }
        still(&mut h);
        let (text, clip) = box_of(&h);
        assert!(text.bottom() <= clip.bottom() + 0.5, "{size:?}: its end is never seen, {text:?} in {clip:?}");
    }
}
