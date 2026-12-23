//! The page of `pdf_pages` in the app, without a screen: opened with Ctrl + E, its keys, the pointer,
//! a PDF that cannot be changed. The PDFs are made up (`pdf::fake`): their names, their pages and
//! what they say of themselves are of these tests only.

use std::ffi::OsStr;

use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2};

use super::view::{Offs, cell_id};
use super::{KEYS, Page, keys, pretend_on, view};
use crate::App;
use crate::audit_family_1::{Harness, folder, guard, own_folder, own_folder_with};
use crate::i18n::I18n;
use crate::pdf::fake;

const CTRL: Modifiers = Modifiers::COMMAND;

fn both() -> Modifiers {
    Modifiers::COMMAND | Modifiers::SHIFT
}

/// The test `name` in a process of its own, where every PDF is a fake one.
fn own(name: &str) -> bool {
    own_folder_with(&format!("pdf_pages::app_tests::{name}"), &[(fake::VAR, OsStr::new("1"))])
}

/// The grid on a.png and doc.pdf, with doc.pdf selected.
fn on_pdf(name: &str, pdf: &[u8]) -> Harness {
    let dir = folder(name, &["a.png"]);
    std::fs::write(dir.join("doc.pdf"), pdf).unwrap();
    let mut h = Harness::new(&dir);
    h.app.i18n = I18n::new("en");
    select(&mut h, 1);
    h
}

fn select(h: &mut Harness, at: usize) {
    (h.app.cursor, h.app.selected, h.app.focus) = (true, at, crate::Focus::Grid);
    h.frame(Vec::new());
}

/// The pages of the PDF selected, opened with Ctrl + E.
fn open(h: &mut Harness) {
    h.key_with(Key::E, CTRL);
    h.until(|a| a.pdf_pages.page.is_some(), "the pages opened");
    h.keep_painted = true;
    h.frame(Vec::new());
    h.frame(Vec::new());
}

fn opened(name: &str, pdf: &[u8]) -> Harness {
    let mut h = on_pdf(name, pdf);
    open(&mut h);
    h
}

fn page(h: &Harness) -> &Page {
    h.app.pdf_pages.page.as_ref().expect("the pages closed")
}

/// The plan, the pages ticked, the one with the keyboard.
fn state(h: &Harness) -> (String, Vec<usize>, usize) {
    let p = page(h);
    (p.order.plan(), p.choice.pages(true), p.look.cursor)
}

/// Where the page `from` of the file is drawn, the last change drawn too.
fn at(h: &mut Harness, from: u32) -> Pos2 {
    h.frame(Vec::new());
    h.frame(Vec::new());
    h.ctx.read_response(cell_id(from)).expect("the page not drawn").rect.center()
}

fn drag(h: &mut Harness, from: Pos2, to: Pos2, end: impl FnOnce(&mut Harness)) {
    let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    h.frame(vec![Event::PointerMoved(from)]);
    h.frame(vec![button(from, true)]);
    h.frame(vec![Event::PointerMoved(from + (to - from) * 0.5)]);
    h.frame(vec![Event::PointerMoved(to)]);
    h.frame(Vec::new());
    end(h);
    h.frame(vec![button(to, false)]);
    h.frame(Vec::new());
}

