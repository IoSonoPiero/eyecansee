//! The frames and pages in the app: the viewer, and Save as… opened from it (#440).

use std::io::Cursor;

use eframe::egui::Key;
use image::{Delay, Frame, GenericImageView, ImageDecoder, Rgba, RgbaImage};
use tiff::encoder::{Rational, TiffEncoder, colortype};
use tiff::tags::{ResolutionUnit, Tag};

use crate::audit_family_1::{Harness, folder, own_folder};
use crate::encode::Format;
use crate::frames_view::PageNow;

const PROFILE: &[u8] = include_bytes!("../../assets/icc/sRGB-v2-micro.icc");

/// A made-up scan of three pages unlike each other: 32 × 16 at 100 dpi, 20 × 30 in 16 bits at
/// 300 dpi, 120 × 80 lying on its side (orientation 6) at 600 dpi, with a colour profile. Each
/// has its own author.
pub(super) fn scan() -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let mut e = TiffEncoder::new(&mut out).unwrap();
    let dpi = |n| Rational { n, d: 1 };
    let mut one = e.new_image::<colortype::RGB8>(32, 16).unwrap();
    one.resolution(ResolutionUnit::Inch, dpi(100));
    one.encoder().write_tag(Tag::Artist, "Author One").unwrap();
    one.write_data(&[10; 32 * 16 * 3]).unwrap();
    let mut two = e.new_image::<colortype::RGB16>(20, 30).unwrap();
    two.resolution(ResolutionUnit::Inch, dpi(300));
    two.encoder().write_tag(Tag::Artist, "Author Two").unwrap();
    two.write_data(&[0x1234; 20 * 30 * 3]).unwrap();
    let mut three = e.new_image::<colortype::RGB8>(120, 80).unwrap();
    three.resolution(ResolutionUnit::Inch, dpi(600));
    three.encoder().write_tag(Tag::Artist, "Author Three").unwrap();
    three.encoder().write_tag(Tag::Orientation, 6u16).unwrap();
    three.encoder().write_tag(Tag::Unknown(34675), PROFILE).unwrap();
    three.write_data(&[200; 120 * 80 * 3]).unwrap();
    out.into_inner()
}

/// The colours of the frames of `moving`.
const FRAMES: [[u8; 4]; 3] = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]];

/// An animated GIF of `FRAMES`, slow: the frame shown stays a while.
pub(super) fn moving() -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut e = image::codecs::gif::GifEncoder::new(&mut out);
        e.encode_frames(FRAMES.map(|c| Frame::from_parts(RgbaImage::from_pixel(24, 16, Rgba(c)), 0, 0, Delay::from_numer_denom_ms(300, 1)))).unwrap();
    }
    out
}

/// The app on the folder `dir` with `bytes` in the file `name`, open in the viewer.
pub(super) fn viewed(dir: &str, name: &str, bytes: &[u8]) -> Harness {
    let dir = folder(dir, &[]);
    std::fs::write(dir.join(name), bytes).unwrap();
    let mut h = Harness::new(&dir);
    h.keep_painted = true;
    h.until(|a| a.files().len() == 1, "the file listed");
    h.app.activate(0);
    h.until(|a| a.zoom_of == Some(0), "the picture shown");
    h
}

pub(super) fn shown(h: &Harness) -> Option<usize> {
    h.app.frames.shown.as_ref().map(|s| s.at)
}

/// What Save as… writes as a PNG, in the file `name` of the folder.
fn saved_as_png(h: &mut Harness, dir: &str, name: &str) -> Vec<u8> {
    let asked = h.app.files()[0].path.clone();
    h.app.open_convert(Some(asked));
    h.until(|a| a.convert.as_ref().is_some_and(|w| w.read().is_some()), "the picture read");
    let w = h.app.convert.as_mut().unwrap();
    w.choose(Format::Png);
    h.until(|a| a.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "the new file made");
    h.frame(Vec::new());
    assert!(h.app.animated.contains(&h.app.convert.as_ref().unwrap().path), "said that only this picture is saved");
    // Of a TIFF which page (#439).
    let w = h.app.convert.as_ref().unwrap();
    let said = match h.app.page_count(&w.path) {
        Some(total) => h.app.i18n.t_args("convert-one-page", &[("n", &(w.at.unwrap_or(0) + 1).to_string()), ("total", &total.to_string())]),
        None => h.app.i18n.t("convert-first-only"),
    };
    assert!(h.visible(&format!(" {said} ")), "said on the page");
    let mut w = h.app.convert.take().unwrap();
    let (folder_of, _) = h.app.convert_dest(&w);
    h.app.convert_save(&h.ctx.clone(), &mut w, &folder_of, name);
    h.app.convert = Some(w);
    h.until(|a| a.convert.is_none(), "saved");
    std::fs::read(folder(dir, &[]).join(name)).unwrap()
}

