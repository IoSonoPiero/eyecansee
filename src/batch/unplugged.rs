//! A phone, or a disk (D434), unplugged in the middle of a Convert (P267): it stops at the file under
//! way, and its summary says why once, on top, with how many files were not done. The phones are
//! `mtp::unplugged`'s, the disks folders pulled by `stick::pretend`; the pictures and their names are
//! made up.

use std::path::PathBuf;

use super::*;
use crate::batch_summary::{Outcome, Summary, summary, tests::outcome};
use crate::mtp::unplugged::Plugged;

const THREE: [&str; 3] = ["DCIM/a.png", "DCIM/b.png", "DCIM/c.png"];

fn picture() -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(3, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
    png.into_inner()
}

/// An empty folder of this computer.
fn pc(what: &str) -> (PathBuf, Store) {
    let dir = std::env::temp_dir().join(format!("eyecansee-batch-unplugged-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    (dir, store)
}

/// `paths` of `op` after `job`, into the new folder `dir` of `out`.
fn converted(op: &Store, paths: Vec<String>, (out, dir): (&Store, String), job: Job) -> Arc<Progress> {
    let p = Arc::new(Progress::default());
    let to = Dest { op: out.clone(), dir, create: true, home: false };
    tokio::runtime::Runtime::new().unwrap().block_on(run(op, paths, to, job, p.clone()));
    p
}

/// The summary of `p`, in Italian: why it stopped is on top, in bold, and nowhere else; `left` files
/// were not done, and none is listed.
fn told(p: &Progress, left: usize) -> Summary {
    told_of(p, left, "Il telefono è stato scollegato.")
}

fn told_of(p: &Progress, left: usize, why: &str) -> Summary {
    let i18n = crate::i18n::I18n::new("it");
    let (failed, one) = (p.failed.lock().unwrap(), p.one_pdf.lock().unwrap());
    let o = Outcome { one_pdf: one.as_ref(), ..outcome(&failed, p.saved.lock().unwrap().len(), p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed)) };
    let s = summary(&i18n, "batch-title", &o, "/p/converted".into());
    let top = crate::save_dialogs::headed(why);
    assert_eq!(s.title, "Conversione interrotta");
    assert!(s.warning && s.groups.is_empty() && s.text.starts_with(&format!("{top}\n\n")), "{}", s.text);
    assert_eq!(s.copy.matches("scollegato").count(), 1, "{}", s.copy);
    assert!(s.copy.contains(&format!("{left} file non fatti")), "{}", s.copy);
    s
}

/// The photos of a phone converted into this computer, the cable out as the second is read.
#[test]
fn from_a_phone() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let phone = Plugged::new("convert", &THREE.map(|f| (f, picture())));
    phone.goes_when(|_, path| path.ends_with("b.png"));
    let (dir, out) = pc("from");
    let p = converted(&phone.store, THREE.map(|f| phone.path(f)).to_vec(), (&out, "out/".into()), Job { format: Some(Format::Jpeg), ..Default::default() });
    let there: Vec<_> = std::fs::read_dir(dir.join("out")).unwrap().flatten().map(|e| e.file_name()).collect();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((p.saved.lock().unwrap().clone(), there), (vec!["out/a.jpg".to_string()], vec!["a.jpg".into()]));
    assert!(!phone.asked().is_empty() && phone.asked().iter().all(|a| a.ends_with("b.png")), "{:?}", phone.asked());
    assert_eq!(p.failed.lock().unwrap().len(), 1);
    assert!(told(&p, 2).open.is_some());
}

