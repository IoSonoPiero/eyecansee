//! Keys of the viewer that did something else than their list says (#342, #343, #345), tried on
//! the app without a screen, each test in a folder of its own (`own_folder`).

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

/// Ctrl with +, - and 0 changes the size of the interface alone, also when Ctrl is up again before
/// the frame ends (a slow frame, as `Harness::key_with` makes it): a picture, a 360° panorama, a 3D
/// model and a drawing stay at their zoom. Without Ctrl they are zoomed.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_plus_leaves_the_zoom_of_the_viewer() {
    if own_folder("viewer_keys_tests::ctrl_plus_leaves_the_zoom_of_the_viewer") {
        return;
    }
    let mut h = showing("keys-ctrl-plus", "a.obj");
    let dir = folder("keys-ctrl-plus-pano", &[]);
    image::DynamicImage::new_rgb8(800, 400).save(dir.join("round.png")).unwrap();
    const PANORAMA: &str = "the panorama";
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
        for (key, size) in [(Key::Plus, 1.1), (Key::Plus, 1.2), (Key::Minus, 1.1), (Key::Num0, 1.0)] {
            let now = press(h, key, Modifiers::COMMAND);
            // A panorama keeps its angle of view: its zoom follows the pixels of the window, which here
            // is as many points at any size of the interface.
            let same = if name == PANORAMA { zoomed.1 * size } else { zoomed.1 };
            if now.0 != size || (now.1 / same - 1.0).abs() > 0.01 {
                wrong.push(format!("{name}, Ctrl and {key:?}: interface {}, zoom {} from {}", now.0, now.1, zoomed.1));
            }
        }
        let back = press(h, Key::Num0, Modifiers::NONE);
        assert!(back.0 == 1.0 && back.1 < zoomed.1, "{name}: 0 to {back:?}");
    };
    check(&mut h, "a.obj");
    for name in ["b.png", "c.dxf"] {
        open(&mut h, name);
        check(&mut h, name);
    }
    let mut h = Harness::new(&dir);
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let first = crate::pano::View { yaw: 0.0, pitch: 0.0, fov: FRAC_PI_2 };
    let pano = crate::pano::Pano { lon0: -PI, lon_span: TAU, lat_top: FRAC_PI_2, lat_span: PI, aspect: 2.0, first };
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0) && a.full.contains_key(&0), "the picture shown");
    let path = h.app.files()[0].path.clone();
    h.app.pano.read.insert(path, pano);
    h.frame(Vec::new());
    assert!(h.app.sphere_shown());
    check(&mut h, PANORAMA);
    assert!(wrong.is_empty(), "{wrong:#?}");
}
