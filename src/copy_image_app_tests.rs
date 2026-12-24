use std::sync::Arc;

use eframe::egui::{self, ColorImage, Event, Key};

use crate::actions::Act;
use crate::audit_family_1::{Harness, folder, own_folder};

/// The images of `folder`: 8 × 6, black, as a paste of the one copied gives them back.
fn black() -> Event {
    Event::PasteImage(Arc::new(ColorImage::filled([8, 6], egui::Color32::BLACK)))
}

/// The app on `names` in a folder of its own, the cursor on the first in the grid.
fn grid(name: &str, names: &[&str]) -> Harness {
    let mut h = Harness::new(&folder(name, names));
    h.until(|a| a.files().len() == names.len(), "the files listed");
    (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
    h.frame(Vec::new());
    h
}

fn index(h: &Harness, name: &str) -> usize {
    h.app.files().iter().position(|f| f.path.trim_end_matches('/').ends_with(name)).unwrap_or_else(|| panic!("{name} listed"))
}

/// The file `name` open in the viewer.
fn view(h: &mut Harness, name: &str) {
    let i = index(h, name);
    h.app.activate(i);
    h.until(|a| a.zoom_of == Some(i), "the picture shown");
}

/// Ctrl + C in the viewer, until the status bar says the image is copied.
fn copy_image(h: &mut Harness) {
    h.frame(vec![Event::Copy]);
    let copied = h.app.i18n.t("status-image-copied");
    h.until(|a| a.status.status_note.as_deref() == Some(copied.as_str()), "the image copied");
}

fn back_to_grid(h: &mut Harness) {
    h.key(Key::Escape);
    h.until(|a| a.viewing.is_none(), "back to the grid");
}

fn copied(h: &Harness) -> Vec<String> {
    h.app.clip.as_ref().map(|c| c.paths.clone()).unwrap_or_default()
}

/// #430 (Piero, 9/12): in the viewer Ctrl + C copies the image, not the file: no file is marked
/// for a copy, no path goes on the clipboard as text. The fingerprint of the image is kept.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_c_in_the_viewer_copies_the_image() {
    if own_folder("copy_image_app::tests::ctrl_c_in_the_viewer_copies_the_image") {
        return;
    }
    let mut h = grid("copy-image-viewer", &["a.png", "b.png"]);
    view(&mut h, "b.png");
    copy_image(&mut h);
    assert!(h.app.clip.is_none(), "the file marked for a copy");
    assert!(h.copied.is_none(), "text on the clipboard: {:?}", h.copied);
    assert!(h.app.copy_image.own.is_some());
    // Edit > Copy file: the file, as Ctrl + C in the grid.
    h.app.act = Some(Act::Copy(None));
    h.frame(Vec::new());
    assert_eq!(copied(&h).len(), 1, "Copy file did not copy the file shown");
}

/// Piero, 9/12, (a): files copied in the grid, then an image copied in the viewer and pasted in
/// another program: back in the grid, Ctrl + V (which gives back the image) pastes the files.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn files_copied_survive_the_image() {
    if own_folder("copy_image_app::tests::files_copied_survive_the_image") {
        return;
    }
    let mut h = grid("copy-image-files", &["a.png", "b.png"]);
    h.frame(vec![Event::Copy]);
    let a = h.app.files()[0].path.clone();
    assert_eq!(copied(&h), std::slice::from_ref(&a));
    view(&mut h, "b.png");
    copy_image(&mut h);
    back_to_grid(&mut h);
    assert_eq!(copied(&h), [a], "the copy of files ended");
    h.frame(vec![black()]);
    assert!(h.app.paste_ask.is_some() || h.app.transfer.is_some(), "Ctrl+V did not paste the files");
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && a.files().len() == 3, "a.png pasted beside itself");
}

