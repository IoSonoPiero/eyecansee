//! Save as… in a PDF (#22), through the whole app without a screen and without the PDF engine:
//! the preview, the file, the viewer after it, the format proposed next, and every way that leads
//! to the page. The pictures are made up.

use super::*;
use crate::audit_family_1::{Harness, PLAYER_SECS, folder, own_folder};
use crate::transform::Op;

/// The numbers after every `key` of a PDF written here, whose dictionaries are not compressed.
pub(super) fn numbers(pdf: &[u8], key: &str) -> Vec<Vec<f64>> {
    let text = String::from_utf8_lossy(pdf);
    let after = |rest: &str| rest.trim_start_matches([' ', '[']).split(|c: char| !(c.is_ascii_digit() || " .".contains(c))).next().unwrap().split_whitespace().map(|n| n.parse().unwrap()).collect();
    text.split(key).skip(1).map(after).collect()
}

/// The size in pixels of every picture of a PDF.
pub(super) fn pictures(pdf: &[u8]) -> Vec<(f64, f64)> {
    numbers(pdf, "/Width ").iter().zip(numbers(pdf, "/Height ")).map(|(w, h)| (w[0], h[0])).collect()
}

/// PDF chosen on the page open, its picture read: until the new file is made.
fn as_pdf(h: &mut Harness, what: &str) {
    h.until_within(PLAYER_SECS, |a| a.convert.as_ref().is_some_and(|w| w.read().is_some()), what);
    h.app.convert.as_mut().unwrap().choose(Format::Pdf);
    h.until(|a| a.convert.as_ref().is_some_and(Window::result_ready), what);
}

/// The size of the preview of the new file.
fn preview_size(h: &Harness) -> Option<[usize; 2]> {
    match &h.app.convert.as_ref()?.result {
        Some(Ok((_, preview))) => preview.as_ref().map(|p| p.resolution()),
        _ => None,
    }
}

/// Save pressed.
fn press_save(h: &mut Harness) -> String {
    let mut w = h.app.convert.take().unwrap();
    let (dir, name) = h.app.convert_dest(&w);
    h.app.convert_save(&h.ctx.clone(), &mut w, &dir, &name);
    h.app.convert = Some(w);
    format!("{dir}{name}")
}

/// Save pressed: the path of the new file and its bytes, the page closed.
fn save(h: &mut Harness) -> (String, Vec<u8>) {
    let path = press_save(h);
    h.until(|a| a.convert.is_none(), "saved");
    // The viewer or the selection on the new file: it would leave what is opened next.
    h.until(|a| a.select_after.is_none() && a.listing_pending.is_empty(), "the folder read again");
    // Where the file is, said in a build that lists no PDF: a window over what is opened next.
    h.app.notice = None;
    let bytes = std::fs::read(format!("{}{path}", h.app.base)).unwrap();
    assert!(bytes.starts_with(b"%PDF-") && bytes.trim_ascii_end().ends_with(b"%%EOF"), "{path}");
    (path, bytes)
}

fn open(h: &mut Harness, name: &str) {
    let path = h.app.files().iter().find(|f| f.path.ends_with(name)).unwrap().path.clone();
    h.app.open_convert(Some(path));
}

