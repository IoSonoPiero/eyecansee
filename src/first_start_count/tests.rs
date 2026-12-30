//! The question of the count (#443): once, off, yes only with the box ticked and Done. The whole
//! app without a screen, each test in folders made for it (`own_folder`); nothing here reads the
//! network, only a made-up server on this computer (`copy_count::tests::from_here`).

use std::path::PathBuf;

use super::*;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::first_start::How;

const DAY: u64 = 20_000;

/// What EyeCanSee 0.78 leaves behind (made up, its keys as it writes them).
const FROM_0_78: &str = r#"{"welcome_seen": true, "addons_offered": ["libmpv", "ffmpeg", "occt"], "check_updates": false, "tips": false}"#;

fn read(text: &str) -> Settings {
    serde_json::from_str(text).unwrap()
}

/// The settings of the test's folder, as written on the disk.
fn file() -> PathBuf {
    crate::settings::config_path("settings.json").unwrap()
}

fn on_disk() -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(file()).unwrap()).unwrap()
}

/// Another window answers: its answer in the file, whatever this one thinks.
fn elsewhere(answer: bool) {
    let mut now = on_disk();
    now["count_copy"] = answer.into();
    std::fs::write(file(), now.to_string()).unwrap();
}

/// The settings `text`, as JSON, with every add-on of this system offered already.
fn nothing_new(text: &str) -> String {
    let mut s: serde_json::Value = serde_json::from_str(text).unwrap();
    s["addons_offered"] = crate::component::addons().iter().map(|a| a.component.kind).collect::<Vec<_>>().into();
    s.to_string()
}

/// EyeCanSee started on `address` in a copy that asks the question, with the settings on the disk
/// (written first, if `text`); without `address`, as from the menu, over the folder `dir`.
fn start(text: Option<&str>, dir: &std::path::Path, address: Option<&str>) -> Harness {
    if let Some(text) = text {
        std::fs::create_dir_all(file().parent().unwrap()).unwrap();
        std::fs::write(file(), text).unwrap();
    }
    // Known already, so the window comes with the grid: after a photo it waits for it (N03.1).
    let _ = crate::ffmpeg::system_version();
    let here = format!("{}/", dir.display());
    let mut h = Harness::start_with(address.unwrap_or(&here), |s| *s = Settings::load_from(&file()));
    h.app.i18n = I18n::new("en");
    h.keep_painted = true;
    h.app.first_start_after.count = true;
    if address.is_none() {
        h.app.first_start_after.grid = Default::default();
        h.app.first_start_opens(false);
        h.until(|app| !app.files().is_empty(), "the folder listed");
    }
    settle(&mut h);
    h
}

fn settle(h: &mut Harness) {
    (0..3).for_each(|_| h.frame(Vec::new()));
}

fn pages(h: &Harness) -> Vec<Page> {
    h.app.first_start.as_ref().map_or(Vec::new(), |o| o.plan.pages.clone())
}

/// The box is drawn, and whether it is ticked.
fn ticked(h: &Harness) -> Option<bool> {
    h.visible("Yes, count this copy").then(|| h.app.first_start.as_ref().unwrap().count_ticked())
}

/// Next (or Download left alone) until the page of the question.
fn to_the_question(h: &mut Harness) {
    for _ in 0..5 {
        if h.visible("Will you tell me that you use it?") {
            return;
        }
        h.app.first_start_next();
        settle(h);
    }
    panic!("no page of the question");
}

fn click(h: &mut Harness, text: &str) {
    let at = h.painted.iter().find(|p| p.0 == text).unwrap_or_else(|| panic!("{text} not shown")).1.center();
    h.click(at);
    settle(h);
}