/// Piero, 9/12, (b): the same with a cut, pasted with Paste into another folder: moved, not copied.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn files_cut_survive_the_image() {
    if own_folder("copy_image_app::tests::files_cut_survive_the_image") {
        return;
    }
    let dir = folder("copy-image-cut", &["a.png", "b.png"]);
    let to = folder("copy-image-cut-to", &[]);
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2, "the files listed");
    (h.app.cursor, h.app.selected, h.app.focus) = (true, index(&h, "a.png"), crate::Focus::Grid);
    h.frame(vec![Event::Cut]);
    assert!(h.app.clip.as_ref().is_some_and(|c| c.cut), "Ctrl+X did not cut");
    view(&mut h, "b.png");
    copy_image(&mut h);
    back_to_grid(&mut h);
    // The folder beside, by its address in the source, as Paste into this folder gives it.
    let sub = h.app.dir.replace("copy-image-cut/", "copy-image-cut-to/");
    let ctx = h.ctx.clone();
    h.app.ask_paste(&ctx, Some(sub));
    h.frame(vec![black()]);
    assert!(h.app.paste_ask.is_some() || h.app.transfer.is_some(), "Paste did not move the files");
    h.until(|_| to.join("a.png").exists() && !dir.join("a.png").exists(), "a.png moved beside");
    assert!(h.app.clip.is_none(), "the cut is over once moved");
}

/// #430, C1: Paste into this folder after the viewer's Ctrl + C of a large photo, with the clipboard
/// read back by eframe on the window's thread for two seconds before the paste arrives: the files
/// go into that folder, not into the folder open (doubles "a (2).png" there before).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn paste_into_a_folder_after_a_slow_read() {
    if own_folder("copy_image_app::tests::paste_into_a_folder_after_a_slow_read") {
        return;
    }
    let dir = folder("copy-image-slow", &["a.png", "b.png"]);
    let to = folder("copy-image-slow-to", &[]);
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2, "the files listed");
    (h.app.cursor, h.app.selected, h.app.focus) = (true, index(&h, "a.png"), crate::Focus::Grid);
    h.frame(vec![Event::Copy]);
    view(&mut h, "b.png");
    copy_image(&mut h);
    back_to_grid(&mut h);
    let sub = h.app.dir.replace("copy-image-slow/", "copy-image-slow-to/");
    let ctx = h.ctx.clone();
    h.app.ask_paste(&ctx, Some(sub));
    // The read back took two seconds.
    let slow = std::time::Duration::from_secs(2);
    if let Some((_, at)) = &mut h.app.paste_to {
        *at = at.checked_sub(slow).expect("an instant two seconds ago");
    }
    h.frame(vec![black()]);
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && to.join("a.png").exists(), "a.png pasted into the folder asked");
    assert!(!dir.join("a (2).png").exists(), "pasted into the folder open too");
}

/// #430, C2-C3: the viewer's image still on the clipboard, known without reading it: Edit > Paste
/// pastes the files copied without asking for the clipboard, so no image is read back and decoded
/// on the window's thread (the window stopped; on Linux over ~134 MP arboard gave nothing and the
/// paste did nothing). Taking a file out of the copy does not read it either. Once another copy
/// has taken its place, the clipboard is read as before.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn files_pasted_without_reading_the_image_back() {
    if own_folder("copy_image_app::tests::files_pasted_without_reading_the_image_back") {
        return;
    }
    let mut h = grid("copy-image-held", &["a.png", "b.png"]);
    let asked = |h: &Harness| h.commands.contains(&egui::ViewportCommand::RequestPaste);
    h.app.select_all();
    h.frame(vec![Event::Copy]);
    let a = h.app.files()[index(&h, "a.png")].path.clone();
    view(&mut h, "b.png");
    copy_image(&mut h);
    back_to_grid(&mut h);
    h.app.copy_image.still = || true;
    h.app.act = Some(Act::TakeOut(a));
    h.frame(Vec::new());
    assert!(!asked(&h), "the clipboard read to take a file out");
    assert_eq!(copied(&h).len(), 1, "a.png still in the copy");
    // Another copy on the clipboard: read, as before (it gives nothing here: nothing pasted).
    h.app.copy_image.still = || false;
    h.app.act = Some(Act::Paste(None));
    h.frame(Vec::new());
    assert!(asked(&h), "the clipboard not read with another copy there");
    h.app.copy_image.still = || true;
    h.app.act = Some(Act::Paste(None));
    h.frame(Vec::new());
    assert!(!asked(&h), "the clipboard read to paste");
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && a.files().len() == 3, "b.png pasted beside itself");
}