/// Ctrl + E on a PDF opens its pages and "Edit pages…" is in place of "Edit image…"; without the
/// switch nothing changes: the key does nothing, the entry is the editor's, greyed out. On a PDF
/// and a picture together it is the editor's, as before. Esc goes back to the grid.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_e_on_a_pdf() {
    if own("ctrl_e_on_a_pdf") {
        return;
    }
    let mut h = on_pdf("pages-open", &fake::file(5, None));
    if !super::on() {
        h.key_with(Key::E, CTRL);
        h.frame(Vec::new());
        let (label, _, off) = h.app.edit_entry(None);
        assert!(!h.app.pdf_pages_shown() && h.app.editor.is_none());
        assert_eq!((label, off.is_some()), ("menu-edit-image", true));
        let rows = h.app.keys_rows(&["hint-grid-images"]);
        assert!(rows.contains(&("Ctrl + E".into(), "edit image".into())), "{rows:?}");
    }
    let _on = pretend_on();
    assert_eq!(h.app.edit_entry(None).0, "menu-edit-pages");
    assert_eq!(h.app.edit_entry(None).2, None);
    let rows = h.app.keys_rows(&["hint-grid-images"]);
    assert!(rows.contains(&("Ctrl + E".into(), "edit pages".into())), "{rows:?}");
    open(&mut h);
    assert_eq!(state(&h), ("0-4".into(), vec![], 0));
    assert!(h.visible("Pages of doc.pdf") && !h.app.keys_free());
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(!h.app.pdf_pages_shown() && h.app.viewing.is_none() && h.app.selected == 1, "Esc: not back in the grid");

    // A picture has its editor, as before.
    select(&mut h, 0);
    assert_eq!((h.app.edit_entry(None).0, h.app.edit_entry(None).2), ("menu-edit-image", None));
    // Two PDFs at once.
    let mut h = on_pdf("pages-open-two", &fake::file(5, None));
    let pdf = h.app.files()[1].path.clone();
    assert!(h.app.pdf_pages_offered(&[pdf.clone(), pdf.clone()]) && !h.app.pdf_pages_offered(&[pdf, "a.png".into()]) && !h.app.pdf_pages_offered(&[]));
    h.app.select_all();
    h.frame(Vec::new());
    assert_eq!(h.app.edit_entry(None).0, "menu-edit-image", "a picture and a PDF");
}

/// From the viewer the page shown is already ticked, with the keyboard on it; Esc goes back to the
/// viewer.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn from_the_viewer_the_page_shown_is_ticked() {
    if own("from_the_viewer_the_page_shown_is_ticked") {
        return;
    }
    let _on = pretend_on();
    let mut h = on_pdf("pages-viewer", &fake::file(5, None));
    h.app.activate(1);
    let doc = h.app.files()[1].path.clone();
    h.until(|a| a.pdf_status(&doc).is_some(), "the PDF shown");
    h.key(Key::PageDown);
    h.key(Key::PageDown);
    h.until(|a| a.pdf_status(&doc).is_some_and(|(_, (n, _))| n == 3), "page 3 shown");
    let rows = h.app.keys_rows(&["hint-pdf-pages"]);
    assert_eq!(rows.iter().filter(|r| **r == ("Ctrl + E".into(), "edit pages".into())).count(), 1, "{rows:?}");
    open(&mut h);
    assert_eq!(state(&h), ("0-4".into(), vec![2], 2));
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert!(!h.app.pdf_pages_shown() && h.app.viewing == Some(1), "Esc: not back in the viewer");
}

