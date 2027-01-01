//! The file changed while a page of it is in the editor (#439), by Remove pages…, another window or
//! another program: a save writes in the place of that very page, or refuses. Never of another.

use super::*;

/// The document of the tests with only its pages `pages`, in this order.
fn kept(pages: &[usize]) -> Vec<u8> {
    rewrite::keep(&document(true), pages).unwrap()
}

/// `what` of the page `at` of `a` is that of the page `from` of `b`.
#[track_caller]
fn assert_same((a, at): (&[u8], usize), (b, from): (&[u8], usize)) {
    assert!(blocks(a, at) == blocks(b, from), "page {at} is not the page {from} of before");
    let but_number = |bytes: &[u8], n| tags(bytes, n).into_iter().filter(|t| t.0 != 297).collect::<Vec<_>>();
    assert_eq!(but_number(a, at), but_number(b, from));
}

/// The app with the page `at` of the document in the editor, whose main save goes over the file.
fn editing(folder: &str, at: usize) -> (std::path::PathBuf, Harness) {
    let (file, mut h) = on_page(folder, "scan.tif", &document(true), at);
    h.app.settings.edit_main_overwrite = true;
    edited(&mut h);
    (file, h)
}

/// The crop `part` of its width kept and the main save asked: its question, or why not.
fn ask(h: &mut Harness, part: f32) {
    let w = h.app.editor.as_mut().unwrap();
    let doc = half(&w.photo().unwrap());
    w.doc.crop = Crop { w: doc.crop.w * part, ..doc.crop };
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
    h.until(|a| a.error.is_some() || a.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the question, or why not");
    h.frame(Vec::new());
    h.frame(Vec::new());
}

fn confirm(h: &mut Harness) {
    assert_eq!(h.app.error, None);
    h.key(enter());
    h.until(|a| a.saving.is_empty() && a.editor.as_ref().is_none_or(|w| w.ready.is_none()), "saved");
}

/// Not saved: said why, the editor open with its changes, the file `now` as it was.
#[track_caller]
fn assert_refused(h: &Harness, file: &std::path::Path, now: &[u8]) {
    let error = h.app.i18n.save_failed(&("edit-page-changed", "scan.tif".into()));
    assert_eq!(h.app.error.as_ref(), Some(&error));
    assert!(h.app.editor.as_ref().is_some_and(|w| w.changed() && w.ready.is_none()), "the changes lost");
    assert!(std::fs::read(file).unwrap() == now, "the file touched");
}

/// The page before the one edited taken out: the page is found where it is now. Then the next save
/// goes over what this one wrote, then over a file whose other pages changed once more.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_page_is_followed() {
    if own_folder("edit_page::pages::tests::moved::the_page_is_followed") {
        return;
    }
    let before = document(true);
    let (file, mut h) = editing("moved-followed", 2);
    std::fs::write(&file, kept(&[1, 2, 3])).unwrap();
    ask(&mut h, 1.0);
    confirm(&mut h);
    let read = || std::fs::read(&file).unwrap();
    let (first, page) = (read(), decoded(&before, 2));
    assert_eq!(crate::tiff_file::count(&first, "a.tif"), Some(3));
    assert_same((&first, 0), (&before, 1));
    assert_same((&first, 2), (&before, 3));
    assert_eq!(decoded(&first, 1), page.crop_imm(0, 0, 2, 6));
    // Again over what was written.
    ask(&mut h, 0.5);
    confirm(&mut h);
    let second = read();
    assert_eq!((crate::tiff_file::count(&second, "a.tif"), decoded(&second, 1).width()), (Some(3), 1));
    // The page written moves in its turn: the page taken out does not come back.
    std::fs::write(&file, rewrite::keep(&second, &[1, 2]).unwrap()).unwrap();
    ask(&mut h, 1.0);
    confirm(&mut h);
    let third = read();
    assert_eq!(crate::tiff_file::count(&third, "a.tif"), Some(2));
    assert_eq!(decoded(&third, 0), page.crop_imm(0, 0, 2, 6), "not from the original");
    assert_same((&third, 1), (&before, 3));
}

