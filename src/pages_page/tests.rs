use eframe::egui::{Key, Modifiers};

use super::*;
use crate::audit_family_1::{Harness, folder, guard, own_folder};
use crate::frames::pages::tests::tiff_pages;
use crate::transform::{Op as Turned, Turn};

/// A made-up TIFF of `n` pages, their greys 10, 20, 30….
fn scan(n: u8) -> Vec<u8> {
    tiff_pages(&(1..=n).map(|v| (300, 200, 10 * v)).collect::<Vec<_>>())
}

/// The app on the folder `dir` of `files`, listed.
fn on(dir: &str, files: &[(&str, Vec<u8>)]) -> Harness {
    let dir = folder(dir, &[]);
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let mut h = Harness::new(&dir);
    h.keep_painted = true;
    h.until(|a| a.files().len() == files.len(), "the files listed");
    h
}

/// `on` a file `scan.tif` of `n` pages, open in the viewer at the page `at`.
fn viewed(dir: &str, n: u8, at: usize) -> Harness {
    let mut h = on(dir, &[("scan.tif", scan(n))]);
    h.app.activate(0);
    h.until(|a| a.frames.has_pages(&a.files()[0].path) && a.page_now(0) == crate::frames_view::PageNow::Drawn, "the pages shown");
    let ctx = h.ctx.clone();
    h.app.go_to_page(&ctx, at);
    h
}

fn window(a: &App) -> &Window {
    a.page_choice.window.as_ref().expect("the window")
}

fn chosen(h: &Harness) -> Vec<usize> {
    window(&h.app).choice.pages(true)
}

/// The window of `op` on the item in front, its file read.
fn open(h: &mut Harness, op: Op) {
    let ctx = h.ctx.clone();
    h.app.run(&ctx, crate::actions::Act::Pages(op, None));
    h.until(|a| window(a).pages().is_some(), "the file in the window");
    // Laid out once it knows its pages, then drawn at its place.
    (0..3).for_each(|_| h.frame(Vec::new()));
}

/// The greys of the pages of the file `name` of the folder.
fn greys(dir: &str, name: &str) -> Vec<u8> {
    let bytes = std::fs::read(guard().join(dir).join(name)).unwrap();
    match Pages::new("made-up/", name, bytes.clone()) {
        Ok(p) => (0..p.len()).map(|n| p.decode(n, false).unwrap().pixels()[0].r()).collect(),
        Err(_) => vec![crate::decode::decode(&bytes, name).unwrap().pixels()[0].r()],
    }
}

fn click(h: &mut Harness, text: &str) {
    let at = h.painted.iter().rev().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text:?} not drawn: {:?}", h.painted)).1.center();
    h.click(at);
}

/// Extract from the viewer: the page shown chosen already, another added with a click on its box;
/// the new file beside, the viewer still on the original, the status bar with the new name.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn extract_from_the_viewer() {
    if own_folder("pages_page::tests::extract_from_the_viewer") {
        return;
    }
    let mut h = viewed("pages-extract", 5, 1);
    open(&mut h, Op::Extract);
    assert_eq!(chosen(&h), [1]);
    h.until(|a| window(a).pictures.len() == 5 && window(a).pictures.values().all(Result::is_ok), "the small pictures");
    h.frame(Vec::new());
    let third = h.app.i18n.t_args("pages-page", &[("n", "3")]);
    assert!(h.visible(&third) && h.large_pictures().len() > 1, "{:?}", h.painted);
    click(&mut h, &third);
    assert_eq!(chosen(&h), [1, 2]);
    h.blur();
    h.key(Key::Enter);
    h.until(|a| !a.page_choice.open(), "the pages extracted");
    let name = new_name(&h.app.i18n, "scan.tif", &[1, 2]);
    assert_eq!((greys("pages-extract", &name), greys("pages-extract", "scan.tif")), (vec![20, 30], vec![10, 20, 30, 40, 50]));
    assert!(h.app.status.status_note.as_ref().is_some_and(|n| n.contains(&name)), "{:?}", h.app.status.status_note);
    h.until(|a| a.files().len() == 2, "the new file listed");
    let shown = h.app.files()[h.app.viewing.expect("the viewer closed")].path.clone();
    assert!(shown.ends_with("scan.tif"), "the viewer left for {shown}");
}

