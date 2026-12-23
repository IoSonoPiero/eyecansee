//! Leaving an image with changes not saved (SAL2): the question says where the original goes, and
//! Save there saves and goes on without a second one, unless the original would be deleted for
//! good or the new file loses something. In the app, without a screen.

use std::path::{Path, PathBuf};

use eframe::egui::Key;

use super::{After, Leaving, md, plain};
use crate::actions::Act;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::navigation::Go;
use crate::source::Deletion;
use crate::transform::Op;

/// The viewer on a.png of a folder `name` (with b.png after it), turned, its original to the trash.
fn turned(name: &str) -> (PathBuf, Harness) {
    let dir = folder(name, &["a.png", "b.png"]);
    (dir.clone(), turned_in(&dir))
}

/// The viewer on the first file of `dir`, turned, its original to the trash of the test.
fn turned_in(dir: &Path) -> Harness {
    let mut h = Harness::new(dir);
    h.app.settings.local_permanent = false;
    h.keep_painted = true;
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0), "the first file shown");
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    assert!(h.app.turn_unsaved());
    h
}

fn viewed(h: &Harness) -> Option<String> {
    h.app.viewing.map(|i| crate::source::name(&h.app.files()[i].path).to_string())
}

/// The next image asked for, the question open and drawn.
fn next(h: &mut Harness) {
    h.app.go(Go::Next);
    assert!(h.app.after_turn.is_some(), "not asked");
    for _ in 0..3 {
        h.frame(Vec::new());
    }
}

/// Save pressed in the question.
fn press_save(h: &mut Harness) {
    let save = h.app.i18n.t("rc-save");
    let at = h.painted.iter().rev().find(|(t, _)| *t == save).unwrap_or_else(|| panic!("no Save: {:?}", h.painted)).1.center();
    h.click(at);
    assert!(h.app.after_turn.is_none(), "Save not pressed");
}

