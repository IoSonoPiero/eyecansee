//! The picture left while the Save chosen on leaving it is not done yet (`left`): the save goes on
//! by itself, over its own file only. The answers of the loader are held, as of a slow phone.

use std::path::{Path, PathBuf};

use eframe::egui::Key;

use super::After;
use super::leave_tests::{held_answers, next, pass, press_save, size, turned, turned_in, viewed};
use super::plain;
use crate::actions::Act;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::loader::Msg;
use crate::navigation::Go;
use crate::source::Deletion;
use crate::transform::Op;

pub(super) type Answers = std::sync::mpsc::Receiver<Msg>;

/// a.png of a new folder `name` turned, left with Save, its file not read yet: the loader's
/// answers are held (`held_answers`).
fn left_reading(name: &str) -> (PathBuf, Harness, Answers) {
    let (dir, mut h) = turned(name);
    let answers = held_answers(&mut h);
    next(&mut h);
    press_save(&mut h);
    assert!(h.app.turn_leaving() && viewed(&h).as_deref() == Some("a.png"));
    (dir, h, answers)
}

/// The answers held given to the app until nothing is being saved, no question in any frame.
pub(super) fn saved_at_last(h: &mut Harness, answers: &Answers) {
    let wait = crate::test_wait::Wait::within(crate::test_wait::SECS);
    while !h.app.saving.is_empty() {
        wait.check(|| format!("saving {:?}, error {:?}", h.app.saving, h.app.error));
        pass(h, answers, |_| true);
        h.frame(Vec::new());
        assert!(!h.app.answering(), "asked about something");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(h.app.left_saves.is_empty() && h.app.error.is_none(), "{:?}", h.app.error);
}

/// While the file is read (a slow phone or server) the picture is left at once by Esc, the arrows
/// and another folder, and the save asked for is done over its own file only. While it is written,
/// left at once too.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn left_while_it_is_prepared() {
    if own_folder("save_dialogs::left_tests::left_while_it_is_prepared") {
        return;
    }
    let sizes = |dir: &Path| (size(&dir.join("a.png")), size(&dir.join("b.png")));
    let (dir, mut h, answers) = left_reading("leave-wait-esc");
    h.key(Key::Escape);
    assert!(h.app.viewing.is_none(), "Esc did nothing");
    saved_at_last(&mut h, &answers);
    assert_eq!(sizes(&dir), ((6, 8), (8, 6)));

    // The next picture, turned too meanwhile: its turn stays its own, not saved.
    let (dir, mut h, answers) = left_reading("leave-wait-next");
    h.key(Key::ArrowRight);
    assert!(viewed(&h).as_deref() == Some("b.png") && h.app.turn.is_none(), "the arrow did nothing, or b.png turned");
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    saved_at_last(&mut h, &answers);
    assert_eq!((sizes(&dir), h.app.turn_unsaved()), (((6, 8), (8, 6)), true));

    // The folder above, and another place of the same paths: still over its own file.
    let (dir, mut h, answers) = left_reading("leave-wait-up");
    h.app.go_up();
    assert!(h.app.viewing.is_none() && !dir.ends_with(h.app.dir.trim_end_matches('/')), "still in the folder");
    h.app.base = "made-up://elsewhere/".into();
    saved_at_last(&mut h, &answers);
    assert_eq!(sizes(&dir), ((6, 8), (8, 6)));

    // Written: left at once, as before.
    let (_, mut h) = turned("leave-wait-written");
    let path = h.app.files()[0].path.clone();
    h.app.saving.begin(&h.app.base, path.clone());
    h.app.after_save = Some(h.app.leaving(After::Close, path, Deletion::SystemTrash));
    h.app.after_save.iter_mut().for_each(|l| l.writing = true);
    h.app.go(Go::Next);
    assert!(viewed(&h).as_deref() == Some("b.png") && h.app.after_save.is_none());
}

