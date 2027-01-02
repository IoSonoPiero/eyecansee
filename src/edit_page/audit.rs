//! Audit of 2026-11-17, family 1, the editor's points (5.1, 5.2, 5.11): tests that reproduce them
//! on the whole app without a screen (`crate::audit_family_1::Harness`). Ignored until fixed; run
//! one at a time with `run.sh` (settings, cache and data of the run, never the user's).

use crate::audit_family_1::{Harness, enter, folder};
use crate::edit::doc::{Area, Obj, Pt, Shape, Style};
use eframe::egui;

fn cover(x: f32, color: [u8; 3]) -> Obj {
    Obj { shape: Shape::Cover(Area { centre: Pt::new(x, 0.0), w: 2.0, h: 2.0, rot: 0.0 }), style: Style { color, ..Style::default() } }
}

/// The editor open on `name` of a folder of this run, the image read.
fn editor(h: &mut Harness, name: &str) {
    let path = h.app.files().iter().find(|f| f.path.ends_with(name)).unwrap().path.clone();
    h.app.open_editor(Some(path), crate::edit_page::Tool::Select);
    h.until(|app| app.editor.as_ref().is_some_and(|w| matches!(w.original, Some(Ok(_))) && w.history.is_some()), "the image in the editor");
}

/// Audit 5.2 (#199): a change made while the save is being prepared (seconds on a phone or a
/// server) is not in the file, and until 0.77.0 counted as saved: Save greyed out, closing asked
/// nothing. Now it stays to save.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn audit_5_2_change_during_the_preparation_counts_as_saved() {
    if crate::audit_family_1::own_folder("edit_page::save::audit::audit_5_2_change_during_the_preparation_counts_as_saved") {
        return;
    }
    let dir = folder("five-two", &["a.png"]);
    let mut h = Harness::new(&dir);
    editor(&mut h, "a.png");
    h.app.editor.as_mut().unwrap().doc.objects.push(cover(-2.0, [255, 0, 0]));
    // Ctrl+S: the preparation starts with the document as it is now.
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
    assert!(h.app.editor.as_ref().unwrap().preparing, "the save is being prepared");
    // Meanwhile, before the confirmation: one more object.
    h.app.editor.as_mut().unwrap().doc.objects.push(cover(2.0, [0, 0, 255]));
    h.until(|app| app.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the confirmation");
    let written = h.app.editor.as_ref().unwrap().ready.as_ref().unwrap().0.doc.objects.len();
    h.key(enter());
    h.until(|app| app.saving.is_empty() && app.editor.as_ref().is_some_and(|w| w.ready.is_none()), "the copy written");
    for _ in 0..5 {
        h.frame(Vec::new());
    }
    let w = h.app.editor.as_ref().unwrap();
    let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    eprintln!("objects on the page {}, in the file {written}; something to save: {}; folder {names:?}", w.doc.objects.len(), w.changed());
    assert!(w.doc.objects.len() > written, "the change made during the preparation is not in the file");
    assert!(w.changed(), "the change not in the file counts as saved");
}

/// The other side of 5.2 (#199): nothing changed while the save is prepared, nothing left to
/// save once it is confirmed.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn audit_5_2_no_change_during_the_preparation_leaves_nothing_to_save() {
    if crate::audit_family_1::own_folder("edit_page::save::audit::audit_5_2_no_change_during_the_preparation_leaves_nothing_to_save") {
        return;
    }
    let dir = folder("five-two-still", &["a.png"]);
    let mut h = Harness::new(&dir);
    editor(&mut h, "a.png");
    h.app.editor.as_mut().unwrap().doc.objects.push(cover(-2.0, [255, 0, 0]));
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
    h.until(|app| app.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the confirmation");
    h.key(enter());
    h.until(|app| app.saving.is_empty() && app.editor.as_ref().is_some_and(|w| w.ready.is_none()), "the copy written");
    for _ in 0..5 {
        h.frame(Vec::new());
    }
    let w = h.app.editor.as_ref().unwrap();
    assert!(!w.changed(), "the document written counts as saved");
    let copies = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("a (")).count();
    assert_eq!(copies, 1, "the copy written");
}

