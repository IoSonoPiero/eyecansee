//! The time of a double click (#464), with a clock given to the frames: no test waits for it.

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2};

use super::{AT_FIRST, LIMITS, before_frame, within};
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::grid_list::View;
use crate::input_hook::tests::finger;
use crate::settings::Settings;

/// Two clicks at `at`, `gap` seconds from one to the other, the first `after` seconds from now.
fn two_clicks(h: &mut Harness, at: Pos2, after: f64, gap: f64) {
    let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let first = h.ctx.input(|i| i.time) + after;
    for t in [first, first + gap] {
        h.clock = Some(t - 0.05);
        h.frame(vec![Event::PointerMoved(at), button(true)]);
        h.clock = Some(t);
        h.frame(vec![button(false)]);
    }
    h.frame(Vec::new());
}

/// Whether two clicks `gap` seconds apart at `at` open the photo; the grid again after it.
fn opens(h: &mut Harness, at: Pos2, gap: f64) -> bool {
    two_clicks(h, at, 5.0, gap);
    let opened = h.app.viewing.is_some();
    if opened {
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.viewing.is_none(), "back to the grid");
    }
    opened
}

/// At 0.3 seconds two clicks 0.45 apart open nothing, at 0.6 they open; at 0.2 two clicks 0.25
/// apart open nothing: in the cells and in the rows, and in the viewer (back to the grid), in one
/// EyeCanSee never started again.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_time_chosen_counts_at_once() {
    if own_folder("double_click::tests::the_time_chosen_counts_at_once") {
        return;
    }
    let mut h = Harness::new(&folder("double-time", &["a.png"]));
    h.keep_painted = true;
    for view in [View::Grid, View::Details] {
        h.app.settings.view = view;
        h.frame(Vec::new());
        h.frame(Vec::new());
        // The name of the photo in its cell or in its row, not that of the status bar.
        let grid = h.app.grid_rect.unwrap();
        let at = h.painted.iter().find(|(t, r)| t.starts_with("a.png") && grid.contains_rect(*r)).map(|(_, r)| r.center()).expect("the photo's name");
        for (ms, gap, wanted) in [(300, 0.45, false), (300, 0.25, true), (600, 0.45, true), (600, 0.65, false), (200, 0.25, false), (200, 0.15, true)] {
            h.app.settings.double_click_ms = ms;
            assert_eq!(opens(&mut h, at, gap), wanted, "{view:?}, {ms} ms: two clicks {gap} s apart");
        }
    }
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0) && a.full.contains_key(&0), "the photo shown");
    for (ms, closes) in [(300, false), (600, true)] {
        h.app.settings.double_click_ms = ms;
        two_clicks(&mut h, egui::pos2(700.0, 400.0), 5.0, 0.45);
        assert_eq!(h.app.viewing.is_none(), closes, "viewer, {ms} ms");
    }
}

/// The slider of Options > General: its seconds as the language writes them, typed too, kept in
/// milliseconds, inside the limits, and told to egui at the next frame. What is not a number
/// changes nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn chosen_in_the_options() {
    if own_folder("double_click::tests::chosen_in_the_options") {
        return;
    }
    let mut h = Harness::new(&folder("double-options", &["a.png"]));
    h.app.options = true;
    h.keep_painted = true;
    for (lang, shown, typed) in [("en", "0.3 s", "0.5"), ("it", "0,3 s", "0,5")] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        h.app.settings.double_click_ms = AT_FIRST;
        h.frame(Vec::new());
        h.frame(Vec::new());
        for (typed, ms) in [(typed, 500), ("9", 600), ("0", 200), ("nan", 200), ("inf", 200), ("0.4", 400), (&shown[..3], 300)] {
            let label = h.app.i18n.t("opt-double-time");
            let row = h.painted.iter().find(|(t, _)| *t == label).unwrap_or_else(|| panic!("{lang}: no {label:?}")).1;
            // On the row after the name: the number, then its unit.
            let mut value: Vec<_> = h.painted.iter().filter(|(_, r)| r.left() > row.right() && (r.center().y - row.center().y).abs() < 6.0 && r.right() < row.right() + 300.0).collect();
            value.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
            if ms == 500 {
                assert_eq!(value.iter().map(|(t, _)| t.as_str()).collect::<String>(), shown, "{lang}: at first");
            }
            let at = value.first().expect("the seconds").1.center();
            h.click(at);
            h.frame(vec![Event::Text(typed.into())]);
            h.key(Key::Enter);
            h.blur();
            h.frame(Vec::new());
            h.frame(Vec::new());
            assert_eq!(h.app.settings.double_click_ms, ms, "{lang}: {typed:?} typed");
            assert_eq!(h.ctx.options(|o| o.input_options.max_double_click_delay), f64::from(ms) / 1000.0, "{lang}: egui after {typed:?}");
        }
    }
    // The distance of a click, from which every drag starts, stays egui's.
    assert_eq!(h.ctx.options(|o| o.input_options.max_click_dist), egui::Context::default().options(|o| o.input_options.max_click_dist));
}