/// The preview of a PDF is the picture on its page, turned as in the viewer, without the margins
/// and without the PDF engine; with a quality, without loss and in black and white. After a PDF
/// the next picture is proposed in the format used before it, and a name taken is left as it is.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_preview_without_the_engine_and_the_format_before() {
    if own_folder("convert::pdf_tests::a_preview_without_the_engine_and_the_format_before") {
        return;
    }
    let dir = folder("pdf-preview", &["black.png"]);
    image::RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8 + 20, y as u8 + 20, 90])).save(dir.join("photo.png")).unwrap();
    std::fs::write(dir.join("photo.pdf"), "another file").unwrap();
    let mut h = Harness::new(&dir);
    let next = |h: &mut Harness| {
        open(h, "black.png");
        h.until(|a| a.convert.as_ref().is_some_and(|w| w.read().is_some()), "the next picture");
        h.app.convert.take().unwrap().options.format
    };
    let first = next(&mut h);
    open(&mut h, "photo.png");
    h.app.convert.as_mut().unwrap().options.turn = crate::transform::Turn::default().then(Op::Cw);
    as_pdf(&mut h, "the picture as PDF");
    assert_eq!(preview_size(&h), Some([30, 40]));
    h.app.convert.as_mut().unwrap().options.pdf_lossless = true;
    h.until(|a| a.convert.as_ref().is_some_and(Window::result_ready), "without loss");
    assert_eq!(preview_size(&h), Some([30, 40]));
    let (path, pdf) = save(&mut h);
    assert!(path.ends_with("/photo (2).pdf"), "{path}");
    assert_eq!(std::fs::read(dir.join("photo.pdf")).unwrap(), b"another file");
    assert_eq!(pictures(&pdf), [(30.0, 40.0)]);
    assert_eq!(next(&mut h), first, "the first time: PDF not remembered");

    open(&mut h, "photo.png");
    h.until(|a| a.convert.as_ref().is_some_and(|w| w.read().is_some()), "the picture");
    h.app.convert.as_mut().unwrap().choose(Format::Webp);
    h.until(|a| a.convert.as_ref().is_some_and(Window::result_ready), "as WebP");
    press_save(&mut h);
    h.until(|a| a.convert.is_none(), "saved as WebP");
    open(&mut h, "black.png");
    as_pdf(&mut h, "black and white");
    assert_eq!(preview_size(&h), Some([8, 6]));
    save(&mut h);
    assert_eq!(next(&mut h), Format::Webp, "the format before the PDF");
}

/// Without loss the preview is made from the pixels, not from the file: the same as the picture of
/// the page decoded back, turned, transparent and in 16 bits.
#[test]
fn the_preview_without_loss_is_the_picture() {
    let clear = image::DynamicImage::ImageRgba8(image::RgbaImage::from_fn(5, 3, |x, y| image::Rgba([x as u8 * 40, y as u8 * 60, 90, 255 - x as u8 * 50])));
    let deep = image::DynamicImage::ImageLuma16(image::ImageBuffer::from_fn(5, 3, |x, y| image::Luma([(x * 9000 + y * 700) as u16])));
    for image in [clear, deep] {
        let original = Original::with_meta(image, &[]);
        let o = Options { format: Format::Pdf, pdf_lossless: true, turn: crate::transform::Turn::default().then(Op::Cw), ..Options::default() };
        let (seen, back) = (decoded_back(&original, &o, &[]).unwrap(), crate::decode::decode(&original.pdf_picture(&o).unwrap(), "x.png").unwrap());
        assert_eq!((seen.resolution(), seen.pixels()), (back.resolution(), back.pixels()));
        assert_eq!(seen.resolution(), [3, 5]);
    }
}

/// A picture longer than a JPEG holds: the page says so, in words, and saves nothing; without
/// loss it goes in the PDF.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn too_long_for_a_jpeg_said_on_the_page() {
    if own_folder("convert::pdf_tests::too_long_for_a_jpeg_said_on_the_page") {
        return;
    }
    let dir = folder("pdf-long", &[]);
    image::GrayImage::from_pixel(pdf_side() + 1, 1, image::Luma([90])).save(dir.join("long.png")).unwrap();
    let mut h = Harness::new(&dir);
    h.keep_painted = true;
    open(&mut h, "long.png");
    h.until(|a| a.convert.as_ref().is_some_and(|w| w.read().is_some()), "the picture");
    h.app.convert.as_mut().unwrap().choose(Format::Pdf);
    h.until(|a| a.convert.as_ref().is_some_and(|w| matches!(w.result, Some(Err(_))) && !w.busy), "refused");
    h.frame(Vec::new());
    let why = h.app.i18n.t(crate::encode::pdf::TOO_LARGE);
    assert!(h.painted.iter().any(|(t, _)| t.contains(&why)), "{:?}", h.painted);
    h.app.convert.as_mut().unwrap().options.pdf_lossless = true;
    h.until(|a| a.convert.as_ref().is_some_and(Window::result_ready), "without loss");
    assert_eq!(pictures(&save(&mut h).1), [(f64::from(pdf_side() + 1), 1.0)]);
}

