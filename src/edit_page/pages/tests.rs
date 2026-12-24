//! The editor on a page of a TIFF of several (#439): the page it opens, a copy and Overwrite with
//! all the pages, the page kept in the viewer. The files are made here.

use std::sync::Arc;

use eframe::egui;

use super::super::Tool;
use super::super::save::{Prepared, make, prepare};
use super::*;
use crate::audit_family_1::{Harness, enter, folder, own_folder};
use crate::frames_view::saved_tests::{on_page, read_again, watch};
use crate::rotate::Crop;
use crate::source::{Deletion, Store};
use crate::tiff_file::tests::{blocks, decoded, deep_and_compressed, document, one_with_thumbnail, tags};
use crate::transform::{Op, Turn};

/// Every page of `after` but `edited` is the one of `before`: its data, its tags.
fn assert_others_kept(before: &[u8], after: &[u8], edited: usize) {
    let count = crate::tiff_file::count(before, "a.tif").unwrap();
    assert_eq!(crate::tiff_file::count(after, "a.tif"), Some(count), "pages");
    for page in (0..count).filter(|page| *page != edited) {
        assert!(blocks(after, page) == blocks(before, page), "the data of page {page}");
        assert_eq!(tags(after, page), tags(before, page), "the tags of page {page}");
    }
}

/// The page `at` of `bytes` as the editor reads it.
fn read(bytes: &[u8], at: usize) -> Arc<Original> {
    let (image, file) = crate::frames::picture(bytes, "a.tif", at, false).unwrap();
    let mut original = Original::with_meta_beside(image, &file, "a.tif", None);
    original.mark = Mark::of(bytes, at);
    Arc::new(original)
}

/// The left half of the picture.
fn half(original: &Original) -> Doc {
    let (w, h) = (original.image.width(), original.image.height());
    let mut doc = Doc::new(w, h, None);
    doc.crop = Crop { cx: -(w as f32) / 4.0, ..Crop::centred(w as f32 / 2.0, h as f32) };
    doc
}