/// The page edited taken out, or changed (turned): nothing written. A copy neither, which would
/// have another page edited.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_page_gone_or_changed() {
    if own_folder("edit_page::pages::tests::moved::the_page_gone_or_changed") {
        return;
    }
    let turned = rewrite::turn(&document(true), Turn::default().then(Op::Cw), Some(1)).unwrap();
    let alone = kept(&[2]);
    for (n, now) in [kept(&[0, 2, 3]), turned, alone, b"not a TIFF any more".to_vec()].into_iter().enumerate() {
        for over in [true, false] {
            let (file, mut h) = editing(&format!("moved-gone-{n}-{over}"), 1);
            h.app.settings.edit_main_overwrite = over;
            std::fs::write(&file, &now).unwrap();
            ask(&mut h, 1.0);
            assert_refused(&h, &file, &now);
        }
    }
}

/// One page left, the one edited: a picture as any other, written over.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_page_left_alone() {
    if own_folder("edit_page::pages::tests::moved::the_page_left_alone") {
        return;
    }
    let (file, mut h) = editing("moved-alone", 2);
    std::fs::write(&file, kept(&[2])).unwrap();
    ask(&mut h, 1.0);
    confirm(&mut h);
    let after = std::fs::read(&file).unwrap();
    assert_eq!((crate::tiff_file::count(&after, "a.tif"), decoded(&after, 0)), (Some(1), decoded(&document(true), 2).crop_imm(0, 0, 2, 6)));
}

/// Two pages alike (blank ones): once the file changed, which of them is left is not known.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn pages_alike() {
    if own_folder("edit_page::pages::tests::moved::pages_alike") {
        return;
    }
    let before = kept(&[0, 3, 3, 1]);
    let (file, mut h) = on_page("moved-alike", "scan.tif", &before, 1);
    h.app.settings.edit_main_overwrite = true;
    edited(&mut h);
    // The one edited taken out: the other, alike, is at its place.
    let now = rewrite::keep(&before, &[0, 2, 3]).unwrap();
    std::fs::write(&file, &now).unwrap();
    ask(&mut h, 1.0);
    assert_refused(&h, &file, &now);
    // The file as it was: that one, the first of the two.
    h.app.error = None;
    std::fs::write(&file, &before).unwrap();
    ask(&mut h, 1.0);
    confirm(&mut h);
    let after = std::fs::read(&file).unwrap();
    assert_same((&after, 2), (&before, 2));
    assert_eq!(decoded(&after, 1).width(), 2);
}

/// The file changed with the question open: Yes writes nothing over it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn changed_under_the_question() {
    if own_folder("edit_page::pages::tests::moved::changed_under_the_question") {
        return;
    }
    let (file, mut h) = editing("moved-question", 2);
    ask(&mut h, 1.0);
    let now = kept(&[1, 2, 3]);
    std::fs::write(&file, &now).unwrap();
    h.key(enter());
    h.until(|a| a.saving.is_empty() && a.editor.as_ref().is_none_or(|w| w.ready.is_none()), "answered");
    assert_refused(&h, &file, &now);
    // Asked again: over the file as it is now.
    h.app.error = None;
    ask(&mut h, 1.0);
    confirm(&mut h);
    let after = std::fs::read(&file).unwrap();
    assert_eq!((crate::tiff_file::count(&after, "a.tif"), decoded(&after, 1)), (Some(3), decoded(&document(true), 2).crop_imm(0, 0, 2, 6)));
}

