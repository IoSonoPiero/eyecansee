//! The new PDFs: of a scanned one, of a picture, of a TIFF; and the scanned one written. The PDFs are
//! those of `pdf::fake`, whose new one has as a mark what it was given (`ocr_in`). The trash is that of
//! the folder of each test.

use std::sync::Arc;

use super::*;
use crate::pdf::{OnDisk, fake as pdf_fake, pretend_engine};
use crate::pdf_pages::remade::{Opened, Place, write_new};
use crate::source::{Deletion, Store};
use crate::test_folders::Scratch;
use crate::test_wait::Wait;

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

/// A folder with `scan.pdf`, and that file open.
struct Folder {
    dir: Scratch,
    bytes: Vec<u8>,
}

impl Folder {
    fn new(name: &str, bytes: Vec<u8>) -> Folder {
        let dir = Scratch::new(&format!("eyecansee-ocr-job-{name}"));
        std::fs::write(dir.join("scan.pdf"), &bytes).unwrap();
        Folder { dir, bytes }
    }

    fn place(&self, name: &str) -> Place {
        let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&self.dir.to_string_lossy())).unwrap());
        Place { path: name.into(), base: self.dir.to_string_lossy().into_owned(), store }
    }

    fn opened(&self) -> Opened {
        let doc = OnDisk::local(self.dir.join("scan.pdf")).opened().unwrap().1;
        Opened { place: self.place("scan.pdf"), seen: doc.file.seen(), doc: Arc::new(doc) }
    }

    fn scan(&self) -> Scan {
        Scan { from: self.opened(), skip: true, save: Save::Beside, rule: true }
    }

    /// The names of the files, those of a trash too.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&*self.dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    /// Nothing but the original, as it was.
    #[track_caller]
    fn untouched(&self) {
        assert_eq!(self.names(), ["scan.pdf"]);
        assert!(std::fs::read(self.dir.join("scan.pdf")).unwrap() == self.bytes, "the original changed");
    }
}

/// What the fake PDF `bytes` was given: "0r1:red_0" for each page, `r` and its quarters.
fn given(bytes: &[u8]) -> Vec<String> {
    pdf_fake::ocr_in(bytes).expect("made searchable")
}

/// The pages of a made PDF that could not be read, from 1.
fn unread(pages: &[Unread]) -> Vec<(u32, &str)> {
    pages.iter().map(|u| (u.page + 1, u.error.0)).collect()
}

/// The pages with their text are left out, also where the engine tells of a few pages at a time; one
/// on its side is read upright, and one the engine is not sure of as it is.
#[test]
fn a_scanned_pdf() {
    let (ocr, _pdf, p) = (Ocr::new("scan"), pretend_engine(), Progress::default());
    let f = Folder::new("scan", pdf_fake::with_mark(pdf_fake::file(5, None), "+text:1,4"));
    ocr.says("turn.80", "90 5.0\n");
    ocr.says("turn.120", "180 4.9\n");
    let made = f.scan().make(&ocr.reader, &p).unwrap();
    assert_eq!(given(&made.bytes), ["0r0:red_0", "2r1:red_80", "3r0:red_120"]);
    assert_eq!((made.read, made.skipped, made.turned, made.unread.len()), (3, 2, 1, 0));
    assert_eq!(ocr.read(), ["0 60x80", "80 80x60", "120 60x80"]);
    assert_eq!(p.pages(), (3, 3));
    f.untouched();
}

/// With the two boxes unticked every page is read, as it is.
#[test]
fn every_page_as_it_is() {
    let (mut ocr, _pdf) = (Ocr::new("all"), pretend_engine());
    let f = Folder::new("all", pdf_fake::with_mark(pdf_fake::file(3, None), "+text:1"));
    ocr.says("turn.80", "90 20.0\n");
    ocr.reader.turn = false;
    let made = Scan { skip: false, ..f.scan() }.make(&ocr.reader, &Progress::default()).unwrap();
    assert_eq!(given(&made.bytes), ["0r0:red_0", "1r0:red_40", "2r0:red_80"]);
    assert_eq!((made.read, made.skipped, made.turned), (3, 0, 0));
}

