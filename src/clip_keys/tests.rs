use std::cell::RefCell;
use std::rc::Rc;

use super::*;
use crate::actions::Act;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::menu::address_id;

const CTRL: Modifiers = Modifiers::COMMAND;

/// A key pressed and let go with `m` held, as eframe gives it now.
fn press(key: Key, m: Modifiers) -> [Event; 2] {
    [true, false].map(|pressed| Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: m })
}

/// A made-up clipboard in `h` that holds `what`; the list says of each time it is read whether an
/// image was wanted.
fn clipboard(h: &mut Harness, what: Option<Event>) -> Rc<RefCell<Vec<bool>>> {
    let reads = Rc::new(RefCell::new(Vec::new()));
    let seen = reads.clone();
    h.app.copy_image.clipboard = Box::new(move |image| {
        seen.borrow_mut().push(image);
        what.clone().filter(|e| image || !matches!(e, Event::PasteImage(_)))
    });
    reads
}

fn text(t: &str) -> Option<Event> {
    Some(Event::Paste(t.into()))
}

fn image(colour: egui::Color32) -> Event {
    Event::PasteImage(Arc::new(egui::ColorImage::filled([8, 6], colour)))
}

/// The grid on two files, the cursor on the first.
fn grid(name: &str) -> Harness {
    let mut h = Harness::new(&folder(name, &["a.png", "b.png"]));
    (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
    h.frame(Vec::new());
    h
}

/// The keys are those egui-winit had, on Linux and on Windows: nothing more, nothing less.
#[test]
fn the_keys_are_those_of_egui() {
    let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
    let (shift, ctrl_shift) = (Modifiers::SHIFT, Modifiers { shift: true, ..ctrl });
    let alt_gr = Modifiers { alt: true, ..ctrl };
    for windows in [false, true] {
        let on = |key, m| clip_key(key, m, windows);
        for (key, dedicated, what) in [(Key::C, Key::Copy, Clip::Copy), (Key::X, Key::Cut, Clip::Cut), (Key::V, Key::Paste, Clip::Paste)] {
            assert_eq!(on(key, ctrl), Some(what));
            assert_eq!(on(dedicated, Modifiers::NONE), Some(what));
            for m in [Modifiers::NONE, shift, ctrl_shift, alt_gr, Modifiers::ALT] {
                assert_eq!(on(key, m), None, "{key:?} with {m:?}");
            }
        }
        let only_there = |what| windows.then_some(what);
        assert_eq!(on(Key::Insert, ctrl), only_there(Clip::Copy));
        assert_eq!(on(Key::Insert, shift), only_there(Clip::Paste));
        assert_eq!(on(Key::Delete, shift), only_there(Clip::Cut));
        for key in [Key::Insert, Key::Delete] {
            assert_eq!(on(key, Modifiers::NONE), None);
        }
        assert_eq!(on(Key::Delete, ctrl), None);
    }
}

/// FLACLI: what egui's reader gives is the paste, and ours is not read; nor when arboard says there
/// is nothing (X11, KDE, Windows: as before). Only an empty text, no clipboard to read, asks ours,
/// for an image too when one is wanted.
#[test]
fn ours_is_read_after_the_systems() {
    let picture = || egui::ColorImage::filled([8, 6], egui::Color32::RED);
    let system = |text: Option<&str>, image, there: bool| system_first(text.map(String::from), image, || there.then(picture), |_| unreachable!("ours read too"));
    for image in [false, true] {
        assert_eq!(system(Some("a\r\nb"), image, true), text("a\nb"));
        assert_eq!(system(None, image, false), None);
    }
    assert_eq!(system(None, true, true), Some(Event::PasteImage(Arc::new(picture()))));
    assert_eq!(system(None, false, true), None);
    for image in [false, true] {
        let mut asked = None;
        let got = system_first(Some(String::new()), image, || unreachable!("no arboard to ask"), |i| {
            asked = Some(i);
            text("made up")
        });
        assert_eq!((got, asked), (text("made up"), Some(image)));
    }
}

/// FLACLI: where eframe has no clipboard to read, a paste from a menu is read by our reader at the
/// next frame, once, and eframe is not asked: Edit > Paste pastes the files, and with everything
/// taken out of the copy the clipboard is emptied.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_paste_from_a_menu_without_eframes_reader() {
    if own_folder("clip_keys::tests::a_paste_from_a_menu_without_eframes_reader") {
        return;
    }
    let mut h = grid("clip-keys-menu");
    let asked = |h: &Harness| h.commands.contains(&egui::ViewportCommand::RequestPaste);
    h.app.copy_image.blind = || true;
    h.frame(vec![Event::Copy]);
    let copied = h.app.clip.as_ref().map(|c| c.text.clone()).expect("a file copied");
    let reads = clipboard(&mut h, text(&copied));
    h.app.act = Some(Act::Paste(None));
    h.frame(Vec::new());
    assert!(!asked(&h), "eframe asked");
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && a.files().len() == 3, "a.png pasted beside itself");
    assert_eq!(*reads.borrow(), [true], "read once");
    // A copy pasted is over: another.
    h.frame(vec![Event::Copy]);
    let copied = h.app.clip.as_ref().map(|c| c.text.clone()).expect("a file copied again");
    let reads = clipboard(&mut h, text(&copied));
    h.app.act = Some(Act::TakeOutAll);
    h.frame(Vec::new());
    assert!(!asked(&h) && h.app.clip.is_none());
    h.frame(Vec::new());
    assert_eq!((h.copied.as_deref(), reads.borrow().len()), (Some(""), 1), "the clipboard emptied, times read");
    // With eframe's reader, eframe is asked and ours reads nothing.
    h.app.copy_image.blind = || false;
    h.frame(vec![Event::Copy]);
    h.app.act = Some(Act::Paste(None));
    h.frame(Vec::new());
    assert!(asked(&h), "eframe not asked");
    h.frame(Vec::new());
    assert_eq!(reads.borrow().len(), 1, "read here too");
}

