//! A video with sound only, and the sound files, in the viewer (#446, Piero's test of 22/12): the
//! note in place of a spinner that never ended, the time on the bar moving without jumps, no turn.
//! Tried on the app without a screen, each test in a folder of its own (`own_folder`).

use std::path::Path;
use std::time::{Duration, Instant};

use crate::audit_family_1::{Harness, PLAYER_SECS, folder, own_folder};

/// Libmpv, ffmpeg with `aac` and a sound output, or the test is skipped, said why.
fn can_play() -> bool {
    let why = match () {
        _ if !crate::mpv::available() => Some("no libmpv".to_string()),
        _ if !crate::mpv::tests::sound_output() => Some("no sound output".to_string()),
        _ => crate::test_skip::ffmpeg_lacks(&["aac"]),
    };
    if let Some(why) = &why {
        crate::test_skip::skip(why);
    }
    why.is_none()
}

/// A sound `seconds` long written at `path`, in the container its name says.
fn sound(path: &Path, seconds: u32) {
    let made = std::process::Command::new("ffmpeg").args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", &format!("sine=d={seconds}"), "-c:a", "aac"]).arg(path).status();
    assert!(made.is_ok_and(|s| s.success()), "ffmpeg made no {path:?}");
}

/// The app on a folder with only a sound of `seconds`, `name`, silent.
fn app_on(dir: &str, name: &str, seconds: u32) -> Harness {
    let dir = folder(dir, &[]);
    sound(&dir.join(name), seconds);
    let mut h = Harness::new(&dir);
    h.app.settings.video_volume = 0;
    h.app.i18n = crate::i18n::I18n::new("en");
    h.keep_painted = true;
    h
}

/// The window drawn only when egui asks, as eframe does, for `time`:
/// the times of the file its bar was drawn at.
fn drawn_when_asked(h: &mut Harness, time: Duration) -> Vec<f64> {
    let due = std::sync::Arc::new(std::sync::Mutex::new(Some(Instant::now())));
    let asked = due.clone();
    h.ctx.set_request_repaint_callback(move |info| {
        let at = Instant::now() + info.delay.min(Duration::from_secs(3600));
        let mut due = asked.lock().unwrap();
        *due = Some(due.map_or(at, |d| d.min(at)));
    });
    let (start, mut seen) = (Instant::now(), Vec::new());
    while start.elapsed() < time {
        if due.lock().unwrap().is_some_and(|d| d <= Instant::now()) {
            *due.lock().unwrap() = None;
            h.frame(Vec::new());
            seen.extend(h.app.playing().map(|(_, p)| p.position()));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    seen
}

/// How long to the next frame, by the length of the file and the room of the bar.
#[test]
fn bar_drawn_a_pixel_at_a_time() {
    use super::bar_tick;
    let ms = |d: Duration| d.as_millis();
    assert_eq!(ms(bar_tick(10.0, 1700.0, 1.0)), 16, "a short file: 60 times a second at most");
    assert_eq!(ms(bar_tick(180.0, 1800.0, 1.0)), 100, "a song: a pixel every tenth of a second");
    assert_eq!(ms(bar_tick(180.0, 1800.0, 2.0)), 50, "twice as fast");
    assert_eq!(ms(bar_tick(7200.0, 1800.0, 1.0)), 250, "two hours: 4 times a second");
    assert_eq!(ms(bar_tick(0.0, 1800.0, 1.0)), 250, "the length not known yet");
    assert_eq!(ms(bar_tick(10.0, 0.0, 1.0)), 250, "no room for the bar");
}

/// The time on the bar moves without jumps from the start: before, a video with sound only was
/// drawn once at its opening and again half a second later, with the spinner; a sound file four
/// times a second, 2.5% of a ten-second bar at a time. And paused, nothing asks for a frame.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn time_moves_without_jumps() {
    if !can_play() || own_folder("video::sound_tests::time_moves_without_jumps") {
        return;
    }
    let mut steps = Vec::new();
    for name in ["a.mp4", "a.m4a"] {
        let mut h = app_on(&format!("sound-time-{}", &name[2..]), name, 10);
        h.app.activate(0);
        let seen = drawn_when_asked(&mut h, Duration::from_millis(2500));
        let largest = seen.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        let told = format!("{name}: {} frames in 2.5 s up to {:.2} s, the largest step {largest:.3} s, first {:.3?}", seen.len(), seen.last().unwrap(), &seen[..seen.len().min(30)]);
        println!("{told}");
        steps.push((largest, told));
        h.app.video = None;
        assert!(crate::mpv::wait_closed(Duration::from_secs(PLAYER_SECS)), "a player still closing");
    }
    assert!(steps.iter().all(|(largest, _)| *largest < 0.15), "the time jumps: {steps:#?}");
}

/// Paused, the window is left alone: what draws it is only the end time, once a minute.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nothing_drawn_when_paused() {
    if !can_play() || own_folder("video::sound_tests::nothing_drawn_when_paused") {
        return;
    }
    for name in ["a.mp4", "a.m4a"] {
        let mut h = app_on(&format!("sound-paused-{}", &name[2..]), name, 60);
        h.app.activate(0);
        h.until_within(PLAYER_SECS, |a| a.playing().is_some_and(|(_, p)| p.position() > 0.1), "the sound playing");
        h.app.toggle_video();
        h.until_within(PLAYER_SECS, |a| a.playing().is_some_and(|(_, p)| p.paused()), "paused");
        // What was fading or moving comes to rest first.
        for _ in 0..60 {
            h.frame(Vec::new());
        }
        let frames = drawn_when_asked(&mut h, Duration::from_secs(1)).len();
        // A minute that ends meanwhile, and the frame asked by hand at the start.
        assert!(frames <= 5, "{name}: {frames} frames in a second, paused");
        h.app.video = None;
        assert!(crate::mpv::wait_closed(Duration::from_secs(PLAYER_SECS)), "a player still closing");
    }
}