/// The ✕ while the file is read asks, as during the other saves. "Keep saving": saved, then what
/// was asked first. "Close EyeCanSee": closed at once, nothing written, no other question; the
/// same with the picture left.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_while_it_is_prepared_asks() {
    if own_folder("save_dialogs::left_tests::the_x_while_it_is_prepared_asks") {
        return;
    }
    let (dir, mut h, answers) = left_reading("leave-x-keep");
    assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ did not ask");
    h.frame(Vec::new());
    let says = h.app.i18n.t_args("quit-save-as-ask", &[("to", "other")]);
    assert!(h.visible(&plain(says.lines().next().unwrap())), "{says}: {:?}", h.painted);
    h.key(Key::Escape);
    assert!(!h.app.ending.quit_jobs.asking && h.app.turn_leaving(), "Keep saving dropped the save");
    saved_at_last(&mut h, &answers);
    assert!(size(&dir.join("a.png")) == (6, 8) && viewed(&h).as_deref() == Some("b.png"));

    for left in [false, true] {
        let (dir, mut h, answers) = left_reading(if left { "leave-x-left" } else { "leave-x-close" });
        if left {
            h.key(Key::Escape);
        }
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "left {left}: the ✕ did not ask");
        h.frame(Vec::new());
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        assert!(h.app.ending.quitting.is_some() && h.app.saving.is_empty(), "left {left}: not closing");
        assert!(h.close() && h.app.after_turn.is_none(), "left {left}: asked again");
        // The picture was made all the same: its answer comes only now.
        h.app.tx.send(made(&answers)).unwrap();
        pass(&h, &answers, |_| true);
        h.frame(Vec::new());
        assert!(h.app.saving.is_empty(), "left {left}: being written after all");
        assert_eq!(size(&dir.join("a.png")), (8, 6), "left {left}: written after all");
    }
}

/// The new file loses quality, and its picture was left meanwhile: asked where the user is by
/// then, never written without. Cancel leaves the original; Save writes it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn asked_after_it_was_left() {
    if own_folder("save_dialogs::left_tests::asked_after_it_was_left") {
        return;
    }
    for save in [false, true] {
        let dir = folder(if save { "leave-asked-yes" } else { "leave-asked-no" }, &["b.png"]);
        image::DynamicImage::new_rgb8(50, 30).save(dir.join("a.jpg")).unwrap();
        let before = std::fs::read(dir.join("a.jpg")).unwrap();
        let mut h = turned_in(&dir);
        let answers = held_answers(&mut h);
        next(&mut h);
        press_save(&mut h);
        h.key(Key::Escape);
        assert!(h.app.viewing.is_none(), "Esc did nothing");
        let wait = crate::test_wait::Wait::within(crate::test_wait::SECS);
        while !h.app.left_asking() {
            wait.check(|| format!("not asked: {:?}", h.app.error));
            pass(&h, &answers, |_| true);
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let says = plain(&h.app.save_confirm_text("a.jpg", h.app.original_goes(&h.app.files()[0].path).unwrap(), true));
        assert!(h.visible(says.lines().next().unwrap()), "{says}: {:?}", h.painted);
        assert!(std::fs::read(dir.join("a.jpg")).unwrap() == before, "written before the answer");
        h.key(if save { crate::audit_family_1::enter() } else { Key::Escape });
        saved_at_last(&mut h, &answers);
        let after = std::fs::read(dir.join("a.jpg")).unwrap();
        assert_eq!((after != before, size(&dir.join("a.jpg"))), (save, if save { (30, 50) } else { (50, 30) }));
    }
}

/// The file not read, its picture left: said, nothing left to do, and the picture shown by then
/// keeps its turn.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_error_after_it_was_left_is_said() {
    if own_folder("save_dialogs::left_tests::an_error_after_it_was_left_is_said") {
        return;
    }
    let (dir, mut h, answers) = left_reading("leave-left-error");
    let (base, path, turn) = (h.app.base.clone(), h.app.files()[0].path.clone(), h.app.turn);
    h.key(Key::ArrowRight);
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    drop(answers);
    h.app.tx.send(Msg::Prepared(base, path, (turn, 0), Err(("error-detail", "made up".into())))).unwrap();
    h.frame(Vec::new());
    assert!(h.app.left_saves.is_empty() && h.app.saving.is_empty());
    // Of which picture: another one is shown (SALNOM).
    assert_eq!(h.app.error.as_deref(), Some(not_saved(&h, "a.png").as_str()));
    assert!(viewed(&h).as_deref() == Some("b.png") && h.app.turn_unsaved(), "the turn of b.png lost");
    assert_eq!(size(&dir.join("a.png")), (8, 6));
}

