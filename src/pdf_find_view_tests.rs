//! Ctrl+F in the viewer of a PDF (#425), the whole app without a screen: with the stand-in engine,
//! and `#[ignore]` with the engine 1.2; and the box alone, where it is drawn whatever it says.

use eframe::egui::{self, Key, Modifiers};

use super::{COUNT, PLACED, Placed, SHOWN, STOPPED, Shown, TOO_MANY, field_id, find_box};
use crate::App;
use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::pdf::fake;
use crate::i18n::I18n;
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

/// Shift+Tab goes back through the bars of a PDF as Tab goes through them, also with the box of
/// Ctrl+F open (`window_keys`).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn shift_tab_goes_back_through_the_bars() {
    if own_folder_with("pdf_find_view::tests::shift_tab_goes_back_through_the_bars", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let (mut h, ..) = open_pdf("pdf-tab");
    crate::window_keys::both_ways(&mut h, "viewer, a PDF", 5);
    crate::window_keys::file_named(&mut h, "b.pdf");
    // Its pages in the strip, and its scroll bars: both once it is zoomed.
    h.app.zoom_bar.ask = Some(crate::zoom::Ask::To(3.0));
    h.frame(Vec::new());
    let names: Vec<String> = h.names().into_values().collect();
    let i18n = &h.app.i18n;
    for name in [i18n.t_args("pages-page", &[("n", "2")]), i18n.t("pdf-scroll-down"), i18n.t("pdf-scroll-across")] {
        assert!(names.contains(&name), "{name} not among {names:?}");
    }
    crate::window_keys::file_named(&mut h, "b.pdf");
    h.blur();
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(h.app.pdf_find_open() && focused(&h), "Ctrl+F: the box");
    crate::window_keys::both_ways(&mut h, "viewer, a PDF with the box of Ctrl+F", 5);
}

/// A PDF opened from the results of Find duplicates: the viewer is over them and has its keys, the
/// box Ctrl+F's. Back on the results the box is closed, and Ctrl+F opens none under them.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_f_over_the_duplicates() {
    if own_folder_with("pdf_find_view::tests::ctrl_f_over_the_duplicates", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let (mut h, ..) = open_pdf("pdf-find-duplicates");
    h.app.open_duplicates(None);
    h.app.duplicates.as_mut().unwrap().ended_without(&[], &[]);
    h.frame(Vec::new());
    assert!(!h.app.dup_page_shown() && h.app.viewing == Some(1));
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(h.app.pdf_find_open() && focused(&h), "Ctrl+F: the box");
    h.blur();
    assert!(h.app.pdf_find_has_keys(&h.ctx));
    h.key(Key::Escape);
    assert!(!h.app.pdf_find_open() && h.app.viewing == Some(1), "the first Esc is the box's");
    h.key_with(Key::F, Modifiers::COMMAND);
    h.app.close_viewer();
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(h.app.dup_page_shown() && !h.app.pdf.find.open, "the box stayed under the results");
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(!h.app.pdf.find.open && h.app.dup_page_shown(), "Ctrl+F under the results");
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(h.app.duplicates.is_none(), "Esc: the results closed");
}

/// #425, choices 5, 6, 7 and 8 of 7/12: Ctrl+F opens the box with the keyboard in it; what is typed
/// there is the box's, not the viewer's keys; «CAFE» finds «café» on each page, the count grows to
/// 5, the first result is on the page shown and painted apart; Enter and Shift+Enter go to the next
/// and the previous result, the box keeps the keyboard, a result off the window comes into view,
/// also with the keyboard elsewhere while the box is open (choice 7 changed by Piero, 9/12);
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
    // The box open, the keyboard elsewhere: Enter is still the box's (Piero, 9/12); closed, it
    // goes back to the grid.
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    h.blur();
    let said = h.app.pdf.find.said();
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.viewing == Some(1) && !focused(&h), "Enter outside the box, the box open: back to the grid, or the keyboard to the box");
    assert_ne!(h.app.pdf.find.said(), said, "Enter outside the box, the box open: not the next result");
    h.key(Key::Escape);
    h.key(Key::Enter);
    h.until(|a| a.viewing.is_none(), "Enter with the box closed: back to the grid");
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

