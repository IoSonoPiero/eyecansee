//! A phone unplugged, or answering nothing, in the middle of a print of its files (D411): nothing more
//! is asked of it, the sheets already read print, and the message names it before how many are
//! missing. No window and no printer: the sheets are read as `start_print` has them read. The phones
//! are `mtp::unplugged`'s; the files and their names are made up.

use super::*;
use crate::mtp::unplugged::Plugged;
use crate::mtp::{DISCONNECTED, Phone};

const FIVE: [&str; 5] = ["DCIM/a.png", "DCIM/b.png", "DCIM/c.png", "DCIM/d.png", "DCIM/e.png"];

fn photo() -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    DynamicImage::new_rgb8(3, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// The files `paths` with their contents, chosen in the grid, as their folder lists them.
fn chosen(files: &[(String, Vec<u8>)]) -> (Job, Vec<Option<File>>) {
    let listed = files.iter().map(|(path, data)| Some(File { path: path.clone(), size: data.len() as u64, modified: "1".into() })).collect();
    (Job::new(files.iter().map(|f| f.0.clone()).collect(), Turn::default(), None, 0, 0), listed)
}

/// `chosen` of the files of `phone`.
fn of_phone(phone: &Plugged, files: &[(&str, Vec<u8>)]) -> (Job, Vec<Option<File>>) {
    chosen(&files.iter().map(|(name, data)| (phone.path(name), data.clone())).collect::<Vec<_>>())
}

/// `phone` as the app has it: the session in use with its serial.
fn in_use(phone: &Plugged) -> Store {
    Store::Mtp(Phone::shared(&phone.serial))
}

/// The sheets of `job` read one after the other for one print: whether each prints, and what is said
/// of the phone.
fn printed(rt: &tokio::runtime::Runtime, store: &Store, job: &Job, listed: &[Option<File>]) -> (Vec<bool>, Option<&'static str>) {
    let (phone, mut open) = (PhoneGone::default(), None);
    let sheets = (0..job.parts.len()).map(|i| read_sheet(rt.handle(), store, job, listed, i, (&mut open, &phone)).is_some()).collect();
    (sheets, phone.why())
}

/// Every request made to `phone` since it went away was for the file `name`.
fn asked_only(phone: &Plugged, name: &str) {
    let asked = phone.asked();
    assert!(!asked.is_empty() && asked.iter().all(|a| a.ends_with(name)), "{asked:?}");
}

/// Five photos, the phone gone as the third is read, unplugged or silent: two sheets print, three are
/// missing, and the last two are not even asked for.
#[test]
fn a_phone_gone_halfway_is_asked_nothing_more() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for (what, silent, id) in [("print", false, DISCONNECTED), ("print-silent", true, "error-phone-timeout")] {
        let files = FIVE.map(|f| (f, photo()));
        let phone = Plugged::new(what, &files);
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (store, (job, listed)) = (in_use(&phone), of_phone(&phone, &files));
        let job = count(rt.handle(), &store, job, &listed).counted();
        assert_eq!(job.parts, (0..5).map(Part::Image).collect::<Vec<_>>());
        let device = silent.then(|| {
            phone.says(|| mtp_rs::Error::NoAnswer);
            phone.stays_listed()
        });
        phone.goes_when(|_, path| path.ends_with("c.png"));
        let got = printed(&rt, &store, &job, &listed);
        device.flatten().into_iter().for_each(mtp_rs::virtual_device::unregister_virtual_device);
        assert_eq!(got, (vec![true, true, false, false, false], Some(id)), "{what}");
        asked_only(&phone, "c.png");
    }
}

