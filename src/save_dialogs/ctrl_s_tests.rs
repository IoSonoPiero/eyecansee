//! Ctrl+S (`App::ask_save`) and its question, "Save over the original": the picture left before it
//! comes, or under it, and turned while the file is written. Nothing goes without a word. The
//! answers of the loader are held, as of a slow phone (`held_answers`).

use std::path::PathBuf;

use eframe::egui::{Key, Modifiers};

use super::leave_tests::{held_answers, pass, press_save, size, turned, viewed};
use super::left_tests::{Answers, answered_until, bytes, made, names, saved_at_last};
use super::plain;
use crate::actions::Act;
use crate::audit_family_1::{Harness, enter, own_folder};
use crate::loader::Msg;
use crate::transform::Op;

/// a.png of a new folder `name` turned, Ctrl+S pressed, its file not read yet.
fn reading(name: &str) -> (PathBuf, Harness, Answers) {
    let (dir, mut h) = turned(name);
    h.until(|a| a.full.contains_key(&1), "b.png read ahead");
    let answers = held_answers(&mut h);
    h.key_with(Key::S, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(h.app.saving.len() == 1 && !h.app.answering() && viewed(&h).as_deref() == Some("a.png"), "not being prepared");
    (dir, h, answers)
}

/// The same, the question open and drawn.
fn asked(name: &str) -> (PathBuf, Harness, Answers) {
    let (dir, mut h, answers) = reading(name);
    answered_until(&mut h, &answers, "the question", |a| a.save_ready.is_some());
    frames(&mut h);
    question(&h, true);
    (dir, h, answers)
}

fn frames(h: &mut Harness) {
    for _ in 0..3 {
        h.frame(Vec::new());
    }
}

/// "Save over the original", about a.png, is on screen, or not.
#[track_caller]
fn question(h: &Harness, open: bool) {
    let says = plain(&h.app.i18n.t_args("save-confirm-trash", &[("name", "a\\.png")]));
    assert_eq!(says.lines().filter(|l| !l.is_empty()).all(|l| h.visible(l)), open, "{says}: {:?}", h.painted);
}

/// The ways out of the picture that the user has, and those of a place or a folder that changes
/// under the viewer.
fn leave(h: &mut Harness, how: &str) {
    match how {
        "esc" => h.key(Key::Escape),
        "arrow" => h.key(Key::ArrowRight),
        "folder" => h.app.set_dir(String::new()),
        _ => {
            h.app.leave_source();
            h.app.base = "made-up://elsewhere/".into();
            h.app.set_dir(String::new());
        }
    }
}

/// Left before the question: left at once, and the question comes where the user is by then. Save
/// writes the turn over its own file; Cancel leaves the original.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn left_before_the_question() {
    if own_folder("save_dialogs::ctrl_s_tests::left_before_the_question") {
        return;
    }
    for how in ["esc", "arrow", "folder", "place"] {
        for save in [true, false] {
            let (dir, mut h, answers) = reading(&format!("ctrl-s-{how}-{save}"));
            leave(&mut h, how);
            assert_eq!(viewed(&h).as_deref(), (how == "arrow").then_some("b.png"), "{how}: not left");
            answered_until(&mut h, &answers, how, crate::App::left_asking);
            frames(&mut h);
            question(&h, true);
            assert_eq!(size(&dir.join("a.png")), (8, 6), "{how}: written before the answer");
            h.key(if save { enter() } else { Key::Escape });
            saved_at_last(&mut h, &answers);
            assert_eq!((size(&dir.join("a.png")), size(&dir.join("b.png"))), (if save { (6, 8) } else { (8, 6) }, (8, 6)), "{how}");
        }
    }
}

/// The slideshow begun before the question: it comes once the slideshow is over. Cancel: the
/// picture shown again is still turned, to save.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn asked_after_the_slideshow() {
    if own_folder("save_dialogs::ctrl_s_tests::asked_after_the_slideshow") {
        return;
    }
    let (_, mut h, answers) = reading("ctrl-s-show");
    let ctx = h.ctx.clone();
    h.app.start_show(&ctx, None);
    h.frame(Vec::new());
    let ready = made(&answers);
    h.app.tx.send(ready).unwrap();
    frames(&mut h);
    question(&h, false);
    h.key(Key::Escape);
    assert!(h.app.show.is_none());
    frames(&mut h);
    question(&h, true);
    h.key(Key::Escape);
    assert!(viewed(&h).as_deref() == Some("a.png") && h.app.turn_unsaved() && h.app.saving.is_empty(), "the turn lost");
}