/// A picture whose PDF would be past 1 GB: the page says it as Convert… does, with the name of the
/// PDF, and Save writes nothing.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn past_the_limit_said_on_the_page() {
    if own_folder("convert::pdf_tests::past_the_limit_said_on_the_page") {
        return;
    }
    let dir = folder("pdf-limit", &["a.png"]);
    let mut h = Harness::new(&dir);
    h.keep_painted = true;
    open(&mut h, "a.png");
    as_pdf(&mut h, "the picture");
    // As a picture of more than 1 GB ends (`encode::pdf`, whose tests refuse one).
    h.app.convert.as_mut().unwrap().result = Some(Err(crate::encode::pdf::PAST_LIMIT.to_string()));
    h.frame(Vec::new());
    let why = h.app.i18n.t_plain(crate::batch::pdf::TOO_LARGE, &[("detail", "a.pdf")]);
    assert!(why.contains("1 GB") && h.painted.iter().any(|(t, _)| t.contains(&why)), "{:?}", h.painted);
    press_save(&mut h);
    h.frame(Vec::new());
    assert!(h.app.convert.as_ref().unwrap().saving.is_none() && !dir.join("a.pdf").exists());
}

fn pdf_side() -> u32 {
    crate::encode::pdf::JPEG_SIDE
}

/// Saved from the viewer, the photo turned: the viewer goes to the PDF, which without the engine
/// it offers to download; the photo is never drawn as before its turn, nor held as the PDF's
/// page, and it is no longer changed. A build that lists no PDF stays on the photo and says where
/// the file is.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_viewer_goes_to_the_pdf() {
    if own_folder("convert::pdf_tests::the_viewer_goes_to_the_pdf") {
        return;
    }
    let (mut h, before, turned) = crate::audit_family_1::turned_photo("pdf-viewer", "a.png", Op::Cw);
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    as_pdf(&mut h, "the photo as PDF");
    assert_eq!(preview_size(&h), Some([300, 400]));
    let path = press_save(&mut h);
    if !cfg!(feature = "pdf") {
        h.until(|a| a.convert.is_none(), "saved");
        h.frame(Vec::new());
        assert!(h.visible("Image saved") && h.app.select_after.is_none() && h.large_pictures() == [before]);
        return;
    }
    let on_pdf = |a: &crate::App| a.viewing.is_some_and(|i| a.files()[i].path == path);
    let missing = |a: &crate::App| on_pdf(a) && matches!(a.viewing.and_then(|i| a.full.get(&i)), Some(Err(e)) if e.starts_with("pdf-engine-missing"));
    let done = |a: &crate::App, drawn: &[crate::audit_family_1::Drawn]| {
        assert!(!on_pdf(a) || drawn.is_empty(), "a picture in place of the PDF's page: {drawn:?}");
        assert!(a.turn_saved_as.as_ref().is_none_or(|s| s.held.is_none()), "the picture held for the PDF");
        missing(a)
    };
    crate::audit_family_1::never_undone(&mut h, (before, turned), done, "a PDF from the viewer");
    assert!(h.app.held.is_none() && h.app.turn_saved_as.is_none() && !h.app.turn_unsaved());
    assert!(h.painted.iter().any(|(t, _)| t.starts_with("Viewing PDF documents needs the PDF engine")), "no card: {:?}", h.painted);
    h.close();
    assert!(h.app.after_turn.is_none() && h.app.viewing.is_none(), "closing asked about the original");
}

