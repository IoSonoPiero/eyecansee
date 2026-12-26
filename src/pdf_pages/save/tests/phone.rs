//! The pages of a PDF of a phone (TELRIC, 26/12) unplugged and plugged in again before the save, or
//! not back: the page stays open, with the session of when it opened, dead for ever by then. The phone
//! is `mtp::unplugged`'s; the PDF and its name are made up.

use super::*;
use crate::mtp::unplugged::{HELD, Plugged, said_out_of_the_grid};

/// A PDF of four pages on a phone, its pages open with the second taken out, and the phone lost: the
/// grid is on the home folder, the page stays. With the session of when it opened.
fn changed_and_lost(what: &str) -> (Plugged, Harness, Store) {
    let phone = Plugged::new(what, &[("DCIM/doc.pdf", fake::file(4, None))]);
    let mut h = Harness::open(&format!("{}{}", phone.base(), phone.path("DCIM/")));
    h.app.i18n = I18n::new("en");
    open(&mut h);
    without_2(&mut h);
    h.frame(Vec::new());
    let old = h.app.pdf_pages.save.place.as_ref().unwrap().store.clone();
    phone.lost_in(&mut h);
    assert!(h.app.error.take().is_some(), "the phone lost, not said");
    assert!(h.app.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed()), "the page closed with the phone, or its changes gone");
    (phone, h, old)
}

/// Save asked and answered yes, until its end.
fn save(h: &mut Harness) {
    ask(h, Ask::Save);
    h.key(Key::Enter);
    ended(h);
}

/// The first page taken out alone, until its end.
fn extract(h: &mut Harness) {
    choose(h, &[0]);
    h.app.pdf_pages_ask(Ask::Extract);
    h.until(|a| a.pdf_pages_busy(), "started");
    ended(h);
}

/// Back: Extract writes its new file on the phone, and Save the new PDF in the place of the original,
/// which goes to the trash folder of the phone.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_pdf_saved_after_the_phone_came_back() {
    if own("phone::a_pdf_saved_after_the_phone_came_back") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, mut h, old) = changed_and_lost("pdf-back");
    phone.back_in(&mut h, &old);
    extract(&mut h);
    assert!(h.app.error.is_none(), "{:?}", h.app.error);
    let new = phone.names("DCIM");
    assert_eq!(new.len(), 2, "{new:?}");
    let new = new.into_iter().find(|n| n != "doc.pdf").unwrap();
    assert_eq!(plan(&phone.file(&format!("DCIM/{new}"))).as_deref(), Some("0"));
    assert!(std::fs::read(phone.file("DCIM/doc.pdf")).unwrap() == fake::file(4, None), "Extract touched the original");

    save(&mut h);
    assert!(h.app.error.is_none() && h.app.kept.is_empty(), "{:?}", h.app.error);
    assert_eq!(plan(&phone.file("DCIM/doc.pdf")).as_deref(), Some("0 2-3"));
    let trash = format!("DCIM/{}", crate::source::TRASH_DIR);
    assert!(std::fs::read(phone.file(&format!("{trash}/doc.pdf"))).unwrap() == fake::file(4, None), "the original not in the trash");
}

/// Not back: Extract writes nothing, and the new PDF of Save is kept on this computer; both say that
/// the phone is unplugged, the one there is as it was, and the page stays with its changes. Once the
/// phone is back, Try again saves it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_pdf_saved_with_the_phone_not_back() {
    if own("phone::a_pdf_saved_with_the_phone_not_back") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, mut h, old) = changed_and_lost("pdf-gone");
    let there = |phone: &Plugged| (phone.names("DCIM"), std::fs::read(phone.file("DCIM/doc.pdf")).unwrap() == fake::file(4, None));
    let as_before = (vec!["doc.pdf".to_string()], true);
    extract(&mut h);
    let unplugged = h.app.i18n.t("error-phone-disconnected");
    assert!(h.app.error.take().is_some_and(|e| e.contains(&unplugged)), "Extract: not said");
    assert_eq!(there(&phone), as_before, "Extract");

    save(&mut h);
    assert_eq!(h.app.kept.iter().map(|k| k.error.0).collect::<Vec<_>>(), [crate::mtp::DISCONNECTED]);
    assert_eq!(plan(&h.app.kept[0].file).as_deref(), Some("0 2-3"));
    assert_eq!(there(&phone), as_before, "Save");
    assert!(h.app.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed()), "the changes gone");

    phone.back_in(&mut h, &old);
    let retry = h.app.i18n.t("kept-retry");
    until_drawn(&mut h, &retry);
    h.key(Key::Enter);
    h.until(|a| a.kept.is_empty() && a.saving.is_empty(), "sent again");
    assert_eq!(plan(&phone.file("DCIM/doc.pdf")).as_deref(), Some("0 2-3"), "{:?}", h.app.error);
}

/// Back and held by another program, by KDE, or not opened directly: Extract and the window of the PDF
/// kept by Save say to open the phone and try again, not the F5 or the button of the grid (D433).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_pdf_saved_with_the_phone_held_by_another_program() {
    if own("phone::a_pdf_saved_with_the_phone_held_by_another_program") {
        return;
    }
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, mut h, old) = changed_and_lost("pdf-held");
    phone.back_in(&mut h, &old);
    for id in HELD {
        phone.shut(id);
        extract(&mut h);
        said_out_of_the_grid(&h.app.i18n, id, &h.app.error.take().unwrap_or_default());
        assert_eq!(phone.names("DCIM"), ["doc.pdf"], "{id}");
    }
    phone.shut(HELD[0]);
    save(&mut h);
    let (id, detail) = h.app.kept.first().expect("the new PDF not kept").error.clone();
    said_out_of_the_grid(&h.app.i18n, HELD[0], &h.app.i18n.error(id, &detail));
    assert!(std::fs::read(phone.file("DCIM/doc.pdf")).unwrap() == fake::file(4, None), "the PDF of the phone touched");
}