/// Frames until `done`, with no second question in any.
#[track_caller]
fn no_question_until(h: &mut Harness, done: impl Fn(&crate::App) -> bool) {
    let wait = crate::test_wait::Wait::within(crate::test_wait::SECS);
    let title = h.app.i18n.t("save-title");
    while !done(&h.app) {
        wait.check(|| format!("saving {:?}, error {:?}", h.app.saving, h.app.error));
        h.frame(Vec::new());
        assert!(!h.visible(&title), "asked twice");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The second question, drawn; Esc there: on the image, its turn still to save.
#[track_caller]
fn asked_again(h: &mut Harness, says: &str) {
    h.until(|a| a.save_ready.is_some(), "the second question");
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    assert!(h.visible(&h.app.i18n.t("save-title")) && h.visible(&plain(says)), "{says}: {:?}", h.painted);
    h.key(Key::Escape);
    assert!(h.app.save_ready.is_none() && h.app.after_save.is_none() && h.app.saving.is_empty() && h.app.turn_unsaved(), "Esc saved, or lost the turn");
    assert_eq!(viewed(h).as_deref().map(|n| n.starts_with('a')), Some(true));
}

fn size(file: &Path) -> (u32, u32) {
    image::image_dimensions(file).unwrap()
}

/// The question names the trash the original goes to, in both languages, as approved.
#[test]
fn says_where_the_original_goes() {
    for (lang, id, line) in [
        ("it", "rc-leave-trash", "**Salva** le scrive sopra l'originale, che va nel cestino."),
        ("it", "rc-leave-folder", "**Salva** le scrive sopra l'originale, che va nel Cestino di questa cartella."),
        ("en", "rc-leave-trash", "**Save** writes them over the original, which goes to the trash."),
        ("en", "rc-leave-folder", "**Save** writes them over the original, which goes to this folder's Trash."),
    ] {
        let i18n = crate::i18n::I18n::new(lang);
        let (new, old) = (i18n.t_args(id, &[("name", "a")]), i18n.t_args("rc-leave", &[("name", "a")]));
        let (new, old): (Vec<&str>, Vec<&str>) = (new.lines().collect(), old.lines().collect());
        assert_eq!((new.len(), new[2]), (old.len(), line));
        assert!((0..new.len()).all(|n| n == 2 || new[n] == old[n]), "{lang} {id}: {new:?}");
    }
}

/// One question, then the image saved, its original in the trash named, and the next one shown.
#[test]
#[cfg(unix)]
fn saved_with_one_question() {
    use crate::recycle_bin::{Bin, test_bin};
    if own_folder("save_dialogs::leave_tests::saved_with_one_question") {
        return;
    }
    for (name, bin, id) in [("leave-trash", None, "rc-leave-trash"), ("leave-folder", Some(Bin::Missing), "rc-leave-folder")] {
        let (dir, mut h) = turned(name);
        test_bin(bin);
        next(&mut h);
        let says = plain(&h.app.i18n.t_args(id, &[("name", &md("a.png"))]));
        assert!(says.lines().filter(|l| !l.is_empty()).all(|l| h.visible(l)), "{says}: {:?}", h.painted);
        press_save(&mut h);
        no_question_until(&mut h, |a| a.viewing == Some(1));
        assert!(h.app.turn.is_none() && h.app.after_save.is_none() && h.app.error.is_none());
        assert_eq!((size(&dir.join("a.png")), size(&dir.join("b.png"))), ((6, 8), (8, 6)));
        if bin.is_some() {
            assert_eq!(size(&dir.join(crate::trash::TRASH_DIR).join("a.png")), (8, 6), "the original");
        }
    }
    test_bin(None);
}

/// Back to the grid, and closing EyeCanSee: once the file is written.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn saved_then_closed() {
    if own_folder("save_dialogs::leave_tests::saved_then_closed") {
        return;
    }
    let (dir, mut h) = turned("leave-close");
    h.app.close_viewer();
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    press_save(&mut h);
    no_question_until(&mut h, |a| a.viewing.is_none());
    assert_eq!(size(&dir.join("a.png")), (6, 8));

    let (dir, mut h) = turned("leave-quit");
    h.app.settings.close_to_grid = false;
    assert!(!h.close(), "closed without asking");
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    press_save(&mut h);
    no_question_until(&mut h, |a| a.ending.quitting.is_some());
    assert_eq!(size(&dir.join("a.png")), (6, 8), "closing before the file was written");
    assert!(h.close(), "EyeCanSee stays open");
}

/// The question comes again: the original deleted for good (and the first says nothing of a
/// trash), a JPEG that loses quality, a PSD flattened.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn asked_twice_when_something_is_lost() {
    if own_folder("save_dialogs::leave_tests::asked_twice_when_something_is_lost") {
        return;
    }
    let (_, mut h) = turned("leave-for-good");
    h.app.settings.local_permanent = true;
    next(&mut h);
    let says = h.app.i18n.t_args("rc-leave", &[("name", &md("a.png"))]);
    assert!(h.visible(&plain(says.lines().nth(2).unwrap())), "{:?}", h.painted);
    press_save(&mut h);
    let says = h.app.save_confirm_text("a.png", Deletion::Permanent, false);
    asked_again(&mut h, says.lines().last().unwrap());

    let dir = folder("leave-lossy", &["b.png"]);
    image::DynamicImage::new_rgb8(50, 30).save(dir.join("a.jpg")).unwrap();
    let mut h = turned_in(&dir);
    next(&mut h);
    press_save(&mut h);
    let says = h.app.i18n.t("save-lossy");
    asked_again(&mut h, says.lines().next().unwrap());

    let mut h = turned_in(&folder("leave-psd", &["a.psd"]));
    let path = h.app.files()[0].path.clone();
    let told = h.app.original_goes(&path).unwrap();
    h.app.after_save = Some(Leaving { after: After::Close, path: path.clone(), told, writing: false });
    h.app.save_ready = Some((path.clone(), h.app.turn, crate::loader::Made { data: Default::default(), lossy: true, seen: None }));
    let says = h.app.save_confirm_text(&path, told, true);
    asked_again(&mut h, says.lines().last().unwrap());
}