/// Those of this computer converted into a phone, the cable out as the second is written: the third is
/// not even read. What the phone had begun of the second has no name of a picture: a rest under its
/// hidden name, which goes at the next listing (`Plugged::names`).
#[test]
fn into_a_phone() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let phone = Plugged::new("converted", &[("DCIM/there.png", picture())]);
    phone.goes_when(|what, path| what == "upload" && path.ends_with("b.jpg"));
    let (dir, op) = pc("into");
    std::fs::create_dir_all(dir.join("DCIM")).unwrap();
    THREE.iter().for_each(|f| std::fs::write(dir.join(f), picture()).unwrap());
    let p = converted(&op, THREE.map(String::from).to_vec(), (&phone.store, phone.path("out/")), Job { format: Some(Format::Jpeg), ..Default::default() });
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((p.saved.lock().unwrap().clone(), phone.names("out")), (vec![phone.path("out/a.jpg")], vec!["a.jpg".to_string()]));
    assert_eq!(*p.current.lock().unwrap(), "b.png", "the third begun");
    assert!(!phone.asked().is_empty() && !phone.asked().iter().any(|a| a.contains("c.jpg")), "{:?}", phone.asked());
    told(&p, 2);
}

/// TIFFs of several pages into a phone, a file for each page, the cable out as the second page is
/// written: the third is not even made, nor is the other TIFF begun. The page that arrived stays.
#[test]
fn pages_into_a_phone() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let phone = Plugged::new("pages", &[("DCIM/there.png", picture())]);
    phone.goes_when(|what, path| what == "upload" && path.contains("(page 2)"));
    let (dir, op) = pc("pages");
    let two = ["one.tif", "two.tif"];
    two.iter().for_each(|f| std::fs::write(dir.join(f), pages::tests::tiff(&[(40, 10), (60, 20), (80, 30)])).unwrap());
    let job = Job { format: Some(Format::Jpeg), page: "page".into(), ..Default::default() };
    let p = converted(&op, two.map(String::from).to_vec(), (&phone.store, phone.path("out/")), job);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(phone.names("out"), ["one (page 1).jpg"]);
    assert_eq!(*p.current.lock().unwrap(), "one (page 2).tif", "the third page begun");
    assert!(!phone.asked().is_empty() && !phone.asked().iter().any(|a| a.contains("(page 3)") || a.contains("two")), "{:?}", phone.asked());
    told(&p, 2);
}

/// All in a single PDF: with a part of the pictures there is none, and none of them is done.
#[test]
fn no_pdf_of_a_part() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let phone = Plugged::new("pdf", &THREE.map(|f| (f, picture())));
    phone.goes_when(|_, path| path.ends_with("b.png"));
    let (dir, out) = pc("pdf");
    let job = Job { format: Some(Format::Pdf), one_pdf: Some("all.pdf".into()), ..Default::default() };
    let p = converted(&phone.store, THREE.map(|f| phone.path(f)).to_vec(), (&out, "out/".into()), job);
    let left = std::fs::read_dir(&dir).unwrap().count();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((left, p.done.load(Ordering::Relaxed), p.saved.lock().unwrap().len()), (0, 0, 0), "something made of a part");
    assert!(p.one_pdf.lock().unwrap().is_none());
    assert!(phone.asked().iter().all(|a| a.ends_with("b.png")), "{:?}", phone.asked());
    assert!(told(&p, 3).open.is_none());
}

const DISK: &str = "Il disco è stato scollegato.";

/// Not compressed, and large enough (17.6 MB) for a wait of the stick while it is written.
fn to_tiff() -> Job {
    let options = Options { format: Format::Tiff, tiff: crate::encode::TiffCompression::None, ..Options::default() };
    Job { format: Some(Format::Tiff), options, ..Default::default() }
}

