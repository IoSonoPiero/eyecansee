//! The wheel and Space over a file the viewer does not show (#446): a damaged file, a PDF or a
//! video whose engine is offered in its place. With the wheel set to change image it changes file
//! as over a picture, and Space on a video without its engine goes to the next file; the card that
//! offers the engine stays shown until then. And what the Keys button lists over a video, on its
//! card and playing. Tried on the app without a screen, each test in a folder of its own
//! (`own_folder`).

use eframe::egui::{self, Key, Modifiers};

#[cfg(debug_assertions)]
use crate::audit_family_1::own_folder_with;
use crate::audit_family_1::{Harness, folder, own_folder};

/// A folder of this run with `a.png`, `name` (written with `bytes`) and `c.png`, the viewer open
/// on `name` with the wheel set as `wheel_zoom`.
fn among_pictures(dir: &str, name: &str, bytes: &[u8], wheel_zoom: bool) -> Harness {
    let dir = folder(dir, &["a.png", "c.png"]);
    std::fs::write(dir.join(name), bytes).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 3, "the three files listed");
    h.app.settings.wheel_zoom = wheel_zoom;
    h.app.i18n = crate::i18n::I18n::new("en");
    h.keep_painted = true;
    h.app.activate(1);
    h
}

/// One notch of the mouse wheel over the middle of the viewer: down (`-1`) is the next file,
/// up (`1`) the previous one, when the wheel changes image.
fn wheel(h: &mut Harness, y: f32) {
    let over = egui::Event::PointerMoved(egui::pos2(640.0, 400.0));
    h.frame(vec![over.clone()]);
    let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, y), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE };
    h.frame(vec![over, wheel]);
}

/// A text starting so was painted in the last frame.
fn painted(h: &Harness, start: &str) -> bool {
    h.painted.iter().any(|(t, _)| t.starts_with(start))
}

/// The wheel, set to change image, over the card shown in place of file 1: down to the next
/// file, and from file 1 again, up to the previous one. `card` is the start of the card's text,
/// still shown after a notch of the wheel set to zoom (which stays on the file).
fn the_wheel_passes(h: &mut Harness, card: &str) {
    h.frame(Vec::new());
    assert!(painted(h, card), "no card {card:?}: {:?}", h.painted.iter().map(|(t, _)| t).collect::<Vec<_>>());
    h.app.settings.wheel_zoom = true;
    wheel(h, -1.0);
    assert_eq!(h.app.viewing, Some(1), "the wheel set to zoom changed file");
    assert!(painted(h, card), "the card gone after the wheel set to zoom");
    h.app.settings.wheel_zoom = false;
    wheel(h, -1.0);
    h.until(|a| a.viewing == Some(2), "the wheel down to the next file");
    h.app.activate(1);
    h.frame(Vec::new());
    wheel(h, 1.0);
    h.until(|a| a.viewing == Some(0), "the wheel up to the previous file");
}

/// #446: a damaged picture shows the start of its error; the wheel set to change image passes it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_wheel_passes_a_damaged_file() {
    if own_folder("viewer_card_tests::the_wheel_passes_a_damaged_file") {
        return;
    }
    // Not a picture at all: made up, named as one.
    let mut h = among_pictures("card-wheel-damaged", "b.png", b"not a picture, made up for the test", false);
    h.until(|a| matches!(a.full.get(&1), Some(Err(_))), "the damaged file read");
    let start = h.app.viewer_error().expect("no error for the damaged file").chars().take(6).collect::<String>();
    assert!(!start.is_empty(), "an error without a word: any text would be its card");
    the_wheel_passes(&mut h, &start);
}

/// #446: a PDF without the PDF engine shows the card that offers it; the wheel set to change image
/// passes it, and the card stays while the PDF is shown.
#[cfg(feature = "pdf")]
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_wheel_passes_a_pdf_without_its_engine() {
    if own_folder("viewer_card_tests::the_wheel_passes_a_pdf_without_its_engine") {
        return;
    }
    if crate::component::PDF.is_none() {
        return;
    }
    let mut h = among_pictures("card-wheel-pdf", "b.pdf", &crate::pdf::fake::file(1, None), false);
    h.until(|a| matches!(a.full.get(&1), Some(Err(e)) if crate::pdf::is_missing(e)), "the viewer: the engine missing");
    the_wheel_passes(&mut h, "Viewing PDF documents needs the PDF engine");
}