/// What a PNG says: width, height, bits, dots per inch, whether it has a profile, its EXIF.
fn said(png: &[u8]) -> ((u32, u32), u16, Option<crate::encode::density::Density>, bool, String) {
    let mut d = image::codecs::png::PngDecoder::new(Cursor::new(png)).unwrap();
    let bits = d.color_type().bits_per_pixel() / u16::from(d.color_type().channel_count());
    let (icc, exif) = (d.icc_profile().unwrap().is_some(), d.exif_metadata().unwrap().unwrap_or_default());
    (d.dimensions(), bits, crate::encode::density::read(png, None, None), icc, String::from_utf8_lossy(&exif).into_owned())
}

/// #440: Save as… from page 3 of a TIFF saved page 1, while the page said that only the image
/// shown is saved. Now the page shown, read from the file: its own pixels, size, depth,
/// orientation, resolution, profile and author, turned as in the viewer; from the grid the first.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn save_as_saves_the_page_shown() {
    use crate::encode::density::{Density, Unit};
    if own_folder("frames_view::app_tests::save_as_saves_the_page_shown") {
        return;
    }
    let dpi = |n| Density::new(Unit::Inch, (n, 1), (n, 1));
    let mut h = viewed("save-as-page", "a.tif", &scan());
    h.until(|a| a.frames.read.len() == 1, "the pages read");
    h.frame(Vec::new());
    h.key(Key::PageDown);
    h.key(Key::PageDown);
    assert_eq!(shown(&h), Some(2));
    // Upright 80 × 120; a quarter turn in the viewer: 120 × 80.
    h.app.turn = crate::transform::Turn::default().then(crate::transform::Op::Cw);
    let three = saved_as_png(&mut h, "save-as-page", "three.png");
    let (size, bits, density, icc, exif) = said(&three);
    assert_eq!((size, bits, density, icc), ((120, 80), 8, dpi(600), true));
    assert!(exif.contains("Author Three") && !exif.contains("Author One"), "{exif}");
    assert_eq!(image::load_from_memory(&three).unwrap().get_pixel(5, 5).0, [200, 200, 200, 255]);

    let mut h = viewed("save-as-page-two", "a.tif", &scan());
    h.until(|a| a.frames.read.len() == 1, "the pages read");
    h.frame(Vec::new());
    h.key(Key::PageDown);
    let (size, bits, density, icc, exif) = said(&saved_as_png(&mut h, "save-as-page-two", "two.png"));
    assert_eq!((size, bits, density, icc), ((20, 30), 16, dpi(300), false), "all its bits");
    assert!(exif.contains("Author Two"), "{exif}");

    // From the grid, after a page was shown in the viewer: the first.
    let mut h = viewed("save-as-page-grid", "a.tif", &scan());
    h.until(|a| a.frames.read.len() == 1, "the pages read");
    h.frame(Vec::new());
    h.key(Key::PageDown);
    h.key(Key::Escape);
    h.until(|a| a.viewing.is_none(), "back to the grid");
    let (size, _, density, _, exif) = said(&saved_as_png(&mut h, "save-as-page-grid", "one.png"));
    assert_eq!((size, density), ((32, 16), dpi(100)));
    assert!(exif.contains("Author One"), "{exif}");
}

/// #440: the same with an animation: the frame shown when Save as… opens, not the first.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn save_as_saves_the_frame_shown() {
    if own_folder("frames_view::app_tests::save_as_saves_the_frame_shown") {
        return;
    }
    let mut h = viewed("save-as-frame", "a.gif", &moving());
    h.until(|a| a.frames.shown.as_ref().is_some_and(|s| s.at == 1), "the second frame");
    h.key(Key::Space);
    let at = shown(&h).unwrap();
    assert!(at > 0, "stopped after the first");
    let out = saved_as_png(&mut h, "save-as-frame", "frame.png");
    assert_eq!(image::load_from_memory(&out).unwrap().get_pixel(3, 3).0, FRAMES[at]);
}