/// The widest the box may be, in points: it was 420 to 780 as it said more (Piero, 7/12: too wide).
const WIDEST: f32 = 340.0;

/// A text drawn in a pass: what it says, whether egui cut it short, the rectangle it covers.
type Text = (String, bool, egui::Rect);

/// One pass of the box alone in a window of `size`, `query` typed and saying `said`: where the
/// box and its controls were drawn, and the texts drawn.
fn drawn(ctx: &egui::Context, size: egui::Vec2, i18n: &I18n, query: &str, said: Said) -> (Placed, Vec<Text>) {
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    let mut query = query.to_string();
    PLACED.with(|p| p.set(None));
    let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
        find_box(ui.ctx(), screen, i18n, &mut query, &Shown::saying(said));
    });
    // No painter: the textures are dropped as handled.
    out.textures_delta.clear();
    let mut texts = Vec::new();
    for c in &out.shapes {
        texts_of(&c.shape, &mut texts);
    }
    (PLACED.with(|p| p.get()).expect("the box drawn"), texts)
}

/// The texts of `shape`, with its groups opened.
fn texts_of(shape: &egui::Shape, out: &mut Vec<Text>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts_of(s, out)),
        egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.galley.elided, t.visual_bounding_rect())),
        _ => {}
    }
}

/// Where the box and its controls were drawn in one pass (`drawn`).
fn placed(ctx: &egui::Context, size: egui::Vec2, i18n: &I18n, query: &str, said: Said) -> Placed {
    drawn(ctx, size, i18n, query, said).0
}

/// Piero, 7/12 («Si muove! le dimensioni cambiano!»): the box, its field and its buttons are in the
/// same place and of the same size whatever the box says and whatever is typed, from the very pass
/// in which that changes: nothing typed, the pages looked through (also 9999 of them), a count
/// (also of 17228 and of 888888 results, with more to come or not), no results; in English and in
/// Italian, in a wide window and in one of 700 points. It is no wider than `WIDEST` and inside the
/// window. With the message of a document without text only its bottom is lower.
#[test]
fn the_box_stays_still_whatever_it_says() {
    let count = |n, total, searching| Said::Count { n, total, searching };
    let says = [
        Said::Searching { page: 1, pages: 600 },
        Said::Searching { page: 9999, pages: 9999 },
        count(1, 5, true),
        count(1, 5, false),
        count(3, 17228, true),
        count(17228, 17228, false),
        count(888_888, 888_888, false),
        Said::NoResults,
        Said::Nothing,
    ];
    for lang in ["en", "it"] {
        for size in [egui::vec2(1280.0, 800.0), egui::vec2(700.0, 500.0)] {
            let (ctx, i18n) = (egui::Context::default(), I18n::new(lang));
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            // The first pass of an area only measures it.
            placed(&ctx, size, &i18n, "", Said::Nothing);
            let first = placed(&ctx, size, &i18n, "", Said::Nothing);
            assert!(screen.contains_rect(first.whole), "{lang} {size:?}: the box {:?} off the window", first.whole);
            assert!(first.whole.width() <= WIDEST, "{lang} {size:?}: the box is {} points wide", first.whole.width());
            assert!(first.whole.bottom() <= crate::pdf_column::SHOW_MARGIN, "{lang} {size:?}: a result brought into view could stay under the box, down to {}", first.whole.bottom());
            for r in [first.field, first.prev, first.next, first.close] {
                assert!(first.whole.contains_rect(r) && r.width() > 10.0, "{lang} {size:?}: {r:?} not in the box {:?}", first.whole);
            }
            for said in says {
                for query in ["p", "pagina", "pagina pagina pagina pagina pagina pagina pagina pagina"] {
                    assert_eq!(placed(&ctx, size, &i18n, query, said), first, "{lang} {size:?}: moved with {query:?}, saying {said:?}");
                }
            }
            let scan = placed(&ctx, size, &i18n, "p", Said::NoText);
            let top = |p: Placed| (p.whole.left(), p.whole.right(), p.whole.top(), p.field, p.prev, p.next, p.close);
            assert_eq!(top(scan), top(first), "{lang} {size:?}: moved with the message of a document without text");
            assert!(screen.contains_rect(scan.whole), "{lang} {size:?}: the box {:?} off the window", scan.whole);
            assert_eq!(placed(&ctx, size, &i18n, "p", Said::NoResults), first, "{lang} {size:?}: not back after the message");
        }
    }
}