/// The original would go elsewhere than the question said, by the time the file is ready: asked
/// again, never deleted for good without.
#[test]
#[cfg(unix)]
fn asked_again_when_the_trash_changed() {
    use crate::recycle_bin::{Bin, test_bin};
    if own_folder("save_dialogs::leave_tests::asked_again_when_the_trash_changed") {
        return;
    }
    for (name, permanent, how) in [("leave-now-for-good", true, Deletion::Permanent), ("leave-now-folder", false, Deletion::TrashFolder)] {
        let (dir, mut h) = turned(name);
        next(&mut h);
        // Pressed, and changed before the file is ready: as the Options or the disk would.
        press_save_then(&mut h, |h| {
            h.app.settings.local_permanent = permanent;
            test_bin((!permanent).then_some(Bin::Missing));
        });
        let says = h.app.save_confirm_text("a.png", how, false);
        asked_again(&mut h, says.lines().last().unwrap());
        test_bin(None);
        assert_eq!(size(&dir.join("a.png")), (8, 6));
    }
}

/// Save pressed as by the button, with `change` before the next frame reads what was prepared.
#[cfg(unix)]
fn press_save_then(h: &mut Harness, change: impl FnOnce(&mut Harness)) {
    let after = h.app.after_turn.take().unwrap();
    let path = h.app.files()[h.app.viewing.unwrap()].path.clone();
    let told = h.app.original_goes(&path).unwrap();
    h.app.after_save = Some(Leaving { after, path, told, writing: false });
    h.app.prepare_save();
    change(h);
}

/// The file not read (gone) or not written (its folder closed to writing): it is said, and the
/// image stays with its turn, to save again.
#[test]
#[cfg(unix)]
fn an_error_leaves_on_the_image() {
    use std::os::unix::fs::PermissionsExt;
    // Not as root, who writes anyway (the CI's container).
    // SAFETY: geteuid has no failure and no side effects.
    let root = unsafe { libc::geteuid() } == 0;
    if own_folder("save_dialogs::leave_tests::an_error_leaves_on_the_image") {
        return;
    }
    for gone in [true, false] {
        if root && !gone {
            continue;
        }
        let (dir, mut h) = turned(if gone { "leave-gone" } else { "leave-closed" });
        h.app.watcher = None;
        next(&mut h);
        let allow = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
        if gone {
            std::fs::rename(dir.join("a.png"), dir.join("moved.png")).unwrap();
            // Only the save is tried here: as if the folder were being read again already, or the
            // file found gone closes the viewer too, before or after this looks (`notice_gone`).
            let open = h.app.dir.clone();
            h.app.relisting.insert(open);
        } else {
            allow(0o555);
        }
        press_save(&mut h);
        no_question_until(&mut h, |a| a.error.is_some());
        allow(0o755);
        assert!(h.app.saving.is_empty() && h.app.after_save.is_none() && h.app.turn_unsaved(), "gone {gone}: the turn lost");
        assert_eq!(viewed(&h).as_deref(), Some("a.png"), "gone {gone}: left");
        assert_eq!(size(&dir.join(if gone { "moved.png" } else { "a.png" })), (8, 6));
        // Nothing of it stays: Ctrl+S asks its own question.
        if !gone {
            h.app.ask_save();
            let says = h.app.i18n.t("save-confirm-trash");
            asked_again(&mut h, says.lines().last().unwrap());
        }
    }
}

/// The answers of the loader from now on, held here until `pass` gives them to the app.
fn held_answers(h: &mut Harness) -> std::sync::mpsc::Receiver<crate::loader::Msg> {
    let (tx, answers) = std::sync::mpsc::channel();
    let store = h.app.loader.as_ref().unwrap().store();
    h.app.loader = Some(crate::loader::Loader::new(h.app.rt.handle().clone(), store, h.app.base.clone(), tx, h.ctx.clone()));
    answers
}

/// The answers held so far that `which` lets through, given to the app; the others are lost.
fn pass(h: &Harness, answers: &std::sync::mpsc::Receiver<crate::loader::Msg>, which: impl Fn(&crate::loader::Msg) -> bool) {
    answers.try_iter().filter(which).for_each(|m| h.app.tx.send(m).unwrap());
}