/// Remove from the viewer: Enter opens the question, which says how many go and stay; Esc comes back to
/// the window; yes writes the file, the original in the trash, the viewer on the same page.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn remove_from_the_viewer() {
    if own_folder("pages_page::tests::remove_from_the_viewer") {
        return;
    }
    let mut h = viewed("pages-remove", 5, 3);
    h.app.settings.local_permanent = true;
    open(&mut h, Op::Remove);
    assert_eq!(chosen(&h), [3]);
    // The pages 1 and 2 instead of the one shown.
    h.app.page_choice.window.as_mut().unwrap().choice.click(3, false);
    h.app.page_choice.window.as_mut().unwrap().choice.click(0, false);
    h.app.page_choice.window.as_mut().unwrap().choice.click(1, true);
    h.key(Key::Enter);
    h.frame(Vec::new());
    h.frame(Vec::new());
    let text = remove_text(&h.app.i18n, "scan.tif", &[0, 1], 3, Deletion::Permanent);
    let said: String = h.painted.iter().map(|p| p.0.as_str()).collect::<Vec<_>>().join("\n");
    assert!(window(&h.app).asking && text.contains("2") && said.contains(&h.app.i18n.t_args("pages-remove-yes", &[("n", "2")])), "{said}");
    // The question itself on screen, wherever its lines wrap.
    let bare = |s: &str| s.split_whitespace().collect::<String>();
    for line in crate::save_dialogs::plain(&text).lines() {
        assert!(bare(&said).contains(&bare(line)), "{line:?} not in {said}");
    }
    h.key(Key::Escape);
    assert!(!window(&h.app).asking && greys("pages-remove", "scan.tif").len() == 5, "Esc on the question");
    h.frame(Vec::new());
    h.key(Key::Enter);
    h.frame(Vec::new());
    let yes = h.app.i18n.t_args("pages-remove-yes", &[("n", "2")]);
    h.frame(Vec::new());
    click(&mut h, &yes);
    assert!(!h.app.page_choice.open(), "yes did not close the window");
    // Never "Loading" in place of the page on screen, which stays.
    crate::frames_view::saved_tests::watch(&mut h, [300, 200], &crate::frames_view::saved_tests::read_again);
    assert_eq!(greys("pages-remove", "scan.tif"), [30, 40, 50]);
    // The page 4 is the second now.
    h.until(|a| a.page_count(&a.files()[0].path) == Some(3) && a.page_now(0) == crate::frames_view::PageNow::Drawn, "the new pages read");
    let path = h.app.files()[0].path.clone();
    h.until(|a| a.frame_shown(&path).is_some(), "the page held");
    assert_eq!((h.app.frame_at(&path), h.app.frame_shown(&path).unwrap().pixels()[0].r()), (Some(1), 40));
}

/// All the pages cannot be taken out, nor none; Extract takes them all.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn never_every_page() {
    if own_folder("pages_page::tests::never_every_page") {
        return;
    }
    let mut h = viewed("pages-all", 3, 0);
    open(&mut h, Op::Remove);
    let all = h.app.i18n.t("pages-all");
    click(&mut h, &all);
    assert_eq!((chosen(&h).len(), window(&h.app).off()), (3, Some("tiff-error-no-pages")));
    // Enter is Cancel then, the button highlighted: it never goes on.
    h.blur();
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(!h.app.page_choice.open() && h.app.saving.is_empty(), "Enter went on with every page");
    open(&mut h, Op::Remove);
    let none = h.app.i18n.t("pages-none");
    click(&mut h, &none);
    assert_eq!((chosen(&h).len(), window(&h.app).off()), (0, Some("pages-none-chosen")));
    h.key(Key::Escape);
    assert!(!h.app.page_choice.open() && h.app.viewing.is_some(), "Esc did not close the window alone");
    h.frame(Vec::new());
    open(&mut h, Op::Extract);
    click(&mut h, &all);
    assert_eq!(window(&h.app).off(), None);
}

