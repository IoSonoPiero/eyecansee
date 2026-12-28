//! The window's ✕ while a Save writes over its file (CHISAL): it closed EyeCanSee in a tenth of a
//! second, the save cut off, the turn lost or the original left hidden. It asks, and "Close
//! EyeCanSee" waits for the file. The write is stopped half way by the test (`meanwhile::held`): its
//! new file written, the original still under its name.

use std::path::{Path, PathBuf};

use eframe::egui::{Key, ViewportCommand};

use super::After;
use super::leave_tests::{size, turned, viewed};
use super::left_tests::{Answers, bytes, made, names};
use super::plain;
use crate::actions::Act;
use crate::audit_family_1::{Harness, enter, folder, guard, own_folder, own_folder_phases, phase};
use crate::loader::Msg;
use crate::replace::seen::meanwhile::{Held, held};
use crate::transform::Op;

/// a.png turned in the viewer, Ctrl+S and Save: being written, held half way.
pub(super) fn writing(name: &str) -> (PathBuf, Harness, Held) {
    let (dir, mut h) = turned(name);
    let write = save_shown(&mut h);
    (dir, h, write)
}

/// Ctrl+S on the picture shown, turned, and Save: being written, held half way.
pub(crate) fn save_shown(h: &mut Harness) -> Held {
    let write = held(&h.app.files()[h.app.viewing.unwrap()].path);
    h.app.ask_save();
    h.until(|a| a.save_ready.is_some(), "the question");
    frames(h);
    if h.app.settings.local_permanent {
        // Cancel is the one highlighted.
        h.key(Key::ArrowLeft);
    }
    h.key(enter());
    h.until(|_| write.begun(), "being written");
    // Often begun within the frame of Enter: egui has the question on top till the next one, and
    // the viewer leaves it the key that comes then (`viewer_keys`).
    h.frame(Vec::new());
    write
}

pub(super) fn frames(h: &mut Harness) {
    (0..3).for_each(|_| h.frame(Vec::new()));
}

pub(super) fn closing(h: &Harness) -> bool {
    h.commands.contains(&ViewportCommand::Close)
}

/// The question of the ✕, which says `to`; "Close EyeCanSee" pressed: not closing yet.
#[track_caller]
fn close_eyecansee(h: &mut Harness, to: &str, n: usize) {
    frames(h);
    let says = plain(&h.app.i18n.t_args("quit-save-as-ask", &[("to", to), ("n", &n.to_string())]));
    let line = |l: &str| l.trim_start_matches("- ").to_string();
    assert!(says.lines().filter(|l| !l.is_empty()).all(|l| h.visible(&line(l))), "{says}: {:?}", h.painted);
    h.key(Key::ArrowLeft);
    h.key(Key::Enter);
    assert!(!h.app.ending.quit_jobs.asking && !closing(h), "Close EyeCanSee not pressed, or closing at once");
    for _ in 0..3 {
        h.frame(Vec::new());
        assert!(!closing(h), "closing with the file half written");
    }
}

/// Frames until EyeCanSee closes itself, and that close goes through.
#[track_caller]
fn closes(h: &mut Harness) {
    let wait = crate::test_wait::Wait::new();
    while !closing(h) {
        wait.check(|| format!("not closing: saving {:?}, error {:?}", h.app.saving, h.app.error));
        std::thread::sleep(std::time::Duration::from_millis(5));
        h.frame(Vec::new());
    }
    assert!(h.app.saving.is_empty() && h.app.error.is_none(), "closing with {:?} still saved, error {:?}", h.app.saving, h.app.error);
    assert!(h.close(), "the close held back");
}

/// The photo left with Esc, then the ✕. "Keep saving" changes nothing; "Close EyeCanSee" waits for
/// the file, also past the 40 s after which a job that does not stop is left, and closes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_once_the_photo_is_left() {
    if own_folder("save_dialogs::closing_tests::the_x_once_the_photo_is_left") {
        return;
    }
    let (dir, mut h, write) = writing("closing-left");
    h.key(Key::Escape);
    assert!(h.app.viewing.is_none(), "Esc did not leave it");
    h.clock = Some(1000.0);
    assert!(!h.close(), "closed with the photo half written");
    frames(&mut h);
    assert_eq!(h.app.help_spot(&h.ctx), "help:rotate");
    h.key(Key::Escape);
    assert!(!h.app.ending.quit_jobs.asking && h.app.saving.len() == 1, "Keep saving");
    assert!(!h.close(), "the next ✕ closed");
    close_eyecansee(&mut h, "phone", 1);
    h.clock = Some(2000.0);
    frames(&mut h);
    assert!(!closing(&h), "closed at the limit of the other jobs, the photo half written");
    write.go();
    closes(&mut h);
    assert_eq!((size(&dir.join("a.png")), names(&dir)), ((6, 8), vec!["a.png".into(), "b.png".into()]));
}

