//! Keys of the viewer that did something else than their list says (#342, #343, #345), tried on
//! the app without a screen, each test in a folder of its own (`own_folder`). In `slow_frame`, the
//! keys of the viewer and of the grid that look at Ctrl or Shift, in a frame that took long.

use eframe::egui::{self, Key, Modifiers};

use crate::audit_family_1::{Harness, folder, own_folder};

/// The viewer open on `name` in a folder of this run with a picture, a small 3D model (one
/// triangle, OBJ) and a drawing (one line, DXF).
pub(crate) fn showing(dir: &str, name: &str) -> Harness {
    let dir = folder(dir, &["b.png"]);
    std::fs::write(dir.join("a.obj"), "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    let line = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n0\nENDSEC\n0\nEOF\n";
    std::fs::write(dir.join("c.dxf"), line).unwrap();
    let mut h = Harness::new(&dir);
    open(&mut h, name);
    h
}

/// The viewer on `name`, once it is shown (a model read, or a picture or drawing drawn).
fn open(h: &mut Harness, name: &str) {
    let i = h.app.files().iter().position(|f| f.path.ends_with(name)).unwrap();
    h.app.activate(i);
    h.until(|a| a.viewed_mesh().is_some() || a.zoom_of == a.viewing, "the file shown");
}

/// The viewer on a picture all around, shown as a sphere.
fn panorama(dir: &str) -> Harness {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let dir = folder(dir, &[]);
    image::DynamicImage::new_rgb8(800, 400).save(dir.join("round.png")).unwrap();
    let mut h = Harness::new(&dir);
    let first = crate::pano::View { yaw: 0.0, pitch: 0.0, fov: FRAC_PI_2 };
    let pano = crate::pano::Pano { lon0: -PI, lon_span: TAU, lat_top: FRAC_PI_2, lat_span: PI, aspect: 2.0, first };
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0) && a.full.contains_key(&0), "the picture shown");
    let path = h.app.files()[0].path.clone();
    h.app.pano.read.insert(path, pano);
    h.frame(Vec::new());
    assert!(h.app.sphere_shown());
    h
}

/// M, and Measure is on.
fn measure(h: &mut Harness) {
    h.key(Key::M);
    h.frame(Vec::new());
    assert!(h.app.model.measure.on, "M did not start Measure");
}

/// #342: during the measure of a 3D model, which has no modes, D, A and G do nothing: the two
/// points clicked stay.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn d_a_g_keep_the_points_of_a_model() {
    if own_folder("viewer_keys_tests::d_a_g_keep_the_points_of_a_model") {
        return;
    }
    let mut h = showing("keys-342", "a.obj");
    measure(&mut h);
    let mode = h.app.model.measure.mode;
    for key in [Key::A, Key::G, Key::D] {
        h.app.model.measure.pts3 = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        h.key(key);
        h.frame(Vec::new());
        assert_eq!(h.app.model.measure.pts3.len(), 2, "{key:?} cleared the points measured on the model");
        assert!(h.app.model.measure.mode == mode, "{key:?} changed the mode on a model");
    }
}

/// #345: during the measure of a 3D model, where there is no area to close, Enter goes back to
/// the grid as without Measure; on a drawing with no area to close it does nothing, and
/// Measure stays on.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn enter_while_measuring() {
    if own_folder("viewer_keys_tests::enter_while_measuring") {
        return;
    }
    let mut h = showing("keys-345", "c.dxf");
    h.until(|a| a.measure_off().is_none(), "the drawing read");
    measure(&mut h);
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.viewing.is_some() && h.app.model.measure.on, "Enter on a drawing without an area to close left Measure or the viewer");

    open(&mut h, "a.obj");
    assert!(h.app.model.measure.on, "Measure went off from the drawing to the model");
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.viewing.is_none(), "Enter did not go back to the grid while measuring the model");
}