/// A JPEG of 80 × 40 whose XMP says it is a whole 360° panorama.
fn panorama() -> Vec<u8> {
    let xmp = format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:GPano="{}" GPano:ProjectionType="equirectangular"/></rdf:RDF></x:xmpmeta>"#,
        crate::pano::GPANO
    );
    let mut plain = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(80, 40).write_to(&mut plain, image::ImageFormat::Jpeg).unwrap();
    let body = [b"http://ns.adobe.com/xap/1.0/\0".as_slice(), xmp.as_bytes()].concat();
    [&[0xFF, 0xD8, 0xFF, 0xE1], &((body.len() + 2) as u16).to_be_bytes()[..], &body, &plain.into_inner()[2..]].concat()
}

/// Every way to Save as… gives a PDF with its picture, seen before saving: a 3D model and a CAD
/// drawing from the grid and as the viewer shows them, a layout of a drawing, a 360° photo, the
/// editor, a new image.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn every_way_to_save_as() {
    if own_folder("convert::pdf_tests::every_way_to_save_as") {
        return;
    }
    const LINE: &[u8] = b"0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n0\nENDSEC\n0\nEOF\n";
    const MODEL: &[u8] = b"solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid a\n";
    let dir = folder("pdf-ways", &["photo.png"]);
    for (name, bytes) in [("drawing.dxf", LINE), ("model.stl", MODEL), ("sphere.jpg", &panorama())] {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let mut h = Harness::new(&dir);
    h.app.i18n = crate::i18n::I18n::new("en");
    h.until(|a| a.files().len() == 4, "the folder");
    // The page open, as PDF: one page with the picture read, seen before saving.
    let check = |h: &mut Harness, way: &str| {
        as_pdf(h, way);
        let image = &h.app.convert.as_ref().unwrap().read().unwrap().image;
        let size = (f64::from(image.width()), f64::from(image.height()));
        assert!(preview_size(h).is_some(), "{way}: no preview");
        let (_, pdf) = save(h);
        assert_eq!((pictures(&pdf), numbers(&pdf, "/MediaBox").len()), (vec![size], 1), "{way}");
        println!("{way}: {size:?}");
        size
    };
    for name in ["model.stl", "drawing.dxf"] {
        open(&mut h, name);
        check(&mut h, &format!("{name} from the grid"));
    }
    let view = |h: &mut Harness, name: &str| {
        h.app.close_viewer();
        let at = h.app.files().iter().position(|f| f.path.ends_with(name)).unwrap();
        h.app.activate(at);
        h.until(|a| a.viewing == Some(at), name);
        h.app.files()[at].path.clone()
    };
    view(&mut h, "model.stl");
    h.until(|a| a.viewed_mesh().is_some(), "the model in the viewer");
    h.frame(Vec::new());
    h.app.open_convert(None);
    assert!(check(&mut h, "the model as shown").0 >= 1920.0);
    let path = view(&mut h, "drawing.dxf");
    let layout = crate::cad::Drawing { sheets: vec![("A".to_string(), Arc::new(crate::cad::read(LINE, "a.dxf").unwrap()))], ..Default::default() };
    h.app.model.cad.drawings.insert(path.clone(), Arc::new(layout));
    h.app.model.cad.sheet = (path, 1);
    h.app.open_convert(None);
    check(&mut h, "a layout of the drawing");
    let path = view(&mut h, "sphere.jpg");
    h.until(|a| a.pano.read.contains_key(&path) && a.sphere_shown(), "the sphere");
    h.app.open_convert(None);
    assert_eq!(check(&mut h, "the 360° photo"), (80.0, 40.0));
    h.app.close_viewer();

    let photo = h.app.files().iter().find(|f| f.path.ends_with("photo.png")).unwrap().path.clone();
    let edited = |a: &crate::App| a.editor.as_ref().is_some_and(|w| w.photo().is_some());
    h.app.open_editor(Some(photo), crate::edit_page::Tool::Select);
    h.until(edited, "the editor");
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    assert_eq!(check(&mut h, "the editor"), (8.0, 6.0));
    assert!(h.app.editor.is_none(), "the editor closes once saved");
    let blank = image::DynamicImage::new_rgb8(50, 20);
    h.app.open_new_image(&h.ctx.clone(), blank, "New image");
    h.until(edited, "the new image");
    h.key_with(egui::Key::S, egui::Modifiers::COMMAND | egui::Modifiers::SHIFT);
    assert_eq!(check(&mut h, "a new image"), (50.0, 20.0));
}

