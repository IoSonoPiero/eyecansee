//! Several pictures in one PDF (#22). Every picture is made here: flat greys, each by a made-up
//! camera of its own ("Camera 40"), so that a page says which picture it is.

use std::path::{Path, PathBuf};

use image::{DynamicImage, GrayImage, Luma};

use super::*;
use crate::batch::pages::tests::{broken, tiff};
use crate::batch::pages::{PAGE_NOT_IN_PDF, PAGES_CUT_PDF};
use crate::batch::{Dest, SKIP_INSIDE, SKIP_VIDEO, Size, run};

/// A PNG of `side` × half of it, all `grey`.
fn picture(side: u32, grey: u8) -> Vec<u8> {
    let field = exif::Field { tag: exif::Tag::Model, ifd_num: exif::In::PRIMARY, value: exif::Value::Ascii(vec![format!("Camera {grey}").into_bytes()]) };
    let image = DynamicImage::ImageLuma8(GrayImage::from_pixel(side, side / 2, Luma([grey])));
    Original::with_exif(image, crate::meta::write_exif(&[field], true)).encode(&Options { format: Format::Png, ..Options::default() }).unwrap()
}

/// Two frames, one after the other.
fn animation() -> Vec<u8> {
    let mut bytes = Vec::new();
    let frame = |v| image::Frame::new(image::RgbaImage::from_pixel(8, 8, image::Rgba([v, v, v, 255])));
    image::codecs::gif::GifEncoder::new(&mut bytes).encode_frames([frame(20), frame(200)]).unwrap();
    bytes
}

/// The long side and the camera of the picture of each page: their JPEGs, as they are in the file.
fn pages(pdf: &[u8]) -> Vec<(u32, String)> {
    let (mut out, mut rest) = (Vec::new(), pdf);
    while let Some(at) = crate::binary::find(rest, b"\nstream\n\xff\xd8") {
        let end = at + crate::binary::find(&rest[at..], b"\nendstream").unwrap();
        let jpeg = &rest[at + 8..end];
        let image = crate::decode::decode_full(jpeg, "a.jpg").unwrap();
        let meta = crate::meta::read_file(jpeg, "a.jpg").unwrap();
        let camera = meta.fields.iter().find(|f| f.1 == "meta-model").map(|f| f.2.clone()).unwrap_or_default();
        out.push((image.width().max(image.height()), camera));
        rest = &rest[end..];
    }
    out
}

fn of(side: u32, grey: u8) -> (u32, String) {
    (side, format!("Camera {grey}"))
}

fn one(name: &str) -> Job {
    Job { format: Some(Format::Pdf), one_pdf: Some(name.into()), page: "pagina".into(), ..Job::default() }
}

