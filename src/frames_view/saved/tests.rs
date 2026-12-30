//! A page of a TIFF turned in the viewer and saved over the file, and all of them from the grid
//! (#439), in the app: which page is written, what the questions say, what is shown afterwards.

use std::path::PathBuf;

use eframe::egui::Key;

use crate::audit_family_1::{Harness, folder, own_folder};
use crate::save_back::pages::tests::assert_turned;
use crate::save_dialogs::plain;
use crate::tiff_file::tests::document;
use crate::transform::{Op, Turn};

fn cw() -> Turn {
    Turn::default().then(Op::Cw)
}

/// The viewer on the page `page` (from 0) of `bytes`, the file `name` of the folder `dir`.
pub(crate) fn on_page(dir: &str, name: &str, bytes: &[u8], page: usize) -> (PathBuf, Harness) {
    let dir = folder(dir, &[]);
    std::fs::write(dir.join(name), bytes).unwrap();
    let mut h = Harness::new(&dir);
    h.keep_painted = true;
    h.until(|a| a.files().iter().any(|f| f.path.ends_with(name)), "the file listed");
    let at = h.app.files().iter().position(|f| f.path.ends_with(name)).unwrap();
    h.app.activate(at);
    h.until(|a| a.frames.read.len() == 1 && a.zoom_of == Some(at), "the pages read");
    h.frame(Vec::new());
    for _ in 0..page {
        h.key(Key::PageDown);
    }
    assert_eq!(shown(&h), page);
    (dir.join(name), h)
}

/// The page on screen, by its number.
fn shown(h: &Harness) -> usize {
    let path = &h.app.files()[h.app.viewing.unwrap()].path;
    h.app.page_on_screen(path)
}

/// The size of the picture on screen, as drawn: the one held, or the file's.
fn drawn(h: &mut Harness) -> Option<[usize; 2]> {
    let current = h.app.viewing.unwrap();
    let (picture, turn) = match h.app.held_now(current) {
        Some((picture, turn, _)) => (picture, turn),
        None => (h.app.full.get(&current)?.as_ref().ok()?.clone(), h.app.turn),
    };
    let size = crate::paint::turned_size(&picture, turn);
    Some([size.x as usize, size.y as usize])
}