/// C9-21: files copied, then an image in the viewer: Ctrl + V in the grid pastes the files at once,
/// the clipboard not read (egui-winit read the whole image back at the key; over ~134 MP it gave
/// nothing on Linux, and nothing was pasted). Once something else is there it is read, and the
/// copy goes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_v_does_not_read_the_viewers_image() {
    if own_folder("clip_keys::tests::ctrl_v_does_not_read_the_viewers_image") {
        return;
    }
    let mut h = grid("clip-keys-held");
    h.frame(press(Key::C, CTRL).to_vec());
    assert_eq!(h.app.clip.as_ref().map(|c| c.paths.len()), Some(1), "Ctrl + C copied no file");
    assert!(h.copied.as_ref().is_some_and(|t| t.ends_with("a.png")), "{:?}", h.copied);
    // The image over the limit: the clipboard would give nothing.
    let reads = clipboard(&mut h, None);
    (h.app.copy_image.own, h.app.copy_image.still) = (Some(1), || true);
    h.frame(press(Key::V, CTRL).to_vec());
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && a.files().len() == 3, "a.png pasted beside itself");
    assert!(reads.borrow().is_empty(), "the image read back");
    // In the viewer Ctrl + V pastes nothing, as before.
    h.frame(press(Key::C, CTRL).to_vec());
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0), "the picture shown");
    h.frame(press(Key::V, CTRL).to_vec());
    h.key(Key::Escape);
    h.until(|a| a.viewing.is_none(), "back to the grid");
    assert!(h.app.clip.is_some() && h.app.paste_ask.is_none() && h.app.transfer.is_none(), "pasted from the viewer");
    // Another program's image since.
    let reads = clipboard(&mut h, Some(image(egui::Color32::RED)));
    h.app.copy_image.still = || false;
    h.frame(press(Key::V, CTRL).to_vec());
    assert_eq!(*reads.borrow(), [true], "read once");
    assert!(h.app.clip.is_none() && h.app.paste_ask.is_none() && h.app.transfer.is_none(), "the copy of files stayed");
    // With no copy of files an image is nothing to the grid: only a text is asked for.
    h.frame(press(Key::V, CTRL).to_vec());
    assert_eq!(*reads.borrow(), [true, false], "an image read for nothing");
}

