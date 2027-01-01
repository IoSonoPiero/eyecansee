//! A photo still being saved, its save started from the grid (`under_way`): said by the viewer, and
//! neither deleted, renamed, moved nor replaced by a paste until it ends, nor a folder it is in.
//! It is in `App::saving` from the start; the file is written only when the test says (`save_ends`).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use eframe::egui::{Event, Key, Modifiers, Rect};

use super::leave_tests::size;
use super::left_tests::names;
use crate::Focus;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::loader::Msg;
use crate::source::Deletion;
use crate::transfer::{Choice, Clip, Dest};
use crate::transform::{Op, Turn};

/// The grid on a new folder `name` with a.png and b.png, the first of them being saved.
fn saving_a(name: &str) -> (PathBuf, Harness) {
    let dir = folder(name, &["a.png", "b.png"]);
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2, "the files listed");
    (h.app.settings.local_permanent, h.app.watcher, h.keep_painted) = (false, None, true);
    let a = h.app.files()[0].path.clone();
    h.app.saving.begin(&h.app.base, a);
    (dir, h)
}

/// The save goes on to its end: `path` written turned, the original in its folder's trash.
fn save_ends(h: &mut Harness, path: &str) {
    h.app.loader.as_ref().unwrap().replace(vec![path.to_string()], Turn::default().then(Op::Cw), Deletion::TrashFolder);
    h.until(|a| a.saving.is_empty(), "saved");
    assert!(h.app.error.is_none(), "{:?}", h.app.error);
}

/// `save_ends`, and nothing the loader says after it is heard until the receiver given back is
/// the app's again: the picture saved is not read again meanwhile, as from a slow place. (The
/// loader held back only once the save had ended, the picture was there already in 2 runs of 96.)
fn save_ends_unheard(h: &mut Harness, path: &str) -> Receiver<Msg> {
    let (tx, heard) = channel();
    let held = std::mem::replace(&mut h.app.rx, heard);
    h.app.loader.as_ref().unwrap().replace(vec![path.to_string()], Turn::default().then(Op::Cw), Deletion::TrashFolder);
    loop {
        let msg = held.recv_timeout(std::time::Duration::from_secs(crate::test_wait::SECS)).expect("not saved");
        let saved = matches!(msg, Msg::Replaced(..));
        tx.send(msg).unwrap();
        if saved {
            break;
        }
    }
    h.until(|a| a.saving.is_empty(), "saved");
    assert!(h.app.error.is_none(), "{:?}", h.app.error);
    held
}

fn frames(h: &mut Harness) {
    for _ in 0..3 {
        h.frame(Vec::new());
    }
}

/// Whether the viewer's status bar says that the picture is being saved (`theme::alert` leaves a
/// space on each side).
fn said(h: &mut Harness) -> bool {
    frames(h);
    h.visible(&format!(" {} ", h.app.i18n.t("status-saving")))
}

fn place_of(h: &Harness, text: &str) -> Rect {
    h.painted.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text}: {:?}", h.painted)).1
}

