//! The OCR in the app, without a screen: from nothing installed to a searchable PDF and to a text on the
//! clipboard, then what it says of each end. The engines are made up (`ocr_job::tests::fake`,
//! `pdf::fake`), the languages are files of a few bytes, the downloads are those the test holds, and every
//! file is of these tests only: a picture of one colour and PDFs whose pages have a colour each, which the
//! engine says it reads as "red 40 of 90x120", larger (`ocr_engine::small`).

mod new_file;
mod other_languages;
mod quality;

use std::ffi::OsStr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use eframe::egui::{Key, Pos2, vec2};

use super::*;
use crate::audit_family_1::{Harness, folder, guard, own_folder_with};
use crate::component::{self, Download};
use crate::i18n::I18n;
use crate::ocr_job::{Choices, Save, tests::fake::SCRIPT};
use crate::ocr_langs::Quality;
use crate::ocr_options::Flight;
use crate::pdf::fake;

const PDF: usize = 1;
const PICTURE: usize = 0;

/// The test `name` in a process of its own, where every PDF is a fake one; `later`: of an engine still to
/// be downloaded.
fn own(name: &str, later: bool) -> bool {
    let engine = if later { fake::LATER } else { "1" };
    own_folder_with(&format!("ocr_app::tests::{name}"), &[(fake::VAR, OsStr::new(engine))])
}

/// The grid on a folder with `photo.png` and `scan.pdf`, in English; `at` is chosen.
pub(super) fn on(at: usize, pdf: &[u8]) -> Harness {
    let dir = folder("made-up", &["photo.png"]);
    std::fs::write(dir.join("scan.pdf"), pdf).unwrap();
    let mut h = Harness::new(&dir);
    h.app.i18n = I18n::new("en");
    h.keep_painted = true;
    (h.app.cursor, h.app.selected, h.app.focus) = (true, at, crate::Focus::Grid);
    h.frame(Vec::new());
    h
}

/// A PDF of three pages without any text.
pub(super) fn scan() -> Vec<u8> {
    fake::file(3, None)
}

fn dir() -> PathBuf {
    guard().join("made-up")
}

fn names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// Where the script of the engine finds what it is to do (`SCRIPT`), and says what it did.
fn script(name: &str) -> PathBuf {
    guard().join("engine").join(name)
}

/// The pretend OCR engine, as downloaded.
pub(super) fn engine() {
    let c = component::OCR.unwrap();
    component::pretend_installed(&c);
    std::fs::create_dir_all(script("")).unwrap();
    std::fs::write(script("blank.pdf"), crate::ocr_engine::tests::layer("q 1 0 0 1 0 0 cm Q\n")).unwrap();
    crate::ocr_engine::tests::fake::put(&component::path(&c).unwrap(), &script(""), SCRIPT);
}

/// The file of a language, as downloaded: of a few bytes, with its line of the list that is ours.
pub(super) fn language(quality: &str, code: &str) {
    let list = include_str!("../ocr_langs/included.txt");
    let line = list.lines().find(|l| l.contains(&format!(" {code}.{quality}.traineddata "))).unwrap();
    let file = component::dir().unwrap().join("tessdata").join(quality).join(format!("{code}.traineddata"));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"made-up").unwrap();
    std::fs::write(file.with_extension("txt"), line).unwrap();
}

/// A download under way, held by the test.
pub(super) fn held(done: u64) -> Arc<Download> {
    let d = Download::default();
    d.done.store(done, Ordering::Relaxed);
    Arc::new(d)
}

fn came(d: &Download) {
    *d.result.lock().unwrap() = Some(Ok(()));
}

pub(super) fn act(h: &mut Harness, act: Act) {
    h.app.act = Some(act);
    h.frame(Vec::new());
    h.frame(Vec::new());
}

pub(super) fn window(h: &Harness) -> &window::Window {
    h.app.ocr.window.as_ref().expect("the window closed")
}