/// Piero, 9/12, (c): something copied in another program since (text, or an image not ours): the
/// copy of files ends as before, marks and all, and Ctrl + V pastes nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn another_programs_copy_still_ends_the_files() {
    if own_folder("copy_image_app::tests::another_programs_copy_still_ends_the_files") {
        return;
    }
    let mut h = grid("copy-image-other", &["a.png", "b.png"]);
    let other = Event::PasteImage(Arc::new(ColorImage::filled([8, 6], egui::Color32::RED)));
    for from_other in [other, Event::Paste("text from another program".into())] {
        h.frame(vec![Event::Copy]);
        assert_eq!(copied(&h).len(), 1);
        view(&mut h, "b.png");
        copy_image(&mut h);
        back_to_grid(&mut h);
        h.frame(vec![from_other.clone()]);
        assert!(h.app.clip.is_none(), "the copy of files stayed after {from_other:?}");
        assert!(h.app.paste_ask.is_none() && h.app.transfer.is_none(), "pasted after {from_other:?}");
        h.app.selected = 0;
    }
}

/// a.png copied, or cut, in the grid of a folder of its own; then b.png open in the viewer. The
/// two folders, that one and an empty one beside it (`ctrl_v_beside`).
fn files_then_viewer(name: &str, cut: bool) -> (Harness, std::path::PathBuf, std::path::PathBuf) {
    let dir = folder(name, &["a.png", "b.png"]);
    let to = folder(&format!("{name}-to"), &[]);
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2, "the files listed");
    (h.app.cursor, h.app.selected, h.app.focus) = (true, index(&h, "a.png"), crate::Focus::Grid);
    h.frame(vec![if cut { Event::Cut } else { Event::Copy }]);
    assert_eq!(copied(&h).len(), 1, "nothing copied or cut");
    view(&mut h, "b.png");
    (h, dir, to)
}

/// The clipboard of `h` gives `what`; how many times it was read.
fn clipboard(h: &mut Harness, what: Option<Event>) -> std::rc::Rc<std::cell::Cell<usize>> {
    let reads = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = reads.clone();
    h.app.copy_image.clipboard = Box::new(move |_| {
        seen.set(seen.get() + 1);
        what.clone()
    });
    reads
}

/// Back to the grid, into the empty folder beside, and Ctrl + V there.
fn ctrl_v_beside(h: &mut Harness) {
    back_to_grid(h);
    let to = format!("{}-to/", h.app.dir.trim_end_matches('/'));
    h.app.set_dir(to.clone());
    h.until(|a| a.dir == to && matches!(a.listings.get(&to), Some(Ok(l)) if l.files.is_empty()), "the empty folder open");
    h.frame(vec![Event::Key { key: Key::V, physical_key: Some(Key::V), pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }]);
}

/// D242: files copied or cut, then something copied in another program (text, or an image), then
/// the viewer's image: the files are over at once, and Ctrl + V, which finds our image and does not
/// read it, neither pastes nor moves them.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn files_end_when_the_image_takes_the_place_of_another_programs_copy() {
    if own_folder("copy_image_app::tests::files_end_when_the_image_takes_the_place_of_another_programs_copy") {
        return;
    }
    let red = Event::PasteImage(Arc::new(ColorImage::filled([8, 6], egui::Color32::RED)));
    let mut kept = Vec::new();
    for cut in [false, true] {
        for (what, other) in [("text", Event::Paste("text from another program".into())), ("image", red.clone())] {
            let (mut h, dir, to) = files_then_viewer(&format!("copy-image-ends-{what}-{cut}"), cut);
            clipboard(&mut h, Some(other));
            copy_image(&mut h);
            let marked = h.app.clip.is_some();
            h.app.copy_image.still = || true;
            ctrl_v_beside(&mut h);
            let started = h.app.paste_ask.is_some() || h.app.transfer.is_some();
            h.until(|a| a.paste_ask.is_none() && a.transfer.is_none(), "the paste, if any, over");
            let (there, here) = (to.join("a.png").exists(), dir.join("a.png").exists());
            if marked || started || there || !here {
                kept.push(format!("{what}, cut {cut}: marked {marked}, paste started {started}, in the other folder {there}, in its own {here}"));
            }
        }
    }
    assert!(kept.is_empty(), "the old files still there to paste:\n{}", kept.join("\n"));
}