/// Every key of the Keys list does what it says, and nothing under the page: Save and Save as,
/// not written yet here, are in `the_commands_asked`.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_keys_of_the_page() {
    if own("the_keys_of_the_page") {
        return;
    }
    let _on = pretend_on();
    let mut h = opened("pages-keys", &fake::file(30, None));
    let cols = page(&h).look.cols;
    assert!(cols > 3 && cols < 15, "{cols}");
    let shift = Modifiers::SHIFT;
    let none = Modifiers::NONE;
    // Key, then the plan, the pages ticked, the page with the keyboard.
    let steps: Vec<(Key, Modifiers, &str, Vec<usize>, usize)> = vec![
        (Key::ArrowRight, none, "0-29", vec![], 1),
        (Key::ArrowDown, none, "0-29", vec![], 1 + cols),
        (Key::ArrowUp, none, "0-29", vec![], 1),
        (Key::End, none, "0-29", vec![], 29),
        (Key::Home, none, "0-29", vec![], 0),
        (Key::PageDown, none, "0-29", vec![], (page(&h).look.rows * cols).min(29)),
        (Key::PageUp, none, "0-29", vec![], 0),
        (Key::ArrowLeft, none, "0-29", vec![], 0),
        (Key::Space, none, "0-29", vec![0], 0),
        (Key::ArrowRight, none, "0-29", vec![0], 1),
        (Key::ArrowRight, none, "0-29", vec![0], 2),
        (Key::Space, shift, "0-29", vec![0, 1, 2], 2),
        (Key::R, CTRL, "0-2r1 3-29", vec![0, 1, 2], 2),
        (Key::R, both(), "0-29", vec![0, 1, 2], 2),
        (Key::ArrowRight, CTRL, "3 0-2 4-29", vec![1, 2, 3], 3),
        (Key::ArrowLeft, CTRL, "0-29", vec![0, 1, 2], 2),
        (Key::Delete, none, "3-29", vec![], 0),
        (Key::Z, CTRL, "0-29", vec![0, 1, 2], 0),
        (Key::Y, CTRL, "3-29", vec![], 0),
        (Key::Z, CTRL, "0-29", vec![0, 1, 2], 0),
        (Key::Z, both(), "3-29", vec![], 0),
        (Key::A, CTRL, "3-29", (0..27).collect(), 0),
    ];
    for (n, (key, modifiers, plan, ticked, cursor)) in steps.into_iter().enumerate() {
        h.key_with(key, modifiers);
        h.frame(Vec::new());
        assert_eq!(state(&h), (plan.to_string(), ticked, cursor), "step {n}: {key:?} {modifiers:?}");
        let focused = h.ctx.memory(|m| m.focused());
        assert_eq!(focused, Some(cell_id(page(&h).order.sheets()[cursor].from)), "step {n}: {key:?}: the keyboard");
    }
    assert!(h.app.viewing.is_none() && h.app.selected == 1 && h.app.marked.is_empty() && !h.app.asking(), "a key reached the grid");
    // Tab goes round the buttons, never lost, and the grid under it stays still. There Space and
    // the arrows are the buttons'; Ctrl + Z works from there too.
    for n in 0..30 {
        h.key(Key::Tab);
        h.frame(Vec::new());
        assert!(h.ctx.memory(|m| m.focused()).is_some(), "Tab {n}: the keyboard lost");
    }
    h.app.pdf_pages.page.as_mut().unwrap().look.go(0);
    h.frame(Vec::new());
    h.frame(Vec::new());
    h.key(Key::Tab);
    h.frame(Vec::new());
    let before = state(&h);
    h.key(Key::ArrowRight);
    assert_eq!(state(&h), before, "an arrow on a button moved among the pages");
    h.key_with(Key::Z, CTRL);
    assert_eq!(state(&h).0, "0-29", "Ctrl + Z with the keyboard on a button");
    // Ctrl + C copies no file of the grid under the page.
    h.blur();
    h.frame(vec![Event::Copy]);
    h.frame(Vec::new());
    assert!(h.app.clip.is_none() && h.app.act.is_none(), "Ctrl + C copied the files under the page");
}

/// After Undo and Redo the keyboard is on the first page ticked, wherever it was; with none ticked
/// it stays on its page.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn undo_and_redo_go_to_the_pages_ticked() {
    if own("undo_and_redo_go_to_the_pages_ticked") {
        return;
    }
    let _on = pretend_on();
    let mut h = opened("pages-undo", &fake::file(5, None));
    let none = Modifiers::NONE;
    let steps: Vec<(Key, Modifiers, &str, Vec<usize>, usize)> = vec![
        (Key::ArrowRight, none, "0-4", vec![], 1),
        (Key::Space, none, "0-4", vec![1], 1),
        (Key::R, CTRL, "0 1r1 2-4", vec![1], 1),
        (Key::End, none, "0 1r1 2-4", vec![1], 4),
        (Key::Z, CTRL, "0-4", vec![1], 1),
        (Key::End, none, "0-4", vec![1], 4),
        (Key::Y, CTRL, "0 1r1 2-4", vec![1], 1),
        (Key::Space, none, "0 1r1 2-4", vec![], 1),
        (Key::End, none, "0 1r1 2-4", vec![], 4),
        (Key::Z, CTRL, "0-4", vec![], 4),
        (Key::Y, CTRL, "0 1r1 2-4", vec![], 4),
    ];
    for (n, (key, modifiers, plan, ticked, cursor)) in steps.into_iter().enumerate() {
        h.key_with(key, modifiers);
        h.frame(Vec::new());
        assert_eq!(state(&h), (plan.to_string(), ticked, cursor), "step {n}: {key:?} {modifiers:?}");
        let focused = h.ctx.memory(|m| m.focused());
        assert_eq!(focused, Some(cell_id(page(&h).order.sheets()[cursor].from)), "step {n}: the keyboard");
    }
}