/// From the grid: no page chosen, the file read for the window; the new file selected.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn extract_from_the_grid() {
    if own_folder("pages_page::tests::extract_from_the_grid") {
        return;
    }
    let mut h = on("pages-grid", &[("scan.tif", scan(4))]);
    (h.app.cursor, h.app.selected) = (true, 0);
    open(&mut h, Op::Extract);
    assert!(chosen(&h).is_empty() && window(&h.app).off() == Some("pages-none-chosen"));
    // A page clicked: Enter extracts it, no more on Cancel.
    let last = h.app.i18n.t_args("pages-page", &[("n", "4")]);
    click(&mut h, &last);
    assert_eq!(chosen(&h), [3]);
    h.key(Key::Enter);
    h.until(|a| !a.page_choice.open(), "the pages extracted");
    h.until(|a| a.files().len() == 2, "the new file listed");
    let name = new_name(&h.app.i18n, "scan.tif", &[3]);
    assert_eq!(greys("pages-grid", &name), [40]);
    h.until(|a| a.target().is_some_and(|p| p.ends_with(&name)), "the new file selected");
}

/// "Close EyeCanSee" while Extract writes: a file that failed by itself calls the close off, its
/// error in the window to be read, as after a Save as…; one stopped by it lets EyeCanSee close. The
/// file under way and its end are made up.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_extract_that_fails_calls_the_close_off() {
    if own_folder("pages_page::tests::an_extract_that_fails_calls_the_close_off") {
        return;
    }
    const CLOSE: egui::ViewportCommand = egui::ViewportCommand::Close;
    for (failed, id) in [(true, crate::fault::NAME_NOT_HERE), (false, crate::save_stop::STOPPED)] {
        let mut h = viewed(if failed { "pages-close-failed" } else { "pages-close-stopped" }, 3, 1);
        open(&mut h, Op::Extract);
        let (asked, stop) = ("made-up.tif".to_string(), Stop::default());
        h.app.ending.quit_jobs.saves.push(crate::quit_jobs::SaveAs { base: h.app.base.clone(), path: asked.clone(), phone: false, stop: stop.clone() });
        h.app.page_choice.writing = Some(Writing { asked: asked.clone(), base: h.app.base.clone(), stop: stop.clone() });
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "{id}: the ✕ during Extract did not ask");
        // The question on top of the window, then the button not highlighted: "Close EyeCanSee".
        (0..2).for_each(|_| h.frame(Vec::new()));
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert!(stop.raised() && !h.commands.contains(&CLOSE), "{id}: not stopped, or closed before the file ended");
        // The same path of another place is another file.
        h.app.tx.send(Msg::Saved("sftp://elsewhere.invalid/".into(), asked.clone(), Ok(asked.clone()))).unwrap();
        h.frame(Vec::new());
        assert!(h.app.page_choice.writing.is_some() && h.app.ending.quit_jobs.saves.len() == 1, "{id}: ended by the file of another place");
        h.app.tx.send(Msg::Saved(h.app.base.clone(), asked, Err((id, "made up".into())))).unwrap();
        let closed = (0..3).any(|_| {
            h.frame(Vec::new());
            h.commands.contains(&CLOSE)
        });
        assert_eq!(closed, !failed, "{id}: closed after a file that failed, or open after one stopped");
        if failed {
            assert!(window(&h.app).error.is_some(), "the error not in the window");
        }
    }
}

/// A turn not saved is asked about first; saved or dropped, the window opens.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_turn_not_saved_first() {
    if own_folder("pages_page::tests::a_turn_not_saved_first") {
        return;
    }
    let mut h = viewed("pages-turn", 3, 1);
    let ctx = h.ctx.clone();
    h.app.turn = Turn::default().then(Turned::Cw);
    h.app.run(&ctx, crate::actions::Act::Pages(Op::Extract, None));
    assert!(!h.app.page_choice.open() && matches!(h.app.after_turn, Some(After::Pages(Op::Extract))), "the turn dropped");
    let after = h.app.after_turn.take().unwrap();
    h.app.run_after(&ctx, after);
    assert!(h.app.page_choice.open() && h.app.turn.is_none());
    // While the file is being written the window waits: then it reads the new one.
    h.app.page_choice.close();
    let path = h.app.files()[0].path.clone();
    h.app.saving.begin(&h.app.base, path.clone());
    h.app.run(&ctx, crate::actions::Act::Pages(Op::Extract, None));
    (0..5).for_each(|_| h.frame(Vec::new()));
    assert!(matches!(window(&h.app).file, File::Wait), "read while it is written");
    h.app.saving.end(&h.app.base, &path);
    h.until(|a| window(a).pages().is_some(), "the file once saved");
    assert_eq!(chosen(&h), [1]);
}