/// Frames until `done`: in each, the viewer has on screen a picture of the size `size`, never
/// another nor none.
#[track_caller]
pub(crate) fn watch(h: &mut Harness, size: [usize; 2], done: &dyn Fn(&crate::App) -> bool) {
    let wait = crate::test_wait::Wait::within(crate::test_wait::SECS);
    while !done(&h.app) {
        wait.check(|| format!("saving {:?}, held {}, page drawn {:?}, error {:?}", h.app.saving, h.app.held.is_some(), h.app.frames.drawn, h.app.error));
        h.frame(Vec::new());
        if h.app.editor.is_none() {
            assert_eq!(drawn(h), Some(size), "on screen");
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// The one file of the folder was saved, and the page on screen is the one read from it.
pub(crate) fn read_again(a: &crate::App) -> bool {
    let path = &a.files()[0].path;
    a.saving.is_empty() && a.editor.is_none() && a.held.is_none() && a.frames.read.contains_key(path) && a.frames.drawn.get(path) == Some(&a.page_on_screen(path))
}

/// The button `id` of the window open clicked.
fn click(h: &mut Harness, id: &str) {
    for _ in 0..4 {
        h.frame(Vec::new());
    }
    let label = h.app.i18n.t(id);
    let at = h.painted.iter().rev().find(|(t, _)| *t == label).unwrap_or_else(|| panic!("no {label}: {:?}", h.painted)).1.center();
    h.click(at);
}

/// Save asked, its question read, and Yes: until the file is written.
fn save(h: &mut Harness) {
    h.app.ask_save();
    h.until(|a| a.save_ready.is_some() || a.notice.is_some(), "Save ready");
    assert!(h.app.notice.is_none(), "{}", h.app.notice.as_ref().unwrap().text);
}

/// Page 3 of a scan, also called ".jpg", turned in the viewer: only that page of the file, the
/// question says so, and the viewer stays on it, never on page 1 in between; turned once more and
/// saved again, that page again.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn only_the_page_shown_is_saved() {
    if own_folder("frames_view::saved::tests::only_the_page_shown_is_saved") {
        return;
    }
    for name in ["scan.tif", "scan.jpg"] {
        let before = document(true);
        let (file, mut h) = on_page(&format!("turn-page-{name}"), name, &before, 2);
        // Lying on its side: 4 × 6 as shown, 6 × 4 turned.
        assert_eq!(drawn(&mut h), Some([4, 6]));
        for quarters in 1..=2 {
            h.app.turn = cw();
            save(&mut h);
            h.frame(Vec::new());
            h.frame(Vec::new());
            let says = plain(&h.app.i18n.t_args("save-one-page", &[("page", "3"), ("total", "4")]));
            assert!(h.visible(&says), "{says}: {:?}", h.painted);
            click(&mut h, "save-yes");
            let turned = if quarters == 1 { [6, 4] } else { [4, 6] };
            watch(&mut h, turned, &read_again);
            assert!(shown(&h) == 2 && h.app.turn.is_none());
            let turn = (0..quarters).fold(Turn::default(), |t, _| t.then(Op::Cw));
            assert_turned(&before, &std::fs::read(&file).unwrap(), turn, Some(2));
        }
    }
}

/// The file saved, page 1 read again and the others not yet: the page saved stays on screen, not
/// page 1; also once another page is asked for by then.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn page_saved_stays_until_the_pages_are_read() {
    if own_folder("frames_view::saved::tests::page_saved_stays_until_the_pages_are_read") {
        return;
    }
    let (_, mut h) = on_page("turn-page-held", "scan.tif", &document(true), 2);
    let path = h.app.files()[0].path.clone();
    h.app.turn = cw();
    let pages = h.app.frames.read[&path].clone();
    h.app.held = crate::held::shown(&h.app.full, h.app.viewing, &path, h.app.turn);
    h.app.on_replaced(&h.ctx.clone(), &h.app.base.clone(), path.clone(), Ok(()));
    let first = crate::mipmap::Picture::halved(&h.ctx, "first", crate::mipmap::Halved::of(pages.image(0).unwrap().as_ref().clone()));
    h.app.full.insert(0, Ok(first));
    h.app.frames.count(&h.app.base.clone(), &path, 4);
    assert_eq!(drawn(&mut h), Some([6, 4]), "page 3, turned");
    h.app.frames.read.insert(path.clone(), pages);
    // The listing of the file saved, come after its first page and before the viewer drew.
    h.app.hold_read_again(0, path);
    assert_eq!(drawn(&mut h), Some([6, 4]), "page 1 held for page 3");
    let ctx = h.ctx.clone();
    h.app.frames_tick(&ctx, 0);
    assert_eq!(drawn(&mut h), Some([4, 6]), "page 3 as read");
    assert!(h.app.held.is_none());
    // The first page come after it, as from a file read slowly: page 3 stays.
    let first = eframe::egui::ColorImage::filled([16, 8], eframe::egui::Color32::WHITE);
    h.app.tx.send(crate::loader::Msg::Loaded { generation: h.app.generation, index: 0, thumb: false, image: Ok(first), halves: Vec::new() }).unwrap();
    h.app.receive(&ctx);
    assert_eq!(drawn(&mut h), Some([4, 6]), "page 1 in the place of page 3");
}

/// Page 3 turned and another page asked for: Save in the question saves page 3, then the viewer
/// goes to the page asked for, as it is in the file.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn save_on_the_way_to_another_page() {
    if own_folder("frames_view::saved::tests::save_on_the_way_to_another_page") {
        return;
    }
    let before = document(false);
    let (file, mut h) = on_page("turn-page-leave", "scan.tif", &before, 2);
    h.app.turn = cw();
    let ctx = h.ctx.clone();
    h.app.go_to_page(&ctx, 0);
    assert!(h.app.after_turn.is_some() && shown(&h) == 2);
    // To the trash of the test: Save there asks nothing more (SAL2), its question says it all.
    h.app.settings.local_permanent = false;
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let says = plain(&h.app.i18n.t_args("save-one-page", &[("page", "3"), ("total", "4")]));
    assert!(h.visible(&says), "{says}: {:?}", h.painted);
    click(&mut h, "rc-save");
    h.until(|a| a.page_on_screen(&a.files()[0].path) == 0, "page 1, the other saved");
    assert!(h.app.turn.is_none() && h.app.saving.is_empty(), "{:?}", h.app.turn);
    h.until(|a| a.frames.read.len() == 1 && a.held.is_none(), "read again");
    h.frame(Vec::new());
    assert_eq!((shown(&h), drawn(&mut h)), (0, Some([16, 8])));
    assert_turned(&before, &std::fs::read(&file).unwrap(), cw(), Some(2));
}

