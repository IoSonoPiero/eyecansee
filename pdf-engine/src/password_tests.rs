//! A PDF that asks a password to be opened (engine 1.4, `unlock`, PDFPW): `fixtures/locked-r6.pdf`,
//! made for these tests (AES-256 R6, two pages; the user's password `pässwörd€`, the owner's
//! `owner`; printing and copying forbidden). hayro opens it without PDFium; PDFium in the
//! `#[ignore]` test (`EYECANSEE_PDFIUM_DIR`).

use std::path::{Path, PathBuf};

use crate::pages::{Pages, Password};
use crate::protocol::{self, Answer, Code, Request};

const LOCKED: &[u8] = include_bytes!("fixtures/locked-r6.pdf");
const USER: &str = "pässwörd€";
const OWNER: &str = "owner";

/// A copy of the locked file in a folder of the test's own, removed at the end.
struct Locked(PathBuf);

impl Locked {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("ecs-pdf-engine-pw-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("locked.pdf"), LOCKED).unwrap();
        Locked(d)
    }

    fn pdf(&self) -> PathBuf {
        self.0.join("locked.pdf")
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn pw(s: &str) -> Password {
    Password(s.to_string())
}

fn is_password(a: &Answer) -> bool {
    matches!(a, Answer::Error(Code::Password, d) if d.is_empty())
}

/// Wrong, empty and right passwords, the user's and the owner's, in the order a person types them.
fn unlocked_in_turn(pages: &mut Pages, pdf: &Path) {
    assert!(is_password(&pages.count(pdf)), "without a password");
    for wrong in ["", "prova", "passwörd€", "PÄSSWÖRD€", "pässwörd"] {
        let a = pages.unlock(pdf, &pw(wrong));
        assert!(is_password(&a), "{wrong:?}: {a:?}");
        assert!(is_password(&pages.count(pdf)), "{wrong:?} kept");
    }
    assert_eq!(pages.unlock(pdf, &pw(USER)), Answer::Pages(2));
    // Every request about the file now opens it.
    assert_eq!(pages.count(pdf), Answer::Pages(2));
    assert!(matches!(pages.render(pdf, 1, 200, None), Answer::Image { .. }));
    assert!(matches!(pages.sizes(pdf), Answer::Sizes(s) if s == [(612.0, 792.0), (612.0, 792.0)]));
    // Also after the files open are forgotten (a panic), as when opened again later.
    pages.forget();
    assert!(matches!(pages.render(pdf, 0, 200, None), Answer::Image { .. }));
    // A wrong password after the right one: said, the right one kept.
    assert!(is_password(&pages.unlock(pdf, &pw("wrong"))));
    assert_eq!(pages.count(pdf), Answer::Pages(2));
    // The owner's opens it too.
    assert_eq!(pages.unlock(pdf, &pw(OWNER)), Answer::Pages(2));
    assert_eq!(pages.count(pdf), Answer::Pages(2));
}

#[test]
fn hayro_opens_a_locked_file_with_its_password() {
    let dir = Locked::new("hayro");
    let mut pages = Pages::new(None);
    unlocked_in_turn(&mut pages, &dir.pdf());
    // A file that asks no password opens with any.
    let open = dir.0.join("open.pdf");
    std::fs::write(&open, crate::tests::three_pages()).unwrap();
    assert_eq!(pages.unlock(&open, &pw("anything")), Answer::Pages(3));
    // Another file is not opened by the password of this one.
    let other = dir.0.join("other.pdf");
    std::fs::write(&other, LOCKED).unwrap();
    assert!(is_password(&pages.count(&other)));
    // A missing file is said as such.
    assert!(matches!(pages.unlock(&dir.0.join("missing.pdf"), &pw(USER)), Answer::Error(Code::Read, _)));
}

/// The password reaches the engine only among the bytes counted by the last number, and nothing
/// the engine says of a request it cannot read holds it.
#[test]
fn unlock_requests_are_read() {
    let secret = "s3cret wörd";
    let request = |words: &str, raw: &[u8]| [format!("{words} {}\n", raw.len()).as_bytes(), raw].concat();
    let mut input = [request(&format!("unlock {}", secret.len()), format!("{secret}x.pdf").as_bytes()), request("pages", b"y.pdf")].concat();
    let mut input = input.as_mut_slice() as &[u8];
    let Some(Ok(r)) = protocol::read_request(&mut input) else { panic!("not read") };
    assert_eq!(r, Request::Unlock { path: "x.pdf".into(), password: pw(secret) });
    assert!(!format!("{r:?}").contains("s3cret"), "{r:?}");
    assert_eq!(protocol::read_request(&mut input), Some(Ok(Request::Pages("y.pdf".into()))));
    // Wrong ones: an error without the password, and the next request read.
    let long = "p".repeat(protocol::MAX_PASSWORD + 1);
    let bad: [Vec<u8>; 4] = [
        request("unlock 99", b"s3cretx.pdf"),
        request(&format!("unlock {}", long.len()), format!("{long}x.pdf").as_bytes()),
        request("unlock 7", b"s3cr\0etx.pdf"),
        request("unlock 6", b"s3cr\xffex.pdf"),
    ];
    for b in bad {
        let mut input = [b, request("pages", b"y.pdf")].concat();
        let mut input = input.as_mut_slice() as &[u8];
        let Some(Err(e)) = protocol::read_request(&mut input) else { panic!("read") };
        assert!(!e.contains("s3cr") && !e.contains("pppp"), "{e}");
        assert_eq!(protocol::read_request(&mut input), Some(Ok(Request::Pages("y.pdf".into()))));
    }
}

/// Through the engine's own answer: a wrong password is `error password` and nothing more.
#[test]
fn a_wrong_password_is_said_without_it() {
    let dir = Locked::new("answer");
    let mut pages = Pages::new(None);
    let a = crate::answer(&mut pages, Ok(Request::Unlock { path: dir.pdf(), password: pw("s3cret") }));
    let mut out = Vec::new();
    protocol::write_answer(&mut out, &a).unwrap();
    assert_eq!(String::from_utf8(out).unwrap(), "error password \n");
    let a = crate::answer(&mut pages, Ok(Request::Unlock { path: dir.pdf(), password: pw(USER) }));
    assert_eq!(a, Answer::Pages(2));
}

/// With PDFium: the file opened by either password, its text there; printing and copying forbidden
/// as the file says, also with the owner's password (before, the file was asked again without the
/// password, not opened, and everything was allowed).
#[test]
#[ignore = "needs PDFium: EYECANSEE_PDFIUM_DIR=<folder of libpdfium.so>"]
fn pdfium_opens_a_locked_file_with_its_password() {
    let lib = std::env::var_os("EYECANSEE_PDFIUM_DIR").expect("EYECANSEE_PDFIUM_DIR");
    let dir = Locked::new("pdfium");
    let pdf = dir.pdf();
    let mut pages = Pages::new(Some(Path::new(&lib)));
    assert!(pages.has_pdfium());
    assert!(is_password(&pages.permissions(&pdf)));
    assert!(is_password(&pages.chars(&pdf, 0)));
    unlocked_in_turn(&mut pages, &pdf);
    for password in [USER, OWNER] {
        assert_eq!(pages.unlock(&pdf, &pw(password)), Answer::Pages(2));
        assert!(matches!(pages.render(&pdf, 0, 200, None), Answer::Image { engine: "pdfium", .. }), "{password}");
        assert_eq!(pages.permissions(&pdf), Answer::Permissions { print: false, copy: false }, "{password}");
        let Answer::Text { copy, pages: text } = pages.text(&pdf, (0, 0), (1, u32::MAX)) else { panic!("{password}: no text") };
        assert!(!copy, "{password}");
        assert!(text[0].1.starts_with("Hello world\nInternational co"), "{password}: {text:?}");
        let Answer::Found { pages: found, total: 2 } = pages.find(&pdf, 0, 9, crate::fold::Options { ignore_case: true, ignore_accents: true, join_hyphens: true, whole_words: false }, "second page") else {
            panic!("{password}: no search")
        };
        assert_eq!(found.iter().map(|p| p.hits.len()).collect::<Vec<_>>(), [0, 1], "{password}");
    }
}

/// The files of the collection that ask a password to open (`pdf/genera_pdf.py` says theirs):
/// AES-256 R6 and R5, AES-256 of mutool, RC4 of 40 bits; copying forbidden where the file says.
#[test]
#[ignore = "needs PDFium and the collection: EYECANSEE_PDFIUM_DIR, EYECANSEE_TEST_FILES"]
fn the_collection_s_locked_files_open_with_their_password() {
    let lib = std::env::var_os("EYECANSEE_PDFIUM_DIR").expect("EYECANSEE_PDFIUM_DIR");
    let files = PathBuf::from(std::env::var_os("EYECANSEE_TEST_FILES").expect("EYECANSEE_TEST_FILES"));
    let mut pages = Pages::new(Some(Path::new(&lib)));
    for (name, password, copy) in [("enc-aes256-r6-user", "prova", false), ("enc-aes256-r5-user", "prova", false), ("enc-aes256-user", "prova", true), ("enc-rc4-40-user", "vecchio", true)] {
        let pdf = files.join(format!("pdf/{name}.pdf"));
        assert!(pdf.is_file(), "{} is missing: made by pdf/genera_pdf.py", pdf.display());
        assert!(is_password(&pages.unlock(&pdf, &pw("wrong"))), "{name}");
        assert!(matches!(pages.unlock(&pdf, &pw(password)), Answer::Pages(n) if n > 0), "{name}");
        assert!(matches!(pages.render(&pdf, 0, 200, None), Answer::Image { engine: "pdfium", .. }), "{name}");
        assert!(matches!(pages.permissions(&pdf), Answer::Permissions { copy: c, .. } if c == copy), "{name}");
    }
}
