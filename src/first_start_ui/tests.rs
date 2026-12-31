use super::*;
use crate::first_start::How;
use crate::first_start_footer::{Button, buttons};

/// The window open on page `page` of `plan`, as it opens, with these add-ons.
pub(super) fn at_page(plan: Plan, page: usize, rows: Vec<(Addon, Have, bool)>) -> Open {
    Open { plan, page, rows, running: Vec::new(), asking: false, closing: None, desktop: Desktop::Ask, default: crate::first_start_default::State::Ask, pdf: false, pdf_done: false, count: false, count_done: false, shown: None, reminded: false, pressed: false }
}

/// The plan of a start with these pages and the add-ons of `rows`.
pub(super) fn pages(pages: &[Page], rows: &[(Addon, Have, bool)]) -> Plan {
    Plan { pages: pages.to_vec(), addons: rows.iter().map(|r| r.0.component.kind).collect(), updates: Vec::new() }
}

fn named(buttons: &[Button]) -> Vec<(&'static str, bool, bool)> {
    buttons.iter().map(|b| (b.text.trim_start_matches("first-start-"), b.enabled, b.main)).collect()
}

/// The choices of the welcome page are rows drawn here, not egui's round buttons: a click on
/// a row takes it, for the colors and for the language, "Same as the system" too.
#[test]
fn a_click_on_a_choice_takes_it() {
    use crate::addons_ui::tests::{click, headless};
    let (ctx, area) = headless();
    let i18n = crate::i18n::I18n::new("en");
    // The middle of row `i`, with egui's space between two rows.
    let row = |i: usize| area.min + egui::vec2(60.0, i as f32 * (CHOICE + ctx.global_style().spacing.item_spacing.y) + CHOICE / 2.0);
    let mut theme = ThemeChoice::System;
    for (i, wanted) in [(2, ThemeChoice::Dark), (1, ThemeChoice::Light), (0, ThemeChoice::System)] {
        click(&ctx, row(i), |ui| {
            for (value, name) in crate::app_dialogs::theme_choices(&i18n) {
                if choice(ui, theme == value, &name, Some(value)) {
                    theme = value;
                }
            }
        });
        assert_eq!(theme, wanted);
    }
    let languages = [("en", "English".to_string()), ("it", "Italiano".to_string())];
    let mut language = None;
    for (i, wanted) in [(2, Some("it")), (1, Some("en")), (0, None)] {
        click(&ctx, row(i), |ui| {
            for (value, name) in crate::app_dialogs::language_choices(&i18n, &languages) {
                if choice(ui, language == value, &name, None) {
                    language = value;
                }
            }
        });
        assert_eq!(language.as_deref(), wanted);
    }
}

/// The sentence of the question says how many add-ons were chosen, one or more, in both
/// languages.
#[test]
fn the_question_counts_the_addons() {
    let say = |lang: &str, n: usize| crate::i18n::I18n::new(lang).t_args("first-start-leave", &[("n", &n.to_string())]);
    assert_eq!(say("en", 1), "You chose 1 add-on but did not download it.");
    assert_eq!(say("en", 3), "You chose 3 add-ons but did not download them.");
    assert_eq!(say("it", 1), "Hai scelto 1 componente ma non l'hai scaricato.");
    assert_eq!(say("it", 2), "Hai scelto 2 componenti ma non li hai scaricati.");
}

/// Enter and Esc are the question's while it is open over the window, not the window's
/// (`confirm::answer` gives them to the modal on top).
#[test]
fn the_keys_go_to_the_question_on_top() {
    use crate::addons_ui::tests::{click, headless};
    let (ctx, area) = headless();
    let button = |text: &str, answer| (text.to_string(), answer);
    let question = Question {
        icons: vec![crate::icons::Icon::Folder],
        title: "Add-ons".into(),
        text: "You chose 1 add-on but did not download it.".into(),
        buttons: [button("Back", Answer::Back), button("Close without downloading", Answer::Close), button("Download and close", Answer::Download)],
    };
    let mut pressed = None;
    // A click away from both: no button is pressed.
    click(&ctx, area.min + egui::vec2(2.0, 2.0), |ui| {
        egui::Modal::new(egui::Id::unique("first-start")).show(ui.ctx(), |ui| ui.label("the window"));
        pressed = pressed.or(ask(ui.ctx(), &question));
    });
    assert_eq!(pressed, None);
    assert_eq!(crate::confirm::answer(&ctx, &mut Some(false), "first-start"), None, "not the window under it");
    assert_eq!(crate::confirm::answer(&ctx, &mut Some(false), ASK_ID), Some(false), "Esc");
    assert_eq!(crate::confirm::answer(&ctx, &mut Some(true), ASK_ID), Some(true), "Enter");
}