/// Audit 8/12 (PV.2, PM.1) in the box of 7/12, and P.1 of 15/12: a search stopped by the engine
/// (with and without results found before) or for too many results, an engine that cannot read the
/// text and a document without text. Each message is drawn once and whole (not cut short, inside
/// the box and inside the window), in English and in Italian, in a wide window and in one of 700
/// points; a search stopped after some results says their count too. The box's top, its field and its buttons stay where they were.
#[test]
fn every_message_of_the_box_is_whole() {
    use crate::pdf_select_view::{NO_TEXT, OLD_ENGINE};
    let messages = [
        (Said::Stopped { n: 0, total: 0 }, STOPPED),
        (Said::Stopped { n: 2, total: 7 }, STOPPED),
        (Said::TooMany { n: 999_999, total: 1_000_000 }, TOO_MANY),
        (Said::OldEngine, OLD_ENGINE),
        (Said::NoText, NO_TEXT),
    ];
    let top = |p: Placed| (p.whole.left(), p.whole.right(), p.whole.top(), p.field, p.prev, p.next, p.close);
    for lang in ["en", "it"] {
        for size in [egui::vec2(1280.0, 800.0), egui::vec2(700.0, 500.0)] {
            let (ctx, i18n) = (egui::Context::default(), I18n::new(lang));
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            // The first pass of an area only measures it.
            placed(&ctx, size, &i18n, "", Said::Nothing);
            let first = placed(&ctx, size, &i18n, "", Said::Nothing);
            for (said, id) in messages {
                // Shown as it is, without the message's `**` (P.1: too many results).
                let mut wanted = vec![i18n.t_plain(id, &[])];
                if let Said::Stopped { n, total: total @ 1.. } | Said::TooMany { n, total } = said {
                    wanted.push(i18n.t_args(COUNT, &[("n", &n.to_string()), ("total", &total.to_string())]));
                }
                assert_eq!(top(placed(&ctx, size, &i18n, "p", said)), top(first), "{lang} {size:?}: moved saying {said:?}");
                // Measured in the pass before: the box as tall as what it says.
                let (at, texts) = drawn(&ctx, size, &i18n, "p", said);
                assert_eq!(top(at), top(first), "{lang} {size:?}: moved saying {said:?}");
                assert!(screen.contains_rect(at.whole), "{lang} {size:?}: the box {:?} off the window, saying {said:?}", at.whole);
                for text in wanted {
                    let seen: Vec<&Text> = texts.iter().filter(|(t, ..)| *t == text).collect();
                    assert_eq!(seen.len(), 1, "{lang} {size:?}: {text:?} drawn {} times, saying {said:?}", seen.len());
                    let (_, cut, rect) = seen[0];
                    assert!(!cut, "{lang} {size:?}: {text:?} cut short");
                    assert!(at.whole.contains_rect(*rect) && screen.contains_rect(*rect), "{lang} {size:?}: {text:?} at {rect:?}, the box {:?}", at.whole);
                }
            }
        }
    }
}