/// Turned again before the question, then left: what is prepared is not what is shown, so the
/// changes are asked about, both turns.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn turned_again_then_left() {
    if own_folder("save_dialogs::ctrl_s_tests::turned_again_then_left") {
        return;
    }
    let (dir, mut h, answers) = reading("ctrl-s-again");
    let before = bytes(&dir.join("a.png"));
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    h.key(Key::Escape);
    assert!(h.app.after_turn.is_some() && viewed(&h).as_deref() == Some("a.png"), "left, the second turn lost");
    frames(&mut h);
    press_save(&mut h);
    answered_until(&mut h, &answers, "saved", |a| a.saving.is_empty() && a.viewing.is_none());
    // Upside down: as wide as before, but written.
    assert!(size(&dir.join("a.png")) == (8, 6) && bytes(&dir.join("a.png")) != before && h.app.error.is_none());
}

/// The page of a TIFF asked for before the question: what is saved is the page that was turned.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn another_page_before_the_question() {
    use crate::frames_view::saved_tests::on_page;
    use crate::save_back::pages::tests::assert_turned;
    if own_folder("save_dialogs::ctrl_s_tests::another_page_before_the_question") {
        return;
    }
    let before = crate::tiff_file::tests::document(true);
    let (file, mut h) = on_page("ctrl-s-page", "scan.tif", &before, 1);
    (h.app.settings.local_permanent, h.app.watcher) = (false, None);
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    let (turn, path) = (h.app.turn, h.app.files()[0].path.clone());
    let answers = held_answers(&mut h);
    h.app.ask_save();
    h.key(Key::PageDown);
    assert!(h.app.page_on_screen(&path) == 2 && h.app.turn.is_none(), "still on its page");
    answered_until(&mut h, &answers, "asked", crate::App::left_asking);
    frames(&mut h);
    h.key(enter());
    answered_until(&mut h, &answers, "saved", |a| a.saving.is_empty());
    assert_turned(&before, &bytes(&file), turn, Some(1));
}

/// Extract pages… before the question: it comes first, and the pages once the file is saved.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn its_pages_wait_for_the_question() {
    use crate::frames_view::saved_tests::on_page;
    if own_folder("save_dialogs::ctrl_s_tests::its_pages_wait_for_the_question") {
        return;
    }
    let (_, mut h) = on_page("ctrl-s-pages", "scan.tif", &crate::tiff_file::tests::document(true), 1);
    (h.app.settings.local_permanent, h.app.watcher) = (false, None);
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    let answers = held_answers(&mut h);
    h.app.ask_save();
    h.app.open_pages(crate::pages_jobs::Op::Extract, None);
    assert!(!h.app.page_choice.open(), "the pages of a file about to change");
    answered_until(&mut h, &answers, "the question", |a| a.save_ready.is_some());
    frames(&mut h);
    h.key(enter());
    answered_until(&mut h, &answers, "the pages", |a| a.page_choice.open());
    assert!(h.app.saving.is_empty() && h.app.error.is_none());
}

/// The ✕ before the question, over it, and over the one of a picture too large for the memory: it
/// asks first. "Keep saving": the question is there, and Save saves. "Close EyeCanSee": closed,
/// nothing written.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_asks_first() {
    if own_folder("save_dialogs::ctrl_s_tests::the_x_asks_first") {
        return;
    }
    for to_grid in [true, false] {
        for over in [true, false] {
            let name = format!("ctrl-s-x-{to_grid}-{over}");
            let (dir, mut h, answers) = if over { asked(&name) } else { reading(&name) };
            h.app.settings.close_to_grid = to_grid;
            assert!(!h.close() && h.app.ending.quit_jobs.asking, "{name}: the ✕ did not ask");
            frames(&mut h);
            h.key(Key::Escape);
            assert!(!h.app.ending.quit_jobs.asking && viewed(&h).as_deref() == Some("a.png"), "{name}: Keep saving left it");
            answered_until(&mut h, &answers, "the question", |a| a.save_ready.is_some());
            frames(&mut h);
            question(&h, true);
            h.key(enter());
            answered_until(&mut h, &answers, "saved", |a| a.saving.is_empty() && a.save_ready.is_none());
            assert!(size(&dir.join("a.png")) == (6, 8) && h.app.ending.quitting.is_none(), "{name}");
        }
    }
    for what in ["before", "over", "large"] {
        let (dir, mut h, answers) = if what == "over" { asked("ctrl-s-x-over") } else { reading(&format!("ctrl-s-x-{what}")) };
        if what == "large" {
            too_large(&mut h, &answers);
            assert!(h.app.save_big.is_some());
        }
        h.app.settings.close_to_grid = false;
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "{what}: the ✕ did not ask");
        frames(&mut h);
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        assert!(h.app.ending.quitting.is_some() && h.app.saving.is_empty(), "{what}: not closing");
        assert!(h.close() && h.app.after_turn.is_none(), "{what}: asked again");
        pass(&h, &answers, |_| true);
        frames(&mut h);
        assert!(size(&dir.join("a.png")) == (8, 6) && names(&dir) == ["a.png", "b.png"], "{what}: written after all");
    }
}

