//! `letters` and `searchable` (engine 1.7), with pretend engines (`fake_engine`); with the real one and
//! Tesseract in `ocr_live.rs`. The PDFs and their texts are made up.

use super::super::ocr::{LettersBlock, OcrPage, PageLetters};
use super::super::write::NOT_MADE;
use super::*;

fn page(letters: u32, hidden: u32, images: u32) -> PageLetters {
    PageLetters { letters, hidden, images }
}

/// Piero, 1/1/2027: the pages that have their text already, and OCR leaves out.
#[test]
fn pages_with_their_text_are_left_out() {
    for (read, what) in [
        (page(0, 0, 100), "a scan"),
        (page(4, 0, 100), "a scan with its page number"),
        (page(99, 0, 50), "a scan with a long stamp"),
        (page(0, 0, 0), "a page without a letter, drawn or blank"),
    ] {
        assert!(!read.has_text(), "{what}");
    }
    for (left_out, what) in [
        (page(1000, 0, 0), "a written page"),
        (page(40, 0, 0), "a written page of few words"),
        (page(40, 0, 49), "a few words beside a picture"),
        (page(100, 0, 100), "a page written over a picture"),
        (page(1000, 1000, 100), "a scan another OCR has read"),
        (page(12, 12, 100), "the same, with few letters"),
        (page(16, 12, 100), "the same, with its page number"),
    ] {
        assert!(left_out.has_text(), "{what}");
    }
}

#[test]
fn the_answers_of_engine_1_7_are_read() {
    let heard = |answer: &str| {
        let (tx, rx) = std::sync::mpsc::channel();
        listen(format!("{HELLO}\n{answer}").as_bytes(), &tx);
        rx.try_iter().skip(1).collect::<Vec<_>>()
    };
    let said = heard("letters 2 9\n12 3 98\n0 0 0\nletters 0 9\npages 4\n");
    assert!(matches!(&said[0], Said::Answer(Answer::Letters(b)) if *b == LettersBlock { pages: vec![page(12, 3, 98), page(0, 0, 0)], total: 9 }));
    assert!(matches!(&said[1], Said::Answer(Answer::Letters(b)) if b.pages.is_empty() && b.total == 9));
    assert!(matches!(said[2], Said::Answer(Answer::Pages(4))));
    let many = format!("letters 1 {}\n1 1 1\n", MAX_PAGES + 1);
    for wrong in ["letters\n", "letters 1\n1 1 1\n", "letters 3 2\n1 1 1\n1 1 1\n1 1 1\n", "letters 1 1 1\n1 1 1\n", "letters 2 2\n1 1 1\n", "letters 1 1\n1 2 1\n", "letters 1 1\n1 1 101\n", "letters 1 1\n1 1\n", "letters 1 1\n1 1 1 1\n", "letters 1 1\n1 -1 1\n", &many] {
        assert!(matches!(heard(wrong)[..], [Said::Gone(_)]), "{wrong:?}");
    }
}

/// The texts go after the path, each page with its turn; the bytes come back as they are. The new PDF
/// is made by an engine asked about no other PDF (M30.2), and waited for as one.
#[test]
fn the_texts_go_and_a_new_pdf_comes_back() {
    let program = fake("ocr", HELLO, "given-ocr 5");
    let e = engine();
    let dir = scratch("ocr");
    let (pdf, other) = (dir.join("à b.pdf"), dir.join("other.pdf"));
    std::fs::write(&pdf, b"12345").unwrap();
    std::fs::write(&other, b"123").unwrap();
    assert_eq!(e.letters(&program, &pdf, 3, 2), Ok(Some(LettersBlock { pages: vec![page(3, 0, 100), page(7, 7, 0)], total: 5 })));
    assert_eq!(e.letters(&program, &pdf, 3, 1).unwrap_err().0, FAILED, "more pages than asked");
    let found = [OcrPage { page: 4, turn: 1, text: b"%PDF\n\xff".to_vec() }, OcrPage { page: 0, turn: 3, text: Vec::new() }];
    let new = e.searchable(&program, &pdf, 5, &found).unwrap().unwrap();
    assert_eq!(new.bytes, [b"[5 ", &path_bytes(&pdf).unwrap()[..], b" 4 1 6\n%PDF\n\xff0 3 0\n]"].concat());
    assert!(!new.stuck && !new.words);
    assert_eq!(e.count(&program, &pdf), Ok(5), "in step");
    assert_eq!(e.searchable(&program, &pdf, 4, &found).unwrap_err().0, NOT_MADE, "other pages");
    let before = starts_of(&program);
    e.count(&program, &other).unwrap();
    // More than a pipe holds.
    let large = [OcrPage { page: 0, turn: 0, text: vec![b'x'; 3 << 20] }];
    assert!(e.searchable(&program, &pdf, 5, &large).unwrap().unwrap().bytes.len() > 3 << 20);
    assert_eq!(starts_of(&program), before + 1, "made by the engine of another PDF");
    assert!(e.wait_for("searchable 5 20") == e.rebuild_wait && e.wait_for("letters 0 5") == e.wait);
}

/// An engine before 1.7 is not sent the texts, which it would take for requests, and goes on.
#[test]
fn an_older_engine_is_not_sent_the_texts() {
    let found = [OcrPage { page: 0, turn: 0, text: b"%PDF".to_vec() }];
    let dir = scratch("ocr-old");
    let pdf = dir.join("a.pdf");
    std::fs::write(&pdf, b"123").unwrap();
    for (name, mode) in [("ocr-old", OLD), ("ocr-given", "given")] {
        let program = fake(name, HELLO, mode);
        let e = engine();
        assert_eq!(e.searchable(&program, &pdf, 3, &found), Ok(None), "{mode}");
        assert_eq!(e.count(&program, &pdf), Ok(3), "{mode}: in step");
        assert_eq!(starts_of(&program), 1, "{mode}");
    }
    let program = fake("ocr-old-letters", HELLO, OLD);
    assert_eq!(engine().letters(&program, &pdf, 0, 3), Ok(None));
}

/// More than the engine takes is not sent: it would end. Here there is no engine to answer.
#[test]
fn too_much_text_is_not_sent() {
    let nobody = scratch("no-engine-ocr").join("engine");
    let found = [OcrPage { page: 0, turn: 0, text: vec![0; 256 << 20] }];
    assert_eq!(engine().searchable(&nobody, Path::new("/x/a.pdf"), 1, &found).unwrap_err().0, NOT_MADE);
}
