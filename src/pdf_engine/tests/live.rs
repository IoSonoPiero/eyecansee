//! The tests with the real engine, built from `pdf-engine/` (`#[ignore]`): its pages, its sizes,
//! its text and its search, an older engine, the password of a PDF, a new PDF of its pages.

use super::*;

/// The text through the engine 1.2 (#425): the characters with their boxes, the text to copy
/// (the same as `pdf_text::text` says of the characters), what `find` finds.
#[test]
#[ignore = "needs the PDF engine 1.2 built from pdf-engine/: EYECANSEE_PDF_ENGINE=<its program>"]
fn pdf_engine_text_live() {
    let Some(program) = std::env::var_os("EYECANSEE_PDF_ENGINE").map(PathBuf::from) else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE");
        return;
    };
    let dir = scratch("text-live");
    let pdf = dir.join("words.pdf");
    std::fs::write(&pdf, text_pdf(&[(72.0, 700.0, "La cooperazione inter-"), (72.0, 676.0, "nazionale \\350 Perch\\351 no"), (72.0, 652.0, "fine")])).unwrap();
    let e = real(WAIT, IDLE);
    let page = e.chars(&program, &pdf, 0).unwrap().expect("engine 1.2");
    assert!(page.copy);
    assert_eq!(page.size, [600.0, 800.0]);
    let whole = "La cooperazione internazionale è Perché no\nfine";
    assert_eq!(page.text(0..page.chars.len()), whole);
    let text = e.text(&program, &pdf, (0, 0), (0, u32::MAX)).unwrap().unwrap();
    assert_eq!(text.pages, [(0, whole.to_string())], "the engine's text and ours");
    assert_eq!(page.text(page.word_at(18)), "internazionale");
    let found = e.find(&program, &pdf, 0, 10, crate::pdf_text::FIND_FLAGS, "INTERNAZIONALE").unwrap().unwrap();
    assert_eq!(found.total, 1);
    let hit = &found.pages[0].hits[0];
    assert_eq!(page.text(hit.first as usize..(hit.first + hit.count) as usize), "internazionale");
    assert_eq!(hit.boxes.len(), 2, "on two lines");
    let found = e.find(&program, &pdf, 0, 10, crate::pdf_text::FIND_FLAGS, "perche").unwrap().unwrap();
    assert_eq!(found.pages[0].hits.len(), 1, "accents and case ignored");
    assert!(started(e, 1), "started again");
}

#[test]
#[ignore = "needs the PDF engine built from pdf-engine/: EYECANSEE_PDF_ENGINE=<its program>"]
fn pdf_engine_live() {
    let Some(program) = std::env::var_os("EYECANSEE_PDF_ENGINE").map(PathBuf::from) else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE");
        return;
    };
    let dir = scratch("live");
    let pdf = dir.join("two pages.pdf");
    std::fs::write(&pdf, blank_pdf(2)).unwrap();
    let e = real(WAIT, IDLE);
    assert_eq!(e.count(&program, &pdf).unwrap(), 2);
    let page = e.draw(&program, &pdf, 1, 300).unwrap();
    assert_eq!(page.dimensions(), (212, 300));
    assert!(page.pixels().all(|p| p.0 == [255, 255, 255, 255]), "a blank page is white");
    assert_eq!(e.draw(&program, &pdf, 2, 300).unwrap_err().0, "pdf-error-page");
    std::fs::write(dir.join("junk.pdf"), b"not a PDF").unwrap();
    assert_eq!(e.count(&program, &dir.join("junk.pdf")).unwrap_err().0, "pdf-error-open");
    assert_eq!(e.count(&program, &dir.join("none.pdf")).unwrap_err().0, "pdf-error-read");
    // The sizes, without drawing: pages of three sizes, two turned.
    let mixed = dir.join("mixed.pdf");
    std::fs::write(&mixed, pdf_of(&[(595.0, 842.0, 0), (842.0, 595.0, 0), (595.0, 842.0, 90), (612.5, 1008.25, 270)])).unwrap();
    let size = |width, height| PageSize { width, height };
    let want = vec![size(595.0, 842.0), size(842.0, 595.0), size(842.0, 595.0), size(1008.25, 612.5)];
    assert_eq!(e.sizes(&program, &mixed).unwrap(), Some(want));
    assert_eq!(e.sizes(&program, &dir.join("none.pdf")).unwrap_err().0, "pdf-error-read");
    assert!(started(e, 1), "started again");
    // Many pages, through the engine, with the time: the first request opens the file.
    let many = dir.join("many.pdf");
    let list: Vec<(f32, f32, u32)> = (0..500).map(|i| (400.0 + (i % 4) as f32 * 100.0, 800.0, if i % 3 == 0 { 90 } else { 0 })).collect();
    std::fs::write(&many, pdf_of(&list)).unwrap();
    let t = Instant::now();
    let sizes = e.sizes(&program, &many).unwrap().unwrap();
    let first = t.elapsed();
    let t = Instant::now();
    assert_eq!(e.sizes(&program, &many).unwrap().unwrap(), sizes);
    eprintln!("500 pages: sizes in {first:?} (file opened), {:?} again", t.elapsed());
    let turned = |(i, &(w, h, r)): (usize, &(f32, f32, u32))| if r == 90 { (i, size(h, w)) } else { (i, size(w, h)) };
    assert!(sizes.iter().copied().enumerate().eq(list.iter().enumerate().map(turned)));
}

