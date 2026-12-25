//! The same with the mouse: a click, a drag and the wheel with Ctrl, Shift or Alt do the same when
//! all of it comes in one frame that took long. The button's and the wheel's own events say what
//! was held; a pointer moved says nothing, and what was held is in the events before it.

use eframe::egui::{Event, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, vec2};

use super::super::{panorama, showing};
use super::{CTRL, NONE, SHIFT, check, first, grid, no_video, on_video};
use crate::audit_family_1::{Harness, PLAYER_SECS, folder, own_folder};
use crate::drag::tests::{cells, drag_to, marked};

const ALT: Modifiers = Modifiers::ALT;

fn button(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers }
}

fn held(modifiers: Modifiers) -> Event {
    Event::ModifiersChanged(modifiers)
}

/// The frames of `slow`, each event in one of its own: the program keeps up.
fn quick(slow: Vec<Vec<Event>>) -> Vec<Vec<Event>> {
    slow.into_iter().flatten().map(|e| vec![e]).collect()
}

/// A click at `at` with `m` held, up again before the slow frame ends.
fn click(at: Pos2, m: Modifiers) -> Vec<Vec<Event>> {
    vec![vec![Event::PointerMoved(at)], vec![held(m), button(at, true, m), button(at, false, m), held(NONE)]]
}

/// A click at `at` alone, and `m` down before the slow frame ends.
fn click_then(at: Pos2, m: Modifiers) -> Vec<Vec<Event>> {
    vec![vec![Event::PointerMoved(at)], vec![button(at, true, NONE), button(at, false, NONE), held(m)], vec![held(NONE)]]
}

/// A click on a picture of the grid: alone it takes the marks away, with Ctrl it adds the picture,
/// with Shift it marks up to there.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn click_in_the_grid() {
    if own_folder("viewer_keys_tests::slow_frame::mouse::click_in_the_grid") {
        return;
    }
    let mut h = grid("slow-click");
    let at = cells(&h)[2].center();
    // The picture selected, and how many are marked.
    let cases = vec![
        ("Ctrl + click".to_string(), quick(click(at, CTRL)), (2, 2)),
        ("Ctrl + click, Ctrl up before the slow frame ends".to_string(), click(at, CTRL), (2, 2)),
        ("Shift + click".to_string(), quick(click(at, SHIFT)), (2, 3)),
        ("Shift + click, Shift up before the slow frame ends".to_string(), click(at, SHIFT), (2, 3)),
        ("click, then Ctrl down before the slow frame ends".to_string(), click_then(at, CTRL), (2, 0)),
        ("click, then Shift down before the slow frame ends".to_string(), click_then(at, SHIFT), (2, 0)),
    ];
    let reset = |h: &mut Harness| {
        // Long after the click before, or the two are a double click.
        (0..40).for_each(|_| h.frame(Vec::new()));
        first(h);
    };
    check(&mut h, cases, reset, |h| (h.app.selected, h.app.marked.len()));
}

/// A rectangle drawn on the grid marks what it touches; begun with Ctrl it keeps what was marked.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn rectangle_in_the_grid() {
    if own_folder("viewer_keys_tests::slow_frame::mouse::rectangle_in_the_grid") {
        return;
    }
    let mut h = grid("slow-band");
    let cell = cells(&h)[0];
    let (from, to) = (cell.left_center() + vec2(2.0, 0.0), cell.center());
    let moves = || [Event::PointerMoved(from + vec2(12.0, 0.0)), Event::PointerMoved(to)];
    let start = |m| vec![Event::PointerMoved(from), held(m), button(from, true, m)];
    let with_ctrl = || vec![start(CTRL), [moves().to_vec(), vec![held(NONE)]].concat(), vec![button(to, false, NONE)]];
    let then_ctrl = || vec![start(NONE), [moves().to_vec(), vec![held(CTRL)]].concat(), vec![button(to, false, CTRL)], vec![held(NONE)]];
    let (added, alone) = (vec!["a.png".to_string(), "c.png".to_string()], vec!["a.png".to_string()]);
    // What is marked: c.png was before.
    let cases = vec![
        ("Ctrl + rectangle".to_string(), quick(with_ctrl()), added.clone()),
        ("Ctrl + rectangle, Ctrl up before the slow frame ends".to_string(), with_ctrl(), added),
        ("rectangle, then Ctrl down".to_string(), quick(then_ctrl()), alone.clone()),
        ("rectangle, then Ctrl down before the slow frame ends".to_string(), then_ctrl(), alone),
    ];
    let last = h.app.files()[2].path.clone();
    let reset = |h: &mut Harness| {
        (0..40).for_each(|_| h.frame(Vec::new()));
        first(h);
        h.app.marked = [last.clone()].into_iter().collect();
    };
    check(&mut h, cases, reset, marked);
}