/// Done, Skip and Esc close at once with nothing ticked; with a card ticked and not
/// downloaded the add-ons page asks first, and so does the welcome page. A tick whose download is
/// under way or failed, or on an add-on already here, does not ask (Piero, 22/11).
#[test]
fn closing_asks_with_ticks_not_downloaded() {
    let rows: Vec<_> = crate::component::addons().into_iter().map(|a| (a, Have::Missing, false)).collect();
    let Some(kind) = rows.first().map(|r| r.0.component.kind) else { return };
    let plan = pages(&[Page::Welcome, Page::Addons], &rows);
    let mut open = at_page(plan, 1, rows);
    let mut downloads = Downloads::default();
    assert!(open.leave(&downloads, How::Other), "nothing ticked");
    open.rows[0].2 = true;
    assert!(!open.leave(&downloads, How::Other) && open.asking(), "a card ticked, not downloaded");
    assert_eq!(open.waiting(&downloads), [kind]);
    open.page = 0;
    assert!(!open.leave(&downloads, How::Other) && open.asking(), "Skip on the welcome page asks too");
    assert_eq!(open.page, 0, "and its Back goes back there");
    open.page = 1;
    open.rows[0].1 = Have::Downloaded;
    assert!(open.leave(&downloads, How::Other), "already downloaded");
    open.rows[0].1 = Have::OnSystem("1".into());
    assert!(open.leave(&downloads, How::Other), "already on the system");
    open.rows[0].1 = Have::Missing;
    let download = std::sync::Arc::new(crate::component::Download::default());
    *downloads.slot(kind).unwrap() = Some(download.clone());
    assert!(open.leave(&downloads, How::Other), "its download is under way");
    *download.result.lock().unwrap() = Some(Ok(()));
    assert!(open.leave(&downloads, How::Other), "its download has arrived");
    *download.result.lock().unwrap() = Some(Err("x".into()));
    assert!(open.leave(&downloads, How::Other), "its download failed: the card stays ticked and Done closes (Piero, 22/11)");
}

/// Download is off while the ticked card downloads, and on again when its download failed
/// (Piero, 5/12: before, it stayed on until the add-ons had arrived).
#[test]
fn download_is_off_while_the_ticked_one_downloads() {
    let mut rows: Vec<_> = crate::component::addons().into_iter().map(|a| (a, Have::Missing, false)).collect();
    let Some(first) = rows.first_mut() else { return };
    first.2 = true;
    let kind = first.0.component.kind;
    let mut downloads = Downloads::default();
    assert!(download_on(&rows, &downloads), "ticked, not started");
    let d = std::sync::Arc::new(crate::component::Download::default());
    *downloads.slot(kind).expect("a slot for each add-on") = Some(d.clone());
    assert!(!download_on(&rows, &downloads), "off while it downloads");
    *d.result.lock().unwrap() = Some(Err("x".into()));
    assert!(download_on(&rows, &downloads), "on again after a failure");
    rows[0].1 = Have::Downloaded;
    assert!(!download_on(&rows, &downloads), "off once it is here");
}