/// The same in the whole app, with the stand-in engine: from Ctrl+F through each letter typed, the
/// pages looked through, the count and «No results», the box is where it was in every pass.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn typing_and_searching_do_not_move_the_box() {
    if own_folder_with("pdf_find_view::tests::typing_and_searching_do_not_move_the_box", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let (mut h, ..) = open_pdf("pdf-find-still");
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    let first = PLACED.with(|p| p.get()).expect("the box drawn");
    // One pass with `events`: the box where it was; what it says.
    let pass = |h: &mut Harness, events: Vec<egui::Event>| {
        PLACED.with(|p| p.set(None));
        h.frame(events);
        let what = h.app.pdf.find.said();
        assert_eq!(PLACED.with(|p| p.get()), Some(first), "the box moved, {:?} typed, saying {what:?}", h.app.pdf.find.query);
        what
    };
    let mut said = std::collections::BTreeSet::new();
    // Passes until the box says `end`, each with the box where it was.
    let mut until = |h: &mut Harness, end: Said| {
        let wait = crate::test_wait::Wait::within(crate::test_wait::SECS);
        loop {
            let what = pass(h, Vec::new());
            said.insert(format!("{:?}", std::mem::discriminant(&what)));
            if what == end {
                break;
            }
            wait.check(|| format!("the box saying {end:?}: {what:?}"));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    for letter in ["C", "A", "F", "E"] {
        pass(&mut h, vec![egui::Event::Text(letter.into())]);
    }
    until(&mut h, Said::Count { n: 1, total: 5, searching: false });
    pass(&mut h, vec![egui::Event::Text("x".into())]);
    until(&mut h, Said::NoResults);
    assert!(said.len() >= 2, "the box said only {said:?}");
}

/// An engine before 1.2: the box says the engine cannot read the text (`pdf-text-old-engine`), not
/// that the document may be a scan (PM.1, audit 8/12); one message, whole: in a window of 700
/// points too, in Italian and in English, every word of it is inside the window and inside the box,
/// not cut short (Piero, 7/12: on a scan the message could not be read).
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
    for (lang, width) in [("it", 1280.0), ("it", 700.0), ("en", 700.0), ("en", 1280.0)] {
        (h.app.i18n, h.size) = (I18n::new(lang), egui::vec2(width, 800.0));
        // The window resized, then the box measured and placed.
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert_eq!(h.app.pdf.find.said(), Said::OldEngine);
        let message = h.app.i18n.t(crate::pdf_select_view::OLD_ENGINE);
        assert!(h.visible(&message), "{lang} {width}: the message not shown");
        assert!(!h.visible(&h.app.i18n.t(crate::pdf_select_view::NO_TEXT)), "{lang} {width}: said as a scan");
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, h.size);
        let whole = PLACED.with(|p| p.get()).expect("the box drawn").whole;
        assert!(screen.contains_rect(whole) && whole.width() <= WIDEST, "{lang} {width}: the box {whole:?}");
        let texts = h.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = s { Some(t) } else { None });
        let drawn: Vec<_> = texts.filter(|t| t.galley.text() == message).collect();
        assert_eq!(drawn.len(), 1, "{lang} {width}: the message drawn {} times", drawn.len());
        let (galley, rect) = (&drawn[0].galley, drawn[0].visual_bounding_rect());
        assert!(!galley.elided, "{lang} {width}: the message cut short");
        assert!(screen.contains_rect(rect) && whole.contains_rect(rect), "{lang} {width}: the message at {rect:?}, the box {whole:?}");
    }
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
    // The box is drawn, and takes the keyboard, once the first page is shown: typed before, the
    // query went nowhere and the search never started.
    let wait = crate::test_wait::Wait::within(60);
    while !focused(h) {
        wait.check(|| format!("the box of {name} with the keyboard"));
        h.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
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

/// D4 (16/12): the PDF searched with Ctrl+F changed on the disk and opened again (or read again
/// with F5): the results and the count found in it before go, what was typed is looked for again
/// in the PDF as it is now. Here 5 «café» before, 2 after.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_f_on_a_pdf_read_again_looks_for_it_again() {
    if own_folder_with("pdf_find_view::tests::ctrl_f_on_a_pdf_read_again_looks_for_it_again", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let (mut h, b, file) = open_pdf("pdf-find-again");
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(vec![egui::Event::Text("cafe".into())]);
    h.until(|a| a.pdf.find.said() == Said::Count { n: 1, total: 5, searching: false }, "the five «café» found");
    h.key(Key::Escape);
    h.app.close_viewer();
    h.frame(Vec::new());
    std::fs::write(&file, fake::file(2, None)).unwrap();
    h.app.activate(1);
    h.until(|a| a.pdf_open().as_deref() == Some(b.as_str()), "the PDF shown again");
    assert!(h.app.pdf.find.results().0.len() <= 2, "the results of the PDF before kept: {:?}", h.app.pdf.find.said());
    h.key_with(Key::F, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert!(h.app.pdf_find_open() && h.app.pdf.find.query == "cafe", "the box, with what was typed");
    assert!(!matches!(h.app.pdf.find.said(), Said::Count { total: 5, .. }), "the count of the PDF before");
    h.until(|a| a.pdf.find.said() == Said::Count { n: 1, total: 2, searching: false }, "the two «café» of the PDF as it is now");
}

/// TK1 (keys check of 18/12, Piero: in the 0.79.0): "Now" in the Keys list has the Esc of the
/// text selected and Enter and Esc of Ctrl+F's box only while those keys are theirs: not with the
/// guide, the Options or a window that asks open, whose Esc it is (`help_esc`, `options_esc`,
/// `asking_keys`). Without them, the rows are back.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn pdf_keys_under_now_only_while_they_are_theirs() {
    if own_folder_with("pdf_find_view::tests::pdf_keys_under_now_only_while_they_are_theirs", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let (mut h, b, _) = open_pdf("pdf-find-now");
    h.app.keys_open = true;
    h.key_with(Key::A, Modifiers::COMMAND);
    h.until(|a| !a.pdf.docs[&b].select.is_empty(), "Ctrl+A: all the text selected");
    let now = |h: &mut Harness| {
        (0..2).for_each(|_| h.frame(Vec::new()));
        h.app.now_keys(&h.ctx)
    };
    for (row, what) in [("hint-pdf-selected", "the selection"), ("hint-pdf-find", "the box")] {
        if row == "hint-pdf-find" {
            // The box open, the keyboard on the page: its Esc comes first, the selection kept.
            h.key_with(Key::F, Modifiers::COMMAND);
            h.frame(Vec::new());
            h.blur();
            assert!(h.app.pdf_find_open() && !focused(&h));
        }
        assert!(now(&mut h).contains(&row), "{what}: not under Now");
        h.app.help.open = true;
        assert!(!now(&mut h).contains(&row), "{what}: under Now with the guide open");
        h.app.help.open = false;
        h.app.options = true;
        assert!(!now(&mut h).contains(&row), "{what}: under Now with the Options open");
        h.key(Key::Escape);
        assert!(!h.app.options, "Esc did not close the Options");
        h.app.about = true;
        assert!(!now(&mut h).contains(&row), "{what}: under Now with a window that asks");
        h.key(Key::Escape);
        assert!(!h.app.about, "Esc did not close About");
        assert!(!h.app.pdf.docs[&b].select.is_empty() && h.app.viewing == Some(1), "{what}: Esc of a window took the selection away or closed the viewer");
        assert_eq!(h.app.pdf_find_open(), row == "hint-pdf-find", "{what}: Esc of a window closed the box");
        assert!(now(&mut h).contains(&row), "{what}: not under Now, the windows closed");
    }
}