/// D242 leaves #430 as it is: with the text of our own copy on the clipboard, nothing on it, or an
/// image of ours (known without reading it, or by its fingerprint through X11), the files copied or
/// cut survive the viewer's image, and Ctrl + V pastes or moves them.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn files_stay_when_the_clipboard_is_ours_or_empty() {
    if own_folder("copy_image_app::tests::files_stay_when_the_clipboard_is_ours_or_empty") {
        return;
    }
    for cut in [false, true] {
        for case in ["our-text", "empty", "held", "x11"] {
            let (mut h, dir, to) = files_then_viewer(&format!("copy-image-stays-{case}-{cut}"), cut);
            let ours = matches!(case, "held" | "x11");
            if ours {
                // An image copied before this one.
                copy_image(&mut h);
            }
            let what = match case {
                "our-text" => Some(Event::Paste(h.app.clip.as_ref().map(|c| c.text.clone()).expect("the text of the copy"))),
                "empty" => None,
                _ => Some(black()),
            };
            if case == "held" {
                h.app.copy_image.still = || true;
            }
            let reads = clipboard(&mut h, what);
            copy_image(&mut h);
            assert_eq!(reads.get(), usize::from(case != "held"), "{case}, cut {cut}: times read");
            assert_eq!(copied(&h).len(), 1, "{case}, cut {cut}: the files forgotten");
            // Now our image is there: known without reading it, or read back (X11).
            if case != "x11" {
                h.app.copy_image.still = || true;
            }
            ctrl_v_beside(&mut h);
            h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && to.join("a.png").exists(), "a.png in the other folder");
            h.until(|_| dir.join("a.png").exists() != cut, "a.png moved after a cut, left after a copy");
        }
    }
}

/// D237, D242: Ctrl + C again while an image is still going on the clipboard (Windows) does not
/// read it, and the files copied stay.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn clipboard_not_read_while_an_image_goes_on_it() {
    if own_folder("copy_image_app::tests::clipboard_not_read_while_an_image_goes_on_it") {
        return;
    }
    let (mut h, ..) = files_then_viewer("copy-image-busy", false);
    let reads = clipboard(&mut h, Some(Event::Paste("text from another program".into())));
    h.app.copy_image.alone = true;
    h.app.copy_image.set_busy(true);
    h.frame(vec![Event::Copy]);
    h.app.forget_clip_before_image();
    assert_eq!((reads.get(), copied(&h).len()), (0, 1), "times read, files copied");
}

/// D237: the image did not go on the clipboard, left empty: the files copied before it, still
/// promised by the status bar, are pasted by Ctrl + V. Once another program copies something, that
/// is read and the files are over, as always.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn files_paste_after_an_image_not_copied() {
    use crate::copy_image::{Copied, Failure};
    if own_folder("copy_image_app::tests::files_paste_after_an_image_not_copied") {
        return;
    }
    let mut h = grid("copy-image-failed", &["a.png", "b.png"]);
    let ctrl_v = || vec![Event::Key { key: Key::V, physical_key: Some(Key::V), pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }];
    let failed = |h: &mut Harness| {
        h.frame(vec![Event::Copy]);
        assert_eq!(copied(h).len(), 1);
        h.app.copy_image.set_busy(true);
        let ctx = h.ctx.clone();
        h.app.on_image_copied(&ctx, Copied::Not(Failure::Failed("made up".into())));
        assert!(h.app.error.is_some() && h.app.copy_image.own.is_none(), "said, and no image of ours");
    };
    failed(&mut h);
    h.app.copy_image.still = || true;
    h.frame(ctrl_v());
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && a.files().len() == 3, "a.png pasted beside itself");
    failed(&mut h);
    h.app.copy_image.still = || false;
    h.app.copy_image.clipboard = Box::new(|_| Some(Event::Paste("text from another program".into())));
    h.frame(ctrl_v());
    assert!(h.app.clip.is_none() && h.app.paste_ask.is_none() && h.app.transfer.is_none(), "the old files pasted, or promised still");
}