/// A folder of the test with `files` in it, and its store.
fn place(name: &str, files: &[(&str, Vec<u8>)]) -> (PathBuf, Store) {
    let dir = std::env::temp_dir().join(format!("eyecansee-one-pdf-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    (dir, op)
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// `job` on `paths` of `op`, into the same folder; cancelled once `cancel` of them are done.
fn work(op: &Store, paths: &[&str], job: Job, p: &Arc<Progress>, cancel: Option<usize>) {
    let to = Dest { op: op.clone(), dir: String::new(), create: false, home: false };
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let watch = async {
            if let Some(n) = cancel {
                while p.done.load(Ordering::Relaxed) < n && !p.finished.load(Ordering::Relaxed) {
                    tokio::task::yield_now().await;
                }
                p.cancel.store(true, Ordering::Relaxed);
            }
        };
        tokio::join!(run(op, paths.iter().map(|p| p.to_string()).collect(), to, job, p.clone()), watch);
    });
    assert!(p.finished.load(Ordering::Relaxed));
}

fn count(n: &std::sync::atomic::AtomicUsize) -> usize {
    n.load(Ordering::Relaxed)
}

/// A page for each picture in the order given, not that of the names; the pages of a TIFF one after
/// the other in its place; each with its own metadata.
#[test]
fn every_picture_in_the_order_given() {
    let files = [("a.png", picture(40, 40)), ("b.tif", tiff(&[(60, 60), (80, 80)])), ("c.png", picture(100, 100))];
    let (dir, op) = place("order", &files);
    let p = Arc::new(Progress::default());
    work(&op, &["c.png", "b.tif", "a.png"], one("Fiori.pdf"), &p, None);
    let pdf = std::fs::read(dir.join("Fiori.pdf")).unwrap();
    assert_eq!(names(&dir), ["Fiori.pdf", "a.png", "b.tif", "c.png"], "one new file");
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(pages(&pdf), [of(100, 100), of(60, 60), of(80, 80), of(40, 40)]);
    assert_eq!(p.one_pdf.lock().unwrap().clone(), Some(Ok("Fiori.pdf".into())));
    assert_eq!((count(&p.in_pdf), count(&p.pdf_pages), count(&p.done), p.saved.lock().unwrap().clone()), (3, 4, 3, vec!["Fiori.pdf".to_string()]));
    assert!(p.failed.lock().unwrap().is_empty());
    let before: usize = files.iter().map(|f| f.1.len()).sum();
    assert_eq!(p.sizes(), Some((before as u64, pdf.len() as u64)));
}

/// What cannot be a page is left out and said, one by one, and the PDF is made with the others: a
/// picture that does not open, an animation, a TIFF with a page that does not open or without its
/// end (nothing of it goes in), a video.
#[test]
fn what_does_not_go_in_is_said() {
    let scan = tiff(&[(60, 60), (80, 80)]);
    let last = crate::tiff_file::pages(&mut std::io::Cursor::new(&scan)).unwrap().list[1].at as usize;
    let files = [
        ("a.png", picture(40, 40)),
        ("b.png", b"no picture".to_vec()),
        ("c.gif", animation()),
        ("d.tif", broken(scan.clone(), 1)),
        ("e.tif", scan[..last + 5].to_vec()),
        ("f.mp4", b"no video".to_vec()),
        ("g.png", picture(100, 100)),
    ];
    let (dir, op) = place("said", &files);
    let p = Arc::new(Progress::default());
    work(&op, &files.each_ref().map(|f| f.0), one("Fiori.pdf"), &p, None);
    let pdf = std::fs::read(dir.join("Fiori.pdf")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(pages(&pdf), [of(40, 40), of(100, 100)]);
    let failed: Vec<_> = p.failed.lock().unwrap().iter().map(|(id, d)| (*id, d.split('\u{1}').next().unwrap().to_string())).collect();
    let said = [(crate::fault::NOT_OPENED, "b.png"), (SKIP_INSIDE, "c.gif"), (PAGE_NOT_IN_PDF, "d (pagina 2).tif"), (PAGES_CUT_PDF, "e.tif"), (SKIP_VIDEO, "f.mp4")];
    assert_eq!(failed, said.map(|(id, name)| (id, name.to_string())));
    assert_eq!((count(&p.in_pdf), count(&p.pdf_pages), count(&p.done), p.pages_left_out.lock().unwrap().len()), (2, 2, 7, 0));
}

/// Not one picture: no PDF, and it is said.
#[test]
fn no_picture_no_pdf() {
    let (dir, op) = place("none", &[("a.png", b"no picture".to_vec()), ("b.png", b"nor this".to_vec())]);
    let p = Arc::new(Progress::default());
    work(&op, &["a.png", "b.png"], one("Fiori.pdf"), &p, None);
    assert_eq!(names(&dir), ["a.png", "b.png"]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(p.one_pdf.lock().unwrap().clone(), Some(Err((NOTHING, "Fiori.pdf".into()))));
    assert_eq!((p.failed.lock().unwrap().len(), p.saved.lock().unwrap().len()), (2, 0));
}

/// Cancelled at half, or once the last picture is in: no file, and none of the pictures is done.
#[test]
fn cancelled_nothing_is_written() {
    let files: Vec<_> = (1..=12).map(|n| (format!("{n}.png"), picture(400, 10 * n))).collect();
    let files: Vec<_> = files.iter().map(|(name, bytes)| (name.as_str(), bytes.clone())).collect();
    let paths: Vec<_> = files.iter().map(|f| f.0).collect();
    let (dir, op) = place("cancelled", &files);
    for after in [0, 1, 5] {
        let p = Arc::new(Progress::default());
        work(&op, &paths, one("Fiori.pdf"), &p, Some(after));
        assert_eq!(names(&dir).len(), files.len(), "after {after}: a file left");
        assert_eq!((count(&p.done), count(&p.in_pdf), p.saved.lock().unwrap().len()), (0, 0, 0), "after {after}");
        assert!(p.one_pdf.lock().unwrap().is_none() && p.failed.lock().unwrap().is_empty());
    }
    let (p, job) = (Arc::new(Progress::default()), Arc::new(one("Fiori.pdf")));
    let mut pdf = One::of(&job, &p).unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for path in &paths {
            pdf.add(&op, path, path, &job, &p).await.unwrap();
            p.done.fetch_add(1, Ordering::Relaxed);
        }
        p.cancel.store(true, Ordering::Relaxed);
        pdf.write(&p, &op, "").await;
    });
    assert_eq!((names(&dir).len(), count(&p.done), count(&p.in_pdf)), (files.len(), 0, 0), "after the last");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Cancel reaches the writing, which a slow server makes long.
#[test]
fn cancel_stops_the_writing() {
    let p = Progress::default();
    p.cancel.store(true, Ordering::Relaxed);
    let write = |stop: Stop| async move {
        while !stop.raised() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        "stopped"
    };
    let rt = tokio::runtime::Runtime::new().unwrap();
    assert_eq!(rt.block_on(async { tokio::time::timeout(Duration::from_secs(20), stopped_by(&p, write)).await }), Ok("stopped"));
}

/// A file with that name is never written over: " (2)", and that name is the one said.
#[test]
fn a_name_taken_stays() {
    let (dir, op) = place("taken", &[("a.png", picture(40, 40)), ("b.png", picture(60, 60)), ("Fiori.pdf", b"another file".to_vec())]);
    let p = Arc::new(Progress::default());
    work(&op, &["a.png", "b.png"], one("Fiori.pdf"), &p, None);
    let there = std::fs::read(dir.join("Fiori.pdf")).unwrap();
    let new = std::fs::read(dir.join("Fiori (2).pdf")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!((there.as_slice(), pages(&new).len()), (&b"another file"[..], 2));
    assert_eq!(p.one_pdf.lock().unwrap().clone(), Some(Ok("Fiori (2).pdf".into())));
}

/// Past the limit: not made, said with its name, and what is left is not even read. A page alone,
/// the sum of the pages, and those of a TIFF.
#[test]
fn past_the_limit_no_pdf() {
    let (dir, op) = place("limit", &[("a.png", picture(40, 40)), ("b.tif", tiff(&[(60, 60), (80, 80), (90, 90)]))]);
    let job = Arc::new(one("Fiori.pdf"));
    let rt = tokio::runtime::Runtime::new().unwrap();
    let weight = {
        let p = Arc::new(Progress::default());
        let mut pdf = One::of(&job, &p).unwrap();
        rt.block_on(pdf.add(&op, "a.png", "a.png", &job, &p)).unwrap();
        let one = pdf.doc.len();
        rt.block_on(pdf.add(&op, "b.tif", "b.tif", &job, &p)).unwrap();
        (one, pdf.doc.len())
    };
    // Not even the first; the first and not the TIFF, nor when only what describes its last page
    // has no room; all of them but for the end of the file.
    for (limit, images) in [(10, 0), (weight.0 + 10, 1), (weight.1 - 600, 1), (weight.1, 2)] {
        let p = Arc::new(Progress::default());
        let mut pdf = One { doc: Document::within(limit), ..One::of(&job, &p).unwrap() };
        for path in ["a.png", "b.tif", "missing.png"].iter().take(if images == 2 { 2 } else { 3 }) {
            rt.block_on(pdf.add(&op, path, path, &job, &p)).unwrap();
        }
        assert_eq!(pdf.images, images, "limit {limit}");
        rt.block_on(pdf.write(&p, &op, ""));
        assert_eq!(p.one_pdf.lock().unwrap().clone(), Some(Err((TOO_LARGE, "Fiori.pdf".into()))));
        assert_eq!((names(&dir).len(), p.saved.lock().unwrap().len(), count(&p.in_pdf)), (2, 0, 0), "limit {limit}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A PDF for each file past the limit is said with the name of the PDF, another error with that of
/// the file it is made of.
#[test]
fn why_a_pdf_of_its_own_was_not_made() {
    assert_eq!(refused("a.pdf", "a.png", pdf::PAST_LIMIT.to_string()), (TOO_LARGE, "a.pdf".to_string()));
    let (id, detail) = refused("a.pdf", "a.png", pdf::TOO_LARGE.to_string());
    let said = crate::i18n::I18n::new("en").error(id, &detail);
    assert!(said.starts_with("a.png") && said.contains("too large for a PDF"), "{said}");
}

/// The limit is the largest PDF the program opens.
#[test]
#[cfg(feature = "pdf")]
fn the_limit_is_what_the_engine_opens() {
    assert_eq!(pdf::LIMIT as u64, crate::pdf_engine::MAX_FILE);
}

/// A folder that cannot be written: no PDF, with why.
#[test]
#[cfg(unix)]
fn a_folder_read_only() {
    use std::os::unix::fs::PermissionsExt;
    // Not as root, who writes anyway (the CI's container).
    // SAFETY: geteuid has no failure and no side effects.
    if unsafe { libc::geteuid() } == 0 {
        return;
    }
    let (dir, op) = place("closed", &[("a.png", picture(40, 40)), ("b.png", picture(60, 60))]);
    let allow = |mode| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
    allow(0o555);
    let p = Arc::new(Progress::default());
    work(&op, &["a.png", "b.png"], one("Fiori.pdf"), &p, None);
    let there = names(&dir);
    allow(0o755);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(there, ["a.png", "b.png"]);
    let Some(Err((id, detail))) = p.one_pdf.lock().unwrap().clone() else { panic!("made") };
    assert!(crate::i18n::I18n::new("it").error(id, &detail).starts_with("Accesso negato"), "{id} {detail}");
    assert_eq!((count(&p.in_pdf), p.saved.lock().unwrap().len()), (0, 0));
}

/// A disk that fills up while the PDF is written: nothing of it stays, and why is said. A real
/// one, of 64 KB, in a namespace of its own:
/// `unshare --user --map-root-user --mount <test program> --ignored --exact <this test>`.
#[test]
#[cfg(target_os = "linux")]
#[ignore = "mounts a made-up disk: run inside unshare"]
fn a_disk_full_leaves_nothing_live() {
    let (dir, op) = place("full", &[]);
    let mounted = std::process::Command::new("mount").args(["-t", "tmpfs", "-o", "size=64k", "made-up"]).arg(&dir).status().unwrap();
    assert!(mounted.success(), "inside unshare?");
    // Noise, that no JPEG makes small: a page of it is larger than the room left.
    let mut seed = 1u32;
    let noise = GrayImage::from_fn(200, 100, |_, _| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        Luma([(seed >> 24) as u8])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    noise.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    std::fs::write(dir.join("a.png"), bytes.into_inner()).unwrap();
    let p = Arc::new(Progress::default());
    work(&op, &["a.png"; 8], one("Fiori.pdf"), &p, None);
    assert_eq!(names(&dir), ["a.png"], "something of the PDF left");
    let Some(Err((id, detail))) = p.one_pdf.lock().unwrap().clone() else { panic!("made") };
    let said = crate::i18n::I18n::new("en").error(id, &detail);
    println!("{said}");
    assert!(said.starts_with("There is no space left"), "{said}");
    assert!(std::process::Command::new("umount").arg(&dir).status().unwrap().success());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A name the destination cannot hold is said before any picture is read.
#[test]
fn a_name_not_for_windows() {
    let (dir, op) = place("windows", &[("a.png", picture(40, 40))]);
    let p = Arc::new(Progress::default());
    p.to_windows.store(true, Ordering::Relaxed);
    work(&op, &["a.png", "missing.png"], one("Mare 12:30.pdf"), &p, None);
    assert_eq!(names(&dir), ["a.png"]);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(p.one_pdf.lock().unwrap().clone(), Some(Err((crate::fault::NAME_NOT_HERE, "Mare 12:30.pdf".into()))));
    assert!(p.failed.lock().unwrap().is_empty(), "read all the same");
}

/// The name typed, with or without its extension.
#[test]
fn the_name_typed() {
    let cases = [("Fiori", "Fiori.pdf"), (" Fiori.PDF ", "Fiori.pdf"), ("Beach 12.30", "Beach 12.30.pdf"), ("è.pdf", "è.pdf"), ("aèpdf", "aèpdf.pdf"), ("pdf", "pdf.pdf")];
    for (typed, name) in cases {
        assert_eq!(file_name(typed).as_deref(), Some(name), "{typed:?}");
    }
    for empty in ["", "  ", ".pdf", " .PDF"] {
        assert_eq!(file_name(empty), None, "{empty:?}");
    }
}

/// Without the one PDF, a PDF for each file: of a TIFF with all its pages, turned and resized as
/// the job asks, or with none.
#[test]
fn a_pdf_for_each_file() {
    let scan = tiff(&[(60, 60), (80, 80), (100, 100)]);
    let (dir, op) = place("each", &[("a.png", picture(40, 40)), ("scan.tif", scan.clone()), ("bad.tif", broken(scan, 2))]);
    let p = Arc::new(Progress::default());
    let job = Job { one_pdf: None, size: Size::Percent(50), tag: " (50%)".into(), ..one("") };
    work(&op, &["a.png", "scan.tif", "bad.tif"], job, &p, None);
    let read = |name: &str| pages(&std::fs::read(dir.join(name)).unwrap());
    assert_eq!(p.saved.lock().unwrap().clone(), ["a (50%).pdf", "scan (50%).pdf"]);
    assert_eq!((read("a (50%).pdf"), read("scan (50%).pdf")), (vec![of(20, 40)], vec![of(30, 60), of(40, 80), of(50, 100)]));
    assert_eq!(names(&dir).len(), 5);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(p.failed.lock().unwrap().clone(), [(PAGE_NOT_IN_PDF, "bad (pagina 3).tif".to_string())]);
    assert!(p.one_pdf.lock().unwrap().is_none());
}

/// The one PDF as poppler reads it: sound, as many pages as pictures, in their order.
#[test]
#[ignore = "needs poppler (pdfinfo, pdfimages, pdftoppm)"]
fn one_pdf_read_by_poppler_live() {
    let files = [("a.png", picture(400, 40)), ("b.tif", tiff(&[(600, 90), (800, 140)])), ("c.png", picture(1000, 200)), ("d.png", b"no picture".to_vec())];
    let (dir, op) = place("poppler", &files);
    let p = Arc::new(Progress::default());
    work(&op, &["c.png", "d.png", "b.tif", "a.png"], one("Fiori.pdf"), &p, None);
    let poppler = |tool: &str, args: &[&str]| {
        let out = std::process::Command::new(tool).args(args).current_dir(&dir).output().unwrap_or_else(|e| panic!("{tool}: {e}"));
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success() && said.is_empty(), "{tool} {args:?}: {said}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let info = poppler("pdfinfo", &["Fiori.pdf"]);
    assert!(info.lines().any(|l| l.starts_with("Pages:") && l.ends_with(" 4")), "{info}");
    let list = poppler("pdfimages", &["-list", "Fiori.pdf"]);
    let pictures: Vec<Vec<&str>> = list.lines().skip(2).map(|l| l.split_whitespace().collect()).collect();
    assert_eq!(pictures.iter().map(|c| (c[0], c[3])).collect::<Vec<_>>(), [("1", "1000"), ("2", "600"), ("3", "800"), ("4", "400")], "{list}");
    poppler("pdftoppm", &["-r", "50", "-png", "Fiori.pdf", "page"]);
    for (n, grey) in [200u8, 90, 140, 40].into_iter().enumerate() {
        let drawn = image::open(dir.join(format!("page-{}.png", n + 1))).unwrap().to_luma8();
        let middle = drawn.get_pixel(drawn.width() / 2, drawn.height() / 2)[0];
        assert!(middle.abs_diff(grey) <= 3, "page {}: {middle}, wanted {grey}", n + 1);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