/// The end of EyeCanSee itself, which waited for no save: closed as its user closes it, then
/// `on_exit` and the app dropped. The photo is turned, and nothing is left hidden.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_end_comes_after_the_save() {
    if own_folder("save_dialogs::closing_tests::the_end_comes_after_the_save") {
        return;
    }
    let (dir, mut h, write) = writing("closing-end");
    h.key(Key::Escape);
    assert!(h.app.viewing.is_none(), "Esc did not leave it");
    if h.close() {
        // Closed over it: the write goes on once the runtime is being shut down, as it did.
        struct GoesAtTheEnd(Held);
        impl Drop for GoesAtTheEnd {
            fn drop(&mut self) {
                self.0.go();
            }
        }
        let write = GoesAtTheEnd(write);
        h.app.rt.spawn(async move {
            let _write = write;
            std::future::pending::<()>().await;
        });
    } else {
        close_eyecansee(&mut h, "phone", 1);
        write.go();
        closes(&mut h);
    }
    eframe::App::on_exit(&mut h.app);
    drop(h);
    assert_eq!((size(&dir.join("a.png")), names(&dir)), ((6, 8), vec!["a.png".into(), "b.png".into()]));
}

/// Three photos turned in the grid: all of them are waited for.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn every_photo_of_the_grid() {
    if own_folder("save_dialogs::closing_tests::every_photo_of_the_grid") {
        return;
    }
    let (dir, mut h, writes) = turned_in_the_grid("closing-grid");
    assert!(!h.close(), "closed with three photos still to write");
    close_eyecansee(&mut h, "many", 3);
    for (left, write) in [(2, &writes[0]), (1, &writes[1])] {
        write.go();
        h.until(|a| a.saving.len() == left, "one more written");
        frames(&mut h);
        assert!(!closing(&h), "closed with {left} photos still to write");
    }
    writes[2].go();
    closes(&mut h);
    assert_eq!((["a.png", "b.png", "c.png"].map(|n| size(&dir.join(n))), names(&dir).len()), ([(6, 8); 3], 3));
}

/// The first photo of the grid only read, nothing made of it yet, the others behind it: all of them
/// are waited for (four large photos of the computer: EyeCanSee closed in 2 s, none saved, not a word).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn photos_of_the_grid_not_written_yet() {
    if own_folder("save_dialogs::closing_tests::photos_of_the_grid_not_written_yet") {
        return;
    }
    let names = ["a.png", "b.png", "c.png"];
    let dir = folder("closing-read", &names);
    let mut h = Harness::new(&dir);
    let read = held(&format!("read {}", h.app.files()[0].path));
    save_in_the_grid(&mut h);
    h.until(|_| read.begun(), "the first read");
    assert!(!h.close(), "closed with three photos to save");
    close_eyecansee(&mut h, "many", 3);
    assert_eq!(names.map(|n| size(&dir.join(n))), [(8, 6); 3], "written already");
    read.go();
    closes(&mut h);
    assert_eq!(names.map(|n| size(&dir.join(n))), [(6, 8); 3]);
}

/// Three photos of the grid turned with its command, the write of each held half way, the first begun.
pub(super) fn turned_in_the_grid(name: &str) -> (PathBuf, Harness, Vec<Held>) {
    let dir = folder(name, &["a.png", "b.png", "c.png"]);
    let mut h = Harness::new(&dir);
    let writes: Vec<Held> = h.app.files().iter().map(|f| held(&f.path)).collect();
    save_in_the_grid(&mut h);
    h.until(|_| writes[0].begun(), "the first being written");
    assert_eq!(h.app.saving.len(), 3);
    (dir, h, writes)
}

/// Every photo of the grid turned, and Save pressed in its question.
fn save_in_the_grid(h: &mut Harness) {
    (h.app.settings.local_permanent, h.keep_painted) = (false, true);
    h.app.batch_turn = Some((h.app.files().iter().map(|f| f.path.clone()).collect(), Op::Cw));
    frames(h);
    let yes = h.app.i18n.t("save-yes");
    let at = h.painted.iter().rev().find(|(t, _)| *t == yes).unwrap_or_else(|| panic!("no Save: {:?}", h.painted)).1.center();
    h.click(at);
}

/// The ✕ over the photo still shown. With "goes back to the grid" on it does that, nothing asked, the
/// save going on: the next one, which would close EyeCanSee, asks. Off, it asks at once, also the one
/// after "Save" to the question of the first, and the picture stays till the end.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_over_the_photo() {
    if own_folder("save_dialogs::closing_tests::the_x_over_the_photo") {
        return;
    }
    for how in ["to-grid", "at-once", "second"] {
        let (dir, mut h) = turned(&format!("closing-viewer-{how}"));
        h.app.settings.close_to_grid = how == "to-grid";
        let write = if how == "second" {
            let write = held(&h.app.files()[0].path);
            assert!(!h.close() && matches!(h.app.after_turn, Some(After::Quit)), "the turn not asked about");
            frames(&mut h);
            super::leave_tests::press_save(&mut h);
            h.until(|_| write.begun(), "being written");
            write
        } else {
            save_shown(&mut h)
        };
        if how == "to-grid" {
            back_a_step(&mut h, how);
            assert!(h.app.viewing.is_none(), "the photo not left");
        }
        assert!(!h.close(), "{how}: closed with the photo half written");
        assert_eq!(viewed(&h).as_deref(), (how != "to-grid").then_some("a.png"), "{how}");
        close_eyecansee(&mut h, "phone", 1);
        write.go();
        closes(&mut h);
        assert_eq!(size(&dir.join("a.png")), (6, 8), "{how}");
    }
}

