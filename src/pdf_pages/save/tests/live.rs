//! Save with the real engine, built from `pdf-engine/` (`#[ignore]`).

use super::*;
use crate::pdf_text::{TextAnswer, TextAsk};

/// An encrypted PDF whose /Encrypt is in the trailer itself, no password asked and every change
/// allowed, made by `locked` of `pdf-engine/src/locked_tests.rs`: three pages of 300 × 200 points,
/// each with one of `WORDS`, and an object nothing leads to, the last of the file.
const FILE: &[u8] = include_bytes!("../../../../pdf-engine/src/fixtures/encrypt-in-trailer.pdf");
const WORDS: [&str; 3] = ["ALPHA", "BRAVO", "CHARLIE"];

/// The words of each page of the PDF whose pages are open, and each page as drawn.
fn read(h: &Harness) -> (Vec<String>, Vec<image::RgbaImage>) {
    let doc = &h.app.pdf_pages.page.as_ref().expect("the pages closed").doc;
    let words = (0..doc.pages).map(|n| match doc.file.text(&TextAsk::Text { from: (n, 0), to: (n, u32::MAX) }).unwrap() {
        TextAnswer::Text(Some(t)) => t.pages.into_iter().map(|(_, t)| t).collect(),
        other => panic!("page {n}: {other:?}"),
    });
    (words.collect(), (0..doc.pages).map(|n| doc.file.page(n, 300).unwrap()).collect())
}

/// Where the dark of a page is: left, top, right, bottom; `None` for an empty page.
fn dark(page: &image::RgbaImage) -> Option<[u32; 4]> {
    let dark = page.enumerate_pixels().filter(|(.., p)| p.0[0] < 128);
    dark.fold(None, |all, (x, y, _)| {
        let [l, t, r, b] = all.unwrap_or([x, y, x, y]);
        Some([l.min(x), t.min(y), r.max(x), b.max(y)])
    })
}

/// An encrypted PDF whose pages are taken out, turned and moved with the keys, then saved over
/// itself with the button: opened again, each page has its words and is drawn as it was; the file
/// is encrypted still, and the original is in the trash (audit 24/12 P.3: with the engine of the
/// add-on 8206-3 the pages come out empty, and nothing says so).
#[test]
#[ignore = "needs the PDF engine of the add-on 8206-4: EYECANSEE_PDF_ENGINE=<its program>"]
fn an_encrypted_pdf_saved_over_itself_live() {
    if std::env::var_os("EYECANSEE_PDF_ENGINE").is_none() {
        return crate::test_skip::skip("no EYECANSEE_PDF_ENGINE");
    }
    if crate::audit_family_1::own_folder("pdf_pages::save::tests::live::an_encrypted_pdf_saved_over_itself_live") {
        return;
    }
    let (mut h, file) = opened("pages-encrypted", FILE);
    let (words, before) = read(&h);
    assert_eq!(words, WORDS);
    // Page 2 out; page 3 turned, and moved before page 1.
    let (none, ctrl) = (Modifiers::NONE, Modifiers::COMMAND);
    for (key, modifiers) in [(Key::ArrowRight, none), (Key::Space, none), (Key::Delete, none), (Key::End, none), (Key::Space, none), (Key::R, ctrl), (Key::ArrowLeft, ctrl)] {
        h.key_with(key, modifiers);
        h.frame(Vec::new());
    }
    assert_eq!(h.app.pdf_pages.page.as_ref().unwrap().order.plan(), "2r1 0");
    let save = h.painted.iter().find(|p| p.0 == "Save").expect("no Save").1.center();
    h.click(save);
    h.until(|a| matches!(step(a), Step::Asking(..)) || a.error.is_some(), "the question");
    assert_eq!(h.app.error, None);
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(drawn(&h).contains("1 page is taken out."), "{}", drawn(&h));
    assert!(std::fs::read(&file).unwrap() == FILE && trashed().is_empty(), "touched before the Yes");
    h.key(Key::Enter);
    ended(&mut h);
    assert_eq!((h.app.error.take(), names(file.parent().unwrap())), (None, vec!["a.png".to_string(), "doc.pdf".into()]));
    // Windows has one trash, not the run's: only what came from this file.
    let gone = if cfg!(windows) { crate::replaced::trashed_from(&file).iter().map(|f| std::fs::read(f).unwrap()).collect() } else { trashed() };
    assert!(gone == [FILE], "the original not in the trash");
    let saved = std::fs::read(&file).unwrap();
    assert!(saved != FILE && saved.windows(8).any(|w| w == b"/Encrypt"), "not saved, or no longer encrypted");

    h.until(|a| a.listing_pending.is_empty(), "the folder read");
    open(&mut h);
    let (words, now) = read(&h);
    assert_eq!(words, [WORDS[2], WORDS[0]], "the words of the file saved; the dark of its pages: {:?}", now.iter().map(dark).collect::<Vec<_>>());
    assert!(now[1] == before[0], "page 1 drawn otherwise");
    // The letters on their side are not drawn with the same pixels: the same place, within two.
    let (turned, there) = (image::imageops::rotate90(&before[2]), &now[0]);
    let near = dark(&turned).zip(dark(there)).is_some_and(|(a, b)| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2));
    assert!(turned.dimensions() == there.dimensions() && near, "page 3 not turned: {:?}, {:?}", dark(&turned), dark(there));
}