/// The frame of a video that plays (libmpv and ffmpeg, skipped without).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn the_frame_of_a_video() {
    if !crate::mpv::available() {
        crate::test_skip::skip("no libmpv");
        return;
    }
    if let Some(why) = crate::test_skip::ffmpeg_lacks(&["mpeg4"]) {
        crate::test_skip::skip(&why);
        return;
    }
    if own_folder("convert::pdf_tests::the_frame_of_a_video") {
        return;
    }
    let dir = folder("pdf-frame", &[]);
    let made = std::process::Command::new("ffmpeg").args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=d=4:s=160x120:r=10", "-c:v", "mpeg4"]).arg(dir.join("clip.mp4")).status();
    assert!(made.is_ok_and(|s| s.success()), "ffmpeg made no clip");
    let mut h = Harness::new(&dir);
    let clip = h.app.files()[0].path.clone();
    h.app.activate(0);
    h.until_within(PLAYER_SECS, |a| a.player_of(&clip).is_some() && a.save_as_off().is_none(), "the video playing");
    h.app.open_convert(None);
    as_pdf(&mut h, "the frame as PDF");
    assert_eq!(preview_size(&h), Some([160, 120]));
    let (path, pdf) = save(&mut h);
    assert!(path.contains("/clip 0m0") && path.ends_with(".pdf"), "{path}");
    assert_eq!(pictures(&pdf), [(160.0, 120.0)]);
    assert_eq!(h.app.viewing, Some(h.app.files().iter().position(|f| f.path == clip).unwrap()), "the viewer stays on the video");
}

/// With the engine: a TIFF of three pages saved from the viewer, all of them; the viewer shows the
/// PDF from its first page, with its three pages, never the photo's picture as a page.
#[cfg(feature = "pdf")]
#[test]
#[ignore = "needs the PDF engine: EYECANSEE_PDF_ENGINE=<its program>"]
fn a_pdf_saved_seen_by_the_engine_live() {
    let Some(engine) = std::env::var_os("EYECANSEE_PDF_ENGINE") else {
        crate::test_skip::skip("no EYECANSEE_PDF_ENGINE");
        return;
    };
    if crate::audit_family_1::own_folder_with("convert::pdf_tests::a_pdf_saved_seen_by_the_engine_live", &[("EYECANSEE_PDF_ENGINE", &engine)]) {
        return;
    }
    let dir = folder("pdf-live", &[]);
    std::fs::write(dir.join("scan.tif"), crate::batch::pages::tests::tiff(&[(40, 10), (60, 20), (80, 30)])).unwrap();
    let mut h = Harness::new(&dir);
    h.app.activate(0);
    h.until(|a| a.full.contains_key(&0), "the TIFF in the viewer");
    h.app.open_convert(None);
    as_pdf(&mut h, "all its pages");
    let (path, _) = save(&mut h);
    h.until(|a| a.pdf_open().as_deref() == Some(path.as_str()) && a.viewing.is_some_and(|i| matches!(a.full.get(&i), Some(Ok(_)))), "the PDF in the viewer");
    let pages = h.app.pdf.docs[&path].doc.pages;
    assert_eq!(pages, 3);
}