/// The three reasons for no new PDF are three errors: all the pages have their text, no text was found,
/// the pages could not be read. A page without text is not one that could not be read.
#[test]
fn nothing_to_write() {
    let _pdf = pretend_engine();
    let f = Folder::new("nothing", pdf_fake::file(3, None));
    let (ocr, p) = (Ocr::new("nothing"), Progress::default());
    let all = Folder::new("all-text", pdf_fake::with_mark(pdf_fake::file(3, None), "+text:0,1,2"));
    assert_eq!(all.scan().make(&ocr.reader, &p).unwrap_err(), (scan::ALL_HAVE_TEXT, String::new()).into());
    assert!(ocr.read().is_empty());
    ["blank.0", "blank.40", "blank.80"].iter().for_each(|n| ocr.says(n, ""));
    assert_eq!(f.scan().make(&ocr.reader, &p).unwrap_err(), (NO_TEXT, String::new()).into());
    // One could not be read and the others have none: the error, with its page.
    ocr.says("dies.40", "");
    let e = f.scan().make(&ocr.reader, &p).unwrap_err();
    assert_eq!((e.error.0, unread(&e.unread)), (ocr_engine::FAILED, vec![(2, ocr_engine::FAILED)]));
    ["dies.0", "dies.80"].iter().for_each(|n| ocr.says(n, ""));
    let e = f.scan().make(&ocr.reader, &p).unwrap_err();
    assert_eq!((e.error.0, e.unread.len()), (ocr_engine::FAILED, 3));
    f.untouched();
    all.untouched();
}

/// A page without text is as it was and nobody is told.
#[test]
fn a_blank_page() {
    let (ocr, _pdf) = (Ocr::new("blank"), pretend_engine());
    let f = Folder::new("blank", pdf_fake::file(3, None));
    ocr.says("blank.40", "");
    let made = f.scan().make(&ocr.reader, &Progress::default()).unwrap();
    assert_eq!(given(&made.bytes), ["0r0:red_0", "2r0:red_80"]);
    assert_eq!((made.read, made.unread), (2, vec![]));
}

/// One page in three could not be read, as the engine died on it or the PDF engine could not draw it:
/// the others have their text, and it is told.
#[test]
fn one_page_in_three_not_read() {
    let (ocr, _pdf) = (Ocr::new("one-dies"), pretend_engine());
    let f = Folder::new("one-dies", pdf_fake::file(3, None));
    ocr.says("dies.40", "");
    let made = f.scan().make(&ocr.reader, &Progress::default()).unwrap();
    assert_eq!(given(&made.bytes), ["0r0:red_0", "2r0:red_80"]);
    assert_eq!(unread(&made.unread), [(2, ocr_engine::FAILED)]);
    // The first is drawn when it is opened: the third.
    let f = Folder::new("one-not-drawn", pdf_fake::file(3, Some(2)));
    let ocr = Ocr::new("one-not-drawn");
    let made = f.scan().make(&ocr.reader, &Progress::default()).unwrap();
    assert_eq!(given(&made.bytes), ["0r0:red_0", "1r0:red_40"]);
    assert_eq!(unread(&made.unread), [(3, "pdf-engine-failed")]);
}

/// Cancelled with a page half read: the engine ends, and there is nothing to write.
#[test]
fn cancelled_halfway() {
    let (ocr, _pdf, p) = (Ocr::new("cancel"), pretend_engine(), Progress::default());
    let f = Folder::new("cancel", pdf_fake::file(4, None));
    ocr.says("holds.40", "");
    let wait = Wait::new();
    let r = std::thread::scope(|s| {
        s.spawn(|| {
            wait.until("a page held", || ocr.held());
            p.cancel();
        });
        f.scan().make(&ocr.reader, &p)
    });
    assert!(cancelled(&r.unwrap_err().error) && !wait.over());
    f.untouched();
    // Cancelled before it is written: no file either.
    let r = rt().block_on(write_new(f.place("scan (with text).pdf"), b"%PDF- made up".to_vec(), &p.stop));
    assert!(cancelled(&r.unwrap_err()));
    f.untouched();
}