/// The ✕ over a page it only closes, a file being saved: nothing asked, EyeCanSee open, the save on.
#[track_caller]
fn back_a_step(h: &mut Harness, how: &str) {
    assert!(!h.close() && !h.app.ending.quit_jobs.asks() && h.app.after_turn.is_none(), "{how}: closed, or something asked");
    frames(h);
    assert!(!closing(h) && h.app.saving.len() == 1, "{how}: closing, or the save gone");
}

/// The same over the other pages, a photo left being written: the editor of another photo, with the
/// option on; Save as… and the duplicates, whose ✕ closes only them, with it on or off. The editor
/// with it off, where EyeCanSee would close, asks.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_over_another_page() {
    if own_folder("save_dialogs::closing_tests::the_x_over_another_page") {
        return;
    }
    for (page, to_grid) in [("editor", true), ("editor", false), ("save-as", true), ("save-as", false), ("duplicates", true), ("duplicates", false)] {
        let how = format!("{page}-{to_grid}");
        let (dir, mut h, write) = writing(&format!("closing-page-{how}"));
        h.key(Key::Escape);
        h.app.settings.close_to_grid = to_grid;
        let other = h.app.files()[1].path.clone();
        let there = |a: &crate::App| match page {
            "editor" => a.editor.is_some(),
            "save-as" => a.convert.is_some(),
            _ => a.dup_page_shown(),
        };
        match page {
            "editor" => {
                h.app.open_editor(Some(other), crate::edit_page::Tool::Select);
                h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the picture in the editor");
            }
            "save-as" => {
                h.app.open_convert(Some(other));
                h.until(|a| a.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "the picture encoded");
            }
            _ => {
                h.app.open_duplicates(None);
                frames(&mut h);
                h.key(enter());
                h.until(|a| a.dup_page_shown() && !a.duplicates.as_ref().is_some_and(crate::dup_page::Window::searching), "the duplicates shown");
            }
        }
        frames(&mut h);
        if (page, to_grid) == ("editor", false) {
            assert!(!h.close() && h.app.ending.quit_jobs.asking && there(&h.app), "{how}: not asked");
        } else {
            back_a_step(&mut h, &how);
            assert!(!there(&h.app), "{how}: the page not closed");
            assert!(!h.close() && h.app.ending.quit_jobs.asking, "{how}: the ✕ over the grid did not ask");
        }
        write.go();
        h.until(|a| a.saving.is_empty(), "the photo written");
        assert_eq!(size(&dir.join("a.png")), (6, 8), "{how}");
    }
}

/// Another program writes over the file while it is saved: nothing of ours is written.
pub(super) fn changed_meanwhile(file: &Path) -> Vec<u8> {
    image::DynamicImage::new_rgb8(20, 10).save(file).unwrap();
    bytes(file)
}

/// The save fails after "Close EyeCanSee": the close is called off, and it is said. One photo left,
/// one still shown, whose turn is still to save, and one of three of the grid.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_that_fails_calls_the_close_off() {
    if own_folder("save_dialogs::closing_tests::a_save_that_fails_calls_the_close_off") {
        return;
    }
    for how in ["left", "shown", "grid"] {
        let name = format!("closing-fails-{how}");
        let (dir, mut h, writes) = if how == "grid" {
            turned_in_the_grid(&name)
        } else {
            let (dir, h, write) = writing(&name);
            (dir, h, vec![write])
        };
        h.app.watcher = None;
        if how == "left" {
            h.key(Key::Escape);
        }
        h.app.settings.close_to_grid = false;
        assert!(!h.close(), "{how}: closed with the photo half written");
        close_eyecansee(&mut h, if how == "grid" { "many" } else { "phone" }, writes.len());
        let other = changed_meanwhile(&dir.join("a.png"));
        writes.iter().for_each(Held::go);
        h.until(|a| a.saving.is_empty(), "the saves ended");
        for _ in 0..3 {
            assert!(!closing(&h), "{how}: closed after a save that failed");
            h.frame(Vec::new());
        }
        assert!(!h.app.ending.quit_jobs.waits() && (h.app.error.is_some() || h.app.notice.is_some()), "{how}: not said, or still closing");
        assert_eq!(bytes(&dir.join("a.png")), other, "{how}: written over");
        assert_eq!(h.app.turn_unsaved(), how == "shown", "{how}");
        if how == "grid" {
            assert_eq!(["b.png", "c.png"].map(|n| size(&dir.join(n))), [(6, 8); 2], "the others");
        }
    }
}

