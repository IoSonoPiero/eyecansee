//! The files being saved all written while the question of the ✕ is open, before its answer (D399):
//! the question went, and EyeCanSee stayed open, to be closed once more. It closes by itself, the ✕
//! was pressed already; not when a save failed, nor at the end of another job, nor after "Keep saving".

use eframe::egui::{Key, ViewportCommand};

use super::After;
use super::closing_tests::{changed_meanwhile, closing, frames, goes, turned_in_the_grid, writing};
use super::leave_tests::{held_answers, next, pass, press_save, size, turned};
use super::left_tests::{Answers, made};
use crate::actions::Act;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::loader::Msg;
use crate::replace::seen::meanwhile::Held;
use crate::transform::Op;

/// The ✕: the question, drawn, not closing.
#[track_caller]
fn asked(h: &mut Harness) {
    assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ did not ask");
    still_asked(h);
}

#[track_caller]
fn still_asked(h: &mut Harness) {
    for _ in 0..3 {
        h.frame(Vec::new());
        assert!(h.app.ending.quit_jobs.asking && !closing(h), "the question gone, or closing, with a file still to save");
    }
}

/// Frames, `each` before every one, until the question goes by itself: whether EyeCanSee closes with it.
#[track_caller]
fn closes_after(h: &mut Harness, each: impl Fn(&Harness)) -> bool {
    let wait = crate::test_wait::Wait::new();
    while h.app.ending.quit_jobs.asking {
        wait.check(|| format!("the question still open: saving {:?}, error {:?}", h.app.saving, h.app.error));
        std::thread::sleep(std::time::Duration::from_millis(5));
        each(h);
        h.frame(Vec::new());
    }
    closing(h)
}

#[track_caller]
fn closes_by_itself(h: &mut Harness) -> bool {
    closes_after(h, |_| {})
}

#[track_caller]
fn stays_open(h: &mut Harness, how: &str) {
    for _ in 0..3 {
        h.frame(Vec::new());
        assert!(!closing(h) && !h.app.ending.quit_jobs.waits(), "{how}: closing, or still waiting to");
    }
}

/// The Save as… page of a.png, a file of it being written, made up: its place and its path.
fn save_as(name: &str) -> (Harness, String, String) {
    let mut h = Harness::new(&folder(name, &["a.png"]));
    h.app.open_convert(Some(h.app.files()[0].path.clone()));
    h.until(|a| a.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "the picture encoded");
    let path = format!("{}made-up.png", h.app.dir);
    h.app.save_as_made_up(&path, false);
    let base = h.app.base.clone();
    (h, base, path)
}

/// a.png turned and left with Save, its file only prepared: the loader's answers are held.
fn prepared(name: &str) -> (std::path::PathBuf, Harness, Answers) {
    let (dir, mut h) = turned(name);
    let answers = held_answers(&mut h);
    next(&mut h);
    press_save(&mut h);
    h.key(Key::Escape);
    assert!(h.app.viewing.is_none() && h.app.save_being_prepared(), "not left while it is prepared");
    (dir, h, answers)
}

/// One photo left, one still shown, three of the grid (closing only after the last), one only
/// prepared when the ✕ came, and a Save as….
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn every_file_saved_closes() {
    if own_folder("save_dialogs::closing_alone_tests::every_file_saved_closes") {
        return;
    }
    for how in ["left", "shown"] {
        let (dir, mut h, write) = writing(&format!("alone-{how}"));
        if how == "left" {
            h.key(Key::Escape);
        }
        h.app.settings.close_to_grid = false;
        asked(&mut h);
        write.go();
        assert!(closes_by_itself(&mut h), "{how}: open once the photo was saved");
        assert!(h.app.saving.is_empty() && h.close(), "{how}: the close held back");
        assert_eq!(size(&dir.join("a.png")), (6, 8), "{how}");
    }

    let (dir, mut h, writes) = turned_in_the_grid("alone-grid");
    asked(&mut h);
    for (left, write) in [(2, &writes[0]), (1, &writes[1])] {
        write.go();
        h.until(|a| a.saving.len() == left, "one more written");
        still_asked(&mut h);
    }
    writes[2].go();
    assert!(closes_by_itself(&mut h) && h.close(), "open once the three photos were saved");
    assert_eq!(["a.png", "b.png", "c.png"].map(|n| size(&dir.join(n))), [(6, 8); 3]);

    let (dir, mut h, answers) = prepared("alone-prepared");
    asked(&mut h);
    assert!(closes_after(&mut h, |h| pass(h, &answers, |_| true)) && h.close(), "open once the photo prepared was saved");
    assert_eq!(size(&dir.join("a.png")), (6, 8));

    let (mut h, base, path) = save_as("alone-save-as");
    asked(&mut h);
    h.app.tx.send(Msg::Saved(base, path.clone(), Ok(path))).unwrap();
    assert!(closes_by_itself(&mut h) && h.close(), "open once the Save as… was written");
}