/// The question asked on the file changed, then Cancel and the file back as it was (from the trash):
/// the page is at its own place there, not at the one it had in between.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn put_back_as_it_was() {
    if own_folder("edit_page::pages::tests::moved::put_back_as_it_was") {
        return;
    }
    let before = document(true);
    let (file, mut h) = editing("moved-back", 2);
    let changed = kept(&[2, 3]);
    let cancel = |h: &mut Harness| {
        h.key(egui::Key::Escape);
        assert!(h.app.editor.as_ref().is_some_and(|w| w.ready.is_none()) && h.app.saving.is_empty());
        h.frame(Vec::new());
    };
    std::fs::write(&file, &changed).unwrap();
    ask(&mut h, 1.0);
    cancel(&mut h);
    std::fs::write(&file, &before).unwrap();
    ask(&mut h, 1.0);
    confirm(&mut h);
    let first = std::fs::read(&file).unwrap();
    assert_others_kept(&before, &first, 2);
    assert_eq!(decoded(&first, 2).width(), 2);
    // The same with what the editor wrote.
    std::fs::write(&file, rewrite::keep(&first, &[2, 3]).unwrap()).unwrap();
    ask(&mut h, 0.5);
    cancel(&mut h);
    std::fs::write(&file, &first).unwrap();
    ask(&mut h, 0.5);
    confirm(&mut h);
    let second = std::fs::read(&file).unwrap();
    assert_others_kept(&before, &second, 2);
    assert_eq!(decoded(&second, 2).width(), 1);
}

/// A copy, the file changed, the copy again: updated, with the pages it had. Then over the file: the
/// pages taken out do not come back.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_copy_then_the_original() {
    if own_folder("edit_page::pages::tests::moved::the_copy_then_the_original") {
        return;
    }
    let before = document(true);
    let (file, mut h) = editing("moved-copy", 2);
    h.app.settings.edit_main_overwrite = false;
    ask(&mut h, 1.0);
    confirm(&mut h);
    std::fs::write(&file, kept(&[2, 3])).unwrap();
    ask(&mut h, 0.5);
    confirm(&mut h);
    let copies: Vec<_> = std::fs::read_dir(file.parent().unwrap()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_file() && *p != file).collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    let copy = std::fs::read(&copies[0]).unwrap();
    assert_others_kept(&before, &copy, 2);
    assert_eq!(decoded(&copy, 2).width(), 1);
    h.app.settings.edit_main_overwrite = true;
    ask(&mut h, 1.0);
    // Nothing changed since the copy but the crop: over the file.
    confirm(&mut h);
    let after = std::fs::read(&file).unwrap();
    assert_eq!((crate::tiff_file::count(&after, "a.tif"), decoded(&after, 0).width()), (Some(2), 2));
    assert_same((&after, 1), (&before, 3));
}

/// Opened while the file is being written without some of its pages: the editor waits, then has the
/// page that was on screen, at its new place, or the one that took it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn opened_while_the_file_is_written() {
    if own_folder("edit_page::pages::tests::moved::opened_while_the_file_is_written") {
        return;
    }
    let before = document(true);
    for (n, (gone, left, page)) in [(vec![0], vec![1, 2, 3], 3), (vec![3], vec![0, 1, 2], 2)].into_iter().enumerate() {
        let (file, mut h) = on_page(&format!("moved-writing-{n}"), "scan.tif", &before, 3);
        let path = h.app.files()[0].path.clone();
        h.app.saving.begin(&h.app.base, path.clone());
        h.app.frames.removing(&path, Some(gone));
        h.app.open_editor(None, Tool::Select);
        // The page is not even asked for, however long the write takes.
        for _ in 0..3 {
            h.frame(Vec::new());
            assert!(h.app.editor.as_ref().is_some_and(|w| w.waits && !w.read()), "read before the file was written");
        }
        std::fs::write(&file, kept(&left)).unwrap();
        h.app.on_replaced(&h.ctx.clone(), &h.app.base.clone(), path, Ok(()));
        h.until(|a| a.editor.as_ref().is_some_and(|w| w.read()), "the page in the editor");
        assert_eq!(picture(&h), decoded(&before, page));
        h.frame(Vec::new());
        let said = h.app.i18n.t_args("edit-page", &[("page", "3"), ("total", "3")]);
        assert!(h.visible(&said), "{said}: {:?}", h.painted);
    }
}