/// `names` of the folder "from" converted into the folder "stick", the disk of the folder `out` pulled
/// out as the large one, "b.bmp", is written there; what is left on it goes to "stick.away".
fn stick_out(what: &str, names: &[&str], out: &str) -> (PathBuf, Arc<Progress>) {
    let (dir, op) = pc(what);
    let real = dir.canonicalize().unwrap();
    for folder in ["from", "stick"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    for name in names {
        let (w, h) = if *name == "b.bmp" { (2800, 2100) } else { (3, 2) };
        image::DynamicImage::new_rgb8(w, h).save(dir.join("from").join(name)).unwrap();
    }
    crate::stick::pretend::plug(&real.join("stick"));
    let disk = real.join(out);
    crate::stick::pretend::at_waits(&real.join("stick"), move || crate::stick::pretend::pull(&disk));
    let p = converted(&op, names.iter().map(|n| format!("from/{n}")).collect(), (&op, "stick/".into()), to_tiff());
    (dir, p)
}

/// D434 (Windows 11, 27/12, twelve pictures: one line right, and nine "no longer there" with no name):
/// the stick they go to, unplugged as the second is written. The third is not tried, the first is whole
/// on the stick, the second has no name of a picture there, and the originals are as they were.
#[test]
#[cfg_attr(windows, ignore = "a folder with an open file is not renamed there")]
fn into_a_disk() {
    let names = ["a.bmp", "b.bmp", "c.bmp"];
    let (dir, p) = stick_out("disk", &names, "stick");
    let there: Vec<_> = std::fs::read_dir(dir.join("stick.away")).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).filter(|n| !n.starts_with('.')).collect();
    let originals = names.map(|n| crate::decode::decode_full(&std::fs::read(dir.join("from").join(n)).unwrap(), n).is_ok());
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((p.saved.lock().unwrap().clone(), there, originals), (vec!["stick/a.tif".to_string()], vec!["a.tif".to_string()], [true; 3]));
    assert_eq!((p.current.lock().unwrap().as_str(), p.failed.lock().unwrap().len()), ("b.bmp", 1), "the third tried");
    told_of(&p, 2, DISK);
}

/// The disk the pictures are read from: what was read already is written whole, and it stops at the next.
#[test]
#[cfg_attr(windows, ignore = "a folder with an open file is not renamed there")]
fn from_a_disk() {
    let (dir, p) = stick_out("from-disk", &["a.bmp", "b.bmp", "c.bmp", "d.bmp"], "from");
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((p.saved.lock().unwrap().len(), p.current.lock().unwrap().as_str()), (2, "c.bmp"), "the fourth tried");
    told_of(&p, 2, DISK);
}

/// One picture alone: the sentence with a name, that of the new file, in its group, as before D434.
#[test]
#[cfg_attr(windows, ignore = "a folder with an open file is not renamed there")]
fn one_picture_into_a_disk() {
    let (dir, p) = stick_out("one", &["b.bmp"], "stick");
    std::fs::remove_dir_all(&dir).unwrap();
    let failed = p.failed.lock().unwrap();
    let said = ["en", "it"].map(|lang| failed.iter().map(|(id, detail)| crate::i18n::I18n::new(lang).error(id, detail)).collect::<Vec<_>>());
    assert_eq!(said, [["\"b.tif\": the disk was disconnected."], ["\"b.tif\": il disco è stato scollegato."]]);
}

/// D459: the folder the new files go into, not made as its stick was pulled out: said on top, no picture
/// tried; with the disk there (a file where the folder's own goes) the error is of the folder, as before.
#[test]
fn a_folder_not_made_on_a_stick_pulled_out_says_the_disk() {
    for pulled in [true, false] {
        let (dir, op) = pc(&format!("made-{pulled}"));
        std::fs::write(dir.join("a.png"), picture()).unwrap();
        std::fs::write(dir.join("b.png"), picture()).unwrap();
        if pulled {
            std::fs::create_dir(dir.join("stick")).unwrap();
            crate::stick::pretend::pull(&op.local_file("stick").unwrap());
        } else {
            std::fs::write(dir.join("stick"), "").unwrap();
        }
        let p = converted(&op, vec!["a.png".into(), "b.png".into()], (&op, "stick/out/".into()), Job { format: Some(Format::Jpeg), ..Default::default() });
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(p.finished.load(Ordering::Relaxed) && p.saved.lock().unwrap().is_empty() && p.current.lock().unwrap().is_empty());
        let failed = p.failed.lock().unwrap().clone();
        assert_eq!(failed.len(), 1, "{failed:?}");
        for (lang, said) in [("en", "The disk was disconnected."), ("it", DISK)] {
            assert_eq!(crate::i18n::I18n::new(lang).error(failed[0].0, &failed[0].1) == said, pulled, "{lang}: {failed:?}");
        }
        if pulled {
            told_of(&p, 2, DISK);
        }
    }
}
