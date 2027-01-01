//! The pages of a TIFF in the viewer (#439): long scans, pages that cannot be read, files cut
//! short, another page with a turn not saved.

use eframe::egui::{self, Key};

use super::app_tests::{moving, scan, shown, viewed};
use super::PageNow;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::frames::Sequence;
use crate::frames::pages::tests::{spoil, tiff_pages};
use crate::save_dialogs::After;
use crate::transform::{Op, Turn};

/// The grey of the page shown, once it is drawn.
fn grey(h: &mut Harness) -> u8 {
    h.until(|a| a.viewing.is_some_and(|i| a.page_now(i) == PageNow::Drawn), "the page drawn");
    let path = h.app.files()[h.app.viewing.unwrap()].path.clone();
    h.until(|a| a.frame_shown(&path).is_some(), "the page held");
    h.app.frame_shown(&path).unwrap().pixels()[0].r()
}

/// The pages of the file open, once they came.
fn pages(h: &mut Harness) -> std::sync::Arc<Sequence> {
    h.until(|a| a.frames.read.len() == 1 && a.frames.shown.is_some(), "the pages of the file");
    h.app.frames.read.values().next().unwrap().clone()
}

/// #439: a scan of 1200 pages opened with its first page only, "Too large to turn the pages here".
/// Now every page is there, each its own.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_long_scan_has_all_its_pages() {
    if own_folder("frames_view::page_tests::a_long_scan_has_all_its_pages") {
        return;
    }
    let of = |n: usize| (n % 251) as u8;
    let mut h = viewed("long-scan", "a.tif", &tiff_pages(&(0..1200).map(|n| (200, 160, of(n))).collect::<Vec<_>>()));
    let ctx = h.ctx.clone();
    pages(&mut h);
    assert_eq!(grey(&mut h), of(0));
    h.key(Key::PageDown);
    assert_eq!((shown(&h), grey(&mut h)), (Some(1), of(1)));
    h.app.go_to_page(&ctx, 1100);
    assert_eq!((shown(&h), grey(&mut h)), (Some(1100), of(1100)));
    h.key(Key::PageUp);
    assert_eq!(grey(&mut h), of(1099));
    h.frame(Vec::new());
    assert!(h.visible(&h.app.i18n.t_args("frames-page", &[("n", "1100"), ("total", "1200")])), "the page in the bar");
}

/// While a page is read the viewer says so: never the page before under the new number. The thread
/// that reads them is held here by the test.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_page_being_read_is_waited_for() {
    if own_folder("frames_view::page_tests::a_page_being_read_is_waited_for") {
        return;
    }
    let mut h = viewed("page-wait", "a.tif", &tiff_pages(&(0..40).map(|n| (400, 300, 5 * n)).collect::<Vec<_>>()));
    let ctx = h.ctx.clone();
    let seq = pages(&mut h);
    let Sequence::Pages(p) = &*seq else { panic!("not pages") };
    assert_eq!(grey(&mut h), 0);
    // Each frame the viewer asks for those near the first again.
    let near = |_: &crate::App| {
        p.show(20);
        p.start()
    };
    h.until(near, "the thread of the pages near the first at rest");
    h.app.go_to_page(&ctx, 20);
    for _ in 0..3 {
        h.frame(Vec::new());
        assert_eq!(h.app.page_now(0), PageNow::Waiting);
        assert!(h.large_pictures().is_empty() && h.visible(&h.app.i18n.t("loading-file")), "another page drawn as page 21: {:?}", h.large_pictures());
        assert!(h.visible(&h.app.i18n.t_args("frames-page", &[("n", "21"), ("total", "40")])), "no bar while it is read");
    }
    p.read_near(|| true, || {});
    h.frame(Vec::new());
    assert!(h.app.page_now(0) == PageNow::Drawn && h.large_pictures().len() == 1);
    assert_eq!(grey(&mut h), 100);
}