/// Skip and Next on the first page; Back, Download and Skip or Done on the last, without Back
/// when it is the only one; Skip, Back and Next on one in the middle. One button is the main
/// one: Download once an add-on is ticked, otherwise the one that closes (SF, Piero 6/12: Skip
/// until Download has been pressed, Done after it or with nothing to download).
#[test]
fn buttons_of_each_page() {
    let (skip, done) = ("first-start-skip", "first-start-done");
    assert_eq!(named(&buttons((1, 2), false, false, skip)), [("skip", true, false), ("next", true, true)]);
    // The last page, for each case of Fable's table.
    assert_eq!(named(&buttons((2, 2), true, false, skip)), [("back", true, false), ("download", false, false), ("skip", true, true)], "nothing ticked");
    assert_eq!(named(&buttons((2, 2), true, true, skip)), [("back", true, false), ("download", true, true), ("skip", true, false)], "ticked, Download not pressed");
    assert_eq!(named(&buttons((2, 2), true, false, done)), [("back", true, false), ("download", false, false), ("done", true, true)], "downloading, arrived, or nothing to download");
    assert_eq!(named(&buttons((2, 2), true, true, done)), [("back", true, false), ("download", true, true), ("done", true, false)], "one failed: Download again");
    // The add-ons page alone (a new add-on of a later version): the same rule.
    assert_eq!(named(&buttons((1, 1), true, false, skip)), [("download", false, false), ("skip", true, true)]);
    assert_eq!(named(&buttons((1, 1), true, false, done)), [("download", false, false), ("done", true, true)]);
    // Three pages (Windows, the desktop icon in the middle): Skip, Back and Next there.
    assert_eq!(named(&buttons((1, 3), false, false, skip)), [("skip", true, false), ("next", true, true)]);
    assert_eq!(named(&buttons((2, 3), false, true, done)), [("skip", true, false), ("back", true, false), ("next", true, true)], "Skip on a page before the last, whatever the last says");
    assert_eq!(named(&buttons((3, 3), true, true, skip)), [("back", true, false), ("download", true, true), ("skip", true, false)]);
    // The add-ons page with the default app after it (Piero, 12/12): the four buttons of the
    // drawings; alone before it (who updates), no Back.
    assert_eq!(named(&buttons((3, 4), true, true, done)), [("skip", true, false), ("back", true, false), ("download", true, true), ("next", true, false)]);
    assert_eq!(named(&buttons((3, 4), true, false, done)), [("skip", true, false), ("back", true, false), ("download", false, false), ("next", true, true)], "nothing ticked, or downloading");
    assert_eq!(named(&buttons((1, 2), true, true, skip)), [("skip", true, false), ("download", true, true), ("next", true, false)]);
    // The default app, last: nothing to download there.
    assert_eq!(named(&buttons((4, 4), false, true, done)), [("back", true, false), ("done", true, true)]);
    for (at, ticked) in [((1, 2), false), ((2, 2), false), ((2, 2), true), ((1, 1), true), ((2, 3), false), ((3, 3), false)] {
        for (addons, close) in [(true, skip), (true, done), (false, skip), (false, done)] {
            assert_eq!(buttons(at, addons, ticked, close).iter().filter(|b| b.main).count(), 1);
        }
    }
}

/// SF (Piero, 6/12): the window remembers that Download, or Download and close, was pressed,
/// so the button is Done from then on, also once the download has emptied its place (the
/// video and CAD engines) and with the card still ticked after a failure; before it, Skip,
/// ticked or not; with nothing to download, Done.
#[test]
fn done_once_download_is_pressed() {
    let rows = || -> Vec<_> { crate::component::addons().into_iter().map(|a| (a, Have::Missing, false)).collect() };
    let Some(kind) = rows().first().map(|r| r.0.component.kind) else { return };
    let window = |rows: Vec<(Addon, Have, bool)>| {
        let plan = pages(&[Page::Welcome, Page::Addons], &rows);
        at_page(plan, 1, rows)
    };
    let mut open = window(rows());
    assert_eq!(open.close_text(), "first-start-skip", "nothing ticked");
    open.rows[0].2 = true;
    assert_eq!(open.close_text(), "first-start-skip", "ticked, Download not pressed");
    let started: Vec<_> = open.download(None).iter().map(|c| c.kind).collect();
    assert_eq!(started, [kind], "Download starts the ticked card");
    assert_eq!(open.close_text(), "first-start-done", "Download pressed, no download in its place any more");
    open.rows[0].1 = Have::Downloaded;
    assert_eq!(open.close_text(), "first-start-done", "arrived");
    open.rows[0].1 = Have::Missing;
    assert_eq!(open.close_text(), "first-start-done", "failed: the card stays ticked");
    // Download and close: the add-ons its question named.
    let mut open = window(rows());
    let started: Vec<_> = open.download(Some(&[kind])).iter().map(|c| c.kind).collect();
    assert_eq!((started, open.close_text()), (vec![kind], "first-start-done"));
    // Nothing to download: every card with the green mark.
    let mut here = rows();
    for r in &mut here {
        r.1 = Have::Downloaded;
    }
    assert_eq!(window(here).close_text(), "first-start-done");
}

/// Shift+Tab goes back through the pages of the first start, and the question on closing, as Tab
/// goes through them (`window_keys`).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn shift_tab_goes_back_through_the_pages() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("first_start_ui::tests::shift_tab_goes_back_through_the_pages") {
        return;
    }
    let mut h = Harness::new(&folder("first-start-tab", &["a.png"]));
    if crate::component::addons().is_empty() {
        return;
    }
    let rows = || crate::component::addons().into_iter().map(|a| (a, Have::Missing, true)).collect::<Vec<_>>();
    for page in [0, 1] {
        h.app.first_start = Some(at_page(pages(&[Page::Welcome, Page::Addons], &rows()), page, rows()));
        h.frame(Vec::new());
        h.frame(Vec::new());
        crate::window_keys::both_ways(&mut h, &format!("first start, page {}", page + 1), 3);
        assert_eq!(h.app.first_start.as_ref().map(|o| o.page), Some(page), "the page left");
    }
    h.key(egui::Key::Escape);
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(h.app.first_start.as_ref().is_some_and(Open::asking), "Esc with a card ticked asks");
    crate::window_keys::both_ways(&mut h, "first start, the question on closing", 3);
}