/// The entries: on for a TIFF of several pages, off with why for one page, two files, another
/// kind; in the right-click menu only on a TIFF not known to have one page.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_entries_of_the_menus() {
    if own_folder("pages_page::tests::the_entries_of_the_menus") {
        return;
    }
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(8, 6).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let h = &mut on("pages-menus", &[("a.tif", scan(3)), ("b.tif", scan(1)), ("c.png", png)]);
    let paths: Vec<String> = h.app.files().iter().map(|f| f.path.clone()).collect();
    let why = |h: &Harness, p: &str| h.app.pages_off(Op::Remove, Some(p.to_string()));
    assert_eq!((why(h, &paths[0]), why(h, &paths[2])), (None, Some(h.app.i18n.t("pages-off-kind"))));
    h.until(|a| a.files().iter().take(2).all(|f| a.pages_known(f).is_some()), "the pages counted");
    assert_eq!(why(h, &paths[1]), Some(h.app.i18n.t("pages-off-one")));
    let offered = |h: &Harness, p: &str| {
        let items = h.app.item_menu(Some(p.to_string()), None);
        pages_jobs::MENU.iter().filter(|(_, label)| items.iter().flatten().any(|i| i.0 == h.app.i18n.t(label))).count()
    };
    assert_eq!([0, 1, 2].map(|i| offered(h, &paths[i])), [2, 0, 0]);
    h.key_with(Key::A, Modifiers::COMMAND);
    h.frame(Vec::new());
    assert_eq!(h.app.pages_off(Op::Extract, None), Some(h.app.i18n.t("pages-off-choose")));
}

/// Two hundred pages: only those on screen are made small, and those far away are let go.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn small_pictures_of_the_pages_on_screen() {
    if own_folder("pages_page::tests::small_pictures_of_the_pages_on_screen") {
        return;
    }
    let mut h = on("pages-many", &[("scan.tif", tiff_pages(&[(60, 40, 77); 200]))]);
    (h.app.cursor, h.app.selected) = (true, 0);
    open(&mut h, Op::Extract);
    h.until(|a| window(a).pictures.contains_key(&0) && window(a).small.wanted.lock().unwrap().is_empty(), "the first pages");
    assert!(window(&h.app).pictures.len() < 40, "{} made", window(&h.app).pictures.len());
    // To the end with the wheel.
    let wheel = || eframe::egui::Event::MouseWheel { unit: eframe::egui::MouseWheelUnit::Point, delta: eframe::egui::vec2(0.0, -100_000.0), phase: eframe::egui::TouchPhase::Move, source: eframe::egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE };
    h.frame(vec![eframe::egui::Event::PointerMoved(eframe::egui::pos2(640.0, 380.0))]);
    h.frame(vec![wheel()]);
    h.until(|a| window(a).pictures.contains_key(&199), "the last page");
    assert!(!window(&h.app).pictures.contains_key(&0), "the first pages kept");
    let last = h.app.i18n.t_args("pages-page", &[("n", "200")]);
    h.frame(Vec::new());
    assert!(h.visible(&last), "the last page not on screen");
}

/// As tall as what is in it (Piero, 23/12, P196): opened tall while the file is read, the window
/// stayed so with a few pages, the buttons in the middle of the empty room.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn as_tall_as_its_pages() {
    if own_folder("pages_page::tests::as_tall_as_its_pages") {
        return;
    }
    let mut h = on("pages-tall", &[("few.tif", scan(5)), ("many.tif", scan(20))]);
    let mut tall = Vec::new();
    // The one of many pages between the two of a few: its height is not kept either.
    for file in [0, 1, 0] {
        (h.app.cursor, h.app.selected) = (true, file);
        open(&mut h, Op::Extract);
        let bottom = |text: &str| h.painted.iter().rev().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text:?} not drawn")).1;
        let (hint, cancel) = (bottom(&h.app.i18n.t("pages-shift-hint")), bottom(&h.app.i18n.t("delete-no")));
        let window = h.ctx.memory(|m| m.area_rect(eframe::egui::Id::unique(ID))).expect("the window drawn");
        assert!(cancel.top() - hint.bottom() < 40.0, "file {file}: {} points over the buttons", cancel.top() - hint.bottom());
        assert!(window.bottom() - cancel.bottom() < 40.0, "file {file}: {} points under the buttons", window.bottom() - cancel.bottom());
        tall.push(window.height());
        h.app.page_choice.window = None;
        h.frame(Vec::new());
    }
    assert!(tall[0] == tall[2] && tall[0] < tall[1], "{tall:?}");
}