/// #343: in the viewer Shift+F5 does what F5 does, reads the folder again: it does not make the
/// thumbnails of the whole folder again (the menu's item is greyed out there).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn shift_f5_in_the_viewer() {
    if own_folder("viewer_keys_tests::shift_f5_in_the_viewer") {
        return;
    }
    let mut h = Harness::new(&folder("keys-343", &["a.png", "b.png"]));
    h.until(|_| crate::thumbcache::stats().0 == 2, "the two thumbnails in the cache");
    // No frames after the key: the grid would make the thumbnails again. The cache's writer does
    // its jobs in order: once an empty forget is done (as `purge` waits), what the key sent is done.
    // The modifiers held come as their own event: `global_keys` reads Shift from them.
    let after = |h: &mut Harness, key: Key, modifiers: Modifiers| {
        let ev = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        h.frame(vec![egui::Event::ModifiersChanged(modifiers), ev(true), ev(false)]);
        let (tx, rx) = std::sync::mpsc::channel();
        crate::thumbcache::forget("", Vec::new(), move || {
            let _ = tx.send(());
        });
        rx.recv_timeout(std::time::Duration::from_secs(10)).expect("the cache's writer done");
        let n = crate::thumbcache::stats().0;
        h.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
        n
    };
    // In the grid Shift+F5 takes them from the cache, as the menu's item.
    assert_eq!(after(&mut h, Key::F5, Modifiers::SHIFT), 0, "Shift+F5 in the grid kept the thumbnails in the cache");
    h.until(|_| crate::thumbcache::stats().0 == 2, "the two thumbnails made again");
    h.app.activate(1);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    assert_eq!(after(&mut h, Key::F5, Modifiers::NONE), 2, "F5 alone took thumbnails from the cache");
    assert_eq!(after(&mut h, Key::F5, Modifiers::SHIFT), 2, "Shift+F5 in the viewer took the thumbnails of the folder from the cache");
    h.frame(Vec::new());
    assert_eq!(h.app.viewing, Some(1), "Shift+F5 in the viewer left the picture open");
}

/// M1 (24/11): a drawing opened after a 3D model, with the grid in between, can be measured
/// as one opened first: its drawing is read again.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_drawing_after_a_model_can_be_measured() {
    if own_folder("viewer_keys_tests::a_drawing_after_a_model_can_be_measured") {
        return;
    }
    for (k, (measuring, back)) in [(false, Key::Escape), (false, Key::Enter), (true, Key::Escape), (true, Key::Enter)].into_iter().enumerate() {
        let mut h = showing(&format!("keys-m1-{k}"), "a.obj");
        if measuring {
            measure(&mut h);
        }
        // With Measure on, the first Esc closes Measure, the second the viewer.
        for _ in 0..2 {
            if h.app.viewing.is_some() {
                h.key(back);
                h.frame(Vec::new());
            }
        }
        h.until(|a| a.viewing.is_none(), "back to the grid");
        open(&mut h, "c.dxf");
        let wait = crate::test_wait::Wait::within(60);
        while h.app.measure_off().is_some() && !wait.over() {
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(h.app.measure_off().is_none(), "measuring {measuring}, back with {back:?}: the drawing opened after the model cannot be measured (Measure on: {})", h.app.model.measure.on);
    }
}

/// #374: on a video without chapters Ctrl + Page Down and Up go to the next and previous file, as
/// Page Down and Up alone (with chapters they are the chapters').
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_page_down_on_a_video_without_chapters_changes_file() {
    if own_folder("viewer_keys_tests::ctrl_page_down_on_a_video_without_chapters_changes_file") {
        return;
    }
    let dir = folder("keys-374", &[]);
    for name in ["a.mp4", "b.mp4"] {
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), dir.join(name)).unwrap();
    }
    let mut h = Harness::new(&dir);
    h.app.settings.video_mute = true;
    h.app.viewing = Some(0);
    h.frame(Vec::new());
    h.key_with(Key::PageDown, Modifiers::COMMAND);
    h.until(|a| a.viewing == Some(1), "Ctrl + Page Down to the next file");
    h.key_with(Key::PageUp, Modifiers::COMMAND);
    h.until(|a| a.viewing == Some(0), "Ctrl + Page Up to the previous file");
}

/// The keys of an audio file speak of the file, not of a video (audit G.4): the chapter row of
/// `hint-audio` was copied from `hint-video`.
#[test]
fn audio_keys_say_no_video() {
    for ftl in [include_str!("../locales/en.ftl"), include_str!("../locales/it.ftl")] {
        // In groups (TKG): its own, and the other files' of a video and a sound.
        for id in ["hint-audio-play = ", "hint-audio-volume = ", "hint-media-files = "] {
            let audio = ftl.lines().find(|l| l.starts_with(id)).expect(id);
            assert!(!audio.to_lowercase().contains("video"), "{audio}");
        }
    }
}