/// A language that is not there ends the job at once: every page would say it.
#[test]
fn without_a_language() {
    let (mut ocr, _pdf) = (Ocr::new("language"), pretend_engine());
    let f = Folder::new("language", pdf_fake::file(3, None));
    ocr.reader.names = vec!["ita".into(), "fra".into()];
    assert_eq!(f.scan().make(&ocr.reader, &Progress::default()).unwrap_err(), (ocr_engine::LANGUAGE, "fra".to_string()).into());
    assert!(ocr.read().is_empty());
}

/// The PDF engine dies, makes a file that cannot be read, or what is no PDF; or is one before 1.7,
/// told before any page is read.
#[test]
fn the_pdf_engine_fails() {
    let _pdf = pretend_engine();
    for (mark, id) in [("+dies", "pdf-engine-failed"), ("+refused", "pdf-error-write"), ("+late", "pdf-error-timeout"), ("+garbage", "pdf-error-write"), ("+before-1.7", scan::OLD_ENGINE)] {
        let (ocr, f) = (Ocr::new("pdf-fails"), Folder::new("pdf-fails", pdf_fake::with_mark(pdf_fake::file(2, None), mark)));
        let e = f.scan().make(&ocr.reader, &Progress::default()).unwrap_err();
        assert_eq!((e.error.0, ocr.read().len()), (id, if mark == "+before-1.7" { 0 } else { 2 }), "{mark}");
        f.untouched();
    }
}

/// Signed, or its changes forbidden: as for "Edit pages…".
#[test]
fn not_to_be_changed() {
    let (ocr, _pdf, p) = (Ocr::new("barred"), pretend_engine(), Progress::default());
    let signed = Folder::new("signed", pdf_fake::with_mark(pdf_fake::file(1, None), "+signed"));
    let e = Scan { save: Save::Replace, ..signed.scan() }.make(&ocr.reader, &p).unwrap_err();
    assert_eq!(e.error, ("pdfpages-signed", "scan.pdf".to_string()));
    assert!(signed.scan().make(&ocr.reader, &p).is_ok(), "a new file leaves the signed one as it is");
    let denied = Folder::new("denied", pdf_fake::with_mark(pdf_fake::file(1, None), "+nochange"));
    assert_eq!(denied.scan().make(&ocr.reader, &p).unwrap_err().error.0, "pdfpages-denied");
    assert!(Scan { rule: false, ..denied.scan() }.make(&ocr.reader, &p).is_ok());
}

/// Too little free memory is said before anything is read, and when it is gone before the writing.
#[test]
fn no_memory() {
    let (mut ocr, _pdf, p) = (Ocr::new("memory"), pretend_engine(), Progress::default());
    let f = Folder::new("memory", pdf_fake::file(2, None));
    ocr.reader.free = || 10;
    let e = f.scan().make(&ocr.reader, &p).unwrap_err();
    assert_eq!((e.error.0, ocr.read().len()), (NO_MEMORY, 0));
    // Enough for the file, not for a page.
    ocr.reader.free = || 10_000;
    let e = f.scan().make(&ocr.reader, &p).unwrap_err();
    assert_eq!((e.error.0, e.unread.len(), ocr.read().len()), (NO_MEMORY, 2, 0));
    f.untouched();
}

/// A new file beside takes a number when its name is there, or comes while the pages are read: what is
/// there is never written over.
#[test]
fn a_name_already_there() {
    let (ocr, _pdf, p) = (Ocr::new("name"), pretend_engine(), Progress::default());
    let f = Folder::new("name", pdf_fake::file(1, None));
    let to = beside(&f.place("scan.pdf"), &crate::i18n::I18n::new("en"));
    assert_eq!(to.path, "scan (with text).pdf");
    assert_eq!(beside(&f.place("sub/made.up.PDF"), &crate::i18n::I18n::new("it")).path, "sub/made.up (con testo).PDF");
    let made = f.scan().make(&ocr.reader, &p).unwrap();
    let write = || rt().block_on(write_new(to.clone(), made.bytes.clone(), &p.stop)).unwrap();
    std::fs::write(f.dir.join("scan (with text).pdf"), b"of the user").unwrap();
    assert_eq!((write(), write()), ("scan (with text) (2).pdf".to_string(), "scan (with text) (3).pdf".to_string()));
    assert_eq!(std::fs::read(f.dir.join("scan (with text).pdf")).unwrap(), b"of the user");
    assert!(std::fs::read(f.dir.join("scan (with text) (2).pdf")).unwrap() == made.bytes);
    assert!(std::fs::read(f.dir.join("scan.pdf")).unwrap() == f.bytes);
}

