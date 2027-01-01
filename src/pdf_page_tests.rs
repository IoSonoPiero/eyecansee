//! The page of a PDF in the viewer's status bar (Piero, 8/12), the whole app without a screen with
//! the stand-in engine: no bar over the pages any more, the number typed over, the arrows.

use eframe::egui::{self, Key, Modifiers};

use super::{FIELD_HINT, PLACED, Placed, field_id, typed};
use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::i18n::I18n;
use crate::pdf::fake;

fn key(key: Key, pressed: bool, repeat: bool) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed, repeat, modifiers: Modifiers::NONE }
}

fn typing(h: &Harness) -> bool {
    crate::bar_field::typing(&h.ctx, field_id())
}

/// Where the page's controls were drawn in the last pass.
fn placed() -> Placed {
    PLACED.with(|p| p.get()).expect("the page's controls in the status bar")
}

/// The number clicked: its field open with the keyboard.
fn open_field(h: &mut Harness) {
    h.click(placed().field.center());
    h.frame(Vec::new());
    assert!(typing(h), "a click on the number did not open its field");
}

/// A number before the first page is the first page, one past the last the last; no number, no page.
#[test]
fn the_page_typed() {
    assert_eq!(typed("4", 5), Some(3));
    assert_eq!(typed(" 1 ", 5), Some(0));
    assert_eq!(typed("0", 5), Some(0), "before the first page: the first");
    assert_eq!(typed("99", 5), Some(4), "past the last page: the last");
    assert_eq!(typed("99999999999999999999999999", 5), Some(4), "more digits than a number holds");
    for none in ["", "  ", "abc", "3a", "-2", "2,5", "+3"] {
        assert_eq!(typed(none, 5), None, "{none:?}");
    }
}

/// Piero, 8/12: the bar with the page is no longer drawn over the pages, and the status bar says
/// the page once, with the number to type over. A click on the number opens its field with the
/// keyboard; what is typed there is not the viewer's keys; Enter goes to the page typed (a number
/// past the last page: the last; before the first: the first; no number: nothing) and gives the
/// keyboard back, the viewer stays; Esc leaves the page as it was and the viewer open, also held
/// down; the arrows go to the page after and before. The controls stay where they are meanwhile.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_page_in_the_status_bar() {
    if own_folder_with("pdf_page::tests::the_page_in_the_status_bar", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-page", &["a.png", "c.png"]);
    std::fs::write(dir.join("b.pdf"), fake::file(5, None)).unwrap();
    let mut h = Harness::new(&dir);
    h.app.i18n = I18n::new("en");
    h.app.activate(1);
    let b = h.app.files()[1].path.clone();
    h.until(|a| a.pdf_status(&b).is_some(), "the PDF shown");
    let page = |h: &Harness| h.app.pdf_status(&b).map(|(_, (n, _))| n);
    h.keep_painted = true;
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(h.ctx.memory(|m| m.area_rect(egui::Id::unique("pdf-bar"))).is_none(), "the bar of the page still drawn over the pages");
    let said: Vec<&String> = h.painted.iter().map(|(t, _)| t).filter(|t| t.contains("/ 5")).collect();
    assert_eq!(said, ["/ 5"], "the page said once, around its number");
    let first = placed();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, h.size);
    assert!(first.back.right() <= first.field.left() && first.field.right() <= first.forward.left() && screen.contains_rect(first.back.union(first.forward)), "{first:?}");

    // Typed over: 4, Enter.
    open_field(&mut h);
    h.frame(vec![egui::Event::Text("4".into())]);
    assert_eq!((placed(), page(&h)), (first, Some(1)), "the controls moved, or the page changed before Enter");
    h.key(Key::Enter);
    h.until(|a| a.pdf_status(&b).is_some_and(|(_, (n, _))| n == 4), "page 4 typed");
    assert!(!typing(&h) && h.app.viewing == Some(1), "Enter: the keyboard not given back, or the viewer left");
    assert_eq!(placed(), first, "the controls moved with the page");

    // Not the viewer's keys while typing: Delete, the pages, the files, a letter.
    open_field(&mut h);
    h.frame(vec![egui::Event::Text("2x".into())]);
    for k in [Key::Delete, Key::PageDown, Key::PageUp, Key::Home, Key::End, Key::ArrowRight, Key::ArrowDown, Key::Backspace] {
        h.key(k);
    }
    assert!(typing(&h) && !h.app.answering() && dir.join("b.pdf").exists(), "a key typed in the field was the viewer's");
    assert_eq!((h.app.viewing, page(&h)), (Some(1), Some(4)), "the viewer's keys ran");

    // Esc, also held down: the page as it was, the viewer open.
    h.frame(vec![key(Key::Escape, true, false)]);
    for _ in 0..3 {
        h.frame(vec![key(Key::Escape, true, true)]);
    }
    h.frame(vec![key(Key::Escape, false, false)]);
    h.frame(Vec::new());
    assert!(!typing(&h), "Esc: the field still open");
    assert_eq!((h.app.viewing, page(&h)), (Some(1), Some(4)), "Esc changed the page or closed the viewer");

    // Out of the document, and no number.
    for (text, to) in [("99", 5), ("0", 1), ("", 1), ("abc", 1), ("3", 3)] {
        open_field(&mut h);
        if text.is_empty() {
            h.key(Key::Backspace);
        } else {
            h.frame(vec![egui::Event::Text(text.into())]);
        }
        h.key(Key::Enter);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert_eq!(page(&h), Some(to), "{text:?} typed");
        assert!(!typing(&h) && h.app.viewing == Some(1) && h.app.error.is_none(), "{text:?} typed: {:?}", h.app.error);
    }

    // The arrows.
    h.click(first.forward.center());
    h.until(|a| a.pdf_status(&b).is_some_and(|(_, (n, _))| n == 4), "the arrow forward");
    h.click(first.back.center());
    h.click(first.back.center());
    h.until(|a| a.pdf_status(&b).is_some_and(|(_, (n, _))| n == 2), "the arrow back, twice");
    assert_eq!(placed(), first);
}