/// One photo being written, another only prepared: the question says both, the first is finished
/// and the second given up, its file as it was.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_written_and_one_prepared() {
    if own_folder("save_dialogs::closing_tests::one_written_and_one_prepared") {
        return;
    }
    let (dir, mut h, write) = writing("closing-both");
    h.key(Key::ArrowRight);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    let answers: Answers = super::leave_tests::held_answers(&mut h);
    h.app.ask_save();
    h.key(Key::Escape);
    assert!(h.app.viewing.is_none() && h.app.saving.len() == 2, "{:?}", h.app.saving);
    assert!(!h.close(), "closed with a photo half written");
    close_eyecansee(&mut h, "mixed", 1);
    assert_eq!(h.app.saving.len(), 1, "the one prepared not given up");
    // Prepared all the same: thrown away.
    let ready = made(&answers);
    assert!(matches!(ready, Msg::Prepared(..)));
    h.app.tx.send(ready).unwrap();
    frames(&mut h);
    write.go();
    closes(&mut h);
    assert_eq!((size(&dir.join("a.png")), size(&dir.join("b.png")), names(&dir).len()), ((6, 8), (8, 6), 2));
}

/// The other ways to close: File > Quit, and Restart, which waits with the close and comes with it.
/// With "Keep saving" it does not.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_menu_and_a_restart() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static STARTED: AtomicUsize = AtomicUsize::new(0);
    if own_folder("save_dialogs::closing_tests::the_menu_and_a_restart") {
        return;
    }
    for how in ["menu", "restart"] {
        let (dir, mut h, write) = writing(&format!("closing-by-{how}"));
        h.app.ending.at_close.restart = || {
            STARTED.fetch_add(1, Ordering::SeqCst);
            Ok(())
        };
        let ask = |h: &mut Harness| {
            if how == "menu" {
                h.app.act = Some(Act::Quit);
                h.frame(Vec::new());
            } else {
                let ctx = h.ctx.clone();
                h.app.close_then(&ctx, crate::update::at_close::Then::Restart);
            }
            // The close it sends comes back as a ✕.
            assert!(!h.close() && h.app.ending.quit_jobs.asking, "{how}: closed with the photo half written");
        };
        ask(&mut h);
        h.key(Key::Escape);
        frames(&mut h);
        assert!(h.app.ending.quitting.is_none(), "{how}: still closing after Keep saving");
        ask(&mut h);
        close_eyecansee(&mut h, "phone", 1);
        assert_eq!(STARTED.load(Ordering::SeqCst), 0, "{how}: opened again before the end");
        write.go();
        closes(&mut h);
        assert_eq!(size(&dir.join("a.png")), (6, 8), "{how}");
        assert_eq!(STARTED.load(Ordering::SeqCst), usize::from(how == "restart"), "{how}");
    }
}

/// The window not shown (minimized, or closed as the session ends): held, and the first frame drawn
/// asks. The same after "Close EyeCanSee", the file still being written.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_window_not_shown() {
    use crate::window_close::hidden::tests::{pass_drawn, pass_not_drawn};
    if own_folder("save_dialogs::closing_tests::the_window_not_shown") {
        return;
    }
    let (dir, mut h, write) = writing("closing-hidden");
    h.key(Key::Escape);
    let mut frame = eframe::Frame::_new_kittest();
    // Made-up times, later than any frame of the harness.
    let (commands, closes_now) = pass_not_drawn(&mut h, &mut frame, 1000.0, true);
    assert!(!closes_now && commands.contains(&ViewportCommand::Focus), "closed with the photo half written: {commands:?}");
    let (_, closes_now) = pass_drawn(&mut h, &mut frame, 1001.0, false);
    assert!(!closes_now && h.app.ending.quit_jobs.asking, "the first frame drawn did not ask");
    h.clock = Some(1002.0);
    close_eyecansee(&mut h, "phone", 1);
    let (_, closes_now) = pass_not_drawn(&mut h, &mut frame, 1003.0, true);
    assert!(!closes_now, "closed while it waits for the photo");
    h.clock = Some(1004.0);
    h.frame(Vec::new());
    assert!(!closing(&h));
    write.go();
    closes(&mut h);
    assert_eq!(size(&dir.join("a.png")), (6, 8));
}