/// F1 from the viewer of a PDF opens the guide on the page of PDFs at its top, as before; from the
/// pages at their section, in both languages; F1 again closes it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn f1_opens_their_section() {
    if own("f1_opens_their_section") {
        return;
    }
    let _on = pretend_on();
    for lang in ["en", "it"] {
        let mut h = on_pdf(&format!("pages-help-{lang}"), &fake::file(3, None));
        h.app.i18n = I18n::new(lang);
        h.app.activate(1);
        h.until(|a| a.pdf_open().is_some(), "the PDF in the viewer");
        for pages in [false, true] {
            if pages {
                open(&mut h);
            }
            h.key(Key::F1);
            for _ in 0..20 {
                h.frame(Vec::new());
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            let down = h.app.help.scrolled;
            assert!(h.app.help.open && if pages { down > 200.0 } else { down < 1.0 }, "{lang}, pages {pages}: at {down}");
            h.key(Key::F1);
            h.frame(Vec::new());
            assert!(!h.app.help.open && h.app.pdf_pages_shown() == pages, "{lang}, pages {pages}: F1 again");
        }
    }
}

/// The last page cannot go: with all of them ticked Del does nothing and the page says why, the
/// button says it too; with none ticked the same for turning and moving.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_page_stays() {
    if own("one_page_stays") {
        return;
    }
    let _on = pretend_on();
    let mut h = opened("pages-last", &fake::file(3, None));
    for (key, modifiers) in [(Key::Delete, Modifiers::NONE), (Key::R, CTRL), (Key::ArrowRight, CTRL)] {
        h.key_with(key, modifiers);
        h.frame(Vec::new());
        assert_eq!((state(&h).0.as_str(), page(&h).note), ("0-2", Some("pages-none-chosen")), "{key:?}");
    }
    h.key_with(Key::A, CTRL);
    h.frame(Vec::new());
    assert_eq!((state(&h).1.len(), page(&h).note), (3, None));
    assert_eq!(page(&h).off(&super::Do::Remove), Some("tiff-error-no-pages"));
    h.key(Key::Delete);
    h.frame(Vec::new());
    assert_eq!(state(&h).0, "0-2", "every page taken out");
    assert!(h.visible("At least one page must stay in the file."), "{:?}", h.painted);
    h.key(Key::Space);
    h.key(Key::Delete);
    h.frame(Vec::new());
    assert_eq!((state(&h).0.as_str(), page(&h).note), ("0", None));
}