/// Opened while the grid saves it: the bar says so, without the rest of it moving, on that picture
/// alone and until the save ends. The same path of another place is another file.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_viewer_says_a_save_of_the_grid() {
    if own_folder("save_dialogs::under_way_tests::the_viewer_says_a_save_of_the_grid") {
        return;
    }
    let (_, mut h) = saving_a("under-way-bar");
    let a = h.app.files()[0].path.clone();
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0), "a.png shown");
    assert!(said(&mut h), "{:?}", h.painted);
    let with = place_of(&h, "1 / 2");
    h.key(Key::ArrowRight);
    assert!(h.app.viewing == Some(1) && !said(&mut h), "b.png is not being saved");
    h.key(Key::ArrowLeft);
    assert!(h.app.viewing == Some(0) && said(&mut h), "gone back to");
    // Another place whose folder and file have the same names, then this one again.
    let here = h.app.base.clone();
    h.app.leave_source();
    h.app.base = "made-up://elsewhere/".into();
    assert!(!said(&mut h), "another file, of another place");
    assert!(!h.app.saving.has(&h.app.base, &a) && h.app.saving.has(&here, &a));
    h.app.base = here;
    assert!(said(&mut h), "back in its place");
    // The picture is read again: the bar stays where it is meanwhile, the loader's answer held
    // back, and once the picture is there (it was lower without the zoom, seen under load, 24/12).
    let held = save_ends_unheard(&mut h, &a);
    assert!(!said(&mut h), "still said once saved");
    assert!(!h.app.full.contains_key(&0), "a.png read again with the loader held back");
    assert_eq!(place_of(&h, "1 / 2"), with, "the bar moved while the picture is read again");
    h.app.rx = held;
    h.until(|a| matches!(a.full.get(&0), Some(Ok(_))), "a.png read again");
    frames(&mut h);
    assert_eq!(place_of(&h, "1 / 2"), with, "the bar moved");
}

/// A video too, over which the bar is the same.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_viewer_says_it_of_a_video() {
    if own_folder("save_dialogs::under_way_tests::the_viewer_says_it_of_a_video") {
        return;
    }
    let dir = folder("under-way-video", &[]);
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), dir.join("a.mp4")).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 1, "the video listed");
    (h.app.settings.video_mute, h.keep_painted) = (true, true);
    h.app.activate(0);
    assert!(!said(&mut h));
    let path = h.app.files()[0].path.clone();
    h.app.saving.begin(&h.app.base, path);
    assert!(said(&mut h), "{:?}", h.painted);
    h.app.saving.clear();
}

/// The message that a save is under way, about `n` files, of which the first is `name`; closed.
#[track_caller]
fn told(h: &mut Harness, n: &str, name: &str, what: &str) {
    let text = h.app.i18n.t_args("batch-busy", &[("n", n), ("name", &super::md(name))]);
    let notice = h.app.notice.take().unwrap_or_else(|| panic!("{what}: nothing said"));
    assert_eq!(notice.text, text, "{what}");
    let a = &h.app;
    assert!(a.delete_restore.delete_confirm.is_none() && a.rename.is_none() && a.paste_ask.is_none() && a.transfer.is_none(), "{what}: begun all the same");
    frames(h);
}

/// The cursor of the grid on its file `i`.
fn on(h: &mut Harness, i: usize) {
    let dirs = h.app.listings[&h.app.dir].as_ref().map_or(0, |l| l.dirs.len());
    (h.app.cursor, h.app.selected, h.app.focus) = (true, dirs + i, Focus::Grid);
}

/// The folder beside the one open, `from`, by its path in the source.
fn beside(h: &Harness, from: &str, to: &str) -> String {
    h.app.dir.replace(&format!("{from}/"), &format!("{to}/"))
}

fn dest(h: &Harness, dir: &str) -> Dest {
    Dest { op: h.app.loader.as_ref().unwrap().store(), base: h.app.base.clone(), dir: dir.into(), home: false }
}

fn clip(h: &Harness, paths: Vec<String>, cut: bool) -> Clip {
    Clip { op: h.app.loader.as_ref().unwrap().store(), base: h.app.base.clone(), paths, cut, text: String::new() }
}

