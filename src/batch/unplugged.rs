//! A phone unplugged in the middle of a Convert (P267): it stops at the file under way, and its
//! summary says why once, on top, with how many files were not done. The phones are
//! `mtp::unplugged`'s; the pictures and their names are made up.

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
    let i18n = crate::i18n::I18n::new("it");
    let (failed, one) = (p.failed.lock().unwrap(), p.one_pdf.lock().unwrap());
    let o = Outcome { one_pdf: one.as_ref(), ..outcome(&failed, p.saved.lock().unwrap().len(), p.done.load(Ordering::Relaxed), p.total.load(Ordering::Relaxed)) };
    let s = summary(&i18n, "batch-title", &o, "/p/converted".into());
    let top = crate::save_dialogs::headed(&i18n.error_md(crate::mtp::DISCONNECTED, ""));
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