/// The pages of a TIFF or a PDF read when they were counted print also after the phone is gone, from
/// their copies on this computer; the photos after it are not asked for.
#[cfg(feature = "pdf")]
#[test]
fn pages_already_read_print_without_the_phone() {
    use crate::pdf::fake;
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let _engine = crate::pdf::pretend_engine();
    let (tiff, pdf) = (tiff_tests::grey_pages(2), fake::file(2, None));
    let files = [("DCIM/a.png", photo()), ("DCIM/b.tif", tiff.clone()), ("DCIM/c.pdf", pdf.clone()), ("DCIM/d.png", photo()), ("DCIM/e.tif", tiff), ("DCIM/f.pdf", pdf), ("DCIM/g.png", photo())];
    let phone = Plugged::new("print-pages", &files);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (store, (job, listed)) = (in_use(&phone), of_phone(&phone, &files));
    let job = count(rt.handle(), &store, job, &listed).counted();
    assert_eq!(job.parts.len(), 11);
    phone.goes_when(|_, path| path.ends_with("d.png"));
    let got = printed(&rt, &store, &job, &listed);
    let there: Vec<bool> = job.parts.iter().map(|p| !matches!(p, Part::Image(3 | 6))).collect();
    assert_eq!(got, (there, Some(DISCONNECTED)));
    asked_only(&phone, "d.png");
}

/// The phone gone while the pages are counted, at a photo and at a PDF: the files after it are not
/// asked for. The PDFs not read are a sheet each that cannot be read, and the phone is said for them.
#[cfg(feature = "pdf")]
#[test]
fn a_phone_gone_while_the_pages_are_counted() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let _engine = crate::pdf::pretend_engine();
    let (tiff, pdf) = (tiff_tests::grey_pages(2), crate::pdf::fake::file(2, None));
    let files = [("DCIM/a.tif", tiff.clone()), ("DCIM/b.png", photo()), ("DCIM/c.tif", tiff.clone()), ("DCIM/d.pdf", pdf.clone()), ("DCIM/e.pdf", pdf.clone())];
    let phone = Plugged::new("print-count", &files);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (store, (job, listed)) = (in_use(&phone), of_phone(&phone, &files));
    phone.goes_when(|_, path| path.ends_with("b.png"));
    let mut job = count(rt.handle(), &store, job, &listed).counted();
    asked_only(&phone, "b.png");
    assert_eq!(job.parts, [Part::Image(0), Part::Image(1), Part::Image(2), Part::Unreadable(3), Part::Unreadable(4)]);
    // Printed all the same: the phone, which may be back, is asked for the first file alone.
    let before = phone.asked().len();
    assert_eq!(printed(&rt, &store, &job, &listed), (vec![false; 5], Some(DISCONNECTED)));
    assert!(phone.asked()[before..].iter().all(|a| a.ends_with("a.tif")), "{:?}", phone.asked());
    // The PDFs alone: nothing is asked for them, and the phone is said.
    let before = phone.asked().len();
    job.parts.retain(|p| matches!(p, Part::Unreadable(_)));
    assert_eq!(printed(&rt, &store, &job, &listed), (vec![false; 2], Some(DISCONNECTED)));
    assert_eq!(phone.asked().len(), before);

    let files = [("DCIM/a.tif", tiff), ("DCIM/d.pdf", pdf.clone()), ("DCIM/e.pdf", pdf)];
    let phone = Plugged::new("print-count-pdf", &files);
    let (store, (job, listed)) = (in_use(&phone), of_phone(&phone, &files));
    phone.goes_when(|_, path| path.ends_with("d.pdf"));
    let job = count(rt.handle(), &store, job, &listed).counted();
    assert_eq!(job.parts, [Part::Page(0, 0), Part::Page(0, 1), Part::Unreadable(1), Part::Unreadable(2)]);
    assert_eq!(printed(&rt, &store, &job, &listed), (vec![true, true, false, false], Some(DISCONNECTED)));
    asked_only(&phone, "d.pdf");
}

