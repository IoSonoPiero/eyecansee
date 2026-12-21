//! Protocol 2 (REC, #396): the files are given by EyeCanSee, and the engine opens none by itself.
//! The PDFs are made here (`tests::three_pages`, `make_pdf`); the paths name files that are not on
//! the disk, or that hold something else there.

use std::path::{Path, PathBuf};

use crate::pages::{MAX_FILE, Pages};
use crate::protocol::{self, Answer, Code, MAX_PATH, Request};
use crate::tests::three_pages;

/// `pages` speaking protocol 2.
fn given() -> Pages {
    let mut pages = Pages::new(None);
    assert_eq!(pages.speak(2), Answer::Protocol(2, false), "without PDFium, said");
    pages
}

/// `bytes` given for `path`, as `main` passes them on.
fn give(pages: &mut Pages, path: &Path, bytes: &[u8]) -> Answer {
    pages.give(path.to_path_buf(), bytes.len() as u64, &mut &*bytes).expect("all the bytes")
}

fn is_absent(a: &Answer) -> bool {
    matches!(a, Answer::Error(Code::Absent, _))
}

#[test]
fn protocol_requests_are_read() {
    let mut input: &[u8] = b"protocol 2 0\nfile 5 5\na.pdf12345pages 5\na.pdfprotocol 7 1\nx";
    assert_eq!(protocol::read_request(&mut input), Some(Ok(Request::Protocol(2))));
    assert_eq!(protocol::read_request(&mut input), Some(Ok(Request::File { path: "a.pdf".into(), len: 5 })));
    // The file's bytes are left for `Pages::give`, which reads them.
    let mut bytes = [0; 5];
    std::io::Read::read_exact(&mut input, &mut bytes).unwrap();
    assert_eq!(&bytes, b"12345");
    assert_eq!(protocol::read_request(&mut input), Some(Ok(Request::Pages("a.pdf".into()))));
    // `protocol` with bytes after it is not ours: read past, and said unknown.
    assert!(matches!(protocol::read_request(&mut input), Some(Err(e)) if e.starts_with("unknown request")));
    // A file longer than the engine opens: its bytes would be taken for requests, the engine ends.
    let line = format!("file {} 5\na.pdf", MAX_FILE + 1);
    assert_eq!(protocol::read_request(&mut line.as_bytes()), None);
    assert_eq!(protocol::read_request(&mut &b"file x 5\na.pdf"[..]), None);
    // A path longer than `MAX_PATH`, or a length that is not one: the path and the file's bytes
    // would be taken for requests, the engine ends (`file 5` and a path of 70 000 bytes, made up).
    let mut long = format!("file 5 {}\n", MAX_PATH + 1).into_bytes();
    long.extend(std::iter::repeat_n(b'a', MAX_PATH + 1));
    long.extend_from_slice(b"12345pages 5\na.pdf");
    assert_eq!(protocol::read_request(&mut &long[..]), None);
    assert_eq!(protocol::read_request(&mut &b"file 5 x\na.pdf12345"[..]), None);
}

#[test]
fn protocol_answers_are_written() {
    let mut out = Vec::new();
    for a in [Answer::Protocol(2, true), Answer::Protocol(2, false), Answer::Given(5), Answer::Error(Code::Absent, String::new())] {
        protocol::write_answer(&mut out, &a).unwrap();
    }
    assert_eq!(String::from_utf8(out).unwrap(), "protocol 2 1\nprotocol 2 0\ngiven 5\nerror absent \n");
}

/// The version spoken is the highest of both; 0 is taken as 1.
#[test]
fn the_highest_protocol_of_both_is_spoken() {
    let mut pages = Pages::new(None);
    assert_eq!(pages.speak(1), Answer::Protocol(1, false));
    assert_eq!(pages.speak(0), Answer::Protocol(1, false));
    assert_eq!(pages.speak(9), Answer::Protocol(protocol::PROTOCOL, false));
}