/// D237: files copied, then Ctrl + V (and Edit > Paste) while the image copied in the viewer is still
/// going on the clipboard: the files are pasted and the clipboard is not read, which on Windows
/// made the copy of the image fail and left the clipboard empty, so nothing was pasted then or
/// after. Taking a file out of the copy and Ctrl + V in a text field do not read it either. While
/// the picture is still read from its source, and on Linux, it is read as always.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_v_while_the_image_goes_on_the_clipboard() {
    if own_folder("clip_keys::tests::ctrl_v_while_the_image_goes_on_the_clipboard") {
        return;
    }
    let mut h = grid("clip-keys-taken");
    let asked = |h: &Harness| h.commands.contains(&egui::ViewportCommand::RequestPaste);
    h.app.select_all();
    h.frame(press(Key::C, CTRL).to_vec());
    let a = h.app.files()[0].path.clone();
    // arboard has emptied it already.
    let reads = clipboard(&mut h, None);
    h.app.copy_image.alone = true;
    h.app.copy_image.set_busy(true);
    h.app.act = Some(Act::TakeOut(a));
    h.frame(Vec::new());
    assert!(!asked(&h) && h.app.clip.as_ref().is_some_and(|c| c.paths.len() == 1), "a.png taken out without the clipboard");
    h.frame(press(Key::V, CTRL).to_vec());
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && a.files().len() == 3, "b.png pasted beside itself");
    assert!(reads.borrow().is_empty(), "read by Ctrl + V");
    // Edit > Paste, the toolbar's and the right-click menu's.
    h.frame(press(Key::C, CTRL).to_vec());
    h.app.act = Some(Act::Paste(None));
    h.frame(Vec::new());
    assert!(!asked(&h), "read by Paste");
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && a.files().len() > 3, "pasted by Paste");
    // The address bar gets nothing meanwhile; its text comes again once the image is copied, or
    // while the picture is still read from its source, or on Linux.
    let there = text("/made-up/");
    let reads = clipboard(&mut h, there);
    h.ctx.memory_mut(|m| m.request_focus(address_id()));
    h.frame(Vec::new());
    let ctrl_v = |h: &mut Harness| {
        h.app.address.clear();
        h.frame(press(Key::V, CTRL).to_vec());
        h.app.address.clone()
    };
    assert_eq!((ctrl_v(&mut h).as_str(), reads.borrow().len()), ("", 0));
    h.app.copy_image.set_asked(Some(1));
    assert_eq!((ctrl_v(&mut h).as_str(), reads.borrow().len()), ("/made-up/", 1), "the picture still read");
    h.app.copy_image.set_asked(None);
    h.app.copy_image.alone = false;
    assert_eq!((ctrl_v(&mut h).as_str(), reads.borrow().len()), ("/made-up/", 2), "on Linux");
}

/// The files copied and cut with the keys in the grid, pasted once with the text on the clipboard.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn files_copied_cut_and_pasted_once() {
    if own_folder("clip_keys::tests::files_copied_cut_and_pasted_once") {
        return;
    }
    let mut h = grid("clip-keys-files");
    h.frame(press(Key::X, CTRL).to_vec());
    assert!(h.app.clip.as_ref().is_some_and(|c| c.cut), "Ctrl + X cut nothing");
    h.frame(press(Key::C, CTRL).to_vec());
    assert!(h.app.clip.as_ref().is_some_and(|c| !c.cut), "Ctrl + C copied nothing");
    let there = h.app.clip.as_ref().map(|c| c.text.clone()).unwrap_or_default();
    let reads = clipboard(&mut h, text(&there));
    h.frame(press(Key::V, CTRL).to_vec());
    assert_eq!(reads.borrow().len(), 1);
    assert!(!h.commands.contains(&egui::ViewportCommand::RequestPaste), "read by eframe too");
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && a.files().len() == 3, "a.png pasted");
    for _ in 0..5 {
        h.frame(Vec::new());
    }
    assert_eq!(h.app.files().len(), 3, "pasted twice");
}

/// Audit 30/12 F30b.2: Ctrl + V held down in the grid pastes once.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_paste_held_down_pastes_once() {
    if own_folder("clip_keys::tests::a_paste_held_down_pastes_once") {
        return;
    }
    let mut h = grid("clip-keys-held");
    let before = h.app.files().len();
    h.frame(press(Key::C, CTRL).to_vec());
    let there = h.app.clip.as_ref().map(|c| c.text.clone()).unwrap_or_default();
    clipboard(&mut h, text(&there));
    let held = |repeat| Event::Key { key: Key::V, physical_key: Some(Key::V), pressed: true, repeat, modifiers: CTRL };
    h.frame(vec![held(false)]);
    for _ in 0..10 {
        h.frame(vec![held(true)]);
    }
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && a.files().len() == before + 1, "pasted");
    for _ in 0..10 {
        h.frame(vec![held(true)]);
    }
    assert!(h.app.paste_ask.is_none() && h.app.transfer.is_none() && h.app.files().len() == before + 1, "pasted again");
}