/// From the grid all the pages, of a file called ".jpg" too; the question says so, and nobody is
/// told that something was skipped.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn from_the_grid_all_the_pages() {
    if own_folder("frames_view::saved::tests::from_the_grid_all_the_pages") {
        return;
    }
    let dir = folder("turn-pages-grid", &[]);
    let files = [("one.tif", document(true)), ("two.jpg", document(false)), ("three.tif", crate::tiff_file::tests::one_with_thumbnail())];
    for (name, bytes) in &files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let mut h = Harness::new(&dir);
    h.keep_painted = true;
    h.until(|a| a.files().len() == 3, "the files listed");
    h.app.focus = crate::Focus::Grid;
    h.app.select_all();
    h.frame(Vec::new());
    h.app.act = Some(crate::actions::Act::Transform(Op::FlipH, None));
    h.until(|a| a.batch_turn.is_some(), "the question of the flip");
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(h.visible(&plain(&h.app.i18n.t("batch-pages"))), "{:?}", h.painted);
    click(&mut h, "save-yes");
    h.until(|a| a.saving.is_empty() && a.notice.is_some(), "saved");
    let text = h.app.notice.as_ref().unwrap().text.clone();
    assert!(!text.contains(&h.app.i18n.t_args("batch-skipped-why", &[("n", "1")])), "{text}");
    for (name, before) in &files {
        assert_turned(before, &std::fs::read(dir.join(name)).unwrap(), Turn::default().then(Op::FlipH), None);
    }
}

/// Another program changes the file while the question is open: Yes writes nothing over it, and
/// says so with the message of a file changed before; the turn stays to be saved. The file as it
/// was again, the same question's Yes saves it (`only_the_page_shown_is_saved` too).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_changed_under_the_question_is_not_written() {
    if own_folder("frames_view::saved::tests::a_file_changed_under_the_question_is_not_written") {
        return;
    }
    let before = document(true);
    let (file, mut h) = on_page("turn-page-changed", "scan.tif", &before, 2);
    // The change is not seen by its events: with fewer pages the question would close.
    h.app.watcher = None;
    h.app.turn = cw();
    save(&mut h);
    // As many pages, two of them in each other's place.
    let other = crate::tiff_file::rewrite::keep(&before, &[0, 2, 1, 3]).unwrap();
    std::fs::write(&file, &other).unwrap();
    click(&mut h, "save-yes");
    h.until(|a| a.saving.is_empty(), "the save ended");
    assert!(std::fs::read(&file).unwrap() == other, "the file of the other program written over");
    assert_eq!(std::fs::read_dir(file.parent().unwrap()).unwrap().count(), 1, "something left beside it");
    let says = h.app.i18n.save_failed(&("save-file-changed", "scan.tif".into()));
    assert_eq!(h.app.error.take(), Some(says));
    assert!(h.app.save_ready.is_none() && shown(&h) == 2 && h.app.turn == cw());
    std::fs::write(&file, &before).unwrap();
    save(&mut h);
    click(&mut h, "save-yes");
    h.until(|a| a.saving.is_empty(), "the save ended");
    assert_eq!(h.app.error, None);
    assert_turned(&before, &std::fs::read(&file).unwrap(), cw(), Some(2));
}