/// #446: a video without the video engine shows the card that offers it: the wheel set to change
/// image passes it, and so does Space, which on a video that plays plays and pauses it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
// Only in debug builds: `EYECANSEE_NO_MPV` leaves libmpv out only there (`mpv_load::load`); in
// release, on a computer with libmpv, the video would play.
#[cfg(debug_assertions)]
fn the_wheel_and_space_pass_a_video_without_its_engine() {
    // libmpv not loaded, as on a computer without it.
    if own_folder_with("viewer_card_tests::the_wheel_and_space_pass_a_video_without_its_engine", &[("EYECANSEE_NO_MPV", std::ffi::OsStr::new("1"))]) {
        return;
    }
    if crate::component::VIDEO.is_none() {
        return;
    }
    // Never played: only its name says it is a video.
    let mut h = among_pictures("card-wheel-video", "b.mp4", b"made up for the test", false);
    h.until(|a| a.video.is_some(), "the video opened");
    assert!(!h.app.engine(), "the video engine is there");
    let card = h.app.i18n.t("video-component-title");
    the_wheel_passes(&mut h, &card);
    h.app.activate(1);
    h.until(|a| a.video.is_some(), "the video opened again");
    h.frame(Vec::new());
    h.key(Key::Space);
    h.until(|a| a.viewing == Some(2), "Space to the next file");
}

/// #446, the Keys button over a video or a sound without the video engine: only the keys that do
/// something there (the chat, 21/12), in both languages. Space among the keys to the other files
/// ("→, Space, Page Down: next", as on a drawing), not as pause and play; none of the playback and
/// the volume, which reach no player; no double click, which does nothing on the card; on the
/// video its turns and their save, which work there (Ctrl + R turns it), without the frame's
/// rows (no frame to save or copy); none of them, and not their group, on a video that is not
/// turned (an AVI, an MP4 in a trash), where Ctrl + R does nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
// Only in debug builds, as `the_wheel_and_space_pass_a_video_without_its_engine`.
#[cfg(debug_assertions)]
fn keys_of_a_video_without_its_engine() {
    if own_folder_with("viewer_card_tests::keys_of_a_video_without_its_engine", &[("EYECANSEE_NO_MPV", std::ffi::OsStr::new("1"))]) {
        return;
    }
    if crate::component::VIDEO.is_none() {
        return;
    }
    let video = ("hint-video-play", "hint-video-volume");
    let trash = format!("card-keys-trash/{}", crate::trash::TRASH_DIR);
    // The folder, the file, the lists of its player and whether Ctrl + R turns it.
    let cases = [("card-keys-video", "b.mp4", video, true), ("card-keys-avi", "b.avi", video, false), (trash.as_str(), "b.mp4", video, false), ("card-keys-sound", "b.mp3", ("hint-audio-play", "hint-audio-volume"), false)];
    for (dir, name, (playback, volume), turns) in cases {
        // Never played: only its name says it is a video, or a sound.
        let mut h = among_pictures(dir, name, b"made up for the test", false);
        h.until(|a| a.video.is_some(), "the file opened");
        h.frame(Vec::new());
        assert!(h.app.video_card_shown(), "{dir}/{name}: no card in its place");
        let name = format!("{dir}/{name}");
        for (lang, space, next) in [("en", "Space", "next"), ("it", "Spazio", "successivo")] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            let t = |id: &str| h.app.i18n.t(id);
            let screen = h.app.keys_hint(1).unwrap();
            let rows = h.app.keys_rows(crate::keys_list::viewer_lists(screen));
            let of = |id: &str| crate::keys_list::key_rows(&t(id)).into_iter().map(|(k, w)| (k.to_string(), w.to_string())).collect::<Vec<_>>();
            let player: Vec<(String, String)> = [playback, volume].iter().flat_map(|id| of(id)).collect();
            assert!(!rows.iter().any(|r| player.contains(r)), "{name} {lang}: playback or volume listed: {rows:?}");
            assert!(rows.iter().any(|(k, w)| k.split(", ").any(|k| k == space) && w == next), "{name} {lang}: Space to the next file not listed: {rows:?}");
            let double = [t("keys-double-grid"), t("keys-double-full")];
            assert!(!rows.iter().any(|(_, w)| double.contains(w)), "{name} {lang}: the double click listed: {rows:?}");
            let frame = [t("key-save-copy"), t("key-copy")];
            assert!(!rows.iter().any(|(k, _)| frame.contains(k)), "{name} {lang}: the frame's keys listed: {rows:?}");
            assert_eq!(rows.iter().any(|(k, _)| k.starts_with(&t("key-rotate-cw"))), turns, "{name} {lang}: the turns: {rows:?}");
            // In the window: their group only with its keys, and no group left empty.
            let groups = h.app.shown_groups(&[], crate::keys_list::viewer_lists(screen));
            let title = t("keys-group-turn-save");
            assert_eq!(groups.iter().any(|g| g.title.as_deref() == Some(title.as_str())), turns, "{name} {lang}: the group of the turns");
            assert!(groups.iter().all(|g| !g.rows.is_empty()), "{name} {lang}: a group without keys");
        }
        // As listed: Ctrl + R turns the video only where its keys are there.
        let before = h.app.turn;
        h.key_with(Key::R, Modifiers::COMMAND);
        h.frame(Vec::new());
        assert_eq!(h.app.turn != before, turns, "{name}: Ctrl + R and the list disagree");
    }
}