/// A video with sound only: why there is no picture in place of the spinner; no flip or
/// turn from the keys, the menu or the toolbar, each off with the same words. A sound file: no
/// words, as before.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn said_and_not_turned() {
    use crate::transform::Op;
    use eframe::egui::{Key, Modifiers};
    if !can_play() || own_folder("video::sound_tests::said_and_not_turned") {
        return;
    }
    for (name, video) in [("a.mp4", true), ("a.mkv", true), ("a.m4a", false)] {
        let mut h = app_on(&format!("sound-said-{}", &name[2..]), name, 60);
        h.app.activate(0);
        h.until_within(PLAYER_SECS, |a| a.playing().is_some_and(|(_, p)| p.tracks_ready() && p.position() > 0.6), "the sound playing");
        for (lang, words) in [("en", "This file has only sound."), ("it", "Questo file contiene solo audio.")] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            h.frame(Vec::new());
            assert_eq!(h.visible(words), video, "{name} {lang}");
            for op in [Op::Cw, Op::Ccw, Op::Half, Op::FlipH, Op::FlipV] {
                let off = h.app.turn_op_off(op);
                assert!(if video { off.as_deref() == Some(words) } else { off.is_some() }, "{name} {lang} {op:?}: {off:?}");
            }
        }
        for modifiers in [Modifiers::COMMAND, Modifiers::COMMAND | Modifiers::SHIFT] {
            h.key_with(Key::R, modifiers);
            h.frame(Vec::new());
        }
        h.app.act = Some(crate::actions::Act::Transform(Op::Cw, None));
        h.frame(Vec::new());
        assert!(!h.app.turn_unsaved() && h.app.save_off().is_some(), "{name}: turned, not saved");
        h.app.video = None;
        assert!(crate::mpv::wait_closed(Duration::from_secs(PLAYER_SECS)), "a player still closing");
    }
}