/// Another program turned the page on screen since it was read, and the viewer does not know yet
/// (TIFROT): Save adds no second turn to it. Nothing is written, it is said, and the turn stays.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_page_turned_by_another_program_is_not_turned_twice() {
    if own_folder("frames_view::saved::tests::a_page_turned_by_another_program_is_not_turned_twice") {
        return;
    }
    let before = document(true);
    let (file, mut h) = on_page("turn-page-twice", "scan.tif", &before, 2);
    h.app.watcher = None;
    let other = crate::tiff_file::rewrite::turn(&before, cw(), Some(2)).unwrap();
    std::fs::write(&file, &other).unwrap();
    h.app.turn = cw();
    h.app.ask_save();
    h.until(|a| a.save_ready.is_some() || a.error.is_some(), "Save ready, or why not");
    let says = h.app.i18n.save_failed(&("save-file-changed", "scan.tif".into()));
    assert_eq!(h.app.error.take(), Some(says));
    assert!(h.app.save_ready.is_none() && shown(&h) == 2 && h.app.turn == cw());
    assert!(std::fs::read(&file).unwrap() == other, "the file of the other program written over");
}

/// The folder closed to writing between the question and Yes: the error is said, the file and the
/// turn on screen stay.
#[cfg(unix)]
#[test]
fn a_save_that_fails_leaves_the_file_and_the_turn() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_skip::as_a_user();
    if own_folder("frames_view::saved::tests::a_save_that_fails_leaves_the_file_and_the_turn") {
        return;
    }
    let before = document(true);
    let (file, mut h) = on_page("turn-page-closed", "scan.tif", &before, 1);
    h.app.turn = cw();
    save(&mut h);
    /// The folder open again, also when the test fails: closed, it could not be removed.
    struct Open(PathBuf);
    impl Drop for Open {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }
    let closed = Open(file.parent().unwrap().to_path_buf());
    std::fs::set_permissions(&closed.0, std::fs::Permissions::from_mode(0o555)).unwrap();
    click(&mut h, "save-yes");
    h.until(|a| a.saving.is_empty(), "the save ended");
    drop(closed);
    assert!(h.app.error.is_some(), "not said");
    assert!(shown(&h) == 1 && h.app.turn == cw());
    assert!(std::fs::read(&file).unwrap() == before);
}

/// With the true keys: Ctrl+S on page 3 turned, and the viewer never shows page 1 on the way; then
/// turned again, Page Up asks, Save there saves page 3 and goes to page 2.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn saved_with_the_keys() {
    if own_folder("frames_view::saved::tests::saved_with_the_keys") {
        return;
    }
    let before = document(true);
    let (file, mut h) = on_page("turn-page-keys", "scan.tif", &before, 2);
    // To the trash of the test: Save is then the button Enter presses.
    h.app.settings.local_permanent = false;
    h.key_with(Key::R, eframe::egui::Modifiers::COMMAND);
    assert_eq!((h.app.turn, drawn(&mut h)), (cw(), Some([6, 4])));
    h.key_with(Key::S, eframe::egui::Modifiers::COMMAND);
    watch(&mut h, [6, 4], &|a| a.save_ready.is_some());
    h.frame(Vec::new());
    h.key(Key::Enter);
    assert!(h.app.save_ready.is_none(), "Enter did not save");
    watch(&mut h, [6, 4], &|a| std::fs::read(&file).is_ok_and(|now| now != before) && read_again(a));
    assert_eq!((shown(&h), h.app.turn.is_none()), (2, true));
    assert_turned(&before, &std::fs::read(&file).unwrap(), cw(), Some(2));

    let once = std::fs::read(&file).unwrap();
    h.key_with(Key::R, eframe::egui::Modifiers::COMMAND);
    h.key(Key::PageUp);
    assert!(h.app.after_turn.is_some() && shown(&h) == 2, "Page Up did not ask");
    h.frame(Vec::new());
    h.frame(Vec::new());
    h.key(Key::Enter);
    h.until(|a| std::fs::read(&file).is_ok_and(|now| now != once) && read_again(a), "saved, and read again");
    assert_eq!((shown(&h), h.app.turn.is_none()), (1, true));
    assert_turned(&once, &std::fs::read(&file).unwrap(), cw(), Some(2));
}