/// "Close EyeCanSee", then the window no longer shown: it closes as soon as the photo is written, no
/// frame drawn, whatever else was under way and stops with it. If the save fails it stays open and
/// asks to be looked at; a ✕ meanwhile is let go, so that the error stays, and the next one closes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_save_ends_with_the_window_not_shown() {
    use crate::window_close::hidden::tests::{pass_drawn, pass_not_drawn};
    if own_folder("save_dialogs::closing_tests::the_save_ends_with_the_window_not_shown") {
        return;
    }
    for how in ["left", "shown", "deleting", "again", "fails"] {
        let (dir, mut h, write) = writing(&format!("closing-unseen-{how}"));
        h.app.watcher = None;
        if how != "shown" {
            h.key(Key::Escape);
        }
        assert_eq!(h.app.viewing.is_some(), how == "shown");
        h.app.settings.close_to_grid = false;
        h.clock = Some(1000.0);
        assert!(!h.close());
        close_eyecansee(&mut h, "phone", 1);
        if how == "deleting" {
            h.app.deleting.left = 1;
        }
        let mut frame = eframe::Frame::_new_kittest();
        // Made-up times, later than any frame of the harness.
        let mut time = 1001.0;
        for _ in 0..3 {
            time += 0.1;
            let (commands, _) = pass_not_drawn(&mut h, &mut frame, time, false);
            assert!(commands.is_empty(), "{how}: {commands:?} with the photo half written");
        }
        if how == "again" {
            // The ✕ again, from the task bar: held, the photo not written yet.
            time += 0.1;
            let (commands, closes_now) = pass_not_drawn(&mut h, &mut frame, time, true);
            assert!(!closes_now && commands.contains(&ViewportCommand::Focus), "{commands:?}");
        }
        if how == "fails" {
            changed_meanwhile(&dir.join("a.png"));
        }
        write.go();
        let wait = crate::test_wait::Wait::new();
        let commands = loop {
            wait.check(|| format!("{how}: nothing done, the window not shown: saving {:?}", h.app.saving));
            std::thread::sleep(std::time::Duration::from_millis(5));
            time += 0.1;
            let (commands, _) = pass_not_drawn(&mut h, &mut frame, time, false);
            if commands.iter().any(|c| matches!(c, ViewportCommand::Close | ViewportCommand::Focus)) {
                break commands;
            }
        };
        assert!(h.app.saving.is_empty(), "{how}: {commands:?} with {:?} still saved", h.app.saving);
        let (after, closes_now) = pass_not_drawn(&mut h, &mut frame, time + 0.1, true);
        if how == "fails" {
            assert!(commands.contains(&ViewportCommand::Focus) && !commands.contains(&ViewportCommand::Close), "{commands:?}");
            assert!(!closes_now, "closed with the error not seen: {after:?}");
            // Drawn at last: that ✕ is not given back, or the error would be seen for one frame.
            for n in 2..5 {
                let (after, closes_now) = pass_drawn(&mut h, &mut frame, time + 0.1 * f64::from(n), false);
                assert!(!closes_now && !after.contains(&ViewportCommand::Close), "closed as the error came up: {after:?}");
                assert!(h.app.error.is_some() || h.app.notice.is_some(), "not said");
            }
            let (after, closes_now) = pass_drawn(&mut h, &mut frame, time + 0.5, true);
            assert!(closes_now, "the next ✕ held back: {after:?}");
        } else {
            assert!(commands.contains(&ViewportCommand::Close) && closes_now, "{how}: {commands:?}, then {after:?}");
            assert_eq!((size(&dir.join("a.png")), names(&dir)), ((6, 8), vec!["a.png".into(), "b.png".into()]), "{how}");
        }
    }
}

/// The window not shown, and a Save as… stopped that does not end: closed at the limit all the same.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_limit_with_the_window_not_shown() {
    use crate::window_close::hidden::tests::pass_not_drawn;
    if own_folder("save_dialogs::closing_tests::the_limit_with_the_window_not_shown") {
        return;
    }
    let mut h = Harness::new(&folder("closing-unseen-late", &["a.png"]));
    h.keep_painted = true;
    let stop = h.app.save_as_made_up("made-up.jpg", false);
    h.clock = Some(1000.0);
    assert!(!h.close());
    close_eyecansee(&mut h, "other", 0);
    assert!(stop.raised());
    let mut frame = eframe::Frame::_new_kittest();
    let (commands, _) = pass_not_drawn(&mut h, &mut frame, 1039.0, false);
    assert!(commands.is_empty(), "before the limit: {commands:?}");
    let (commands, _) = pass_not_drawn(&mut h, &mut frame, 1041.0, false);
    assert!(commands.contains(&ViewportCommand::Close), "still open past the limit: {commands:?}");
    let (commands, closes_now) = pass_not_drawn(&mut h, &mut frame, 1041.1, true);
    assert!(closes_now, "{commands:?}");
}

/// Every other save over a file, wherever it goes and whoever began it (the pages of a TIFF, the editor
/// closed meanwhile, "Try again" of a photo kept): it is in `App::saving`, and it is waited for.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_of_another_place() {
    if own_folder("save_dialogs::closing_tests::a_save_of_another_place") {
        return;
    }
    let mut h = Harness::new(&folder("closing-elsewhere", &["a.png"]));
    h.keep_painted = true;
    let (base, path) = ("sftp://someone@server.invalid/", "up/a.png");
    h.app.saving.begin(base, path);
    assert!(!h.close(), "closed with a file of a server half written");
    close_eyecansee(&mut h, "phone", 1);
    h.app.tx.send(Msg::Replaced(base.into(), path.into(), Ok(()))).unwrap();
    closes(&mut h);
}