/// SF (Piero, 6/12): on the last page of the first start, with nothing ticked, the button is
/// Skip, highlighted: Enter closes the window and the first tip shows at once, as Done did.
/// Skip on the first page closes it too, without the tip (it comes the next day).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn skip_on_the_last_page_shows_the_tip() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("first_start_ui::tests::skip_on_the_last_page_shows_the_tip") {
        return;
    }
    // Known already, so the window of a start with an address (`first_start_later`) has had its turn
    // before the pages of the test: it waits for this, and came back once they were closed.
    let _ = crate::ffmpeg::system_version();
    let mut h = Harness::new(&folder("first-start-skip", &["a.png"]));
    if crate::component::addons().is_empty() {
        return;
    }
    h.keep_painted = true;
    h.app.i18n = crate::i18n::I18n::new("en");
    let open = |h: &mut Harness, page| {
        h.app.tip = None;
        h.app.settings.tips = true;
        h.app.settings.welcome_seen = false;
        h.app.settings.tips_day = None;
        h.app.settings.tip_next = 0;
        let rows: Vec<_> = crate::component::addons().into_iter().map(|a| (a, Have::Missing, false)).collect();
        let plan = pages(&[Page::Welcome, Page::Addons], &rows);
        h.app.first_start = Some(at_page(plan, page, rows));
        h.frame(Vec::new());
        h.frame(Vec::new());
    };
    open(&mut h, 1);
    assert!(h.visible("Skip") && !h.visible("Done"), "the last page says Skip before Download");
    h.key(egui::Key::Enter);
    assert!(h.app.first_start.is_none(), "Enter on Skip, highlighted, closes the window");
    assert!(h.app.tip.is_some(), "Skip on the last page shows the first tip at once");
    open(&mut h, 0);
    h.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
    h.key(egui::Key::Enter);
    assert!(h.app.first_start.is_none(), "Shift+Tab from Next goes to Skip, Enter presses it");
    assert!(h.app.tip.is_none(), "Skip on the first page: the tips start the next day");
}

/// #389: on Windows the add-ons page after the welcome page can offer four cards, more than
/// its room (in a window of 1200 × 835 points the list went 14 points past it and the first
/// card's name was cut): the list has a bar seen with the pointer away, and the wheel brings
/// the first card's name and the last card's line inside it, in both languages.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn every_card_can_be_reached() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("first_start_ui::tests::every_card_can_be_reached") {
        return;
    }
    let mut h = Harness::new(&folder("first-start-four", &["a.png"]));
    h.size = egui::vec2(1200.0, 835.0);
    h.keep_painted = true;
    let addons = crate::component::addons_with(Some(crate::component::MAGICK_WINDOWS));
    // And a fifth, the PDF engine (#396).
    assert_eq!(addons.len(), if cfg!(feature = "pdf") { 5 } else { 4 }, "the four add-ons of Windows");
    let (first, last) = (addons[0], addons[addons.len() - 1]);
    let wheel = |dy: f32| egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, dy), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
    for lang in ["en", "it"] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        let rows: Vec<_> = addons.iter().map(|a| (*a, Have::Missing, false)).collect();
        let plan = pages(&[Page::Welcome, Page::Addons], &rows);
        h.app.first_start = Some(at_page(plan, 1, rows));
        h.frame(vec![egui::Event::PointerMoved(egui::pos2(5.0, 5.0))]);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let i18n = &h.app.i18n;
        let (name, line) = (format!("{} {}", i18n.t(first.name), first.component.shown), i18n.t(last.about));
        // Where the list is: the clip of its cards' texts. Any card's: with five cards (the PDF
        // engine, #396) the list keeps the scroll of the language before,
        // which leaves the first card out.
        let names: Vec<String> = addons.iter().map(|a| format!("{} {}", i18n.t(a.name), a.component.shown)).collect();
        let list = h.painted.iter().zip(&h.painted_clip).find(|((t, _), _)| names.contains(t)).map(|(_, c)| *c).expect("no card is drawn");
        let bar = h.shapes.iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.fill.a() > 0 && r.rect.width() <= 12.0 && r.rect.height() >= 12.0 && list.expand(1.0).contains_rect(r.rect)));
        let over = list.center();
        h.frame(vec![egui::Event::PointerMoved(over)]);
        let mut seen = Vec::new();
        for (dy, text) in [(3000.0, &name), (-3000.0, &line)] {
            h.frame(vec![wheel(dy)]);
            // egui scrolls in steps over a few frames.
            for _ in 0..20 {
                h.frame(Vec::new());
            }
            seen.push(h.visible(text));
        }
        assert_eq!(seen, [true, true], "{lang}: the first card's name ({name:?}) at the top, the last card's line ({line:?}) at the bottom");
        assert!(bar, "{lang}: the cards go past the list's room and no scroll bar shows it");
        h.frame(vec![egui::Event::PointerMoved(egui::pos2(5.0, 5.0))]);
    }
}

