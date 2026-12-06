//! Tests with PDFs made here. hayro draws them; PDFium too in the `#[ignore]` test, given the
//! folder of its library in `EYECANSEE_PDFIUM_DIR`.

use super::*;
use crate::pages::{MAX_SIDE, fit};
use std::path::{Path, PathBuf};

/// A page: its size in points, its /Rotate and the colour that fills it (0 to 1).
struct Page(f32, f32, u32, [f32; 3]);

/// A PDF with `pages`, each filled with its colour.
fn make_pdf(pages: &[Page]) -> Vec<u8> {
    let n = pages.len();
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + 2 * i)).collect();
    let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_string(), format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" "))];
    for (i, Page(w, h, rotate, [r, g, b])) in pages.iter().enumerate() {
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Rotate {rotate} /Contents {} 0 R >>", 4 + 2 * i));
        let content = format!("{r} {g} {b} rg 0 0 {w} {h} re f");
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    }
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        pdf.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    pdf
}

/// A folder of the test's own, removed at the end.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("ecs-pdf-engine-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const RED: [f32; 3] = [1.0, 0.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 1.0];

fn three_pages() -> Vec<u8> {
    make_pdf(&[Page(595.0, 842.0, 0, RED), Page(842.0, 595.0, 0, BLUE), Page(595.0, 842.0, 90, RED)])
}

fn pixel(a: &Answer, x: u32, y: u32) -> [u8; 4] {
    let Answer::Image { width, rgba, .. } = a else { panic!("not an image: {a:?}") };
    let i = (y * width + x) as usize * 4;
    rgba[i..i + 4].try_into().unwrap()
}

fn size(a: &Answer) -> (u32, u32) {
    match a {
        Answer::Image { width, height, .. } => (*width, *height),
        a => panic!("not an image: {a:?}"),
    }
}

/// What both engines must do with the same files.
fn pages_drawn(pages: &mut Pages, dir: &Dir, engine: &str) {
    let pdf = dir.file("three.pdf", &three_pages());
    assert_eq!(pages.count(&pdf), Answer::Pages(3));
    let a = pages.render(&pdf, 0, 200);
    assert!(matches!(a, Answer::Image { engine: e, .. } if e == engine), "{a:?}");
    // A4 upright: 200 pixels high, its width in proportion.
    assert_eq!(size(&a), (141, 200));
    assert_eq!(pixel(&a, 70, 100), [255, 0, 0, 255]);
    let Answer::Image { rgba, .. } = &a else { unreachable!() };
    assert!(rgba.chunks(4).all(|p| p[3] == 255), "every pixel opaque");
    let b = pages.render(&pdf, 1, 200);
    assert_eq!(size(&b), (200, 141));
    assert_eq!(pixel(&b, 100, 70), [0, 0, 255, 255]);
    // /Rotate 90 turns an upright page on its side.
    assert_eq!(size(&pages.render(&pdf, 2, 200)), (200, 141));
    assert!(matches!(pages.render(&pdf, 3, 200), Answer::Error(Code::Page, _)));
    // The size asked has a ceiling.
    assert_eq!(size(&pages.render(&pdf, 1, u32::MAX)).0, MAX_SIDE);
    assert_eq!(size(&pages.render(&pdf, 1, 0)), (1, 1));
}

#[test]
fn hayro_draws_the_pages() {
    let dir = Dir::new("hayro");
    pages_drawn(&mut Pages::new(None), &dir, "hayro");
}

#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn pdfium_draws_the_pages() {
    let dir = Dir::new("pdfium");
    let lib = std::env::var_os("EYECANSEE_PDFIUM_DIR").expect("EYECANSEE_PDFIUM_DIR");
    let mut pages = Pages::new(Some(Path::new(&lib)));
    assert!(pages.has_pdfium());
    pages_drawn(&mut pages, &dir, "pdfium");
    // A file without its cross-reference table: PDFium refuses it, hayro draws it.
    let mut no_xref = three_pages();
    let at = no_xref.windows(6).rposition(|w| w == b"\nxref\n").unwrap();
    no_xref.truncate(at + 1);
    no_xref.extend_from_slice(b"%%EOF\n");
    let no_xref = dir.file("no-xref.pdf", &no_xref);
    let a = pages.render(&no_xref, 0, 200);
    assert!(matches!(a, Answer::Image { engine: "hayro", .. }), "{a:?}");
    // What PDFium does not open, hayro does not either here: the error is PDFium's.
    let junk = dir.file("junk.pdf", b"%PDF-1.4\nnot really");
    assert!(matches!(pages.count(&junk), Answer::Error(Code::Open, _)));
}