/// Page 1 taken out from the grid of a TIFF closed on page 3: the number on the thumbnail, and in
/// the panel the details of that same page, the second now. Extract changes neither.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_thumbnail_and_the_panel_after_remove() {
    if own_folder("pages_page::tests::the_thumbnail_and_the_panel_after_remove") {
        return;
    }
    let bytes = crate::batch::pages::tests::tiff(&[(400, 10), (600, 20), (800, 30), (700, 40)]);
    let mut h = on("pages-after", &[("scan.tif", bytes)]);
    // The page the panel is of, how many there are, and its made-up camera.
    let panel = |a: &App| match &a.meta {
        Some((_, Ok(Some(m)))) => m.page().zip(m.fields.iter().find(|f| f.1 == "meta-model").map(|f| f.2.clone())),
        _ => None,
    };
    let mark = |h: &Harness, n: &str| h.painted.iter().any(|(t, _)| t.trim() == n);
    h.app.activate(0);
    h.until(|a| a.frames.has_pages(&a.files()[0].path) && a.zoom_of == Some(0), "the pages read");
    h.frame(Vec::new());
    h.key(Key::PageDown);
    h.key(Key::PageDown);
    h.key(Key::Escape);
    h.until(|a| a.viewing.is_none() && panel(a) == Some(((2, 4), "Camera 30".into())), "the details of page 3");
    open(&mut h, Op::Remove);
    assert!(chosen(&h).is_empty(), "from the grid a page is chosen");
    h.app.page_choice.window.as_mut().unwrap().choice.click(0, false);
    h.key(Key::Enter);
    (0..3).for_each(|_| h.frame(Vec::new()));
    let yes = h.app.i18n.t_args("pages-remove-yes", &[("n", "1")]);
    click(&mut h, &yes);
    h.until(|a| a.saving.is_empty(), "written");
    h.until(|a| a.files().first().and_then(|f| a.pages_known(f)) == Some(3), "the pages counted again");
    h.until(|a| panel(a) == Some(((1, 3), "Camera 30".into())), "the details of the same page");
    h.until(|a| a.thumbs.contains_key(&0), "the thumbnail");
    h.frame(Vec::new());
    assert!(mark(&h, "3") && !mark(&h, "4"), "{:?}", h.painted);
}

/// Of two pages one is left: a picture as any other, in the viewer and for the menus.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_page_left() {
    if own_folder("pages_page::tests::one_page_left") {
        return;
    }
    let mut h = viewed("pages-one-left", 2, 1);
    open(&mut h, Op::Remove);
    h.key(Key::Enter);
    (0..3).for_each(|_| h.frame(Vec::new()));
    let yes = h.app.i18n.t_args("pages-remove-yes", &[("n", "1")]);
    click(&mut h, &yes);
    h.until(|a| a.saving.is_empty() && a.page_count(&a.files()[0].path) == Some(1) && matches!(a.full.get(&0), Some(Ok(_))), "the page left read");
    h.frame(Vec::new());
    let path = h.app.files()[0].path.clone();
    assert_eq!((h.app.page_on_screen(&path), h.app.held_now(0).is_some(), h.app.pages_off(Op::Remove, None)), (0, false, Some(h.app.i18n.t("pages-off-one"))));
    assert!(!h.large_pictures().is_empty());
}