/// Condition a, the plan of a start: the question is the last page; whoever updates sees it with
/// the new add-ons or alone; whoever answered, starts with an address or has a copy that is not
/// counted has the window of before.
#[test]
fn the_question_comes_last_and_once() {
    let some = |pages: &[Page]| Some(Plan { pages: pages.to_vec(), addons: Vec::new(), updates: Vec::new() });
    let asked = |s: &mut Settings, before: Option<Plan>| plan(s, before, true, false, DAY).map(|p| p.pages);
    let new = || Settings::default();
    assert_eq!(asked(&mut new(), some(&[Page::Welcome, Page::Addons])), Some(vec![Page::Welcome, Page::Addons, Page::Count]));
    let windows = [Page::Welcome, Page::Desktop, Page::Addons, Page::Default];
    assert_eq!(asked(&mut new(), some(&windows)), Some([&windows[..], &[Page::Count]].concat()));
    assert_eq!(asked(&mut new(), some(&[Page::Welcome, Page::Addons, Page::PdfDefault])), Some(vec![Page::Welcome, Page::Addons, Page::PdfDefault, Page::Count]));
    // Whoever updates: with the new add-ons, or alone; then no tip today.
    assert_eq!(asked(&mut read(FROM_0_78), some(&[Page::Addons])), Some(vec![Page::Addons, Page::Count]));
    let mut s = read(FROM_0_78);
    assert_eq!(asked(&mut s, None), Some(vec![Page::Count]));
    assert_eq!((s.tips_day, s.count_copy), (Some(DAY), None), "the tip tomorrow; not answered by the plan");
    // Settings of 0.79.0 with an answer, either one: never again.
    for answer in [true, false] {
        let mut s = Settings { count_copy: Some(answer), ..read(FROM_0_78) };
        assert_eq!((asked(&mut s, None), asked(&mut s, some(&[Page::Addons]))), (None, Some(vec![Page::Addons])));
    }
    // Started with an address, or in a copy that is not counted: as before, nothing remembered.
    for (count, address) in [(true, true), (false, false), (false, true)] {
        let (mut s, before) = (read(FROM_0_78), read(FROM_0_78));
        assert_eq!(plan(&mut s, None, count, address, DAY), None);
        assert_eq!(s, before);
    }
    assert_eq!(plan(&mut new(), some(&[Page::Welcome]), false, false, DAY), some(&[Page::Welcome]));
}

/// Condition a, the first start: after the other pages, the box off, and "no" on the disk as soon
/// as it is shown; EyeCanSee closed there, with no answer, does not ask again.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn closed_on_the_page_it_does_not_come_back() {
    if own_folder("first_start_count::tests::closed_on_the_page_it_does_not_come_back") {
        return;
    }
    let dir = folder("count-new", &["a.png"]);
    let mut h = start(Some(r#"{"check_updates": false, "tips": false}"#), &dir, None);
    assert_eq!(pages(&h).last(), Some(&Page::Count));
    assert_eq!(pages(&h).first(), Some(&Page::Welcome));
    h.app.settings.save();
    assert!(on_disk()["count_copy"].is_null(), "not answered before the page");
    to_the_question(&mut h);
    assert_eq!(ticked(&h), Some(false), "the box is never ticked at first");
    assert_eq!(on_disk()["count_copy"], false);
    // EyeCanSee closed here: the other pages come back, as they always did, this one does not.
    drop(h);
    let again = start(None, &dir, None);
    assert!(pages(&again).contains(&Page::Welcome) && !pages(&again).contains(&Page::Count), "{:?}", pages(&again));
}

/// Condition a, whoever updates from 0.78 with nothing else new: the page alone, with Done and no
/// Skip; closed with Esc it is no, and the next start shows nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn alone_for_who_updates() {
    if own_folder("first_start_count::tests::alone_for_who_updates") {
        return;
    }
    let dir = folder("count-alone", &["a.png"]);
    let mut h = start(Some(&nothing_new(FROM_0_78)), &dir, None);
    assert_eq!(pages(&h), [Page::Count]);
    assert!(h.visible("Will you tell me that you use it?") && h.visible("Done") && !h.visible("Skip") && !h.visible("Back") && !h.visible("1 of 1"));
    h.key(egui::Key::Escape);
    settle(&mut h);
    assert!(h.app.first_start.is_none() && h.app.tip.is_none());
    assert_eq!(on_disk()["count_copy"], false);
    assert!(start(None, &dir, None).app.first_start.is_none(), "once");
}

