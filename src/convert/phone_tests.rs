//! Save as… of a photo of a phone (TELRIC, 26/12) unplugged and plugged in again before Save, or not
//! back: the page stays open, with the session of when the place was left, dead for ever by then. The
//! phone is `mtp::unplugged`'s; the pictures and their names are made up.

use super::*;
use crate::audit_family_1::{Harness, own_folder};
use crate::mtp::unplugged::Plugged;
use crate::source::Store;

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