/// What is said of the picture `name`, not saved by the made-up error "made up", once it is not shown.
fn not_saved(h: &Harness, name: &str) -> String {
    format!("{} {name}.\n(made up)", if h.app.i18n.t("save-yes") == "Save" { "Cannot save" } else { "Impossibile salvare" })
}

/// SALNOM: the error of a save names its picture when another one is shown, the grid, or another place, not
/// while it is still the one shown, nor when the reason names it already.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_failed_names_the_picture_no_longer_shown() {
    if own_folder("save_dialogs::left_tests::a_save_failed_names_the_picture_no_longer_shown") {
        return;
    }
    let (_, mut h) = turned("save-failed-name");
    let (base, path) = (h.app.base.clone(), h.app.files()[0].path.clone());
    let fails = |h: &mut Harness, base: &str, e: (&'static str, String)| {
        h.app.tx.send(Msg::Replaced(base.to_string(), path.clone(), Err(e))).unwrap();
        h.frame(Vec::new());
        h.app.error.take().expect("not said")
    };
    let e = || ("error-detail", "made up".to_string());
    for lang in ["en", "it"] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        h.app.viewing = Some(0);
        assert_eq!(fails(&mut h, &base, e()), h.app.i18n.save_failed(&e()), "{lang}: shown");
        assert_eq!(fails(&mut h, "sftp://made-up.example/", e()), not_saved(&h, "a.png"), "{lang}: of another place");
        for viewing in [Some(1), None] {
            h.app.viewing = viewing;
            assert_eq!(fails(&mut h, &base, e()), not_saved(&h, "a.png"), "{lang}: {viewing:?}");
            let named = ("save-changed-meanwhile", "a.png".to_string());
            assert_eq!(fails(&mut h, &base, named), photo_changed(&h, "a.png"), "{lang}: {viewing:?}");
        }
        // Save as…, its page closed before the end.
        h.app.tx.send(Msg::Saved(base.clone(), format!("{}new.png", h.app.dir), Err(e()))).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.error.take(), Some(not_saved(&h, "new.png")), "{lang}: a new file");
    }
}

/// Turned again after Save, then left: what is prepared is not what is shown, so it asks again.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn turned_again_then_left_asks_again() {
    if own_folder("save_dialogs::left_tests::turned_again_then_left_asks_again") {
        return;
    }
    let (dir, mut h, answers) = left_reading("leave-again-left");
    let before = std::fs::read(dir.join("a.png")).unwrap();
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    h.app.close_viewer();
    assert!(h.app.after_turn.is_some() && h.app.saving.is_empty(), "left, the second turn lost");
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    press_save(&mut h);
    let wait = crate::test_wait::Wait::within(crate::test_wait::SECS);
    while h.app.viewing.is_some() {
        wait.check(|| format!("saving {:?}, error {:?}, asked {}", h.app.saving, h.app.error, h.app.save_ready.is_some()));
        pass(&h, &answers, |_| true);
        h.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // Upside down: as wide as before, but written.
    assert!(size(&dir.join("a.png")) == (8, 6) && std::fs::read(dir.join("a.png")).unwrap() != before && h.app.error.is_none());
}