/// #446, the Keys button over a video that plays (libmpv and ffmpeg, skipped without), in both
/// languages: the turns and their save only where Ctrl + R turns it, not on an AVI nor on an MP4 in
/// a trash; there the frame's rows that work stay (in a trash not Save frame as…, off there), under
/// the title "Frame"; the playback on all of them.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn keys_of_a_video_that_plays() {
    use crate::audit_family_1::PLAYER_SECS;
    if !crate::mpv::available() {
        crate::test_skip::skip("no libmpv");
        return;
    }
    if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4"]) {
        crate::test_skip::skip(&why);
        return;
    }
    if own_folder("viewer_card_tests::keys_of_a_video_that_plays") {
        return;
    }
    let clip = |name: &str| {
        let path = folder("plays-clip", &[]).join(name);
        let made = std::process::Command::new("ffmpeg").args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=4:s=160x120:r=10", "-c:v", "mpeg4"]).arg(&path).status();
        assert!(made.is_ok_and(|s| s.success()), "ffmpeg made no {name}");
        std::fs::read(path).unwrap()
    };
    let trash = format!("plays-trash/{}", crate::trash::TRASH_DIR);
    // The folder, the file, whether Ctrl + R turns it and whether its frame is saved.
    for (dir, name, turns, saved) in [("plays-mp4", "b.mp4", true, true), ("plays-avi", "b.avi", false, true), (trash.as_str(), "b.mp4", false, false)] {
        let mut h = among_pictures(dir, name, &clip(name), false);
        let shown = h.app.files()[1].path.clone();
        h.until_within(PLAYER_SECS, |a| a.player_of(&shown).is_some(), "the video playing");
        assert!(!h.app.video_card_shown(), "{dir}: a card in its place");
        for lang in ["en", "it"] {
            h.app.i18n = crate::i18n::I18n::new(lang);
            let t = |id: &str| h.app.i18n.t(id);
            let lists = crate::keys_list::viewer_lists(h.app.keys_hint(1).unwrap());
            let groups = h.app.shown_groups(&[], lists);
            let listed = |title: &str| groups.iter().find(|g| g.title.as_deref() == Some(t(title).as_str())).map(|g| g.rows.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>());
            let all: Vec<String> = crate::keys_list::key_rows(&t("hint-video-turn")).iter().map(|(k, _)| k.to_string()).collect();
            let mut keys = all.clone();
            keys.retain(|k| if *k == t("key-save-copy") { saved } else { turns || *k == t("key-copy") });
            let (there, others) = if turns { ("keys-group-turn-save", ["keys-group-frame", "keys-group-file"]) } else { ("keys-group-frame", ["keys-group-turn-save", "keys-group-file"]) };
            assert_eq!(listed(there), Some(keys), "{dir} {lang}: the turns and the frame");
            assert!(others.iter().all(|o| listed(o).is_none()), "{dir} {lang}: two groups for them");
            assert_eq!(t("keys-group-frame"), if lang == "en" { "Frame" } else { "Fotogramma" });
            assert!(listed("keys-group-playback").is_some(), "{dir} {lang}: no playback");
        }
        // As listed: what the keys do.
        assert_eq!((h.app.save_as_off().is_none(), h.app.copy_image_off().is_none()), (saved, true), "{dir}: the frame saved, copied");
        let before = h.app.turn;
        h.key_with(Key::R, Modifiers::COMMAND);
        h.frame(Vec::new());
        assert_eq!(h.app.turn != before, turns, "{dir}: Ctrl + R and the list disagree");
    }
}