/// In a text field (the address bar, the name of a file) the keys are the field's: the text goes in
/// once, before what is typed after it in the same frame, is copied and cut, and the files are left
/// alone, also with the viewer's image on the clipboard.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn text_fields_keep_their_keys() {
    if own_folder("clip_keys::tests::text_fields_keep_their_keys") {
        return;
    }
    let mut h = grid("clip-keys-fields");
    h.ctx.memory_mut(|m| m.request_focus(address_id()));
    h.frame(Vec::new());
    let address = h.app.address.clone();
    h.frame(press(Key::A, CTRL).to_vec());
    h.frame(press(Key::C, CTRL).to_vec());
    assert_eq!(h.copied.as_deref(), Some(address.as_str()), "Ctrl + C in the address bar");
    clipboard(&mut h, text("/made-up/"));
    let mut events = press(Key::V, CTRL).to_vec();
    events.push(Event::Text("x".into()));
    h.frame(events);
    assert_eq!(h.app.address, "/made-up/x", "Ctrl + V, then x");
    h.frame(press(Key::A, CTRL).to_vec());
    h.frame(press(Key::X, CTRL).to_vec());
    assert_eq!((h.copied.as_deref(), h.app.address.as_str()), (Some("/made-up/x"), ""), "Ctrl + X in the address bar");
    assert!(h.app.clip.is_none(), "a file copied from the address bar");
    // The name of a file, with the viewer's image on the clipboard: nothing goes in, no file pasted.
    h.key(Key::Escape);
    h.blur();
    (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
    h.frame(press(Key::C, CTRL).to_vec());
    h.app.act = Some(Act::Rename(None));
    h.frame(Vec::new());
    h.frame(Vec::new());
    (h.app.copy_image.own, h.app.copy_image.still) = (Some(1), || true);
    h.frame(press(Key::V, CTRL).to_vec());
    let name = |h: &Harness| h.app.rename.as_ref().map(|r| r.0.clone());
    assert_eq!(name(&h).as_deref(), Some("a.png"));
    assert!(h.app.clip.is_some() && h.app.paste_ask.is_none() && h.app.transfer.is_none(), "files pasted from the field");
    h.app.copy_image.still = || false;
    h.frame(press(Key::A, CTRL).to_vec());
    h.frame(press(Key::V, CTRL).to_vec());
    assert_eq!(name(&h).as_deref(), Some("/made-up/"), "Ctrl + V in the name");
}

/// A password typed never goes on the clipboard, copied or cut; one is pasted into its field.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_password_is_not_copied() {
    if own_folder("clip_keys::tests::a_password_is_not_copied") {
        return;
    }
    let mut h = grid("clip-keys-password");
    h.ctx.enable_accesskit();
    // Made up.
    let form = crate::address::AddressForm { password: "not-a-real-one".into(), ..crate::address::AddressForm::new() };
    h.app.open_address = Some(form);
    h.frame(Vec::new());
    h.frame(Vec::new());
    let node = h.nodes().into_iter().find(|n| n.role() == egui::accesskit::Role::PasswordInput).expect("the field of the password");
    let b = node.bounds().expect("where it is");
    h.click(egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32));
    let password = |h: &Harness| h.app.open_address.as_ref().map(|f| f.password.clone()).unwrap_or_default();
    // Each key on the whole password chosen: a cut only takes it out of the field, as egui does.
    for (key, m, left) in [(Key::C, CTRL, "not-a-real-one"), (Key::Copy, Modifiers::NONE, "not-a-real-one"), (Key::X, CTRL, ""), (Key::Cut, Modifiers::NONE, "")] {
        if let Some(form) = &mut h.app.open_address {
            form.password = "not-a-real-one".into();
        }
        h.frame(press(Key::A, CTRL).to_vec());
        h.frame(press(key, m).to_vec());
        assert_eq!(h.copied, None, "{key:?} copied the password");
        assert_eq!(password(&h), left, "the field after {key:?}");
    }
    clipboard(&mut h, text("another-made-up"));
    h.frame(press(Key::V, CTRL).to_vec());
    assert_eq!(password(&h), "another-made-up");
    assert!(h.app.clip.is_none(), "a file copied from the form");
}
