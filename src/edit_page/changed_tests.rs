//! The original changed since the editor opened it (24/12): Overwrite does not write over it and
//! says so, the page keeps its work, and Save copy and Save as… save it. A TIFF of several pages is
//! followed instead (`pages/moved.rs`), as before.

use std::path::{Path, PathBuf};

use eframe::egui::{Key, Modifiers};

use super::Tool;
use super::defects::{editor, red_cover};
use super::save::{Written, goes_over};
use crate::actions::Act;
use crate::audit_family_1::{Harness, enter, guard, own_folder};
use crate::replace::seen::{Seen, meanwhile};
use crate::source::Store;
use crate::tiff_file::mark::sha256;

/// A picture of one grey, `w` × 300, in the format of the name.
fn write(file: &Path, w: u32, grey: u8) {
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(w, 300, image::Rgb([grey; 3]))).save(file).unwrap();
}

fn beside(file: &Path) -> usize {
    std::fs::read_dir(file.parent().unwrap()).unwrap().count()
}

/// `name`, 400 wide, in a folder of its own, open in the editor with a box drawn on it; the main
/// save goes over it.
fn editing(folder: &str, name: &str) -> (PathBuf, Harness) {
    let dir = guard().join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(name);
    write(&file, 400, 250);
    let mut h = Harness::new(&dir);
    h.app.settings.edit_main_overwrite = true;
    editor(&mut h, name, Tool::Select);
    red_cover(&mut h);
    h.frame(Vec::new());
    (file, h)
}

