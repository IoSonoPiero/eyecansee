//! The editor open on a photo of a phone (TELRIC, 26/12) unplugged and plugged in again before the
//! save, or not back: the page held the session of when it opened, dead for ever by then. The phone is
//! `mtp::unplugged`'s; the photo and its name are made up.

use super::Tool;
use super::changed_tests::{ask, confirm};
use super::defects::{editor, red_cover};
use crate::audit_family_1::{Harness, own_folder};
use crate::mtp::unplugged::{HELD, Plugged, pull, said_out_of_the_grid};
use crate::source::Store;

fn photo() -> Vec<u8> {
    let mut png = Vec::new();
    let grey = image::RgbImage::from_pixel(400, 300, image::Rgb([250; 3]));
    image::DynamicImage::ImageRgb8(grey).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png
}

/// `photo` on a phone, open in the editor with a box drawn on it, and the phone lost: the grid is on
/// the home folder. With the session of when the page opened. `over`: the main save overwrites.
fn edited_and_lost(what: &str, over: bool) -> (Plugged, Harness, Store) {
    let phone = Plugged::new(what, &[("DCIM/a.png", photo())]);
    let mut h = Harness::open(&format!("{}{}", phone.base(), phone.path("DCIM/")));
    h.app.settings.edit_main_overwrite = over;
    editor(&mut h, "a.png", Tool::Select);
    red_cover(&mut h);
    h.frame(Vec::new());
    let old = h.app.editor.as_ref().unwrap().place.as_ref().unwrap().store.clone();
    phone.lost_in(&mut h);
    assert!(h.app.error.take().is_some(), "the phone lost, not said");
    assert!(h.app.editor.is_some(), "the page closed with the phone");
    (phone, h, old)
}

/// The photo with the box, whole.
#[track_caller]
fn the_work(phone: &Plugged, file: &str) {
    let made = image::open(phone.file(file)).unwrap().to_rgb8();
    assert_eq!(made.dimensions(), (400, 300));
    assert!(made.get_pixel(5, 5)[0] > 230 && made.get_pixel(200, 150)[1] < 60, "{file}: not the work");
}

/// Every file of the phone with the bytes of the photo opened.
fn originals(phone: &Plugged) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![phone.file("")];
    while let Some(folder) = folders.pop() {
        for e in std::fs::read_dir(folder).unwrap().flatten() {
            match e.path().is_dir() {
                true => folders.push(e.path()),
                false if std::fs::read(e.path()).unwrap() == photo() => found.push(e.path().strip_prefix(phone.file("")).unwrap().to_string_lossy().into_owned()),
                false => {}
            }
        }
    }
    found
}

/// Save copy: the copy is on the phone, whole, the original as it was. Overwrite: the work in its
/// place, the original in the trash folder of the phone.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_after_the_phone_came_back() {
    if own_folder("edit_page::phone_tests::a_save_after_the_phone_came_back") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for over in [false, true] {
        let (phone, mut h, old) = edited_and_lost(if over { "edit-over" } else { "edit-copy" }, over);
        phone.back_in(&mut h, &old);
        ask(&mut h);
        confirm(&mut h);
        assert!(h.app.error.is_none() && h.app.kept.is_empty(), "over {over}: {:?}", h.app.error);
        if over {
            the_work(&phone, "DCIM/a.png");
            let there = originals(&phone);
            assert!(there.len() == 1 && there[0].contains(crate::source::TRASH_DIR), "the original not in the trash of the phone: {there:?}");
        } else {
            let copy = format!("a ({}).png", h.app.i18n.t("edit-copy-word"));
            assert_eq!(phone.names("DCIM"), [copy.as_str(), "a.png"]);
            the_work(&phone, &format!("DCIM/{copy}"));
            assert_eq!(originals(&phone), ["DCIM/a.png"]);
        }
    }
}

/// Not back: said as a phone unplugged, nothing written, the page open with its work; then back, the
/// same save goes. Out again with the question open: the work is kept on this computer, as ever.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_with_the_phone_not_back() {
    if own_folder("edit_page::phone_tests::a_save_with_the_phone_not_back") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for over in [false, true] {
        let (phone, mut h, old) = edited_and_lost(if over { "edit-gone-over" } else { "edit-gone" }, over);
        ask(&mut h);
        let unplugged = h.app.i18n.t("error-phone-disconnected");
        assert!(h.app.error.take().is_some_and(|e| e.contains(&unplugged)), "over {over}: not said");
        assert_eq!((phone.names("DCIM"), originals(&phone)), (vec!["a.png".to_string()], vec!["DCIM/a.png".to_string()]), "over {over}");
        assert!(h.app.editor.as_ref().is_some_and(|w| w.changed() && w.ready.is_none()), "over {over}: the work lost");

        phone.back_in(&mut h, &old);
        ask(&mut h);
        assert!(h.app.editor.as_ref().is_some_and(|w| w.ready.is_some()), "over {over}: {:?}", h.app.error);
        pull(&phone.serial);
        crate::mtp::Phone::forget(&phone.serial);
        confirm(&mut h);
        assert_eq!(h.app.kept.iter().map(|k| k.error.0).collect::<Vec<_>>(), [crate::mtp::DISCONNECTED], "over {over}");
        let kept = image::open(&h.app.kept[0].file).unwrap().to_rgb8();
        assert!(kept.dimensions() == (400, 300) && kept.get_pixel(200, 150)[1] < 60, "over {over}: not the work");
        assert_eq!((phone.names("DCIM"), originals(&phone)), (vec!["a.png".to_string()], vec!["DCIM/a.png".to_string()]), "over {over}: the phone touched");
    }
}

/// Back and held by another program, by KDE, or not opened directly: the save says to open the phone and
/// try again, not the F5 or the button of the grid (D433); nothing is written, and the work stays.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_save_with_the_phone_held_by_another_program() {
    if own_folder("edit_page::phone_tests::a_save_with_the_phone_held_by_another_program") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, mut h, old) = edited_and_lost("edit-held", false);
    phone.back_in(&mut h, &old);
    for id in HELD {
        phone.shut(id);
        ask(&mut h);
        said_out_of_the_grid(&h.app.i18n, id, &h.app.error.take().unwrap_or_default());
        assert_eq!((phone.names("DCIM"), originals(&phone)), (vec!["a.png".to_string()], vec!["DCIM/a.png".to_string()]), "{id}");
        assert!(h.app.editor.as_ref().is_some_and(|w| w.changed() && w.ready.is_none()), "{id}: the work lost");
    }
}