/// D325: a PDF of one page says "Page 1 / 1" where one of more says its page, in English and in
/// Italian; the arrows and the button of the strip are there, off: a click on them changes nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_page_is_said_too() {
    if own_folder_with("pdf_page::tests::one_page_is_said_too", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-page-one", &["a.png"]);
    std::fs::write(dir.join("b.pdf"), fake::file(1, None)).unwrap();
    let mut h = Harness::new(&dir);
    h.app.activate(1);
    let b = h.app.files()[1].path.clone();
    h.until(|a| a.pdf_page_mm(&b).is_some(), "the PDF shown");
    h.keep_painted = true;
    for (lang, page) in [("en", "Page"), ("it", "Pagina")] {
        h.app.i18n = I18n::new(lang);
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!([page, "1", "/ 1"].iter().all(|t| h.visible(t)), "{lang}: {:?}", h.painted);
        let strip = super::STRIP_BUTTON.with(|b| b.get()).expect("the button of the strip");
        let (was, at) = (h.app.settings.pdf_strip, placed());
        for spot in [strip, at.back, at.forward] {
            assert!(h.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w).any(|w| w.rect == spot && !w.enabled)), "{lang}: {spot:?} not there, or not off");
            h.click(spot.center());
        }
        assert_eq!((h.app.settings.pdf_strip, h.app.viewing, placed()), (was, Some(1), at), "{lang}: a click did something");
    }
}

/// Piero, 8/12: the pointer over the number of the page says it can be typed over, in English and
/// in Italian; away from it, nothing is said.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_number_says_it_can_be_typed() {
    if own_folder_with("pdf_page::tests::the_number_says_it_can_be_typed", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-page-hint", &["a.png"]);
    std::fs::write(dir.join("b.pdf"), fake::file(5, None)).unwrap();
    let mut h = Harness::new(&dir);
    h.app.activate(1);
    let b = h.app.files()[1].path.clone();
    h.until(|a| a.pdf_status(&b).is_some(), "the PDF shown");
    h.keep_painted = true;
    for lang in ["en", "it"] {
        h.app.i18n = I18n::new(lang);
        let hint = h.app.i18n.t(FIELD_HINT);
        h.frame(vec![egui::Event::PointerMoved(egui::pos2(5.0, 5.0))]);
        h.frame(Vec::new());
        assert!(!h.visible(&hint), "{lang}: said with the pointer away");
        h.frame(vec![egui::Event::PointerMoved(placed().field.center())]);
        // egui shows what a control says once the pointer has stayed on it a while.
        for _ in 0..60 {
            h.frame(Vec::new());
        }
        assert!(h.visible(&hint), "{lang}: the pointer over the number, {hint:?} not said");
    }
}