/// A page that cannot be read says so in its place, not in the bar of the errors, and the keys go
/// on to the others; the first one too, which left the whole file closed.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_page_that_cannot_be_read_leaves_the_others() {
    if own_folder("frames_view::page_tests::a_page_that_cannot_be_read_leaves_the_others") {
        return;
    }
    let dir = folder("page-broken", &[]);
    let mut bytes = tiff_pages(&[(400, 300, 10), (400, 300, 60), (400, 300, 110), (400, 300, 160)]);
    spoil(&mut bytes, 0);
    spoil(&mut bytes, 2);
    std::fs::write(dir.join("a.tif"), bytes).unwrap();
    let mut h = Harness::new(&dir);
    h.keep_painted = true;
    h.app.activate(0);
    let broken = |n: &str, h: &Harness| h.visible(&h.app.i18n.t_args("frames-page-broken", &[("n", n)]));
    for (at, want) in [(0, None), (1, Some(60)), (2, None), (3, Some(160))] {
        h.until(|a| a.frames.shown.as_ref().is_some_and(|s| s.at == at) && a.page_now(0) != PageNow::Waiting && !a.full.is_empty(), "the page read");
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert_eq!(matches!(h.app.page_now(0), PageNow::Broken(_)), want.is_none(), "page {}", at + 1);
        assert_eq!((broken(&(at + 1).to_string(), &h), h.large_pictures().len()), (want.is_none(), usize::from(want.is_some())), "page {}", at + 1);
        assert_eq!(h.app.viewer_error(), None);
        if let Some(want) = want {
            assert_eq!(grey(&mut h), want);
        }
        if at < 3 {
            h.key(Key::PageDown);
        }
    }
    // Back over the broken one.
    h.key(Key::PageUp);
    h.frame(Vec::new());
    assert!(broken("3", &h) && h.large_pictures().is_empty());
}

/// A file cut short: the pages that are there, and the bar says it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_file_cut_short_says_so() {
    if own_folder("frames_view::page_tests::a_file_cut_short_says_so") {
        return;
    }
    let mut bytes = tiff_pages(&[(400, 300, 10), (400, 300, 60), (400, 300, 110)]);
    let last = crate::tiff_file::pages(&mut std::io::Cursor::new(&bytes)).unwrap().list[2].at as usize;
    bytes.truncate(last + 4);
    let mut h = viewed("page-cut", "a.tif", &bytes);
    pages(&mut h);
    h.key(Key::PageDown);
    assert_eq!(grey(&mut h), 60);
    h.frame(Vec::new());
    h.frame(Vec::new());
    assert!(h.visible(&h.app.i18n.t_args("frames-page", &[("n", "2"), ("total", "2")])));
    assert!(h.visible(&h.app.i18n.t("frames-pages-cut")), "nothing says that pages are missing");
}

/// A neighbour with a large file is not held with all its pages until it is shown; a file left on
/// its third page starts again from the first, whose picture is drawn, not the third's.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn files_beside_and_back() {
    if own_folder("frames_view::page_tests::files_beside_and_back") {
        return;
    }
    let dir = folder("pages-beside", &[]);
    std::fs::write(dir.join("a.tif"), tiff_pages(&[(400, 300, 10), (400, 300, 60), (400, 300, 110)])).unwrap();
    std::fs::write(dir.join("b.tif"), tiff_pages(&[(2600, 2600, 30), (2600, 2600, 80)])).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2, "the files listed");
    let (a, b) = (h.app.files()[0].path.clone(), h.app.files()[1].path.clone());
    h.app.activate(0);
    h.until(|app| app.full.len() == 2 && app.frames.read.contains_key(&a), "both read");
    assert!(!h.app.frames.read.contains_key(&b), "the pages of 40 MB held for a neighbour");
    h.key(Key::PageDown);
    h.key(Key::PageDown);
    assert_eq!((shown(&h), grey(&mut h)), (Some(2), 110));
    // Past the last page: the next file, with its pages.
    h.key(Key::PageDown);
    assert_eq!(h.app.viewing, Some(1));
    h.until(|app| app.frames.read.contains_key(&b), "the pages of the large file, now shown");
    h.frame(Vec::new());
    h.key(Key::PageDown);
    assert_eq!((shown(&h), grey(&mut h)), (Some(1), 80));
    h.key(Key::ArrowLeft);
    assert_eq!(h.app.viewing, Some(0));
    h.frame(Vec::new());
    assert!(!h.app.frames.read.contains_key(&b), "still held");
    assert!(shown(&h) == Some(0) && (h.app.page_now(0) == PageNow::Waiting || h.app.frames.drawn.get(&a).is_none_or(|n| *n == 0)));
    assert_eq!(grey(&mut h), 10);
    assert_eq!(h.app.frames.drawn.get(&a), Some(&0), "the third page drawn as the first");
}