/// A photo, a TIFF and a PDF of two pages each, a photo.
#[cfg(feature = "pdf")]
fn mixed() -> [(&'static str, Vec<u8>); 4] {
    [("DCIM/a.png", photo()), ("DCIM/b.tif", tiff_tests::grey_pages(2)), ("DCIM/c.pdf", crate::pdf::fake::file(2, None)), ("DCIM/d.png", photo())]
}

/// The print of `mixed` on `phone` with the system's window open, and the cable pulled then: the
/// session the print was asked with, the pages counted, and the phone seen gone (`App::on_devices`).
#[cfg(feature = "pdf")]
fn pulled_with_the_window_open(rt: &tokio::runtime::Runtime, phone: &Plugged) -> (Store, Job, Vec<Option<File>>) {
    let (old, (job, listed)) = (in_use(phone), of_phone(phone, &mixed()));
    let job = count(rt.handle(), &old, job, &listed).counted();
    assert_eq!(job.parts, [Part::Image(0), Part::Page(1, 0), Part::Page(1, 1), Part::Page(2, 0), Part::Page(2, 1), Part::Image(3)]);
    crate::mtp::unplugged::pull(&phone.serial);
    Phone::forget(&phone.serial);
    (old, job, listed)
}

/// The pages of `mixed` already on this computer print, the photos do not.
#[cfg(feature = "pdf")]
const PAGES_ALONE: [bool; 6] = [false, true, true, true, true, false];

/// TELRIA (Redmi Note 9 Pro, 26/12): the cable out and in again with the system's window open. The
/// session the print was asked with is dead for ever, and the phone is there: every sheet prints.
#[cfg(feature = "pdf")]
#[test]
fn a_phone_plugged_in_again_prints_every_sheet() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let _engine = crate::pdf::pretend_engine();
    let (phone, rt) = (Plugged::new("print-again", &mixed()), tokio::runtime::Runtime::new().unwrap());
    let (old, job, listed) = pulled_with_the_window_open(&rt, &phone);
    phone.plugged_again();
    let through_old = rt.block_on(old.read(&phone.path("DCIM/a.png")));
    assert_eq!(through_old.map_err(|e| e.0), Err(DISCONNECTED), "the session of before is still dead");
    assert_eq!(printed(&rt, &old, &job, &listed), (vec![true; 6], None));
}

/// The phone opened again in the grid meanwhile: the print reads with the grid's session, not with
/// one of its own, which would find the phone busy.
#[cfg(all(feature = "pdf", not(windows)))]
#[test]
fn a_phone_open_again_in_the_grid_is_read_with_its_session() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let _engine = crate::pdf::pretend_engine();
    let (phone, rt) = (Plugged::new("print-grid", &mixed()), tokio::runtime::Runtime::new().unwrap());
    let (old, job, listed) = pulled_with_the_window_open(&rt, &phone);
    phone.plugged_again();
    let grid = Phone::shared(&phone.serial);
    assert_eq!(printed(&rt, &old, &job, &listed), (vec![true; 6], None));
    assert!(rt.block_on(grid.session_open()), "read with another session");
}

/// The phone not back, alone or with another one in its place, with files of the same names: the
/// print stops as ever at the first photo, and nothing is asked of the other.
#[cfg(feature = "pdf")]
#[test]
fn a_phone_not_back_stops_the_print_also_with_another_in_its_place() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let _engine = crate::pdf::pretend_engine();
    let rt = tokio::runtime::Runtime::new().unwrap();
    for (what, replaced) in [("print-gone", false), ("print-replaced", true)] {
        let phone = Plugged::new(what, &mixed());
        let (old, job, listed) = pulled_with_the_window_open(&rt, &phone);
        let calls = Arc::new(AtomicUsize::new(0));
        let _other = replaced.then(|| {
            let other = Plugged::new("print-other", &mixed().map(|(name, _)| (name, b"made up, of another phone".to_vec())));
            let calls = calls.clone();
            other.goes_when(move |_, _| {
                calls.fetch_add(1, Ordering::Relaxed);
                false
            });
            other
        });
        assert_eq!(printed(&rt, &old, &job, &listed), (PAGES_ALONE.to_vec(), Some(DISCONNECTED)), "{what}");
        assert!(phone.asked().iter().all(|a| a.ends_with("a.png")), "{what}: {:?}", phone.asked());
        assert_eq!(calls.load(Ordering::Relaxed), 0, "{what}: asked of another phone");
    }
}

