//! A phone unplugged, or answering nothing, in the middle of a print of its files (D411): nothing more
//! is asked of it, the sheets already read print, and the message names it before how many are
//! missing. No window and no printer: the sheets are read as `start_print` has them read. The phones
//! are `mtp::unplugged`'s; the files and their names are made up.

use super::*;
use crate::mtp::DISCONNECTED;
use crate::mtp::unplugged::Plugged;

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
        let (job, listed) = of_phone(&phone, &files);
        let job = count(rt.handle(), &phone.store, job, &listed).counted();
        assert_eq!(job.parts, (0..5).map(Part::Image).collect::<Vec<_>>());
        let device = silent.then(|| {
            phone.says(|| mtp_rs::Error::NoAnswer);
            phone.stays_listed()
        });
        phone.goes_when(|_, path| path.ends_with("c.png"));
        let got = printed(&rt, &phone.store, &job, &listed);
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
    let (job, listed) = of_phone(&phone, &files);
    let job = count(rt.handle(), &phone.store, job, &listed).counted();
    assert_eq!(job.parts.len(), 11);
    phone.goes_when(|_, path| path.ends_with("d.png"));
    let got = printed(&rt, &phone.store, &job, &listed);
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
    let (job, listed) = of_phone(&phone, &files);
    phone.goes_when(|_, path| path.ends_with("b.png"));
    let mut job = count(rt.handle(), &phone.store, job, &listed).counted();
    asked_only(&phone, "b.png");
    assert_eq!(job.parts, [Part::Image(0), Part::Image(1), Part::Image(2), Part::Unreadable(3), Part::Unreadable(4)]);
    // Printed all the same: the phone, which may be back, is asked for the first file alone.
    let before = phone.asked().len();
    assert_eq!(printed(&rt, &phone.store, &job, &listed), (vec![false; 5], Some(DISCONNECTED)));
    assert!(phone.asked()[before..].iter().all(|a| a.ends_with("a.tif")), "{:?}", phone.asked());
    // The PDFs alone: nothing is asked for them, and the phone is said.
    let before = phone.asked().len();
    job.parts.retain(|p| matches!(p, Part::Unreadable(_)));
    assert_eq!(printed(&rt, &phone.store, &job, &listed), (vec![false; 2], Some(DISCONNECTED)));
    assert_eq!(phone.asked().len(), before);

    let files = [("DCIM/a.tif", tiff), ("DCIM/d.pdf", pdf.clone()), ("DCIM/e.pdf", pdf)];
    let phone = Plugged::new("print-count-pdf", &files);
    let (job, listed) = of_phone(&phone, &files);
    phone.goes_when(|_, path| path.ends_with("d.pdf"));
    let job = count(rt.handle(), &phone.store, job, &listed).counted();
    assert_eq!(job.parts, [Part::Page(0, 0), Part::Page(0, 1), Part::Unreadable(1), Part::Unreadable(2)]);
    assert_eq!(printed(&rt, &phone.store, &job, &listed), (vec![true, true, false, false], Some(DISCONNECTED)));
    asked_only(&phone, "d.pdf");
}

/// A damaged file of a phone that is there, and one a server does not give: that sheet alone is
/// missing, the others print, and nothing is said of a phone.
#[test]
fn a_file_not_read_leaves_the_others() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let files = [("DCIM/a.png", photo()), ("DCIM/b.png", b"made up, not a picture".to_vec()), ("DCIM/c.png", photo())];
    let phone = Plugged::new("print-damaged", &files);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (job, listed) = of_phone(&phone, &files);
    let job = count(rt.handle(), &phone.store, job, &listed).counted();
    assert_eq!(printed(&rt, &phone.store, &job, &listed), (vec![true, false, true], None));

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
    let known = [(DISCONNECTED, "Il telefono è stato scollegato."), ("error-phone-timeout", "Il telefono ha smesso di rispondere: forse è stato scollegato o bloccato.")];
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