/// #439: with a turn not saved another page asks first, from the keys, the bar and, where the wheel
/// changes image, the wheel (another file); Don't save goes there without the turn. An animation
/// plays on, nothing asked.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn another_page_asks_about_the_turn() {
    if own_folder("frames_view::page_tests::another_page_asks_about_the_turn") {
        return;
    }
    let mut h = viewed("page-turned", "a.tif", &scan());
    let ctx = h.ctx.clone();
    pages(&mut h);
    let turned = Turn::default().then(Op::Cw);
    h.app.turn = turned;
    h.key(Key::PageDown);
    assert!(shown(&h) == Some(0) && matches!(h.app.after_turn, Some(After::Page(1))), "Page Down dropped or carried the turn");
    // Esc: back to the page, still turned.
    h.frame(Vec::new());
    h.key(Key::Escape);
    assert!(h.app.after_turn.is_none() && h.app.turn == turned && shown(&h) == Some(0));
    // The arrow of the bar.
    h.frame(Vec::new());
    h.frame(Vec::new());
    let text = h.app.i18n.t_args("frames-page", &[("n", "1"), ("total", "3")]);
    // The status bar under it says the same.
    let bar = h.painted.iter().filter(|(t, _)| *t == text).map(|p| p.1).min_by(|a, b| a.top().total_cmp(&b.top())).expect("the bar");
    let next = egui::pos2(bar.right() + 20.0, bar.center().y);
    h.click(next);
    assert!(matches!(h.app.after_turn, Some(After::Page(1))), "the bar's arrow: {:?}, page {:?}", h.app.after_turn, shown(&h));
    let after = h.app.after_turn.take().unwrap();
    h.app.run_after(&ctx, after);
    assert!(shown(&h) == Some(1) && h.app.turn.is_none(), "Don't save");
    h.key_with(Key::Z, egui::Modifiers::COMMAND);
    assert!(h.app.turn.is_none(), "Ctrl+Z turned this page as the one before");
    // The wheel, set to change image.
    h.app.settings.wheel_zoom = false;
    h.app.turn = turned;
    let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, -1.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE };
    h.frame(vec![egui::Event::PointerMoved(egui::pos2(640.0, 400.0))]);
    h.frame(vec![wheel]);
    assert!(h.app.after_turn.is_some() && h.app.turn == turned && shown(&h) == Some(1), "the wheel: {:?}", h.app.after_turn);

    let mut h = viewed("moving-turned", "a.gif", &moving());
    h.until(|a| a.frames.shown.as_ref().is_some_and(|s| s.at == 1), "the second frame");
    h.app.turn = turned;
    h.until(|a| a.frames.shown.as_ref().is_some_and(|s| s.at == 2), "the third frame");
    h.key(Key::Space);
    assert!(h.app.after_turn.is_none() && h.app.turn == turned, "an animation asked");
}

/// A picture held for a page saved (`held`) stays until that page of the new file is read, not the
/// first; another page meanwhile does not show it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_page_saved_stays_drawn_until_read() {
    if own_folder("frames_view::page_tests::the_page_saved_stays_drawn_until_read") {
        return;
    }
    let bytes = tiff_pages(&[(400, 300, 10), (400, 300, 60), (400, 300, 110)]);
    let mut h = viewed("page-held", "a.tif", &bytes);
    let ctx = h.ctx.clone();
    pages(&mut h);
    h.key(Key::PageDown);
    assert_eq!(grey(&mut h), 60);
    let path = h.app.files()[0].path.clone();
    let turned = Turn::default().then(Op::Cw);
    let made = crate::tiff_file::rewrite::turn(&bytes, turned, Some(1)).unwrap();
    std::fs::write(folder("page-held", &[]).join("a.tif"), made).unwrap();
    h.app.held = crate::held::shown(&h.app.full, h.app.viewing, &path, turned);
    h.app.on_replaced(&ctx, &h.app.base.clone(), path.clone(), Ok(()));
    let wait = crate::test_wait::Wait::new();
    while h.app.frame_shown(&path).is_none() || h.app.held.is_some() {
        h.frame(Vec::new());
        let drawn = h.large_pictures();
        assert!(drawn.len() == 1 && !drawn[0].1, "not the page turned: {drawn:?}");
        wait.check(|| "the page of the new file".into());
    }
    assert_eq!(h.app.frame_shown(&path).unwrap().resolution(), [300, 400]);
    h.app.held = crate::held::shown(&h.app.full, h.app.viewing, &path, turned);
    h.app.turn_to_page(&ctx, 2);
    assert!(h.app.held.is_none(), "the page before drawn as this one");
}