/// IMN (6/12 night, with four cards on Windows): the add-ons page after the welcome page opened
/// already scrolled by about 13 points, the first card's name cut at the top. Reached as the
/// user does, Next on the welcome page, with no wheel: the list stands at its top, in the window
/// of every start (1200 × 800) and in the one of 6/12 (1200 × 835), with the cards of Linux,
/// the four of Windows on 6/12 and the five of Windows now, in both languages.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_cards_open_at_the_top() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("first_start_ui::tests::the_cards_open_at_the_top") {
        return;
    }
    let windows = crate::component::addons_with(Some(crate::component::MAGICK_WINDOWS));
    let windows_6_12: Vec<_> = windows.iter().copied().filter(|a| a.name != "addon-pdf").collect();
    let sets = [("linux", crate::component::addons()), ("windows-6-12", windows_6_12), ("windows", windows)];
    let wheel = |dy: f32| egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, dy), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
    let mut seen = Vec::new();
    let mut past = 0;
    for (set, addons) in &sets {
        for size in [egui::vec2(1200.0, 800.0), egui::vec2(1200.0, 835.0)] {
            for lang in ["en", "it"] {
                // A new program each time: a list keeps its scroll from one opening to the next.
                let mut h = Harness::new(&folder(&format!("first-start-top-{set}-{}-{lang}", size.y), &["a.png"]));
                h.size = size;
                h.keep_painted = true;
                h.app.i18n = crate::i18n::I18n::new(lang);
                let rows: Vec<_> = addons.iter().map(|a| (*a, Have::Missing, false)).collect();
                h.app.first_start = Some(at_page(pages(&[Page::Welcome, Page::Addons], &rows), 0, rows));
                h.frame(Vec::new());
                h.frame(Vec::new());
                // Enter presses Next, which has the keyboard on the welcome page.
                h.key(egui::Key::Enter);
                assert_eq!(h.app.first_start.as_ref().map(|o| o.page), Some(1), "{set} {lang}: Next goes to the add-ons");
                let i18n = crate::i18n::I18n::new(lang);
                let name = format!("{} {}", i18n.t(addons[0].name), addons[0].component.shown);
                let names: Vec<String> = addons.iter().map(|a| format!("{} {}", i18n.t(a.name), a.component.shown)).collect();
                let top = |h: &Harness| h.painted.iter().find(|(t, _)| *t == name).map(|(_, r)| r.top());
                // The first frame that draws the add-ons page.
                if !h.painted.iter().any(|(t, _)| names.contains(t)) {
                    h.frame(Vec::new());
                }
                let mut at = vec![top(&h)];
                for _ in 0..20 {
                    h.frame(Vec::new());
                }
                at.push(top(&h));
                let list = h.painted.iter().zip(&h.painted_clip).find(|((t, _), _)| names.contains(t)).map(|(_, c)| *c).expect("no card is drawn");
                let bar = h.shapes.iter().any(|s| matches!(s, egui::Shape::Rect(r) if r.fill.a() > 0 && r.rect.width() <= 12.0 && r.rect.height() >= 12.0 && list.expand(1.0).contains_rect(r.rect)));
                past += usize::from(bar);
                let whole = h.visible(&name);
                // The wheel up as far as it goes: the top of the list, where it should have opened.
                h.frame(vec![egui::Event::PointerMoved(list.center())]);
                h.frame(vec![wheel(3000.0)]);
                for _ in 0..20 {
                    h.frame(Vec::new());
                }
                // None: the name is not drawn at all (scrolled out of the list).
                let back = top(&h);
                let scrolled = [at[0], at[1]].map(|y| back.zip(y).map(|(b, y)| b - y));
                seen.push((format!("{set} {} {lang}", size.y), scrolled, whole, bar));
            }
        }
    }
    eprintln!("IMN: (case, points scrolled at opening [first frame, 20 frames later], first name whole, list past its room)");
    for s in &seen {
        eprintln!("IMN: {s:?}");
    }
    assert!(past > 0, "no case goes past the list's room: the test would pass for nothing");
    let wrong: Vec<_> = seen.iter().filter(|(_, scrolled, whole, _)| scrolled.iter().any(|d| d.is_none_or(|d| d.abs() > 0.5)) || !whole).collect();
    assert!(wrong.is_empty(), "the add-ons page opens scrolled: {wrong:?}");
}