/// The bytes given are what is read, not the disk: a path that is not there opens, one that holds
/// another file on the disk opens as given, and one not given is `absent` even when it is there.
#[test]
fn the_engine_reads_no_file_of_its_own() {
    let dir = std::env::temp_dir().join(format!("ecs-pdf-engine-given-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let on_disk = dir.join("on disk.pdf");
    std::fs::write(&on_disk, b"not a PDF: the engine must not read it").unwrap();
    let mut pages = given();
    assert!(is_absent(&pages.count(&on_disk)), "not given: absent, not read");
    assert!(is_absent(&pages.layers(&on_disk)));
    assert!(is_absent(&pages.sizes(&on_disk)));
    assert_eq!(give(&mut pages, &on_disk, &three_pages()), Answer::Given(three_pages().len() as u64));
    assert_eq!(pages.count(&on_disk), Answer::Pages(3));
    let nowhere = PathBuf::from("/nowhere at all/given.pdf");
    give(&mut pages, &nowhere, &three_pages());
    assert!(matches!(pages.render(&nowhere, 1, 200, None), Answer::Image { width: 200, height: 141, engine: "hayro", .. }));
    assert!(matches!(pages.sizes(&nowhere), Answer::Sizes(s) if s.len() == 3));
    assert!(matches!(pages.layers(&nowhere), Answer::Layers(_)));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A file given again for the same path replaces the one before (EyeCanSee gives it again when it
/// changed on disk); a file that is not a PDF is said so, and stays given.
#[test]
fn a_file_given_again_replaces_it() {
    let mut pages = given();
    let pdf = Path::new("/nowhere/a.pdf");
    give(&mut pages, pdf, &three_pages());
    assert_eq!(pages.count(pdf), Answer::Pages(3));
    give(&mut pages, pdf, &crate::tests::one_page());
    assert_eq!(pages.count(pdf), Answer::Pages(1));
    assert_eq!(pages.open_files(), [pdf]);
    give(&mut pages, pdf, b"junk");
    assert!(matches!(pages.count(pdf), Answer::Error(Code::Open, _)));
    assert!(matches!(pages.count(pdf), Answer::Error(Code::Open, _)), "still given");
}

/// The files given are kept as the files open are (`KEPT`, `kept_bytes`): one let go is `absent`,
/// and EyeCanSee gives it again. Room is made before the bytes are read.
#[test]
fn a_file_let_go_is_absent() {
    let len = three_pages().len() as u64;
    let mut pages = Pages::keeping(2 * len);
    pages.speak(2);
    let files: Vec<PathBuf> = (0..3).map(|i| PathBuf::from(format!("/nowhere/{i}.pdf"))).collect();
    for f in &files {
        give(&mut pages, f, &three_pages());
        assert!(pages.held() <= 2 * len, "{} bytes held", pages.held());
    }
    assert!(is_absent(&pages.count(&files[0])));
    assert_eq!(pages.count(&files[2]), Answer::Pages(3));
    // After a panic the files open are forgotten, and with them those given.
    pages.forget();
    assert!(is_absent(&pages.count(&files[2])));
}

/// A file given before `protocol 2`: its bytes read and dropped, the request after it read as such.
#[test]
fn a_file_before_protocol_2_is_refused() {
    let mut pages = Pages::new(None);
    let mut input: &[u8] = b"12345pages 1\nx";
    let a = pages.give("a.pdf".into(), 5, &mut input);
    assert!(matches!(a, Some(Answer::Error(Code::Request, _))), "{a:?}");
    assert_eq!(protocol::read_request(&mut input), Some(Ok(Request::Pages("x".into()))));
    // Bytes cut short: the input has ended.
    assert_eq!(pages.give("a.pdf".into(), 5, &mut &b"12"[..]), None);
    assert_eq!(given().give("a.pdf".into(), 5, &mut &b"12"[..]), None);
}

/// The password of a path opens the file given for it, also one given again after it.
#[test]
fn a_locked_file_given_opens_with_its_password() {
    let mut pages = given();
    let pdf = Path::new("/nowhere/locked.pdf");
    let locked = include_bytes!("fixtures/locked-r6.pdf");
    give(&mut pages, pdf, locked);
    assert!(matches!(pages.count(pdf), Answer::Error(Code::Password, _)));
    let user = crate::pages::Password("pässwörd€".into());
    assert_eq!(pages.unlock(pdf, &user), Answer::Pages(2));
    assert!(matches!(pages.render(pdf, 1, 100, None), Answer::Image { .. }));
    give(&mut pages, pdf, locked);
    assert_eq!(pages.count(pdf), Answer::Pages(2), "the password stays the path's");
}