/// Audit 5.1 (#200): Save as… on the editor's image, cancelled with Esc before its result is
/// made. Until 0.77.0 the result, which carried no path nor number, went to the editor
/// (`Msg::Original` with Save in another format closed) and took the place of the photo read:
/// objects already merged in, so that every following save applied them twice. Now it carries
/// the number of the Save as… page, closed: it is dropped.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn audit_5_1_save_as_cancelled_becomes_the_editors_photo() {
    if crate::audit_family_1::own_folder("edit_page::save::audit::audit_5_1_save_as_cancelled_becomes_the_editors_photo") {
        return;
    }
    let dir = crate::audit_family_1::guard().join("five-one");
    std::fs::create_dir_all(&dir).unwrap();
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(4000, 3000, image::Rgb([128, 128, 128]))).save(dir.join("a.png")).unwrap();
    let mut h = Harness::new(&dir);
    editor(&mut h, "a.png");
    let w = h.app.editor.as_mut().unwrap();
    let read = w.full.clone().unwrap();
    let side = w.doc.objects.len();
    w.doc.objects.push(Obj { shape: Shape::Cover(Area { centre: Pt::new(0.0, 0.0), w: 4000.0, h: 3000.0, rot: 0.0 }), style: Style { color: [255, 0, 0], ..Style::default() } });
    // Ctrl+Shift+S, then Esc before the result comes: it is held until then.
    let (held, results) = std::sync::mpsc::channel();
    let tx = std::mem::replace(&mut h.app.tx, held);
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    assert!(h.app.convert.is_some(), "Save as… open");
    let dropped = crate::convert::dropped();
    h.app.tx = tx;
    h.key(egui::Key::Escape);
    let closed_before = h.app.convert.is_none() && h.app.editor.as_ref().unwrap().full.as_ref().is_some_and(|f| std::sync::Arc::ptr_eq(f, &read));
    assert!(closed_before, "Esc did not close Save as…, or the editor's photo changed before the result came");
    let wait = crate::test_wait::Wait::within(60);
    // Until the result came and went to no page, or it took the editor's photo.
    while !wait.over() && crate::convert::dropped() == dropped && h.app.editor.as_ref().unwrap().full.as_ref().is_some_and(|f| std::sync::Arc::ptr_eq(f, &read)) {
        results.try_iter().for_each(|m| h.app.tx.send(m).unwrap());
        h.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(crate::convert::dropped() > dropped || !std::sync::Arc::ptr_eq(h.app.editor.as_ref().unwrap().full.as_ref().unwrap(), &read), "the result of Save as… never came");
    let w = h.app.editor.as_ref().unwrap();
    let now = w.full.clone().unwrap();
    let px = now.image.to_rgb8().get_pixel(2000, 1500).0;
    eprintln!("the editor's photo replaced {}, its middle pixel {px:?} (read: [128, 128, 128]); objects on the page {} (before the cover {side})", !std::sync::Arc::ptr_eq(&now, &read), w.doc.objects.len());
    assert!(std::sync::Arc::ptr_eq(&now, &read), "the photo of the editor is now the result of Save as… (middle pixel {px:?})");
}

