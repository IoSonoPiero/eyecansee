//! The whole app, without a screen: the choice that goes with the PDF engine (#396) and the
//! window of who updates after a start with an address. Everything in folders made for each test
//! (`own_folder`): the list that says which app opens the PDFs is one of those.

use super::tests::{at_page, pages};
use super::*;
use crate::first_start::How;
use crate::audit_family_1::{Harness, folder, own_folder};

const KIND: &str = "pdf-engine";

/// The window of the first start on Linux, on the page of the box, the PDF engine ticked unless
/// `have` says it is here.
fn at_the_box(h: &mut Harness, have: Have) {
    h.frame(Vec::new());
    h.app.downloads = Downloads::default();
    let rows: Vec<_> = crate::component::addons().into_iter().filter(|a| a.component.kind == KIND).map(|a| (a, have.clone(), have == Have::Missing)).collect();
    let plan = pages(&[Page::Welcome, Page::Addons, Page::PdfDefault], &rows);
    h.app.first_start = Some(at_page(plan, 2, rows));
    h.frame(Vec::new());
    h.frame(Vec::new());
}

/// The box ticked by the keys: Tab from Done, highlighted, goes round to it, Space ticks it.
fn tick_the_box(h: &mut Harness) {
    h.key(egui::Key::Tab);
    h.frame(Vec::new());
    h.key(egui::Key::Space);
    h.frame(Vec::new());
    assert!(h.app.first_start.as_ref().is_some_and(|o| o.pdf), "Space on the box ticks it");
}

/// Shift+Tab back to Done, the last button, and Enter.
fn done(h: &mut Harness) {
    h.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
    h.frame(Vec::new());
    h.key(egui::Key::Enter);
    h.frame(Vec::new());
}

/// The download of the PDF engine, under way until its result is written here.
fn under_way(h: &mut Harness) -> std::sync::Arc<crate::component::Download> {
    let d = std::sync::Arc::new(crate::component::Download::default());
    h.app.downloads.pdf = Some(d.clone());
    h.frame(Vec::new());
    d
}

fn is_default() -> bool {
    crate::pdf_default::here().expect("the menu starts this copy").is_default()
}

/// With the engine here, the box ticked and Done: EyeCanSee opens the PDFs, the program of before
/// still in the line. Not ticked, nothing is written.
#[test]
fn the_box_and_done_with_the_engine_here() {
    if own_folder("first_start_ui::pdf_tests::the_box_and_done_with_the_engine_here") {
        return;
    }
    let list = crate::pdf_default::tests::in_the_menu();
    crate::component::pretend_installed(&crate::component::PDF.unwrap());
    let mut h = Harness::new(&folder("pdf-box", &["a.png"]));
    at_the_box(&mut h, Have::Downloaded);
    h.key(egui::Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.first_start.is_none() && !list.exists(), "Done with the box off, as it opens, writes nothing");
    std::fs::write(&list, "[Default Applications]\napplication/pdf=made-up-reader.desktop\n").unwrap();
    at_the_box(&mut h, Have::Downloaded);
    tick_the_box(&mut h);
    assert!(!is_default(), "ticked only: not yet");
    done(&mut h);
    assert!(h.app.first_start.is_none() && h.app.notice.is_none() && is_default());
    let id = crate::test_copy::NAME;
    assert_eq!(std::fs::read_to_string(&list).unwrap(), format!("[Default Applications]\napplication/pdf={id}.desktop;made-up-reader.desktop\n"));
}

/// Esc on the page of the box, Back, and Skip on the page before, with the box ticked: the PDFs
/// stay as they are, also when the engine is here or arrives later.
#[test]
fn esc_and_skip_leave_the_pdfs() {
    if own_folder("first_start_ui::pdf_tests::esc_and_skip_leave_the_pdfs") {
        return;
    }
    let list = crate::pdf_default::tests::in_the_menu();
    crate::component::pretend_installed(&crate::component::PDF.unwrap());
    let mut h = Harness::new(&folder("pdf-esc", &["a.png"]));
    at_the_box(&mut h, Have::Downloaded);
    tick_the_box(&mut h);
    h.key(egui::Key::Escape);
    h.frame(Vec::new());
    assert!(h.app.first_start.is_none() && !list.exists() && !h.app.first_start_after.pdfs, "Esc");
    at_the_box(&mut h, Have::Downloaded);
    tick_the_box(&mut h);
    // On the page before, Skip: the way out is not Done.
    h.app.first_start_turn(-1);
    h.app.first_start_leave(How::Other);
    h.frame(Vec::new());
    assert!(h.app.first_start.is_none() && !list.exists() && !h.app.first_start_after.pdfs, "Skip");
}