/// Piero, 12/12 (#440): pages and animations under the name of another format are paged and
/// played as under their own.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn paged_and_played_under_another_name() {
    if own_folder("frames_view::app_tests::paged_and_played_under_another_name") {
        return;
    }
    let mut h = viewed("pages-jpg", "a.jpg", &scan());
    h.until(|a| a.frames.read.len() == 1, "the pages read");
    h.frame(Vec::new());
    h.key(Key::PageDown);
    assert_eq!(shown(&h), Some(1));
    assert!(h.visible(&h.app.i18n.t_args("frames-page", &[("n", "2"), ("total", "3")])), "the page in the bar");
    let (size, bits, ..) = said(&saved_as_png(&mut h, "pages-jpg", "two.png"));
    assert_eq!((size, bits), ((20, 30), 16));

    let mut h = viewed("moving-jpg", "a.jpg", &moving());
    h.until(|a| a.frames.shown.as_ref().is_some_and(|s| s.at == 1), "the second frame");
    h.key(Key::Space);
    let at = shown(&h);
    assert!(!h.app.frames.shown.as_ref().unwrap().playing);
    assert!(h.visible(&h.app.i18n.t_args("frames-frame", &[("n", &(at.unwrap() + 1).to_string()), ("total", "3")])));
}

/// #439, for what writes the pages: how many a TIFF has is known in the viewer and from the grid;
/// another page asks about a turn not saved; the file written again, the viewer stays on its page
/// and draws the new one.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn page_shown_stays_when_its_file_is_written_again() {
    use crate::tiff_file::rewrite;
    use crate::transform::{Op, Turn};
    if own_folder("frames_view::app_tests::page_shown_stays_when_its_file_is_written_again") {
        return;
    }
    let mut h = viewed("page-again", "a.tif", &scan());
    let ctx = h.ctx.clone();
    h.until(|a| a.frames.read.len() == 1, "the pages read");
    h.frame(Vec::new());
    let path = h.app.files()[0].path.clone();
    assert_eq!((h.app.page_count(&path), h.app.has_pages(&path), h.app.frame_at(&path)), (Some(3), true, Some(0)));
    h.app.go_to_page(&ctx, 9);
    assert_eq!(shown(&h), Some(2), "the last one");
    // A turn not saved: asked first, then the page asked for, without it.
    h.app.turn = Turn::default().then(Op::Cw);
    h.app.go_to_page(&ctx, 1);
    assert_eq!(shown(&h), Some(2));
    let after = h.app.after_turn.take().expect("not asked");
    assert!(matches!(after, crate::save_dialogs::After::Page(1)));
    h.app.run_after(&ctx, after);
    assert!(shown(&h) == Some(1) && h.app.turn.is_none());
    // The second page on its side: 20 × 30 becomes 30 × 20.
    let size = |h: &Harness| h.app.frame_shown(&path).map(|i| i.resolution());
    h.until(|a| a.frame_shown(&path).is_some(), "the page read");
    assert_eq!(size(&h), Some([20, 30]));
    let made = rewrite::turn(&scan(), Turn::default().then(Op::Cw), Some(1)).unwrap();
    std::fs::write(folder("page-again", &[]).join("a.tif"), &made).unwrap();
    h.app.on_replaced(&ctx, &h.app.base.clone(), path.clone(), Ok(()));
    assert_eq!((h.app.page_count(&path), size(&h)), (None, None), "what was read of the old file is still there");
    h.until(|a| a.frame_shown(&path).is_some(), "the pages of the new file");
    assert_eq!((shown(&h), size(&h), h.app.page_count(&path)), (Some(1), Some([30, 20]), Some(3)));
    h.until(|a| a.page_now(0) == PageNow::Drawn && a.frames.drawn.get(&path) == Some(&1), "the page drawn");
    // One page left: a picture as any other, that the editor opens.
    std::fs::write(folder("page-again", &[]).join("a.tif"), rewrite::one(&made, 0).unwrap()).unwrap();
    h.app.on_replaced(&ctx, &h.app.base.clone(), path.clone(), Ok(()));
    h.until(|a| a.page_count(&path) == Some(1), "the page left");
    assert!(!h.app.has_pages(&path) && !h.app.animated.contains(&path));

    // From the grid, the picture chosen: never opened.
    let dir = folder("page-count-grid", &[]);
    std::fs::write(dir.join("a.tif"), scan()).unwrap();
    let mut h = Harness::new(&dir);
    h.until(|a| a.files().len() == 1, "the file listed");
    h.app.select_all();
    h.until(|a| a.has_pages(&a.files()[0].path), "the pages counted from the grid");
    assert_eq!(h.app.page_count(&h.app.files()[0].path), Some(3));
}