/// a.png turned, its file taken away by another program, the next file asked for and Save pressed:
/// it cannot be saved, and the viewer goes to the file beside, `beside`, `drawn` or not yet. If a
/// question is still open there, Save is pressed in it too, and waited for.
fn gone_then_saved(name: &str, beside: &str, drawn: bool) {
    let dir = folder(name, &["a.png"]);
    if beside.ends_with(".mp4") {
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), dir.join(beside)).unwrap();
    } else {
        std::fs::copy(dir.join("a.png"), dir.join(beside)).unwrap();
    }
    let before = std::fs::read(dir.join(beside)).unwrap();
    let mut h = turned_in(&dir);
    (h.app.settings.video_mute, h.app.watcher) = (true, None);
    if drawn {
        h.until(|a| a.full.contains_key(&1), "the picture beside read ahead");
    }
    let answers = held_answers(&mut h);
    if !drawn {
        h.app.full.retain(|i, _| *i == 0);
        h.app.pending.clear();
    }
    let read = |m: &crate::loader::Msg| drawn || !matches!(m, crate::loader::Msg::Loaded { .. });
    let frames_until = |h: &mut Harness, done: &dyn Fn(&crate::App) -> bool, what: &str| {
        let wait = crate::test_wait::Wait::within(crate::test_wait::SECS);
        while !done(&h.app) {
            wait.check(|| format!("{what}: files {:?}, error {:?}", h.app.files().len(), h.app.error));
            pass(h, &answers, read);
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    std::fs::remove_file(dir.join("a.png")).unwrap();
    next(&mut h);
    press_save(&mut h);
    frames_until(&mut h, &|a| a.files().len() == 1 && a.listing_pending.is_empty(), "the folder read again");
    assert_eq!(viewed(&h).as_deref(), Some(beside));
    assert!(h.app.error.as_ref().is_some_and(|e| e.starts_with(h.app.i18n.t_args("save-failed", &[("detail", "")]).trim())), "not said: {:?}", h.app.error);
    // "File removed", over the question: read and closed.
    h.app.notice = None;
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let asked = h.app.after_turn.is_some();
    if asked && h.app.can_save() {
        press_save(&mut h);
        frames_until(&mut h, &|a| a.saving.is_empty() && a.save_ready.is_none() && a.ffmpeg_ask.is_none(), "saved");
    }
    assert!(std::fs::read(dir.join(beside)).unwrap() == before, "{beside}: the turn of a.png written over it");
    assert!(!asked && h.app.turn.is_none() && h.app.after_save.is_none(), "{beside}: asked about a file never touched");
}

/// The turn and its question are of the file they were made for: that file gone, the picture beside
/// is not asked about, nor written, drawn already or not.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_turn_never_goes_to_the_picture_beside() {
    if own_folder("save_dialogs::leave_tests::a_turn_never_goes_to_the_picture_beside") {
        return;
    }
    gone_then_saved("leave-beside-waiting", "b.png", false);
    gone_then_saved("leave-beside-drawn", "b.png", true);
}

/// The same with a video beside, which has no first drawing to drop the turn.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_turn_never_goes_to_the_video_beside() {
    if !crate::mpv::available() {
        crate::test_skip::skip("no libmpv");
        return;
    }
    if let Some(why) = crate::test_skip::ffmpeg_lacks(&[]) {
        crate::test_skip::skip(&why);
        return;
    }
    if own_folder("save_dialogs::leave_tests::a_turn_never_goes_to_the_video_beside") {
        return;
    }
    gone_then_saved("leave-beside-video", "b.mp4", false);
}

/// A picture left while its turn is written: the video after it is not turned, nor the picture
/// itself opened again.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_turn_being_written_stays_with_its_file() {
    if own_folder("save_dialogs::leave_tests::a_turn_being_written_stays_with_its_file") {
        return;
    }
    for close in [false, true] {
        let mut h = turned_in(&folder(if close { "leave-written-grid" } else { "leave-written-video" }, &["a.png", "b.mp4"]));
        let path = h.app.files()[0].path.clone();
        h.app.saving.insert(path);
        if close {
            h.app.close_viewer();
            h.app.saving.clear();
            h.app.viewing = Some(1);
        } else {
            h.app.go(Go::Next);
        }
        h.frame(Vec::new());
        assert!(viewed(&h).as_deref() == Some("b.mp4") && h.app.turn.is_none(), "close {close}: b.mp4 shown turned");
    }
}