/// "Close EyeCanSee", then the ✕ again while the file is still written: it asks whether to close
/// anyway. Keep waiting (Esc) changes nothing; Close anyway closes at once.
#[track_caller]
pub(crate) fn close_anyway(h: &mut Harness) {
    press_close_anyway(h);
    goes(h);
    assert!(!h.app.saving.is_empty(), "the file written, not left");
}

/// As `close_anyway`, up to the button.
#[track_caller]
pub(crate) fn press_close_anyway(h: &mut Harness) {
    let press = |h: &mut Harness| {
        frames(h);
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
    };
    // The ✕ closes EyeCanSee from every page.
    (h.keep_painted, h.app.settings.close_to_grid) = (true, false);
    assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ did not ask");
    press(h);
    asks_again(h);
    h.key(Key::Escape);
    frames(h);
    assert!(!h.app.ending.quit_jobs.stuck && !closing(h) && h.app.ending.quit_jobs.waits(), "Keep waiting");
    asks_again(h);
    press(h);
    assert!(closing(h), "Close anyway did not close");
}

/// EyeCanSee has sent its close, and it goes through; over the editor that closes first, then EyeCanSee.
#[track_caller]
pub(crate) fn goes(h: &mut Harness) {
    let editor = h.app.editor.is_some();
    if !h.close() {
        assert!(editor && h.app.editor.is_none(), "the close held back");
        h.frame(Vec::new());
        assert!(closing(h) && h.close(), "the close after the editor held back");
    }
}

/// The ✕ while EyeCanSee waits for a file: its question.
#[track_caller]
fn asks_again(h: &mut Harness) {
    assert!(!h.close() && h.app.ending.quit_jobs.stuck, "the ✕ while it waits: closed, or nothing asked");
    frames(h);
    // The original only where there is one: a Save as… goes over no file, nor does the editor's new copy.
    let made_new = |(base, path): (&str, &str)| base == "/" && !Path::new(&format!("/{path}")).exists();
    let to = if h.app.saving.iter().all(made_new) { "new" } else { ["one", "many"][usize::from(h.app.saving.len() > 1)] };
    let says = plain(&h.app.i18n.t_args("quit-save-stuck-ask", &[("to", to)]));
    assert!(says.lines().filter(|l| !l.is_empty()).all(|l| h.visible(l)) && h.app.asking(), "{says}: {:?}", h.painted);
}

/// `file` being written over, held half way: closed anyway, and the app gone. The original is under
/// its name, the new file hidden beside it; the write never goes on, as with the process ended.
#[track_caller]
pub(crate) fn left_half_written(mut h: Harness, write: Held, file: &Path) {
    let before = bytes(file);
    close_anyway(&mut h);
    drop(h);
    assert_eq!(bytes(file), before, "the original touched");
    assert!(names(file.parent().unwrap()).iter().any(|n| n.starts_with('.')), "not half way");
    std::mem::forget(write);
}

/// The folder of `file` opened by another EyeCanSee, until nothing is left hidden in it: `file`.
#[track_caller]
pub(crate) fn opened_again(file: &Path) -> Vec<u8> {
    let dir = file.parent().unwrap();
    let mut h = Harness::new(dir);
    h.until(|_| names(dir).iter().all(|n| !n.starts_with('.')), "the file left hidden tidied up");
    bytes(file)
}

/// "Close anyway", from the viewer and from the grid, the originals to the trash or deleted for good:
/// the original is there when the folder is opened again. Cut at any other moment: `killed::saved`.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn closed_anyway_the_original_is_there() {
    const HOWS: [&str; 4] = ["shown", "left", "for-good", "grid"];
    if own_folder_phases("save_dialogs::closing_tests::closed_anyway_the_original_is_there", &[], &["close", "open"]) {
        return;
    }
    for how in HOWS {
        let name = format!("closing-anyway-{how}");
        let file = guard().join(&name).join("a.png");
        if phase() == "open" {
            opened_again(&file);
            assert_eq!(size(&file), (8, 6), "{how}");
            if how == "grid" {
                // The turn of those not begun is lost: only the originals are there.
                assert_eq!(["b.png", "c.png"].map(|n| size(&file.with_file_name(n))), [(8, 6); 2]);
            }
            continue;
        }
        let (h, write) = match how {
            "grid" => {
                let (_, h, mut writes) = turned_in_the_grid(&name);
                (h, writes.remove(0))
            }
            _ => {
                let (_, mut h) = turned(&name);
                h.app.settings.local_permanent = how == "for-good";
                let write = save_shown(&mut h);
                if how == "left" {
                    h.key(Key::Escape);
                }
                (h, write)
            }
        };
        left_half_written(h, write, &file);
    }
}