/// Done with the engine downloading: nothing is written until it is here, then EyeCanSee opens
/// the PDFs, the window long closed.
#[test]
fn the_engine_arrives_after_the_window_is_closed() {
    if own_folder("first_start_ui::pdf_tests::the_engine_arrives_after_the_window_is_closed") {
        return;
    }
    let list = crate::pdf_default::tests::in_the_menu();
    let mut h = Harness::new(&folder("pdf-later", &["a.png"]));
    at_the_box(&mut h, Have::Missing);
    let download = under_way(&mut h);
    tick_the_box(&mut h);
    done(&mut h);
    assert!(h.app.first_start.is_none(), "its download under way: the window closes");
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    assert!(!list.exists() && h.app.first_start_after.pdfs, "waits for the engine");
    assert!(!serde_json::to_string(&h.app.settings).unwrap().contains("pdf_default"), "in memory only: closing EyeCanSee halfway leaves it undone");
    crate::component::pretend_installed(&crate::component::PDF.unwrap());
    *download.result.lock().unwrap() = Some(Ok(()));
    h.frame(Vec::new());
    assert!(is_default() && !h.app.first_start_after.pdfs);
}

/// Done with the engine downloading, which then fails (or is cancelled): the PDFs stay as they
/// are, and a download that goes well later, started elsewhere, does not change them either.
#[test]
fn a_failed_download_changes_nothing() {
    if own_folder("first_start_ui::pdf_tests::a_failed_download_changes_nothing") {
        return;
    }
    let list = crate::pdf_default::tests::in_the_menu();
    let mut h = Harness::new(&folder("pdf-failed", &["a.png"]));
    at_the_box(&mut h, Have::Missing);
    let download = under_way(&mut h);
    tick_the_box(&mut h);
    done(&mut h);
    *download.result.lock().unwrap() = Some(Err("made up".into()));
    h.frame(Vec::new());
    assert!(!list.exists() && !h.app.first_start_after.pdfs, "failed: dropped");
    crate::component::pretend_installed(&crate::component::PDF.unwrap());
    h.app.downloads = Downloads::default();
    h.frame(Vec::new());
    assert!(!list.exists(), "downloaded later from elsewhere: the choice was dropped");
}

/// Done with the engine ticked and never downloaded: the question on closing comes also from the
/// page of the box. Close without downloading changes nothing; Download and close writes the
/// choice once the engine is here, and goes back to the add-ons page meanwhile.
#[test]
fn the_question_from_the_page_of_the_box() {
    if own_folder("first_start_ui::pdf_tests::the_question_from_the_page_of_the_box") {
        return;
    }
    let list = crate::pdf_default::tests::in_the_menu();
    let mut h = Harness::new(&folder("pdf-question", &["a.png"]));
    let ask = |h: &mut Harness| {
        at_the_box(h, Have::Missing);
        tick_the_box(h);
        done(h);
        assert!(h.app.first_start.as_ref().is_some_and(Open::asking), "ticked and not downloaded: asks");
        h.frame(Vec::new());
        h.frame(Vec::new());
    };
    ask(&mut h);
    h.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
    h.key(egui::Key::Enter);
    h.frame(Vec::new());
    assert!(h.app.first_start.is_none() && !list.exists() && !h.app.first_start_after.pdfs, "Close without downloading");
    ask(&mut h);
    // As Download and close answers, without the network: the download is the test's.
    let download = std::sync::Arc::new(crate::component::Download::default());
    h.app.downloads.pdf = Some(download.clone());
    let open = h.app.first_start.as_mut().unwrap();
    (open.asking, open.page, open.closing) = (false, 1, Some(vec![KIND]));
    h.frame(Vec::new());
    assert!(h.app.first_start.is_some() && !list.exists(), "open with its bar");
    crate::component::pretend_installed(&crate::component::PDF.unwrap());
    *download.result.lock().unwrap() = Some(Ok(()));
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(h.app.first_start.is_none() && is_default(), "arrived: closed, and the choice made");
}

