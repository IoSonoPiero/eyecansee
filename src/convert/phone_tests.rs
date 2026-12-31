//! Save as… of a photo of a phone (TELRIC, 26/12) unplugged and plugged in again before Save, or not
//! back: the page stays open, with the session of when the place was left, dead for ever by then. The
//! phone is `mtp::unplugged`'s; the pictures and their names are made up.

use super::*;
use crate::audit_family_1::{Harness, own_folder};
use crate::batch::pages::tests::{broken, tiff};
use crate::mtp::unplugged::{HELD, Plugged, said_out_of_the_grid};
use crate::source::Store;
use crate::tiff_file::rewrite;

fn picture() -> Vec<u8> {
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(40, 30).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    png
}

/// The page of Save as… on `name`, alone on a phone, its new file made in `format`, and the phone
/// lost: the grid is on the home folder. With the session of when the page opened.
fn made_and_lost(what: &str, (name, bytes): (&str, Vec<u8>), format: Format) -> (Plugged, Harness, Store) {
    let phone = Plugged::new(what, &[(&format!("DCIM/{name}"), bytes)]);
    let mut h = Harness::open(&format!("{}{}", phone.base(), phone.path("DCIM/")));
    h.app.open_convert(Some(h.app.files()[0].path.clone()));
    h.until(|a| a.convert.as_ref().is_some_and(|w| w.read().is_some()), "the picture read");
    h.app.convert.as_mut().unwrap().choose(format);
    h.until(|a| a.convert.as_ref().is_some_and(Window::result_ready), "the new file made");
    let old = h.app.loader.as_ref().unwrap().store();
    phone.lost_in(&mut h);
    assert!(h.app.error.take().is_some(), "the phone lost, not said");
    assert!(h.app.convert.as_ref().is_some_and(|w| w.place.is_some()), "the page closed with the phone, or without its place");
    (phone, h, old)
}

/// Save pressed, until the page closes or says why not.
fn save(h: &mut Harness) {
    let mut w = h.app.convert.take().unwrap();
    let (dir, file) = h.app.convert_dest(&w);
    h.app.convert_save(&h.ctx.clone(), &mut w, &dir, &file);
    h.app.convert = Some(w);
    h.until(|a| a.convert.as_ref().is_none_or(|w| w.error_shown().is_some()), "saved, or not");
}

/// Not back: said in the page as a phone unplugged, the page open with its new file, nothing on the
/// phone. Back: the same Save writes the new file there, whole, beside the original.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_new_file_after_the_phone_came_back() {
    if own_folder("convert::phone_tests::a_new_file_after_the_phone_came_back") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, mut h, old) = made_and_lost("save-as", ("a.png", picture()), Format::Jpeg);
    save(&mut h);
    let w = h.app.convert.as_ref().unwrap();
    assert!(w.error_shown().unwrap().contains(&h.app.i18n.t("error-phone-disconnected")), "{:?}", w.error_shown());
    assert!(w.result_ready(), "the new file lost");
    assert_eq!(phone.names("DCIM"), ["a.png"]);

    phone.back_in(&mut h, &old);
    h.app.convert.as_mut().unwrap().error = None;
    save(&mut h);
    assert!(h.app.convert.is_none(), "{:?}", h.app.convert.as_ref().and_then(Window::error_shown));
    assert_eq!(phone.names("DCIM"), ["a.jpg", "a.png"]);
    assert_eq!(image::open(phone.file("DCIM/a.jpg")).unwrap().to_rgb8().dimensions(), (40, 30));
    assert!(std::fs::read(phone.file("DCIM/a.png")).unwrap() == picture(), "the original changed");
}

/// A TIFF of three pages, made up.
fn scan() -> Vec<u8> {
    tiff(&[(40, 10), (60, 20), (80, 30)])
}

/// `made_and_lost` of `scan`, with the box of all its pages, ticked, before and after.
fn scan_and_lost(what: &str) -> (Plugged, Harness, Store) {
    let (phone, mut h, old) = made_and_lost(what, ("scan.tif", scan()), Format::Tiff);
    h.keep_painted = true;
    h.frame(Vec::new());
    let w = h.app.convert.as_ref().unwrap();
    assert!(w.all_pages && h.app.convert_page_count(w) == Some(3), "the count of the pages gone with the phone");
    let label = h.app.i18n.t_args("convert-all-pages", &[("total", "3")]);
    assert!(h.painted.iter().any(|(t, _)| t.trim() == label), "the box gone with the phone");
    (phone, h, old)
}