/// Ctrl with +, - and 0 zooms what is open as without it, also when Ctrl is up again before the frame ends (a
/// slow frame, as `Harness::key_with` makes it) and with the keyboard on a control: a picture, a 360° panorama,
/// a 3D model and a drawing. The interface stays as it is. Under the Options nothing changes, as before: they
/// keep the keys from what is under them, and from egui (`App::asking_keys`); with the keyboard on one of their
/// controls, which has the keys, and in the grid, it is the size of the interface.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_plus_zooms_the_file() {
    if own_folder("viewer_keys_tests::ctrl_plus_zooms_the_file") {
        return;
    }
    let mut h = showing("keys-ctrl-plus", "a.obj");
    let mut wrong = Vec::new();
    let mut check = |h: &mut Harness, name: &str| {
        let press = |h: &mut Harness, key, modifiers| {
            h.key_with(key, modifiers);
            (0..2).for_each(|_| h.frame(Vec::new()));
            (h.ctx.zoom_factor(), h.app.zoom_shown)
        };
        let start = h.app.zoom_shown;
        let zoomed = press(h, Key::Plus, Modifiers::NONE);
        assert!(zoomed.0 == 1.0 && zoomed.1 > start * 1.1, "{name}: + from {start} to {zoomed:?}");
        let mut before = zoomed.1;
        for (key, larger) in [(Key::Plus, true), (Key::Plus, true), (Key::Minus, false), (Key::Num0, false)] {
            let now = press(h, key, Modifiers::COMMAND);
            if now.0 != 1.0 || now.1 == before || (now.1 > before) != larger {
                wrong.push(format!("{name}, Ctrl and {key:?}: interface {}, zoom {} from {before}", now.0, now.1));
            }
            before = now.1;
        }
        h.ctx.memory_mut(|m| m.request_focus(eframe::egui::Id::unique("a control")));
        if press(h, Key::Plus, Modifiers::COMMAND).1 <= before {
            wrong.push(format!("{name}: Ctrl and + with the keyboard on a control"));
        }
        h.ctx.memory_mut(|m| m.surrender_focus(eframe::egui::Id::unique("a control")));
        press(h, Key::Num0, Modifiers::COMMAND);
        h.app.options = true;
        h.frame(Vec::new());
        let under = (h.ctx.zoom_factor(), h.app.zoom_shown);
        for key in [Key::Plus, Key::Minus, Key::Num0] {
            let now = press(h, key, Modifiers::COMMAND);
            if now != under {
                wrong.push(format!("{name}, Ctrl and {key:?} under the Options: {now:?} from {under:?}"));
            }
        }
        // The keyboard on a control of the Options, for the frame of the key: egui has it, not the file.
        let on_control = |h: &mut Harness, key| {
            h.ctx.memory_mut(|m| m.request_focus(eframe::egui::Id::unique("a control")));
            press(h, key, Modifiers::COMMAND).0
        };
        let interface = [on_control(h, Key::Plus), on_control(h, Key::Num0)];
        let after = (h.ctx.zoom_factor(), h.app.zoom_shown);
        if interface != [1.1, 1.0] || after != under {
            wrong.push(format!("{name}, on a control of the Options: interface {interface:?}, {after:?} from {under:?}"));
        }
        h.app.options = false;
        h.frame(Vec::new());
        press(h, Key::Plus, Modifiers::NONE);
        let back = press(h, Key::Num0, Modifiers::NONE);
        assert!(back.0 == 1.0 && back.1 < zoomed.1, "{name}: 0 to {back:?}");
    };
    check(&mut h, "a.obj");
    for name in ["b.png", "c.dxf"] {
        open(&mut h, name);
        check(&mut h, name);
    }
    // No file open: the size of the interface.
    h.app.close_viewer();
    h.frame(Vec::new());
    let mut grid = Vec::new();
    for key in [Key::Plus, Key::Plus, Key::Minus, Key::Num0] {
        h.key_with(key, Modifiers::COMMAND);
        h.frame(Vec::new());
        grid.push(h.ctx.zoom_factor());
    }
    assert_eq!(grid, [1.1, 1.2, 1.1, 1.0], "Ctrl with +, +, - and 0 in the grid");
    let mut h = panorama("keys-ctrl-plus-pano");
    check(&mut h, "the panorama");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// CTRLAL: a key does the same whether the program keeps up or not. In a frame that took long the