/// The phone back and not opening (not ready, as one charging only): nothing more is asked of it, and
/// what is said is why it does not open.
#[cfg(feature = "pdf")]
#[test]
fn a_phone_back_and_not_opening_stops_the_print() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let _engine = crate::pdf::pretend_engine();
    let (phone, rt) = (Plugged::new("print-not-opening", &mixed()), tokio::runtime::Runtime::new().unwrap());
    let (old, job, listed) = pulled_with_the_window_open(&rt, &phone);
    phone.plugged_not_opening();
    let (gone, mut open) = (PhoneGone::default(), None);
    let sheets: Vec<bool> = (0..job.parts.len()).map(|i| read_sheet(rt.handle(), &old, &job, &listed, i, (&mut open, &gone)).is_some()).collect();
    assert_eq!((sheets, gone.why(), gone.stopped()), (PAGES_ALONE.to_vec(), Some("error-not-ready-once"), true));
}

/// Every error of a phone that does not open stops the print, that of one locked too, which shows no
/// storage (mtp-rs's virtual phone cannot); the same error of a server, and one of a file of a phone
/// that is there, stop nothing and say nothing of a phone.
#[test]
fn only_a_phone_not_opening_stops_the_print() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, rt) = (Plugged::new("print-not-opened", &[("DCIM/a.png", photo())]), tokio::runtime::Runtime::new().unwrap());
    let found = |store: &Store, id: &'static str| {
        let gone = PhoneGone::default();
        rt.block_on(gone.failed(store, &(id, "made up".into())));
        (gone.why(), gone.stopped())
    };
    let (there, server) = (in_use(&phone), Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap()));
    for id in crate::print::phone::NOT_OPENED {
        assert_eq!(found(&there, id), (Some(crate::print::phone::said(id)), true), "{id}");
        assert_eq!(found(&server, id), (None, false), "{id}, of a server");
    }
    assert_eq!(found(&there, "error-no-storage").0, Some("error-no-storage-once"));
    for id in [crate::source::NOT_FOUND, "error-detail", "error-phone-busy"] {
        assert_eq!(found(&there, id), (None, false), "{id}");
    }
}

/// What is said of a phone that does not open never says that EyeCanSee tries again by itself, which
/// the print does not, nor to press F5 or a button that is not there (D432): held by another program, or
/// not opened directly, it says to open the phone and print again.
#[test]
fn a_phone_not_opening_is_said_for_a_print() {
    let en = ["retries by itself", "Another program is using the phone. Open the phone in EyeCanSee, then print again.", "The phone could not be opened. Open it in EyeCanSee, then print again."];
    let it = ["riprova da solo", "Un altro programma sta usando il telefono. Apri il telefono in EyeCanSee, poi stampa di nuovo.", "Non è stato possibile aprire il telefono. Aprilo in EyeCanSee, poi stampa di nuovo."];
    for (lang, [again, busy, not_opened]) in [("en", en), ("it", it)] {
        let i18n = crate::i18n::I18n::new(lang);
        for id in crate::print::phone::NOT_OPENED {
            let said = i18n.error(crate::print::phone::said(id), "");
            assert!(said.contains(' ') && !said.contains(again) && !said.contains("F5"), "{lang}, {id}: {said}");
            match id {
                "error-device-busy" | "error-device-kde" | "error-device-kde-back" => assert_eq!(said, busy, "{id}"),
                "error-use-mount" => assert_eq!(said, not_opened),
                // The phone locked, not ready or not found: as everywhere nothing tries again.
                _ => assert_eq!(said, i18n.error(&format!("{id}-once"), "")),
            }
        }
    }
}

/// A damaged file of a phone that is there, and one a server does not give: that sheet alone is
/// missing, the others print, and nothing is said of a phone.
#[test]
fn a_file_not_read_leaves_the_others() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let files = [("DCIM/a.png", photo()), ("DCIM/b.png", b"made up, not a picture".to_vec()), ("DCIM/c.png", photo())];
    let phone = Plugged::new("print-damaged", &files);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (store, (job, listed)) = (in_use(&phone), of_phone(&phone, &files));
    let job = count(rt.handle(), &store, job, &listed).counted();
    assert_eq!(printed(&rt, &store, &job, &listed), (vec![true, false, true], None));

    let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
    let files = ["a.png", "missing.png", "c.png"].map(|f| (f.to_string(), photo()));
    for (path, data) in files.iter().filter(|f| f.0 != "missing.png") {
        rt.block_on(dal.write(path, data.clone())).unwrap();
    }
    let (store, (job, listed)) = (Store::Dal(dal), chosen(&files));
    let job = count(rt.handle(), &store, job, &listed).counted();
    assert_eq!(printed(&rt, &store, &job, &listed), (vec![true, false, true], None));
}