/// With 1,000 pages only those in sight have their small picture made, those far from them go; a
/// page moved or turned draws nothing again, and is shown turned.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn only_the_pages_in_sight_are_drawn() {
    if own("only_the_pages_in_sight_are_drawn") {
        return;
    }
    let _on = pretend_on();
    let mut h = opened("pages-many", &fake::file(1000, None));
    let seen = |h: &Harness| (page(h).look.rows + 2) * page(h).look.cols;
    let all = seen(&h);
    assert!(all < 100, "{all} pages in sight");
    let made = |a: &App| a.pdf_pages.page.as_ref().unwrap().look.pictures.len();
    h.until(|a| made(a) >= 14, "the small pictures of the first pages");
    for _ in 0..20 {
        h.frame(Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(page(&h).look.pictures.keys().all(|n| *n < all), "{:?}", page(&h).look.pictures.keys());
    h.key(Key::End);
    h.frame(Vec::new());
    h.until(|a| a.pdf_pages.page.as_ref().unwrap().look.pictures.contains_key(&999), "the last page drawn");
    assert!(page(&h).look.pictures.keys().all(|n| *n >= 1000 - all), "{:?}", page(&h).look.pictures.keys());

    // The first page turned: its own picture, on its side, the bottom left corner at the top left.
    h.key(Key::Home);
    h.frame(Vec::new());
    h.until(|a| a.pdf_pages.page.as_ref().unwrap().look.pictures.contains_key(&0), "the first page drawn again");
    h.frame(Vec::new());
    let picture = |h: &Harness| page(h).look.pictures[&0].as_ref().unwrap().id();
    let (id, before) = (picture(&h), h.large_pictures());
    assert!(before.contains(&(id, false, [0, 0])), "{before:?}");
    h.key(Key::Space);
    h.key_with(Key::R, CTRL);
    h.frame(Vec::new());
    assert_eq!(picture(&h), id, "drawn again");
    assert!(h.large_pictures().contains(&(id, true, [0, 1])), "not clockwise: {:?}", h.large_pictures());
    h.key_with(Key::R, both());
    h.key_with(Key::R, both());
    h.frame(Vec::new());
    assert!(h.large_pictures().contains(&(id, true, [1, 0])), "not anticlockwise: {:?}", h.large_pictures());
}

/// A click ticks, with Shift up to there; a page dragged goes where the line is, alone when it is not
/// ticked, with the others when it is; Esc while dragging leaves all as it was and the page open.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn clicked_and_dragged() {
    if own("clicked_and_dragged") {
        return;
    }
    let _on = pretend_on();
    let mut h = opened("pages-drag", &fake::file(5, None));
    let spot = at(&mut h, 1);
    h.click(spot);
    assert_eq!(state(&h).1, [1]);
    let to = at(&mut h, 3);
    let button = |pressed| Event::PointerButton { pos: to, button: PointerButton::Primary, pressed, modifiers: Modifiers::SHIFT };
    h.frame(vec![Event::PointerMoved(to), Event::ModifiersChanged(Modifiers::SHIFT)]);
    h.frame(vec![button(true)]);
    h.frame(vec![button(false)]);
    h.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    assert_eq!(state(&h).1, [1, 2, 3], "Shift + click");

    // Page 5, not ticked, to the left of page 1: alone, and now the one ticked.
    let (from, to) = (at(&mut h, 4), at(&mut h, 0) - egui::vec2(50.0, 0.0));
    drag(&mut h, from, to, |h| {
        assert!(h.visible("Move 1 page"), "{:?}", h.painted);
        assert_eq!(state(h).0, "0-4", "moved before it was let go");
    });
    assert_eq!(state(&h), ("4 0-3".into(), vec![0], 0));
    // Two ticked, dragged by one of them past the end.
    let spot = at(&mut h, 0);
    h.click(spot);
    let (from, to) = (at(&mut h, 0), at(&mut h, 3) + egui::vec2(50.0, 0.0));
    drag(&mut h, from, to, |h| assert!(h.visible("Move 2 pages"), "{:?}", h.painted));
    assert_eq!(state(&h).0, "1-4 0");
    assert_eq!(state(&h).1, [3, 4], "the pages moved are no longer the ones ticked");
    // Esc, and let go outside the pages.
    let (from, to) = (at(&mut h, 1), at(&mut h, 3));
    drag(&mut h, from, to, |h| h.key(Key::Escape));
    assert_eq!(state(&h).0, "1-4 0", "moved after Esc");
    drag(&mut h, from, egui::pos2(600.0, 5.0), |_| {});
    assert_eq!(state(&h).0, "1-4 0", "moved when let go on the title");
}