/// window gives all at once what was pressed and let go meanwhile, and egui's `modifiers` are Ctrl
/// and Shift as they are when the frame ends (the last `ModifiersChanged`), not as they were when
/// the key went down: only the key's own event says that. As fixed for Ctrl with +, - and 0
/// (`viewer::plain_press`). One test for each key; each presses it three ways (`quick`, `slow`,
/// `then`) and says every way that went wrong.
mod slow_frame {
    mod mouse;

    use std::sync::Arc;

    use eframe::egui::{Event, Key, Modifiers};

    use super::showing;
    use crate::audit_family_1::{Harness, folder, own_folder};

    const NONE: Modifiers = Modifiers::NONE;
    const CTRL: Modifiers = Modifiers::COMMAND;
    const SHIFT: Modifiers = Modifiers::SHIFT;

    fn key(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
    }

    /// `k` pressed and let go with `held` down (nothing, Ctrl or Shift), all in one frame: `held`
    /// is up again before the frame ends. The events as the window gives them: the modifiers
    /// with an event of their own, and on the key's.
    fn slow(k: Key, held: Modifiers) -> Vec<Vec<Event>> {
        let mut events = vec![key(k, true, held), key(k, false, held)];
        if held != NONE {
            events.insert(0, Event::ModifiersChanged(held));
            events.push(Event::ModifiersChanged(NONE));
        }
        vec![events]
    }

    /// The events of `slow`, a frame for each: the program keeps up. What this does is what the key does.
    fn quick(k: Key, held: Modifiers) -> Vec<Vec<Event>> {
        slow(k, held).remove(0).into_iter().map(|e| vec![e]).collect()
    }

    /// `k` alone, pressed and let go, and `after` (Ctrl or Shift) pressed before the same frame ends,
    /// as for the key that comes next; let go in the frame after.
    fn then(k: Key, after: Modifiers) -> Vec<Vec<Event>> {
        vec![vec![key(k, true, NONE), key(k, false, NONE), Event::ModifiersChanged(after)], vec![Event::ModifiersChanged(NONE)]]
    }