/// The box of Options > PDF, first in its tab (Piero, 13/12: it was in General), shows what the
/// system has and changes it; another program chosen meanwhile is shown, not a memory of ours.
#[test]
fn the_box_of_the_options() {
    if own_folder("first_start_ui::pdf_tests::the_box_of_the_options") {
        return;
    }
    let list = crate::pdf_default::tests::in_the_menu();
    let mut h = Harness::new(&folder("pdf-options", &["a.png"]));
    h.app.i18n = crate::i18n::I18n::new("en");
    h.keep_painted = true;
    use crate::OptTab;
    let window = |h: &Harness| h.ctx.memory(|m| m.area_rect(egui::Id::unique("options"))).expect("no Options window");
    const BOX: &str = "Open PDF documents with EyeCanSee";
    let seen = |h: &mut Harness, tab| {
        // `shown` looks at the disk every 2 seconds: forgotten, as after them.
        crate::pdf_default::forget();
        (h.app.options, h.app.options_tab) = (true, tab);
        h.frame(Vec::new());
        h.frame(Vec::new());
        h.visible(BOX)
    };
    assert!(!seen(&mut h, OptTab::Pdf), "without the engine there is no box");
    crate::component::pretend_installed(&crate::component::PDF.unwrap());
    assert!(!seen(&mut h, OptTab::General), "the box is still in General");
    assert!(seen(&mut h, OptTab::Pdf) && crate::pdf_default::shown() == Some(false));
    // First in the tab, and the taller tab still fits in the window, in both languages.
    for lang in ["it", "en"] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        h.app.options_tab = OptTab::General;
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let general = window(&h);
        h.app.options_tab = OptTab::Pdf;
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let top = |h: &Harness, id| h.painted.iter().find(|(t, _)| *t == h.app.i18n.t(id)).unwrap_or_else(|| panic!("{lang}: {id} not painted")).1.top();
        assert!(top(&h, "default-app-pdf") < top(&h, "opt-pdf-print-rule"), "{lang}: the box is not at the top");
        assert!(window(&h).height() <= general.height() + 0.5, "{lang}: the window grew from {general:?} to {:?}", window(&h));
        let last = h.painted.iter().find(|(t, _)| *t == h.app.i18n.t("opt-wheel-pdf")).expect("the last line").1;
        assert!(last.bottom() <= window(&h).bottom(), "{lang}: the last line at {last:?}, out of {:?}", window(&h));
    }
    // A click on it.
    let at = h.painted.iter().find(|(t, _)| t == BOX).expect("the box").1.center();
    h.click(at);
    assert_eq!((crate::pdf_default::shown(), is_default()), (Some(true), true));
    std::fs::write(&list, "[Default Applications]\napplication/pdf=sh.desktop\n").unwrap();
    std::fs::write(list.parent().unwrap().parent().unwrap().join("data/applications/sh.desktop"), "[Desktop Entry]\nName=x\nExec=sh %f\n").unwrap();
    crate::pdf_default::forget();
    assert_eq!(crate::pdf_default::shown(), Some(false), "chosen by hand elsewhere");
    h.app.pdf_default_set(false);
    assert_eq!(std::fs::read_to_string(&list).unwrap(), "[Default Applications]\napplication/pdf=sh.desktop\n", "not ours: not touched");
    // A list that cannot be changed: a message, and nothing changed.
    std::fs::write(&list, b"\xff").unwrap();
    h.app.pdf_default_set(true);
    assert!(h.app.notice.as_ref().is_some_and(|n| n.warning && n.text.contains("could not be changed")));
    assert_eq!(std::fs::read(&list).unwrap(), b"\xff");
}

/// The settings of an EyeCanSee 0.78 (made up): the welcome seen, its three add-ons offered. The OCR
/// engine (#507) too, so that the PDF engine alone is new.
fn from_0_78(s: &mut crate::settings::Settings) {
    s.welcome_seen = true;
    s.addons_offered = ["libmpv", "ffmpeg", "occt", "tesseract"].map(String::from).to_vec();
}