/// Yes is the box ticked and Done; Esc with the box ticked, Done with it off, and the window closed
/// from a page before (Skip or Esc) are no.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn yes_only_with_the_box_and_done() {
    if own_folder("first_start_count::tests::yes_only_with_the_box_and_done") {
        return;
    }
    let dir = folder("count-answers", &["a.png"]);
    let alone = nothing_new(FROM_0_78);
    let closed = |h: &mut Harness, what: &str| {
        settle(h);
        assert!(h.app.first_start.is_none(), "{what}: the window closes");
        on_disk()["count_copy"].clone()
    };
    let mut h = start(Some(&alone), &dir, None);
    click(&mut h, "Yes, count this copy");
    assert_eq!((ticked(&h), on_disk()["count_copy"].clone()), (Some(true), false.into()), "ticked only: not yet");
    click(&mut h, "Done");
    assert_eq!(closed(&mut h, "Done"), true);
    let mut h = start(Some(&alone), &dir, None);
    click(&mut h, "Yes, count this copy");
    h.key(egui::Key::Escape);
    assert_eq!(closed(&mut h, "Esc, ticked"), false);
    let mut h = start(Some(&alone), &dir, None);
    h.key(egui::Key::Enter);
    assert_eq!(closed(&mut h, "Enter on Done, as it opens"), false);
    // From a page before, never shown: no as well.
    for how in ["Skip", "Esc"] {
        let mut h = start(Some(r#"{"check_updates": false, "tips": false}"#), &dir, None);
        assert_eq!((h.app.first_start.as_ref().unwrap().page, pages(&h).last()), (0, Some(&Page::Count)));
        if how == "Esc" { h.key(egui::Key::Escape) } else { click(&mut h, how) }
        assert_eq!(closed(&mut h, how), false);
        assert!(start(None, &dir, None).app.first_start.is_none(), "{how}: once");
    }
}

/// The keyboard: Done has it when the page opens; Tab goes round to the box, which Space and Enter
/// tick without pressing Done, then to the link; Tab once more is Done.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_page_by_the_keys() {
    if own_folder("first_start_count::tests::the_page_by_the_keys") {
        return;
    }
    let dir = folder("count-keys", &["a.png"]);
    let mut h = start(Some(&nothing_new(FROM_0_78)), &dir, None);
    let on = |h: &Harness, text: &str| {
        let at = h.painted.iter().find(|p| p.0 == text).unwrap_or_else(|| panic!("{text} not shown")).1.center();
        h.ctx.memory(egui::Memory::focused).and_then(|id| h.ctx.read_response(id)).is_some_and(|r| r.rect.contains(at))
    };
    assert!(on(&h, "Done"));
    h.key(egui::Key::Tab);
    settle(&mut h);
    assert!(on(&h, "Yes, count this copy"));
    for (key, now) in [(egui::Key::Space, true), (egui::Key::Enter, false), (egui::Key::Enter, true)] {
        h.key(key);
        settle(&mut h);
        assert_eq!(ticked(&h), Some(now), "{key:?} on the box");
    }
    h.key(egui::Key::Tab);
    settle(&mut h);
    assert!(on(&h, "Privacy policy"));
    h.key(egui::Key::Enter);
    settle(&mut h);
    assert!(on(&h, "Privacy policy"), "Enter on the link opens it and leaves the window");
    assert_eq!(ticked(&h), Some(true), "the link changes nothing");
    h.key(egui::Key::Tab);
    settle(&mut h);
    assert!(on(&h, "Done"));
    h.key(egui::Key::Enter);
    settle(&mut h);
    assert!(h.app.first_start.is_none());
    assert_eq!(on_disk()["count_copy"], true);
}

