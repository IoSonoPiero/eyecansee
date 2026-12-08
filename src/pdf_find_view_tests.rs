//! Ctrl+F in the viewer of a PDF (#425), the whole app without a screen: with the stand-in engine,
//! and `#[ignore]` with the engine 1.2.

use eframe::egui::{self, Key, Modifiers};

use super::{SHOWN, field_id};
use crate::App;
use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::pdf::fake;
use crate::pdf_find::Said;

fn key(key: Key, pressed: bool, repeat: bool, modifiers: Modifiers) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed, repeat, modifiers }
}

fn focused(h: &Harness) -> bool {
    h.ctx.memory(|m| m.has_focus(field_id()))
}

/// The page of the column at the window's top, of the PDF at `path`.
fn top_page(a: &App, path: &str) -> usize {
    a.pdf.places.get(path).map_or(0, |p| p.page)
}

/// The PDF `b.pdf` of 5 fake pages open in the viewer, between two pictures.
fn open_pdf(name: &str) -> (Harness, String, std::path::PathBuf) {
    let dir = folder(name, &["a.png", "c.png"]);
    std::fs::write(dir.join("b.pdf"), fake::file(5, None)).unwrap();
    let mut h = Harness::new(&dir);
    h.app.activate(1);
    let b = h.app.files()[1].path.clone();
    h.until(|a| a.pdf_open().as_deref() == Some(b.as_str()), "the PDF shown");
    (h, b, dir.join("b.pdf"))
}

/// #425, choices 5, 6, 7 and 8 of 7/12: Ctrl+F opens the box with the keyboard in it; what is typed
/// there is the box's, not the viewer's keys; «CAFE» finds «café» on each page, the count grows to
/// 5, the first result is on the page shown and painted apart; Enter and Shift+Enter go to the next
/// and the previous result, the box keeps the keyboard, a result off the window comes into view;
/// Esc closes the box (the viewer stays, also with Esc held down), also when the keyboard is not in
/// it, before the selection (choice 6), then the viewer's Esc and Enter are as before; another file
/// closes the box; Ctrl+F in the grid opens nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_f_in_the_viewer_of_a_pdf() {
    if own_folder_with("pdf_find_view::tests::ctrl_f_in_the_viewer_of_a_pdf", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let (mut h, b, file) = open_pdf("pdf-find");
    assert!(!h.app.pdf_find_open());
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(h.app.pdf_find_open() && focused(&h), "Ctrl+F: the box, with the keyboard");

    // Typed in the box: not Delete, the arrows, Page Down, Home or 1 of the viewer.
    h.frame(vec![egui::Event::Text("x1".into())]);
    for k in [Key::ArrowRight, Key::PageDown, Key::End, Key::Delete, Key::Backspace, Key::Backspace, Key::ArrowLeft, Key::Home] {
        h.key(k);
    }
    assert_eq!((h.app.viewing, top_page(&h.app, &b)), (Some(1), 0), "the viewer's keys ran");
    assert!(!h.app.answering() && file.exists(), "Delete asked to delete the PDF");
    assert!(h.app.pdf.find.query.is_empty() && focused(&h), "{:?}", h.app.pdf.find.query);

    // Letter by letter, each a new search: the answers to the letters before left out.
    for letter in ["C", "A", "F", "E"] {
        h.frame(vec![egui::Event::Text(letter.into())]);
    }
    h.until(|a| a.pdf.find.said() == Said::Count { n: 1, total: 5, searching: false }, "the five «café» found");
    h.keep_painted = true;
    h.frame(Vec::new());
    let shown = h.shapes.iter().filter(|s| matches!(s, egui::Shape::Rect(r) if r.fill == SHOWN)).count();
    assert_eq!(shown, 1, "the result shown painted apart");

    h.key(Key::Enter);
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert_eq!(h.app.pdf.find.said(), Said::Count { n: 3, total: 5, searching: false });
    assert!(focused(&h) && h.app.viewing == Some(1), "Enter went back to the grid or took the keyboard");
    assert!(top_page(&h.app, &b) >= 1, "the third result, on page 3, not brought into view");
    h.key_with(Key::Enter, Modifiers::SHIFT);
    assert_eq!(h.app.pdf.find.said(), Said::Count { n: 2, total: 5, searching: false }, "Shift+Enter");
    assert!(focused(&h));

    // Esc closes the box only, also held down.
    h.frame(vec![key(Key::Escape, true, false, Modifiers::NONE)]);
    for _ in 0..3 {
        h.frame(vec![key(Key::Escape, true, true, Modifiers::NONE)]);
    }
    h.frame(vec![key(Key::Escape, false, false, Modifiers::NONE)]);
    assert!(!h.app.pdf_find_open() && !focused(&h), "Esc: the box closed");
    assert_eq!(h.app.viewing, Some(1), "Esc held closed the viewer");

    // Again, its text kept; the keyboard elsewhere: Esc closes the box first, Enter is the viewer's.
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(h.app.pdf_find_open() && h.app.pdf.find.query == "CAFE");
    h.blur();
    h.key_with(Key::A, Modifiers::COMMAND);
    h.until(|a| !a.pdf.docs[&b].select.is_empty(), "Ctrl+A: all the text selected");
    h.key(Key::Escape);
    assert!(!h.app.pdf_find_open(), "the first Esc is the box's");
    assert!(!h.app.pdf.docs[&b].select.is_empty(), "the first Esc took the selection away");
    h.key(Key::Escape);
    assert!(h.app.pdf.docs[&b].select.is_empty(), "the second Esc is the selection's");
    assert_eq!(h.app.viewing, Some(1), "Esc closed the viewer");
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    h.blur();
    h.key(Key::Enter);
    h.until(|a| a.viewing.is_none(), "Enter outside the box: back to the grid");
    h.frame(Vec::new());
    assert!(!h.app.pdf.find.open, "the box stayed open in the grid");
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(!h.app.pdf.find.open, "Ctrl+F in the grid");

    // Another file closes it.
    h.app.activate(1);
    h.until(|a| a.pdf_open().is_some(), "the PDF again");
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    h.blur();
    h.key(Key::ArrowRight);
    h.until(|a| a.viewing == Some(2), "the next file");
    h.frame(Vec::new());
    assert!(!h.app.pdf.find.open, "the box stayed open on a picture");
}