/// `bytes` in the file `name` of a folder of its own.
fn place(folder: &str, name: &str, bytes: &[u8]) -> (std::path::PathBuf, Store) {
    let dir = std::env::temp_dir().join(format!("eyecansee-edit-pages-{folder}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), bytes).unwrap();
    let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    (dir, store)
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

/// The page `at` of the file `name` edited as `edit` says: planned, as the confirmation has it.
fn planned(store: &Store, name: &str, at: usize, edit: impl Fn(&Original) -> Doc, over: bool, keep: Keep) -> Result<Prepared, Error> {
    let original = read(&rt().block_on(store.read(name)).unwrap(), at);
    rt().block_on(prepare(store, (name, at), (&edit(&original), original), (None, None), ("edited".into(), over, None, keep)))
}

/// `planned`, confirmed: made and written. The file it wrote.
fn saved(store: &Store, name: &str, at: usize, edit: impl Fn(&Original) -> Doc, over: bool) -> Result<String, Error> {
    let p = planned(store, name, at, edit, over, Keep::All)?;
    let data = make(&p, name)?;
    rt().block_on(crate::kept::send(store, "file:///x/", &p.target, data, Deletion::TrashFolder, p.send, p.there.as_ref())).map_err(|e| e.0)?;
    Ok(p.target.clone())
}

/// Each page of a file of either byte order, called ".jpg" too, cropped: a copy and Overwrite have
/// all the pages, that one cropped with its author, the others as they were.
#[test]
fn every_page_saved_with_the_others() {
    for (little, name) in [(true, "scan.tif"), (false, "scan.jpg")] {
        let before = document(little);
        for at in 0..4 {
            for over in [false, true] {
                let (dir, store) = place("each", name, &before);
                let target = saved(&store, name, at, half, over).unwrap();
                assert_eq!(target == name, over);
                let after = std::fs::read(dir.join(&target)).unwrap();
                assert!(over || std::fs::read(dir.join(name)).unwrap() == before, "the original touched");
                if over {
                    let trash = walk(&dir.join(".EyeCanSee-trash"));
                    assert!(trash.iter().any(|f| std::fs::read(f).unwrap() == before), "the original not in the trash");
                }
                std::fs::remove_dir_all(&dir).unwrap();
                assert_others_kept(&before, &after, at);
                let whole = decoded(&before, at);
                let expected = whole.crop_imm(0, 0, whole.width() / 2, whole.height());
                assert_eq!(decoded(&after, at).to_rgb16(), expected.to_rgb16(), "page {at}, {name}, over {over}");
                let who = |bytes: &[u8]| tags(bytes, at).into_iter().find(|t| t.0 == 315);
                assert!(who(&before).is_some() && who(&after) == who(&before), "the author of page {at}");
            }
        }
    }
}

/// The files in `dir` and in its folders.
fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let items = std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default();
    items.into_iter().flat_map(|p| if p.is_dir() { walk(&p) } else { vec![p] }).collect()
}

/// Pages of 16 bits in the other byte order that cannot be turned round, being compressed: the
/// page edited is written in theirs, with all its bits.
#[test]
fn deep_pages_of_the_other_byte_order() {
    let before = deep_and_compressed();
    let (dir, store) = place("deep", "scan.tif", &before);
    saved(&store, "scan.tif", 1, half, true).unwrap();
    let after = std::fs::read(dir.join("scan.tif")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(after.starts_with(b"MM"));
    assert_others_kept(&before, &after, 1);
    assert_eq!(decoded(&after, 1), decoded(&before, 1).crop_imm(0, 0, 3, 4));
}

/// Only turned: no page is compressed again, a fax stays 1 bit, and nothing is said of it; edited,
/// or turned without all its metadata, the confirmation says what the page becomes. The metadata
/// chosen are of that page alone.
#[test]
fn turned_or_edited_and_its_metadata() {
    let before = document(true);
    let (dir, store) = place("becomes", "scan.tif", &before);
    let turned = |o: &Original| {
        let mut doc = Doc::new(o.image.width(), o.image.height(), None);
        doc.turned(Op::Cw);
        doc
    };
    for (at, says) in [(0, Some("edit-page-1-bit")), (1, Some("edit-page-cmyk")), (2, None), (3, None)] {
        let p = planned(&store, "scan.tif", at, turned, false, Keep::All).unwrap();
        assert_eq!(p.becomes, None, "page {at} only turned");
        crate::save_back::pages::tests::assert_turned(&before, &make(&p, "scan.tif").unwrap(), Turn::default().then(Op::Cw), Some(at));
        assert_eq!(planned(&store, "scan.tif", at, half, false, Keep::All).unwrap().becomes, says, "page {at} edited");
        let p = p.keeping(Keep::Nothing, "scan.tif").unwrap();
        assert_eq!(p.becomes, says, "page {at} turned without its metadata");
        let made = make(&p, "scan.tif").unwrap();
        assert_others_kept(&before, &made, at);
        assert!(tags(&made, at).iter().all(|t| t.0 != 315), "the author of page {at} still there");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// One page with its thumbnail, refused before: edited, without the thumbnail of what it was.
#[test]
fn one_page_with_its_thumbnail() {
    let (dir, store) = place("thumbnail", "photo.tif", &one_with_thumbnail());
    saved(&store, "photo.tif", 0, half, true).unwrap();
    let after = std::fs::read(dir.join("photo.tif")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let pages = crate::tiff_file::pages(&mut std::io::Cursor::new(&after)).unwrap().list;
    assert!(pages.len() == 1 && pages[0].beside.is_empty());
    assert_eq!(decoded(&after, 0).width(), 2);
}

/// Nowhere to write, and a file whose pages are not all there: the original stays, no copy.
#[cfg(unix)]
#[test]
fn a_save_that_fails_leaves_the_original() {
    use std::os::unix::fs::PermissionsExt;
    let before = document(true);
    let read = crate::tiff_file::pages(&mut std::io::Cursor::new(&before)).unwrap();
    let cut = before[..read.list[3].at as usize].to_vec();
    for (bytes, mode) in [(&before, 0o555), (&cut, 0o755)] {
        // Not as root, who writes anyway (the CI's container).
        // SAFETY: geteuid has no failure and no side effects.
        if mode == 0o555 && unsafe { libc::geteuid() } == 0 {
            continue;
        }
        for over in [false, true] {
            let (dir, store) = place("closed", "scan.tif", bytes);
            let allow = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
            allow(mode);
            let r = saved(&store, "scan.tif", 0, half, over);
            allow(0o755);
            assert!(r.is_err_and(|e| mode == 0o555 || e.0 == "tiff-error-cut"));
            assert!(std::fs::read(dir.join("scan.tif")).unwrap() == *bytes && std::fs::read_dir(&dir).unwrap().count() == 1);
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}

/// The editor open and its picture read.
fn edited(h: &mut Harness) {
    h.app.open_editor(None, Tool::Select);
    h.until(|a| a.editor.as_ref().is_some_and(|w| w.read() && w.history.is_some()), "the page in the editor");
    h.frame(Vec::new());
}

/// Its picture, as read.
fn picture(h: &Harness) -> image::DynamicImage {
    h.app.editor.as_ref().unwrap().photo().unwrap().image.clone()
}

/// The left half kept, and the main save confirmed, its question read.
fn save_half(h: &mut Harness) -> Vec<String> {
    let w = h.app.editor.as_mut().unwrap();
    w.doc.crop = half(&w.photo().unwrap()).crop;
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
    h.until(|a| a.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the confirmation");
    h.frame(Vec::new());
    h.frame(Vec::new());
    let says = h.painted.iter().map(|(t, _)| t.clone()).collect();
    h.key(enter());
    h.until(|a| a.saving.is_empty() && a.editor.as_ref().is_none_or(|w| w.ready.is_none()), "saved");
    says
}

/// From the viewer, on page 3: that page in the editor, which says so. The copy has all the pages
/// and says so; the editor closed, the viewer shows page 3 of the copy, never page 1.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn from_the_viewer_the_page_shown() {
    if own_folder("edit_page::pages::tests::from_the_viewer_the_page_shown") {
        return;
    }
    let before = document(true);
    let (file, mut h) = on_page("edit-page", "scan.tif", &before, 2);
    edited(&mut h);
    assert_eq!(picture(&h), decoded(&before, 2));
    let said = h.app.i18n.t_args("edit-page", &[("page", "3"), ("total", "4")]);
    assert!(h.visible(&said), "{said}: {:?}", h.painted);
    let says = save_half(&mut h);
    let pages = crate::save_dialogs::plain(&h.app.i18n.t_args("edit-copy-pages", &[("page", "3"), ("total", "4")]));
    assert!(says.contains(&pages), "{pages}: {says:?}");
    let copy = h.app.files().iter().find(|f| !f.path.ends_with("scan.tif")).map(|f| f.path.clone());
    let copy = copy.or_else(|| h.app.select_after.clone()).unwrap();
    let after = std::fs::read(file.with_file_name(crate::source::name(&copy))).unwrap();
    assert!(std::fs::read(&file).unwrap() == before);
    assert_others_kept(&before, &after, 2);
    assert_eq!(decoded(&after, 2), decoded(&before, 2).crop_imm(0, 0, 2, 6));
    h.key(egui::Key::Escape);
    h.until(|a| a.editor.is_none() && a.viewed(&copy) && a.frames.read.contains_key(&copy), "the copy in the viewer");
    h.frame(Vec::new());
    assert_eq!(h.app.page_on_screen(&copy), 2);
}

/// The original overwritten and the editor closed by it: the viewer holds the page edited, then
/// shows it as read.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn overwritten_and_shown_on_the_same_page() {
    if own_folder("edit_page::pages::tests::overwritten_and_shown_on_the_same_page") {
        return;
    }
    let before = document(false);
    let (file, mut h) = on_page("edit-page-over", "scan.tif", &before, 1);
    h.app.settings.edit_main_overwrite = true;
    h.app.settings.edit_after_save = crate::settings::AfterSave::Back;
    edited(&mut h);
    let w = h.app.editor.as_mut().unwrap();
    w.doc.crop = half(&w.photo().unwrap()).crop;
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
    h.until(|a| a.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the confirmation");
    h.frame(Vec::new());
    h.frame(Vec::new());
    for (id, args) in [("save-one-page", &[("page", "2"), ("total", "4")][..]), ("edit-page-cmyk", &[])] {
        let says = crate::save_dialogs::plain(&h.app.i18n.t_args(id, args));
        assert!(h.visible(&says), "{says}: {:?}", h.painted);
    }
    h.key(enter());
    // The page edited from the first frame, held and then as read: never the first page, nor the
    // one before the change.
    watch(&mut h, [2, 3], &|a| a.editor.is_none() && read_again(a));
    h.frame(Vec::new());
    let path = h.app.files()[0].path.clone();
    assert_eq!(h.app.page_on_screen(&path), 1);
    let after = std::fs::read(&file).unwrap();
    assert_others_kept(&before, &after, 1);
    assert_eq!(decoded(&after, 1).width(), 2);
}

/// From the grid, a TIFF called ".jpg": the first page, and "page 1 of 4" said; Save as… has that
/// page alone. An animated picture is still refused.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn from_the_grid_the_first_page() {
    if own_folder("edit_page::pages::tests::from_the_grid_the_first_page") {
        return;
    }
    let before = document(true);
    let dir = folder("edit-page-grid", &[]);
    for name in ["scan.tif", "scan.jpg"] {
        let _ = std::fs::remove_file(dir.join("scan.tif"));
        std::fs::write(dir.join(name), &before).unwrap();
        let mut h = Harness::new(&dir);
        h.keep_painted = true;
        h.until(|a| a.files().len() == 1, "the file listed");
        h.app.focus = crate::Focus::Grid;
        h.app.select_all();
        // Looked into, and found with several pages: still on.
        if name.ends_with(".tif") {
            h.until(|a| !a.files().is_empty() && a.animated.contains(&a.files()[0].path), "looked into");
        }
        assert!(h.app.can_edit(None) && h.app.edit_off(None).is_none());
        edited(&mut h);
        assert_eq!(picture(&h), decoded(&before, 0));
        let said = h.app.i18n.t_args("edit-page", &[("page", "1"), ("total", "4")]);
        assert!(h.visible(&said), "{said}: {:?}", h.painted);
        let w = h.app.editor.take().unwrap();
        assert!(h.app.rotate_save_as(&h.ctx.clone(), &w));
        h.until(|a| a.convert.as_ref().is_some_and(|c| c.read().is_some()), "Save as");
        h.app.convert = None;
    }
    std::fs::write(dir.join("scan.jpg"), crate::inside::tests::gif()).unwrap();
    std::fs::rename(dir.join("scan.jpg"), dir.join("moving.gif")).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 1, "the file listed");
    h.app.focus = crate::Focus::Grid;
    h.app.select_all();
    h.until(|a| a.animated.contains(&a.files()[0].path), "looked into");
    assert!(!h.app.can_edit(None) && h.app.edit_off(None).is_some());
}

mod moved;