/// Who updates: the window with the PDF engine alone, as tall as its card; ticked, the footer
/// says "1 of 2" with Next, and the page of the box is the second, with Back; unticked, the
/// window is the one of before. Closed, it does not come back at the next start.
#[test]
fn who_updates_ticks_the_pdf_engine() {
    if own_folder("first_start_ui::pdf_tests::who_updates_ticks_the_pdf_engine") {
        return;
    }
    crate::pdf_default::tests::in_the_menu();
    let dir = folder("pdf-update", &["a.png"]);
    let mut h = Harness::start_with(&format!("{}/", dir.display()), from_0_78);
    h.app.i18n = crate::i18n::I18n::new("en");
    h.keep_painted = true;
    h.until(|a| a.first_start.is_some(), "the window of the new add-ons over the folder");
    let plan = &h.app.first_start.as_ref().unwrap().plan;
    assert_eq!((plan.pages.as_slice(), plan.addons.as_slice()), (&[Page::Addons, Page::PdfDefault][..], &[KIND][..]));
    let settle = |h: &mut Harness| (0..3).for_each(|_| h.frame(Vec::new()));
    let height = |h: &Harness| h.ctx.memory(|m| m.area_rect(egui::Id::unique(PAGES_ID))).unwrap().height();
    settle(&mut h);
    assert!(h.visible("Skip") && h.visible("Download") && !h.visible("Next") && !h.visible("1 of 2"));
    let before = height(&h);
    h.app.first_start.as_mut().unwrap().rows[0].2 = true;
    settle(&mut h);
    assert!(["1 of 2", "Skip", "Download", "Next"].iter().all(|t| h.visible(t)) && !h.visible("Back"), "ticked");
    assert_eq!(height(&h), before, "the page does not change height");
    h.app.first_start_next();
    settle(&mut h);
    assert!(["2 of 2", "Back", "Done", "Open PDF documents with EyeCanSee"].iter().all(|t| h.visible(t)) && !h.visible("Download"));
    h.app.first_start_turn(-1);
    h.app.first_start.as_mut().unwrap().rows[0].2 = false;
    settle(&mut h);
    assert!(!h.visible("Next") && !h.visible("1 of 2"), "unticked");
    h.key(egui::Key::Escape);
    h.frame(Vec::new());
    assert!(h.app.first_start.is_none() && h.app.tip.is_none());
    let left = h.app.settings.clone();
    assert!(left.addons_offered.iter().any(|k| k == KIND));
    let mut again = Harness::start_with(&format!("{}/", dir.display()), |s| *s = left);
    again.until(|a| !a.files().is_empty(), "the folder listed");
    settle(&mut again);
    assert!(again.app.first_start.is_none(), "the next start shows nothing");
}

/// Piero, 12/12: who always opens the photos with a double click sees the window at the first
/// passage to the grid, once, never over the photo. With something in the way it comes at the
/// next passage; Esc held down, which left the photo, does not close it.
#[test]
fn started_with_a_photo_the_window_waits_for_the_grid() {
    if own_folder("first_start_ui::pdf_tests::started_with_a_photo_the_window_waits_for_the_grid") {
        return;
    }
    // Known already: the window waits for it at the grid (audit 30/12 N03.1).
    let _ = crate::ffmpeg::system_version();
    let dir = folder("pdf-photo", &["a.png", "b.png"]);
    let mut h = Harness::start_with(&dir.join("a.png").display().to_string(), from_0_78);
    let quiet = |h: &mut Harness, what: &str| {
        for _ in 0..5 {
            h.frame(Vec::new());
            assert!(h.app.first_start.is_none() && h.app.tip.is_none(), "{what}");
        }
    };
    assert!(h.app.first_start.is_none());
    let wait = crate::test_wait::Wait::new();
    while h.app.viewing.is_none() {
        wait.check(|| "the photo open".into());
        assert!(h.app.first_start.is_none(), "before the photo opens");
        h.frame(Vec::new());
    }
    quiet(&mut h, "over the photo");
    // The photo of a slow place, still on its way: the grid meanwhile does not count.
    h.app.viewing = None;
    h.app.start = Some("made up".into());
    h.app.first_start_after.grid = crate::first_start::Later::Waiting { away: true };
    quiet(&mut h, "the photo on its way");
    h.app.start = None;
    h.app.viewing = Some(0);
    quiet(&mut h, "the photo arrived");
    // Back to the grid with a message open: not now, nor when the message goes.
    h.app.notice = Some(crate::save_dialogs::Notice::new("made up".into(), "made up".into()));
    h.app.viewing = None;
    quiet(&mut h, "over a message");
    h.app.notice = None;
    quiet(&mut h, "in the middle of the work in the grid");
    h.app.viewing = Some(1);
    quiet(&mut h, "over another photo");
    let esc = |repeat| egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat, modifiers: egui::Modifiers::NONE };
    h.frame(vec![esc(false)]);
    assert!(h.app.viewing.is_none());
    for _ in 0..4 {
        h.frame(vec![esc(true)]);
    }
    assert!(h.app.first_start.is_some() && h.app.tip.is_none(), "the grid: the window, kept with Esc held down");
    h.key(egui::Key::Escape);
    quiet(&mut h, "closed");
    h.app.viewing = Some(0);
    quiet(&mut h, "a photo again");
    h.key(egui::Key::Escape);
    quiet(&mut h, "once");
    assert!(h.app.settings.addons_offered.iter().any(|k| k == KIND));
}