/// Frames, the answers held given to the app, until `done`.
#[track_caller]
pub(super) fn answered_until(h: &mut Harness, answers: &Answers, what: &str, done: impl Fn(&crate::App) -> bool) {
    let wait = crate::test_wait::Wait::within(crate::test_wait::SECS);
    while !done(&h.app) {
        wait.check(|| format!("{what}: saving {:?}, error {:?}, asked {}", h.app.saving, h.app.error, h.app.left_asking()));
        pass(h, answers, |_| true);
        h.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The picture made, its answer still held: from now on the file may change.
#[track_caller]
pub(super) fn made(answers: &Answers) -> Msg {
    let wait = crate::test_wait::limit(crate::test_wait::SECS);
    loop {
        let m = answers.recv_timeout(wait).expect("not prepared");
        if matches!(m, Msg::Prepared(..)) {
            return m;
        }
    }
}

pub(super) fn bytes(file: &Path) -> Vec<u8> {
    std::fs::read(file).unwrap()
}

/// The files of `dir`, its trash and what a save cut short leaves included.
pub(super) fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// What is said of the photo `name` changed meanwhile: nothing about pages, which it has not.
fn photo_changed(h: &Harness, name: &str) -> String {
    let said = h.app.i18n.save_failed(&("save-changed-meanwhile", name.into()));
    let words = [" has changed in the meantime: nothing was saved.", " nel frattempo è cambiato: non è stato salvato niente."];
    assert!(said.contains(name) && words.iter().any(|w| said.contains(w)), "{said}");
    said
}

/// The file changed, gone, or another one under its name by the time it would be written, its
/// picture left: nothing is written, nothing is moved, and it is said.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn never_over_another_file() {
    if own_folder("save_dialogs::left_tests::never_over_another_file") {
        return;
    }
    for what in ["changed", "gone", "another"] {
        let (dir, mut h, answers) = left_reading(&format!("left-file-{what}"));
        h.app.watcher = None;
        let (a, b) = (dir.join("a.png"), dir.join("b.png"));
        image::DynamicImage::new_rgb8(20, 10).save(&b).unwrap();
        let other = bytes(&b);
        h.key(Key::Escape);
        let ready = made(&answers);
        match what {
            "changed" => std::fs::write(&a, &other).unwrap(),
            "gone" => std::fs::remove_file(&a).unwrap(),
            _ => std::fs::rename(&b, &a).unwrap(),
        }
        let left = names(&dir);
        h.app.tx.send(ready).unwrap();
        answered_until(&mut h, &answers, what, |a| a.saving.is_empty());
        let said = h.app.error.take().unwrap_or_else(|| panic!("{what}: not said"));
        assert!(h.app.left_saves.is_empty() && (what == "gone" || said == photo_changed(&h, "a.png")), "{what}: {said}");
        assert_eq!(names(&dir), left, "{what}");
        assert!(left.iter().all(|n| bytes(&dir.join(n)) == other), "{what}: written over");
    }
}

/// Not over a file changed while the question on it is open, the picture still shown: the turn stays.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn never_over_a_file_changed_under_the_question() {
    if own_folder("save_dialogs::left_tests::never_over_a_file_changed_under_the_question") {
        return;
    }
    let (dir, mut h) = turned("left-question-changed");
    h.app.watcher = None;
    h.app.ask_save();
    h.until(|a| a.save_ready.is_some(), "the question");
    std::fs::copy(dir.join("b.png"), dir.join("a.png")).unwrap();
    image::DynamicImage::new_rgb8(20, 10).save(dir.join("a.png")).unwrap();
    let other = bytes(&dir.join("a.png"));
    h.frame(Vec::new());
    h.key(crate::audit_family_1::enter());
    h.until(|a| a.saving.is_empty() && a.save_ready.is_none(), "the save ended");
    assert!(bytes(&dir.join("a.png")) == other && names(&dir) == ["a.png", "b.png"], "written over");
    assert_eq!(h.app.error.take(), Some(photo_changed(&h, "a.png")));
    assert!(h.app.turn_unsaved(), "the turn lost");
}

/// Not written (the folder closed to writing), its picture left: said, the original as it was.
#[test]
#[cfg(unix)]
fn not_written_after_it_was_left_is_said() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_skip::as_a_user();
    if own_folder("save_dialogs::left_tests::not_written_after_it_was_left_is_said") {
        return;
    }
    let (dir, mut h, answers) = left_reading("left-not-written");
    let before = bytes(&dir.join("a.png"));
    h.key(Key::ArrowRight);
    let allow = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
    allow(0o555);
    answered_until(&mut h, &answers, "refused", |a| a.saving.is_empty());
    allow(0o755);
    assert!(h.app.error.is_some() && h.app.left_saves.is_empty() && viewed(&h).as_deref() == Some("b.png"));
    assert!(bytes(&dir.join("a.png")) == before && names(&dir) == ["a.png", "b.png"]);
}

/// Two pictures saved and left one after the other, neither prepared yet: each over its own file.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn two_left_in_a_row() {
    if own_folder("save_dialogs::left_tests::two_left_in_a_row") {
        return;
    }
    let dir = folder("left-two", &["a.png", "c.png"]);
    image::DynamicImage::new_rgb8(20, 10).save(dir.join("b.png")).unwrap();
    let mut h = turned_in(&dir);
    h.until(|a| a.full.contains_key(&1), "b.png read ahead");
    let answers = held_answers(&mut h);
    next(&mut h);
    press_save(&mut h);
    h.key(Key::ArrowRight);
    assert_eq!(viewed(&h).as_deref(), Some("b.png"));
    h.app.act = Some(Act::Transform(Op::Half, None));
    h.frame(Vec::new());
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    next(&mut h);
    press_save(&mut h);
    h.key(Key::ArrowRight);
    assert!(viewed(&h).as_deref() == Some("c.png") && h.app.saving.len() == 2 && h.app.left_saves.len() == 2);
    saved_at_last(&mut h, &answers);
    let sizes = ["a.png", "b.png", "c.png"].map(|n| size(&dir.join(n)));
    assert_eq!((sizes, viewed(&h).as_deref()), ([(6, 8), (10, 20), (8, 6)], Some("c.png")));
}