/// A picture let go on a folder of the same disk moves there, with Ctrl held as it is let go it is
/// copied: Ctrl as at the button let go, not as when the frame ends.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn drop_on_a_folder() {
    if own_folder("viewer_keys_tests::slow_frame::mouse::drop_on_a_folder") {
        return;
    }
    let dir = folder("slow-drop", &["a.png", "b.png"]);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2 && a.listing_dirs() == 1, "the folder and sub/ listed");
    h.frame(Vec::new());
    // The pictures in a folder of the disk, in order.
    let there = |d: &std::path::Path| {
        let mut names: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(".png")).collect();
        names.sort_unstable();
        names
    };
    let mut wrong = Vec::new();
    for (what, name, before, after, copied) in [("Ctrl + drop, Ctrl up before the slow frame ends", "a.png", CTRL, NONE, true), ("drop, then Ctrl down before the slow frame ends", "b.png", NONE, CTRL, false)] {
        let before_it = (there(&dir), there(&dir.join("sub")));
        let c = cells(&h);
        let i = 1 + h.app.files().iter().position(|f| f.path.ends_with(name)).unwrap();
        let to = c[0].center();
        drag_to(&mut h, c[i].center(), to);
        h.frame(vec![held(before), Event::PointerMoved(to), button(to, false, before), held(after)]);
        h.frame(vec![held(NONE)]);
        h.until(|a| a.transfer.is_none() && a.paste_ask.is_none() && dir.join("sub").join(name).exists(), "the picture in sub/");
        // Where the files are now: a copy leaves the picture where it was, a move does not.
        let now = (there(&dir), there(&dir.join("sub")));
        let mut wanted = before_it;
        if !copied {
            wanted.0.retain(|n| n != name);
        }
        wanted.1.push(name.to_string());
        if now != wanted {
            wrong.push(format!("{what}: {now:?} in the folder and in sub/, not {wanted:?}"));
        }
        let left = ["a.png", "b.png"].iter().filter(|n| dir.join(n).exists()).count();
        h.until(|a| a.files().len() == left, "the folder read again");
        (0..40).for_each(|_| h.frame(Vec::new()));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A drag turns a 3D model, with Shift it moves it: by what was held while the pointer moved.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn drag_on_a_model() {
    if own_folder("viewer_keys_tests::slow_frame::mouse::drag_on_a_model") {
        return;
    }
    let mut h = showing("slow-model-drag", "a.obj");
    let at = h.ctx.content_rect().center();
    let (near, far) = (at + vec2(20.0, 0.0), at + vec2(60.0, 0.0));
    let with_shift = || vec![vec![Event::PointerMoved(at)], vec![held(SHIFT), button(at, true, SHIFT)], vec![Event::PointerMoved(near)], vec![Event::PointerMoved(far), held(NONE)], vec![button(far, false, NONE)]];
    let then_shift = || vec![vec![Event::PointerMoved(at)], vec![button(at, true, NONE)], vec![Event::PointerMoved(near)], vec![Event::PointerMoved(far), held(SHIFT)], vec![button(far, false, SHIFT)], vec![held(NONE)]];
    let cases = vec![
        ("Shift + drag".to_string(), quick(with_shift()), (true, false)),
        ("Shift + drag, Shift up before the slow frame ends".to_string(), with_shift(), (true, false)),
        ("drag, then Shift down".to_string(), quick(then_shift()), (false, true)),
        ("drag, then Shift down before the slow frame ends".to_string(), then_shift(), (false, true)),
    ];
    let start = crate::render3d::View::default();
    // Whether the model moved, and whether it turned.
    check(&mut h, cases, |h| h.app.model.view = crate::render3d::View::default(), |h| (h.app.model.view.pan != start.pan, h.app.model.view.turned != start.turned));
}

/// On a 3D model with a section the wheel zooms, with Alt it moves the plane: one or the other.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn wheel_on_a_section() {
    if own_folder("viewer_keys_tests::slow_frame::mouse::wheel_on_a_section") {
        return;
    }
    let mut h = showing("slow-section", "a.obj");
    let at = h.ctx.content_rect().center();
    let wheel = |modifiers| Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, 1.0), phase: TouchPhase::Move, source: MouseWheelSource::Wheel, modifiers };
    let with_alt = || vec![vec![Event::PointerMoved(at)], vec![held(ALT), wheel(ALT), held(NONE)]];
    let then_alt = || vec![vec![Event::PointerMoved(at)], vec![wheel(NONE), held(ALT)], vec![wheel(ALT)], vec![held(NONE)]];
    let cases = vec![
        ("Alt + wheel".to_string(), quick(with_alt()), (1, 0)),
        ("Alt + wheel, Alt up before the slow frame ends".to_string(), with_alt(), (1, 0)),
        ("wheel, then Alt + wheel".to_string(), quick(then_alt()), (1, 1)),
        ("wheel, then Alt down before the slow frame ends".to_string(), then_alt(), (1, 1)),
    ];
    let start = crate::render3d::View { cut: Some(crate::render3d::Cut::middle(false)), ..Default::default() };
    let from = start.cut.unwrap().at;
    // By how many notches the plane moved, and the model grew.
    let notches = |h: &Harness| {
        let view = &h.app.model.view;
        (((view.cut.unwrap().at - from) / crate::section_view::STEP).round() as i32, (view.zoom / start.zoom).log(1.15).round() as i32)
    };
    check(&mut h, cases, |h| h.app.model.view = start, notches);
}

