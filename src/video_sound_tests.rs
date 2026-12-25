//! A video with sound only, and the sound files, in the viewer (#446, Piero's test of 22/12): the
//! note in place of a spinner that never ended, the time on the bar moving without jumps, no turn.
//! Tried on the app without a screen, each test in a folder of its own (`own_folder`).

use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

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

/// Tab passes over the volume of a video with sound, which has ↑ and ↓ (D342): from Mute to the
/// speed, and Shift+Tab back. The slider let the keyboard go: Tab was lost there and started again
/// from the first control, Shift+Tab from the last.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn shift_tab_goes_back_through_the_bar_with_the_volume() {
    if !can_play() || own_folder("video::sound_tests::shift_tab_goes_back_through_the_bar_with_the_volume") {
        return;
    }
    let mut h = app_on("tab-sound", "a.mp4", 60);
    h.app.activate(0);
    h.until_within(PLAYER_SECS, |a| a.playing().is_some_and(|(_, p)| p.tracks_ready() && p.position() > 0.0), "the sound playing");
    h.key(eframe::egui::Key::Space);
    h.frame(Vec::new());
    // All of them: from Back to the grid to the speed and Full screen, without the volume.
    let round = crate::window_keys::both_ways(&mut h, "viewer, a video with sound", 18);
    assert!(round.iter().all(|(id, _)| id.is_some()), "Tab gives the keyboard to nothing");
    let volume = crate::video_bar::volume_id(&h.ctx).expect("no volume drawn");
    assert!(round.iter().all(|(id, _)| *id != Some(volume)), "Tab stops on the volume");
    crate::window_keys::file_named(&mut h, "a.mp4");
    assert!(h.names().values().any(|n| n == "Playback position"), "the timeline without its name");
    h.app.video = None;
    assert!(crate::mpv::wait_closed(Duration::from_secs(PLAYER_SECS)), "a player still closing");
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