/// The place or the folder changes under the viewer, nothing pressed there (an opening asked for
/// before, a device gone), or the slideshow starts: the save chosen is done all the same.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn another_place_under_it() {
    if own_folder("save_dialogs::left_tests::another_place_under_it") {
        return;
    }
    for what in ["folder", "place", "slideshow"] {
        let (dir, mut h, answers) = left_reading(&format!("left-under-{what}"));
        match what {
            "folder" => h.app.set_dir(String::new()),
            "place" => {
                h.app.leave_source();
                h.app.base = "made-up://elsewhere/".into();
                h.app.set_dir(String::new());
            }
            _ => {
                let ctx = h.ctx.clone();
                h.app.start_show(&ctx, None);
            }
        }
        saved_at_last(&mut h, &answers);
        assert_eq!((size(&dir.join("a.png")), size(&dir.join("b.png"))), ((6, 8), (8, 6)), "{what}");
        if what == "slideshow" {
            h.key(Key::Escape);
            assert!(h.app.show.is_none() && viewed(&h).as_deref() == Some("a.png") && h.app.turn.is_none(), "turned again");
        }
    }
}

/// Gone back to while it is saved: a turn there would go with the file written, so it is told that
/// the save is not over, and Ctrl+Z changes nothing. Once saved it turns as ever.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn not_turned_again_until_it_is_saved() {
    if own_folder("save_dialogs::left_tests::not_turned_again_until_it_is_saved") {
        return;
    }
    let (dir, mut h, answers) = left_reading("left-back");
    h.key(Key::ArrowRight);
    h.key(Key::ArrowLeft);
    assert!(viewed(&h).as_deref() == Some("a.png") && h.app.turn.is_none());
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    h.frame(Vec::new());
    let text = h.app.i18n.t_args("batch-busy", &[("n", "1"), ("name", "a\\.png")]);
    assert!(h.app.turn.is_none() && h.app.notice.as_ref().is_some_and(|n| n.text == text), "turned, or not told");
    h.key(Key::Escape);
    saved_at_last(&mut h, &answers);
    answered_until(&mut h, &answers, "a.png read again", |a| a.full.contains_key(&0) && a.held.is_none() && a.listing_pending.is_empty());
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    assert!(size(&dir.join("a.png")) == (6, 8) && h.app.turn_unsaved(), "not turned once saved");
}

/// Nowhere to go (the last picture): it stays shown, turned, and is saved; the arrow does not
/// lose the turn, nor does Ctrl+Z take it back under the save.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_arrow_that_goes_nowhere() {
    if own_folder("save_dialogs::left_tests::an_arrow_that_goes_nowhere") {
        return;
    }
    let (dir, mut h, answers) = left_reading("left-nowhere");
    let turn = h.app.turn;
    h.key(Key::ArrowLeft);
    assert!(viewed(&h).as_deref() == Some("a.png") && h.app.turn == turn);
    h.key_with(Key::Z, eframe::egui::Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(h.app.turn == turn && h.app.notice.is_some(), "taken back under the save");
    h.key(Key::Escape);
    saved_at_last(&mut h, &answers);
    assert!(size(&dir.join("a.png")) == (6, 8) && h.app.turn.is_none() && viewed(&h).as_deref() == Some("a.png"));
}