#[test]
fn bad_files_are_errors() {
    let dir = Dir::new("bad");
    let mut pages = Pages::new(None);
    assert!(matches!(pages.count(&dir.0.join("missing.pdf")), Answer::Error(Code::Read, _)));
    let junk = dir.file("junk.pdf", b"this is not a PDF at all");
    assert!(matches!(pages.render(&junk, 0, 100), Answer::Error(Code::Open, _)));
    let mut cut = three_pages();
    cut.truncate(cut.len() / 3);
    let cut = dir.file("cut.pdf", &cut);
    // Either opened as far as it goes or refused, never a panic.
    let a = pages.render(&cut, 0, 100);
    assert!(!matches!(a, Answer::Error(Code::Panic, _)), "{a:?}");
}

#[test]
fn odd_page_sizes() {
    let dir = Dir::new("odd");
    let mut pages = Pages::new(None);
    // A huge page is drawn at the size asked; a very long one keeps one pixel of width.
    let huge = dir.file("huge.pdf", &make_pdf(&[Page(14400.0, 14400.0, 0, RED), Page(1.0, 14400.0, 0, BLUE)]));
    assert_eq!(size(&pages.render(&huge, 0, 300)), (300, 300));
    assert_eq!(size(&pages.render(&huge, 1, 300)), (1, 300));
    assert!(matches!(fit(0.0, 10.0, 100.0), Err(Answer::Error(Code::Size, _))));
    assert!(matches!(fit(f32::NAN, 10.0, 100.0), Err(Answer::Error(Code::Size, _))));
}

#[test]
fn a_changed_file_is_read_again() {
    let dir = Dir::new("changed");
    let mut pages = Pages::new(None);
    let pdf = dir.file("a.pdf", &three_pages());
    assert_eq!(pages.count(&pdf), Answer::Pages(3));
    std::fs::write(&pdf, make_pdf(&[Page(100.0, 100.0, 0, RED)])).unwrap();
    assert_eq!(pages.count(&pdf), Answer::Pages(1));
}

#[test]
fn requests_are_read() {
    let mut input: &[u8] = b"pages 5\na.pdfrender 2 300 9\nb\nc d.pdfrender x 3 1\nzpages 99999999\n";
    let mut next = || protocol::read_request(&mut input);
    assert_eq!(next(), Some(Ok(Request::Pages("a.pdf".into()))));
    // A line end inside the path is part of it.
    assert_eq!(next(), Some(Ok(Request::Render { path: "b\nc d.pdf".into(), page: 2, max_side: 300 })));
    assert!(matches!(next(), Some(Err(_))));
    assert!(matches!(next(), Some(Err(_))));
    // The input ended halfway through the last one.
    assert_eq!(next(), None);
}

#[test]
fn answers_are_written() {
    let mut out = Vec::new();
    protocol::write_answer(&mut out, &Answer::Pages(7)).unwrap();
    protocol::write_answer(&mut out, &Answer::Image { width: 1, height: 1, engine: "hayro", rgba: vec![1, 2, 3, 4] }).unwrap();
    protocol::write_answer(&mut out, &Answer::Error(Code::Open, "two\nlines".into())).unwrap();
    assert_eq!(out, b"pages 7\nimage 1 1 hayro\n\x01\x02\x03\x04error open two lines\n");
}

#[test]
fn a_panic_is_an_answer() {
    let mut pages = Pages::new(None);
    let a = answer(&mut pages, Ok(Request::Render { path: "/".into(), page: 0, max_side: 10 }));
    // A folder cannot be read as a file: an error, not a panic, and the engine goes on.
    assert!(matches!(a, Answer::Error(Code::Read, _)), "{a:?}");
    assert!(matches!(answer(&mut pages, Err("x".into())), Answer::Error(Code::Request, _)));
    std::panic::set_hook(Box::new(|_| {}));
    let caught = std::panic::catch_unwind(|| panic!("boom"));
    let _ = std::panic::take_hook();
    assert!(caught.is_err());
}

#[test]
fn a_page_too_long_ends_the_engine() {
    let busy = Mutex::new(Some(Instant::now()));
    let out = Mutex::new(Vec::new());
    let ended = std::sync::atomic::AtomicBool::new(false);
    watchdog(&busy, &out, Duration::from_millis(200), || ended.store(true, std::sync::atomic::Ordering::SeqCst));
    assert!(ended.load(std::sync::atomic::Ordering::SeqCst));
    assert_eq!(out.into_inner().unwrap(), b"error timeout 0 s\n");
}
