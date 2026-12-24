//! The viewer's status bar takes as many rows while a file is read as once it is shown, in a
//! window of any width, in English and in Italian (D316, 24/12): in a narrow one it went from one
//! row to two when the picture came, with its size and its zoom, and the picture jumped. On the
//! app without a screen, the loader's answers held back (`bar_tests::hold`).

use eframe::egui::{Color32, Shape};

use super::bar_tests::hold;
use crate::App;
use crate::audit_family_1::{Harness, PLAYER_SECS, folder, own_folder};

/// The window's widths tried, in points.
fn widths() -> impl Iterator<Item = usize> {
    (360..=1200).step_by(12)
}

/// How tall the status bar and what is over it are drawn in the last frame.
fn heights(h: &Harness) -> [f32; 2] {
    let of = |colour: Color32| h.shapes.iter().filter_map(|s| if let Shape::Rect(r) = s { (r.fill == colour).then_some(r.rect.height()) } else { None }).fold(0.0, f32::max);
    let bar = crate::theme::solid(&h.ctx.global_style().visuals);
    [of(bar), of(Color32::from_gray(18))]
}

/// Every text of the status bar inside a window `w` points wide: none cut at its right edge. Not
/// under 400 points, where Layers, the zoom and Keys alone are wider (the window is never made
/// narrower than `frame::LEAST_WINDOW`, 675).
fn inside(h: &Harness, w: usize) {
    if w < 400 {
        return;
    }
    let bar = h.shapes.iter().filter_map(|s| if let Shape::Rect(r) = s { (r.fill == crate::theme::solid(&h.ctx.global_style().visuals)).then_some(r.rect) } else { None });
    let bar = bar.max_by(|a, b| a.width().total_cmp(&b.width())).expect("the status bar");
    let past: Vec<_> = h.painted.iter().filter(|(_, r)| bar.y_range().contains(r.center().y) && r.right() > w as f32).collect();
    assert!(past.is_empty() && bar.width() <= w as f32 + 0.5, "past the edge of a window {w} points wide: {past:?}, the bar {bar:?}");
    let keys = h.app.i18n.t("keys-button");
    assert!(h.painted.iter().any(|(t, _)| *t == keys), "{w} points: no {keys}");
}

/// `heights` at each of `widths`, once two frames in a row are the same, nothing past the edge.
fn at_each_width(h: &mut Harness) -> Vec<[f32; 2]> {
    let all = widths().map(|w| {
        h.size.x = w as f32;
        let wait = crate::test_wait::Wait::new();
        let mut last = [0.0; 2];
        loop {
            h.frame(Vec::new());
            let now = heights(h);
            if now == last && now[0] > 0.0 {
                inside(h, w);
                return now;
            }
            last = now;
            wait.check(|| format!("the bar still at {w} points: {now:?}"));
        }
    });
    all.collect()
}

/// The widths at which `read` and `shown` differ, as "360-520 (30 to 57)"; the picture's height
/// too, unless the bar of the errors came under it (`error`).
fn moved(read: &[[f32; 2]], shown: &[[f32; 2]], error: bool) -> Vec<String> {
    let mut out: Vec<(usize, usize, [f32; 2])> = Vec::new();
    let mut was = false;
    for (w, (r, s)) in widths().zip(read.iter().zip(shown)) {
        let differs = r[0] != s[0] || (!error && r[1] != s[1]);
        match out.last_mut() {
            Some(last) if was && differs && last.2 == [r[0], s[0]] => last.1 = w,
            _ if differs => out.push((w, w, [r[0], s[0]])),
            _ => {}
        }
        was = differs;
    }
    out.into_iter().map(|(a, b, [r, s])| format!("{a}-{b} ({r} to {s})")).collect()
}

/// File `i` of `h` opened with the loader held back, then shown (`done`), in each language: where
/// the bar moved.
fn opened(h: &mut Harness, i: usize, error: bool, done: impl Fn(&App) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    for lang in ["en", "it"] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        let name = h.app.files()[i].path.clone();
        h.until(|a| a.pending.is_empty(), "the files near read");
        h.app.close_viewer();
        h.app.full.clear();
        let held = hold(h);
        h.app.activate(i);
        let read = at_each_width(h);
        assert!(!done(&h.app), "{name} shown with the loader held back");
        h.app.rx = held;
        h.until(&done, &name);
        let shown = at_each_width(h);
        out.extend(moved(&read, &shown, error).into_iter().map(|m| format!("{name} {lang}: {m}")));
    }
    out
}

/// The app on `dir` with its `files`, its shapes kept, the folder no longer watched.
fn app_on(dir: &std::path::Path, files: usize) -> Harness {
    let mut h = Harness::new(dir);
    h.until(|a| a.files().len() == files, "the files listed");
    (h.app.watcher, h.keep_painted, h.app.settings.video_mute) = (None, true, true);
    h
}

