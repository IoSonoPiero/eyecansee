//! By hand, on Windows: the image copied in the viewer and Ctrl + V on the real clipboard (D237).
//! It writes over what is copied there: only in a VM, in its session on the screen
//! (`tools/ignored-tests.md`), never on a computer in use.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use image::{DynamicImage, RgbaImage};
use windows_sys::Win32::System::DataExchange::CountClipboardFormats;

use super::*;
use crate::audit_family_1::{Harness, folder, own_folder_phases, phase};
use crate::transform::Turn;

const CTRL_V: Event = Event::Key { key: Key::V, physical_key: Some(Key::V), pressed: true, repeat: false, modifiers: Modifiers::COMMAND };

/// The side of the made-up photo: its PNG takes seconds, as the 14000 × 10000 one of D237.
const SIDE: u32 = 9000;

/// Made up: no two pixels near each other alike, so its PNG takes its time.
fn photo() -> DynamicImage {
    let mut n = 1u32;
    DynamicImage::ImageRgba8(RgbaImage::from_fn(SIDE, SIDE, |_, _| {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let [_, r, g, b] = n.to_le_bytes();
        image::Rgba([r, g, b, 255])
    }))
}

fn formats() -> i32 {
    // SAFETY: no arguments; it only counts, the clipboard not opened.
    unsafe { CountClipboardFormats() }
}

/// `text` on the clipboard, as eframe or another program puts it: tried again while one of the
/// system's own readers of the clipboard has it open.
fn put_text(text: &str) {
    let wait = Instant::now();
    loop {
        match arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
            Ok(()) => return,
            Err(e) => assert!(wait.elapsed() < Duration::from_secs(5), "no text on the clipboard: {e}"),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The grid on two files, the app on the real clipboard, both to read it and to put the image.
fn grid(name: &str) -> Harness {
    crate::copy_image::REAL.store(true, Ordering::SeqCst);
    let mut h = Harness::new(&folder(name, &["a.png", "b.png"]));
    // SAFETY: no display on Windows.
    let mut clipboard = unsafe { Clipboard::new(None) };
    h.app.copy_image.clipboard = Box::new(move |image| read(&mut clipboard, image));
    assert!(h.app.copy_image.alone, "the default on Windows");
    h
}

/// Ctrl + C on a.png in the grid, its path on the clipboard as eframe puts it.
fn copy_a_file(h: &mut Harness) {
    (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
    h.app.marked.clear();
    h.frame(vec![Event::Copy]);
    let text = h.copied.clone().expect("Ctrl + C copied no file");
    put_text(&text);
    assert!(formats() > 0, "the path of the file not on the clipboard");
}

/// The photo on its way to the clipboard, as after Ctrl + C in the viewer, up to where its thread
/// has emptied the clipboard and makes the PNG.
fn photo_going(h: &mut Harness) {
    let ctx = h.ctx.clone();
    h.app.error = None;
    h.app.copy_image.set_busy(true);
    h.app.copy_in_background(&ctx, photo(), Turn::default());
    let wait = Instant::now();
    while formats() > 0 {
        assert!(wait.elapsed() < Duration::from_secs(30), "the clipboard never emptied for the photo");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(h.app.clipboard_taken(), "no copy under way");
}

fn pasted(h: &mut Harness, files: usize) {
    h.until(|a| a.paste_ask.is_none() && a.transfer.is_none() && a.files().len() == files, "a.png pasted beside itself");
}

/// D237 on the real clipboard, in two phases, each a program of its own (what each one saw is
/// printed): `going`, Ctrl + V during the copy; `broken`, the defect itself and what is left after it.
#[test]
#[ignore = "the real clipboard of Windows, in a VM"]
fn ctrl_v_while_the_photo_is_copied_live() {
    if own_folder_phases("clip_keys::live::ctrl_v_while_the_photo_is_copied_live", &[], &["going", "broken"]) {
        return;
    }
    if phase() == "going" { going() } else { broken() }
}

/// Ctrl + V while the photo goes on the clipboard: the files are pasted, and the photo is copied.
fn going() {
    let mut h = grid("clip-live-going");
    copy_a_file(&mut h);
    photo_going(&mut h);
    h.frame(vec![CTRL_V]);
    // Still empty after the key: the PNG was not there yet, so the key came during the copy.
    assert_eq!(formats(), 0, "the photo copied before Ctrl + V: a larger one is needed");
    pasted(&mut h, 3);
    println!("D237: Ctrl + V during the copy: a.png pasted, error {:?}", h.app.error);
    h.until_within(60, |a| !a.clipboard_taken(), "the copy of the photo over");
    println!("D237: the photo: own {:?}, error {:?}, formats on the clipboard {}", h.app.copy_image.own, h.app.error, formats());
    assert!(h.app.copy_image.own.is_some() && h.app.error.is_none(), "the photo not copied: {:?}", h.app.error);
    assert!(h.app.own_image_held() && formats() > 0, "the photo not on the clipboard");
}

/// The defect itself, made by hand: the clipboard read while the photo goes on it breaks that
/// copy and leaves the clipboard empty. The files copied before are still pasted then; after
/// another program copied something they are not, and the status bar no longer promises them.
fn broken() {
    let mut h = grid("clip-live-broken");
    let broke = |h: &mut Harness| {
        copy_a_file(h);
        photo_going(h);
        let read = (h.app.copy_image.clipboard)(true);
        assert!(read.is_none(), "the photo copied before the read: a larger one is needed");
        h.until_within(60, |a| !a.clipboard_taken(), "the copy of the photo over");
        println!("D237: the clipboard read during the copy: error {:?}, formats on the clipboard {}", h.app.error, formats());
        assert!(h.app.error.is_some(), "the read did not break the copy: the race of D237 is not there");
    };
    broke(&mut h);
    assert!(formats() == 0 && h.app.own_image_held(), "the clipboard left empty, and known to be");
    h.frame(vec![CTRL_V]);
    pasted(&mut h, 3);
    println!("D237: Ctrl + V after the broken copy: a.png pasted");
    broke(&mut h);
    put_text("made up, as copied in another program");
    assert!(!h.app.own_image_held(), "another program's text not noticed");
    h.frame(vec![CTRL_V]);
    assert!(h.app.clip.is_none() && h.app.paste_ask.is_none() && h.app.transfer.is_none(), "the old files pasted, or promised still");
    println!("D237: after another program's copy: nothing pasted, the copy of files over");
}