/// A PDF that cannot be changed opens all the same: a line at the top says why, the keys, the drag
/// and the buttons change nothing, and the Keys list leaves those keys out. One with a signature has
/// its line and can be changed.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_pdf_that_cannot_be_changed() {
    if own("a_pdf_that_cannot_be_changed") {
        return;
    }
    let _on = pretend_on();
    let titles = |h: &Harness| h.app.keys_groups(KEYS).into_iter().filter_map(|g| g.title).collect::<Vec<_>>();
    for (mark, id) in [("+nochange", "pdfpages-denied"), ("+hayro", "pdfpages-backup-engine"), ("+old", "pdfpages-old-engine")] {
        let mut h = opened(&format!("pages-{}", &mark[1..]), &fake::with_mark(fake::file(4, None), mark));
        let said = h.app.i18n.t(id);
        assert!(said != id && h.painted.iter().any(|(t, _)| *t == said), "{mark}: {:?}", h.painted);
        h.key(Key::Space);
        for (key, modifiers) in [(Key::R, CTRL), (Key::Delete, Modifiers::NONE), (Key::ArrowRight, CTRL)] {
            h.key_with(key, modifiers);
        }
        let (from, to) = (at(&mut h, 0), at(&mut h, 3));
        drag(&mut h, from, to, |_| {});
        assert_eq!((state(&h).0.as_str(), state(&h).1), ("0-3", vec![0]), "{mark}");
        assert!(h.app.pdf_pages_offs().save.iter().all(|off| off.as_ref() == Some(&said)), "{mark}");
        assert_eq!(titles(&h), ["Pages", "File"], "{mark}");
        assert!(!h.app.keys_rows(KEYS).iter().any(|(k, _)| k.starts_with("Ctrl + S")), "{mark}");
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(!h.app.pdf_pages_shown(), "{mark}: Esc");
    }
    let mut h = opened("pages-signed", &fake::with_mark(fake::file(4, None), "+signed"));
    assert!(h.painted.iter().any(|(t, _)| *t == h.app.i18n.t("pdfpages-signed")), "{:?}", h.painted);
    h.key(Key::Space);
    h.key_with(Key::R, CTRL);
    assert_eq!(state(&h).0, "0r1 1-3");
    assert_eq!(titles(&h), ["Pages", "Edits", "File"]);
}

/// Changes not saved: Esc does not lose them (Save asks: `save`), and an address from outside waits.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn changes_not_lost() {
    if own("changes_not_lost") {
        return;
    }
    let _on = pretend_on();
    let mut h = opened("pages-changed", &fake::file(4, None));
    h.key(Key::Space);
    h.key_with(Key::R, CTRL);
    h.key(Key::Escape);
    h.frame(Vec::new());
    assert_eq!(state(&h).0, "0r1 1-3", "closed with changes not saved");
    assert!(h.app.holds_outside());
    h.app.close_pdf_pages();
    assert!(!h.app.pdf_pages_shown() && !h.app.holds_outside());
}

/// A PDF with a password not typed yet: "Edit pages…" is off and says to open it first, once its
/// thumbnail has told; asked before, the same comes as an error. With the password it opens.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_pdf_with_a_password() {
    if own("a_pdf_with_a_password") {
        return;
    }
    let _on = pretend_on();
    // A password made up for this test.
    let mut h = on_pdf("pages-password", &fake::locked(fake::file(3, None), "made-up", false));
    h.until(|a| a.thumbs.contains_key(&1), "the thumbnail");
    let thumb = h.app.thumbs.remove(&1).unwrap();
    let said = h.app.i18n.t("pdfpages-password");
    h.app.open_pdf_pages(&h.ctx, None);
    h.until(|a| !a.pdf_pages_shown(), "the PDF read");
    assert_eq!(h.app.error.take(), Some(said.clone()));
    h.app.thumbs.insert(1, thumb);
    assert_eq!(h.app.edit_entry(None).2, Some(said));
    assert_eq!(not_opened(&mut h), Some(h.app.i18n.t("pdfpages-password")));
    let place = (h.app.base.clone(), h.app.files()[1].path.clone());
    crate::pdf_password::give(place, crate::pdf_engine::Password::new("made-up"));
    open(&mut h);
    assert_eq!(state(&h).0, "0-2");
}