/// Audit 5.1, scenario B (#200): the picture asked for a page closed before it came (on a phone
/// or a server it takes seconds) goes to no page opened after it, editor or Save as…, whatever
/// its file. The late answer is sent as the loader would, with the number of the page closed.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn audit_5_1_b_a_late_picture_goes_to_no_other_page() {
    if crate::audit_family_1::own_folder("edit_page::save::audit::audit_5_1_b_a_late_picture_goes_to_no_other_page") {
        return;
    }
    let dir = folder("five-one-b", &["a.png", "b.png"]);
    let mut h = Harness::new(&dir);
    let red = || {
        let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(8, 6, image::Rgb([255, 0, 0])));
        let preview = crate::mipmap::Halved::of(crate::decode::preview(&image));
        Ok((std::sync::Arc::new(crate::encode::Original::with_meta(image, &[])), preview, 0))
    };
    // The editor on a.png, closed, opened again on b.png; a.png's picture comes late.
    editor(&mut h, "a.png");
    let old = h.app.editor.as_ref().unwrap().asked;
    h.app.editor = None;
    editor(&mut h, "b.png");
    let read = h.app.editor.as_ref().unwrap().full.clone().unwrap();
    late(&mut h, crate::loader::Msg::Original(old, red()));
    assert!(std::sync::Arc::ptr_eq(h.app.editor.as_ref().unwrap().full.as_ref().unwrap(), &read), "the editor's photo replaced by a late one");
    // Save as… on b.png, closed and opened again; the late answer of the first.
    h.app.editor = None;
    let b = h.app.files().iter().find(|f| f.path.ends_with("b.png")).unwrap().path.clone();
    h.app.open_convert(Some(b.clone()));
    // Its own picture read first: the only one dropped is the one sent below.
    h.until(|app| app.convert.as_ref().is_some_and(|w| w.read().is_some()), "the picture of Save as…");
    let old = h.app.convert.as_ref().unwrap().asked;
    h.app.convert = None;
    h.app.open_convert(Some(b));
    h.until(|app| app.convert.as_ref().is_some_and(|w| w.read().is_some()), "the picture of Save as…");
    let read = h.app.convert.as_ref().unwrap().read().unwrap().clone();
    late(&mut h, crate::loader::Msg::Original(old, red()));
    assert!(std::sync::Arc::ptr_eq(h.app.convert.as_ref().unwrap().read().unwrap(), &read), "Save as…'s picture replaced by a late one");
}

/// `msg` sent as from the loader, and frames until the app has dropped it.
fn late(h: &mut Harness, msg: crate::loader::Msg) {
    let dropped = crate::convert::dropped();
    h.app.tx.send(msg).unwrap();
    h.until(|_| crate::convert::dropped() > dropped, "the late picture dropped");
}

/// Audit 5.11 (#201): Overwrite on a Motion Photo (a photo with its video after the picture). The
/// file written is the picture alone, as the guide says; until 0.77.0 the confirmation listed only
/// what the picture loses (encoded again…), nothing on the video, which the viewer's Save refuses
/// to lose (`save-extra`). Now it has a line for the video. The original goes to the trash.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn audit_5_11_overwrite_drops_the_video_without_a_word() {
    if crate::audit_family_1::own_folder("edit_page::save::audit::audit_5_11_overwrite_drops_the_video_without_a_word") {
        return;
    }
    let dir = crate::audit_family_1::guard().join("five-eleven");
    std::fs::create_dir_all(&dir).unwrap();
    let img = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(64, 48, |x, y| image::Rgb([(x * 4) as u8, (y * 5) as u8, 90])));
    let mut thumb = Vec::new();
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(16, 12, image::Rgb([9, 9, 9]))).write_to(&mut std::io::Cursor::new(&mut thumb), image::ImageFormat::Jpeg).unwrap();
    let bytes = crate::edit::save::tests::motion_photo(&img, &thumb);
    std::fs::write(dir.join("a.jpg"), &bytes).unwrap();
    let mut h = Harness::new(&dir);
    h.app.settings.edit_main_overwrite = true;
    editor(&mut h, "a.jpg");
    h.app.editor.as_mut().unwrap().doc.objects.push(cover(0.0, [255, 0, 0]));
    // Ctrl+S, the main save chosen as Overwrite.
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
    h.until(|app| app.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the confirmation");
    let p = h.app.editor.as_ref().unwrap().ready.as_ref().unwrap().0.clone();
    assert!(p.over, "Overwrite");
    assert!(p.plan.beyond.video, "the video found");
    let losses = h.app.losses(&p.plan, true);
    let said = ["video", "motion"].iter().any(|w| losses.to_lowercase().contains(w));
    h.key(enter());
    h.until(|app| app.saving.is_empty() && app.editor.as_ref().is_some_and(|w| w.ready.is_none()), "the file written");
    for _ in 0..5 {
        h.frame(Vec::new());
    }
    let now = std::fs::read(dir.join("a.jpg")).unwrap();
    let video_kept = now.windows(8).any(|w| w == b"ftypmp42");
    eprintln!("confirmation lines on what is lost: {losses:?}; the video still in a.jpg: {video_kept} ({} bytes, before {})", now.len(), bytes.len());
    assert!(video_kept || said, "the video went without a word in the confirmation");
}