/// Delete, Rename and a move, from the keys, of the picture being saved: refused with the message,
/// also in the viewer. Once saved it is there turned, its original in the trash, and it moves.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nothing_is_done_to_it_meanwhile() {
    if own_folder("save_dialogs::under_way_tests::nothing_is_done_to_it_meanwhile") {
        return;
    }
    let (dir, mut h) = saving_a("under-way");
    let to = folder("under-way-to", &[]);
    let sub = beside(&h, "under-way", "under-way-to");
    let a = h.app.files()[0].path.clone();
    on(&mut h, 0);
    h.key(Key::Delete);
    told(&mut h, "1", "a.png", "Delete");
    h.key_with(Key::Delete, Modifiers::SHIFT);
    told(&mut h, "1", "a.png", "Shift+Delete");
    h.key(Key::F2);
    told(&mut h, "1", "a.png", "F2");
    // Cut is not a move yet: the paste is. The clipboard keeps it for later.
    h.frame(vec![Event::Cut]);
    h.app.paste(Some(sub.clone()));
    told(&mut h, "1", "a.png", "paste of a cut");
    assert!(h.app.clip.is_some(), "the cut lost");
    let (dragged, onto) = (clip(&h, vec![a.clone()], true), dest(&h, &sub));
    h.app.paste_dropped(dragged, onto);
    told(&mut h, "1", "a.png", "drop");
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0), "a.png shown");
    h.key(Key::Delete);
    told(&mut h, "1", "a.png", "Delete in the viewer");
    h.key(Key::F2);
    told(&mut h, "1", "a.png", "F2 in the viewer");
    h.app.close_viewer();
    save_ends(&mut h, &a);
    assert_eq!(names(&dir), [crate::trash::TRASH_DIR, "a.png", "b.png"]);
    assert_eq!(size(&dir.join("a.png")), (6, 8));
    h.app.paste(Some(sub));
    h.until(|_| to.join("a.png").exists() && !dir.join("a.png").exists(), "moved once saved");
}

/// Chosen with others, it alone is left out, as by a turn of many; all of them being saved, how
/// many is said.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn left_out_of_many() {
    if own_folder("save_dialogs::under_way_tests::left_out_of_many") {
        return;
    }
    let (dir, mut h) = saving_a("under-way-many");
    let to = folder("under-way-many-to", &[]);
    let sub = beside(&h, "under-way-many", "under-way-many-to");
    let all: Vec<String> = h.app.files().iter().map(|f| f.path.clone()).collect();
    let size = h.app.files()[1].size;
    h.app.ask_delete_paths(all.clone(), false, Some(size * 2));
    let ask = h.app.delete_restore.delete_confirm.take().expect("b.png not asked about");
    assert!(ask.paths == all[1..] && ask.size == Some(size) && h.app.notice.is_none(), "{:?}", ask.paths);
    // Moved: b.png goes, a.png stays, and the message at the end counts it.
    let (dragged, onto) = (clip(&h, all.clone(), true), dest(&h, &sub));
    h.app.paste_dropped(dragged, onto);
    h.until(|_| to.join("b.png").exists() && !dir.join("b.png").exists(), "b.png moved");
    h.until(|a| a.transfer.is_none(), "the move ended");
    assert!(dir.join("a.png").exists() && !to.join("a.png").exists(), "a.png moved while it was saved");
    std::fs::copy(to.join("b.png"), dir.join("b.png")).unwrap();
    h.app.notice = None;
    all.iter().for_each(|p| h.app.saving.begin(&h.app.base, p.clone()));
    h.app.ask_delete_paths(all, false, None);
    told(&mut h, "2", "a.png", "both");
    h.app.saving.clear();
}