/// The group of a video's turns and frame as the Keys button lists it for file 1 in `lang`: its
/// title and its keys, `None` when neither is there.
fn turn_group(h: &mut Harness, lang: &str) -> Option<(String, Vec<String>)> {
    h.app.i18n = crate::i18n::I18n::new(lang);
    let t = |id: &str| h.app.i18n.t(id);
    let all: Vec<String> = crate::keys_list::key_rows(&t("hint-video-turn")).iter().map(|(k, _)| k.to_string()).collect();
    let groups = h.app.shown_groups(&[], crate::keys_list::viewer_lists(h.app.keys_hint(1).unwrap()));
    let titles = [t("keys-group-turn-save"), t("keys-group-frame"), t("keys-group-file")];
    let group = groups.iter().find(|g| g.title.as_ref().is_some_and(|t| titles.contains(t)) || g.rows.iter().any(|(k, _)| all.contains(k)))?;
    Some((group.title.clone().unwrap_or_default(), group.rows.iter().map(|(k, _)| k.clone()).collect()))
}

/// #446 (TFA), the Keys button over a video still opening (libmpv, skipped without), its player
/// held before its first frame: Save frame as… and Copy frame, off until then, are not listed; the
/// turns of an MP4 stay, which work already; of an AVI nothing is left, nor its title. Once open,
/// the frame's rows are back, and a copy under way does not take them away.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn keys_of_a_video_still_opening() {
    use crate::audit_family_1::PLAYER_SECS;
    if !crate::mpv::available() {
        crate::test_skip::skip("no libmpv");
        return;
    }
    if own_folder("viewer_card_tests::keys_of_a_video_still_opening") {
        return;
    }
    // Only its name says AVI: mpv reads what is inside.
    let bytes = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4")).unwrap();
    for (dir, name, turns) in [("opening-mp4", "b.mp4", true), ("opening-avi", "b.avi", false)] {
        let mut h = among_pictures(dir, name, &bytes, false);
        h.app.settings.video_mute = true;
        let shown = h.app.files()[1].path.clone();
        let file = std::env::temp_dir().join(format!("held-{name}"));
        std::fs::write(&file, &bytes).unwrap();
        let (player, go) = crate::mpv_player::tests::held_on(crate::mpv::Input::File(file), &Default::default());
        h.app.video = Some(crate::video::Playing::with(shown.clone(), player));
        h.frame(Vec::new());
        assert!(h.app.player_of(&shown).is_none() && !h.app.video_card_shown(), "{dir}: not held while opening");
        assert!(h.app.save_as_off().is_some() && h.app.copy_image_off().is_some(), "{dir}: the frame's actions on without a frame");
        let mut frame_rows = Vec::new();
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let frame = [i18n.t("key-save-copy"), i18n.t("key-copy")];
            let mut keys: Vec<String> = crate::keys_list::key_rows(&i18n.t("hint-video-turn")).iter().map(|(k, _)| k.to_string()).collect();
            let open = (i18n.t(if turns { "keys-group-turn-save" } else { "keys-group-frame" }), keys.iter().filter(|k| turns || frame.contains(k)).cloned().collect::<Vec<_>>());
            keys.retain(|k| !frame.contains(k));
            assert_eq!(turn_group(&mut h, lang), turns.then(|| (i18n.t("keys-group-turn-save"), keys)), "{dir} {lang}: while opening");
            frame_rows.push((lang, open));
        }
        let _ = go.send(());
        h.until_within(PLAYER_SECS, |a| a.player_of(&shown).is_some(), "the video playing once let go");
        for (lang, open) in &frame_rows {
            assert_eq!(turn_group(&mut h, lang).as_ref(), Some(open), "{dir} {lang}: once open");
        }
        h.app.copy_image.set_busy(true);
        assert!(h.app.copy_image_off().is_some(), "{dir}: the copy not off while one is under way");
        for (lang, open) in &frame_rows {
            assert_eq!(turn_group(&mut h, lang).as_ref(), Some(open), "{dir} {lang}: during a copy");
        }
        h.app.copy_image.set_busy(false);
        h.app.video = None;
        assert!(crate::mpv::wait_closed(std::time::Duration::from_secs(20)), "a player still closing");
    }
}