#[test]
#[ignore = "needs the PDF engine 1.0 or 1.1 (add-on 8193-1 or 8193-2): EYECANSEE_PDF_ENGINE_OLD=<its program>"]
fn pdf_engine_old_live() {
    let Some(program) = std::env::var_os("EYECANSEE_PDF_ENGINE_OLD").map(PathBuf::from) else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE_OLD");
        return;
    };
    let dir = scratch("old-live");
    let pdf = dir.join("two pages.pdf");
    std::fs::write(&pdf, blank_pdf(2)).unwrap();
    let e = real(WAIT, IDLE);
    // 1.0 does not know the sizes, 1.1 does; neither the text (#425).
    let sizes = e.sizes(&program, &pdf).unwrap();
    assert!(sizes.as_ref().is_none_or(|s| s.len() == 2), "{sizes:?}");
    assert_eq!(e.chars(&program, &pdf, 0), Ok(None));
    assert_eq!(e.text(&program, &pdf, (0, 0), (1, 0)), Ok(None));
    assert_eq!(e.find(&program, &pdf, 0, 2, 7, "perché"), Ok(None));
    assert_eq!(e.count(&program, &pdf).unwrap(), 2);
    assert_eq!(e.draw(&program, &pdf, 1, 300).unwrap().dimensions(), (212, 300));
    // On Windows it was put in its box first, where it cannot read the paths: started again outside
    // it, once.
    assert_eq!(e.starts.load(std::sync::atomic::Ordering::SeqCst), if cfg!(windows) { 2 } else { 1 });
    assert!(!e.running.lock().unwrap().as_ref().unwrap().child.boxed);
}

/// A PDF of one page, 600 × 800 points, with these lines `(x, y, text)` in Helvetica of 20 points.
fn text_pdf(lines: &[(f32, f32, &str)]) -> Vec<u8> {
    let content: String = lines.iter().map(|(x, y, t)| format!("BT /F1 20 Tf {x} {y} Td ({t}) Tj ET\n")).collect();
    pdf_from(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        format!("<< /Length {} >>\nstream\n{content}endstream", content.len()),
    ])
}

/// PDFPW with the real engine 1.4 (add-on 8193-5 or later, or a build of `pdf-engine/`) and the locked
/// file of its tests (AES-256, two pages, printing and copying forbidden): asked without the
/// password, a wrong one said, the right one opens it; the owner's rules hold after it; the
/// engine closed when idle and started again gets the password again.
#[test]
#[ignore = "needs the PDF engine 1.4: EYECANSEE_PDF_ENGINE=<its program>"]
fn pdf_engine_password_live() {
    let Some(program) = std::env::var_os("EYECANSEE_PDF_ENGINE").map(PathBuf::from) else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE");
        return;
    };
    let dir = scratch("password-live");
    let pdf = dir.join("locked.pdf");
    std::fs::write(&pdf, include_bytes!("../../../pdf-engine/src/fixtures/locked-r6.pdf")).unwrap();
    let e = real(WAIT, Duration::from_millis(300));
    assert_eq!(e.count(&program, &pdf).unwrap_err().0, PASSWORD);
    assert_eq!(e.unlock(&program, &pdf, &Password::new("wrong")), Ok(Unlocked::Wrong));
    assert_eq!(e.count(&program, &pdf).unwrap_err().0, PASSWORD, "opened by a wrong password");
    assert_eq!(e.unlock(&program, &pdf, &Password::new("pässwörd€")), Ok(Unlocked::Open));
    assert_eq!(e.count(&program, &pdf), Ok(2));
    let page = e.draw(&program, &pdf, 1, 200).unwrap();
    assert_eq!(page.width().max(page.height()), 200);
    assert!(!e.chars(&program, &pdf, 0).unwrap().expect("engine 1.2").copy, "copying allowed after the password");
    assert!(matches!(e.ask(&program, "permissions", &pdf), Ok(Answer::Permissions { print: false })), "printing allowed after the password");
    assert!(soon(|| e.pid().is_none()), "not closed when idle");
    assert_eq!(e.count(&program, &pdf), Ok(2), "the password not given again to the new engine");
}