/// Done with the box ticked and an add-on left behind: the question on closing comes first. Back
/// answers nothing; Close without downloading keeps the yes; so does Download and close, once the
/// add-on is here, unless the box was unticked meanwhile. From Esc each of them is no.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_answer_and_an_add_on_left_behind() {
    if own_folder("first_start_count::tests::the_answer_and_an_add_on_left_behind") {
        return;
    }
    let dir = folder("count-addon", &["a.png"]);
    let Some(addon) = crate::component::addons().first().copied() else { return };
    let asking = |done: bool| {
        let mut h = start(Some(r#"{"check_updates": false, "tips": false}"#), &dir, None);
        h.app.first_start.as_mut().unwrap().tick_for_test(addon.component.kind);
        to_the_question(&mut h);
        click(&mut h, "Yes, count this copy");
        if done { click(&mut h, "Done") } else { h.key(egui::Key::Escape) }
        settle(&mut h);
        assert!(h.app.first_start.as_ref().is_some_and(crate::first_start_ui::Open::asking), "asks first");
        assert_eq!(on_disk()["count_copy"], false, "not answered yet");
        h
    };
    for done in [true, false] {
        let mut h = asking(done);
        click(&mut h, "Close without downloading");
        assert!(h.app.first_start.is_none());
        assert_eq!(on_disk()["count_copy"], done, "Close without downloading, Done {done}");
        let mut h = asking(done);
        h.key(egui::Key::Escape);
        settle(&mut h);
        assert_eq!((ticked(&h), on_disk()["count_copy"].clone()), (Some(true), false.into()), "Back, Done {done}");
        h.key(egui::Key::Escape);
        settle(&mut h);
        click(&mut h, "Close without downloading");
        assert_eq!(on_disk()["count_copy"], false, "Back, then Esc");
        for untick in [false, true] {
            let mut h = asking(done);
            h.app.first_start.as_mut().unwrap().arrived_for_test();
            if untick {
                h.app.first_start.as_mut().unwrap().count_untick_for_test();
            }
            settle(&mut h);
            assert!(h.app.first_start.is_none(), "the downloads of Download and close arrived");
            assert_eq!(on_disk()["count_copy"], done && !untick, "Download and close, Done {done}, unticked {untick}");
        }
    }
}

/// Condition a, started with a photo: not over it; at the first passage to the grid, once; not when
/// another window asked meanwhile, whatever it was answered there.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn started_with_a_photo() {
    if own_folder("first_start_count::tests::started_with_a_photo") {
        return;
    }
    let dir = folder("count-photo", &["a.png", "b.png"]);
    let photo = dir.join("a.png").display().to_string();
    for other in [None, Some(true), Some(false)] {
        let mut h = start(Some(&nothing_new(FROM_0_78)), &dir, Some(&photo));
        h.until(|a| a.viewing.is_some(), "the photo");
        settle(&mut h);
        assert!(h.app.first_start.is_none(), "over the photo");
        assert!(on_disk().get("count_copy").is_none_or(|a| a.is_null()), "not asked yet");
        if let Some(answer) = other {
            elsewhere(answer);
        }
        h.key(egui::Key::Escape);
        settle(&mut h);
        assert_eq!(pages(&h), if other.is_none() { vec![Page::Count] } else { vec![] }, "{other:?}");
        if let Some(answer) = other {
            h.app.settings.save_at_exit();
            assert_eq!(on_disk()["count_copy"], answer, "the answer of the other window");
            continue;
        }
        h.key(egui::Key::Escape);
        settle(&mut h);
        h.app.viewing = Some(0);
        settle(&mut h);
        h.key(egui::Key::Escape);
        settle(&mut h);
        assert!(h.app.first_start.is_none(), "once");
    }
    // Closed from the photo: the next start asks.
    let mut h = start(Some(&nothing_new(FROM_0_78)), &dir, Some(&photo));
    h.until(|a| a.viewing.is_some(), "the photo");
    h.app.settings.save_at_exit();
    drop(h);
    assert_eq!(pages(&start(None, &dir, None)), [Page::Count]);
}