    /// Each of `cases` (what is pressed, its frames, what it must do) given to the program as
    /// `reset` leaves it, and a frame more; `seen` reads what it did. Every case is tried, and the
    /// wrong ones are said together.
    fn check<T: PartialEq + std::fmt::Debug>(h: &mut Harness, cases: Vec<(String, Vec<Vec<Event>>, T)>, reset: impl Fn(&mut Harness), seen: impl Fn(&Harness) -> T) {
        let mut wrong = Vec::new();
        for (what, frames, wanted) in cases {
            reset(h);
            h.frame(Vec::new());
            frames.into_iter().for_each(|events| h.frame(events));
            h.frame(Vec::new());
            let got = seen(h);
            if got != wanted {
                wrong.push(format!("{what}: {got:?}, not {wanted:?}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// M turns Measure on and off; Ctrl + M is no key of the viewer.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn m_of_measure() {
        if own_folder("viewer_keys_tests::slow_frame::m_of_measure") {
            return;
        }
        let mut h = showing("slow-m-measure", "c.dxf");
        h.until(|a| a.measure_off().is_none(), "the drawing read");
        let cases = vec![
            ("M".to_string(), quick(Key::M, NONE), true),
            ("M, in a slow frame".to_string(), slow(Key::M, NONE), true),
            ("Ctrl + M".to_string(), quick(Key::M, CTRL), false),
            ("Ctrl + M, Ctrl up before the slow frame ends".to_string(), slow(Key::M, CTRL), false),
            ("M, then Ctrl down before the slow frame ends".to_string(), then(Key::M, CTRL), true),
        ];
        check(&mut h, cases, |h| h.app.model.measure.on = false, |h| h.app.model.measure.on);
    }

    /// Without libmpv, ffmpeg or a sound output (mpv leaves the sound track off, and M does nothing)
    /// the tests on a video are skipped, as `dc9_m_during_the_frames_back_is_kept`: said here.
    fn no_video() -> bool {
        let why = if !crate::mpv::available() {
            Some("no libmpv".to_string())
        } else {
            crate::test_skip::ffmpeg_lacks(&["libx264", "libopus"]).or_else(|| (!crate::mpv::tests::sound_output()).then(|| "no sound output".to_string()))
        };
        why.inspect(|why| crate::test_skip::skip(why)).is_some()
    }

    /// The viewer on a clip with sound made with ffmpeg, quiet throughout (volume 0) and paused.
    fn on_video(dir: &str) -> Harness {
        let dir = folder(dir, &[]);
        let made = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=4:s=160x120:r=10", "-f", "lavfi", "-i", "sine=d=4", "-c:v", "libx264", "-c:a", "libopus"])
            .arg(dir.join("clip.mkv"))
            .status()
            .is_ok_and(|s| s.success());
        assert!(made, "ffmpeg made no video");
        let mut h = Harness::new(&dir);
        (h.app.settings.video_mute, h.app.settings.video_volume) = (true, 0);
        let path = h.app.files()[0].path.clone();
        h.app.viewing = Some(0);
        h.until_within(crate::audit_family_1::PLAYER_SECS, |a| a.player_of(&path).is_some_and(|p| p.has_audio()), "the video open, with its sound");
        h.app.player_of(&path).unwrap().pause();
        h
    }

    /// On a video M turns the sound off and on; Ctrl + M is no key of the viewer.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn m_of_the_sound() {
        if no_video() || own_folder("viewer_keys_tests::slow_frame::m_of_the_sound") {
            return;
        }
        let mut h = on_video("slow-m-sound");
        // `true`: the sound went from off to on.
        let cases = vec![
            ("M".to_string(), quick(Key::M, NONE), true),
            ("M, in a slow frame".to_string(), slow(Key::M, NONE), true),
            ("Ctrl + M".to_string(), quick(Key::M, CTRL), false),
            ("Ctrl + M, Ctrl up before the slow frame ends".to_string(), slow(Key::M, CTRL), false),
            ("M, then Ctrl down before the slow frame ends".to_string(), then(Key::M, CTRL), true),
        ];
        check(&mut h, cases, |h| h.app.settings.video_mute = true, |h| !h.app.settings.video_mute);
        assert_eq!(h.app.viewing, Some(0), "the video is still the one shown");
    }

    /// On a drawing with layouts L is the next sheet, Shift + L the one before, Ctrl + L the panel
    /// of the layers. A drawing of one line, given two layouts: from the first of them (sheet 1 of
    /// 0, 1 and 2) the next is 2 and the one before is 0.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn l_of_the_sheets() {
        if own_folder("viewer_keys_tests::slow_frame::l_of_the_sheets") {
            return;
        }
        let mut h = showing("slow-l", "c.dxf");
        h.until(|a| a.measure_off().is_none(), "the drawing read");
        let current = h.app.viewing.unwrap();
        let path = h.app.files()[current].path.clone();
        let read = h.app.model.cad.drawings[&path].clone();
        let layouts = crate::cad::Drawing { sheets: vec![("A".to_string(), read.clone()), ("B".to_string(), read.clone())], ..(*read).clone() };
        h.app.model.cad.drawings.insert(path.clone(), Arc::new(layouts));
        h.frame(Vec::new());
        assert!(h.app.cad_has_sheets(current) && h.app.cad_layers_off().is_none(), "the drawing has no sheets, or no layers to show");
        // The sheet shown, and whether the panel of the layers is open.
        let cases = vec![
            ("L".to_string(), quick(Key::L, NONE), (2, false)),
            ("L, in a slow frame".to_string(), slow(Key::L, NONE), (2, false)),
            ("Shift + L".to_string(), quick(Key::L, SHIFT), (0, false)),
            ("Shift + L, Shift up before the slow frame ends".to_string(), slow(Key::L, SHIFT), (0, false)),
            ("L, then Shift down before the slow frame ends".to_string(), then(Key::L, SHIFT), (2, false)),
            ("L, then Ctrl down before the slow frame ends".to_string(), then(Key::L, CTRL), (2, false)),
            ("Ctrl + L".to_string(), quick(Key::L, CTRL), (1, true)),
            ("Ctrl + L, Ctrl up before the slow frame ends".to_string(), slow(Key::L, CTRL), (1, true)),
        ];
        let reset = |h: &mut Harness| {
            h.app.model.cad.sheet = (path.clone(), 1);
            h.app.model.cad.panel = false;
            h.blur();
        };
        check(&mut h, cases, reset, |h| (h.app.cad_sheet(&path), h.app.model.cad.panel));
        assert_eq!(h.app.viewing, Some(current), "the drawing is still the one shown");
    }

    /// On a 3D model the arrows turn it, a tap as a key held; with Ctrl they do not. The last case of
    /// each arrow: it goes down alone and is still down when Ctrl goes down, before the frame ends.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn arrows_of_a_model() {
        if own_folder("viewer_keys_tests::slow_frame::arrows_of_a_model") {
            return;
        }
        let mut h = showing("slow-arrows", "a.obj");
        let shown = h.app.viewing;
        let start = crate::render3d::View::default().turned;
        let mut cases = Vec::new();
        for k in [Key::ArrowRight, Key::ArrowLeft, Key::ArrowUp, Key::ArrowDown] {
            let held_then_ctrl = vec![vec![key(k, true, NONE), Event::ModifiersChanged(CTRL)], vec![key(k, false, CTRL)], vec![Event::ModifiersChanged(NONE)]];
            cases.extend([
                (format!("{k:?}"), quick(k, NONE), true),
                (format!("{k:?}, in a slow frame"), slow(k, NONE), true),
                (format!("Ctrl + {k:?}"), quick(k, CTRL), false),
                (format!("Ctrl + {k:?}, Ctrl up before the slow frame ends"), slow(k, CTRL), false),
                (format!("{k:?} held, then Ctrl down before the slow frame ends"), held_then_ctrl, true),
            ]);
        }
        // `true`: the model turned.
        check(&mut h, cases, |h| h.app.model.view = crate::render3d::View::default(), |h| h.app.model.view.turned != start);
        assert_eq!(h.app.viewing, shown, "the model is still the one shown");
        // By as much as in a frame that keeps up, however long this one was.
        let step = h.ctx.input(|i| i.predicted_dt) * crate::model_view::TURN_SPEED;
        let mut one = crate::render3d::View::default();
        one.turn(step, 0.0);
        let mut now = h.ctx.input(|i| i.time);
        for late in [step.into(), 0.3, 5.0] {
            h.app.model.view = crate::render3d::View::default();
            now += late;
            h.clock = Some(now);
            h.frame(slow(Key::ArrowRight, NONE).remove(0));
            assert_eq!(h.app.model.view.turned, one.turned, "a tap in a frame {late} s after the one before");
        }
    }

    /// The grid on a folder of three pictures, the keyboard on the first.
    fn grid(dir: &str) -> Harness {
        let mut h = Harness::new(&folder(dir, &["a.png", "b.png", "c.png"]));
        h.until(|a| a.files().len() == 3, "the three pictures listed");
        h.frame(Vec::new());
        h
    }

    /// The grid as at the start of each case: the keyboard on the first picture, nothing marked, no
    /// box of the letters.
    fn first(h: &mut Harness) {
        (h.app.cursor, h.app.up_selected, h.app.selected, h.app.anchor, h.app.focus) = (true, false, 0, 0, crate::Focus::Grid);
        h.app.marked.clear();
        h.app.names.jump = None;
    }

    /// In the grid Ctrl + A marks everything; A alone is a letter of the name to go to, and marks
    /// nothing (it comes with its text, as the window gives a letter typed).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_a_in_the_grid() {
        if own_folder("viewer_keys_tests::slow_frame::ctrl_a_in_the_grid") {
            return;
        }
        let mut h = grid("slow-ctrl-a");
        let letter = || Event::Text("a".to_string());
        let cases = vec![
            ("Ctrl + A".to_string(), quick(Key::A, CTRL), 3),
            ("Ctrl + A, Ctrl up before the slow frame ends".to_string(), slow(Key::A, CTRL), 3),
            ("A".to_string(), vec![vec![key(Key::A, true, NONE), letter()], vec![key(Key::A, false, NONE)]], 0),
            ("A, in a slow frame".to_string(), vec![vec![key(Key::A, true, NONE), letter(), key(Key::A, false, NONE)]], 0),
            (
                "A, then Ctrl down before the slow frame ends".to_string(),
                vec![vec![key(Key::A, true, NONE), letter(), key(Key::A, false, NONE), Event::ModifiersChanged(CTRL)], vec![Event::ModifiersChanged(NONE)]],
                0,
            ),
        ];
        // How many are marked.
        check(&mut h, cases, first, |h| h.app.marked.len());
    }