/// An engine before 1.2: the box says the engine cannot read the text (`pdf-text-old-engine`),
/// not that the document may be a scan (PM.1, audit 8/12).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_pdf_without_text() {
    if own_folder_with("pdf_find_view::tests::a_pdf_without_text", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-find-none", &[]);
    std::fs::write(dir.join("a.pdf"), fake::file_sized(2, None, "old")).unwrap();
    let mut h = Harness::new(&dir);
    h.app.activate(0);
    let a = h.app.files()[0].path.clone();
    h.until(|app| app.pdf.docs.get(&a).is_some_and(|o| o.text.old_engine), "the engine without text");
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(vec![egui::Event::Text("x".into())]);
    h.keep_painted = true;
    h.frame(Vec::new());
    assert_eq!(h.app.pdf.find.said(), Said::OldEngine);
    assert!(h.visible(&h.app.i18n.t(crate::pdf_select_view::OLD_ENGINE)), "the message not shown");
    assert!(!h.visible(&h.app.i18n.t(crate::pdf_select_view::NO_TEXT)), "not as a scan");
}

/// The PDF ending in `name` of the folder open, shown in the viewer, the box open and `query`
/// typed: the search to its end, `secs` at most. What it says, how long it took, when the first
/// result came and how many counts were seen on the way.
fn search_in(h: &mut Harness, name: &str, query: &str, secs: u64) -> (Said, std::time::Duration, Option<std::time::Duration>, usize) {
    h.app.close_viewer();
    let i = h.app.files().iter().position(|f| f.path.ends_with(name)).unwrap();
    h.app.activate(i);
    let path = h.app.files()[i].path.clone();
    let wait = crate::test_wait::Wait::within(60);
    while h.app.pdf_open().as_deref() != Some(path.as_str()) {
        wait.check(|| format!("{name} shown: viewing {:?}, full {:?}, docs {:?}", h.app.viewing, h.app.full.get(&i).map(|r| r.as_ref().err().cloned()), h.app.pdf.docs.keys().collect::<Vec<_>>()));
        h.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.key_with(Key::F, Modifiers::COMMAND);
    let start = std::time::Instant::now();
    h.frame(vec![egui::Event::Text(query.into())]);
    let (mut first, mut counts) = (None, std::collections::BTreeSet::new());
    let wait = crate::test_wait::Wait::within(secs);
    while h.app.pdf.find.searching() {
        if let Said::Count { total, .. } = h.app.pdf.find.said() {
            first.get_or_insert_with(|| start.elapsed());
            counts.insert(total);
        }
        wait.check(|| format!("«{query}» in {name}: {:?}", h.app.pdf.find.said()));
        h.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let said = h.app.pdf.find.said();
    eprintln!("«{query}» in {name}: {said:?} in {:?}, the first result after {first:?}", start.elapsed());
    h.key(Key::Escape);
    (said, start.elapsed(), first, counts.len())
}

/// With the engine 1.2 (`EYECANSEE_PDF_ENGINE`) and the collection of test files
/// (`EYECANSEE_TEST_FILES`): on `long-600p.pdf` a word on every page found in all 600 pages, block
/// after block, the count growing; a scan without OCR has no text; a PDF whose author forbids
/// copying is searched all the same (choice 10); in `chrome-print.pdf` «日本», whose box PDFium
/// puts off the page, keeps only the boxes on it. Prints the times, also on `us-budget-1224p.pdf`
/// when it is there.
#[test]
#[ignore = "needs the PDF engine 1.2 (EYECANSEE_PDF_ENGINE) and the test files (EYECANSEE_TEST_FILES)"]
fn pdf_find_live() {
    let (Some(engine), Some(files)) = (std::env::var_os("EYECANSEE_PDF_ENGINE"), std::env::var_os("EYECANSEE_TEST_FILES")) else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE or EYECANSEE_TEST_FILES");
        return;
    };
    if own_folder_with("pdf_find_view::tests::pdf_find_live", &[("EYECANSEE_PDF_ENGINE", &engine)]) {
        return;
    }
    let pdf = std::path::Path::new(&files).join("pdf");
    let dir = folder("pdf-find-live", &[]);
    for name in ["long-600p.pdf", "scan-jpeg-600dpi.pdf", "enc-owner-only.pdf", "chrome-print.pdf"] {
        std::fs::copy(pdf.join(name), dir.join(name)).unwrap();
    }
    let budget = std::path::Path::new(&files).join("online/pdf/us-budget-1224p.pdf");
    if budget.exists() {
        std::fs::copy(&budget, dir.join("us-budget-1224p.pdf")).unwrap();
    }
    let mut h = Harness::new(&dir);
    let (said, _, first, counts) = search_in(&mut h, "long-600p.pdf", "PAGINA", 120);
    assert!(first.is_some() && counts > 2, "the count did not grow: {counts}");
    assert!(matches!(said, Said::Count { total: 600.., .. }), "{said:?}");
    if budget.exists() {
        for word in ["budget", "the", "e", "zzzz"] {
            search_in(&mut h, "us-budget-1224p.pdf", word, 300);
        }
    }
    assert_eq!(search_in(&mut h, "scan-jpeg-600dpi.pdf", "a", 60).0, Said::NoText);
    let (said, ..) = search_in(&mut h, "enc-owner-only.pdf", "modulo", 60);
    assert!(matches!(said, Said::Count { total: 1.., .. }), "copying forbidden: {said:?}");
    let locked = h.app.pdf_open().unwrap();
    h.until(|a| a.pdf.docs[&locked].text.copy == Some(false), "the engine saying copying is forbidden");
    let (said, ..) = search_in(&mut h, "chrome-print.pdf", "日本", 60);
    assert!(matches!(said, Said::Count { total: 1.., .. }), "{said:?}");
    let open = &h.app.pdf.docs[&h.app.pdf_open().unwrap()];
    for page in 0..open.doc.pages {
        let size = open.column.sizes[page as usize];
        for (hit, _) in h.app.pdf.find.hits_on(page) {
            assert!(hit.boxes.iter().all(|b| crate::pdf_text::on_page(b, size)), "page {page}: {:?} off {size:?}", hit.boxes);
        }
    }
}
