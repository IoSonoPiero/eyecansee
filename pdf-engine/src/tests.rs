//! Tests with PDFs made here. hayro draws them; PDFium too in the `#[ignore]` test, given the
//! folder of its library in `EYECANSEE_PDFIUM_DIR`.

use super::*;
use crate::pages::{MAX_SIDE, fit};
use crate::protocol::FoundPage;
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
    pdf_of(&objects)
}

/// A PDF of these objects, numbered from 1, the first its catalog.
pub(crate) fn pdf_of(objects: &[String]) -> Vec<u8> {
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

pub(crate) fn three_pages() -> Vec<u8> {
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
    let a = pages.render(&pdf, 0, 200, None);
    assert!(matches!(a, Answer::Image { engine: e, .. } if e == engine), "{a:?}");
    // A4 upright: 200 pixels high, its width in proportion.
    assert_eq!(size(&a), (141, 200));
    assert_eq!(pixel(&a, 70, 100), [255, 0, 0, 255]);
    let Answer::Image { rgba, .. } = &a else { unreachable!() };
    assert!(rgba.chunks(4).all(|p| p[3] == 255), "every pixel opaque");
    let b = pages.render(&pdf, 1, 200, None);
    assert_eq!(size(&b), (200, 141));
    assert_eq!(pixel(&b, 100, 70), [0, 0, 255, 255]);
    // /Rotate 90 turns an upright page on its side.
    assert_eq!(size(&pages.render(&pdf, 2, 200, None)), (200, 141));
    assert!(matches!(pages.render(&pdf, 3, 200, None), Answer::Error(Code::Page, _)));
    // The size asked has a ceiling.
    assert_eq!(size(&pages.render(&pdf, 1, u32::MAX, None)).0, MAX_SIDE);
    assert_eq!(size(&pages.render(&pdf, 1, 0, None)), (1, 1));
    sizes_told(pages, dir);
}

/// The sizes of the pages, without drawing them: as drawn, turned by /Rotate.
fn sizes_told(pages: &mut Pages, dir: &Dir) {
    let mixed = [Page(595.0, 842.0, 0, RED), Page(842.0, 595.0, 0, BLUE), Page(595.0, 842.0, 90, RED), Page(612.5, 1008.25, 180, BLUE), Page(200.0, 100.0, 270, RED)];
    let pdf = dir.file("mixed.pdf", &make_pdf(&mixed));
    let want = vec![(595.0, 842.0), (842.0, 595.0), (842.0, 595.0), (612.5, 1008.25), (100.0, 200.0)];
    assert_eq!(pages.sizes(&pdf), Answer::Sizes(want));
    // The same proportions as the pages drawn.
    assert_eq!(size(&pages.render(&pdf, 4, 200, None)), (100, 200));
    assert!(matches!(pages.sizes(&dir.0.join("missing.pdf")), Answer::Error(Code::Read, _)));
    let junk = dir.file("junk-sizes.pdf", b"this is not a PDF at all");
    assert!(matches!(pages.sizes(&junk), Answer::Error(Code::Open, _)));
}

/// A PDF of `n` pages of four sizes, one in three turned: opened, then measured, with the times.
fn many_pages_measured(pages: &mut Pages, dir: &Dir, n: usize) {
    let list: Vec<Page> = (0..n).map(|i| Page(400.0 + (i % 4) as f32 * 100.0, 800.0, if i % 3 == 0 { 90 } else { 0 }, RED)).collect();
    let pdf = dir.file("many.pdf", &make_pdf(&list));
    let t = Instant::now();
    assert_eq!(pages.count(&pdf), Answer::Pages(n as u32));
    let opened = t.elapsed();
    let t = Instant::now();
    let Answer::Sizes(sizes) = pages.sizes(&pdf) else { panic!("no sizes") };
    let measured = t.elapsed();
    eprintln!("{n} pages: opened in {opened:?}, measured in {measured:?}");
    assert_eq!(sizes.len(), n);
    for (i, s) in sizes.iter().enumerate() {
        let w = 400.0 + (i % 4) as f32 * 100.0;
        assert_eq!(*s, if i % 3 == 0 { (800.0, w) } else { (w, 800.0) }, "page {i}");
    }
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
    let a = pages.render(&no_xref, 0, 200, None);
    assert!(matches!(a, Answer::Image { engine: "hayro", .. }), "{a:?}");
    // What PDFium does not open, hayro does not either here: the error is PDFium's.
    let junk = dir.file("junk.pdf", b"%PDF-1.4\nnot really");
    assert!(matches!(pages.count(&junk), Answer::Error(Code::Open, _)));
    // Measured by hayro too, when PDFium does not open the file.
    let Answer::Sizes(sizes) = pages.sizes(&no_xref) else { panic!("no sizes") };
    assert_eq!(sizes, [(595.0, 842.0), (842.0, 595.0), (842.0, 595.0)]);
    many_pages_measured(&mut pages, &dir, 500);
}

#[test]
fn hayro_measures_many_pages() {
    let dir = Dir::new("hayro-many");
    many_pages_measured(&mut Pages::new(None), &dir, 500);
}

#[test]
fn bad_files_are_errors() {
    let dir = Dir::new("bad");
    let mut pages = Pages::new(None);
    assert!(matches!(pages.count(&dir.0.join("missing.pdf")), Answer::Error(Code::Read, _)));
    let junk = dir.file("junk.pdf", b"this is not a PDF at all");
    assert!(matches!(pages.render(&junk, 0, 100, None), Answer::Error(Code::Open, _)));
    let mut cut = three_pages();
    cut.truncate(cut.len() / 3);
    let cut = dir.file("cut.pdf", &cut);
    // Either opened as far as it goes or refused, never a panic.
    let a = pages.render(&cut, 0, 100, None);
    assert!(!matches!(a, Answer::Error(Code::Panic, _)), "{a:?}");
}

#[test]
fn odd_page_sizes() {
    let dir = Dir::new("odd");
    let mut pages = Pages::new(None);
    // A huge page is drawn at the size asked; a very long one keeps one pixel of width.
    let huge = dir.file("huge.pdf", &make_pdf(&[Page(14400.0, 14400.0, 0, RED), Page(1.0, 14400.0, 0, BLUE)]));
    assert_eq!(size(&pages.render(&huge, 0, 300, None)), (300, 300));
    assert_eq!(size(&pages.render(&huge, 1, 300, None)), (1, 300));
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

/// A "PDF" that is not a file (a FIFO here; a link to a device alike) is refused at once, not
/// read: with no one writing, reading it would wait for ever, and a device may never end.
#[cfg(unix)]
#[test]
fn what_is_not_a_file_is_not_read() {
    let dir = Dir::new("not-a-file");
    let fifo = dir.0.join("fifo.pdf");
    assert!(std::process::Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let (tx, rx) = std::sync::mpsc::channel();
    let path = fifo.clone();
    let reader = std::thread::spawn(move || {
        let _ = tx.send(Pages::new(None).count(&path));
    });
    let got = rx.recv_timeout(Duration::from_secs(2));
    // Lets a reader waiting go, as many times as it opens the FIFO again: opened for writing (not
    // waiting for a reader, O_NONBLOCK) and closed, the FIFO ends.
    while !reader.is_finished() {
        use std::os::unix::fs::OpenOptionsExt;
        drop(std::fs::OpenOptions::new().write(true).custom_flags(0o4000).open(&fifo));
        std::thread::sleep(Duration::from_millis(20));
    }
    reader.join().unwrap();
    let got = got.expect("the FIFO read: still waiting after 2 s");
    assert!(matches!(got, Answer::Error(Code::Read, _)), "{got:?}");
}

/// A file read whole has a ceiling, also when it grows after it was measured.
#[test]
fn a_file_is_read_up_to_a_ceiling() {
    let dir = Dir::new("ceiling");
    let pdf = dir.file("a.pdf", &three_pages());
    let len = std::fs::metadata(&pdf).unwrap().len();
    assert_eq!(pages::read_file(&pdf, len).map(|b| b.len() as u64), Ok(len));
    assert!(matches!(pages::read_file(&pdf, len - 1), Err(Answer::Error(Code::Size, _))));
}

/// PM.3: the oldest file open is let go before a new one is read, not after (a fourth file was
/// read whole with three held in memory); and the files open together hold at most `kept_bytes`.
#[test]
fn room_is_made_before_a_file_is_opened() {
    let dir = Dir::new("room");
    let files: Vec<PathBuf> = (0..4).map(|i| dir.file(&format!("{i}.pdf"), &three_pages())).collect();
    let mut pages = Pages::new(None);
    for f in &files[..3] {
        assert_eq!(pages.count(f), Answer::Pages(3));
    }
    let junk = dir.file("junk.pdf", b"this is not a PDF at all");
    assert!(matches!(pages.count(&junk), Answer::Error(Code::Open, _)));
    assert_eq!(pages.open_files(), [files[1].as_path(), files[2].as_path()], "the oldest let go first");
    // Room for two of them: a third lets the oldest go.
    let len = std::fs::metadata(&files[0]).unwrap().len();
    let mut pages = Pages::keeping(2 * len);
    for f in &files {
        assert_eq!(pages.count(f), Answer::Pages(3));
    }
    assert_eq!(pages.open_files(), [files[2].as_path(), files[3].as_path()]);
    // One used again is the newest, the other goes first.
    assert_eq!(pages.count(&files[2]), Answer::Pages(3));
    assert_eq!(pages.count(&files[0]), Answer::Pages(3));
    assert_eq!(pages.open_files(), [files[2].as_path(), files[0].as_path()]);
}

/// R2P.2 (audit 8/12): hayro opened later on a file already open (a page PDFium cannot draw or
/// measure) holds the file once more: room is made for it too, the oldest file let go, the file
/// asked kept. A file open with no engine stands in here for one PDFium holds and cannot draw.
#[test]
fn room_is_made_before_hayro_opens_a_file_later() {
    let dir = Dir::new("room-hayro");
    let files: Vec<PathBuf> = (0..3).map(|i| dir.file(&format!("{i}.pdf"), &three_pages())).collect();
    let len = std::fs::metadata(&files[0]).unwrap().len();
    let mut pages = Pages::keeping(2 * len);
    for f in &files[..2] {
        assert_eq!(pages.count(f), Answer::Pages(3));
    }
    pages.open_without_engine(&files[2]);
    assert_eq!(size(&pages.render(&files[2], 0, 200, None)), (141, 200));
    assert_eq!(pages.open_files(), [files[1].as_path(), files[2].as_path()], "the oldest let go first");
    assert!(pages.held() <= 2 * len, "{} bytes held", pages.held());
    // The same through the sizes.
    pages.open_without_engine(&files[0]);
    assert!(matches!(pages.sizes(&files[0]), Answer::Sizes(s) if s.len() == 3));
    assert_eq!(pages.open_files(), [files[2].as_path(), files[0].as_path()]);
    assert!(pages.held() <= 2 * len, "{} bytes held", pages.held());
}

/// Z8.2 (audit 8/12): a file open that hayro will not open lets the other files go once, when
/// hayro first tries it, not again at every page asked (nor is it read again each time).
#[test]
fn a_file_hayro_will_not_open_makes_room_once() {
    let dir = Dir::new("room-hayro-no");
    let files: Vec<PathBuf> = (0..2).map(|i| dir.file(&format!("{i}.pdf"), &three_pages())).collect();
    let junk = dir.file("junk.pdf", b"this is not a PDF at all");
    let len = std::fs::metadata(&files[0]).unwrap().len();
    let mut pages = Pages::keeping(2 * len);
    for f in &files {
        assert_eq!(pages.count(f), Answer::Pages(3));
    }
    pages.open_without_engine(&junk);
    assert!(matches!(pages.render(&junk, 0, 200, None), Answer::Error(Code::Open, _)));
    assert_eq!(pages.open_files(), [files[1].as_path(), junk.as_path()], "room made for hayro's try");
    assert_eq!(pages.count(&files[0]), Answer::Pages(3));
    assert!(matches!(pages.render(&junk, 1, 200, None), Answer::Error(Code::Open, _)));
    assert_eq!(pages.open_files(), [files[1].as_path(), files[0].as_path(), junk.as_path()], "tried once already");
    // The same through the sizes.
    assert_eq!(pages.sizes(&junk), Answer::Sizes(Vec::new()));
    assert_eq!(pages.open_files(), [files[1].as_path(), files[0].as_path(), junk.as_path()]);
}

#[test]
fn requests_are_read() {
    let mut input: &[u8] = b"pages 5\na.pdfrender 2 300 9\nb\nc d.pdfsizes 5\ns.pdfrender x 3 1\nzpages 99999999\n";
    let mut next = || protocol::read_request(&mut input);
    assert_eq!(next(), Some(Ok(Request::Pages("a.pdf".into()))));
    // A line end inside the path is part of it.
    assert_eq!(next(), Some(Ok(Request::Render { path: "b\nc d.pdf".into(), page: 2, max_side: 300, hidden: None })));
    assert_eq!(next(), Some(Ok(Request::Sizes("s.pdf".into()))));
    assert!(matches!(next(), Some(Err(_))));
    assert!(matches!(next(), Some(Err(_))));
    // The input ended halfway through the last one.
    assert_eq!(next(), None);
}

/// What a newer EyeCanSee counts on to know an older engine: a request not known is answered
/// `error request unknown request …`, and the request after it is read (engine 1.0 does the same).
#[test]
fn an_unknown_request_is_an_error_and_the_next_is_read() {
    let mut input: &[u8] = b"shapes 2 5\na.pdfpages 5\nb.pdf";
    let mut pages = Pages::new(None);
    let first = answer(&mut pages, protocol::read_request(&mut input).unwrap());
    let mut out = Vec::new();
    protocol::write_answer(&mut out, &first).unwrap();
    assert!(out.starts_with(b"error request unknown request "), "{}", String::from_utf8_lossy(&out));
    assert_eq!(protocol::read_request(&mut input), Some(Ok(Request::Pages("b.pdf".into()))));
}

#[test]
fn answers_are_written() {
    let mut out = Vec::new();
    protocol::write_answer(&mut out, &Answer::Pages(7)).unwrap();
    protocol::write_answer(&mut out, &Answer::Image { width: 1, height: 1, engine: "hayro", rgba: vec![1, 2, 3, 4] }).unwrap();
    protocol::write_answer(&mut out, &Answer::Error(Code::Open, "two\nlines".into())).unwrap();
    // A size that is not one is written as 0 0.
    protocol::write_answer(&mut out, &Answer::Sizes(vec![(595.0, 841.89), (f32::NAN, 3.0), (-1.0, f32::INFINITY)])).unwrap();
    protocol::write_answer(&mut out, &Answer::Sizes(Vec::new())).unwrap();
    assert_eq!(out, b"pages 7\nimage 1 1 hayro\n\x01\x02\x03\x04error open two lines\nsizes 3\n595 841.89\n0 3\n0 0\nsizes 0\n");
}

/// A panic while answering is answered as an error with its words, the files open are forgotten
/// (one may be half done), and the engine goes on; an error is an error, not a panic.
#[test]
fn a_panic_is_an_answer() {
    let dir = Dir::new("panic");
    let pdf = dir.file("a.pdf", &three_pages());
    let mut pages = Pages::new(None);
    let request = || Ok(Request::Pages(pdf.clone()));
    let a = answer_with(&mut pages, request(), |pages, r| {
        assert_eq!(respond(pages, r), Answer::Pages(3));
        assert_eq!(pages.open_files().len(), 1);
        panic!("boom")
    });
    assert_eq!(a, Answer::Error(Code::Panic, "boom".into()));
    assert!(pages.open_files().is_empty(), "the files open kept after a panic");
    let a = answer_with(&mut pages, request(), |_, _| panic!("page {}", 7));
    assert_eq!(a, Answer::Error(Code::Panic, "page 7".into()));
    assert_eq!(answer(&mut pages, request()), Answer::Pages(3), "the engine goes on");
    // A folder cannot be read as a file: an error, not a panic.
    let a = answer(&mut pages, Ok(Request::Render { path: "/".into(), page: 0, max_side: 10, hidden: None }));
    assert!(matches!(a, Answer::Error(Code::Read, _)), "{a:?}");
    assert!(matches!(answer(&mut pages, Err("x".into())), Answer::Error(Code::Request, _)));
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

#[test]
fn text_requests_are_read() {
    let mut input: &[u8] = b"chars 4 5\na.pdftext 1 20 3 40 5\nb.pdffind 2 50 7 7 12\nperch\xc3\xa9c.pdf";
    let mut next = || protocol::read_request(&mut input);
    assert_eq!(next(), Some(Ok(Request::Chars { path: "a.pdf".into(), page: 4 })));
    assert_eq!(next(), Some(Ok(Request::Text { path: "b.pdf".into(), from: (1, 20), to: (3, 40) })));
    let all = fold::Options { ignore_case: true, ignore_accents: true, join_hyphens: true, whole_words: false };
    assert_eq!(next(), Some(Ok(Request::Find { path: "c.pdf".into(), first: 2, count: 50, options: all, query: "perché".into() })));
    assert_eq!(next(), None);
}

#[test]
fn bad_find_requests_are_errors_and_the_next_is_read() {
    // A query longer than all the bytes, a flag not known, a query not in UTF-8, a query too long:
    // each an error, and the request after each read.
    let long = vec![b'a'; protocol::MAX_QUERY + 1];
    let mut input = b"find 0 1 0 9 5\na.pdfpages 1\nx".to_vec();
    input.extend_from_slice(b"find 0 1 16 1 2\nqzpages 1\ny");
    input.extend_from_slice(b"find 0 1 0 1 2\n\xffzpages 1\nz");
    input.extend_from_slice(format!("find 0 1 0 {} {}\n", long.len(), long.len() + 1).as_bytes());
    input.extend_from_slice(&long);
    input.extend_from_slice(b"wpages 1\nv");
    let mut input = input.as_slice();
    let mut errors = Vec::new();
    while let Some(r) = protocol::read_request(&mut input) {
        match r {
            Ok(Request::Pages(p)) => errors.push(format!("ok {}", p.display())),
            Ok(r) => panic!("{r:?}"),
            Err(e) => errors.push(e),
        }
    }
    assert_eq!(errors, ["bad query length 9", "ok x", "unknown request flags 16", "ok y", "query not in UTF-8", "ok z", "bad query length 1025", "ok v"]);
}

/// Engine 1.4: what the owner allows, asked and answered.
#[test]
fn permissions_asked_and_answered() {
    let mut input: &[u8] = b"permissions 5\nx.pdf";
    assert_eq!(protocol::read_request(&mut input), Some(Ok(Request::Permissions("x.pdf".into()))));
    let mut out = Vec::new();
    protocol::write_answer(&mut out, &Answer::Permissions { print: false, copy: true }).unwrap();
    protocol::write_answer(&mut out, &Answer::Permissions { print: true, copy: false }).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "permissions 0 1\npermissions 1 0\n");
    // Without PDFium (hayro alone): not known, allowed.
    let dir = Dir::new("permissions");
    let pdf = dir.file("three.pdf", &three_pages());
    let mut pages = Pages::new(Some(dir.0.as_path()));
    assert_eq!(answer(&mut pages, Ok(Request::Permissions(pdf))), Answer::Permissions { print: true, copy: true });
}

#[test]
fn text_answers_are_written() {
    let ch = |c: char, f| fold::Ch::new(c as u32, f);
    let chars = vec![
        protocol::CharBox { ch: ch('A', 0), bounds: [10.0, 20.125, 17.333_333, 44.0] },
        protocol::CharBox { ch: ch(' ', fold::GENERATED), bounds: [17.5, 30.0, 17.5, 30.0] },
        protocol::CharBox { ch: ch('\u{2}', fold::HYPHEN), bounds: [-0.001, f32::NAN, 1e3, 2.0] },
    ];
    let mut out = Vec::new();
    protocol::write_answer(&mut out, &Answer::Chars { copy: true, size: (595.0, 841.89), chars }).unwrap();
    protocol::write_answer(&mut out, &Answer::Chars { copy: false, size: (100.0, 50.0), chars: Vec::new() }).unwrap();
    protocol::write_answer(&mut out, &Answer::Text { copy: false, pages: vec![(3, "perché\n".into()), (4, String::new())] }).unwrap();
    let hit = |a, b| (a, b, vec![[1.0, 2.0, 3.0, 4.0], [5.5, 6.0, 7.0, 8.25]]);
    let pages = vec![FoundPage { page: 7, chars: 120, hits: vec![hit(3, 5), (40, 2, Vec::new())] }, FoundPage { page: 8, chars: 0, hits: Vec::new() }];
    protocol::write_answer(&mut out, &Answer::Found { pages, total: 9 }).unwrap();
    let want = "chars 3 1 595 841.89\n65 0 10 20.13 17.33 44\n32 1 17.5 30 17.5 30\n2 2 0 0 1000 2\nchars 0 0 100 50\n\
                text 2 0\n3 8\nperché\n4 0\nfound 2 9\n7 120 2\n3 5 1 2 3 4 5.5 6 7 8.25\n40 2\n8 0 0\n";
    assert_eq!(String::from_utf8(out).unwrap(), want);
}

/// Without PDFium (its library missing or not loading) a request about the text is an error of its
/// own, `pdfium`, not an answer without characters (PM.1, audit 8/12); the pages are still counted
/// and drawn by hayro.
#[test]
fn without_pdfium_the_text_is_an_error() {
    let dir = Dir::new("no-pdfium");
    let pdf = dir.file("three.pdf", &three_pages());
    let mut pages = Pages::new(Some(dir.0.as_path()));
    assert!(!pages.has_pdfium(), "no library in the folder");
    let asks = [
        Request::Chars { path: pdf.clone(), page: 0 },
        Request::Text { path: pdf.clone(), from: (0, 0), to: (2, u32::MAX) },
        Request::Find { path: pdf.clone(), first: 0, count: 3, options: fold::Options::default(), query: "x".into() },
    ];
    for ask in asks {
        let a = answer(&mut pages, Ok(ask));
        assert!(matches!(&a, Answer::Error(Code::Pdfium, _)), "{a:?}");
        let mut out = Vec::new();
        protocol::write_answer(&mut out, &a).unwrap();
        assert!(out.starts_with(b"error pdfium "), "{}", String::from_utf8_lossy(&out));
    }
    assert_eq!(answer(&mut pages, Ok(Request::Pages(pdf))), Answer::Pages(3));
}

/// A file only hayro opens: no text, an empty answer, and the size of the page.
#[test]
fn hayro_has_no_text() {
    let dir = Dir::new("hayro-text");
    let mut pages = Pages::new(None);
    let pdf = dir.file("three.pdf", &three_pages());
    assert_eq!(pages.chars(&pdf, 2), Answer::Chars { copy: true, size: (842.0, 595.0), chars: Vec::new() });
    assert!(matches!(pages.chars(&pdf, 3), Answer::Error(Code::Page, _)));
    assert_eq!(pages.text(&pdf, (0, 0), (9, 0)), Answer::Text { copy: true, pages: vec![(0, String::new()), (1, String::new()), (2, String::new())] });
    let Answer::Found { pages: found, total: 3 } = pages.find(&pdf, 1, 50, fold::Options::default(), "x") else { panic!() };
    assert_eq!(found.iter().map(|p| (p.page, p.chars, p.hits.len())).collect::<Vec<_>>(), [(1, 0, 0), (2, 0, 0)]);
    assert_eq!(pages.find(&pdf, 3, 50, fold::Options::default(), "x"), Answer::Found { pages: Vec::new(), total: 3 });
    assert!(matches!(pages.chars(&dir.0.join("missing.pdf"), 0), Answer::Error(Code::Read, _)));
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod text_tests;