/// #200 (doubt of the audit of 27/11): the confirmation of a save prepared for a page closed
/// before it came (Don't save, while on a phone or a server it takes seconds) goes to no page
/// opened after it on the same picture: the new page has nothing of the old one to confirm.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn late_confirmation_goes_to_no_other_page() {
    if crate::audit_family_1::own_folder("edit_page::save::audit::late_confirmation_goes_to_no_other_page") {
        return;
    }
    let dir = folder("late-confirmation", &["a.png"]);
    let mut h = Harness::new(&dir);
    editor(&mut h, "a.png");
    h.app.editor.as_mut().unwrap().doc.objects.push(cover(-2.0, [255, 0, 0]));
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
    h.until(|app| app.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the confirmation");
    let w = h.app.editor.as_mut().unwrap();
    let (asked, prepared) = (w.asked, w.ready.take().unwrap().0);
    // Closed without saving, opened again on the same picture; the answer of the first comes now.
    h.app.editor = None;
    editor(&mut h, "a.png");
    h.app.tx.send(crate::loader::Msg::EditPrepared(asked, Ok(prepared))).unwrap();
    for _ in 0..5 {
        h.frame(Vec::new());
    }
    assert!(h.app.editor.as_ref().unwrap().ready.is_none(), "the confirmation of the page closed shown on the new one");
    // Nor why it could not be made, nor what it wrote, to the new one being prepared or saved: its
    // path may be the same in another place.
    let w = h.app.editor.as_mut().unwrap();
    let target = w.path.clone();
    w.preparing = true;
    w.overwritten.start(target.clone(), w.doc.clone());
    h.app.on_edit_prepared(asked, Err(("error-detail", "made up".into())));
    h.app.on_edit_written(asked, super::Written::of(target.clone(), b"made up"), true);
    assert!(h.app.editor.as_ref().is_some_and(|w| w.preparing) && h.app.error.is_none(), "the error of the page closed");
    let now = h.app.editor.as_ref().unwrap();
    assert_eq!(now.overwritten.sending.as_ref().map(|m| m.sha), Some([0; 32]), "what the page closed wrote");
    // The end of a save of that path elsewhere is not the end of its own.
    h.app.edit_saved("made-up://elsewhere/", &target, true);
    assert!(h.app.editor.as_ref().is_some_and(|w| w.overwritten.done.is_none()), "ended by a save of another place");
}

/// RF: the photo turned in the viewer, the editor opened on it and something drawn, then `save`;
/// once the save closes the editor ("After saving: back"), the viewer draws the photo turned
/// until it goes to the file saved, never as before its turn.
fn editor_save_never_undone(name: &str, save: impl FnOnce(&mut Harness)) {
    let (mut h, before, turned) = crate::audit_family_1::turned_photo(name, "a.png", crate::transform::Op::Cw);
    h.app.settings.edit_after_save = crate::settings::AfterSave::Back;
    editor(&mut h, "a.png");
    h.app.editor.as_mut().unwrap().doc.objects.push(cover(0.0, [255, 0, 0]));
    save(&mut h);
    let shown = |app: &crate::App, drawn: &[crate::audit_family_1::Drawn]| app.editor.is_none() && app.convert.is_none() && app.saving.is_empty() && drawn.len() == 1 && drawn[0].0 != before.0;
    let empty = crate::audit_family_1::never_undone(&mut h, (before, turned), shown, name);
    assert!(!h.app.turn_unsaved(), "{name}: still changed");
    // Never "Loading" in place of a picture once saved, for the copy or the original overwritten
    // either (`Msg::Held`).
    assert_eq!(empty, 0, "{name}: frames without a picture");
}