/// The error bar: the phone first, then how many sheets are missing, as ever; without a sheet missing,
/// or at the next print, nothing of the phone.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_phone_is_said_before_how_many_are_missing() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("print::app::phone_tests::the_phone_is_said_before_how_many_are_missing") {
        return;
    }
    let mut h = Harness::new(&folder("print-phone", &["a.png"]));
    h.app.i18n = crate::i18n::I18n::new("it");
    let ctx = h.ctx.clone();
    let missing = "119 immagini o pagine non si sono potute leggere e non sono state stampate.";
    let known = [
        (DISCONNECTED, "Il telefono è stato scollegato."),
        ("error-phone-timeout", "Il telefono ha smesso di rispondere: forse è stato scollegato o bloccato."),
        ("error-no-storage-once", "Il dispositivo non mostra nessuna memoria: sbloccalo e scegli \"Trasferimento file\".\nSe è già scelto, stacca e riattacca il cavo."),
    ];
    for (id, said) in known {
        h.app.print.phone.gone(id, true);
        h.app.on_printed(&ctx, Outcome::Printed { pages: 1, unreadable: 119 });
        assert_eq!(h.app.error.take(), Some(format!("{said}\n{missing}")));
        h.app.on_printed(&ctx, Outcome::Printed { pages: 1, unreadable: 119 });
        assert_eq!(h.app.error.take().as_deref(), Some(missing), "the phone of the print before");
        h.app.print.phone.gone(id, true);
        h.app.on_printed(&ctx, Outcome::Printed { pages: 1, unreadable: 0 });
        assert_eq!(h.app.error.take(), None);
    }
}

/// A print of a phone unplugged (27/12: its error was covered after 1.5 s by the sentence of the home
/// folder, opened in place of the phone's): both are said, the print first, also when it ends after the
/// home folder opened. The error of a print of another place, ended then, is alone.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_print_failed_stays_over_the_home_sentence() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::place_watch::tests::at_home;
    if own_folder("print::app::phone_tests::a_print_failed_stays_over_the_home_sentence") {
        return;
    }
    for case in ["before", "after", "another place"] {
        let mut h = Harness::new(&folder("print-phone-home", &["a.png"]));
        let ctx = h.ctx.clone();
        let print = |a: &App| a.placed(Job::new(vec![format!("{}a.png", a.dir)], Turn::default(), None, 0, 0));
        let here = print(&h.app);
        (h.app.base, h.app.dir) = ("mtp://FAKE-SERIAL/".into(), "DCIM/".into());
        let job = if case == "another place" { here } else { print(&h.app) };
        h.app.keep_left_out(&job);
        h.app.print.phone.gone(DISCONNECTED, true);
        let missing = h.app.i18n.t_args(text::UNREADABLE, &[("n", "37")]);
        let failed = format!("{}\n{missing}", h.app.i18n.error(DISCONNECTED, ""));
        let home = h.app.i18n.t_plain("place-unreached-home", &[("place", "Made-up phone")]);
        let ended = Outcome::Printed { pages: 3, unreadable: 37 };
        if case == "before" {
            h.app.on_printed(&ctx, ended);
            assert_eq!(h.app.error.as_ref(), Some(&failed));
            h.app.go_home_lost(&ctx, "Made-up phone");
        } else {
            h.app.go_home_lost(&ctx, "Made-up phone");
            h.until(at_home, "the home folder");
            assert_eq!(h.app.error.as_ref(), Some(&home));
            h.app.on_printed(&ctx, ended);
        }
        h.until(at_home, "the home folder");
        h.frame(Vec::new());
        assert_eq!(h.app.error, Some(if case == "another place" { failed } else { format!("{failed}\n{home}") }), "{case}");
    }
}