/// #311: the question on closing opens on Download and close, which Enter presses. Tab goes
/// round to Back (the question closes, the window stays), Shift+Tab to Close without
/// downloading (the window closes, nothing downloaded); Esc is Back.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_question_presses_the_highlighted_button() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("first_start_ui::tests::the_question_presses_the_highlighted_button") {
        return;
    }
    let mut h = Harness::new(&folder("first-start-ask", &["a.png"]));
    let Some(kind) = crate::component::addons().first().map(|a| a.component.kind) else { return };
    // The add-ons page with the first card ticked, then Esc: the question opens over it.
    let ask = |h: &mut Harness| {
        h.frame(Vec::new());
        h.app.downloads = Downloads::default();
        let mut rows: Vec<_> = crate::component::addons().into_iter().map(|a| (a, Have::Missing, false)).collect();
        rows[0].2 = true;
        let plan = pages(&[Page::Welcome, Page::Addons], &rows);
        let open = at_page(plan, 1, rows);
        h.app.first_start = Some(open);
        h.frame(Vec::new());
        h.key(egui::Key::Escape);
        assert!(h.app.first_start.as_ref().is_some_and(Open::asking), "Esc with a card ticked asks");
        h.frame(Vec::new());
        h.frame(Vec::new());
    };
    let asking = |h: &Harness| h.app.first_start.as_ref().map(Open::asking);
    let grid = |a: &crate::App| (a.selected, a.cursor, a.up_selected, a.dir.clone(), a.viewing);
    let before = grid(&h.app);
    ask(&mut h);
    h.key(egui::Key::Tab);
    h.key(egui::Key::Enter);
    assert_eq!(asking(&h), Some(false), "Tab from Download and close goes to Back: the window stays");
    assert!(h.app.downloads.get(kind).is_none(), "Back downloaded");
    // The frames after the question, before the page's button has the keyboard again.
    for _ in 0..3 {
        h.key(egui::Key::ArrowRight);
        assert_eq!(grid(&h.app), before, "a key after Back reached the grid");
    }
    ask(&mut h);
    h.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
    h.key(egui::Key::Enter);
    assert_eq!(asking(&h), None, "Shift+Tab goes to Close without downloading: the window closes");
    assert!(h.app.downloads.get(kind).is_none(), "Close without downloading downloaded");
    ask(&mut h);
    h.key(egui::Key::Escape);
    assert_eq!(asking(&h), Some(false), "Esc is Back");
    ask(&mut h);
    h.key(egui::Key::Enter);
    assert!(h.app.downloads.get(kind).is_some(), "Enter on Download and close, highlighted, did not download");
}