/// #446 (TFA), the Keys button over an MP4 and an MKV with sound only (libmpv and ffmpeg, skipped
/// without): no frame to save or copy, and no picture to turn, whose Save fails; so none of those
/// keys, nor a title over nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn keys_of_a_video_with_sound_only() {
    use crate::audit_family_1::PLAYER_SECS;
    if !crate::mpv::available() {
        crate::test_skip::skip("no libmpv");
        return;
    }
    if let Some(why) = crate::test_skip::ffmpeg_lacks(&["aac"]) {
        crate::test_skip::skip(&why);
        return;
    }
    if own_folder("viewer_card_tests::keys_of_a_video_with_sound_only") {
        return;
    }
    for (dir, name) in [("sound-only-mp4", "b.mp4"), ("sound-only-mkv", "b.mkv")] {
        let path = folder("sound-only-clip", &[]).join(name);
        let made = std::process::Command::new("ffmpeg").args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "sine=d=20", "-c:a", "aac"]).arg(&path).status();
        assert!(made.is_ok_and(|s| s.success()), "ffmpeg made no {name}");
        if name == "b.mp4" {
            // Why its turns are left out: there is nothing to write the rotation in.
            let mut file = std::io::Cursor::new(std::fs::read(&path).unwrap());
            assert!(!crate::mp4::turn_file(&mut file, 1).unwrap(), "a rotation written in a file with sound only");
        }
        let mut h = among_pictures(dir, name, &std::fs::read(&path).unwrap(), false);
        h.app.settings.video_mute = true;
        h.until_within(PLAYER_SECS, |a| a.playing().is_some_and(|(_, p)| p.tracks_ready()), "the sound opened");
        for _ in 0..5 {
            h.frame(Vec::new());
        }
        assert!(h.app.save_as_off().is_some() && h.app.copy_image_off().is_some(), "{dir}: the frame's actions on without a picture");
        for lang in ["en", "it"] {
            // On its card too, where no sound output opens (a computer without one).
            assert_eq!(turn_group(&mut h, lang), None, "{dir} {lang}");
        }
        h.app.video = None;
        assert!(crate::mpv::wait_closed(std::time::Duration::from_secs(20)), "a player still closing");
    }
}

/// #446, review: while a file is still read the wheel set to change image stays on it, as before:
/// a PDF with its engine or a 3D model still read would be passed before it is shown, where the
/// wheel then scrolls its pages or turns it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_wheel_waits_while_a_file_is_read() {
    if own_folder("viewer_card_tests::the_wheel_waits_while_a_file_is_read") {
        return;
    }
    // Not a picture at all: made up, named as one; only its place in the folder counts.
    let mut h = among_pictures("card-wheel-loading", "b.png", b"not a picture, made up for the test", false);
    h.until(|a| a.full.contains_key(&1), "the file read");
    // As while it is read: not in memory yet, its reading asked for (`pending`), so not asked again.
    h.app.pending.insert(1);
    h.app.full.remove(&1);
    h.frame(Vec::new());
    let loading = h.app.i18n.t("loading-file");
    assert!(painted(&h, &loading), "no wait shown: {:?}", h.painted.iter().map(|(t, _)| t).collect::<Vec<_>>());
    wheel(&mut h, -1.0);
    for _ in 0..5 {
        h.frame(Vec::new());
    }
    assert_eq!(h.app.viewing, Some(1), "the wheel passed a file still read");
}

/// #446, review: a button of a card reached with Tab keeps Space, as a button of the viewer's bars
/// does (#311): Space presses it only, and does not go to the next file as well (`viewer_keys`
/// reads no key while a control has the keyboard). Tried on the card of a picture too large for
/// the memory, whose Open anyway downloads nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn space_on_a_card_button_presses_it_only() {
    if own_folder("viewer_card_tests::space_on_a_card_button_presses_it_only") {
        return;
    }
    // Not a picture at all: made up, named as one; shown as too large (a made-up 64 GB).
    let mut h = among_pictures("card-space-button", "b.png", b"not a picture, made up for the test", false);
    h.until(|a| a.full.contains_key(&1), "the file read");
    h.app.full.insert(1, Err(crate::view_memory::error(64 << 30)));
    h.frame(Vec::new());
    let open = h.app.i18n.t("view-open-anyway");
    let button = h.painted.iter().find(|(t, _)| *t == open).map(|(_, r)| *r).expect("no Open anyway on the card");
    let on_button = |h: &Harness| h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).is_some_and(|r| r.rect.contains_rect(button));
    for _ in 0..60 {
        if on_button(&h) {
            break;
        }
        h.key(Key::Tab);
        h.frame(Vec::new());
    }
    assert!(on_button(&h), "Tab never reached Open anyway");
    h.key(Key::Space);
    for _ in 0..5 {
        h.frame(Vec::new());
    }
    assert_eq!(h.app.viewing, Some(1), "Space on the card's button went to the next file too");
    assert!(crate::view_memory::anyway(&h.app.base, &h.app.files()[1].path, false), "Space did not press Open anyway");
}