/// A save given up as the picture was turned again, then the first turn once more: the answer to
/// the first is thrown away and does not end the second.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_answer_of_a_save_given_up() {
    if own_folder("save_dialogs::left_tests::the_answer_of_a_save_given_up") {
        return;
    }
    let (dir, mut h, answers) = left_reading("left-given-up");
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    let first = made(&answers);
    next(&mut h);
    press_save(&mut h);
    assert_eq!((h.app.left_saves.len(), h.app.saving.len()), (1, 1));
    h.app.tx.send(first).unwrap();
    h.frame(Vec::new());
    assert!(h.app.left_saves.is_empty() && h.app.turn_leaving(), "the second save ended by the answer of the first");
    answered_until(&mut h, &answers, "saved", |a| a.saving.is_empty());
    assert!(viewed(&h).as_deref() == Some("b.png") && size(&dir.join("a.png")) == (8, 6) && h.app.error.is_none());
}

/// Too large for the memory: asked where the user is by then. Open anyway saves it, Cancel does not.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn too_large_asked_after_it_was_left() {
    if own_folder("save_dialogs::left_tests::too_large_asked_after_it_was_left") {
        return;
    }
    for open in [true, false] {
        let (dir, mut h, answers) = left_reading(if open { "left-large-yes" } else { "left-large-no" });
        let Msg::Prepared(base, path, of, _) = made(&answers) else { unreachable!() };
        h.key(Key::Escape);
        h.app.tx.send(Msg::Prepared(base, path, of, Err((crate::replace::TOO_LARGE, (1u64 << 40).to_string())))).unwrap();
        for _ in 0..4 {
            h.frame(Vec::new());
        }
        assert!(h.app.left_asking() && h.visible(&h.app.i18n.t("view-too-large-title")), "{:?}", h.painted);
        if open {
            let yes = h.app.i18n.t("view-open-anyway");
            let at = h.painted.iter().rev().find(|(t, _)| *t == yes).unwrap().1.center();
            h.click(at);
        } else {
            h.key(Key::Escape);
        }
        saved_at_last(&mut h, &answers);
        assert_eq!(size(&dir.join("a.png")), if open { (6, 8) } else { (8, 6) });
    }
}

/// The original would be deleted for good: asked where the user is by then, naming it, and the ✕
/// over that question asks first; closed, nothing is written.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn for_good_asked_after_it_was_left() {
    if own_folder("save_dialogs::left_tests::for_good_asked_after_it_was_left") {
        return;
    }
    for close in [false, true] {
        let (dir, mut h, answers) = left_reading(if close { "left-good-close" } else { "left-good-no" });
        h.app.settings.local_permanent = true;
        h.key(Key::ArrowRight);
        answered_until(&mut h, &answers, "asked", crate::App::left_asking);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let says = plain(&h.app.save_confirm_text("a.png", Deletion::Permanent, false));
        assert!(says.lines().filter(|l| !l.is_empty()).all(|l| h.visible(l)), "{says}: {:?}", h.painted);
        if close {
            assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ did not ask");
            h.frame(Vec::new());
            h.key(Key::ArrowLeft);
            h.key(Key::Enter);
            assert!(h.app.ending.quitting.is_some() && h.close(), "not closing");
        } else {
            // Cancel is the one highlighted.
            h.key(crate::audit_family_1::enter());
        }
        assert!(h.app.saving.is_empty() && h.app.left_saves.is_empty() && !h.app.left_asking());
        assert!(size(&dir.join("a.png")) == (8, 6) && names(&dir) == ["a.png", "b.png"]);
    }
}

/// A flip from the grid while a picture left is saved: its end says how many of its own were
/// saved, without waiting for the other nor counting it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_from_the_grid_meanwhile() {
    if own_folder("save_dialogs::left_tests::a_save_from_the_grid_meanwhile") {
        return;
    }
    let (dir, mut h, answers) = left_reading("left-grid");
    h.key(Key::Escape);
    let ready = made(&answers);
    let b = h.app.files()[1].path.clone();
    h.app.saving.begin(&h.app.base, b.clone());
    h.app.grid_save.batch_saved = Some((Op::FlipH, 0, 0));
    h.app.grid_save.batch = vec![(h.app.base.clone(), b.clone())];
    let turn = crate::transform::Turn::default().then(Op::FlipH);
    h.app.loader.as_ref().unwrap().replace(vec![b], turn, Deletion::SystemTrash);
    answered_until(&mut h, &answers, "the grid's save", |a| a.notice.is_some());
    let (said, one) = (h.app.notice.take().unwrap().text, h.app.i18n.t_args("batch-done", &[("n", "1"), ("op", "tf-flip-h"), ("what", "images")]));
    assert!(said == one && h.app.saving.len() == 1, "{said}");
    h.app.tx.send(ready).unwrap();
    saved_at_last(&mut h, &answers);
    assert!(h.app.notice.is_none() && size(&dir.join("a.png")) == (6, 8));
}