/// The timeline of the video shown: the widest control dragged at the foot of the window.
fn timeline(h: &Harness) -> (eframe::egui::Id, eframe::egui::Rect) {
    h.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.senses_drag() && w.rect.height() < 40.0 && w.rect.center().y > 600.0).max_by(|a, b| a.rect.width().total_cmp(&b.rect.width())).map(|w| (w.id, w.rect))).expect("no timeline")
}

/// Dragged, the timeline of a video goes to the time under the pointer; with Shift it goes on from
/// there, ten times slower (#165). Shift pressed at the end of a slow frame lost where the pointer
/// went in it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn drag_on_the_timeline() {
    if no_video() || own_folder("viewer_keys_tests::slow_frame::mouse::drag_on_the_timeline") {
        return;
    }
    let mut h = on_video("slow-timeline");
    (0..3).for_each(|_| h.frame(Vec::new()));
    let bar = timeline(&h);
    let at = |part: f32| Pos2::new(bar.1.left() + bar.1.width() * part, bar.1.center().y);
    // The time the bar goes to.
    let target = |h: &Harness| h.ctx.data(|d| d.get_temp::<Option<f64>>(bar.0.with("target"))).flatten();
    let slow = || vec![vec![Event::PointerMoved(at(0.2))], vec![button(at(0.2), true, NONE)], vec![Event::PointerMoved(at(0.3))], vec![Event::PointerMoved(at(0.7)), held(SHIFT)]];
    let mut got = [quick(slow()), slow()].map(|frames| {
        frames.into_iter().for_each(|events| h.frame(events));
        h.frame(Vec::new());
        let to = target(&h).expect("the bar is not dragged");
        h.frame(vec![held(NONE)]);
        h.frame(vec![button(at(0.7), false, NONE)]);
        (0..40).for_each(|_| h.frame(Vec::new()));
        to
    });
    let [quick, slow] = &mut got;
    assert!((2.0..3.5).contains(quick), "with the program keeping up: {quick} s of 4");
    assert!((*quick - *slow).abs() < 0.05, "in a slow frame {slow} s, not {quick}");
}