/// Something else asked for while the file is prepared: that is done once it is saved, the ✕ too;
/// left at once, nothing was saved. While it is written, left at once.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn left_while_it_is_prepared() {
    if own_folder("save_dialogs::leave_tests::left_while_it_is_prepared") {
        return;
    }
    let (_, mut h) = turned("leave-wait");
    let path = h.app.files()[0].path.clone();
    let leaving = |writing| Some(Leaving { after: After::Go(Go::Next), path: path.clone(), told: Deletion::SystemTrash, writing });
    h.app.saving.insert(path.clone());
    h.app.after_save = leaving(false);
    h.app.go(Go::Last);
    assert!(viewed(&h).as_deref() == Some("a.png") && matches!(h.app.after_save, Some(Leaving { after: After::Go(Go::Last), .. })));
    h.app.settings.close_to_grid = false;
    assert!(!h.close(), "closed, and nothing saved");
    assert!(matches!(h.app.after_save, Some(Leaving { after: After::Quit, .. })) && h.app.after_turn.is_none());
    h.app.after_save = leaving(true);
    h.app.go(Go::Next);
    assert!(viewed(&h).as_deref() == Some("b.png") && h.app.after_save.is_none());
}

/// Turned again while the file is prepared: nothing is written nor left, and the next Ctrl+S asks.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn turned_again_while_it_is_prepared() {
    if own_folder("save_dialogs::leave_tests::turned_again_while_it_is_prepared") {
        return;
    }
    let (dir, mut h) = turned("leave-turned-again");
    next(&mut h);
    let turn = h.app.turn;
    press_save(&mut h);
    h.app.turn = turn.then(Op::Cw);
    no_question_until(&mut h, |a| a.saving.is_empty());
    assert!(h.app.after_save.is_none() && viewed(&h).as_deref() == Some("a.png") && size(&dir.join("a.png")) == (8, 6));
    h.app.ask_save();
    let says = h.app.i18n.t("save-confirm-trash");
    asked_again(&mut h, says.lines().last().unwrap());
}

/// An image that cannot be saved over: Save is off and the question as it was, of no trash.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nothing_said_of_a_trash_when_save_is_off() {
    if own_folder("save_dialogs::leave_tests::nothing_said_of_a_trash_when_save_is_off") {
        return;
    }
    let (_, h) = turned("leave-off");
    let old = h.app.i18n.t_args("rc-leave", &[("name", &md("a.png"))]);
    for how in [Deletion::SystemTrash, Deletion::TrashFolder, Deletion::Permanent] {
        assert_eq!(h.app.leave_text("a.png", how, false), old, "{how:?}");
    }
    assert_eq!(h.app.leave_text("a.png", Deletion::Permanent, true), old);
}

/// A video turned: with FFmpeg one question, saved, and the next file shown.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_video_saved_with_one_question() {
    use crate::audit_family_1::PLAYER_SECS;
    if !crate::mpv::available() {
        crate::test_skip::skip("no libmpv");
        return;
    }
    if let Some(why) = crate::test_skip::ffmpeg_lacks(&[]) {
        crate::test_skip::skip(&why);
        return;
    }
    if own_folder("save_dialogs::leave_tests::a_video_saved_with_one_question") {
        return;
    }
    let dir = folder("leave-video", &["b.png"]);
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), dir.join("a.mp4")).unwrap();
    let before = std::fs::read(dir.join("a.mp4")).unwrap();
    let mut h = Harness::new(&dir);
    (h.app.settings.video_mute, h.app.settings.local_permanent, h.keep_painted) = (true, false, true);
    let at = h.app.files().iter().position(|f| f.path.ends_with("a.mp4")).unwrap();
    let path = h.app.files()[at].path.clone();
    h.app.viewing = Some(at);
    h.until_within(PLAYER_SECS, |a| a.player_of(&path).is_some(), "the video open");
    h.app.act = Some(Act::Transform(Op::Cw, None));
    h.frame(Vec::new());
    h.app.go(if at == 0 { Go::Next } else { Go::Prev });
    assert!(h.app.after_turn.is_some(), "not asked");
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    press_save(&mut h);
    no_question_until(&mut h, |a| a.viewing != Some(at) || a.error.is_some());
    assert_eq!((viewed(&h).as_deref(), h.app.error.as_deref()), (Some("b.png"), None));
    assert!(std::fs::read(dir.join("a.mp4")).unwrap() != before, "not written");
}