/// The window drawn with what is on the disk.
pub(super) fn settled(h: &mut Harness) {
    let still = |w: &window::Window| w.list.ready() && !w.list.reads() && w.pages.as_ref().is_none_or(pages::Pages::at_rest);
    h.until(|a| a.ocr.window.as_ref().is_some_and(still), "the window with what is on the disk");
    at_rest(h, window::ID);
}

/// The window `id` drawn until it is still.
fn at_rest(h: &mut Harness, id: &str) {
    // Its first frame only measures it, and each is centred by the size it had in the one before: until it
    // is still. Its own rectangle only: the empty texts of the metadata of a picture have none (NaN).
    let (wait, mut before) = (crate::test_wait::Wait::new(), None);
    loop {
        h.frame(Vec::new());
        let now = h.ctx.memory(|m| m.area_rect(egui::Id::unique(id)));
        if std::mem::replace(&mut before, now) == now {
            return;
        }
        wait.check(|| "the window still".into());
    }
}

/// A click on the last thing drawn that says `text`, or begins with it up to "…" or "(".
#[track_caller]
pub(super) fn press(h: &mut Harness, text: &str) {
    h.frame(Vec::new());
    let found = h.painted.iter().rfind(|(t, _)| t == text || t.strip_prefix(text).is_some_and(|r| r.starts_with(" (")));
    let at = found.unwrap_or_else(|| panic!("no {text:?} in {:?}", said(h))).1.center();
    h.click(at);
}

/// A click on the row of the language `name`: the first thing drawn that says it, before the main language.
#[track_caller]
fn tick(h: &mut Harness, name: &str) {
    let at = h.painted.iter().find(|(t, _)| t == name).unwrap_or_else(|| panic!("no {name:?} in {:?}", said(h))).1.center();
    h.click(at);
}

fn said(h: &Harness) -> Vec<&str> {
    h.painted.iter().map(|(t, _)| t.as_str()).collect()
}

/// `text` is drawn, whole or in a longer one.
#[track_caller]
fn drawn(h: &Harness, text: &str) {
    assert!(said(h).iter().any(|t| t.replace('\u{a0}', " ").contains(text)), "no {text:?} in {:?}", said(h));
}

/// The rows of the languages: the code, ticked or not, what is said beside it.
fn rows(h: &Harness) -> Vec<(&str, bool, languages::Said)> {
    let w = window(h);
    w.list.shown(&w.choices).into_iter().map(|(row, ticked, said)| (row.code, ticked, said)).collect()
}