/// Let go with Shift still held, the timeline stays at the time of the slow drag: it went to the one
/// under the pointer, also when the program keeps up. Without Shift it goes to the one under the
/// pointer when the button is let go, not to where the pointer goes on to.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn timeline_let_go_with_shift() {
    if no_video() || own_folder("viewer_keys_tests::slow_frame::mouse::timeline_let_go_with_shift") {
        return;
    }
    let mut h = on_video("slow-timeline-end");
    (0..3).for_each(|_| h.frame(Vec::new()));
    let bar = timeline(&h).1;
    let at = |part: f32| Pos2::new(bar.left() + bar.width() * part, bar.center().y);
    let path = h.app.files()[0].path.clone();
    // The end of the drag, `m` held: then the pointer goes on.
    let end = |m| vec![vec![Event::PointerMoved(at(0.7)), button(at(0.7), false, m), held(NONE), Event::PointerMoved(at(0.9))]];
    let mut wrong = Vec::new();
    // Of 4 seconds: from 0.3 of the bar a tenth of the way to 0.7, or all of it.
    for (what, m, last, wanted) in [
        ("Shift, a frame for each event", SHIFT, quick(end(SHIFT)), 1.36),
        ("Shift, in a slow frame", SHIFT, end(SHIFT), 1.36),
        ("a frame for each event", NONE, quick(end(NONE)), 2.8),
        ("in a slow frame", NONE, end(NONE), 2.8),
    ] {
        // Back at the start, where the only keyframe is: the drag stays there until it is let go.
        h.app.player_of(&path).unwrap().seek(0.0, true);
        h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some_and(|p| !p.seeking() && p.position() < 0.05), "the video at its start");
        let start = vec![vec![Event::PointerMoved(at(0.2))], vec![button(at(0.2), true, NONE)], vec![Event::PointerMoved(at(0.3))], vec![held(m)]];
        start.into_iter().chain(last).for_each(|events| h.frame(events));
        h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some_and(|p| !p.seeking() && p.position() > 0.5), "the video where the timeline was let go");
        let got = h.app.player_of(&path).unwrap().position();
        // Ten frames a second; the ends of the bar are a little in.
        if (got - wanted).abs() > 0.2 {
            wrong.push(format!("{what}: at {got} s, not {wanted}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A drag with `b` from `from` to `to`, `m` held, leaves the same behind when its last move and the
/// button let go come in one frame, the pointer gone on and `m` up before it ends. `reset`: before
/// each. `state`: what the drag moves, in numbers. What went wrong is said.
fn same_end(h: &mut Harness, (from, to): (Pos2, Pos2), (b, m): (PointerButton, Modifiers), reset: impl Fn(&mut Harness), state: impl Fn(&Harness) -> Vec<f32>) -> Option<String> {
    let button = |pos, pressed| Event::PointerButton { pos, button: b, pressed, modifiers: m };
    let [half, whole, slow] = [0, 1, 2].map(|way| {
        reset(h);
        // Long after the drag before.
        (0..40).for_each(|_| h.frame(Vec::new()));
        for e in [Event::PointerMoved(from), held(m), button(from, true), Event::PointerMoved(from.lerp(to, 0.5))] {
            h.frame(vec![e]);
        }
        let half = state(h);
        let last = vec![vec![Event::PointerMoved(to), button(to, false), held(NONE), Event::PointerMoved(from.lerp(to, 1.25))]];
        if way == 2 { last } else { quick(last) }.into_iter().for_each(|events| h.frame(events));
        h.frame(Vec::new());
        if way == 0 { half } else { state(h) }
    });
    let near = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3 * (1.0 + a.abs()));
    assert!(!near(&half, &whole), "the drag did nothing in its second half: {whole:?}");
    (!near(&whole, &slow)).then(|| format!("{b:?} with {m:?}: {slow:?}, not {whole:?} (half way {half:?})"))
}

/// The viewer on a picture zoomed past the window.
fn large_picture(dir: &str) -> Harness {
    let dir = folder(dir, &[]);
    image::DynamicImage::new_rgb8(1600, 1200).save(dir.join("large.png")).unwrap();
    let mut h = Harness::new(&dir);
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0) && a.full.contains_key(&0), "the picture shown");
    (0..3).for_each(|_| h.key(eframe::egui::Key::Plus));
    h
}

/// A drag in the viewer ends where the button is let go, also in a slow frame: its last move was lost.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn last_move_of_a_drag_in_the_viewer() {
    if own_folder("viewer_keys_tests::slow_frame::mouse::last_move_of_a_drag_in_the_viewer") {
        return;
    }
    let mut wrong = Vec::new();
    let (left, middle) = (PointerButton::Primary, PointerButton::Middle);
    let mut h = showing("slow-end-model", "a.obj");
    let at = h.ctx.content_rect().center();
    let way = (at, at + vec2(120.0, 40.0));
    for by in [(left, NONE), (left, SHIFT), (middle, NONE)] {
        let state = |h: &Harness| [h.app.model.view.pan.to_vec(), h.app.model.view.turned.concat()].concat();
        wrong.extend(same_end(&mut h, way, by, |h| h.app.model.view = Default::default(), state).map(|w| format!("a 3D model, {w}")));
    }
    let mut h = large_picture("slow-end-picture");
    let pan = h.app.pan;
    wrong.extend(same_end(&mut h, way, (left, NONE), |h| h.app.pan = pan, |h| vec![h.app.pan.x, h.app.pan.y]).map(|w| format!("a picture, {w}")));
    let mut h = panorama("slow-end-pano");
    let view = |h: &Harness| h.app.pano.view.as_ref().map(|(_, v)| vec![v.yaw, v.pitch]).unwrap();
    wrong.extend(same_end(&mut h, way, (left, NONE), |h| h.app.pano.view = None, view).map(|w| format!("a panorama, {w}")));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A drag gone out of the window and let go as it comes back in, all in one slow frame: the picture