/// The main save asked: its question, or why not.
pub(super) fn ask(h: &mut Harness) {
    h.key_with(Key::S, Modifiers::COMMAND);
    h.until(|a| a.notice.is_some() || a.error.is_some() || a.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the question, or why not");
    h.frame(Vec::new());
    h.frame(Vec::new());
}

pub(super) fn confirm(h: &mut Harness) {
    assert!(h.app.error.is_none() && h.app.notice.is_none(), "refused: {:?}", h.app.error);
    h.key(enter());
    h.until(|a| a.saving.is_empty() && a.editor.as_ref().is_some_and(|w| w.ready.is_none()), "saved");
}

/// Said that `file` changed, with Save as…; the file `now` as it was, nothing new among the `files`
/// of its folder, the page open with its work and the steps to undo.
#[track_caller]
fn assert_refused(h: &mut Harness, file: &Path, now: &[u8], files: usize) {
    let name = file.file_name().unwrap().to_str().unwrap();
    let notice = h.app.notice.take().expect("nothing said");
    assert_eq!(notice.title, h.app.i18n.t("save-not-possible"));
    assert_eq!(notice.text, h.app.i18n.t_args("save-changed-meanwhile", &[("detail", &crate::save_dialogs::md(name))]));
    assert!(matches!(notice.save_as, Some(Act::RotateSaveAs)) && notice.warning);
    assert!(std::fs::read(file).unwrap() == now, "{name}: written over");
    assert_eq!(beside(file), files, "{name}: something left");
    h.frame(Vec::new());
    let objects = |h: &Harness| h.app.editor.as_ref().expect("the page closed").doc.objects.len();
    assert!(h.app.editor.as_ref().is_some_and(|w| w.changed() && w.ready.is_none()) && objects(h) == 1, "{name}: the work lost");
    h.key_with(Key::Z, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert_eq!(objects(h), 0, "{name}: not undone");
    h.key_with(Key::Y, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert_eq!(objects(h), 1, "{name}: not done again");
}

/// Another picture in its place, written by another program: refused for every format, then the
/// work saved as a copy and with Save as…, both of the picture that was opened.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_changed_is_not_overwritten() {
    if own_folder("edit_page::changed_tests::a_file_changed_is_not_overwritten") {
        return;
    }
    for name in ["a.png", "a.jpg", "a.bmp", "a.tif", "a.webp"] {
        let (file, mut h) = editing(&format!("changed-{}", &name[2..]), name);
        write(&file, 90, 10);
        let now = std::fs::read(&file).unwrap();
        for _ in 0..2 {
            ask(&mut h);
            assert_refused(&mut h, &file, &now, 1);
        }
        let ctx = h.ctx.clone();
        let mut w = h.app.editor.take().unwrap();
        h.app.edit_prepare(&ctx, &mut w, false);
        h.app.editor = Some(w);
        h.until(|a| a.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the question of the copy");
        h.frame(Vec::new());
        confirm(&mut h);
        let copy = file.with_file_name(name.replace("a.", &format!("a ({}).", h.app.i18n.t("edit-copy-word"))));
        // Save as…, saved as its Save does: under the name it proposes, of the format it writes.
        let names = |file: &Path| std::fs::read_dir(file.parent().unwrap()).unwrap().map(|e| e.unwrap().path()).collect::<Vec<_>>();
        let before = names(&file);
        h.app.editor.as_mut().unwrap().save_as = true;
        h.until(|a| a.convert.as_ref().is_some_and(|w| w.result_ready()), "Save as…");
        let mut w = h.app.convert.take().unwrap();
        let (dir, proposed) = h.app.convert_dest(&w);
        h.app.convert_save(&ctx, &mut w, &dir, &proposed);
        h.app.convert = Some(w);
        h.until(|a| a.convert.is_none(), "saved elsewhere");
        let new: Vec<PathBuf> = names(&file).into_iter().filter(|f| !before.contains(f)).collect();
        assert_eq!(new, [file.with_file_name(&proposed)], "{name}: not one new file, with the name proposed");
        let elsewhere = new[0].clone();
        for made in [copy, elsewhere] {
            let made = image::open(&made).unwrap_or_else(|e| panic!("{made:?}: {e}")).to_rgb8();
            assert_eq!(made.dimensions(), (400, 300), "{name}: not of the picture opened");
            assert!(made.get_pixel(5, 5)[0] > 230 && made.get_pixel(200, 150)[1] < 60, "{name}: not the work");
        }
        assert!(std::fs::read(&file).unwrap() == now, "{name}: written over");
    }
}

/// Only touched it is written over, then once more over what was written; changed after that, it is
/// refused.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_touched_and_one_saved() {
    if own_folder("edit_page::changed_tests::a_file_touched_and_one_saved") {
        return;
    }
    let (file, mut h) = editing("touched", "a.png");
    let opened = std::fs::read(&file).unwrap();
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(100)).unwrap();
    let turn = |h: &mut Harness| {
        h.app.editor.as_mut().unwrap().doc.turned(crate::transform::Op::Cw);
        h.frame(Vec::new());
    };
    ask(&mut h);
    confirm(&mut h);
    let first = std::fs::read(&file).unwrap();
    assert!(first != opened, "not written");
    turn(&mut h);
    ask(&mut h);
    confirm(&mut h);
    let second = std::fs::read(&file).unwrap();
    assert!(second != first && image::load_from_memory(&second).unwrap().width() == 300, "not written again");
    write(&file, 90, 10);
    let now = std::fs::read(&file).unwrap();
    turn(&mut h);
    ask(&mut h);
    assert_eq!(h.app.notice.as_ref().map(|n| n.title.clone()), Some(h.app.i18n.t("save-not-possible")));
    assert!(std::fs::read(&file).unwrap() == now, "written over");
}

/// Changed as the question is open, or as its new version is being written: refused too.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_changed_after_the_question() {
    if own_folder("edit_page::changed_tests::a_file_changed_after_the_question") {
        return;
    }
    for writing in [false, true] {
        let (file, mut h) = editing(&format!("asked-{writing}"), "a.png");
        ask(&mut h);
        let path = h.app.editor.as_ref().unwrap().path.clone();
        let other = guard().join("other.png");
        write(&other, 90, 10);
        let bytes = std::fs::read(&other).unwrap();
        let (to, now) = (file.clone(), bytes.clone());
        let change = move || std::fs::write(to, now).unwrap();
        if writing { meanwhile::once(&path, change) } else { change() }
        confirm(&mut h);
        assert_refused(&mut h, &file, &bytes, 1);
    }
}