/// The file written again by another program with fewer pages, the viewer on one it has no more: the
/// last there is, with no turn of the one that was there; with one page left, a picture as any
/// other. It stayed on "Loading", "Page 7 / 3".
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn written_from_outside_with_fewer_pages() {
    if own_folder("frames_view::page_tests::written_from_outside_with_fewer_pages") {
        return;
    }
    let scan = |w: u32, n: u8| tiff_pages(&(1..=n).map(|v| (w, 300, 10 * v)).collect::<Vec<_>>());
    let mut h = viewed("page-outside", "a.tif", &scan(400, 7));
    let ctx = h.ctx.clone();
    pages(&mut h);
    h.app.go_to_page(&ctx, 6);
    assert_eq!(grey(&mut h), 70);
    let (file, path) = (folder("page-outside", &[]).join("a.tif"), h.app.files()[0].path.clone());
    // Drawn with the width of the new file.
    let written = |h: &mut Harness, w, n: u8| {
        std::fs::write(&file, scan(w, n)).unwrap();
        h.app.relist(crate::source::parent(&path));
        let drawn = |a: &crate::App| a.full.get(&0).and_then(|p| p.as_ref().ok()).is_some_and(|p| crate::paint::turned_size(p, Turn::default()).x == w as f32);
        h.until(|a| a.page_count(&path) == Some(n.into()) && drawn(a) && a.page_now(0) == PageNow::Drawn, "the page of the new file drawn");
        h.frame(Vec::new());
    };
    // As many pages: the same one, as it is now; the first too.
    h.app.go_to_page(&ctx, 0);
    written(&mut h, 410, 7);
    assert_eq!((shown(&h), grey(&mut h)), (Some(0), 10));
    h.app.go_to_page(&ctx, 6);
    assert_eq!(grey(&mut h), 70);
    written(&mut h, 420, 7);
    assert_eq!((shown(&h), grey(&mut h)), (Some(6), 70));
    h.app.turn = Turn::default().then(Op::Cw);
    written(&mut h, 440, 3);
    assert_eq!((shown(&h), grey(&mut h)), (Some(2), 30));
    assert!(h.app.turn.is_none(), "the turn of the page 7 on the page 3");
    assert!(h.app.held_now(0).is_none() && h.app.held.is_none(), "the picture of before held for ever");
    h.frame(Vec::new());
    assert!(h.visible(&h.app.i18n.t_args("frames-page", &[("n", "3"), ("total", "3")])), "{:?}", h.painted);
    written(&mut h, 460, 1);
    h.frame(Vec::new());
    assert!(shown(&h).is_none() && h.app.page_now(0) == PageNow::Drawn, "still on the pages of before");
    let bar = |total: &str| h.app.i18n.t_args("frames-page", &[("n", total), ("total", total)]);
    assert!(!h.visible(&bar("3")) && !h.visible(&bar("1")), "{:?}", h.painted);
}

/// Save of a turn on a file that another program wrote meanwhile, its pages in other places: nothing
/// is turned but the page on screen.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_turn_is_never_of_another_page() {
    if own_folder("frames_view::page_tests::a_turn_is_never_of_another_page") {
        return;
    }
    let before = tiff_pages(&[(400, 300, 10), (400, 300, 60), (400, 300, 110)]);
    let mut h = viewed("page-other-turn", "a.tif", &before);
    pages(&mut h);
    h.key(Key::PageDown);
    assert_eq!(grey(&mut h), 60);
    let loader = h.app.loader.as_ref().unwrap();
    let (path, turn) = (h.app.files()[0].path.clone(), Turn::default().then(Op::Cw));
    let seen = h.app.frames.read.get(&path).cloned();
    let file = folder("page-other-turn", &[]).join("a.tif");
    let write = |pages: &[usize]| std::fs::write(&file, crate::tiff_file::rewrite::keep(&before, pages).unwrap()).unwrap();
    // The page is taken from the messages here, before the app reads the new file.
    let prepared = |page, seen| {
        let (tx, rx) = std::sync::mpsc::channel();
        crate::loader::Loader::new(h.app.rt.handle().clone(), loader.store(), h.app.base.clone(), tx, h.ctx.clone()).prepare(path.clone(), turn, page, seen, false);
        match rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap() {
            crate::loader::Msg::Prepared(_, _, _, r) => r.map(|_| ()).map_err(|e| e.0),
            _ => panic!("another message"),
        }
    };
    assert_eq!(prepared(1, seen.clone()), Ok(()));
    write(&[1, 2]);
    assert_eq!(prepared(1, seen.clone()), Err("save-file-changed"), "the page after turned in its place");
    write(&[0, 2, 1]);
    assert_eq!(prepared(1, seen.clone()), Err("save-file-changed"));
    // Another page changed, this one where it was.
    let made = crate::tiff_file::rewrite::turn(&before, turn, Some(0)).unwrap();
    std::fs::write(&file, made).unwrap();
    assert_eq!(prepared(1, seen.clone()), Ok(()));
    // This very page turned there: turned again here, it would be so twice (TIFROT).
    let made = crate::tiff_file::rewrite::turn(&before, turn, Some(1)).unwrap();
    std::fs::write(&file, made).unwrap();
    assert_eq!(prepared(1, seen), Err("save-file-changed"), "the page turned twice");
}