/// The new PDFs of engine 1.5: the pages kept, turned and in the order of the plan, told by their
/// sizes; the file asked about as it was. An engine before 1.5 (`EYECANSEE_PDF_ENGINE_OLD`) says it
/// does not know the requests and goes on.
#[test]
#[ignore = "needs the PDF engine 1.5: EYECANSEE_PDF_ENGINE=<its program>; and one before it: EYECANSEE_PDF_ENGINE_OLD"]
fn pdf_engine_write_live() {
    let dir = scratch("write-live");
    let pdf = dir.join("four pages.pdf");
    let before = pdf_of(&[(300.0, 400.0, 0), (310.0, 410.0, 0), (320.0, 420.0, 90), (330.0, 430.0, 0)]);
    std::fs::write(&pdf, &before).unwrap();
    let engine_of = |var: &str| std::env::var_os(var).map(PathBuf::from).or_else(|| {
        crate::test_skip::skip(&format!("no {var}"));
        None
    });
    if let Some(old) = engine_of("EYECANSEE_PDF_ENGINE_OLD") {
        let e = real(WAIT, IDLE);
        assert_eq!(e.writable(&old, &pdf), Ok(None));
        assert_eq!(e.rebuild(&old, &pdf, 4, "2-3 0r1"), Ok(None));
        assert_eq!(e.count(&old, &pdf), Ok(4));
    }
    let Some(program) = engine_of("EYECANSEE_PDF_ENGINE") else { return };
    let e = real(WAIT, IDLE);
    assert_eq!(e.writable(&program, &pdf), Ok(Some(Writable { pdfium: true, change: true, signatures: 0, pages: 4 })));
    let made = e.rebuild(&program, &pdf, 4, "2-3 0r1").unwrap().expect("engine 1.5");
    assert!(!made.stuck && !made.words, "it has no form, and no tags");
    let new = dir.join("new.pdf");
    std::fs::write(&new, made.bytes).unwrap();
    let size = |width, height| PageSize { width, height };
    assert_eq!(e.sizes(&program, &new).unwrap().unwrap(), [size(420.0, 320.0), size(330.0, 430.0), size(400.0, 300.0)]);
    // A turn is added to the page's own.
    std::fs::write(&new, e.rebuild(&program, &pdf, 4, "2r3").unwrap().unwrap().bytes).unwrap();
    assert_eq!(e.sizes(&program, &new).unwrap().unwrap(), [size(320.0, 420.0)]);
    assert_eq!(e.rebuild(&program, &pdf, 5, "4").unwrap_err().0, "pdf-error-page", "a file of other pages");
    assert_eq!(e.rebuild(&program, &pdf, 4, "4").unwrap_err().0, "pdf-error-page", "a page not in the file");
    // As the page grid asks.
    let file = crate::pdf::OnDisk::local(pdf.clone());
    assert_eq!(file.writable().unwrap().map(|w| w.pages), Some(4));
    assert!(file.rebuild(4, "3 1").unwrap().is_some_and(|new| new.bytes.starts_with(b"%PDF")));
    assert_eq!(e.count(&program, &pdf), Ok(4), "the file is still the one asked about");
    assert_eq!(std::fs::read(&pdf).unwrap(), before);
    // A new PDF is made by an engine asked about no other (M30.2): started again before each of the
    // two asked for after the sizes of `new.pdf`.
    assert!(started(e, 3), "started {} times", e.starts.load(std::sync::atomic::Ordering::SeqCst));
}

/// The words of the tags that may stay in a new PDF, said by engine 1.6 (protocol 3): here of a PDF
/// that says it has one page more than it has, and only when a page is left out (the pages all kept
/// are turned, not moved: PDFium does not move the page such a file has not got).
#[test]
#[ignore = "needs the PDF engine 1.6: EYECANSEE_PDF_ENGINE=<its program>"]
fn pdf_engine_words_live() {
    let Some(program) = std::env::var_os("EYECANSEE_PDF_ENGINE").map(PathBuf::from) else { return crate::test_skip::skip("no EYECANSEE_PDF_ENGINE") };
    // Kept to the end of the test: the folder goes when `dir` does.
    let dir = scratch("words-live");
    let pdf = dir.join("tags.pdf");
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] >>".to_string();
    let objects = |count: u32| {
        let element = "<< /Type /StructElem /S /Figure /P 6 0 R /Pg 5 0 R /K 0 /Alt (Made up) >>".to_string();
        ["<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 6 0 R >>".into(), format!("<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count {count} >>"), page.clone(), page.clone(), page.clone(), "<< /Type /StructTreeRoot /K 7 0 R >>".into(), element]
    };
    let e = real(WAIT, IDLE);
    for (count, plan, words) in [(3, "0-1", false), (4, "0-1 3", true), (4, "0r1 1-3", false)] {
        std::fs::write(&pdf, pdf_from(&objects(count))).unwrap();
        let new = e.rebuild(&program, &pdf, count, plan).unwrap().expect("engine 1.5");
        assert_eq!((new.stuck, new.words), (false, words), "{count}, {plan}");
    }
}

/// Started `times` times: each in its box, or, on Windows where the box does not work for it (an
/// SSH session, where its PDFium does not start in it), each once more outside it.
fn started(e: &Engine, times: u64) -> bool {
    let n = e.starts.load(std::sync::atomic::Ordering::SeqCst);
    n == times || (cfg!(windows) && n == 2 * times && e.running.lock().unwrap().as_ref().is_some_and(|r| !r.child.boxed))
}
