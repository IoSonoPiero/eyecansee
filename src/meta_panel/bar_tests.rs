//! The viewer's status bar is as tall while a picture is read as once it is shown (24/12). The
//! zoom at its right end, drawn only once the picture is there, is 6 points taller than the rest:
//! at every picture opened, and after every save, the bar grew when the picture came and all its
//! texts went up. A video's, a model's and a drawing's bar, which never have that zoom, stay as
//! low as they were. On the app without a screen, the loader's answers held back (`hold`).

use std::sync::mpsc::{Receiver, channel};

use eframe::egui::Rect;

use crate::audit_family_1::{Harness, PLAYER_SECS, folder, own_folder};

/// The loader's answers held back, as from a slow disk, until given back to `Harness::app`.
pub(super) fn hold(h: &mut Harness) -> Receiver<crate::loader::Msg> {
    std::mem::replace(&mut h.app.rx, channel().1)
}

/// Where the bar says which file of the folder is shown ("1 / 2"), and where its Keys button is,
/// once the bar is still.
fn places(h: &mut Harness) -> [Rect; 2] {
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let at = format!("{} / {}", h.app.viewing.expect("the viewer closed") + 1, h.app.files().len());
    [at, h.app.i18n.t("keys-button")].map(|text| h.painted.iter().find(|(t, _)| *t == text).unwrap_or_else(|| panic!("{text}: {:?}", h.painted)).1)
}

/// A picture opened from a slow place: the bar is where it will be, before the picture comes.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_bar_does_not_move_when_the_picture_comes() {
    if own_folder("meta_panel::bar_tests::the_bar_does_not_move_when_the_picture_comes") {
        return;
    }
    let dir = folder("bar-height", &["a.png", "b.png"]);
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2, "the files listed");
    (h.app.watcher, h.keep_painted) = (None, true);
    let held = hold(&mut h);
    h.app.activate(0);
    let read = places(&mut h);
    assert!(!h.app.full.contains_key(&0), "a.png shown with the loader held back");
    h.app.rx = held;
    h.until(|a| matches!(a.full.get(&0), Some(Ok(_))), "a.png shown");
    assert_eq!(places(&mut h), read, "the bar moved when the picture came");
}

/// The first page of a PDF, which has the zoom too (with the stand-in engine).
#[cfg(feature = "pdf")]
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nor_when_the_page_of_a_pdf_comes() {
    use crate::pdf::fake;
    if crate::audit_family_1::own_folder_with("meta_panel::bar_tests::nor_when_the_page_of_a_pdf_comes", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("bar-height-pdf", &["a.png"]);
    std::fs::write(dir.join("b.pdf"), fake::file(5, None)).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 2, "the files listed");
    (h.app.watcher, h.keep_painted) = (None, true);
    let held = hold(&mut h);
    h.app.activate(1);
    let read = places(&mut h);
    assert!(!h.app.full.contains_key(&1), "b.pdf shown with the loader held back");
    h.app.rx = held;
    let b = h.app.files()[1].path.clone();
    h.until(|a| a.pdf_status(&b).is_some() && matches!(a.full.get(&1), Some(Ok(_))), "b.pdf shown");
    assert_eq!(places(&mut h), read, "the bar moved when the page came");
}

/// A video, a 3D model and a drawing have no zoom in the bar: theirs is lower than a picture's, as
/// it was, while they are read and once shown.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_bar_without_the_zoom_stays_low() {
    if own_folder("meta_panel::bar_tests::a_bar_without_the_zoom_stays_low") {
        return;
    }
    let dir = folder("bar-height-low", &["a.png"]);
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), dir.join("b.mp4")).unwrap();
    // Made up: one triangle, one line.
    std::fs::write(dir.join("c.stl"), "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n").unwrap();
    std::fs::write(dir.join("d.dxf"), "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n10\n0\nENDSEC\n0\nEOF\n").unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 4, "the files listed");
    (h.app.watcher, h.keep_painted, h.app.settings.video_mute) = (None, true, true);
    h.app.activate(0);
    h.until(|a| matches!(a.full.get(&0), Some(Ok(_))), "a.png shown");
    let [picture, keys] = places(&mut h);
    for i in 1..4 {
        let name = h.app.files()[i].path.clone();
        // Nothing read ahead is on its way: closed between a model's mesh and its picture, the
        // viewer kept the picture alone and showed it as a picture, zoom and all.
        h.until(|a| a.pending.is_empty(), "the files near read");
        h.app.close_viewer();
        let held = hold(&mut h);
        h.app.activate(i);
        let [read, _] = places(&mut h);
        h.app.rx = held;
        match i {
            2 => h.until(|a| a.viewed_mesh().is_some(), "the model shown"),
            3 => h.until(|a| matches!(a.full.get(&3), Some(Ok(_))), "the drawing shown"),
            _ if crate::mpv::available() => h.until_within(PLAYER_SECS, |a| a.video_size().is_some(), "the video shown"),
            _ => crate::test_skip::skip("no libmpv: the video's bar only before it is shown"),
        }
        let [shown, keys_shown] = places(&mut h);
        assert!(read.top() > picture.top() && read.top() == shown.top(), "{name}: {read:?} read, {shown:?} shown, a picture's {picture:?}");
        assert!(keys_shown.top() > keys.top(), "{name}: Keys {keys_shown:?}, over a picture {keys:?}");
    }
}

/// In a folder with encrypted files the bar counts as the title does, without them: it said
/// "3 / 4" with "2 of 2" in the title.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_bar_counts_as_the_title() {
    if own_folder("meta_panel::bar_tests::the_bar_counts_as_the_title") {
        return;
    }
    let mut h = Harness::new(&folder("bar-encrypted", &["a.png", "b.png.age", "c.png", "d.png.age"]));
    h.until(|a| a.files().len() == 4 && a.listing_pending.is_empty(), "four files");
    h.keep_painted = true;
    h.app.activate(2);
    h.until(|a| matches!(a.full.get(&2), Some(Ok(_))), "c.png shown");
    h.frame(Vec::new());
    let counter = h.app.i18n.t_args("counter", &[("n", "2"), ("total", "2")]);
    assert!(h.app.title.contains(&counter), "{}", h.app.title);
    assert!(h.painted.iter().any(|(t, _)| t == "2 / 2"), "{:?}", h.painted);
}