/// Ctrl + E that opens nothing: what the status bar says, taken away.
#[track_caller]
fn not_opened(h: &mut Harness) -> Option<String> {
    h.app.status.status_note = None;
    h.key_with(Key::E, CTRL);
    let a = &h.app;
    assert_eq!((a.pdf_pages_shown(), a.editor.is_some(), a.error.as_deref()), (false, false, None));
    h.app.status.status_note.take()
}

/// Ctrl + E on PDFs whose pages it cannot open says why in the status bar, as the menu's entry:
/// several of them, one in a trash (in the grid and in the viewer). Nothing is said with nothing
/// chosen, without the switch, nor with a picture among the PDFs: it opens in the editor, as before.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_e_says_why_not() {
    if own("ctrl_e_says_why_not") {
        return;
    }
    let mut h = on_pdf("pages-why", &fake::file(3, None));
    let pdf = h.app.files()[1].path.clone();
    std::fs::write(guard().join("pages-why/two.pdf"), fake::file(2, None)).unwrap();
    h.app.refresh();
    h.until(|a| a.files().len() == 3 && a.listing_pending.is_empty(), "the second PDF listed");
    select(&mut h, 1);
    let two = h.app.files()[2].path.clone();
    h.app.marked = [pdf.clone(), two].into_iter().collect();
    assert_eq!(not_opened(&mut h), None, "without the switch");
    let _on = pretend_on();
    assert_eq!(not_opened(&mut h), Some(h.app.i18n.t("pdfpages-choose-one")));
    h.app.marked.clear();
    h.app.cursor = false;
    assert_eq!(not_opened(&mut h), None, "nothing chosen");
    h.app.select_all();
    h.key_with(Key::E, CTRL);
    assert!(h.app.editor.is_some() && h.app.status.status_note.is_none(), "the picture among PDFs not in the editor");

    let mut h = on_pdf(crate::source::TRASH_DIR, &fake::file(3, None));
    let said = h.app.i18n.t("off-trash-change");
    assert_eq!(not_opened(&mut h), Some(said.clone()), "in the grid of a trash");
    h.app.activate(1);
    h.until(|a| a.pdf_open().is_some(), "the PDF in the viewer");
    assert_eq!(not_opened(&mut h), Some(said), "in the viewer");
}

/// Without the PDF engine Ctrl + E says that it is missing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn ctrl_e_without_the_engine() {
    if own_folder("pdf_pages::app_tests::ctrl_e_without_the_engine") {
        return;
    }
    let _on = pretend_on();
    let mut h = on_pdf("pages-no-engine", &fake::file(3, None));
    assert!(!crate::pdf::engine_there(), "a PDF engine in the test");
    assert_eq!(not_opened(&mut h), Some(h.app.i18n.t("pdf-engine-missing")));
}

/// The errors of the engine (`id\u{1}detail`) are said in the user's language, never as they come: the
/// PDF not read, over the grid; what can be done with it not known, at the top with the tools off.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_errors_of_the_engine_in_words() {
    if own("the_errors_of_the_engine_in_words") {
        return;
    }
    let _on = pretend_on();
    let mut h = on_pdf("pages-errors", &fake::file(3, None));
    let error = "pdf-engine-failed\u{1}made up".to_string();
    for (lang, said) in [("en", "The PDF engine stopped working."), ("it", "Il motore PDF ha smesso di funzionare.")] {
        h.app.i18n = I18n::new(lang);
        let come = |h: &mut Harness, read| {
            let (tx, come) = std::sync::mpsc::channel();
            tx.send(read).unwrap();
            h.app.pdf_pages.opening = Some(super::open::Opening { path: "doc.pdf".into(), shown: None, come });
            h.frame(Vec::new());
        };
        come(&mut h, Err(error.clone()));
        let shown = h.app.error.take().expect("no error");
        assert!(shown.starts_with(said) && !shown.contains("pdf-engine-failed"), "{lang}: {shown:?}");
        assert!(!h.app.pdf_pages_shown());

        let mut page = made(3);
        page.can = Err(error.clone());
        come(&mut h, Ok(page));
        let barred = h.app.pdf_pages_offs().barred.expect("the tools on");
        assert!(barred.starts_with(said) && !barred.contains("pdf-engine-failed"), "{lang}: {barred:?}");
        h.app.close_pdf_pages();
    }
}