/// The same on a phone, its picture shown or left: nothing is being written, so the ✕ never says
/// that EyeCanSee closes once the file is saved (a Save as… to a phone does), and it closes at once.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_x_over_the_question_of_a_phone() {
    if own_folder("save_dialogs::ctrl_s_tests::the_x_over_the_question_of_a_phone") {
        return;
    }
    for left in [false, true] {
        let (dir, mut h, _answers) = asked(&format!("ctrl-s-phone-{left}"));
        // From here on a phone, made up and never opened.
        let phone = crate::source::Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new("FAKE-SERIAL-FOR-THE-TESTS")));
        h.app.base = "mtp://FAKE-SERIAL-FOR-THE-TESTS/".into();
        h.app.loader = Some(crate::loader::Loader::new(h.app.rt.handle().clone(), phone, h.app.base.clone(), h.app.tx.clone(), h.ctx.clone()));
        if left {
            h.app.leave_the_save();
        }
        frames(&mut h);
        let says = plain(&h.app.i18n.t_args("save-confirm-folder", &[("name", "a\\.png")]));
        assert!(h.app.left_asking() == left && h.visible(says.lines().next().unwrap()), "left {left}: {:?}", h.painted);
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "left {left}: the ✕ did not ask");
        frames(&mut h);
        let [other, phone] = ["other", "phone"].map(|to| plain(&h.app.i18n.t_args("quit-save-as-ask", &[("to", to)])));
        let last = |s: &str| s.lines().rfind(|l| !l.is_empty()).unwrap().trim_start_matches("- ").to_string();
        assert!(h.visible(&last(&other)) && !h.visible(&last(&phone)), "left {left}: {:?}", h.painted);
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        assert!(h.app.ending.quitting.is_some() && h.app.saving.is_empty(), "left {left}: it waits for something");
        assert!(h.close() && size(&dir.join("a.png")) == (8, 6), "left {left}: not closed, or written");
    }
}

/// The picture prepared is too large for the memory, made up: its question.
fn too_large(h: &mut Harness, answers: &Answers) {
    let Msg::Prepared(base, path, of, _) = made(answers) else { unreachable!() };
    h.app.tx.send(Msg::Prepared(base, path, of, Err((crate::replace::TOO_LARGE, (1u64 << 40).to_string())))).unwrap();
    frames(h);
}

/// The place or the folder changes under the question, or another program gives a file to open:
/// the question goes on where the user is by then. So the one about the memory.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn another_place_under_the_question() {
    if own_folder("save_dialogs::ctrl_s_tests::another_place_under_the_question") {
        return;
    }
    for how in ["folder", "place", "outside", "large"] {
        let name = format!("ctrl-s-under-{how}");
        let (dir, mut h, answers) = if how == "large" { reading(&name) } else { asked(&name) };
        match how {
            "outside" => {
                let (ctx, to) = (h.ctx.clone(), dir.join("b.png"));
                h.app.open_outside(&ctx, to.to_str().unwrap());
                answered_until(&mut h, &answers, "b.png open", |a| a.viewing == Some(1));
            }
            "large" => {
                too_large(&mut h, &answers);
                leave(&mut h, "place");
                frames(&mut h);
                assert!(h.app.left_asking() && h.visible(&h.app.i18n.t("view-too-large-title")), "{:?}", h.painted);
                let yes = h.app.i18n.t("view-open-anyway");
                let at = h.painted.iter().rev().find(|(t, _)| *t == yes).unwrap().1.center();
                h.click(at);
            }
            _ => leave(&mut h, how),
        }
        answered_until(&mut h, &answers, how, crate::App::left_asking);
        frames(&mut h);
        question(&h, true);
        h.key(enter());
        saved_at_last(&mut h, &answers);
        assert_eq!((size(&dir.join("a.png")), size(&dir.join("b.png"))), ((6, 8), (8, 6)), "{how}");
    }
}