/// What the question to close anyway says can go: the changes not saved yet, always; that the original
/// is not lost, not where a new file is made.
#[test]
fn what_close_anyway_may_lose() {
    for (lang, changes) in [("en", "the changes not saved yet **may be lost**"), ("it", "le modifiche non ancora salvate **possono andare perse**")] {
        let i18n = crate::i18n::I18n::new(lang);
        let [new, one, many] = ["new", "one", "many"].map(|to| i18n.t_args("quit-save-stuck-ask", &[("to", to)]));
        assert!([&new, &one, &many].iter().all(|t| t.contains(changes)), "{lang}: {new} {one} {many}");
        assert!(!new.contains("original") && one.contains("original") && many.contains("original"), "{lang}: {new} {one} {many}");
        assert!(one.starts_with(new.trim_end()), "{lang}: {new} {one}");
    }
}

/// The question to close anyway goes by itself: once the file is written, EyeCanSee closing, and
/// when the save fails, EyeCanSee staying open.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_save_ends_under_the_question() {
    if own_folder("save_dialogs::closing_tests::the_save_ends_under_the_question") {
        return;
    }
    for fails in [false, true] {
        let (dir, mut h, write) = writing(&format!("closing-ends-{fails}"));
        h.app.watcher = None;
        h.key(Key::Escape);
        assert!(!h.close());
        close_eyecansee(&mut h, "phone", 1);
        asks_again(&mut h);
        if fails {
            changed_meanwhile(&dir.join("a.png"));
        }
        write.go();
        if fails {
            h.until(|a| a.saving.is_empty(), "the save ended");
            assert!(!h.app.ending.quit_jobs.asks() && !h.app.ending.quit_jobs.waits() && h.app.error.is_some() && !closing(&h));
        } else {
            closes(&mut h);
            assert!(!h.app.ending.quit_jobs.asks() && size(&dir.join("a.png")) == (6, 8));
        }
    }
}

/// A Save as… to a phone that no longer answers, made up: the same way out. It goes over no file,
/// so nothing is said of an original.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_as_to_a_phone_closed_anyway() {
    if own_folder("save_dialogs::closing_tests::a_save_as_to_a_phone_closed_anyway") {
        return;
    }
    let mut h = Harness::new(&folder("closing-save-as", &["a.png"]));
    h.keep_painted = true;
    h.app.open_convert(Some(h.app.files()[0].path.clone()));
    h.until(|a| a.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "the picture encoded");
    let stop = h.app.save_as_made_up("made-up.jpg", true);
    assert!(!h.close());
    close_eyecansee(&mut h, "phone", 1);
    asks_again(&mut h);
    h.key(Key::Escape);
    frames(&mut h);
    assert!(!h.app.ending.quit_jobs.stuck && !closing(&h) && h.app.ending.quit_jobs.waits(), "Keep waiting");
    asks_again(&mut h);
    h.key(Key::ArrowLeft);
    h.key(Key::Enter);
    goes(&mut h);
    assert!(!stop.raised(), "a save to a phone stopped");
}

/// A phone made of the folder "phone" of `root`, `picture` in it as DCIM/a.png: its serial number, made
/// up (of no phone), and what to unregister it by.
#[cfg(not(windows))]
pub(super) fn virtual_phone(root: &Path, how: &str, picture: &image::RgbImage) -> (String, u64) {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device};
    let dcim = root.join("phone/DCIM");
    std::fs::create_dir_all(&dcim).unwrap();
    picture.save(dcim.join("a.png")).unwrap();
    let serial = format!("eyecansee-test-closing-{how}-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    (serial, register_virtual_device(&config).location_id)
}