/// On a sound Ctrl + C does nothing and the entry is greyed out, with why (Piero, 9/12, question 2).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nothing_copied_of_a_sound() {
    if own_folder("copy_image_app::tests::nothing_copied_of_a_sound") {
        return;
    }
    let mut h = grid("copy-image-sound", &["a.png", "s.mp3"]);
    let i = index(&h, "s.mp3");
    h.app.activate(i);
    h.until(|a| a.viewing == Some(i), "the sound open");
    assert_eq!(h.app.copy_image_off(), Some(h.app.i18n.t("off-copy-image-audio")));
    assert_eq!(h.app.copy_image_label(), h.app.i18n.t("menu-copy-image"));
    h.frame(vec![Event::Copy]);
    h.frame(Vec::new());
    assert!(h.app.clip.is_none() && !h.app.copy_image.busy, "Ctrl+C did something on a sound");
    // In the grid the entry is off: only in the viewer.
    back_to_grid(&mut h);
    assert_eq!(h.app.copy_image_off(), Some(h.app.i18n.t("off-not-viewer")));
}

/// The entries of Edit: in the viewer Copy image with Ctrl + C and Copy file without a key; in the
/// grid Copy with Ctrl + C, as before.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn edit_entries_in_the_viewer_and_the_grid() {
    if own_folder("copy_image_app::tests::edit_entries_in_the_viewer_and_the_grid") {
        return;
    }
    let mut h = grid("copy-image-menu", &["a.png", "b.png"]);
    let t = |h: &Harness, id: &str| h.app.i18n.t(id);
    let entries = |h: &Harness| h.app.copy_entries().into_iter().map(|(label, key, _, act)| (label, key, format!("{act:?}"))).collect::<Vec<_>>();
    assert_eq!(entries(&h), [(t(&h, "menu-copy"), t(&h, "key-copy"), "Copy(None)".to_string())]);
    view(&mut h, "b.png");
    assert_eq!(entries(&h), [(t(&h, "menu-copy-image"), t(&h, "key-copy"), "CopyImage".to_string()), (t(&h, "menu-copy-file"), String::new(), "Copy(None)".to_string())]);
    // The right-click menu of the viewer has the same two.
    let menu: Vec<(String, String)> = h.app.viewer_menu(false).into_iter().flatten().map(|(l, k, _)| (l, k)).collect();
    assert!(menu.contains(&(t(&h, "menu-copy-image"), t(&h, "key-copy"))) && menu.contains(&(t(&h, "menu-copy-file"), String::new())), "{menu:?}");
    assert!(!menu.contains(&(t(&h, "menu-copy"), t(&h, "key-copy"))), "the old Copy still there: {menu:?}");
}

/// #439: Ctrl + C on a page of a TIFF copies that page, as large as it is in the file (the viewer's
/// picture is no larger than a texture), turned as shown; also right after the page was turned
/// over, while it is still being read.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_c_on_a_page_copies_that_page() {
    use crate::frames::pages::tests::tiff_pages;
    if own_folder("copy_image_app::tests::ctrl_c_on_a_page_copies_that_page") {
        return;
    }
    let sizes = [(30, 20, 10), (9000, 4, 60), (40, 10, 110)];
    let dir = folder("copy-image-page", &[]);
    std::fs::write(dir.join("a.tif"), tiff_pages(&sizes)).unwrap();
    let mut h = Harness::new(&dir);
    view(&mut h, "a.tif");
    h.until(|a| a.frames.read.len() == 1, "the pages");
    h.frame(Vec::new());
    let turn = crate::transform::Turn::default().then(crate::transform::Op::Cw);
    for (n, &(w, height, grey)) in sizes.iter().enumerate() {
        if n > 0 {
            h.key(Key::PageDown);
        }
        let (mut size, mut of) = ((w, height), crate::transform::Turn::default());
        if n == 2 {
            (h.app.turn, size, of) = (turn, (height, w), turn);
        }
        copy_image(&mut h);
        let want = image::RgbaImage::from_pixel(size.0, size.1, image::Rgba([grey, grey, grey, 255]));
        assert_eq!(h.app.copy_image.own, Some(crate::copy_image::fingerprint_rgba(&want)), "page {}, {of:?}", n + 1);
        h.app.status.status_note = None;
        h.app.turn = Default::default();
    }
}