/// In its place: the original goes to the trash, and Undo has it back.
#[test]
fn the_original_to_the_trash() {
    let (ocr, _pdf) = (Ocr::new("replace"), pretend_engine());
    let f = Folder::new("replace", pdf_fake::file(2, None));
    let scan = Scan { save: Save::Replace, ..f.scan() };
    let made = scan.make(&ocr.reader, &Progress::default()).unwrap();
    f.untouched();
    let new = made.bytes.clone();
    let last = rt().block_on(scan.from.replace(made.bytes.into(), Deletion::TrashFolder)).map_err(|e| e.0).unwrap();
    assert!(std::fs::read(f.dir.join("scan.pdf")).unwrap() == new);
    let crate::file_undo::Last::Local(undo) = last else { panic!("nothing to undo") };
    let Some(crate::replaced::Away::Folder { held, .. }) = &undo.entries[0].replaced else { panic!("not in the folder's trash") };
    assert!(held.starts_with(&*f.dir) && std::fs::read(held).unwrap() == f.bytes, "the original is in the trash");
}

/// Changed by another program while it was read, or before it was written over: what is there stays,
/// and nothing else.
#[test]
fn changed_meanwhile() {
    let (ocr, _pdf, p) = (Ocr::new("changed"), pretend_engine(), Progress::default());
    let f = Folder::new("changed", pdf_fake::file(2, None));
    let (path, longer) = (f.dir.join("scan.pdf"), |n: usize| [&f.bytes[..], &b" ".repeat(n)[..]].concat());
    ocr.says("appends.40", &path.to_string_lossy());
    let e = f.scan().make(&ocr.reader, &p).unwrap_err();
    assert_eq!(e, ("save-file-changed", "scan.pdf".to_string()).into());
    assert_eq!((std::fs::read(&path).unwrap(), f.names()), (longer(1), vec!["scan.pdf".to_string()]));
    // Once the new one is made.
    std::fs::write(&path, &f.bytes).unwrap();
    ocr.says("appends.40", "/dev/null");
    let scan = Scan { save: Save::Replace, ..f.scan() };
    let made = scan.make(&ocr.reader, &p).unwrap();
    std::fs::write(&path, longer(2)).unwrap();
    let ((id, _), kept) = rt().block_on(scan.from.replace(made.bytes.into(), Deletion::TrashFolder)).err().unwrap();
    assert!(id == "save-file-changed" && kept.is_none(), "{id}");
    assert_eq!((std::fs::read(&path).unwrap(), f.names()), (longer(2), vec!["scan.pdf".to_string()]));
}

/// No room for the new file, in a process of its own that may write no more than some bytes: no piece
/// of it is left, and the original is there, whether the new one goes beside it or in its place.
#[test]
fn the_disk_full() {
    if crate::audit_family_1::own_folder(&format!("{}::the_disk_full", module_path!().split_once("::").unwrap().1)) {
        return;
    }
    let _pdf = pretend_engine();
    let f = Folder::new("full", pdf_fake::file(2, None));
    let (from, stop) = (f.opened(), Stop::default());
    let new = [&b"%PDF- made up"[..], &[b' '; 100_000]].concat();
    crate::test_skip::limit(50_000);
    let beside = rt().block_on(write_new(f.place("scan (with text).pdf"), new.clone(), &stop));
    let over = rt().block_on(from.replace(new.into(), Deletion::TrashFolder));
    assert!(beside.is_err() && over.is_err(), "{beside:?}");
    f.untouched();
}