/// "Close anyway" over a big file on its way to a phone (TELCHIU), a Save and a Save as…: EyeCanSee was
/// gone at once, half a file there and the session open, and GNOME opening the phone next reset it. The
/// file stops between two windows, what the phone had of it goes, then the session is closed. The
/// original is as it was; the turned photo stays on this computer, offered at the next start, and
/// nothing is said. On mtp-rs's virtual phone, made of folders of this computer.
#[cfg(not(windows))]
#[test]
fn closed_anyway_the_phone_is_let_go() {
    use mtp_rs::virtual_device::unregister_virtual_device;
    if own_folder("save_dialogs::closing_tests::closed_anyway_the_phone_is_let_go") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // Noise, so that its PNG is longer than the first window of a file (8 MiB).
    let noise = |x: u32, y: u32| (x.wrapping_mul(2_654_435_761).wrapping_add(y.wrapping_mul(40_503)).wrapping_mul(x ^ y | 1) >> 13) as u8;
    let picture = image::RgbImage::from_fn(2400, 1600, |x, y| image::Rgb([noise(x, y), noise(y, x), noise(x + 7, y + 3)]));
    for how in ["save-as", "save"] {
        let root = folder(&format!("closing-phone-{how}"), &[]);
        let (serial, device) = virtual_phone(&root, how, &picture);
        let dcim = root.join("phone/DCIM");
        let before = bytes(&dcim.join("a.png"));
        let mut h = super::leave_tests::turned_there(Harness::open(&format!("mtp://{serial}/Internal storage/DCIM/")));
        let (path, store) = (h.app.files()[0].path.clone(), h.app.loader.as_ref().unwrap().store());
        let crate::source::Store::Mtp(phone) = &store else { panic!("not the phone") };
        let write = if how == "save" {
            let write = held(&format!("between windows {}", crate::source::save_names(&path).0));
            h.app.ask_save();
            h.until(|a| a.save_ready.is_some(), "the question");
            frames(&mut h);
            h.key(enter());
            write
        } else {
            let new = "Internal storage/DCIM/new.png";
            let (write, stop) = (held(&format!("between windows {new}")), crate::save_stop::Stop::default());
            h.app.loader.as_ref().unwrap().save(new.into(), std::sync::Arc::new(before.clone()), stop.clone());
            h.app.ending.quit_jobs.saves.push(crate::quit_jobs::SaveAs { base: h.app.base.clone(), path: new.into(), phone: true, stop });
            // Its turn is no part of this: not asked about.
            h.app.turn = Default::default();
            write
        };
        h.until(|_| write.begun(), "the first window written");
        assert_eq!(names(&dcim).len(), 2, "{how}: {:?}", names(&dcim));
        press_close_anyway(&mut h);
        goes(&mut h);
        // The phone goes on once EyeCanSee, ending, has asked it to stop, or has ended.
        let ended = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let goes_on = std::thread::spawn({
            let (phone, ended) = (phone.clone(), ended.clone());
            move || {
                while !phone.asked_to_stop() && !ended.load(std::sync::atomic::Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                write.go();
            }
        });
        h.app.at_exit();
        let (left, open) = (names(&dcim), h.app.rt.block_on(async { tokio::time::timeout(std::time::Duration::from_secs(60), phone.session_open()).await }));
        ended.store(true, std::sync::atomic::Ordering::SeqCst);
        goes_on.join().unwrap();
        assert_eq!(left, ["a.png"], "{how}: a piece left on the phone, or the file saved");
        assert_eq!(open, Ok(false), "{how}: the session is still open");
        assert!(bytes(&dcim.join("a.png")) == before, "{how}: the original touched");
        assert!(h.app.error.is_none() && h.app.notice.is_none(), "{how}: something said: {:?}", h.app.error);
        assert_eq!(crate::kept::start::State::at_start().to_come(), how == "save", "{how}: the photo kept, offered at the next start");
        drop((h, store));
        unregister_virtual_device(device);
    }
}

/// "Close EyeCanSee" over a photo of a phone being saved: once it is saved nothing more is read of the
/// phone, neither its new picture for the viewer nor its thumbnail for the grid. Of a big photo (189 MB
/// on a Redmi Note 9 Pro, 25/12) that read held the phone past the limit, and its session was never
/// closed. On mtp-rs's virtual phone, made of folders of this computer.
#[cfg(not(windows))]
#[test]
fn nothing_read_of_the_phone_once_closing() {
    use mtp_rs::virtual_device::unregister_virtual_device;
    if own_folder("save_dialogs::closing_tests::nothing_read_of_the_phone_once_closing") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for how in ["shown", "left"] {
        let root = folder(&format!("closing-read-{how}"), &[]);
        let (serial, device) = virtual_phone(&root, how, &image::RgbImage::new(8, 6));
        let mut h = super::leave_tests::turned_there(Harness::open(&format!("mtp://{serial}/Internal storage/DCIM/")));
        let write = save_shown(&mut h);
        if how == "left" {
            h.key(Key::Escape);
        }
        h.app.settings.close_to_grid = false;
        assert!(!h.close(), "{how}: closed with the photo half written");
        close_eyecansee(&mut h, "phone", 1);
        h.until(|a| a.pending.is_empty(), "nothing being read");
        write.go();
        let wait = crate::test_wait::Wait::new();
        while !closing(&h) {
            wait.check(|| format!("{how}: not closing: saving {:?}, error {:?}", h.app.saving, h.app.error));
            std::thread::sleep(std::time::Duration::from_millis(5));
            h.frame(Vec::new());
            assert!(h.app.pending.is_empty(), "{how}: the picture read again as EyeCanSee closes");
        }
        // The folder read again comes just then: neither the picture nor the thumbnails are asked for.
        let dir = h.app.dir.clone();
        let Some(Ok(listing)) = h.app.listings.get(&dir) else { panic!("{how}: not listed") };
        let again = listing.clone();
        h.app.swap_listing(&dir, again);
        assert!(h.close(), "{how}: the close held back");
        assert!(h.app.pending.is_empty(), "{how}: the picture read again in the last frame");
        assert!(h.app.thumb_state.thumb_queue_key.is_none(), "{how}: the thumbnails asked for again");
        drop(h);
        unregister_virtual_device(device);
    }
}