/// #311: each page opens with its main button highlighted (Next, then Skip or Download), which
/// Enter and Space press, once even when the key is held down; the keys never reach the grid
/// under the window, also those of the grid (before, with nothing highlighted, Enter opened the
/// picture behind the window and the arrows moved the selection).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_pages_press_their_main_button() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("first_start_ui::tests::the_pages_press_their_main_button") {
        return;
    }
    let mut h = Harness::new(&folder("first-start-pages/inner", &["a.png", "b.png", "c.png"]));
    let rows: Vec<_> = crate::component::addons().into_iter().map(|a| (a, Have::Missing, false)).collect();
    let plan = pages(&[Page::Welcome, Page::Addons], &rows);
    h.app.first_start = Some(at_page(plan, 0, rows));
    h.frame(Vec::new());
    h.frame(Vec::new());
    let grid = |a: &crate::App| (a.selected, a.cursor, a.up_selected, a.marked.len(), a.dir.clone(), a.viewing, a.delete_restore.delete_confirm.is_some(), a.rename.is_some());
    let before = grid(&h.app);
    let page = |h: &Harness| h.app.first_start.as_ref().map(|o| o.page);
    // Enter held down on Next: one page on, not through the pages.
    let enter = |pressed, repeat| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat, modifiers: egui::Modifiers::NONE };
    h.frame(vec![enter(true, false)]);
    for _ in 0..4 {
        h.frame(vec![enter(true, true)]);
    }
    h.frame(vec![enter(false, false)]);
    h.frame(Vec::new());
    assert_eq!(page(&h), Some(1), "Enter on Next, highlighted when the window opens, shows the next page once");
    assert_eq!(grid(&h.app), before, "Enter reached the grid");
    let keys = [
        (egui::Key::ArrowDown, egui::Modifiers::NONE),
        (egui::Key::ArrowRight, egui::Modifiers::NONE),
        (egui::Key::End, egui::Modifiers::NONE),
        (egui::Key::Backspace, egui::Modifiers::NONE),
        (egui::Key::ArrowUp, egui::Modifiers::ALT),
        (egui::Key::A, egui::Modifiers::COMMAND),
        (egui::Key::Delete, egui::Modifiers::NONE),
        (egui::Key::F2, egui::Modifiers::NONE),
        (egui::Key::F5, egui::Modifiers::NONE),
    ];
    for (key, modifiers) in keys {
        h.key_with(key, modifiers);
        h.frame(Vec::new());
        assert_eq!(grid(&h.app), before, "{key:?} reached the grid");
    }
    assert_eq!(page(&h), Some(1), "a key of the grid turned the page");
    // The last page, nothing ticked: Skip highlighted, Space presses it.
    h.frame(Vec::new());
    // Tab from Skip, the last, goes round to the first card (egui gives it at the next frame),
    // Shift+Tab from there back to Skip.
    let focused = |h: &Harness| h.ctx.memory(egui::Memory::focused).and_then(|id| h.ctx.read_response(id)).map(|r| r.rect);
    let done = focused(&h);
    h.key_with(egui::Key::Tab, egui::Modifiers::NONE);
    h.frame(Vec::new());
    assert!(focused(&h).zip(done).is_some_and(|(card, done)| card.bottom() < done.top()), "Tab from Skip goes to the first card");
    h.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
    h.key(egui::Key::Space);
    h.frame(Vec::new());
    assert_eq!(page(&h), None, "Space on Skip closes the window");
    assert_eq!(grid(&h.app), before, "Space reached the grid");
    // The choices of the page stay where Tab reaches them: Shift+Tab from Next goes to Skip,
    // then to the last colours, Space takes them.
    h.app.tip = None;
    h.app.settings.theme = ThemeChoice::System;
    let rows: Vec<_> = crate::component::addons().into_iter().map(|a| (a, Have::Missing, false)).collect();
    let plan = pages(&[Page::Welcome, Page::Addons], &rows);
    h.app.first_start = Some(at_page(plan, 0, rows));
    h.frame(Vec::new());
    h.frame(Vec::new());
    h.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
    h.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
    h.frame(Vec::new());
    h.key(egui::Key::Space);
    h.frame(Vec::new());
    assert_eq!((h.app.settings.theme, page(&h)), (ThemeChoice::Dark, Some(0)), "Shift+Tab twice and Space from Next took the dark colours");
}

/// The window of three pages (Windows: the desktop icon in the middle, `buttons`).
fn three_pages(h: &mut crate::audit_family_1::Harness, desktop: Desktop) {
    let rows: Vec<_> = crate::component::addons().into_iter().map(|a| (a, Have::Missing, false)).collect();
    let plan = pages(&[Page::Welcome, Page::Desktop, Page::Addons], &rows);
    h.frame(Vec::new());
    h.app.first_start = Some(Open { desktop, ..at_page(plan, 1, rows) });
    h.frame(Vec::new());
    h.frame(Vec::new());
}

/// The window of four pages (Windows: the desktop icon after the welcome, the default app last),
/// on the default app page.
fn four_pages(h: &mut crate::audit_family_1::Harness) {
    let rows: Vec<_> = crate::component::addons().into_iter().map(|a| (a, Have::Missing, false)).collect();
    let plan = pages(&[Page::Welcome, Page::Desktop, Page::Addons, Page::Default], &rows);
    h.frame(Vec::new());
    h.app.first_start = Some(Open { desktop: Desktop::No, ..at_page(plan, 3, rows) });
    h.frame(Vec::new());
    h.frame(Vec::new());
}

/// #325: on the default app page, the last, Done is highlighted and Enter closes, the page waits
/// for nothing; Tab from Done reaches the button and Enter presses it (off Windows Settings cannot
/// open: the page stays and says so).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_default_app_page_by_the_keys() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::first_start_default::State;
    if own_folder("first_start_ui::tests::the_default_app_page_by_the_keys") {
        return;
    }
    let mut h = Harness::new(&folder("first-start-default", &["a.png"]));
    let page = |h: &Harness| h.app.first_start.as_ref().map(|o| o.page);
    let state = |h: &Harness| h.app.first_start.as_ref().map(|o| o.default.clone());
    four_pages(&mut h);
    h.key(egui::Key::Tab);
    h.frame(Vec::new());
    h.key(egui::Key::Enter);
    h.frame(Vec::new());
    assert_eq!(page(&h), Some(3), "the button keeps the page");
    assert!(matches!(state(&h), Some(State::Failed(_))), "Tab from Done reaches the button, Enter presses it: {:?}", state(&h));
    four_pages(&mut h);
    h.key(egui::Key::Enter);
    assert_eq!(page(&h), None, "Enter on Done closes without the button");
}