/// RF: the editor's Save as…, Save (a copy) and Overwrite, from the viewer with the photo turned.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn editor_saves_never_show_the_turn_undone() {
    if crate::audit_family_1::own_folder("edit_page::save::audit::editor_saves_never_show_the_turn_undone") {
        return;
    }
    editor_save_never_undone("rf-editor-save-as", |h| {
        h.key_with(egui::Key::S, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
        h.until(|app| app.convert.as_ref().is_some_and(|w| w.result_ready()), "Save as… encoded");
        let mut w = h.app.convert.take().unwrap();
        let (to, name) = h.app.convert_dest(&w);
        h.app.convert_save(&h.ctx.clone(), &mut w, &to, &name);
        h.app.convert = Some(w);
    });
    let confirmed = |h: &mut Harness| {
        h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
        h.until(|app| app.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the confirmation");
        h.key(enter());
    };
    editor_save_never_undone("rf-editor-copy", confirmed);
    editor_save_never_undone("rf-editor-overwrite", |h| {
        h.app.settings.edit_main_overwrite = true;
        confirmed(h);
    });
}

/// "Close anyway" while Overwrite writes over the original: it is there when its folder is opened again.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn closed_anyway_the_original_is_there() {
    use crate::audit_family_1::{guard, own_folder_phases, phase};
    use crate::save_dialogs::closing_tests::{left_half_written, opened_again};
    if own_folder_phases("edit_page::save::audit::closed_anyway_the_original_is_there", &[], &["close", "open"]) {
        return;
    }
    let (file, other) = (guard().join("edit-anyway/a.png"), guard().join("edit-anyway/b.png"));
    if phase() == "open" {
        assert_eq!(opened_again(&file), std::fs::read(other).unwrap());
        return;
    }
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    let (h, write) = overwriting("edit-anyway");
    std::fs::copy(&file, &other).unwrap();
    left_half_written(h, write, &file);
}

/// "Close anyway" while the editor's copy is written: under a new name there is no original to speak
/// of; an update of the copy goes over the one before (D390).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_new_copy_closed_anyway_names_no_original() {
    use crate::replace::seen::meanwhile::{Held, held};
    if crate::audit_family_1::own_folder("edit_page::save::audit::a_new_copy_closed_anyway_names_no_original") {
        return;
    }
    let save = |h: &mut Harness, x: f32| -> Held {
        h.app.editor.as_mut().unwrap().doc.objects.push(cover(x, [255, 0, 0]));
        h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
        h.until(|app| app.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the confirmation");
        let write = held(&h.app.editor.as_ref().unwrap().ready.as_ref().unwrap().0.target);
        h.key(enter());
        h.until(|_| write.begun(), "the copy being written");
        write
    };
    for again in [false, true] {
        let mut h = Harness::new(&folder(&format!("edit-copy-anyway-{again}"), &["a.png"]));
        editor(&mut h, "a.png");
        let mut write = save(&mut h, -2.0);
        if again {
            write.go();
            h.until(|app| app.saving.is_empty(), "the copy written");
            write = save(&mut h, 2.0);
        }
        assert_eq!(h.app.saving.len(), 1);
        // What the question says is looked at there.
        crate::save_dialogs::closing_tests::press_close_anyway(&mut h);
        write.go();
    }
}

/// The editor on a.png of the folder `name`, a cover drawn, Overwrite being written, held half way.
fn overwriting(name: &str) -> (Harness, crate::replace::seen::meanwhile::Held) {
    let mut h = Harness::new(&folder(name, &["a.png"]));
    (h.app.settings.edit_main_overwrite, h.app.settings.local_permanent) = (true, false);
    editor(&mut h, "a.png");
    h.app.editor.as_mut().unwrap().doc.objects.push(cover(0.0, [255, 0, 0]));
    let write = crate::replace::seen::meanwhile::held(&h.app.editor.as_ref().unwrap().path);
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
    h.until(|app| app.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the confirmation");
    h.key(enter());
    h.until(|_| write.begun(), "the original being written over");
    (h, write)
}

/// Something drawn once the save has begun, then "Close anyway": the editor asks about it first.
/// Cancel, and everything stays open, the drawing too, also when the save ends.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn drawn_during_the_save_it_is_asked_about() {
    if crate::audit_family_1::own_folder("edit_page::save::audit::drawn_during_the_save_it_is_asked_about") {
        return;
    }
    let (mut h, write) = overwriting("edit-drawn-after");
    h.app.editor.as_mut().unwrap().doc.objects.push(cover(2.0, [0, 0, 255]));
    crate::save_dialogs::closing_tests::press_close_anyway(&mut h);
    assert!(!h.close(), "closed over a change not saved");
    let open = |h: &Harness| h.app.editor.as_ref().map(|w| (w.leaving, w.doc.objects.len()));
    h.frame(Vec::new());
    assert_eq!(open(&h), Some((true, 2)), "not asked about, or the drawing lost");
    h.key(egui::Key::Escape);
    write.go();
    h.until(|app| app.saving.is_empty(), "the save ended");
    for _ in 0..5 {
        h.frame(Vec::new());
        assert!(open(&h) == Some((false, 2)) && !h.commands.contains(&egui::ViewportCommand::Close), "Cancel: {:?}", open(&h));
    }
}

