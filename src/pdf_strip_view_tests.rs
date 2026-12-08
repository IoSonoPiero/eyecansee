use eframe::egui::{self, Key};

use super::ROWS;
use crate::App;
use crate::audit_family_1::{Harness, folder, own_folder_with};
use crate::pdf::fake;

/// The rows of the strip drawn in the last pass.
fn rows() -> Vec<(usize, egui::Rect)> {
    ROWS.with(|r| r.borrow().iter().map(|(p, rect, _)| (*p, *rect)).collect())
}

/// The pages highlighted in the strip in the last pass.
fn highlighted() -> Vec<usize> {
    ROWS.with(|r| r.borrow().iter().filter(|(_, _, on)| *on).map(|(p, _, _)| *p).collect())
}

/// F9 is among the keys the Keys button lists for the PDF shown.
fn f9_listed(a: &App) -> bool {
    a.list_rows("hint-pdf-view").iter().any(|(k, _)| k == "F9")
}

/// The mouse wheel turned down over the strip, the pointer at its middle.
fn wheel_over_the_strip(h: &mut Harness) {
    let over = egui::Event::PointerMoved(egui::pos2(crate::pdf_strip::WIDTH / 2.0, 400.0));
    h.frame(vec![over.clone()]);
    let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, -3.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
    h.frame(vec![over, wheel]);
}

/// The page shown of the PDF at `path`, from 1.
fn shown(a: &App, path: &str) -> usize {
    a.pdf.docs[path].shown + 1
}

/// PDF36: on a PDF of many pages the strip is at the left of the pages, with the thumbnails in
/// sight drawn (and a few ahead), the page shown first; it follows the page shown (End, Home); a
/// click on a thumbnail goes to its page; F9 and the button beside the page number hide and show
/// it, and the choice is kept in the settings; at full screen it is not there; a PDF of one page
/// has none. The thumbnails go with the PDF when another file is shown.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_strip_of_the_thumbnails() {
    if own_folder_with("pdf_strip_view::tests::the_strip_of_the_thumbnails", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("pdf-strip", &[]);
    std::fs::write(dir.join("a.pdf"), fake::file(40, None)).unwrap();
    std::fs::write(dir.join("b.pdf"), fake::file(1, None)).unwrap();
    let mut h = Harness::new(&dir);
    assert!(h.app.settings.pdf_strip, "shown unless hidden");
    h.app.activate(0);
    let a = h.app.files()[0].path.clone();
    h.until(|app| app.pdf.docs.get(&a).is_some_and(|o| o.strip.thumbs.get(&0).is_some_and(|t| t.picture.is_some())), "the first thumbnail");
    let seen: Vec<usize> = rows().iter().map(|(p, _)| *p).collect();
    assert_eq!(seen.first(), Some(&0), "{seen:?}");
    assert_eq!(highlighted(), [0], "the page shown highlighted");
    assert!(seen.len() >= 3 && seen.len() < 10, "the rows in sight of 40: {seen:?}");
    assert!(rows().iter().all(|(_, r)| r.right() <= crate::pdf_strip::WIDTH + 1.0), "the strip at the left: {:?}", rows());
    let first_page = h.app.pdf.docs[&a].on_screen.first().map(|(_, r)| r.left());
    assert!(first_page.is_some_and(|x| x > crate::pdf_strip::WIDTH), "the pages right of the strip: {first_page:?}");
    let ahead = seen.last().unwrap() + 3;
    h.until(|app| app.pdf.docs[&a].strip.thumbs.get(&ahead).is_some_and(|t| t.picture.is_some()), "the thumbnails ahead");
    assert!(!h.app.pdf.docs[&a].strip.thumbs.contains_key(&(ahead + 1)), "a thumbnail out of sight drawn");

    // It follows the page shown.
    h.key(Key::End);
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert_eq!(shown(&h.app, &a), 40);
    assert!(rows().iter().any(|(p, _)| *p == 39), "the last page in the strip after End: {:?}", rows());
    assert_eq!(highlighted(), [39], "the last page highlighted");
    assert!(h.app.pdf.docs[&a].strip.place.top > 0.0);
    h.key(Key::Home);
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(rows().iter().any(|(p, _)| *p == 0), "the first page in the strip after Home");

    // A click on the third thumbnail: its page.
    let third = rows().iter().find(|(p, _)| *p == 2).map(|(_, r)| r.center()).expect("the third row");
    h.click(third);
    assert_eq!(shown(&h.app, &a), 3, "the click on the third thumbnail");
    h.frame(Vec::new());
    assert_eq!(highlighted(), [2], "the third page highlighted");

    // The wheel over the strip scrolls the strip alone, whatever the wheel does in the viewer.
    for wheel_zoom in [false, true] {
        h.app.settings.wheel_zoom = wheel_zoom;
        let before = h.app.pdf.docs[&a].strip.place.top;
        wheel_over_the_strip(&mut h);
        h.until(|app| app.pdf.docs[&a].strip.place.top > before, "the strip scrolled by the wheel");
        assert_eq!((h.app.viewing, shown(&h.app, &a)), (Some(0), 3), "the wheel over the strip moved the pages (wheel zoom {wheel_zoom})");
        assert_eq!(h.app.pdf.places[&a].zoom, None, "the wheel over the strip zoomed");
    }

    // F9 hides it, and the settings keep it; the button shows it again.
    h.key(Key::F9);
    h.frame(Vec::new());
    assert!(!h.app.settings.pdf_strip && rows().is_empty(), "F9: hidden");
    assert!(!crate::settings::Settings::load().pdf_strip, "hidden, not kept in the settings");
    let button = crate::pdf_page::STRIP_BUTTON.with(|b| b.get()).expect("the button in the status bar");
    h.click(button.center());
    assert!(h.app.settings.pdf_strip && !rows().is_empty(), "the button: shown");
    assert!(crate::settings::Settings::load().pdf_strip);

    // View > Page thumbnails, as F9.
    let ctx = h.ctx.clone();
    h.app.run(&ctx, crate::actions::Act::PdfStrip);
    assert!(!h.app.settings.pdf_strip, "View > Page thumbnails: hidden");
    h.app.run(&ctx, crate::actions::Act::PdfStrip);
    assert!(h.app.settings.pdf_strip, "View > Page thumbnails: shown");
    assert!(f9_listed(&h.app), "F9 not in the keys of a PDF of many pages");

    // At full screen not there, and F9 changes nothing; back, there again.
    h.full = true;
    ROWS.with(|r| r.borrow_mut().clear());
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(rows().is_empty(), "the strip at full screen");
    h.key(Key::F9);
    assert!(h.app.settings.pdf_strip, "F9 at full screen changed the strip unseen");
    h.full = false;
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(!rows().is_empty(), "the strip after full screen");

    // A PDF of one page: no strip, and F9 changes nothing; the other's thumbnails let go.
    h.key(Key::ArrowRight);
    h.until(|app| app.viewing == Some(1) && app.pdf_open().is_some(), "the PDF of one page");
    h.frame(Vec::new());
    assert!(rows().is_empty() && !h.app.pdf_strip_offered(), "a strip for one page");
    h.key(Key::F9);
    assert!(h.app.settings.pdf_strip, "F9 on a PDF of one page");
    assert!(!f9_listed(&h.app), "F9 in the keys of a PDF of one page");
    assert!(h.app.pdf.docs.get(&a).is_none_or(|o| o.strip.thumbs.is_empty()), "the thumbnails of the other PDF kept");
}