/// D430: the box of all the pages of a TIFF stays as it was once the phone is lost. Not back, the Save
/// writes nothing and says that the phone is unplugged, never the page shown alone; back, all the pages
/// are in the new file, or the one shown with the box off.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn all_the_pages_after_the_phone_came_back() {
    if own_folder("convert::phone_tests::all_the_pages_after_the_phone_came_back") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, mut h, old) = scan_and_lost("save-as-pages");
    save(&mut h);
    let w = h.app.convert.as_ref().unwrap();
    assert!(w.error_shown().unwrap().contains(&h.app.i18n.t("error-phone-disconnected")), "{:?}", w.error_shown());
    assert!(w.all_pages && w.result_ready());
    assert_eq!(phone.names("DCIM"), ["scan.tif"]);

    phone.back_in(&mut h, &old);
    h.app.convert.as_mut().unwrap().error = None;
    save(&mut h);
    assert!(h.app.convert.is_none(), "{:?}", h.app.convert.as_ref().and_then(Window::error_shown));
    assert_eq!(phone.names("DCIM"), ["scan (2).tif", "scan.tif"]);
    assert_eq!(rewrite::whole(&std::fs::read(phone.file("DCIM/scan (2).tif")).unwrap()), Ok(3));
    assert!(std::fs::read(phone.file("DCIM/scan.tif")).unwrap() == scan(), "the original changed");
    drop((h, phone));

    let (phone, mut h, old) = scan_and_lost("save-as-page");
    phone.back_in(&mut h, &old);
    h.app.convert.as_mut().unwrap().all_pages = false;
    save(&mut h);
    assert_eq!(rewrite::whole(&std::fs::read(phone.file("DCIM/scan (2).tif")).unwrap()), Ok(1));
}

/// Back with a file of fewer pages under the same name, or with a page that cannot be read: nothing is
/// written, and it is said.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn never_fewer_pages_than_asked() {
    if own_folder("convert::phone_tests::never_fewer_pages_than_asked") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let fewer = (tiff(&[(40, 10), (60, 20)]), crate::save_back::pages::changed(true), "scan.tif");
    let unread = (broken(scan(), 2), pages::PAGE_FAILED, "3");
    for (what, (now, id, detail)) in [("fewer", fewer), ("unread", unread)] {
        let (phone, mut h, old) = scan_and_lost(&format!("save-as-{what}"));
        std::fs::write(phone.file("DCIM/scan.tif"), &now).unwrap();
        phone.back_in(&mut h, &old);
        save(&mut h);
        let w = h.app.convert.as_ref().expect("the page closed: something was saved");
        assert_eq!(w.error_shown(), Some(h.app.i18n.error(id, detail).as_str()), "{what}");
        assert_eq!(phone.names("DCIM"), ["scan.tif"], "{what}");
        assert!(std::fs::read(phone.file("DCIM/scan.tif")).unwrap() == now, "{what}: the file there touched");
    }
}

/// Back and held by another program, by KDE, or not opened directly: Save says to open the phone and try
/// again, not the F5 or the button of the grid (D433), also with all the pages of a TIFF; nothing is
/// written.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_new_file_with_the_phone_held_by_another_program() {
    if own_folder("convert::phone_tests::a_new_file_with_the_phone_held_by_another_program") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, mut h, old) = scan_and_lost("save-as-held");
    phone.back_in(&mut h, &old);
    for all in [true, false] {
        for id in HELD {
            phone.shut(id);
            let w = h.app.convert.as_mut().unwrap();
            (w.all_pages, w.error) = (all, None);
            save(&mut h);
            said_out_of_the_grid(&h.app.i18n, id, h.app.convert.as_ref().and_then(Window::error_shown).unwrap_or_default());
            assert_eq!(phone.names("DCIM"), ["scan.tif"], "{id}, all the pages {all}");
        }
    }
}