/// "Close EyeCanSee" with the editor open, in the questions that close at once: during a deletion, to
/// a phone at work alone; and "Close anyway" during a Save as… to a phone opened from the editor, whose
/// drawing is in no file: asked about first.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_close_goes_through_the_editor() {
    use crate::save_dialogs::closing_tests::{goes, press_close_anyway};
    if crate::audit_family_1::own_folder("edit_page::save::audit::the_close_goes_through_the_editor") {
        return;
    }
    let closing = |h: &Harness| h.commands.contains(&egui::ViewportCommand::Close);
    let _working = crate::mtp::copying_for_tests("Internal storage/DCIM/big.mp4", 40);
    for how in ["delete", "phone"] {
        let mut h = Harness::new(&folder(&format!("edit-close-{how}"), &["a.png"]));
        editor(&mut h, "a.png");
        // Made up, never ending.
        if how == "delete" {
            h.app.deleting.left = 1;
        } else {
            h.app.transfer = Some((Default::default(), false, "mtp://TESTPHONE/".into(), "Internal storage/Download/".into()));
        }
        assert!(!h.close(), "{how}: nothing asked");
        (0..3).for_each(|_| h.frame(Vec::new()));
        h.key(egui::Key::ArrowLeft);
        h.key(egui::Key::Enter);
        assert!(closing(&h), "{how}: Close EyeCanSee");
        goes(&mut h);
    }
    crate::mtp::stay();
    let mut h = Harness::new(&folder("edit-close-save-as", &["a.png"]));
    editor(&mut h, "a.png");
    h.app.editor.as_mut().unwrap().doc.objects.push(cover(0.0, [255, 0, 0]));
    let mut w = h.app.editor.take().unwrap();
    w.saving_as = h.app.rotate_save_as(&h.ctx.clone(), &w);
    h.app.editor = Some(w);
    h.until(|a| a.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "Save as… over the editor");
    h.app.save_as_made_up("made-up.jpg", true);
    press_close_anyway(&mut h);
    assert!(!h.close(), "closed over the drawing");
    h.frame(Vec::new());
    let w = h.app.editor.as_ref().expect("the editor closed");
    assert!(w.leaving && w.doc.objects.len() == 1, "not asked about");
    h.key(egui::Key::Escape);
    h.frame(Vec::new());
    assert!(h.app.editor.is_some() && !closing(&h), "Cancel closed it");
}

/// The desktop's session ends with the editor open, "goes back to the grid" on (USCSES): the editor
/// closes, then EyeCanSee. A drawing not saved is asked about first, also with the eyedropper on, which
/// a ✕ only stops, and under Save as…. Cancel and the log out cancelled: the ✕ closes the editor alone.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_session_ends_over_the_editor() {
    if crate::audit_family_1::own_folder("edit_page::save::audit::the_session_ends_over_the_editor") {
        return;
    }
    let mut h = Harness::new(&folder("edit-session", &["a.png"]));
    editor(&mut h, "a.png");
    h.app.ending.session.ends = || Some(true);
    crate::save_dialogs::closing_tests::goes(&mut h);
    for how in ["drawn", "picking", "save-as"] {
        let mut h = Harness::new(&folder(&format!("edit-session-{how}"), &["a.png"]));
        h.keep_painted = true;
        editor(&mut h, "a.png");
        let mut w = h.app.editor.take().unwrap();
        w.doc.objects.push(cover(0.0, [255, 0, 0]));
        w.picking = (how == "picking").then_some(crate::edit_page::picked::Target::Line);
        w.saving_as = how == "save-as" && h.app.rotate_save_as(&h.ctx.clone(), &w);
        h.app.editor = Some(w);
        if how == "save-as" {
            h.until(|a| a.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "Save as… over the editor");
        }
        let asks = |h: &mut Harness, ending: fn() -> Option<bool>| {
            h.app.ending.session.ends = ending;
            assert!(!h.close(), "{how}: closed over the drawing");
            (0..3).for_each(|_| h.frame(Vec::new()));
            let w = h.app.editor.as_ref().expect("the editor closed");
            assert!(w.leaving && w.doc.objects.len() == 1 && h.app.convert.is_none(), "{how}: not asked about");
            h.app.ending.quit_after_editor.is_some()
        };
        assert!(asks(&mut h, || Some(true)), "{how}: EyeCanSee would stay open");
        h.key(egui::Key::Escape);
        (0..3).for_each(|_| h.frame(Vec::new()));
        assert!(h.app.editor.is_some() && h.app.ending.quitting.is_none(), "{how}: Cancel");
        assert!(!asks(&mut h, || Some(false)), "{how}: a real ✕ would close EyeCanSee");
        h.key(egui::Key::Escape);
        (0..3).for_each(|_| h.frame(Vec::new()));
        assert!(asks(&mut h, || Some(true)), "{how}: the second time");
        let no = h.app.i18n.t("rc-discard");
        let at = h.painted.iter().rev().find(|(t, _)| *t == no).unwrap_or_else(|| panic!("no Don't save: {:?}", h.painted)).1.center();
        h.click(at);
        assert!(h.app.editor.is_none() && h.commands.contains(&egui::ViewportCommand::Close) && h.close(), "{how}: still open after Don't save");
    }
}