/// A photo, a RAW, a 3D model, a picture that cannot be read and a drawing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn as_many_rows_before_a_picture_as_after() {
    if own_folder("meta_panel::bar_rows_tests::as_many_rows_before_a_picture_as_after") {
        return;
    }
    let dir = folder("bar-rows", &[]);
    // Made up: a grey photo of a camera's size, the same as a RAW's, one triangle, noise.
    image::DynamicImage::new_luma8(4000, 3000).save(dir.join("DSC_0001.jpg")).unwrap();
    std::fs::copy(dir.join("DSC_0001.jpg"), dir.join("DSC_0002.nef")).unwrap();
    std::fs::write(dir.join("DSC_0003.stl"), "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n").unwrap();
    std::fs::write(dir.join("DSC_0004.jpg"), [7; 5000]).unwrap();
    std::fs::write(dir.join("DSC_0005.dxf"), "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n10\n0\nENDSEC\n0\nEOF\n").unwrap();
    let mut h = app_on(&dir, 5);
    let mut bad = Vec::new();
    for i in [0, 1] {
        bad.extend(opened(&mut h, i, false, move |a| matches!(a.full.get(&i), Some(Ok(_)))));
    }
    bad.extend(opened(&mut h, 2, false, |a| a.viewed_mesh().is_some()));
    bad.extend(opened(&mut h, 3, true, |a| matches!(a.full.get(&3), Some(Err(_)))));
    bad.extend(opened(&mut h, 4, false, |a| matches!(a.full.get(&4), Some(Ok(_)))));
    assert!(bad.is_empty(), "the bar moved:\n{}", bad.join("\n"));
}

/// The pages of a PDF, of one page, of more and with layers (with the stand-in engine).
#[cfg(feature = "pdf")]
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nor_fewer_before_the_page_of_a_pdf() {
    use crate::pdf::fake;
    if crate::audit_family_1::own_folder_with("meta_panel::bar_rows_tests::nor_fewer_before_the_page_of_a_pdf", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
        return;
    }
    let dir = folder("bar-rows-pdf", &[]);
    std::fs::write(dir.join("a.pdf"), fake::file(1, None)).unwrap();
    std::fs::write(dir.join("b.pdf"), fake::file(120, None)).unwrap();
    std::fs::write(dir.join("c.pdf"), fake::with_layers(fake::file(2, None), false)).unwrap();
    // Its page's controls come to the edge in a wider window too.
    std::fs::write(dir.join("d, a made-up name longer than the others of this folder.pdf"), fake::file(12, None)).unwrap();
    let mut h = app_on(&dir, 4);
    let mut bad = Vec::new();
    for i in 0..4 {
        let path = h.app.files()[i].path.clone();
        bad.extend(opened(&mut h, i, false, move |a| a.pdf_page_mm(&path).is_some() && matches!(a.full.get(&i), Some(Ok(_)))));
    }
    assert!(bad.is_empty(), "the bar moved:\n{}", bad.join("\n"));
}

/// A video: while it opens its size is not known, as that of a file of noise with its name.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nor_fewer_before_a_video() {
    if !crate::mpv::available() {
        crate::test_skip::skip("no libmpv");
        return;
    }
    if own_folder("meta_panel::bar_rows_tests::nor_fewer_before_a_video") {
        return;
    }
    let dir = folder("bar-rows-video", &[]);
    let video = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4")).unwrap();
    let file = dir.join("a.mp4");
    std::fs::write(&file, crate::mpv::tests::noise(video.len())).unwrap();
    let mut h = app_on(&dir, 1);
    let mut bad = Vec::new();
    for lang in ["en", "it"] {
        h.app.i18n = crate::i18n::I18n::new(lang);
        std::fs::write(&file, crate::mpv::tests::noise(video.len())).unwrap();
        h.app.activate(0);
        h.until_within(PLAYER_SECS, |a| a.viewer_error().is_some(), "the noise refused");
        let read = at_each_width(&mut h);
        h.app.close_viewer();
        h.frame(Vec::new());
        std::fs::write(&file, &video).unwrap();
        h.app.activate(0);
        h.until_within(PLAYER_SECS, |a| a.video_size().is_some(), "the video open");
        let shown = at_each_width(&mut h);
        h.app.close_viewer();
        h.frame(Vec::new());
        bad.extend(moved(&read, &shown, true).into_iter().map(|m| format!("a.mp4 {lang}: {m}")));
    }
    assert!(bad.is_empty(), "the bar moved:\n{}", bad.join("\n"));
}