/// A photo: its PDF has the JPEG byte for byte, and the text found in it as it is seen.
#[test]
fn a_photo() {
    let (mut ocr, _pdf) = (Ocr::new("photo"), pretend_engine());
    // Read from its folder, with its sidecar.
    let f = Folder::new("photo", Vec::new());
    let bytes = picture("made-up.jpg", &flat(0, 90, 60), image::ImageFormat::Jpeg).bytes;
    std::fs::write(f.dir.join("made-up.jpg"), &bytes).unwrap();
    std::fs::write(f.dir.join("made-up.xmp"), r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"/>"#).unwrap();
    let place = f.place("made-up.jpg");
    let photo = rt().block_on(Picture::read(&place.store, (&place.base, &place.path), None, Turn::default())).unwrap();
    assert!(photo.bytes == bytes && photo.sidecar.is_some());
    let made = photo.searchable(&ocr.reader, &Progress::default()).unwrap();
    assert!(crate::binary::find(&made.bytes, &photo.bytes).is_some(), "not the JPEG as it is");
    let given = given(&made.bytes);
    assert!(given.len() == 1 && given[0].starts_with("0r0:red_"), "{given:?}");
    assert!(ocr.read()[0].ends_with(" 90x60"));
    assert_eq!(Picture::pdf_name("made.up.jpeg"), "made.up.pdf");
    // Half of it in shadow: read larger, and the same in its PDF.
    let half = image::RgbImage::from_fn(900, 600, |x, _| if x < 450 { image::Rgb([200; 3]) } else { image::Rgb([60; 3]) });
    let photo = picture("made-up.jpg", &half.into(), image::ImageFormat::Jpeg);
    let [plain, improved] = [false, true].map(|improve| {
        ocr.reader.engine.improve = improve;
        photo.searchable(&ocr.reader, &Progress::default()).unwrap().bytes
    });
    assert!(improved == plain, "another PDF with photos improved");
    assert_eq!(ocr.read().iter().filter(|r| r.ends_with(" 1350x900")).count(), 1, "{:?}", ocr.read());
}

/// All the pages of a TIFF in one PDF, in their order, turned as the viewer shows them: one that could
/// not be read is there all the same, and told. None is made without any text.
#[test]
fn the_pages_of_a_tiff() {
    let (ocr, _pdf, p) = (Ocr::new("tiff"), pretend_engine(), Progress::default());
    let turn = Turn::default().then(crate::transform::Op::Cw);
    let scan = Picture::made_up(tiff(&[10, 20, 30, 40]), "made-up.tif", turn);
    ocr.says("dies.20", "");
    ocr.says("blank.30", "");
    ocr.says("turn.40", "270 9.0\n");
    let made = scan.searchable(&ocr.reader, &p).unwrap();
    assert_eq!(given(&made.bytes), ["0r0:red_10", "3r3:red_40"]);
    assert_eq!(ocr.read(), ["10 30x40", "20 30x40", "30 30x40", "40 40x30"]);
    assert_eq!((made.read, made.turned, unread(&made.unread)), (2, 1, vec![(2, ocr_engine::FAILED)]));
    assert_eq!((p.pages(), pdf_fake::real_pages(&made.bytes)), ((4, 4), Some(4)));
    ["blank.10", "blank.20", "blank.40"].iter().for_each(|n| ocr.says(n, ""));
    std::fs::remove_file(ocr.fake.dir.join("dies.20")).unwrap();
    assert_eq!(scan.searchable(&ocr.reader, &p).unwrap_err(), (NO_TEXT, String::new()).into());
}

/// A file that is not a picture is in no PDF, and the OCR engine is not asked.
#[test]
fn a_picture_that_does_not_open() {
    let (ocr, _pdf) = (Ocr::new("broken"), pretend_engine());
    let e = Picture::made_up(b"made up".to_vec(), "made-up.png", Turn::default()).searchable(&ocr.reader, &Progress::default()).unwrap_err();
    assert_eq!((e.error.0, e.unread.len(), ocr.read().len()), (crate::fault::NOT_OPENED, 1, 0));
}

/// The errors of the PDF engine keep their id and detail; one not known is the engine's.
#[test]
fn the_errors_of_the_pdf_engine() {
    for (e, want) in [
        ("pdf-error-open\u{1}made up", ("pdf-error-open", "made up")),
        ("save-file-changed\u{1}a.pdf", ("save-file-changed", "a.pdf")),
        ("pdf-made-up\u{1}7", ("pdf-engine-failed", "pdf-made-up 7")),
        ("made up", ("pdf-engine-failed", "made up")),
    ] {
        assert_eq!(scan::fault(e.to_string()), (want.0, want.1.to_string()));
    }
}