/// CTRLAL: Shift + click on a page chooses up to there, and Shift + Space on its box too: by Shift as
/// it was then, not as it is when a slow frame ends.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn shift_click_in_a_slow_frame() {
    use eframe::egui::{Event, PointerButton};
    if own_folder("pages_page::tests::shift_click_in_a_slow_frame") {
        return;
    }
    let mut h = viewed("pages-slow", 5, 0);
    open(&mut h, Op::Extract);
    let fourth = h.app.i18n.t_args("pages-page", &[("n", "4")]);
    let at = h.painted.iter().rev().find(|(t, _)| *t == fourth).expect("the fourth page not drawn").1.center();
    let (none, shift) = (Modifiers::NONE, Modifiers::SHIFT);
    let mut wrong = Vec::new();
    let button = |pressed, modifiers| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers };
    let space = |pressed, modifiers| Event::Key { key: Key::Space, physical_key: None, pressed, repeat: false, modifiers };
    for (what, by_key) in [("click", false), ("Space", true)] {
        for (m, after, wanted) in [(shift, none, vec![0, 1, 2, 3]), (none, shift, vec![0, 3])] {
            for apart in [true, false] {
                let choice = &mut h.app.page_choice.window.as_mut().unwrap().choice;
                choice.all(false);
                choice.click(0, false);
                h.frame(vec![Event::PointerMoved(at)]);
                let pressed = if by_key { [space(true, m), space(false, m)] } else { [button(true, m), button(false, m)] };
                let events: Vec<Event> = [vec![Event::ModifiersChanged(m)], pressed.to_vec(), vec![Event::ModifiersChanged(after)]].concat();
                match apart {
                    true => events.into_iter().for_each(|e| h.frame(vec![e])),
                    false => h.frame(events),
                }
                h.frame(vec![Event::ModifiersChanged(none)]);
                let got = chosen(&h);
                if got != wanted {
                    wrong.push(format!("{what}, held {m:?}, after it {after:?}, a frame for each event {apart}: {got:?}, not {wanted:?}"));
                }
            }
        }
        // The click left the pointer on the box; the keyboard goes there for Space. In the layer of the
        // window: the picture of the viewer is under it, and egui gives its layers in no order.
        let layer = eframe::egui::LayerId::new(eframe::egui::Order::Foreground, eframe::egui::Id::unique(ID));
        let id = h.ctx.viewport(|v| v.prev_pass.widgets.get_layer(layer).filter(|w| w.sense.is_focusable() && w.sense.senses_click() && w.rect.contains(at)).last().map(|w| w.id)).expect("no box under the pointer");
        h.ctx.memory_mut(|m| m.request_focus(id));
        h.frame(Vec::new());
        assert!(h.ctx.memory(|m| m.has_focus(id)), "the box did not keep the keyboard");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The file is being saved already when Remove is answered yes: nothing is written, it is told, and
/// the window stays, to go on once that save ended.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn one_save_of_a_file_at_a_time() {
    if own_folder("pages_page::tests::one_save_of_a_file_at_a_time") {
        return;
    }
    let mut h = viewed("pages-held", 3, 1);
    let (base, path) = (h.app.base.clone(), h.app.files()[0].path.clone());
    let yes = h.app.i18n.t_args("pages-remove-yes", &[("n", "1")]);
    let answer = |h: &mut Harness| {
        h.key(Key::Enter);
        (0..3).for_each(|_| h.frame(Vec::new()));
        assert!(window(&h.app).asking, "no question");
        click(h, &yes);
    };
    open(&mut h, Op::Remove);
    h.app.saving.begin(&base, path.clone());
    answer(&mut h);
    assert!(h.app.page_choice.open() && !window(&h.app).asking && h.app.notice.take().is_some(), "not told, or the window closed");
    (0..3).for_each(|_| h.frame(Vec::new()));
    assert!(h.app.saving.len() == 1 && greys("pages-held", "scan.tif") == [10, 20, 30], "written under the other save");
    h.app.saving.end(&base, &path);
    answer(&mut h);
    assert!(!h.app.page_choice.open(), "yes did not close the window");
    h.until(|a| a.saving.is_empty(), "the page removed");
    assert_eq!(greys("pages-held", "scan.tif"), [10, 30]);
}

/// "Close anyway" while a page is taken out: the document is there, whole, when opened again.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn closed_anyway_the_document_is_there() {
    use crate::audit_family_1::{own_folder_phases, phase};
    use crate::save_dialogs::closing_tests::{left_half_written, opened_again};
    if own_folder_phases("pages_page::tests::closed_anyway_the_document_is_there", &[], &["close", "open"]) {
        return;
    }
    let file = guard().join("pages-anyway").join("scan.tif");
    if phase() == "open" {
        assert!(opened_again(&file) == scan(3), "not the document of before");
        return;
    }
    let mut h = viewed("pages-anyway", 3, 1);
    h.app.settings.local_permanent = true;
    let write = crate::replace::seen::meanwhile::held(&h.app.files()[0].path);
    open(&mut h, Op::Remove);
    h.key(Key::Enter);
    (0..3).for_each(|_| h.frame(Vec::new()));
    let yes = h.app.i18n.t_args("pages-remove-yes", &[("n", "1")]);
    click(&mut h, &yes);
    h.until(|_| write.begun(), "the document being written");
    left_half_written(h, write, &file);
}
