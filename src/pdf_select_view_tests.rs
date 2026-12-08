//! Selecting and copying in the viewer of a PDF, the whole app without a screen: with the fake
//! engine (`pdf::fake`), and one test with the engine 1.2 on PDFs of the private collection.

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2};

use super::{COPIED, COPY_DENIED, COPY_TEXT, OLD_ENGINE, SELECT_ALL, corners};
use crate::App;
use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::pdf::fake;
use crate::pdf_text::to_screen;

/// On screen, the point a fifth into character `i` of page `page` of the PDF at `path` from its
/// left (`right`: from its right), half way down.
fn on_char(a: &App, path: &str, page: u32, i: usize, right: bool) -> Pos2 {
    let open = &a.pdf.docs[path];
    let rect = open.on_screen.iter().find(|(p, _)| *p as u32 == page).expect("the page on screen").1;
    let text = &open.text.pages[&page];
    let [l, t, r, b] = to_screen(text.chars[i].rect, corners(rect), text.size);
    egui::pos2(if right { r - (r - l) * 0.2 } else { l + (r - l) * 0.2 }, (t + b) / 2.0)
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

/// The left button pressed at `from`, the pointer taken to `to` in four steps, let go there.
fn drag(h: &mut Harness, from: Pos2, to: Pos2) {
    h.frame(vec![Event::PointerMoved(from)]);
    h.frame(vec![button(from, true)]);
    for k in 1..=4 {
        h.frame(vec![Event::PointerMoved(from.lerp(to, k as f32 / 4.0))]);
    }
    h.frame(vec![button(to, false)]);
    h.frame(Vec::new());
}

fn double_click(h: &mut Harness, at: Pos2) {
    h.frame(vec![Event::PointerMoved(at)]);
    for _ in 0..2 {
        h.frame(vec![button(at, true)]);
        h.frame(vec![button(at, false)]);
    }
    h.frame(Vec::new());
}

/// Ctrl+C, as the window gives it: a copy, not a key.
fn copy(h: &mut Harness) {
    h.frame(vec![Event::Copy]);
}

fn selected(a: &App, path: &str) -> Option<String> {
    let open = &a.pdf.docs[path];
    let (from, to) = open.select.bounds()?;
    (from.page == to.page).then(|| open.text.pages[&from.page].text(from.at as usize..to.at as usize))
}

/// The PDF at index `i` of the folder open in the viewer, the text of its pages on screen read.
fn open_pdf(h: &mut Harness, i: usize) -> String {
    h.app.activate(i);
    let path = h.app.files()[i].path.clone();
    h.until(|a| a.zoom_of == a.viewing && a.pdf.docs.get(&path).is_some_and(|o| !o.on_screen.is_empty() && o.on_screen.iter().all(|(p, _)| o.text.pages.contains_key(&(*p as u32)) || o.text.old_engine)), "the PDF and the text of its pages on screen");
    path
}

/// PDF22 (#425), Piero's choices of 7/12: dragging over the text selects it, Ctrl+C copies it (not
/// the file) and says so; Esc takes the selection away and leaves the viewer open; a double click
/// on a word selects it, a word broken by a hyphen at the end of a line whole, and does not go
/// back to the grid, where off the text it still does; a click takes the selection away, and
/// Ctrl+C copies the file again; Ctrl+A selects the text of all the pages, copied as one; the
/// right-click menu has Copy the text with a selection and Select all the text.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn select_and_copy_the_text_of_a_pdf() {
    if own_folder_with("pdf_select_view::tests::select_and_copy_the_text_of_a_pdf", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-select", &[]);
    std::fs::write(dir.join("a.pdf"), fake::file(3, None)).unwrap();
    let mut h = Harness::new(&dir);
    let a = open_pdf(&mut h, 0);
    // "Page 1 of a fake inter-" on the first line: from the left of "P" to the right of "fake".
    let (from, to) = (on_char(&h.app, &a, 0, 0, false), on_char(&h.app, &a, 0, 15, true));
    drag(&mut h, from, to);
    assert_eq!(selected(&h.app, &a).as_deref(), Some("Page 1 of a fake"));
    assert!(h.app.pdf.places.get(&a).copied().unwrap_or_default().into.abs() < 0.01, "the page moved while selecting");
    copy(&mut h);
    assert_eq!(h.copied.as_deref(), Some("Page 1 of a fake"));
    assert!(h.app.clip.is_none(), "the file copied as well");
    assert_eq!(h.app.status_note, Some(h.app.i18n.t(COPIED)));
    let menu: Vec<String> = h.app.pdf_menu_items().into_iter().flatten().map(|(label, _, _)| label).collect();
    assert_eq!(menu, [h.app.i18n.t(COPY_TEXT), h.app.i18n.t(SELECT_ALL)]);
    h.key(Key::Escape);
    assert!(selected(&h.app, &a).is_none() && h.app.viewing == Some(0), "Esc: the selection away, the viewer open");
    assert_eq!(h.app.pdf_menu_items().len(), 1, "Copy the text without a selection");

    // "inter-" and "national": one word, the viewer stays.
    let word = on_char(&h.app, &a, 0, 18, false);
    double_click(&mut h, word);
    assert_eq!(h.app.viewing, Some(0), "the double click on a word went back to the grid");
    assert_eq!(selected(&h.app, &a).as_deref(), Some("international"), "the word with its two halves");
    let ctx = h.ctx.clone();
    h.app.run(&ctx, crate::actions::Act::PdfCopyText);
    h.frame(Vec::new());
    assert_eq!(h.copied.as_deref(), Some("international"), "Copy the text of the menu");
    // A click elsewhere (past the time of a double click): nothing selected, Ctrl+C copies the
    // file as before.
    for _ in 0..30 {
        h.frame(Vec::new());
    }
    let below = on_char(&h.app, &a, 0, 0, false) + egui::vec2(0.0, 200.0);
    h.frame(vec![Event::PointerMoved(below)]);
    h.frame(vec![button(below, true)]);
    h.frame(vec![button(below, false)]);
    assert_eq!(h.app.viewing, Some(0));
    assert!(h.app.pdf.docs[&a].select.is_empty());
    copy(&mut h);
    assert!(h.app.clip.as_ref().is_some_and(|c| c.paths == [a.clone()]), "without a selection Ctrl+C copies the file: {:?}", h.copied);
    assert_ne!(h.copied.as_deref(), Some("international"));

    h.key_with(Key::A, Modifiers::COMMAND);
    h.until(|app| !app.pdf.docs[&a].select.gathering(), "the text of all the pages gathered");
    copy(&mut h);
    let page = |n: u32| fake::TEXT.replace("{p}", &n.to_string()).replace('\u{2}', "");
    assert_eq!(h.copied, Some([page(1), page(2), page(3)].join("\n")), "Ctrl+A, Ctrl+C");

    // Off the text a double click goes back to the grid, as before.
    h.key(Key::Escape);
    double_click(&mut h, below);
    h.until(|app| app.viewing.is_none(), "a double click off the text: back to the grid");
}

/// #425: an engine without text (here 1.0): dragging over a page moves it and says once that the
/// engine cannot read the text, not that the document may be a scan (PM.1, audit 8/12); Ctrl+A
/// says it; Select all the text is not in the menu.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_pdf_without_text_says_so() {
    if own_folder_with("pdf_select_view::tests::a_pdf_without_text_says_so", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-select-none", &[]);
    std::fs::write(dir.join("a.pdf"), fake::file_sized(2, None, "old")).unwrap();
    let mut h = Harness::new(&dir);
    let a = open_pdf(&mut h, 0);
    h.until(|app| app.pdf.docs[&a].text.old_engine, "the engine without text");
    let page = h.app.pdf.docs[&a].on_screen[0].1;
    drag(&mut h, page.center(), page.center() + egui::vec2(0.0, -120.0));
    assert!(h.app.pdf.docs[&a].select.is_empty());
    assert_eq!(h.app.status_note, Some(h.app.i18n.t(OLD_ENGINE)));
    h.app.status_note = None;
    drag(&mut h, page.center(), page.center() + egui::vec2(0.0, -120.0));
    assert_eq!(h.app.status_note, None, "said once");
    h.key_with(Key::A, Modifiers::COMMAND);
    assert_eq!(h.app.status_note, Some(h.app.i18n.t(OLD_ENGINE)), "Ctrl+A");
    assert!(h.app.pdf_menu_items().is_empty());
}

/// #425 with the engine 1.2 (the archive `8193-3`, `EYECANSEE_PDF_ENGINE`) on PDFs of the private
/// collection (`EYECANSEE_TEST_FILES`): a double click on a word broken by a hyphen at the end of
/// a line selects it whole, and Ctrl+C copies it, in a file encrypted with AES-256 whose author
/// allows copying; in the same file whose author forbids it, Ctrl+C says so and copies nothing; in
/// `astral-chars.pdf` a character past the basic plane (😀, two halves for PDFium) is copied whole.
#[test]
#[ignore = "needs the PDF engine 1.2 (EYECANSEE_PDF_ENGINE) and the private collection (EYECANSEE_TEST_FILES)"]
fn select_and_copy_with_the_engine_live() {
    let (Some(_), Some(files)) = (std::env::var_os("EYECANSEE_PDF_ENGINE"), std::env::var_os("EYECANSEE_TEST_FILES")) else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE or EYECANSEE_TEST_FILES");
        return;
    };
    if own_folder_with("pdf_select_view::tests::select_and_copy_with_the_engine_live", &[]) {
        return;
    }
    let dir = folder("pdf-select-live", &[]);
    for name in ["astral-chars.pdf", "enc-aes256-r6-owner-copy.pdf", "enc-aes256-r6-owner-nocopy.pdf"] {
        std::fs::copy(std::path::Path::new(&files).join("pdf").join(name), dir.join(name)).unwrap();
    }
    let mut h = Harness::new(&dir);
    let names: Vec<String> = h.app.files().iter().map(|f| f.path.rsplit('/').next().unwrap().to_string()).collect();
    assert_eq!(names, ["astral-chars.pdf", "enc-aes256-r6-owner-copy.pdf", "enc-aes256-r6-owner-nocopy.pdf"]);

    for (i, allowed) in [(1, true), (2, false)] {
        let p = open_pdf(&mut h, i);
        let text = h.app.pdf.docs[&p].text.pages[&0].clone();
        let all = text.text(0..text.chars.len());
        let start = all.find("internazionale").expect("the word broken at the end of a line");
        // The character of "i" of "inter-", counted as the text counts them (no line end there).
        let i_char = (0..text.chars.len()).find(|&c| text.text(0..c).chars().count() == all[..start].chars().count() && text.chars[c].code == 'i' as u32).unwrap();
        let word = on_char(&h.app, &p, 0, i_char + 1, false);
        double_click(&mut h, word);
        assert_eq!(h.app.viewing, Some(i));
        let (from, to) = h.app.pdf.docs[&p].select.bounds().expect("the word selected");
        assert_eq!(text.text(from.at as usize..to.at as usize), "internazionale");
        copy(&mut h);
        if allowed {
            assert_eq!(h.copied.as_deref(), Some("internazionale"));
            assert_eq!(h.app.status_note, Some(h.app.i18n.t(COPIED)));
        } else {
            assert_eq!(h.copied, None, "copied, forbidden by the author");
            assert_eq!(h.app.status_note, Some(h.app.i18n.t(COPY_DENIED)));
            assert!(h.app.clip.is_none(), "the file copied instead");
        }
        h.app.close_viewer();
        h.frame(Vec::new());
    }

    let p = open_pdf(&mut h, 0);
    let text = h.app.pdf.docs[&p].text.pages[&0].clone();
    let emoji = text.chars.iter().position(|c| c.code == 0x1F600).expect("😀 in astral-chars.pdf");
    assert_ne!(text.chars[emoji + 1].flags & crate::pdf_text::CONTINUED, 0, "😀 as two halves");
    // From the left of the character before to the second half of 😀's box.
    let (from, to) = (on_char(&h.app, &p, 0, emoji - 1, false), on_char(&h.app, &p, 0, emoji, true));
    drag(&mut h, from, to);
    copy(&mut h);
    let copied = h.copied.clone().unwrap_or_default();
    assert!(copied.ends_with('\u{1F600}') && copied.chars().count() == 2, "{copied:?}");
}

/// "Gathering the text of 1 page…", not "1 pages" (PV.8, audit 8/12).
#[test]
fn one_page_gathered_in_the_singular() {
    let busy = |lang: &str, n: &str| crate::i18n::I18n::new(lang).t_args(super::SELECT_ALL_BUSY, &[("pages", n)]);
    assert_eq!(busy("en", "1"), "Gathering the text of 1 page…");
    assert_eq!(busy("en", "40"), "Gathering the text of 40 pages…");
    assert_eq!(busy("it", "1"), "Raccolgo il testo di 1 pagina…");
    assert_eq!(busy("it", "40"), "Raccolgo il testo di 40 pagine…");
}