/// A page of a TIFF turned and saved, another page asked for: that page only is turned. Edit image…
/// waits for the save, and what it has to ask comes over the editor.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_page_of_a_tiff() {
    use crate::frames_view::saved_tests::on_page;
    use crate::save_back::pages::tests::assert_turned;
    if own_folder("save_dialogs::left_tests::a_page_of_a_tiff") {
        return;
    }
    let before = crate::tiff_file::tests::document(true);
    let (file, mut h) = on_page("left-page", "scan.tif", &before, 1);
    (h.app.settings.local_permanent, h.app.watcher) = (false, None);
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    let turn = h.app.turn;
    let path = h.app.files()[0].path.clone();
    let answers = held_answers(&mut h);
    h.key(Key::PageDown);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    press_save(&mut h);
    h.key(Key::PageDown);
    assert!(h.app.page_on_screen(&path) == 2 && h.app.turn.is_none() && !h.app.left_saves.is_empty(), "still on its page");
    // By now the original would be deleted for good: to be asked.
    h.app.settings.local_permanent = true;
    h.app.open_editor(None, crate::edit_page::Tool::Select);
    answered_until(&mut h, &answers, "asked over the editor", crate::App::left_asking);
    assert!(h.app.editor.is_some());
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    h.key(Key::Tab);
    h.key(crate::audit_family_1::enter());
    assert!(!h.app.left_asking() && h.app.editor.is_some(), "not answered over the editor");
    answered_until(&mut h, &answers, "saved", |a| a.saving.is_empty());
    assert_turned(&before, &bytes(&file), turn, Some(1));
}

/// The pages of the TIFF asked for (Extract pages…) while its save is prepared: they come once it
/// is saved, the picture not left.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn its_pages_wait_for_the_save() {
    use crate::frames_view::saved_tests::on_page;
    if own_folder("save_dialogs::left_tests::its_pages_wait_for_the_save") {
        return;
    }
    let (_, mut h) = on_page("left-pages", "scan.tif", &crate::tiff_file::tests::document(true), 1);
    (h.app.settings.local_permanent, h.app.watcher) = (false, None);
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    let answers = held_answers(&mut h);
    h.key(Key::PageDown);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    press_save(&mut h);
    h.app.open_pages(crate::pages_jobs::Op::Extract, None);
    assert!(!h.app.page_choice.open() && h.app.left_saves.is_empty());
    answered_until(&mut h, &answers, "the pages", |a| a.page_choice.open());
    assert!(h.app.saving.is_empty() && h.app.error.is_none());
}

/// A video turned and left while its save is prepared: turned over its own file, the picture beside
/// as it was.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_video_left() {
    if !crate::mpv::available() {
        crate::test_skip::skip("no libmpv");
        return;
    }
    if let Some(why) = crate::test_skip::ffmpeg_lacks(&[]) {
        crate::test_skip::skip(&why);
        return;
    }
    if own_folder("save_dialogs::left_tests::a_video_left") {
        return;
    }
    let dir = folder("left-video", &["b.png"]);
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), dir.join("a.mp4")).unwrap();
    let before = (bytes(&dir.join("a.mp4")), bytes(&dir.join("b.png")));
    let mut h = Harness::new(&dir);
    (h.app.settings.video_mute, h.app.settings.local_permanent, h.keep_painted) = (true, false, true);
    let path = h.app.files()[0].path.clone();
    assert!(path.ends_with("a.mp4"));
    h.app.viewing = Some(0);
    h.until_within(crate::audit_family_1::PLAYER_SECS, |a| a.player_of(&path).is_some(), "the video open");
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    let answers = held_answers(&mut h);
    next(&mut h);
    press_save(&mut h);
    // The system's FFmpeg may still be looked for: that wait has its own Esc.
    h.until(|a| a.turn_leaving(), "its save prepared");
    h.key(Key::Escape);
    assert!(h.app.viewing.is_none() && !h.app.left_saves.is_empty());
    saved_at_last(&mut h, &answers);
    let after = bytes(&dir.join("a.mp4"));
    assert!(!after.is_empty() && after != before.0 && bytes(&dir.join("b.png")) == before.1);
}