/// The turn gone under the question (the file written again by another program), the picture left in
/// the same frame: nothing to ask about any more, nothing written.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_question_with_nothing_to_save_goes() {
    if own_folder("save_dialogs::ctrl_s_tests::a_question_with_nothing_to_save_goes") {
        return;
    }
    let (dir, mut h, _answers) = asked("ctrl-s-gone");
    h.app.turn = Default::default();
    h.app.close_viewer();
    frames(&mut h);
    assert!(h.app.viewing.is_none() && h.app.left_saves.is_empty() && h.app.saving.is_empty() && !h.app.answering(), "still asked");
    assert_eq!(size(&dir.join("a.png")), (8, 6));
}

/// Turned, or Ctrl+Z, while the file shown is written: it would go with the file written, so it is
/// told that the save is not over. Once saved it turns as ever.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn not_turned_while_it_is_written() {
    if own_folder("save_dialogs::ctrl_s_tests::not_turned_while_it_is_written") {
        return;
    }
    for undo in [false, true] {
        let (dir, mut h, answers) = asked(&format!("ctrl-s-written-{undo}"));
        let turn = h.app.turn;
        h.key(enter());
        frames(&mut h);
        assert!(h.app.save_ready.is_none() && h.app.saving.len() == 1, "not being written");
        press_turn(&mut h, undo);
        assert!(h.app.turn == turn, "undo {undo}: turned under the save, to be lost");
        told_busy(&mut h);
        saved_at_last(&mut h, &answers);
        assert!(size(&dir.join("a.png")) == (6, 8) && h.app.turn.is_none() && viewed(&h).as_deref() == Some("a.png"));
        answered_until(&mut h, &answers, "a.png read again", |a| a.full.contains_key(&0) && a.held.is_none() && a.listing_pending.is_empty());
        press_turn(&mut h, false);
        assert!(h.app.turn_unsaved(), "not turned once saved");
    }
}

/// A picture opened while a turn from the grid is written over it: not turned there, nor with
/// Ctrl+Y, until it is saved. Ctrl+Y with nothing to do again says nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn not_turned_while_the_grid_saves_it() {
    if own_folder("save_dialogs::ctrl_s_tests::not_turned_while_the_grid_saves_it") {
        return;
    }
    let (_, mut h) = turned("ctrl-s-grid");
    let path = h.app.files()[0].path.clone();
    press_turn(&mut h, true);
    assert!(h.app.turn.is_none(), "not taken back");
    h.app.saving.begin(&h.app.base, path.clone());
    press_turn(&mut h, false);
    assert!(h.app.turn.is_none(), "turned under the save, to be lost");
    told_busy(&mut h);
    h.key_with(Key::Y, Modifiers::COMMAND);
    assert!(h.app.turn.is_none(), "turned with Ctrl+Y under the save");
    told_busy(&mut h);
    h.app.saving.clear();
    h.key_with(Key::Y, Modifiers::COMMAND);
    assert!(h.app.turn_unsaved(), "not turned once saved");
    h.app.saving.begin(&h.app.base, path);
    h.key_with(Key::Y, Modifiers::COMMAND);
    assert!(h.app.notice.is_none(), "told of a save with nothing to do again");
}

fn press_turn(h: &mut Harness, undo: bool) {
    h.key_with(if undo { Key::Z } else { Key::R }, Modifiers::COMMAND);
    h.frame(Vec::new());
}

/// "A save of a.png is still in progress", then closed.
#[track_caller]
fn told_busy(h: &mut Harness) {
    let text = h.app.i18n.t_args("batch-busy", &[("n", "1"), ("name", "a\\.png")]);
    assert!(h.app.notice.as_ref().is_some_and(|n| n.text == text), "not told");
    frames(h);
    h.key(Key::Escape);
    // The next key is for the picture only once the window is off the screen.
    frames(h);
    assert!(h.app.notice.is_none());
}