/// A video turned, and no FFmpeg to save it: the window that offers it comes after Save, and closed
/// there it leaves on the video, still turned, with nothing left to do.
#[test]
#[cfg(unix)]
fn a_video_without_ffmpeg_stays() {
    if crate::audit_family_1::own_folder_with_slow_ffmpeg("save_dialogs::leave_tests::a_video_without_ffmpeg_stays") {
        return;
    }
    let mut h = Harness::new(&folder("leave-no-ffmpeg", &["a.mp4", "b.png"]));
    h.app.settings.local_permanent = false;
    let path = h.app.files()[0].path.clone();
    h.app.viewing = Some(0);
    h.app.turn = crate::transform::Turn::default().then(Op::Cw);
    let told = h.app.original_goes(&path).unwrap();
    h.app.after_save = Some(Leaving { after: After::Go(Go::Next), path, told, writing: false });
    h.app.prepare_save();
    assert!(h.app.ffmpeg_ask.is_some() && h.app.after_save.is_some() && h.app.saving.is_empty());
    h.frame(Vec::new());
    h.key(Key::Escape);
    assert!(h.app.ffmpeg_ask.is_none() && h.app.after_save.is_none(), "Esc left something to do");
    assert_eq!(viewed(&h).as_deref(), Some("a.mp4"));
}

/// On a real server, in a folder of its own deleted at the end: one question, which names this
/// folder's Trash; the original there, the next image shown.
/// `EYECANSEE_SFTP=sftp://user:password@host:port/folder/ cargo test leave_server_live -- --ignored --nocapture`
#[test]
#[ignore = "needs a real server: EYECANSEE_SFTP or EYECANSEE_FTP"]
fn leave_server_live() {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    if own_folder("save_dialogs::leave_tests::leave_server_live") {
        return;
    }
    let var = if std::env::var("EYECANSEE_SFTP").is_ok() { "EYECANSEE_SFTP" } else { "EYECANSEE_FTP" };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (op, dir, _) = rt.block_on(crate::kept::tests::server_dir(secs));
    let png = std::fs::read(folder("leave-live", &["a.png"]).join("a.png")).unwrap();
    rt.block_on(async {
        op.create_dir(&dir).await.unwrap();
        for name in ["a.png", "b.png"] {
            crate::replace::write_whole(&op, &format!("{dir}{name}"), png.clone()).await.unwrap();
        }
    });
    let mut url = url::Url::parse(&std::env::var(var).unwrap()).unwrap();
    url.set_path(&dir);
    let left = std::panic::catch_unwind(|| {
        let mut h = Harness::open(url.as_str());
        h.keep_painted = true;
        h.app.activate(0);
        h.until(|a| a.zoom_of == Some(0), "a.png shown");
        h.app.act = Some(Act::Transform(Op::Cw, None));
        h.frame(Vec::new());
        next(&mut h);
        let says = plain(&h.app.i18n.t_args("rc-leave-folder", &[("name", &md("a.png"))]));
        assert!(h.visible(says.lines().nth(2).unwrap()), "{:?}", h.painted);
        press_save(&mut h);
        no_question_until(&mut h, |a| a.viewing == Some(1) || a.error.is_some() || !a.kept.is_empty());
        assert!(viewed(&h).as_deref() == Some("b.png") && h.app.error.is_none() && h.app.kept.is_empty());
    });
    rt.block_on(async {
        let read = |path: String| {
            let op = &op;
            async move { op.read(&path).await.ok().and_then(|b| image::load_from_memory(&b).ok()).map(|i| (i.width(), i.height())) }
        };
        let sizes = (read(format!("{dir}a.png")).await, read(format!("{dir}{}/a.png", crate::trash::TRASH_DIR)).await);
        op.delete(&dir, Deletion::Permanent).await.unwrap();
        assert!(left.is_ok());
        assert_eq!(sizes, (Some((6, 8)), Some((8, 6))));
    });
}
