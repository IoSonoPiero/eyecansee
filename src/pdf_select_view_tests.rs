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

/// A double click at `at`. For the message of a test that fails, what egui made of its two clicks:
/// how it counted each, and the layer of the control that took it (none: nothing did).
fn double_click(h: &mut Harness, at: Pos2) -> String {
    h.frame(vec![Event::PointerMoved(at)]);
    let mut made = Vec::new();
    for _ in 0..2 {
        h.frame(vec![button(at, true)]);
        h.frame(vec![button(at, false)]);
        let (double, triple) = h.ctx.input(|i| (i.pointer.button_double_clicked(PointerButton::Primary), i.pointer.button_triple_clicked(PointerButton::Primary)));
        let taken = h.ctx.interaction_snapshot(|s| s.clicked).and_then(|id| h.ctx.read_response(id)).map(|r| r.layer_id);
        made.push(format!("a {} click taken on {taken:?}", if triple { "triple" } else if double { "double" } else { "single" }));
    }
    h.frame(Vec::new());
    made.join(", then ")
}

/// For the message of the live test when a click does not do its part (SCW, 23/12: on Windows 11 the
/// first-start window was over the page and the test said only "the word selected"): what is over
/// `at`, the windows open, the viewer's picture, and what there is of the PDF at `path`.
fn seen(h: &Harness, path: &str, at: Pos2) -> String {
    let a = &h.app;
    let over = format!("at {at:?} the layer {:?}, the first-start window {} (the count answered {:?}), a window that asks {}, a modal {:?}, a menu {}", h.ctx.layer_id_at(at), a.first_start.is_some(), a.settings.count_copy, a.asking(), h.ctx.memory(|m| m.top_modal_layer()), egui::Popup::is_any_open(&h.ctx));
    let picture = a.viewing.map(|v| match a.full.get(&v) {
        Some(Ok(_)) => "read",
        Some(Err(_)) => "an error",
        None => "not read",
    });
    let viewer = format!("the viewer on {:?}, its picture {picture:?}, one held {}", a.viewing, a.held.is_some());
    let Some(open) = a.pdf.docs.get(path) else { return format!("{over}; {viewer}; the PDF no longer among those read") };
    let on_screen: Vec<(u32, [f32; 4])> = open.on_screen.iter().map(|(p, r)| (*p as u32, corners(*r))).collect();
    let mut read: Vec<u32> = open.text.pages.keys().copied().collect();
    read.sort_unstable();
    let spot = crate::pdf_select::word_spot(&on_screen, &open.text.pages, at.into());
    let since = h.ctx.input(|i| i.pointer.time_since_last_click());
    format!("{over}; {viewer}; pages on screen {on_screen:?}, their text read {read:?}, asked {:?}, the character there {spot:?}, selected {:?}; {since:.2} s of egui since the last click", open.text.asking, open.select.bounds())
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

/// The text selected goes to where the button is let go, also when the last move of the drag comes in
/// one frame with it and the pointer goes on: the selection stopped at the move before.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn selected_to_where_it_is_let_go_in_a_slow_frame() {
    if own_folder_with("pdf_select_view::tests::selected_to_where_it_is_let_go_in_a_slow_frame", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-select-slow", &[]);
    std::fs::write(dir.join("a.pdf"), fake::file(3, None)).unwrap();
    let mut h = Harness::new(&dir);
    let a = open_pdf(&mut h, 0);
    let [from, near, to, past] = [0, 5, 15, 18].map(|i| on_char(&h.app, &a, 0, i, i != 0));
    for e in [Event::PointerMoved(from), button(from, true), Event::PointerMoved(near)] {
        h.frame(vec![e]);
    }
    assert_eq!(selected(&h.app, &a).as_deref(), Some("Page 1"));
    h.frame(vec![Event::PointerMoved(to), button(to, false), Event::PointerMoved(past)]);
    h.frame(Vec::new());
    assert_eq!(selected(&h.app, &a).as_deref(), Some("Page 1 of a fake"));
    assert!(!h.app.pdf.docs[&a].select.dragging, "the drag goes on");
}

/// PDF22 (#425), Piero's choices of 7/12: dragging over the text selects it, Ctrl+C copies it (not
/// the file) and says so; Esc takes the selection away and leaves the viewer open; a double click
/// on a word selects it, a word broken by a hyphen at the end of a line whole, and does not go
/// back to the grid, where off the text it still does; a click takes the selection away, and
/// Ctrl+C does nothing (Piero, 9/12: no file copied); Ctrl+A selects the text of all the pages, copied as one; the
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
    let place = h.app.pdf.places.get(&a).copied();
    drag(&mut h, from, to);
    assert_eq!(selected(&h.app, &a).as_deref(), Some("Page 1 of a fake"));
    assert_eq!(h.app.pdf.places.get(&a).copied(), place, "the page moved while selecting");
    copy(&mut h);
    assert_eq!(h.copied.as_deref(), Some("Page 1 of a fake"));
    assert!(h.app.clip.is_none(), "the file copied as well");
    assert_eq!(h.app.status.status_note, Some(h.app.i18n.t(COPIED)));
    let menu: Vec<String> = h.app.pdf_menu_items().into_iter().flatten().map(|(label, _, _)| label).collect();
    assert_eq!(menu, [h.app.i18n.t(COPY_TEXT), h.app.i18n.t(SELECT_ALL)]);
    // G15.2 (audit 15/12): the Keys list says it under "Now", only while text is selected.
    assert!(h.app.now_keys(&h.ctx).contains(&"hint-pdf-selected"), "Esc on the selection not under Now");
    h.key(Key::Escape);
    assert!(selected(&h.app, &a).is_none() && h.app.viewing == Some(0), "Esc: the selection away, the viewer open");
    assert!(!h.app.now_keys(&h.ctx).contains(&"hint-pdf-selected"), "Esc on the selection under Now without one");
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
    // A click elsewhere (past the time of a double click): nothing selected, Ctrl+C does nothing
    // (Piero, 9/12): not the file, not the text.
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
    assert!(h.app.clip.is_none() && h.copied.is_none(), "without a selection Ctrl+C copied {:?}, the clipboard {:?}", h.app.clip.as_ref().map(|c| &c.paths), h.copied);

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

/// Piero, 9/12: in the viewer on a PDF with no text selected Ctrl+C does nothing: no file marked
/// for the copy, nothing on the clipboard, what was copied in the grid kept; also before the PDF
/// is read; Copy file of the right-click menu stays, without "Ctrl + C" next to it, and Copy image
/// too. Ctrl+X there still marks it for a move (not changed). The image next to it (#430): Ctrl+C
/// copies the image, not the file, and the cut stays; its Copy image shows "Ctrl + C".
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_c_on_a_pdf_without_a_selection_does_nothing() {
    if own_folder_with("pdf_select_view::tests::ctrl_c_on_a_pdf_without_a_selection_does_nothing", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-ctrl-c", &["b.png"]);
    std::fs::write(dir.join("a.pdf"), fake::file(2, None)).unwrap();
    let mut h = Harness::new(&dir);
    let (a, b) = (h.app.files()[0].path.clone(), h.app.files()[1].path.clone());
    assert!(crate::decode::is_pdf(&a) && b.ends_with("b.png"), "{a} {b}");
    // In the grid: b.png copied.
    (h.app.cursor, h.app.selected, h.app.focus) = (true, 1, crate::Focus::Grid);
    copy(&mut h);
    assert!(h.app.clip.as_ref().is_some_and(|c| c.paths == [b.clone()]), "Ctrl+C in the grid did not copy b.png");
    // The PDF in the viewer, before it is read and once read: Ctrl+C does nothing.
    h.app.activate(0);
    copy(&mut h);
    let before = (h.app.clip.as_ref().map(|c| c.paths.clone()), h.copied.take());
    open_pdf(&mut h, 0);
    copy(&mut h);
    let after = (h.app.clip.as_ref().map(|c| c.paths.clone()), h.copied.take());
    let kept = (Some(vec![b.clone()]), None);
    assert_eq!((before, after), (kept.clone(), kept), "Ctrl+C on the PDF: (the files copied, the clipboard), before it is read and after");
    // Copy of the right-click menu: still there, without "Ctrl + C" next to it (Piero, 9/12).
    assert_eq!(keys_of(&h.app, "menu-copy-file"), Some(String::new()), "Copy file on the PDF");
    assert_eq!(keys_of(&h.app, "menu-copy-image"), Some(String::new()), "Copy image on the PDF");
    // Ctrl+X on the PDF: marked for a move, as before.
    h.frame(vec![Event::Cut]);
    assert!(h.app.clip.as_ref().is_some_and(|c| c.paths == [a.clone()] && c.cut), "Ctrl+X on the PDF did not cut it");
    // The image after it in the viewer (#430): Ctrl+C copies the image, the cut of the PDF stays.
    h.key(Key::ArrowRight);
    h.until(|app| app.zoom_of == Some(1), "b.png shown");
    assert_eq!(keys_of(&h.app, "menu-copy-image"), Some(h.app.i18n.t("key-copy")), "Copy image on the image");
    assert_eq!(keys_of(&h.app, "menu-copy-file"), Some(String::new()), "Copy file on the image");
    copy(&mut h);
    let copied = h.app.i18n.t("status-image-copied");
    h.until(|app| app.status.status_note.as_deref() == Some(copied.as_str()), "the image copied");
    assert!(h.app.clip.as_ref().is_some_and(|c| c.paths == [a.clone()] && c.cut), "Ctrl+C on the image changed the cut");
}

/// The keys next to the entry `id` of the viewer's right-click menu, if it is there.
fn keys_of(a: &App, id: &str) -> Option<String> {
    let label = a.i18n.t(id);
    a.viewer_menu(false).into_iter().flatten().find_map(|(text, keys, _)| (text == label).then_some(keys))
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
    assert_eq!(h.app.status.status_note, Some(h.app.i18n.t(OLD_ENGINE)));
    h.app.status.status_note = None;
    drag(&mut h, page.center(), page.center() + egui::vec2(0.0, -120.0));
    assert_eq!(h.app.status.status_note, None, "said once");
    h.key_with(Key::A, Modifiers::COMMAND);
    assert_eq!(h.app.status.status_note, Some(h.app.i18n.t(OLD_ENGINE)), "Ctrl+A");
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
        // Past the time of a double click since the last click: the same document as the PDF before,
        // so the same point, and opened in less than 0.3 s its double click was egui's third.
        for _ in 0..30 {
            h.frame(Vec::new());
        }
        let text = h.app.pdf.docs[&p].text.pages[&0].clone();
        let all = text.text(0..text.chars.len());
        let start = all.find("internazionale").expect("the word broken at the end of a line");
        // The character of "i" of "inter-", counted as the text counts them (no line end there).
        let i_char = (0..text.chars.len()).find(|&c| text.text(0..c).chars().count() == all[..start].chars().count() && text.chars[c].code == 'i' as u32).unwrap();
        let word = on_char(&h.app, &p, 0, i_char + 1, false);
        let clicks = double_click(&mut h, word);
        assert_eq!(h.app.viewing, Some(i), "PDF {i}, the double click went back to the grid: {clicks}; {}", seen(&h, &p, word));
        let (from, to) = h.app.pdf.docs[&p].select.bounds().unwrap_or_else(|| panic!("PDF {i}, the word not selected: {clicks}; {}", seen(&h, &p, word)));
        assert_eq!(text.text(from.at as usize..to.at as usize), "internazionale");
        copy(&mut h);
        if allowed {
            assert_eq!(h.copied.as_deref(), Some("internazionale"));
            assert_eq!(h.app.status.status_note, Some(h.app.i18n.t(COPIED)));
        } else {
            assert_eq!(h.copied, None, "copied, forbidden by the author");
            assert_eq!(h.app.status.status_note, Some(h.app.i18n.t(COPY_DENIED)));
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

/// P77 (Piero, 9/12): the search's box open with the keyboard, text selected on the page (by
/// dragging, then with a double click): the keyboard is the page's and the box stays open, so
/// Ctrl+C copies the selection, or, in a PDF whose author forbids copying, says so. Enter and
/// Shift+Enter go to the next and the previous result while the box is open, also with the
/// keyboard on the page (choice 7 changed by Piero on 9/12); Esc closes the box first and the
/// selection after (choice 6 of 7/12); with the box closed Enter goes back to the grid.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_c_after_selecting_with_the_search_open() {
    if own_folder_with("pdf_select_view::tests::ctrl_c_after_selecting_with_the_search_open", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-select-find", &[]);
    std::fs::write(dir.join("a.pdf"), fake::file(3, None)).unwrap();
    std::fs::write(dir.join("b.pdf"), fake::no_copy(fake::file(3, None))).unwrap();
    let mut h = Harness::new(&dir);
    let focused = |h: &Harness| h.ctx.memory(|m| m.has_focus(crate::pdf_find_view::field_id()));
    for (i, allowed) in [(0, true), (1, false)] {
        let p = open_pdf(&mut h, i);
        // At 100%: with the whole page as high as the window, the box covers the word clicked below.
        h.key(Key::Num1);
        h.key_with(Key::F, Modifiers::COMMAND);
        h.frame(vec![Event::Text("fake".into())]);
        h.until(|a| matches!(a.pdf.find.said(), crate::pdf_find::Said::Count { searching: false, .. }), "«fake» found");
        assert!(focused(&h) && h.app.pdf_find_open(), "Ctrl+F: the box with the keyboard");

        // Dragging, then a double click on a word, each with the box having the keyboard.
        for (by_drag, wanted) in [(true, "Page 1 of a fake"), (false, "international")] {
            h.key_with(Key::F, Modifiers::COMMAND);
            h.frame(Vec::new());
            assert!(focused(&h), "Ctrl+F: the keyboard back to the box");
            if by_drag {
                let (from, to) = (on_char(&h.app, &p, 0, 0, false), on_char(&h.app, &p, 0, 15, true));
                drag(&mut h, from, to);
            } else {
                // Past the time of a double click since the last click.
                for _ in 0..30 {
                    h.frame(Vec::new());
                }
                let word = on_char(&h.app, &p, 0, 18, false);
                double_click(&mut h, word);
            }
            assert_eq!(selected(&h.app, &p).as_deref(), Some(wanted));
            assert!(h.app.pdf_find_open(), "the box closed by selecting");
            h.app.status.status_note = None;
            copy(&mut h);
            assert!(h.app.clip.is_none(), "the file copied");
            if allowed {
                assert_eq!(h.copied.as_deref(), Some(wanted), "Ctrl+C after selecting, the box open");
                assert_eq!(h.app.status.status_note, Some(h.app.i18n.t(COPIED)));
            } else {
                assert_eq!(h.copied, None, "copied, forbidden by the author");
                assert_eq!(h.app.status.status_note, Some(h.app.i18n.t(COPY_DENIED)), "Ctrl+C said nothing");
            }
            assert!(!focused(&h), "the box kept the keyboard after the selection");
        }

        // The box open, the keyboard on the page: Enter and Shift+Enter go to the next and the
        // previous result (Piero, 9/12), the keyboard and the selection stay.
        let count = |h: &Harness| match h.app.pdf.find.said() {
            crate::pdf_find::Said::Count { n, .. } => n,
            said => panic!("no count: {said:?}"),
        };
        let first = count(&h);
        h.key(Key::Enter);
        assert_eq!(count(&h), first % 3 + 1, "Enter with the keyboard on the page");
        h.key_with(Key::Enter, Modifiers::SHIFT);
        assert_eq!(count(&h), first, "Shift+Enter with the keyboard on the page");
        assert!(h.app.viewing == Some(i) && !focused(&h), "Enter went back to the grid or to the box");
        assert_eq!(selected(&h.app, &p).as_deref(), Some("international"), "Enter took the selection away");

        // Esc: the box first, then the selection (choice 6); the viewer stays.
        h.key(Key::Escape);
        assert!(!h.app.pdf_find_open() && !h.app.pdf.docs[&p].select.is_empty(), "the first Esc is the box's");
        h.key(Key::Escape);
        assert!(h.app.pdf.docs[&p].select.is_empty() && h.app.viewing == Some(i), "the second Esc is the selection's");

        // Ctrl+F again: the box with the keyboard, Enter to the next result.
        h.key_with(Key::F, Modifiers::COMMAND);
        h.frame(Vec::new());
        let first = count(&h);
        h.key(Key::Enter);
        assert!(focused(&h) && h.app.viewing == Some(i), "Enter in the box went back to the grid");
        assert_eq!(count(&h), first % 3 + 1, "Enter in the box");
        // The box closed: Enter is the viewer's again, back to the grid.
        h.key(Key::Escape);
        h.key(Key::Enter);
        h.until(|a| a.viewing.is_none(), "Enter with the box closed: back to the grid");
        h.app.close_viewer();
        h.frame(Vec::new());
    }
}

/// Piero, 9/12: "Text copied" leaves the status bar by itself after 2 seconds (`COPIED_SECS`); that
/// copying is forbidden stays as the other notes of the bar (`watch::NOTE_SECS`). The window's
/// clock is the test's (`Harness::clock`), no waiting.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn text_copied_goes_after_two_seconds() {
    if own_folder_with("pdf_select_view::tests::text_copied_goes_after_two_seconds", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-select-note", &[]);
    std::fs::write(dir.join("a.pdf"), fake::file(1, None)).unwrap();
    std::fs::write(dir.join("b.pdf"), fake::no_copy(fake::file(1, None))).unwrap();
    let mut h = Harness::new(&dir);
    for (i, note, secs) in [(0, COPIED, super::COPIED_SECS), (1, COPY_DENIED, crate::watch::NOTE_SECS)] {
        let p = open_pdf(&mut h, i);
        let (from, to) = (on_char(&h.app, &p, 0, 0, false), on_char(&h.app, &p, 0, 15, true));
        drag(&mut h, from, to);
        let start = h.ctx.input(|i| i.time) + 1.0;
        h.clock = Some(start);
        copy(&mut h);
        let wanted = Some(h.app.i18n.t(note));
        assert_eq!(h.app.status.status_note, wanted);
        let mut times = vec![0.1, 1.9, 2.1, secs - 0.1, secs + 0.1];
        times.sort_by(f64::total_cmp);
        times.dedup();
        for after in times {
            h.clock = Some(start + after);
            h.frame(Vec::new());
            assert_eq!(h.app.status.status_note == wanted, after < secs, "{note} after {after} s");
        }
        h.clock = None;
        // PDFTAG: too much text for one copy, the page it goes up to is said.
        h.app.pdf.docs.get_mut(&p).unwrap().select.tell(crate::pdf_select::Tell::CopiedTo("made up".into(), 7));
        h.frame(Vec::new());
        let said = h.app.status.status_note.clone().unwrap();
        assert!(said == h.app.i18n.t_args(super::COPIED_TO, &[("page", "7")]) && said.contains('7'), "{said}");
        h.app.close_viewer();
        h.frame(Vec::new());
    }
}