/// What was to come with the close comes with this one too: EyeCanSee opened again after Restart.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_restart_comes_with_it() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static STARTED: AtomicUsize = AtomicUsize::new(0);
    if own_folder("save_dialogs::closing_alone_tests::a_restart_comes_with_it") {
        return;
    }
    let (_, mut h, write) = writing("alone-restart");
    h.app.ending.at_close.restart = || {
        STARTED.fetch_add(1, Ordering::SeqCst);
        Ok(())
    };
    let ctx = h.ctx.clone();
    h.app.close_then(&ctx, crate::update::at_close::Then::Restart);
    // The close it sends comes back as a ✕.
    asked(&mut h);
    write.go();
    assert!(closes_by_itself(&mut h), "open once the photo was saved");
    assert_eq!(STARTED.load(Ordering::SeqCst), 0, "opened again before the end");
    assert!(h.close(), "the close held back");
    assert_eq!(STARTED.load(Ordering::SeqCst), 1);
}

/// One that fails: EyeCanSee stays open and says so, also when the others are saved after it, and
/// when nothing of it was written yet. The next ✕ closes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_that_fails_keeps_it_open() {
    if own_folder("save_dialogs::closing_alone_tests::one_that_fails_keeps_it_open") {
        return;
    }
    for how in ["left", "grid"] {
        let name = format!("alone-fails-{how}");
        let (dir, mut h, writes) = if how == "grid" {
            turned_in_the_grid(&name)
        } else {
            let (dir, mut h, write) = writing(&name);
            h.key(Key::Escape);
            (dir, h, vec![write])
        };
        h.app.watcher = None;
        asked(&mut h);
        changed_meanwhile(&dir.join("a.png"));
        writes[0].go();
        if how == "grid" {
            h.until(|a| a.saving.len() == 2, "the first ended");
            still_asked(&mut h);
            writes[1..].iter().for_each(Held::go);
        }
        assert!(!closes_by_itself(&mut h), "{how}: closed after a save that failed");
        stays_open(&mut h, how);
        assert!(h.app.saving.is_empty() && (h.app.error.is_some() || h.app.notice.is_some()), "{how}: not said");
        assert!(h.close(), "{how}: the next ✕ held back");
    }

    let (dir, mut h, answers) = prepared("alone-fails-prepared");
    asked(&mut h);
    let Msg::Prepared(base, path, of, _) = made(&answers) else { unreachable!() };
    h.app.tx.send(Msg::Prepared(base, path, of, Err(("error-detail", "made up".into())))).unwrap();
    assert!(!closes_by_itself(&mut h), "closed over a photo that could not be prepared");
    stays_open(&mut h, "prepared");
    assert!(h.app.error.is_some() && size(&dir.join("a.png")) == (8, 6), "not said, or written");

    let (mut h, base, path) = save_as("alone-fails-save-as");
    asked(&mut h);
    h.app.tx.send(Msg::Saved(base, path, Err((crate::fault::NAME_NOT_HERE, "made up".into())))).unwrap();
    assert!(!closes_by_itself(&mut h), "closed after a Save as… that failed");
    stays_open(&mut h, "save as");
    assert!(h.app.convert.as_ref().is_some_and(|w| w.error_shown().is_some()), "the error not on the page");
}

/// "Keep saving": the close is given up, and the end of the save does not close EyeCanSee.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn keep_saving_gives_the_close_up() {
    if own_folder("save_dialogs::closing_alone_tests::keep_saving_gives_the_close_up") {
        return;
    }
    let (dir, mut h, write) = writing("alone-keep");
    h.key(Key::Escape);
    asked(&mut h);
    h.key(Key::Escape);
    assert!(!h.app.ending.quit_jobs.asking && h.app.saving.len() == 1, "Keep saving");
    write.go();
    let wait = crate::test_wait::Wait::new();
    while !h.app.saving.is_empty() {
        wait.check(|| "the photo not written".to_string());
        std::thread::sleep(std::time::Duration::from_millis(5));
        h.frame(Vec::new());
        assert!(!closing(&h), "closing after Keep saving");
    }
    stays_open(&mut h, "keep");
    assert_eq!(size(&dir.join("a.png")), (6, 8));
}