/// PAV: installed new and started with a photo: nothing over it nor remembered; the pages of the
/// first start of all at the first passage to the grid, once, whatever is opened next. Not when
/// another window showed them meanwhile. Closed from the photo, they come the next time, with a
/// photo too.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn installed_new_and_started_with_a_photo() {
    const NEW: &str = r#"{"check_updates": false, "tips": false}"#;
    if own_folder("first_start_count::tests::installed_new_and_started_with_a_photo") {
        return;
    }
    let dir = folder("welcome-photo", &["a.png", "b.png"]);
    let photo = dir.join("a.png").display().to_string();
    let on_the_grid = pages(&start(Some(NEW), &dir, None));
    assert_eq!((on_the_grid.first(), on_the_grid.last()), (Some(&Page::Welcome), Some(&Page::Count)), "from the menu, as always");
    let over_the_photo = |text| {
        let mut h = start(text, &dir, Some(&photo));
        h.until(|a| a.viewing.is_some(), "the photo");
        settle(&mut h);
        assert!(h.app.first_start.is_none() && h.app.tip.is_none() && !h.app.settings.welcome_seen, "over the photo");
        h
    };
    let h = over_the_photo(Some(NEW));
    // Closed from the photo.
    h.app.settings.save_at_exit();
    drop(h);
    let mut h = over_the_photo(None);
    h.key(egui::Key::Escape);
    settle(&mut h);
    assert!(h.app.viewing.is_none());
    assert_eq!(pages(&h), on_the_grid, "at the first passage to the grid");
    h.key(egui::Key::Escape);
    settle(&mut h);
    let seen = on_disk();
    assert_eq!((&seen["welcome_seen"], &seen["count_copy"]), (&true.into(), &false.into()));
    h.app.viewing = Some(1);
    settle(&mut h);
    h.key(egui::Key::Escape);
    settle(&mut h);
    assert!(h.app.viewing.is_none() && h.app.first_start.is_none(), "once");
    drop(h);
    for address in [None, Some(photo.as_str())] {
        let mut h = start(None, &dir, address);
        if address.is_some() {
            h.until(|a| a.viewing.is_some(), "the photo");
            h.key(egui::Key::Escape);
            settle(&mut h);
        }
        assert!(h.app.viewing.is_none() && h.app.first_start.is_none(), "never again, {address:?}");
    }
    // Another window went through the pages while this one showed the photo.
    let mut h = over_the_photo(Some(NEW));
    std::fs::write(file(), seen.to_string()).unwrap();
    h.key(egui::Key::Escape);
    settle(&mut h);
    assert!(h.app.viewing.is_none() && h.app.first_start.is_none(), "seen in another window");
}