/// Frames until the OCR has ended, and the text it put on the clipboard.
fn ended(h: &mut Harness) -> Option<String> {
    // It may have ended already, in the last frame drawn.
    let (wait, mut copied) = (crate::test_wait::Wait::new(), h.copied.take());
    while h.app.ocr.job.is_some() {
        wait.check(|| "the end of the OCR".into());
        h.frame(Vec::new());
        copied = h.copied.take().or(copied);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    for _ in 0..3 {
        h.frame(Vec::new());
        copied = h.copied.take().or(copied);
    }
    copied
}

/// All is there: the engine, and English already used once.
fn ready(h: &mut Harness) {
    engine();
    language("fast", "eng");
    h.app.settings.ocr.seen = true;
}

const ENGLISH: u64 = 4_113_088;

/// Nothing is there: one window for the two engines and the language, English ticked with its bytes. What
/// fails is said in it, nothing chosen is lost, and Cancel stops a download before it closes the window.
/// Italian added in the Options is there, ticked, on the way back; English can be left out. Then the pages
/// come in the same window, and nothing was read before its button.
#[test]
fn a_pdf_from_nothing() {
    if own("a_pdf_from_nothing", true) {
        return;
    }
    let mut h = on(PDF, &scan());
    act(&mut h, Act::Ocr(None));
    settled(&mut h);
    let engines: Vec<&str> = window(&h).engines.iter().map(|a| a.component.kind).collect();
    assert_eq!(engines.len(), 2, "{engines:?}");
    assert_eq!(rows(&h), [("eng", true, languages::Said::ToDownload(ENGLISH))]);
    let engines: u64 = window(&h).engines.iter().map(|a| a.component.size).sum();
    assert_eq!(window(&h).to_download(), engines + ENGLISH);
    drawn(&h, "Add languages…");
    drawn(&h, "to download, 3.9 MB");

    // No network in the tests: the engines and the language fail.
    press(&mut h, "Download");
    h.until(|a| a.ocr.window.as_ref().is_some_and(|w| w.failed.is_some()), "why it failed");
    settled(&mut h);
    drawn(&h, "The download failed: try again later.");
    assert!(window(&h).going.is_none() && window(&h).off().is_none(), "it cannot be tried again");

    // Without a language: off, and why.
    press(&mut h, "English");
    assert_eq!(window(&h).off(), Some(window::Off::Why("ocr-off-language")));
    drawn(&h, "Tick at least one language.");
    press(&mut h, "Download");
    assert!(window(&h).going.is_none(), "downloaded without a language");
    press(&mut h, "English");

    // Cancel half way: the download goes, the window stays.
    let downloads = [held(1000), held(1000)];
    (h.app.downloads.ocr, h.app.downloads.pdf) = (Some(downloads[0].clone()), Some(downloads[1].clone()));
    h.app.downloads.languages = vec![Flight::made_up((Quality::Fast, "eng"), ENGLISH, held(1000))];
    press(&mut h, "Download");
    assert!(matches!(window(&h).going.as_ref().unwrap().state(&h.app.downloads), missing::State::Coming(3000, _)));
    press(&mut h, "Cancel");
    assert!(window(&h).going.is_none() && window(&h).failed.is_none());
    assert!(h.app.downloads.ocr.is_none() && h.app.downloads.pdf.is_none() && h.app.downloads.languages.is_empty());

    // To the Options and back.
    settled(&mut h);
    press(&mut h, "Add languages…");
    assert!(h.app.options && h.app.options_tab == crate::OptTab::Ocr && !h.app.ocr_asking());
    language("fast", "ita");
    h.app.options = false;
    h.until(|a| a.ocr.window.as_ref().is_some_and(|w| w.choices.languages.contains(&"ita".to_string())), "Italian ticked");
    settled(&mut h);
    assert_eq!(rows(&h), [("eng", true, languages::Said::ToDownload(ENGLISH)), ("ita", true, languages::Said::Here)]);
    tick(&mut h, "English");
    assert!(!rows(&h)[0].1, "English cannot be left out");

    // The engines come: the pages are shown, and nothing is read yet.
    (h.app.downloads.ocr, h.app.downloads.pdf) = (Some(held(0)), Some(held(0)));
    press(&mut h, "Download");
    engine();
    component::pretend_installed(&component::PDF.unwrap());
    came(h.app.downloads.ocr.as_ref().unwrap());
    came(h.app.downloads.pdf.as_ref().unwrap());
    h.until(|a| a.ocr.window.as_ref().is_some_and(|w| w.pages.is_some()), "the pages");
    settled(&mut h);
    assert!(h.app.ocr.job.is_none() && !script("read").exists());
    drawn(&h, "Page 1 / 3");
    press(&mut h, "Recognize");
    assert!(h.app.ocr.window.is_none() && h.app.ocr.job.is_some());
    ended(&mut h);
    assert_eq!(names(), ["photo.png", "scan (with text).pdf", "scan.pdf"]);
    assert_eq!(h.app.settings.ocr, Choices { languages: vec!["ita".into()], seen: true, ..Choices::default() });
}

/// "Copy the text" from nothing: a small window, asked once. Cancel leaves the clipboard as it was. When
/// all has come the text is copied by itself, also that of an area; the next time nothing is asked.
#[test]
fn the_text_of_a_picture_from_nothing() {
    if own("the_text_of_a_picture_from_nothing", true) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    act(&mut h, Act::CopyText(None, false));
    settled(&mut h);
    assert_eq!(window(&h).engines.iter().map(|a| a.component.kind).collect::<Vec<_>>(), ["tesseract"]);
    drawn(&h, "Add languages…");
    press(&mut h, "Cancel");
    assert!(h.app.ocr.window.is_none());
    assert_eq!(ended(&mut h), None);

    act(&mut h, Act::CopyText(None, false));
    settled(&mut h);
    let (motor, english) = (held(0), held(0));
    h.app.downloads.ocr = Some(motor.clone());
    h.app.downloads.languages = vec![Flight::made_up((Quality::Fast, "eng"), ENGLISH, english.clone())];
    press(&mut h, "Download");
    engine();
    came(&motor);
    h.frame(Vec::new());
    assert!(window(&h).going.is_some(), "on without the language");
    language("fast", "eng");
    came(&english);
    h.until(|a| a.ocr.window.is_none(), "the window gone by itself");
    assert_eq!(ended(&mut h).as_deref(), Some("red 0 of 12x9"));
    assert_eq!(h.app.status.status_note.as_deref(), Some("Text copied (English)"));

    act(&mut h, Act::CopyText(None, false));
    assert!(h.app.ocr.window.is_none(), "asked again");
    assert_eq!(ended(&mut h).as_deref(), Some("red 0 of 12x9"));

    // Without any text: said, and the clipboard is left alone.
    std::fs::write(script("blank.0"), "").unwrap();
    act(&mut h, Act::CopyText(None, false));
    assert_eq!(ended(&mut h), None);
    drawn(&h, "No text was found.");
}

/// With all there but never asked, a window says the language first: nothing is read in one not seen.
#[test]
fn never_in_a_language_not_seen() {
    if own("never_in_a_language_not_seen", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    ready(&mut h);
    h.app.settings.ocr.seen = false;
    act(&mut h, Act::CopyText(None, false));
    settled(&mut h);
    assert!(h.app.ocr.job.is_none() && !script("read").exists());
    press(&mut h, "Copy the text");
    assert_eq!(ended(&mut h).as_deref(), Some("red 0 of 12x9"));
    // One that was removed since is asked about too.
    std::fs::remove_dir_all(component::dir().unwrap().join("tessdata")).unwrap();
    act(&mut h, Act::CopyText(None, false));
    assert!(h.app.ocr.window.is_some() && h.app.ocr.job.is_none());
}

/// The area drawn over the picture in the viewer is what is read; a click is not an area, and Esc leaves
/// it, the viewer still open.
#[test]
fn the_text_of_an_area() {
    if own("the_text_of_an_area", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    ready(&mut h);
    // A picture of 400 × 300, black: a small one is not enlarged in the viewer, where it would be smaller
    // than the icons of the bars and than the least area.
    image::DynamicImage::new_rgb8(400, 300).save(dir().join("photo.png")).unwrap();
    h.app.refresh();
    h.until(|a| a.listing_pending.is_empty(), "the folder read again");
    h.app.activate(PICTURE);
    h.until(|a| a.zoom_of == Some(PICTURE) && a.full.contains_key(&PICTURE), "the picture shown");
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    // Its middle half in width, and the lower half.
    let on = picture_drawn(&h);
    assert!(on.width() > 300.0, "not the picture: {on:?}");
    act(&mut h, Act::CopyText(None, true));
    drawn(&h, "Drag a box around the text");
    h.click(on.center());
    assert!(h.app.ocr_area_on(), "a click took it");
    h.key(Key::Escape);
    assert!(h.app.viewing.is_some(), "Esc closed the viewer");
    assert!(!h.app.ocr_area_on(), "Esc did not leave it");
    act(&mut h, Act::CopyText(None, true));
    drag(&mut h, on.lerp_inside(vec2(0.25, 0.5)), on.lerp_inside(vec2(0.75, 1.0)));
    assert!(!h.app.ocr_area_on());
    // The picture is drawn on whole pixels of the screen: a pixel more or less, two when read one and a half
    // times as large (`ocr_engine::small`).
    let text = ended(&mut h).expect("nothing copied");
    let size: Vec<i32> = text.strip_prefix("red 0 of ").unwrap_or_else(|| panic!("{text}")).split('x').map(|n| n.parse().unwrap()).collect();
    assert!((size[0] - 300).abs() <= 2 && (size[1] - 225).abs() <= 2, "{text}");
}

/// An area still to be drawn goes when the text of the whole picture is asked for meanwhile: let go over that
/// job it took its place, and what had been asked first never came. A job never takes the place of another.
#[test]
fn an_area_never_ends_a_job() {
    if own("an_area_never_ends_a_job", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    ready(&mut h);
    h.app.activate(PICTURE);
    h.until(|a| a.zoom_of == Some(PICTURE) && a.full.contains_key(&PICTURE), "the picture shown");
    act(&mut h, Act::CopyText(None, true));
    assert!(h.app.ocr_area_on());
    std::fs::write(script("holds.0"), "").unwrap();
    act(&mut h, Act::CopyText(None, false));
    h.until(|_| script("held").exists(), "the engine at work");
    let area = h.app.ocr_area_on();
    let job = |h: &Harness| h.app.ocr.job.as_ref().map(|j| Arc::as_ptr(&j.progress));
    let first = job(&h);
    assert!(first.is_some());
    let target = h.app.ocr.job.as_ref().unwrap().target.clone();
    h.app.ocr_read(&h.ctx.clone(), target);
    let second = job(&h);
    // Nothing is left at work, also when this fails.
    press(&mut h, "Cancel");
    ended(&mut h);
    assert!(!area, "the area is still there over the job");
    assert_eq!(first, second, "a second job in the place of the first");
}

/// The window opens as tall as it stays: each frame took its height from the one before, and it grew for five.
#[test]
fn it_opens_at_its_height() {
    if own("it_opens_at_its_height", false) {
        return;
    }
    let mut h = on(PDF, &scan());
    ready(&mut h);
    h.app.act = Some(Act::Ocr(None));
    h.until(|a| a.ocr.window.as_ref().is_some_and(|w| w.list.ready()), "the window with the languages");
    // The first frame it is in only measures it, unseen.
    let heights = [(); 8].map(|()| {
        h.frame(Vec::new());
        h.ctx.memory(|m| m.area_rect(egui::Id::unique(window::ID))).expect("the window drawn").height()
    });
    settled(&mut h);
    let still = h.ctx.memory(|m| m.area_rect(egui::Id::unique(window::ID))).unwrap().height();
    assert!(still > 400.0 && heights.iter().all(|height| *height == still), "{still}: {heights:?}");
}

/// Where the picture of the viewer was drawn in the last frame.
fn picture_drawn(h: &Harness) -> egui::Rect {
    let of = |s: &egui::Shape| match s {
        egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() && m.vertices.len() == 4 => Some(egui::Rect::from_points(&m.vertices.iter().map(|v| v.pos).collect::<Vec<_>>())),
        egui::Shape::Rect(r) if r.brush.as_ref().is_some_and(|b| b.fill_texture_id != egui::TextureId::default()) => Some(r.rect),
        _ => None,
    };
    h.shapes.iter().filter_map(of).max_by(|a, b| a.area().total_cmp(&b.area())).expect("no picture drawn")
}

fn drag(h: &mut Harness, from: Pos2, to: Pos2) {
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    h.frame(vec![egui::Event::PointerMoved(from)]);
    h.frame(vec![button(from, true)]);
    h.frame(vec![egui::Event::PointerMoved(from + (to - from) * 0.5)]);
    h.frame(vec![egui::Event::PointerMoved(to)]);
    h.frame(vec![button(to, false)]);
}

/// The window on a PDF with all there, as its first button is pressed with `save`.
fn read(h: &mut Harness, save: Save) {
    act(h, Act::Ocr(None));
    settled(h);
    h.app.ocr.window.as_mut().unwrap().choices.save = save;
    press(h, "Recognize");
}

/// A new file beside the original, selected in the grid, numbered when there is one already; a page not
/// read is said, and why; one without text is not; with all the text there, or none at all, nothing is
/// written and it is said.
#[test]
fn how_a_pdf_ends() {
    if own("how_a_pdf_ends", false) {
        return;
    }
    let mut h = on(PDF, &scan());
    ready(&mut h);
    std::fs::write(script("blank.0"), "").unwrap();
    std::fs::write(script("dies.40"), "").unwrap();
    read(&mut h, Save::Beside);
    ended(&mut h);
    assert_eq!(names(), ["photo.png", "scan (with text).pdf", "scan.pdf"]);
    h.until(|a| a.files().get(a.selected).is_some_and(|f| f.path.ends_with("scan (with text).pdf")), "the new file selected");
    h.frame(Vec::new());
    drawn(&h, "One page was not read");
    drawn(&h, "Page 2:");
    assert!(!said(&h).iter().any(|t| t.contains("Page 1:")), "the blank page is said: {:?}", said(&h));
    h.key(Key::Enter);

    // With the cursor on it: a folder read again has nothing chosen.
    let select = |h: &mut Harness| {
        (h.app.cursor, h.app.selected) = (true, h.app.files().iter().position(|f| f.path.ends_with("scan.pdf")).unwrap());
        h.frame(Vec::new());
    };
    std::fs::remove_file(script("dies.40")).unwrap();
    select(&mut h);
    read(&mut h, Save::Beside);
    ended(&mut h);
    assert_eq!(names().len(), 4, "{:?}", names());

    // Every page blank.
    for red in ["blank.40", "blank.80"] {
        std::fs::write(script(red), "").unwrap();
    }
    select(&mut h);
    read(&mut h, Save::Beside);
    ended(&mut h);
    drawn(&h, "No text was found.");
    h.key(Key::Enter);
    assert_eq!(names().len(), 4, "{:?}", names());

    std::fs::write(dir().join("scan.pdf"), fake::with_mark(scan(), "+text:0,1,2")).unwrap();
    h.app.refresh();
    h.until(|a| a.listing_pending.is_empty(), "the folder read again");
    select(&mut h);
    read(&mut h, Save::Beside);
    ended(&mut h);
    drawn(&h, "All the pages already have their text.");
    assert_eq!(names().len(), 4, "{:?}", names());
}

/// In place of the original, open in the viewer: no other file, and the viewer reads it again.
#[test]
fn over_the_original_in_the_viewer() {
    if own("over_the_original_in_the_viewer", false) {
        return;
    }
    let mut h = on(PDF, &scan());
    ready(&mut h);
    h.app.activate(PDF);
    let open = |a: &App| a.pdf.docs.values().next().map(|o| Arc::as_ptr(&o.doc) as usize);
    h.until(|a| open(a).is_some(), "the PDF open in the viewer");
    let before = open(&h.app);
    act(&mut h, Act::Ocr(None));
    settled(&mut h);
    // The tests delete for good: said so.
    drawn(&h, "In place of the original (deleted for good)");
    h.app.ocr.window.as_mut().unwrap().choices.save = Save::Replace;
    // Asked first, on Cancel. Cancel, Esc and Enter: back to the window as it was, nothing begun, nothing
    // touched.
    for way in ["Cancel", "Esc", "Enter"] {
        press(&mut h, "Recognize");
        at_rest(&mut h, window::GONE_ID);
        drawn(&h, "It cannot be undone.");
        drawn(&h, "The PDF with the recognized text takes its place.");
        match way {
            "Esc" => h.key(Key::Escape),
            "Enter" => h.key(Key::Enter),
            _ => press(&mut h, "Cancel"),
        }
        assert!(h.app.ocr.job.is_none() && h.app.ocr.window.is_some(), "begun by {way}");
        settled(&mut h);
        assert!(!window(&h).asking, "still asked after {way}");
        assert_eq!(window(&h).choices.save, Save::Replace);
        assert!(h.app.ocr.job.is_none() && !script("read").exists(), "begun");
        assert_eq!(h.app.settings.ocr.save, Save::Beside, "remembered");
        assert_eq!(std::fs::read(dir().join("scan.pdf")).unwrap(), scan());
    }
    press(&mut h, "Recognize");
    at_rest(&mut h, window::GONE_ID);
    press(&mut h, "Delete");
    ended(&mut h);
    assert_eq!(names(), ["photo.png", "scan.pdf"]);
    assert!(fake::ocr_in(&std::fs::read(dir().join("scan.pdf")).unwrap()).is_some(), "the original is as it was");
    h.until(|a| open(a).is_some_and(|o| Some(o) != before), "the PDF read again");
    assert_eq!(h.app.settings.ocr.save, Save::Replace, "the choice forgotten");
}

/// Esc closes the window wherever the keyboard is in it, on a button, a check box or a choice: nothing
/// begun, nothing remembered, the viewer under it still open.
#[test]
fn esc_closes_the_window() {
    if own("esc_closes_the_window", false) {
        return;
    }
    let mut h = on(PDF, &scan());
    ready(&mut h);
    h.app.activate(PDF);
    h.until(|a| !a.pdf.docs.is_empty(), "the PDF open in the viewer");
    let before = h.app.settings.ocr.clone();
    // Which control has the keyboard is what a screen reader is told.
    h.ctx.enable_accesskit();
    for control in ["Recognize", "Skip the pages that already have text", "In place of the original"] {
        act(&mut h, Act::Ocr(None));
        settled(&mut h);
        // It opens with the keyboard on its first button; Shift+Tab takes it back through the others (a
        // click gives it to nothing).
        let mut heard = vec![h.heard().unwrap_or_default()];
        while !heard[heard.len() - 1].starts_with(control) {
            assert!(heard.len() < 20, "the keyboard never on {control:?}: {heard:?}");
            h.tab(true);
            heard.push(h.heard().unwrap_or_default());
        }
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(h.app.ocr.window.is_none(), "Esc on {control:?} left the window open");
        assert!(h.app.viewing.is_some(), "Esc on {control:?} closed the viewer");
    }
    assert!(h.app.ocr.job.is_none() && !script("read").exists(), "begun");
    assert_eq!(h.app.settings.ocr, before, "remembered");
}

/// A picture makes a PDF of its own name, and is offered neither the text it has nor its own place.
#[test]
fn a_picture_to_a_pdf() {
    if own("a_picture_to_a_pdf", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    ready(&mut h);
    h.app.settings.ocr.save = Save::Replace;
    act(&mut h, Act::Ocr(None));
    settled(&mut h);
    for no in ["Skip the pages that already have text", "In a new file, next to it"] {
        assert!(!said(&h).contains(&no), "{no}");
    }
    drawn(&h, "In a new PDF, next to it");
    let before = std::fs::read(dir().join("photo.png")).unwrap();
    press(&mut h, "Recognize");
    ended(&mut h);
    assert_eq!(names(), ["photo.pdf", "photo.png", "scan.pdf"]);
    assert_eq!(std::fs::read(dir().join("photo.png")).unwrap(), before);
}

/// While a page is read: the box says which, another one waits for it, the ✕ of the window asks, and
/// Cancel leaves nothing.
#[test]
fn at_work_and_cancelled() {
    if own("at_work_and_cancelled", false) {
        return;
    }
    let mut h = on(PDF, &scan());
    ready(&mut h);
    std::fs::write(script("holds.0"), "").unwrap();
    read(&mut h, Save::Beside);
    h.until(|_| script("held").exists(), "the engine at work");
    h.until(|a| a.ocr.job.as_ref().unwrap().progress.pages().0 == 2, "the two other pages read");
    h.frame(Vec::new());
    drawn(&h, "Page 3 of 3");
    assert_eq!(h.app.ocr_off(&["a.pdf".into()]), Some("tb-off-busy"));
    assert!(!h.close(), "closed while it reads");
    h.frame(Vec::new());
    drawn(&h, "A text recognition is still in progress.");
    press(&mut h, "Keep recognizing");
    assert!(h.app.ocr_reading());
    press(&mut h, "Cancel");
    ended(&mut h);
    assert_eq!(names(), ["photo.png", "scan.pdf"]);
    assert!(h.app.error.is_none() && h.app.notice.is_none(), "{:?}", h.app.error);
}

/// For what it is offered, and why not.
#[test]
fn for_which_files() {
    if own("for_which_files", false) {
        return;
    }
    let h = on(PICTURE, &scan());
    let off = |names: &[&str]| h.app.ocr_off(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
    assert_eq!(off(&[]), Some("tb-off-nothing"));
    assert_eq!(off(&["a.tif"]), None);
    for no in ["a.mp4", "a.mp3", "a.stl", "a.step"] {
        assert_eq!(off(&[no]), Some("ocr-off-kind"), "{no}");
        assert!(h.app.ocr_entry(Some(no.into())).is_none() && h.app.copy_text_items(Some(no.into())).is_empty(), "{no}");
    }
    assert_eq!(off(&["a.png", "b.png"]), Some("ocr-off-one"));
    // The text of a PDF is selected in it; the area is of the viewer.
    assert!(h.app.copy_text_items(Some("a.pdf".into())).is_empty());
    assert_eq!(h.app.copy_text_items(Some("a.png".into())).len(), 2);
    assert!(h.app.ocr_entry(Some("a.pdf".into())).is_some());
}

/// A language that is here in the other quality only is downloaded by "Recognize", its bytes beside it, and
/// the reading goes on by itself, in the quality chosen.
#[test]
fn a_language_in_the_other_quality() {
    if own("a_language_in_the_other_quality", false) {
        return;
    }
    let mut h = on(PDF, &scan());
    ready(&mut h);
    act(&mut h, Act::Ocr(None));
    settled(&mut h);
    assert_eq!(window(&h).to_download(), 0);
    press(&mut h, "Best");
    h.frame(Vec::new());
    drawn(&h, "to download, 14.7 MB");
    let best = held(1000);
    h.app.downloads.languages = vec![Flight::made_up((Quality::Best, "eng"), window(&h).to_download(), best.clone())];
    press(&mut h, "Recognize");
    assert!(window(&h).going.is_some());
    language("best", "eng");
    came(&best);
    h.until(|a| a.ocr.window.is_none(), "on by itself");
    ended(&mut h);
    assert_eq!(names(), ["photo.png", "scan (with text).pdf", "scan.pdf"]);
    assert_eq!(h.app.settings.ocr.quality, Quality::Best);
}

/// The main language is asked with two ticked, not with one: the first ticked, or the one chosen, which the
/// engine has first. Left out, the next one is.
#[test]
fn the_main_language() {
    if own("the_main_language", false) {
        return;
    }
    let mut h = on(PICTURE, &scan());
    ready(&mut h);
    language("fast", "ita");
    language("fast", "grc");
    act(&mut h, Act::Ocr(None));
    settled(&mut h);
    let asked = |h: &Harness| said(h).contains(&"Main language:");
    assert!(!asked(&h), "asked with one language");
    tick(&mut h, "Italian");
    tick(&mut h, "Greek (Ancient)");
    settled(&mut h);
    assert!(asked(&h));
    assert_eq!(window(&h).choices.languages, ["eng", "ita", "grc"]);
    press(&mut h, "English");
    press(&mut h, "Italian");
    settled(&mut h);
    assert_eq!(window(&h).choices.languages, ["ita", "eng", "grc"]);
    tick(&mut h, "Italian");
    assert_eq!(window(&h).choices.languages, ["eng", "grc"]);
    tick(&mut h, "English");
    settled(&mut h);
    assert!(!asked(&h) && window(&h).choices.languages == ["grc"]);
}