/// EyeCanSee closed from the photo: nothing remembered, the next start shows the window. Who
/// installs it new and opens a photo: `first_start_count::tests::installed_new_and_started_with_a_photo`.
#[test]
fn closed_from_the_photo_it_comes_the_next_time() {
    if own_folder("first_start_ui::pdf_tests::closed_from_the_photo_it_comes_the_next_time") {
        return;
    }
    let photo = folder("pdf-closed", &["a.png"]).join("a.png").display().to_string();
    let mut h = Harness::start_with(&photo, from_0_78);
    h.until(|a| a.viewing.is_some(), "the photo");
    assert!(!h.app.settings.addons_offered.iter().any(|k| k == KIND));
}

/// A card ticked with the mouse puts one more button in the row, Next: the keyboard goes to
/// Download, the main one, not to the button now in the place of the one that had it (Back). A
/// card ticked with the keys keeps it.
#[test]
fn a_tick_gives_the_keyboard_to_download() {
    if own_folder("first_start_ui::pdf_tests::a_tick_gives_the_keyboard_to_download") {
        return;
    }
    let mut h = Harness::new(&folder("pdf-tick", &["a.png"]));
    h.app.i18n = crate::i18n::I18n::new("en");
    h.keep_painted = true;
    h.frame(Vec::new());
    let rows: Vec<_> = crate::component::addons().into_iter().filter(|a| a.component.kind == KIND).map(|a| (a, Have::Missing, false)).collect();
    h.app.first_start = Some(at_page(pages(&[Page::Welcome, Page::Addons, Page::PdfDefault], &rows), 1, rows));
    // The window opens centred on the size it had the frame before.
    let settle = |h: &mut Harness| (0..3).for_each(|_| h.frame(Vec::new()));
    let at = |h: &Harness, text: &str| h.painted.iter().find(|p| p.0.starts_with(text)).unwrap_or_else(|| panic!("{text} not shown")).1.center();
    let with_the_keyboard = |h: &Harness| h.ctx.memory(egui::Memory::focused).and_then(|id| h.ctx.read_response(id)).expect("something has the keyboard").rect;
    let ticked = |h: &Harness| h.app.first_start.as_ref().unwrap().rows[0].2;
    settle(&mut h);
    assert!(with_the_keyboard(&h).contains(at(&h, "Skip")));
    for (on, button) in [(true, "Download"), (false, "Skip")] {
        let card = at(&h, "Shows the pages");
        h.click(card);
        settle(&mut h);
        assert_eq!(ticked(&h), on);
        assert!(with_the_keyboard(&h).contains(at(&h, button)), "{button}, ticked: {on}");
    }
    h.key(egui::Key::Tab);
    settle(&mut h);
    let card = with_the_keyboard(&h);
    assert!(card.contains(at(&h, "Shows the pages")), "Tab from the last button goes round to the card");
    h.key(egui::Key::Space);
    settle(&mut h);
    assert!(ticked(&h) && with_the_keyboard(&h) == card, "ticked with the keys: the card keeps the keyboard");
}