/// Audit 30/12 N03.1: started with a photo, at the grid the window looked for the system's FFmpeg and
/// stood still until it answered. It comes once that is known (a fake `ffmpeg` that sleeps).
#[test]
#[cfg(unix)]
fn after_a_photo_the_window_waits_for_no_ffmpeg() {
    if crate::audit_family_1::own_folder_with_slow_ffmpeg("first_start_count::tests::after_a_photo_the_window_waits_for_no_ffmpeg") {
        return;
    }
    let photo = folder("photo-slow-ffmpeg", &["a.png"]).join("a.png").display().to_string();
    let mut h = Harness::start_with(&photo, |s| *s = read(r#"{"check_updates": false, "tips": false}"#));
    h.until(|a| a.viewing.is_some(), "the photo");
    h.app.first_start_opens(true);
    crate::ffmpeg::WAITED.with(|w| w.set(0));
    h.key(egui::Key::Escape);
    settle(&mut h);
    assert!(h.app.viewing.is_none());
    assert_eq!(crate::ffmpeg::WAITED.with(std::cell::Cell::get), 0, "the window asked for the system's FFmpeg");
    assert!(h.app.first_start.is_none() && h.app.first_start_after.grid != crate::first_start::Later::No, "still to come");
}

/// Two windows on their first pages, the question answered in the other: this one does not ask it
/// again and leaves the answer as it is, with Next (which finds nothing more and closes as Done)
/// and with Skip.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn asked_meanwhile_in_another_window() {
    if own_folder("first_start_count::tests::asked_meanwhile_in_another_window") {
        return;
    }
    let dir = folder("count-two", &["a.png"]);
    for answer in [true, false] {
        for next in [true, false] {
            let mut h = start(Some(FROM_0_78), &dir, None);
            if pages(&h).first() != Some(&Page::Addons) {
                return; // no new add-on here: the page alone, shown at once
            }
            h.app.settings.save();
            elsewhere(answer);
            if next { h.app.first_start_next() } else { h.app.first_start_leave(How::Other) }
            settle(&mut h);
            assert!(h.app.first_start.is_none() && !h.visible("Will you tell me that you use it?"), "{answer} {next}");
            assert_eq!(on_disk()["count_copy"], answer, "Next {next}");
        }
    }
}

/// Where EyeCanSee becomes the app of the PDFs (Linux, #396), the page of that box is no longer
/// the last: Done on the question applies it, with the count left off too (Piero, 14/12); Esc
/// there leaves the PDFs as they are, as on its own page.
#[cfg(all(not(windows), feature = "pdf"))]
#[test]
fn the_choice_of_the_pdfs_with_the_question_after_it() {
    if own_folder("first_start_count::tests::the_choice_of_the_pdfs_with_the_question_after_it") {
        return;
    }
    let list = crate::pdf_default::tests::in_the_menu();
    crate::component::pretend_installed(&crate::component::PDF.unwrap());
    let dir = folder("count-pdf", &["a.png"]);
    let default = || crate::pdf_default::here().unwrap().is_default();
    for (done, count) in [(false, false), (false, true), (true, false), (true, true)] {
        let _ = std::fs::remove_file(&list);
        crate::pdf_default::forget();
        let mut h = start(Some(r#"{"check_updates": false, "tips": false}"#), &dir, None);
        assert_eq!(pages(&h)[2..], [Page::PdfDefault, Page::Count]);
        h.app.first_start_next();
        h.app.first_start_next();
        settle(&mut h);
        click(&mut h, "Open PDF documents with EyeCanSee");
        click(&mut h, "Next");
        assert!(h.visible("Will you tell me that you use it?") && !default(), "Next alone applies nothing");
        if count {
            click(&mut h, "Yes, count this copy");
        }
        if done { click(&mut h, "Done") } else { h.key(egui::Key::Escape) }
        settle(&mut h);
        assert!(h.app.first_start.is_none());
        assert_eq!(default(), done, "the PDFs, Done {done}, count {count}");
        assert_eq!(on_disk()["count_copy"], done && count);
    }
}

/// The page whole, in both languages: the texts Piero approved and the link, all inside the height
/// every page has.
#[test]
fn the_page_fits() {
    use crate::addons_ui::tests::{frame, headless};
    let (ctx, _) = headless();
    let body = egui::vec2(512.0, crate::first_start_ui::BODY);
    for (lang, _) in crate::i18n::languages() {
        let i18n = I18n::new(lang);
        let mut used = egui::Rect::NOTHING;
        for _ in 0..3 {
            frame(&ctx, Vec::new(), |ui| used = ui.allocate_ui(body, |ui| page(ui, egui::TextureId::default(), &mut false, &i18n)).response.rect);
        }
        assert!(used.height() <= body.y && used.width() <= body.x, "{lang}: {:?}", used.size());
        assert!(used.height() > 250.0, "{lang}: the page is empty, {:?}", used.size());
    }
}

/// From the top, in both languages, all seen without scrolling: the title, the request, the box,
/// how it works, the link.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_box_right_under_the_request() {
    if own_folder("first_start_count::tests::the_box_right_under_the_request") {
        return;
    }
    let dir = folder("count-order", &["a.png"]);
    let mut h = start(Some(&nothing_new(FROM_0_78)), &dir, None);
    for (lang, _) in crate::i18n::languages() {
        h.app.i18n = I18n::new(lang);
        settle(&mut h);
        let mut above = 0.0;
        for id in ["count-copy-title", "count-copy-text", "count-copy-yes", "count-copy-how", "count-copy-privacy"] {
            let text = h.app.i18n.t(id);
            assert!(h.visible(&text), "{lang}: {id} not whole on screen");
            let at = h.painted.iter().find(|p| p.0 == text).unwrap().1;
            assert!(at.top() >= above, "{lang}: {id} at {at:?}, over what comes before it");
            above = at.bottom();
        }
    }
}

/// Options > General: not answered, the box is off and drawing it answers nothing; a click is yes,
/// one more no. The link beside it opens the privacy policy, and ticks nothing.
#[test]
fn the_box_of_the_options() {
    use crate::addons_ui::tests::{click, headless};
    let (ctx, area) = headless();
    let i18n = I18n::new("en");
    let (mut answer, mut at) = (None, egui::Rect::NOTHING);
    let mut draw = |at_: Option<egui::Pos2>, answer: &mut Option<bool>| {
        click(&ctx, at_.unwrap_or(area.right_bottom()), |ui| at = ui.scope(|ui| option(ui, answer, &i18n)).response.rect);
        at
    };
    let row = draw(None, &mut answer);
    assert_eq!(answer, None, "drawn only: still not asked");
    for now in [true, false, true] {
        draw(Some(row.left_center() + egui::vec2(8.0, 0.0)), &mut answer);
        assert_eq!(answer, Some(now));
    }
    draw(Some(row.right_center() - egui::vec2(8.0, 0.0)), &mut answer);
    assert_eq!(answer, Some(true), "the link");
    assert_eq!(PRIVACY, "https://github.com/IoSonoPiero/eyecansee/blob/main/PRIVACY.md");
}

/// The box of the Options and another window: opening the Options reads the answer given there, so
/// the box shows what is so; another option changed here leaves it alone; the box changed here is
/// written over it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_options_and_another_window() {
    use crate::actions::Act;
    if own_folder("first_start_count::tests::the_options_and_another_window") {
        return;
    }
    let dir = folder("count-options", &["a.png"]);
    let mut h = start(Some(&nothing_new(FROM_0_78)), &dir, Some(&format!("{}/", dir.display())));
    h.app.first_start_after.grid = Default::default();
    // The window that came over the folder put aside: here nobody was asked yet.
    h.app.first_start = None;
    std::fs::write(file(), nothing_new(FROM_0_78)).unwrap();
    h.app.settings = Settings::load_from(&file());
    let ctx = h.ctx.clone();
    let change = |h: &mut Harness, with: &dyn Fn(&mut Settings)| {
        let before = h.app.settings.clone();
        with(&mut h.app.settings);
        h.app.options_changed(&ctx, &before);
    };
    change(&mut h, &|s| s.wrap_around = !s.wrap_around);
    assert!(on_disk()["count_copy"].is_null(), "another option changed: still not asked");
    elsewhere(true);
    change(&mut h, &|s| s.wrap_around = !s.wrap_around);
    assert_eq!(on_disk()["count_copy"], true, "another option changed here: the answer stays");
    h.app.run(&ctx, Act::Options);
    assert_eq!(h.app.settings.count_copy, Some(true), "opened: what the other window answered");
    change(&mut h, &|s| s.count_copy = Some(false));
    assert_eq!(on_disk()["count_copy"], false, "turned off here, at once");
}

/// The count of another start, a process of its own, with the settings on the disk. Not through
/// `Settings::load_from`: loaded again in this process, they would be what the saves of the window
/// open here compare with (`settings_merge`), and it would write its own old day over the file's.
fn next_start() {
    crate::copy_count::read_now(&serde_json::from_value(on_disk()).unwrap());
}

/// The yes of the first-start window counts this copy at once (#443, Piero, 20/12), not from the
/// next start, by whichever way the window closes; once on the day: neither the next start nor the
/// box of the Options turned off and on again reads a second time. A no reads nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn counted_as_soon_as_the_answer_is_yes() {
    use crate::copy_count::tests::{TODAY, from_here, reads};
    if own_folder("first_start_count::tests::counted_as_soon_as_the_answer_is_yes") {
        return;
    }
    let (seen, dir) = (from_here(true), folder("count-at-once", &["a.png"]));
    let asked = || std::mem::take(&mut *seen.lock().unwrap()).len();
    let alone = nothing_new(FROM_0_78);
    // Done without the tick, and Esc with it: no.
    let mut h = start(Some(&alone), &dir, None);
    click(&mut h, "Done");
    let mut h = start(Some(&alone), &dir, None);
    click(&mut h, "Yes, count this copy");
    assert_eq!((reads(), asked()), (vec![], 0), "ticked only");
    h.key(egui::Key::Escape);
    settle(&mut h);
    assert_eq!((reads(), asked()), (vec![], 0), "no");
    // Yes.
    let mut h = start(Some(&alone), &dir, None);
    click(&mut h, "Yes, count this copy");
    click(&mut h, "Done");
    assert_eq!((reads(), asked()), (vec![true], 1), "at once");
    assert_eq!((on_disk()["count_copy"].clone(), on_disk()["count_day"].clone()), (true.into(), TODAY.into()));
    // The next start on the same day, and the box off and on again.
    next_start();
    let ctx = h.ctx.clone();
    for answer in [false, true] {
        let before = h.app.settings.clone();
        h.app.settings.count_copy = Some(answer);
        h.app.options_changed(&ctx, &before);
    }
    assert_eq!((reads(), asked()), (vec![false, false], 0), "already read today");
    // With the question on an add-on left behind before the window closes.
    let Some(addon) = crate::component::addons().first().copied() else { return };
    let mut h = start(Some(r#"{"check_updates": false, "tips": false}"#), &dir, None);
    h.app.first_start.as_mut().unwrap().tick_for_test(addon.component.kind);
    to_the_question(&mut h);
    click(&mut h, "Yes, count this copy");
    click(&mut h, "Done");
    assert_eq!((reads(), asked()), (vec![], 0), "not answered yet");
    click(&mut h, "Close without downloading");
    assert_eq!((reads(), asked()), (vec![true], 1), "Close without downloading");
}

/// The box of the Options: ticked, this copy is counted at once; another option changed, or the
/// box turned off, reads nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn counted_as_soon_as_the_box_is_ticked() {
    use crate::copy_count::tests::{TODAY, from_here, reads};
    if own_folder("first_start_count::tests::counted_as_soon_as_the_box_is_ticked") {
        return;
    }
    let (seen, dir) = (from_here(true), folder("count-box", &["a.png"]));
    let mut no = read(&nothing_new(FROM_0_78));
    no.count_copy = Some(false);
    let mut h = start(Some(&serde_json::to_string(&no).unwrap()), &dir, None);
    let ctx = h.ctx.clone();
    let mut change = |with: &dyn Fn(&mut Settings)| {
        let before = h.app.settings.clone();
        with(&mut h.app.settings);
        h.app.options_changed(&ctx, &before);
        (reads(), seen.lock().unwrap().len())
    };
    assert_eq!(change(&|s| s.wrap_around = !s.wrap_around), (vec![], 0), "another option, the box off");
    assert_eq!(change(&|s| s.count_copy = Some(true)), (vec![true], 1), "ticked");
    assert_eq!(on_disk()["count_day"], TODAY);
    assert_eq!(change(&|s| s.wrap_around = !s.wrap_around), (vec![], 1), "another option, the box on");
    assert_eq!(change(&|s| s.count_copy = Some(false)), (vec![], 1), "turned off");
}

/// No connection when the answer is yes: no message and no day saved, so the next start tries
/// again, as with a start without a connection.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn yes_without_a_connection() {
    use crate::copy_count::tests::{from_here, reads};
    if own_folder("first_start_count::tests::yes_without_a_connection") {
        return;
    }
    from_here(false);
    let dir = folder("count-offline", &["a.png"]);
    let mut h = start(Some(&nothing_new(FROM_0_78)), &dir, None);
    click(&mut h, "Yes, count this copy");
    click(&mut h, "Done");
    assert_eq!(reads(), [false], "tried once");
    settle(&mut h);
    assert!(h.app.first_start.is_none() && h.app.notice.is_none() && h.app.update_note.is_none(), "nothing said");
    assert_eq!((on_disk()["count_copy"].clone(), on_disk()["count_day"].clone()), (true.into(), serde_json::Value::Null));
    next_start();
    assert_eq!(reads(), [false], "the next start tries again");
}