/// stays where it was, as with a frame for each event. It jumped back.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn drag_let_go_back_in_the_window() {
    if own_folder("viewer_keys_tests::slow_frame::mouse::drag_let_go_back_in_the_window") {
        return;
    }
    let mut h = large_picture("slow-back-in");
    let start = h.app.pan;
    let from = h.ctx.content_rect().center();
    let [quickly, slowly] = [true, false].map(|apart| {
        h.app.pan = start;
        for e in [Event::PointerMoved(from), button(from, true, NONE), Event::PointerMoved(from + vec2(60.0, 20.0)), Event::PointerGone] {
            h.frame(vec![e]);
        }
        let back = from + vec2(90.0, 30.0);
        let last = vec![vec![Event::PointerMoved(back), button(back, false, NONE), Event::PointerMoved(back + vec2(40.0, 10.0))]];
        if apart { quick(last) } else { last }.into_iter().for_each(|events| h.frame(events));
        h.frame(Vec::new());
        (0..40).for_each(|_| h.frame(Vec::new()));
        h.app.pan
    });
    assert!((quickly - start).length() > 1.0, "the drag did nothing");
    assert!((slowly - quickly).length() < 0.1, "from {start:?} to {slowly:?}, not {quickly:?}");
}

/// The same on the pages of a PDF and on their scroll bar; and a click on the bar whose pointer slips
/// off it before the button is let go stays a click.
#[cfg(feature = "pdf")]
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn last_move_of_a_drag_on_a_pdf() {
    use crate::pdf::fake;
    if crate::audit_family_1::own_folder_with("viewer_keys_tests::slow_frame::mouse::last_move_of_a_drag_on_a_pdf", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("slow-end-pdf", &[]);
    std::fs::write(dir.join("a.pdf"), fake::file(3, None)).unwrap();
    let mut h = Harness::new(&dir);
    h.app.activate(0);
    let path = h.app.files()[0].path.clone();
    h.until(|a| a.zoom_of == Some(0) && a.pdf.docs.get(&path).is_some_and(|o| !o.on_screen.is_empty()), "the PDF shown");
    let bar = h.ctx.read_response(eframe::egui::Id::unique(("pdf-scroll-bar", 1usize))).expect("no scroll bar").rect;
    let mut wrong = Vec::new();
    // Beside the pages, where there is no text to select, up; and the handle of the bar, down.
    let beside = Pos2::new(bar.left() - 20.0, bar.center().y);
    let handle = Pos2::new(bar.center().x, bar.top() + 20.0);
    for (what, way) in [("the pages", (beside, beside - vec2(0.0, 120.0))), ("the scroll bar", (handle, handle + vec2(0.0, 60.0)))] {
        let state = |h: &Harness| h.app.pdf.places.get(&path).map(|p| vec![p.page as f32, p.into, p.x]).unwrap_or_default();
        wrong.extend(same_end(&mut h, way, (PointerButton::Primary, NONE), |h| h.app.pdf.places.clear(), state).map(|w| format!("{what}, {w}")));
    }
    // Under the handle, just inside the left edge; and off the bar, near enough for a click.
    let track = Pos2::new(bar.left() + 0.5, bar.bottom() - 30.0);
    let off = track - vec2(5.2, 0.0);
    let slipped = vec![vec![Event::PointerMoved(off)], vec![Event::PointerMoved(off + vec2(0.0, 1.0)), button(off + vec2(0.0, 1.0), false, NONE)]];
    let [start, still, slipped] = [None, Some(vec![vec![button(track, false, NONE)]]), Some(slipped)].map(|frames| {
        h.app.pdf.places.clear();
        (0..40).for_each(|_| h.frame(Vec::new()));
        if let Some(frames) = frames {
            h.frame(vec![Event::PointerMoved(track)]);
            h.frame(vec![button(track, true, NONE)]);
            let slips = frames.len() > 1;
            for (n, events) in frames.into_iter().enumerate() {
                h.frame(events);
                assert!(!slips || n > 0 || h.ctx.dragged_id().is_some(), "no drag for egui: the test proves nothing");
            }
            h.frame(Vec::new());
        }
        h.app.pdf.places.get(&path).map(|p| (p.page, p.into, p.x))
    });
    assert_ne!(start, still, "the click on the bar did nothing");
    assert_eq!(slipped, still, "the pointer slipped off the bar");
    assert!(wrong.is_empty(), "{wrong:#?}");
}