/// The folder a photo being saved is in, also deeper: not deleted, renamed nor moved. A folder
/// whose name only begins the same is.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nor_to_its_folder() {
    if own_folder("save_dialogs::under_way_tests::nor_to_its_folder") {
        return;
    }
    let dir = folder("under-way-folder", &["c.png"]);
    folder("under-way-folder/album/deep", &["a.png"]);
    folder("under-way-folder/album 2", &["b.png"]);
    folder("under-way-folder/to", &[]);
    let mut h = Harness::new(&dir);
    h.until(|a| a.listings.get(&a.dir).is_some_and(|l| l.as_ref().is_ok_and(|l| l.dirs.len() == 3)), "the folders listed");
    h.app.watcher = None;
    let path = |h: &Harness, p: &str| format!("{}{p}", h.app.dir);
    let a = path(&h, "album/deep/a.png");
    h.app.saving.begin(&h.app.base, a);
    let (album, other) = (path(&h, "album/"), path(&h, "album 2/"));
    h.app.ask_delete_paths(vec![album.clone()], false, None);
    told(&mut h, "1", "a.png", "delete");
    h.app.ask_rename(Some(album.clone()));
    told(&mut h, "1", "a.png", "rename");
    let (dragged, onto) = (clip(&h, vec![album], true), dest(&h, &path(&h, "to/")));
    h.app.paste_dropped(dragged, onto);
    told(&mut h, "1", "a.png", "move");
    h.app.ask_rename(Some(other.clone()));
    assert!(h.app.rename.take().is_some(), "album 2 refused");
    h.app.ask_delete_paths(vec![other], false, None);
    assert!(h.app.delete_restore.delete_confirm.take().is_some() && h.app.notice.is_none(), "album 2 refused");
    h.app.stop_delete_check();
    h.app.saving.clear();
}

/// A paste answered Replace over the photo being saved, and Merge into the folder it is in: the
/// file there stays, told when nothing else is pasted; the others go. Keep both goes too.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nor_replaced_by_a_paste() {
    if own_folder("save_dialogs::under_way_tests::nor_replaced_by_a_paste") {
        return;
    }
    let (dir, mut h) = saving_a("under-way-over");
    let from = folder("under-way-over-from", &[]);
    for n in ["a.png", "b.png"] {
        std::fs::write(from.join(n), b"made up: another photo").unwrap();
    }
    let (here, there) = (h.app.dir.clone(), beside(&h, "under-way-over", "under-way-over-from"));
    let before = std::fs::read(dir.join("a.png")).unwrap();
    let pasted = |h: &mut Harness, names: &[&str], choice: Choice| {
        let paths: Vec<String> = names.iter().map(|n| format!("{there}{n}")).collect();
        let (copied, onto) = (clip(h, paths.clone(), false), dest(h, &here));
        h.app.paste_dropped(copied, onto);
        h.until(|a| a.paste_ask.as_ref().is_some_and(|p| p.conflicts.is_some()), "the names taken");
        let ask = h.app.paste_ask.as_mut().unwrap();
        assert_eq!(ask.conflicts.take().map(|c| c.len()), Some(names.len()));
        (ask.conflicts, ask.choices) = (Some(Vec::new()), paths.into_iter().map(|p| (p, choice)).collect());
        h.frame(Vec::new());
    };
    let is_other = |p: &Path| std::fs::read(p).is_ok_and(|b| b == b"made up: another photo");
    pasted(&mut h, &["a.png"], Choice::Replace);
    told(&mut h, "1", "a.png", "replace");
    pasted(&mut h, &["a.png", "b.png"], Choice::Replace);
    h.until(|a| a.transfer.is_none(), "the paste ended");
    assert!(is_other(&dir.join("b.png")), "b.png not replaced");
    assert_eq!(std::fs::read(dir.join("a.png")).unwrap(), before, "a.png replaced while it was saved");
    h.app.notice = None;
    pasted(&mut h, &["a.png"], Choice::KeepBoth);
    h.until(|a| a.transfer.is_none(), "kept both");
    assert!(is_other(&dir.join("a (2).png")) && std::fs::read(dir.join("a.png")).unwrap() == before);
    h.app.notice = None;
    // A folder merged into the one it is in, from the level above.
    let up = crate::source::parent(here.trim_end_matches('/'));
    let onto = dest(&h, &up);
    let mut choices = [("elsewhere/under-way-over/".to_string(), Choice::Replace)].into();
    let merged = clip(&h, vec!["elsewhere/under-way-over/".into()], false);
    assert!(h.app.paste_waits_for_saves(&merged, &onto, &mut choices), "merged into it");
    told(&mut h, "1", "a.png", "merge");
    h.app.saving.clear();
}