/// Every value settings.json can hold ends inside the limits: out of them, the nearest; not a
/// whole number, as every value not understood, the one at first.
#[test]
fn any_file_ends_inside_the_limits() {
    let folder = std::env::temp_dir().join(format!("eyecansee-double-click-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("settings.json");
    for (written, ms) in [("450", 450), ("200", 200), ("600", 600), ("0", 200), ("199", 200), ("601", 600), ("4000000000", 600), ("-5", AT_FIRST), ("0.4", AT_FIRST), ("1e300", AT_FIRST), ("null", AT_FIRST), ("\"NaN\"", AT_FIRST)] {
        std::fs::write(&path, format!(r#"{{"wheel_zoom": false, "double_click_ms": {written}}}"#)).unwrap();
        let s = Settings::load_from(&path);
        assert_eq!((s.double_click_ms, s.wheel_zoom), (ms, false), "{written}");
    }
    std::fs::write(&path, r#"{"wheel_zoom": false}"#).unwrap();
    assert_eq!(Settings::load_from(&path).double_click_ms, AT_FIRST, "a file of before");
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!((within(0), within(u32::MAX)), (*LIMITS.start(), *LIMITS.end()));
}

/// At first exactly egui's own time: who does not touch the slider sees no change.
#[test]
fn at_first_as_egui() {
    let ctx = egui::Context::default();
    let own = ctx.options(|o| o.input_options);
    before_frame(&ctx, &egui::RawInput::default(), Settings::default().double_click_ms);
    assert_eq!(ctx.options(|o| o.input_options), own);
}

/// `counts_after`, every click of the mouse.
fn counts(clicks: &[(f64, f32)], ms: Option<u32>) -> Vec<u32> {
    counts_after(false, clicks, ms)
}

/// egui's count (1, 2, 3) of each click of `clicks`, `(time, x)`, let go 0.05 seconds after its
/// press, with the time `ms`; `None`: egui alone, without a word from EyeCanSee. The clicks far
/// from each other in x are far for egui. In every frame egui has the time chosen.
/// `tap`: the first is a finger's.
fn counts_after(tap: bool, clicks: &[(f64, f32)], ms: Option<u32>) -> Vec<u32> {
    let ctx = egui::Context::default();
    let mut found = Vec::new();
    let mut frame = |time: f64, events: Vec<Event>| {
        let raw = egui::RawInput { time: Some(time), events, screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
        if let Some(ms) = ms {
            before_frame(&ctx, &raw, ms);
            crate::input_hook::note_press(&ctx, &raw.events);
        }
        let mut out = ctx.run_ui(raw, |ui| {
            let r = ui.allocate_rect(ui.max_rect(), egui::Sense::click());
            if r.clicked() {
                found.push(if r.triple_clicked() { 3 } else { 1 + u32::from(r.double_clicked()) });
            }
        });
        out.textures_delta.clear();
        assert_eq!(ctx.options(|o| o.input_options.max_double_click_delay), ms.map_or(0.3, |ms| f64::from(ms) / 1000.0));
    };
    frame(0.0, vec![Event::PointerMoved(egui::pos2(50.0, 100.0))]);
    for (n, &(t, x)) in clicks.iter().enumerate() {
        let at = egui::pos2(x, 100.0);
        let button = |pressed| vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }];
        let [press, release] = if tap && n == 0 { [egui::TouchPhase::Start, egui::TouchPhase::End].map(|phase| finger(phase, at)) } else { [true, false].map(button) };
        frame(t - 0.05, press);
        frame(t, release);
        frame(t + 0.01, Vec::new());
    }
    found
}

/// Two double clicks in a row in the same place are two, with every time and a pause of any
/// length from 0.36 seconds; a click and then a double click elsewhere too. Three quick clicks are
/// still a triple one. After a double click nothing is left shorter: the next one, slow, counts.
#[test]
fn clicks_in_a_row() {
    for ms in [300, 400, 500, 600] {
        for pause in [0.36, 0.45, 0.55, 0.65, 2.0] {
            let next = 1.15 + pause;
            assert_eq!(counts(&[(1.0, 50.0), (1.15, 50.0), (next, 50.0), (next + 0.15, 50.0)], Some(ms)), [1, 2, 1, 2], "{ms} ms, {pause} s between two double clicks");
            assert_eq!(counts(&[(1.0, 50.0), (1.0 + pause, 200.0), (1.15 + pause, 200.0)], Some(ms)), [1, 1, 2], "{ms} ms, a double click {pause} s after a click elsewhere");
        }
        assert_eq!(counts(&[(1.0, 50.0), (1.15, 50.0), (1.3, 50.0)], Some(ms)), [1, 2, 3], "{ms} ms: a triple click");
    }
    for pause in [0.45, 0.65, 5.0] {
        let next = 1.5 + pause;
        assert_eq!(counts(&[(1.0, 50.0), (1.5, 50.0), (next, 50.0), (next + 0.5, 50.0)], Some(600)), [1, 2, 1, 2], "two slow double clicks, {pause} s between");
    }
}

/// A double click of the mouse just after a tap elsewhere is a double one, not a triple one, which
/// opened nothing. In the place of the tap, and with the mouse alone, all is egui's own.
#[test]
fn a_double_click_after_a_tap_elsewhere() {
    for ms in [300, 600] {
        for after in [0.1, 0.2, 0.29] {
            let clicks = |x| [(1.0, 50.0), (1.0 + after, x), (1.15 + after, x)];
            assert_eq!(counts_after(true, &clicks(200.0), Some(ms)), [1, 1, 2], "{ms} ms, {after} s after the tap");
            assert_eq!(counts_after(true, &clicks(50.0), Some(ms)), [1, 2, 3], "{ms} ms, {after} s after a tap in the same place");
            assert_eq!(counts(&clicks(200.0), Some(ms)), [1, 1, 3], "{ms} ms, {after} s after a click");
        }
    }
}

/// With 0.3 seconds every click counts as with egui alone, whatever the times and the places
/// (every row of four clicks of these gaps, near and far).
#[test]
fn at_first_every_click_as_egui_counts_it() {
    let steps: Vec<(f64, f32)> = [0.1, 0.2, 0.29, 0.31, 0.45, 0.7].into_iter().flat_map(|gap| [(gap, 0.0), (gap, 150.0)]).collect();
    let mut seen = std::collections::HashSet::new();
    for a in &steps {
        for b in &steps {
            for c in &steps {
                let (mut t, mut x) = (1.0, 50.0);
                let mut clicks = vec![(t, x)];
                for (gap, far) in [a, b, c] {
                    t += gap;
                    x = if *far > 0.0 { 250.0 - x } else { x };
                    clicks.push((t, x));
                }
                let egui = counts(&clicks, None);
                assert_eq!(counts(&clicks, Some(AT_FIRST)), egui, "{clicks:?}");
                seen.extend(egui);
            }
        }
    }
    assert_eq!(seen.len(), 3, "single, double and triple clicks among them");
}

/// "..", double clicked twice in the same place with a pause of half a second, goes up two folders
/// with the longest time as with the first.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn up_twice() {
    if own_folder("double_click::tests::up_twice") {
        return;
    }
    let dir = folder("double-up", &["a.png"]);
    std::fs::create_dir_all(dir.join("one/two")).unwrap();
    for ms in [AT_FIRST, 600] {
        let mut h = Harness::start(&format!("{}/", dir.join("one/two").display()));
        h.until(|a| a.dir.ends_with("one/two/") && a.listing_pending.is_empty(), "the lowest folder");
        h.app.settings.double_click_ms = ms;
        h.frame(Vec::new());
        h.frame(Vec::new());
        let at = h.app.grid_rect.unwrap().min + egui::vec2(40.0, 40.0);
        two_clicks(&mut h, at, 5.0, 0.15);
        h.until(|a| a.dir.ends_with("one/") && a.listing_pending.is_empty(), "up once");
        two_clicks(&mut h, at, 0.5, 0.15);
        h.until(|a| a.dir.ends_with("double-up/") && a.listing_pending.is_empty(), "up twice");
    }
}

/// The click on a video that waits for a double click waits as long as was chosen: the time is
/// read from egui, as `video` does.
#[test]
fn the_pause_of_a_video_follows() {
    for (ms, still, paused) in [(200, 0.19, 0.2), (300, 0.29, 0.3), (600, 0.59, 0.6)] {
        let ctx = egui::Context::default();
        before_frame(&ctx, &egui::RawInput::default(), ms);
        let delay = Some(ctx.options(|o| o.input_options.max_double_click_delay));
        let mut click = crate::video_click::Click::default();
        assert!(!click.step(0.0, true, false, delay).0);
        assert!(!click.step(still, false, false, delay).0, "{ms} ms: paused at {still}");
        assert!(click.step(paused, false, false, delay).0, "{ms} ms: not paused at {paused}");
    }
}