/// LN-C5: an OpenEXR picture changed in the editor: that what is over white gets less bright is said
/// before the copy is written by Save, and in Save as… in every format, EXR and HDR too. Only turned, an
/// EXR or HDR keeps it, and nothing is said. Made up: a sun of 50 times white.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn over_white_said_before_saving() {
    use crate::encode::Format;
    if crate::audit_family_1::own_folder("edit_page::save::audit::over_white_said_before_saving") {
        return;
    }
    let dir = folder("edit-over-white", &[]);
    let picture = image::Rgb32FImage::from_fn(8, 6, |x, _| image::Rgb([if x == 0 { 50.0 } else { 0.18 }; 3]));
    image::DynamicImage::ImageRgb32F(picture).save_with_format(dir.join("a.exr"), image::ImageFormat::OpenExr).unwrap();
    let mut h = Harness::new(&dir);
    h.keep_painted = true;
    let said = |h: &Harness, id| {
        let words = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
        let painted = words(&h.painted.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>().join(" "));
        painted.contains(&words(&h.app.i18n.t_plain(id, &[])))
    };
    editor(&mut h, "a.exr");
    h.app.editor.as_mut().unwrap().doc.objects.push(cover(3.0, [255, 0, 0]));
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND);
    h.until(|app| app.editor.as_ref().is_some_and(|w| w.ready.is_some()), "the confirmation");
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(said(&h, "edit-loss-hdr"), "Save: {:?}", h.painted);
    h.key(egui::Key::Escape);
    for (changed, format, less) in [(true, Format::Exr, true), (true, Format::Hdr, true), (true, Format::Png, true), (false, Format::Exr, false), (false, Format::Hdr, false), (false, Format::Png, true)] {
        h.app.save_as_format = Some(format);
        let mut w = h.app.editor.take().unwrap();
        w.doc.objects.truncate(usize::from(changed));
        w.doc.turn = crate::transform::Turn::default().then(crate::transform::Op::Half);
        w.saving_as = h.app.rotate_save_as(&h.ctx.clone(), &w);
        h.app.editor = Some(w);
        h.until(|a| a.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "Save as… over the editor");
        (0..3).for_each(|_| h.frame(Vec::new()));
        assert_eq!(said(&h, "convert-over-white"), less, "{format:?}, changed {changed}: {:?}", h.painted);
        assert_eq!(said(&h, "convert-lossless"), format == Format::Exr && !less, "{format:?}, changed {changed}: {:?}", h.painted);
        let file = h.app.convert.as_ref().and_then(crate::convert::Window::made).unwrap().to_vec();
        let most = crate::decode::light::scene(&file).map(|s| s.to_rgb32f().iter().copied().fold(0.0, f32::max));
        assert_eq!(most.is_some_and(|m| m > 40.0), !less, "{format:?}, changed {changed}: {most:?}");
        h.app.convert = None;
        h.app.editor.as_mut().unwrap().saving_as = false;
        h.frame(Vec::new());
    }
}