/// #311: a page shown anew gives the keyboard to its own main button, not to the button in
/// the same place on the page before: Back from the middle page, then Enter, is Next on the
/// first page (Skip is there, and closed the window). On the middle page waiting for its
/// answer Next is highlighted too, and Enter on it does not go on.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_page_shown_anew_highlights_its_main_button() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("first_start_ui::tests::a_page_shown_anew_highlights_its_main_button") {
        return;
    }
    let mut h = Harness::new(&folder("first-start-three", &["a.png"]));
    let page = |h: &Harness| h.app.first_start.as_ref().map(|o| o.page);
    three_pages(&mut h, Desktop::No);
    h.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
    h.key(egui::Key::Enter);
    assert_eq!(page(&h), Some(0), "Shift+Tab from Next goes to Back, Enter presses it");
    h.frame(Vec::new());
    h.key(egui::Key::Enter);
    assert_eq!(page(&h), Some(1), "Enter on the first page is Next, highlighted");
    // Waiting for Yes or No (D9, Piero, 24/11): Next highlighted all the same, Enter on it
    // stays on the page and answers nothing; Tab from Next goes round to Yes, then No.
    three_pages(&mut h, Desktop::Ask);
    let desktop = |h: &Harness| h.app.first_start.as_ref().map(|o| o.desktop.clone());
    h.key(egui::Key::Enter);
    h.frame(Vec::new());
    assert_eq!((page(&h), desktop(&h)), (Some(1), Some(Desktop::Ask)), "Enter on Next without an answer stays and answers nothing");
    assert!(h.app.first_start.as_ref().is_some_and(|o| o.reminded), "the page says to choose Yes or No");
    h.key(egui::Key::Tab);
    h.frame(Vec::new());
    h.key(egui::Key::Tab);
    h.key(egui::Key::Enter);
    assert_eq!((page(&h), desktop(&h)), (Some(1), Some(Desktop::No)), "Tab from Next reaches Yes, then No, which Enter chooses");
    // Once answered, Next has the keyboard again (Piero, 24/11, W1): Enter goes on.
    h.frame(Vec::new());
    h.key(egui::Key::Enter);
    assert_eq!(page(&h), Some(2), "after the answer Enter presses Next");
}

/// #311: Tab goes along the buttons as they are on screen, from the left: Shift+Tab from Next
/// (highlighted) is Back on the page in the middle, and the buttons stay at the right edge of
/// the window (before, drawn from the right, Shift+Tab left the buttons for the page's choices).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_along_the_buttons_from_the_left() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("first_start_ui::tests::tab_goes_along_the_buttons_from_the_left") {
        return;
    }
    let mut h = Harness::new(&folder("first-start-left", &["a.png"]));
    three_pages(&mut h, Desktop::No);
    // The window centred on its size of the frame before.
    h.frame(Vec::new());
    let window = h.ctx.memory(|m| m.area_rect(egui::Id::unique(PAGES_ID))).expect("the window of the pages");
    let next = h.ctx.memory(egui::Memory::focused).and_then(|id| h.ctx.read_response(id)).expect("Next highlighted").rect;
    assert!((window.right() - f32::from(SIDE) - next.right()).abs() < 2.0, "Next at the right edge: {next:?} in {window:?}");
    h.key_with(egui::Key::Tab, egui::Modifiers::SHIFT);
    h.key(egui::Key::Enter);
    assert_eq!(h.app.first_start.as_ref().map(|o| o.page), Some(0), "Shift+Tab from Next goes to Back, Enter presses it");
}

/// #311: with the guide open over the pages (F1) their keys stay the guide's, also once its
/// search field has let the keyboard go: Enter, Space and Tab do not turn the page.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_guide_over_the_pages_keeps_their_keys() {
    use crate::audit_family_1::{Harness, folder, own_folder};
    if own_folder("first_start_ui::tests::the_guide_over_the_pages_keeps_their_keys") {
        return;
    }
    let mut h = Harness::new(&folder("first-start-guide", &["a.png"]));
    three_pages(&mut h, Desktop::No);
    h.key(egui::Key::F1);
    h.frame(Vec::new());
    assert!(h.app.help.open, "F1 opens the guide over the pages");
    for key in [egui::Key::Enter, egui::Key::Enter, egui::Key::Space, egui::Key::Tab, egui::Key::Enter, egui::Key::Space] {
        h.key(key);
        h.frame(Vec::new());
        assert_eq!(h.app.first_start.as_ref().map(|o| o.page), Some(1), "{key:?} in the guide reached the pages under it");
    }
    assert!(h.app.help.open, "the guide stays open");
}