/// The frames of the window while a sound plays, `n` of them: for each, how long until the next one
/// egui was asked for. The first comes only when the window is called at once, never by a wait
/// that ends (the spinner's); the others when asked. Waits are counted as asked, not as they
/// pass: a busy computer draws late, and asks for the same.
fn waits_asked(h: &mut Harness, n: usize) -> Vec<Duration> {
    let asked = std::sync::Arc::new(std::sync::Mutex::new((Duration::MAX, Instant::now())));
    let a = asked.clone();
    h.ctx.set_request_repaint_callback(move |info| {
        let mut asked = a.lock().unwrap();
        if info.delay < asked.0 {
            *asked = (info.delay, Instant::now());
        }
    });
    h.frame(Vec::new());
    let (start, mut waits) = (Instant::now(), Vec::new());
    while waits.len() < n {
        assert!(start.elapsed() < Duration::from_secs(PLAYER_SECS), "{} frames of the sound playing, then none: {waits:.3?}", waits.len());
        let (wait, since) = *asked.lock().unwrap();
        if wait.is_zero() || (!waits.is_empty() && since.elapsed() >= wait) {
            let playing = h.app.playing().is_some_and(|(_, p)| p.tracks_ready() && p.duration() > 0.0 && !p.paused());
            asked.lock().unwrap().0 = Duration::MAX;
            h.frame(Vec::new());
            if playing {
                waits.push(asked.lock().unwrap().0);
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    waits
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
    let mut seen = Vec::new();
    for name in ["a.mp4", "a.m4a"] {
        let mut h = app_on(&format!("sound-time-{}", &name[2..]), name, 60);
        h.app.activate(0);
        let waits = waits_asked(&mut h, 30);
        println!("{name}: {waits:.3?}");
        seen.push((waits.into_iter().max().unwrap(), name));
        // The time drawn is the player's, and it goes on.
        h.until_within(PLAYER_SECS, |a| a.playing().is_some_and(|(_, p)| p.position() > 0.1), "the time going on");
        h.app.video = None;
        assert!(crate::mpv::wait_closed(Duration::from_secs(PLAYER_SECS)), "a player still closing");
    }
    assert!(seen.iter().all(|(longest, _)| *longest < Duration::from_millis(150)), "the time jumps: {seen:?}");
}

/// Two hundred frames in a row, none of which asks for another before the minute changes: what is
/// asked for is looked at, not how many frames a busy computer draws meanwhile. One asked for now
/// and then (a last word of the player's) only starts the count again.
fn assert_left_alone(h: &mut Harness, name: &str) {
    let due = std::sync::Arc::new(std::sync::Mutex::new(None::<SystemTime>));
    let asked = due.clone();
    h.ctx.set_request_repaint_callback(move |info| {
        let at = SystemTime::now() + info.delay.min(Duration::from_secs(3600));
        let mut due = asked.lock().unwrap();
        *due = Some(due.map_or(at, |d| d.min(at)));
    });
    let (wait, mut alone) = (crate::test_wait::Wait::within(PLAYER_SECS), 0);
    while alone < 200 {
        wait.check(|| format!("{name}: nothing drawn, paused; frames in a row without another asked: {alone}, the last asked for {:?}", due.lock().unwrap()));
        let minutes = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs() / 60;
        let minute = SystemTime::UNIX_EPOCH + Duration::from_secs((minutes + 1) * 60);
        *due.lock().unwrap() = None;
        h.frame(Vec::new());
        // egui asks a frame earlier than it was told, so as not to be late.
        alone = if due.lock().unwrap().is_some_and(|d| d + Duration::from_millis(100) < minute) { 0 } else { alone + 1 };
    }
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
        assert_left_alone(&mut h, name);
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
        for (lang, words) in [("en", "This file has only audio."), ("it", "Questo file contiene solo audio.")] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            h.frame(Vec::new());
            assert_eq!(h.visible(words), video, "{name} {lang}");
            for op in [Op::Cw, Op::Ccw, Op::Half, Op::FlipH, Op::FlipV] {
                let off = h.app.turn_op_off(op);
                assert!(off.as_deref().is_some_and(|w| (w == words) == video), "{name} {lang} {op:?}: {off:?}");
            }
            // A sound file keeps its own reasons (Save as… sends to Convert…).
            for (what, off) in [("save", h.app.save_off()), ("save as", h.app.save_as_off()), ("editor", h.app.edit_off(None))] {
                assert!(off.as_deref().is_some_and(|w| (w == words) == video), "{name} {lang} {what}: {off:?}");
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

/// The app on `name` in the viewer while it opens, its player held before its tracks are read
/// (`held_on`); what lets it go on.
fn opening(h: &mut Harness, name: &str) -> std::sync::mpsc::Sender<()> {
    let shown = h.app.files().iter().find(|f| f.path.ends_with(name)).unwrap().path.clone();
    let (player, go) = crate::mpv_player::tests::held_on(crate::mpv::Input::File(format!("/{shown}").into()), &Default::default());
    h.app.activate(0);
    h.app.video = Some(crate::video::Playing::with(shown, player));
    h.frame(Vec::new());
    assert!(!h.app.video_without_picture(), "{name}: not held while opening");
    go
}

/// Ctrl + R, the menu's and the toolbar's turns while a video opens (SOLOAP, #446). With sound
/// only the turn goes once its tracks are read: nothing changed, nothing to do again with Ctrl + Y,
/// and what waited for the question about it is done. A video with a picture keeps its turn, and
/// the question.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn turned_while_it_opens() {
    use crate::transform::Op;
    use eframe::egui::{Key, Modifiers};
    if !can_play() || own_folder("video::sound_tests::turned_while_it_opens") {
        return;
    }
    let mut wrong = Vec::new();
    // The file, whether it has a picture, the turn from the keys or the menu, then Esc or not.
    for (name, picture) in [("a.mp4", false), ("a.mkv", false), ("b.mp4", true)] {
        for (menu, esc, back) in [(false, false, false), (true, false, false), (false, true, false), (false, false, true)] {
            let told = format!("{name}, menu {menu}, esc {esc}, back {back}");
            let dir = format!("sound-opening-{}-{menu}-{esc}-{back}", name.replace('.', "-"));
            let mut h = if picture {
                let dir = folder(&dir, &[]);
                std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), dir.join(name)).unwrap();
                let mut h = Harness::new(&dir);
                (h.app.i18n, h.keep_painted) = (crate::i18n::I18n::new("en"), true);
                h
            } else {
                app_on(&dir, name, 60)
            };
            h.until(|a| a.files().len() == 1, "the file listed");
            let go = opening(&mut h, name);
            if menu {
                h.app.act = Some(crate::actions::Act::Transform(Op::Half, None));
                h.frame(Vec::new());
            } else {
                h.key_with(Key::R, Modifiers::COMMAND);
            }
            h.frame(Vec::new());
            assert!(h.app.turn_unsaved() && h.visible(" Changed, not saved "), "{told}: not turned while opening");
            if esc {
                h.key(Key::Escape);
                h.frame(Vec::new());
                assert!(h.app.after_turn.is_some() && h.app.viewing.is_some(), "{told}: not asked");
            }
            if back {
                h.key_with(Key::Z, Modifiers::COMMAND);
                h.frame(Vec::new());
                assert!(!h.app.turn_unsaved(), "{told}: the turn not taken back");
            }
            go.send(()).unwrap();
            h.until_within(PLAYER_SECS, |a| a.viewing.is_none() || a.playing().is_some_and(|(_, p)| p.tracks_ready()), "the tracks read");
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            if back {
                h.key_with(Key::Y, Modifiers::COMMAND);
                h.frame(Vec::new());
            }
            let seen = (h.app.turn_unsaved(), h.visible(" Changed, not saved "), h.app.after_turn.is_some(), h.app.viewing.is_some());
            let right = (picture, picture, picture && esc, picture || !esc);
            if seen != right {
                wrong.push(format!("{told}: (changed, said, asked, in the viewer) {seen:?}, not {right:?}"));
            }
            h.app.video = None;
            assert!(crate::mpv::wait_closed(Duration::from_secs(PLAYER_SECS)), "a player still closing");
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Why Save, Save frame as…, Copy frame and the editor are off on a video with sound only
/// (SOLOSAL, #446): its words, not that the frame comes once it has opened, nor to turn it first.
/// While it opens, as on any video.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn why_its_frame_is_off() {
    if !can_play() || own_folder("video::sound_tests::why_its_frame_is_off") {
        return;
    }
    for name in ["a.mp4", "a.mkv"] {
        let mut h = app_on(&format!("sound-frame-{}", &name[2..]), name, 60);
        h.until(|a| a.files().len() == 1, "the file listed");
        let go = opening(&mut h, name);
        let reasons = |h: &Harness| [h.app.save_off(), h.app.save_as_off(), h.app.copy_image_off(), h.app.editor_off()].map(Option::unwrap);
        let said = |h: &Harness, ids: [&str; 4]| ids.map(|id| h.app.i18n.t(id));
        assert_eq!(reasons(&h), said(&h, ["off-save-played", "off-save-frame-wait", "off-copy-frame-wait", "off-edit-video"]), "{name}: while opening");
        go.send(()).unwrap();
        h.until_within(PLAYER_SECS, |a| a.playing().is_some_and(|(_, p)| p.tracks_ready()), "the tracks read");
        for lang in ["en", "it"] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            assert_eq!(reasons(&h), said(&h, ["video-sound-only"; 4]), "{name} {lang}");
        }
        h.app.video = None;
        assert!(crate::mpv::wait_closed(Duration::from_secs(PLAYER_SECS)), "a player still closing");
    }
}