/// Turned from the grid by EyeCanSee itself while the page is open.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_turned_by_the_grid() {
    if own_folder("edit_page::changed_tests::a_file_turned_by_the_grid") {
        return;
    }
    let (file, mut h) = editing("by-the-grid", "a.png");
    let path = h.app.editor.as_ref().unwrap().path.clone();
    h.app.saving.begin(&h.app.base, path.clone());
    h.app.loader.as_ref().unwrap().replace(vec![path], crate::transform::Turn::default().then(crate::transform::Op::Cw), crate::source::Deletion::Permanent);
    h.until(|a| a.saving.is_empty(), "the turn saved");
    let now = std::fs::read(&file).unwrap();
    assert_eq!(image::load_from_memory(&now).unwrap().width(), 300, "not turned");
    ask(&mut h);
    assert_refused(&mut h, &file, &now, 1);
}

/// Gone or renamed since: said as before, nothing made in its place, the work kept.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_gone() {
    if own_folder("edit_page::changed_tests::a_file_gone") {
        return;
    }
    let (file, mut h) = editing("gone", "a.png");
    let moved = file.with_file_name("b.png");
    std::fs::rename(&file, &moved).unwrap();
    ask(&mut h);
    assert!(h.app.error.is_some() && h.app.notice.is_none(), "nothing said");
    // That it is gone, with its name: the words a file that could not be read had before.
    let gone = h.app.i18n.fault(crate::fault::Kind::NotFound, Some("a.png"));
    assert_eq!(h.app.error, Some(h.app.i18n.t_args("save-failed", &[("detail", &gone)])));
    let place = h.app.editor.as_ref().unwrap().place.clone().unwrap();
    let read = h.app.rt.block_on(place.store.read(&h.app.editor.as_ref().unwrap().path)).unwrap_err();
    assert_eq!(h.app.error, Some(h.app.i18n.save_failed(&read)), "not as before");
    assert!(!file.exists() && image::open(&moved).unwrap().width() == 400);
    assert!(h.app.editor.as_ref().is_some_and(|w| w.changed() && w.ready.is_none()), "the work lost");
}

/// On a phone and a server, by what the listing said of the file as it was opened: the same file
/// passes; with other bytes it is refused; after a save of the page what it wrote counts.
#[test]
fn on_a_phone_and_a_server() {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let check = |rt: &tokio::runtime::Runtime, op: &Store, path: &str| {
        let file = rt.block_on(op.list(&crate::source::parent(path))).unwrap().files.into_iter().find(|f| f.path == path).unwrap();
        let sha = sha256(&rt.block_on(op.read(path)).unwrap());
        let over = |written: Option<[u8; 32]>, opened: Seen| {
            let written = written.map(|sha| Written { path: path.into(), sha, page: None });
            rt.block_on(goes_over(op, path, (true, false), written.as_ref(), Some(opened))).map(|r| r.0).map_err(|e| e.0)
        };
        let changed = Err("save-changed-meanwhile");
        let listed = Seen::listed(&file);
        assert_eq!(over(None, listed.clone().with(sha)), Ok(false), "{path}");
        let mut older = listed.with([0; 32]);
        older.stamp.as_mut().unwrap().size = Some(1);
        assert_eq!(over(None, older.clone()), changed, "{path}");
        assert_eq!(over(Some(sha), older), Ok(true), "{path}: written by the page");
        assert_eq!(over(Some([0; 32]), Seen { stamp: None, sha: Some(sha) }), changed, "{path}: changed since");
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (server, _) = crate::ftp::tests::names_told::server(crate::ftp::tests::names_told::VSFTPD);
    check(&rt, &Store::Ftp(server), "hname-save/a.jpg");
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let root = std::env::temp_dir().join(format!("eyecansee-edit-changed-phone-{}", std::process::id()));
    std::fs::create_dir_all(root.join("album")).unwrap();
    std::fs::write(root.join("album/a.jpg"), b"made up: a photo").unwrap();
    let serial = format!("eyecansee-test-edit-changed-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
    let device = register_virtual_device(&VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() });
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    check(&rt, &phone, "Internal storage/album/a.jpg");
    drop((phone, rt));
    unregister_virtual_device(device.location_id);
    std::fs::remove_dir_all(&root).unwrap();
}