    /// Not one of the keys CTRLAL asked about, read on the same lines as Ctrl + A (`grid_keys`): in
    /// the grid Shift and an arrow mark from where the keyboard was to where it goes, an arrow
    /// alone moves and marks nothing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn shift_and_the_arrows_in_the_grid() {
        if own_folder("viewer_keys_tests::slow_frame::shift_and_the_arrows_in_the_grid") {
            return;
        }
        let mut h = grid("slow-shift-arrows");
        let k = Key::ArrowRight;
        // The picture with the keyboard, and how many are marked.
        let cases = vec![
            ("Shift + →".to_string(), quick(k, SHIFT), (1, 2)),
            ("Shift + →, Shift up before the slow frame ends".to_string(), slow(k, SHIFT), (1, 2)),
            ("→".to_string(), quick(k, NONE), (1, 0)),
            ("→, in a slow frame".to_string(), slow(k, NONE), (1, 0)),
            ("→, then Shift down before the slow frame ends".to_string(), then(k, SHIFT), (1, 0)),
        ];
        check(&mut h, cases, first, |h| (h.app.selected, h.app.marked.len()));
    }

    /// Shift and End as Shift and the arrows, read with them.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn shift_and_end_in_the_grid() {
        if own_folder("viewer_keys_tests::slow_frame::shift_and_end_in_the_grid") {
            return;
        }
        let mut h = grid("slow-shift-end");
        let cases = vec![
            ("Shift + End".to_string(), quick(Key::End, SHIFT), (2, 3)),
            ("Shift + End, Shift up before the slow frame ends".to_string(), slow(Key::End, SHIFT), (2, 3)),
            ("End, then Shift down before the slow frame ends".to_string(), then(Key::End, SHIFT), (2, 0)),
        ];
        check(&mut h, cases, first, |h| (h.app.selected, h.app.marked.len()));
    }

    /// Delete asks for the trash, Shift + Delete for good: what the window that asks says. Nothing
    /// is deleted: it is never answered.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn delete_and_shift_delete() {
        if own_folder("viewer_keys_tests::slow_frame::delete_and_shift_delete") {
            return;
        }
        let mut h = grid("slow-delete");
        // The harness deletes for good with Delete too.
        h.app.settings.local_permanent = false;
        // Whether it asks for good; `None`: it does not ask.
        let cases = vec![
            ("Delete".to_string(), quick(Key::Delete, NONE), Some(false)),
            ("Delete, in a slow frame".to_string(), slow(Key::Delete, NONE), Some(false)),
            ("Delete, then Shift down before the slow frame ends".to_string(), then(Key::Delete, SHIFT), Some(false)),
            ("Shift + Delete".to_string(), quick(Key::Delete, SHIFT), Some(true)),
            ("Shift + Delete, Shift up before the slow frame ends".to_string(), slow(Key::Delete, SHIFT), Some(true)),
        ];
        let reset = |h: &mut Harness| {
            h.app.delete_restore.delete_confirm = None;
            first(h);
        };
        check(&mut h, cases, reset, |h| h.app.delete_restore.delete_confirm.as_ref().map(|d| d.how() == crate::source::Deletion::Permanent));
        h.app.delete_restore.delete_confirm = None;
        assert_eq!(h.app.files().len(), 3, "a picture is gone");
    }

    /// F5 reads the folder again and keeps the thumbnails; Shift + F5 in the grid takes them from the
    /// cache, to make them again. How many the cache holds after the key, as in `shift_f5_in_the_viewer`.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn f5_and_shift_f5() {
        if own_folder("viewer_keys_tests::slow_frame::f5_and_shift_f5") {
            return;
        }
        let mut h = grid("slow-f5");
        let mut wrong = Vec::new();
        for (what, frames, wanted) in [
            ("F5, in a slow frame", slow(Key::F5, NONE), 3),
            ("F5, then Shift down before the slow frame ends", then(Key::F5, SHIFT), 3),
            ("Shift + F5, Shift up before the slow frame ends", slow(Key::F5, SHIFT), 0),
        ] {
            // The folder read again after the key before: until then Shift + F5 has nothing to take
            // away. Its thumbnails shown too: one still being read would be made and saved again.
            h.until(|a| a.files().len() == 3 && a.thumbs.len() == 3 && crate::thumbcache::stats().0 == 3, "the three pictures listed, their thumbnails shown and in the cache");
            h.frame(frames[0].clone());
            let (tx, rx) = std::sync::mpsc::channel();
            crate::thumbcache::forget("", Vec::new(), move || {
                let _ = tx.send(());
            });
            rx.recv_timeout(std::time::Duration::from_secs(crate::test_wait::SECS)).expect("the cache's writer done");
            let got = crate::thumbcache::stats().0;
            if got != wanted {
                wrong.push(format!("{what}: {got} thumbnails left, not {wanted}"));
            }
            h.frame(vec![Event::ModifiersChanged(NONE)]);
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Ctrl + 2 the list; AltGr + 2 (Ctrl + Alt on Windows) writes a character on some keyboards, and
    /// is no key of the grid.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_2_in_the_grid() {
        use crate::grid_list::View;
        if own_folder("viewer_keys_tests::slow_frame::ctrl_2_in_the_grid") {
            return;
        }
        let mut h = grid("slow-ctrl-2");
        let alt_gr = CTRL | Modifiers::ALT;
        let ctrl_then = |after| vec![vec![Event::ModifiersChanged(CTRL), key(Key::Num2, true, CTRL), key(Key::Num2, false, CTRL), Event::ModifiersChanged(after)], vec![Event::ModifiersChanged(NONE)]];
        let cases = vec![
            ("Ctrl + 2".to_string(), quick(Key::Num2, CTRL), View::Details),
            ("Ctrl + 2, Ctrl up before the slow frame ends".to_string(), slow(Key::Num2, CTRL), View::Details),
            ("Ctrl + 2, then Shift down before the slow frame ends".to_string(), ctrl_then(SHIFT), View::Details),
            ("2, then Ctrl down before the slow frame ends".to_string(), then(Key::Num2, CTRL), View::Grid),
            ("AltGr + 2".to_string(), quick(Key::Num2, alt_gr), View::Grid),
            ("AltGr + 2, AltGr up before the slow frame ends".to_string(), slow(Key::Num2, alt_gr), View::Grid),
        ];
        check(&mut h, cases, |h| h.app.settings.view = View::Grid, |h| h.app.settings.view);
    }

    /// With the box of the letters open ("a"): the arrows go through the names that match, Backspace
    /// takes a letter back, Esc closes it; with Shift the arrows are the grid's.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn keys_of_the_box_of_the_letters() {
        if own_folder("viewer_keys_tests::slow_frame::keys_of_the_box_of_the_letters") {
            return;
        }
        let mut h = Harness::new(&folder("slow-letters", &["a1.png", "a2.png", "b.png"]));
        h.until(|a| a.files().len() == 3, "the three pictures listed");
        h.frame(Vec::new());
        let dir = h.app.dir.clone();
        // On a2: the arrows of the box go round to a1, those of the grid on to b.
        let reset = |h: &mut Harness| {
            if h.app.dir != dir {
                h.app.set_dir(dir.clone());
                h.until(|a| a.files().len() == 3, "the folder listed again");
            }
            first(h);
            (h.app.selected, h.app.anchor) = (1, 1);
            h.app.names.jump = Some(crate::name_match::Jump { text: "a".into(), last: h.ctx.input(|i| i.time), ..Default::default() });
        };
        // The item selected, how many are marked, whether the box is open and the folder the same.
        let cases = vec![
            ("↓".to_string(), quick(Key::ArrowDown, NONE), (0, 0, true, true)),
            ("↓, then Shift down before the slow frame ends".to_string(), then(Key::ArrowDown, SHIFT), (0, 0, true, true)),
            ("↑, then Shift down before the slow frame ends".to_string(), then(Key::ArrowUp, SHIFT), (0, 0, true, true)),
            ("Shift + ↓".to_string(), quick(Key::ArrowDown, SHIFT), (2, 2, true, true)),
            ("Shift + ↓, Shift up before the slow frame ends".to_string(), slow(Key::ArrowDown, SHIFT), (2, 2, true, true)),
            ("Esc, then Ctrl down before the slow frame ends".to_string(), then(Key::Escape, CTRL), (1, 0, false, true)),
            ("Backspace".to_string(), quick(Key::Backspace, NONE), (1, 0, false, true)),
            ("Backspace, then Shift down before the slow frame ends".to_string(), then(Key::Backspace, SHIFT), (1, 0, false, true)),
        ];
        check(&mut h, cases, reset, |h| (h.app.selected, h.app.marked.len(), h.app.names.jump.is_some(), h.app.dir == dir));
    }
}