/// The commands of the Keys list, each asked by its key and by no other: Ctrl + Shift + R is not
/// Ctrl + R, nor Ctrl + Shift + S Ctrl + S.
#[test]
fn the_commands_asked() {
    let ask = |key, modifiers| {
        let ctx = egui::Context::default();
        let event = Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let mut asked = Vec::new();
        let doc = made(3);
        let raw = egui::RawInput { events: vec![Event::ModifiersChanged(modifiers), event], ..Default::default() };
        ctx.run_ui(raw, |ui| asked.extend(keys::read(ui.ctx(), Some(&doc)).iter().map(|d| format!("{d:?}")))).textures_delta.clear();
        asked.join(" ")
    };
    let none = Modifiers::NONE;
    let keys = [
        (Key::S, CTRL, "Ask(Save)"),
        (Key::S, both(), "Ask(SaveAs)"),
        (Key::R, CTRL, "Turn(1)"),
        (Key::R, both(), "Turn(3)"),
        (Key::Delete, none, "Remove"),
        (Key::Escape, none, "Close"),
        (Key::S, none, ""),
        (Key::R, none, ""),
        (Key::Z, none, ""),
    ];
    for (key, modifiers, asked) in keys {
        assert_eq!(ask(key, modifiers), asked, "{key:?} {modifiers:?}");
    }
}

/// A page read from a PDF of `pages`, on this thread.
fn made(pages: u32) -> Page {
    let _engine = crate::pdf::pretend_engine();
    let (_, doc) = crate::pdf::OnDisk::copy(&fake::file(pages, None)).unwrap().opened().unwrap();
    let mut page = Page::read("doc.pdf".into(), std::sync::Arc::new(doc));
    page.start_at(None);
    page
}

/// A screen reader has a name for every page (its number, where it was, how it is turned) and for
/// every button, in both languages; at the narrowest window every button is inside it.
#[test]
fn named_and_in_the_window() {
    for (lang, second) in [("en", "Page 2, was page 1, turned 90° clockwise"), ("it", "Pagina 2, era la pagina 1, ruotata di 90° in senso orario")] {
        let i18n = I18n::new(lang);
        let mut page = made(4);
        page.make(&super::Do::Tick { at: 0, shift: false });
        page.make(&super::Do::Turn(1));
        page.make(&super::Do::Shift(true));
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx, crate::settings::ThemeChoice::Dark);
        ctx.enable_accesskit();
        let size = egui::vec2(675.0, 300.0);
        let mut nodes = Vec::new();
        for _ in 0..3 {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
            let _engine = crate::pdf::pretend_engine();
            let mut out = ctx.run_ui(raw, |ui| _ = view::page(ui, &mut page, &i18n, &Offs::default()));
            out.textures_delta.clear();
            nodes = out.platform_output.accesskit_update.expect("no accessibility tree").nodes;
        }
        let clicks: Vec<_> = nodes.iter().map(|(_, n)| n).filter(|n| matches!(n.role(), egui::accesskit::Role::Button | egui::accesskit::Role::CheckBox)).collect();
        assert!(clicks.len() >= 16, "{lang}: {}", clicks.len());
        for n in &clicks {
            assert!(n.label().is_some_and(|l| !l.is_empty()), "{lang}: no name: {n:?}");
            let b = n.bounds().unwrap();
            assert!(b.x0 >= 0.0 && b.x1 <= f64::from(size.x) + 0.5, "{lang}: {:?} out of the window: {b:?}", n.label());
        }
        let named: Vec<&str> = clicks.iter().filter_map(|n| n.label()).collect();
        for name in ["edit-undo", "edit-redo", "tf-rotate-ccw", "tf-rotate-cw", "pdfpages-remove", "menu-save", "keys-button"] {
            assert!(named.iter().any(|n| n.starts_with(&i18n.t(name))), "{lang}: {name} not in {named:?}");
        }
        assert!(named.contains(&second), "{lang}: {named:?}");
    }
}