/// Something else to ask is asked, as by any ✕: another photo turned and not saved, whose Cancel
/// keeps EyeCanSee open. Over the editor, nothing changed in it, both close.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn another_question_is_asked() {
    if own_folder("save_dialogs::closing_alone_tests::another_question_is_asked") {
        return;
    }
    let (dir, mut h, write) = writing("alone-turn");
    h.app.settings.close_to_grid = false;
    h.key(Key::ArrowRight);
    h.until(|a| a.zoom_of == Some(1), "b.png shown");
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    assert!(h.app.turn_unsaved(), "b.png not turned");
    asked(&mut h);
    write.go();
    assert!(closes_by_itself(&mut h), "open once a.png was saved");
    assert!(!h.close() && matches!(h.app.after_turn, Some(After::Quit)), "the turn of b.png not asked about");
    frames(&mut h);
    h.key(Key::Escape);
    assert!(h.app.after_turn.is_none() && h.app.turn_unsaved(), "Cancel");
    stays_open(&mut h, "turn");
    assert_eq!((size(&dir.join("a.png")), size(&dir.join("b.png"))), ((6, 8), (8, 6)));

    let (_, mut h, write) = writing("alone-editor");
    h.key(Key::Escape);
    h.app.settings.close_to_grid = false;
    h.app.open_editor(Some(h.app.files()[1].path.clone()), crate::edit_page::Tool::Select);
    h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the picture in the editor");
    asked(&mut h);
    write.go();
    assert!(closes_by_itself(&mut h), "open once a.png was saved, the editor over the grid");
    goes(&mut h);
}

/// Only for the files being saved: a deletion still under way after them asks its own question,
/// whose end closes nothing. One that ends before them does not hold the close, unless it says something.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn another_job_beside() {
    if own_folder("save_dialogs::closing_alone_tests::another_job_beside") {
        return;
    }
    for how in ["after", "before", "said"] {
        let (_, mut h, write) = writing(&format!("alone-beside-{how}"));
        h.key(Key::Escape);
        // A deletion under way, made up: one file left.
        h.app.deleting.left = 1;
        asked(&mut h);
        if how == "after" {
            write.go();
            h.until(|a| a.saving.is_empty(), "the photo written");
            still_asked(&mut h);
            h.app.deleting.left = 0;
        } else {
            h.app.deleting.left = 0;
            if how == "said" {
                h.app.error = Some("made up".into());
            }
            still_asked(&mut h);
            write.go();
        }
        assert_eq!(closes_by_itself(&mut h), how == "before", "{how}");
        assert_eq!(h.app.error.is_some(), how == "said", "{how}: {:?}", h.app.error);
        if how != "before" {
            stays_open(&mut h, how);
        }
    }
}

/// The question open and the window no longer shown: closed as the photo is written, no frame
/// drawn. If the save fails EyeCanSee stays open and asks to be looked at.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_window_not_shown() {
    use crate::window_close::hidden::tests::{pass_drawn, pass_not_drawn};
    if own_folder("save_dialogs::closing_alone_tests::the_window_not_shown") {
        return;
    }
    for fails in [false, true] {
        let (dir, mut h, write) = writing(&format!("alone-unseen-{fails}"));
        h.app.watcher = None;
        h.key(Key::Escape);
        h.clock = Some(1000.0);
        asked(&mut h);
        let mut frame = eframe::Frame::_new_kittest();
        // Made-up times, later than any frame of the harness.
        let mut time = 1001.0;
        for _ in 0..3 {
            time += 0.1;
            let (commands, _) = pass_not_drawn(&mut h, &mut frame, time, false);
            assert!(commands.is_empty(), "{commands:?} with the photo half written");
        }
        if fails {
            changed_meanwhile(&dir.join("a.png"));
        }
        write.go();
        let wait = crate::test_wait::Wait::new();
        let commands = loop {
            wait.check(|| format!("fails {fails}: nothing done, the window not shown: saving {:?}", h.app.saving));
            std::thread::sleep(std::time::Duration::from_millis(5));
            time += 0.1;
            let (commands, _) = pass_not_drawn(&mut h, &mut frame, time, false);
            if commands.iter().any(|c| matches!(c, ViewportCommand::Close | ViewportCommand::Focus)) {
                break commands;
            }
        };
        assert_eq!(commands.contains(&ViewportCommand::Close), !fails, "{commands:?}");
        assert!(h.app.saving.is_empty() && !h.app.ending.quit_jobs.asking);
        let (after, closes_now) = pass_not_drawn(&mut h, &mut frame, time + 0.1, true);
        assert_eq!(closes_now, !fails, "{after:?}");
        if fails {
            let (after, closes_now) = pass_drawn(&mut h, &mut frame, time + 0.2, false);
            assert!(!closes_now && !after.contains(&ViewportCommand::Close), "closed as the error came up: {after:?}");
            assert!(h.app.error.is_some() || h.app.notice.is_some(), "not said");
        } else {
            assert_eq!(size(&dir.join("a.png")), (6, 8));
        }
    }
}
