//! Work the editor does in every frame (audit 5.13, 5.14 of 2026-11-17): counted on the whole app
//! without a screen (`crate::audit_family_1::Harness`), each test in a folder of its own
//! (`own_folder`). The frame runs on the test's thread: what the counters of this thread see is
//! what a frame does, not what a thread aside does.

use super::Tool;
use super::defects::{editor, white};
use crate::audit_family_1::{Harness, own_folder};
use crate::edit::doc::{Area, Obj, Pt, Shape, Style};

/// Audit 5.14 (#295): an image pasted from another program (up to 200 megapixels) was turned
/// into the patch's pixels inside the frame: 16 MB for one of 2000 × 2000. The frame asks; the
/// pixels come from a thread aside, and the patch with them.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn audit_5_14_a_pasted_image_is_made_aside() {
    if own_folder("edit_page::frame_work::audit_5_14_a_pasted_image_is_made_aside") {
        return;
    }
    let mut h = Harness::new(&white("five-fourteen-paste"));
    editor(&mut h, "a.png", Tool::Select);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let img = std::sync::Arc::new(eframe::egui::ColorImage::filled([2000, 2000], eframe::egui::Color32::RED));
    let ((), held) = crate::test_alloc::peak(|| h.frame(vec![eframe::egui::Event::PasteImage(img)]));
    eprintln!("memory the frame of the paste held at most: {} MB", held >> 20);
    assert!(held < 8 << 20, "the pasted image turned into pixels in the frame: {} MB", held >> 20);
    h.until(|app| app.editor.as_ref().is_some_and(|w| w.doc.objects.iter().any(|o| matches!(o.shape, Shape::Patch { .. }))), "the patch");
    let w = h.app.editor.as_ref().unwrap();
    assert_eq!((w.selected, w.tool), (Some(w.doc.objects.len() - 1), Tool::Select));
}

/// Audit 5.14 (#295): the first frame of the editor loaded every font of the system (the fonts
/// of the bubbles, asked for in every frame even with no bubble), the window still meanwhile.
/// Now they are loaded aside as the page opens, and a frame with no letters to draw does not ask.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn audit_5_14_the_fonts_are_loaded_aside() {
    if own_folder("edit_page::frame_work::audit_5_14_the_fonts_are_loaded_aside") {
        return;
    }
    let mut h = Harness::new(&white("five-fourteen-fonts"));
    crate::decode::FONTS_ASKED.with(|n| n.set(0));
    editor(&mut h, "a.png", Tool::Select);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let asked = crate::decode::FONTS_ASKED.with(|n| n.get());
    eprintln!("fonts asked for by the frames of a page with no letters: {asked}");
    assert_eq!(asked, 0, "the frame asks for the fonts");
}

/// Audit 5.12: the PNG of a piece pasted from another program (26 ms for 3 megapixels, 108 for 12
/// in --release) was made in the first frame that drew it. Now aside, with its pixels.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn audit_5_12_the_png_of_a_pasted_piece_is_made_aside() {
    if own_folder("edit_page::frame_work::audit_5_12_the_png_of_a_pasted_piece_is_made_aside") {
        return;
    }
    let mut h = Harness::new(&white("five-twelve-png"));
    editor(&mut h, "a.png", Tool::Select);
    crate::edit::doc::PNGS.with(|n| n.set(0));
    let img = std::sync::Arc::new(eframe::egui::ColorImage::filled([600, 400], eframe::egui::Color32::RED));
    h.frame(vec![eframe::egui::Event::PasteImage(img)]);
    h.until(|app| app.editor.as_ref().is_some_and(|w| w.doc.objects.iter().any(|o| matches!(o.shape, Shape::Patch { .. }))), "the patch");
    h.frame(Vec::new());
    assert_eq!(h.app.editor.as_ref().unwrap().objects.pieces.len(), 1, "the patch shown");
    let made = crate::edit::doc::PNGS.with(|n| n.get());
    eprintln!("PNGs of the piece made in the frames: {made}");
    assert_eq!(made, 0, "the PNG of the piece made in the frame");
}

/// Copy of a part right after Resize, the photo still being resampled: the part is made at the
/// new size, with the filters whose previews wait for that photo (the resize made them again).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_part_copied_while_the_photo_is_resampled() {
    if own_folder("edit_page::frame_work::a_part_copied_while_the_photo_is_resampled") {
        return;
    }
    let dir = crate::audit_family_1::guard().join("five-fourteen-resampled");
    std::fs::create_dir_all(&dir).unwrap();
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(400, 300, image::Rgb([220, 30, 30]))).save(dir.join("a.png")).unwrap();
    let mut h = Harness::new(&dir);
    editor(&mut h, "a.png", Tool::Marquee);
    let all = Area { centre: Pt::new(0.0, 0.0), w: 400.0, h: 300.0, rot: 0.0 };
    let gray = Shape::Filter { area: all, filter: crate::edit::filter::Filter::Gray, amount: 1.0, preview: Default::default() };
    h.app.editor.as_mut().unwrap().doc.objects.push(Obj { shape: gray, style: Style::default() });
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let w = h.app.editor.as_mut().unwrap();
    w.doc = crate::edit::resize::resized(&w.doc, (400, 300), (400, 300), (200, 150), crate::batch::Filter::Nearest);
    w.marquee = Some(Area { centre: Pt::new(0.0, 0.0), w: 40.0, h: 30.0, rot: 0.0 });
    h.frame(vec![eframe::egui::Event::Copy]);
    h.until(|app| app.editor.as_ref().is_some_and(|w| w.clip.is_some()), "the part copied");
    let p = *h.app.editor.as_ref().unwrap().clip.as_ref().unwrap().1.image().get_pixel(20, 15);
    assert!(p[0] == p[1] && p[1] == p[2] && p[3] == 255, "the part without its filter: {p:?}");
}

/// Audit 5.13: with a document that stays as it is, a frame measured every word of every bubble
/// (`bubble::fit`, an SVG read by `usvg` for each) and copied the whole document twice (the key
/// of the objects' texture, `History::push`), every point of the strokes drawn by hand with it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn audit_5_13_a_still_document_is_neither_measured_nor_copied() {
    if own_folder("edit_page::frame_work::audit_5_13_a_still_document_is_neither_measured_nor_copied") {
        return;
    }
    let mut h = Harness::new(&white("five-thirteen"));
    editor(&mut h, "a.png", Tool::Select);
    let words: Vec<String> = (0..40).map(|i| format!("word{i}")).collect();
    let style = Style { letters: 12.0, width: 2.0, fill: Some([255; 3]), ..Style::default() };
    let area = Area { centre: Pt::new(0.0, 0.0), w: 200.0, h: 40.0, rot: 0.0 };
    let w = h.app.editor.as_mut().unwrap();
    w.doc.objects.push(Obj { shape: Shape::Bubble { area, tail: Pt::new(0.0, 100.0), text: words.join(" "), font: None }, style });
    w.doc.objects.push(Obj { shape: Shape::Pen((0..10_000).map(|i| Pt::new((i % 300) as f32 - 150.0, (i / 300) as f32 - 15.0)).collect()), style: Style::default() });
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    crate::edit::bubble::MEASURES.with(|n| n.set(0));
    crate::edit::doc::COPIES.with(|n| n.set(0));
    for _ in 0..5 {
        h.frame(Vec::new());
    }
    let measures = crate::edit::bubble::MEASURES.with(|n| n.get());
    let copies = crate::edit::doc::COPIES.with(|n| n.get());
    eprintln!("five frames with nothing changed: {measures} lines measured, {copies} copies of the document");
    assert_eq!(measures, 0, "the bubble is measured again in frames where nothing changed");
    assert_eq!(copies, 0, "the document is copied in frames where nothing changed");
}

/// Audit 5.12, a measure: a pan of the view with a piece of 2000 × 1500 pasted drew the texture
/// of the objects again in every frame (the view and the zoom are in its key, `layers::Drawn`),
/// the piece in it until R1: how many times in twenty frames, and how long a frame takes. Run by name, with `--release -- --ignored --nocapture`.
#[test]
#[ignore = "a measure: by name, in --release"]
fn audit_5_12_measure_a_pan_with_a_piece() {
    if own_folder("edit_page::frame_work::audit_5_12_measure_a_pan_with_a_piece") {
        return;
    }
    let mut h = Harness::new(&white("five-twelve"));
    editor(&mut h, "a.png", Tool::Select);
    h.app.editor.as_mut().unwrap().pasted_in(crate::edit::render::tests::photo_like(2000, 1500));
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let (ms, drawn, _) = motion(&mut h, 20, pan);
    eprintln!("a pan of 20 frames with a piece of 2000 x 1500 pasted: the objects drawn again in {drawn} frames, {ms:.1} ms a frame");
}

/// R1 (#369): one motion of `frames` frames on the editor of `h`, `step` before each frame. How
/// long a frame takes (ms), and how many times in all the processor drew the objects and a pasted
/// piece among them (`edit::render::DRAWN`, `PIECES`).
fn motion(h: &mut Harness, frames: usize, step: impl Fn(&mut super::Window)) -> (f64, usize, usize) {
    use crate::edit::render::{DRAWN, PIECES};
    DRAWN.with(|n| n.set(0));
    PIECES.with(|n| n.set(0));
    let start = std::time::Instant::now();
    for _ in 0..frames {
        step(h.app.editor.as_mut().unwrap());
        h.frame(Vec::new());
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    (ms, DRAWN.with(|n| n.get()), PIECES.with(|n| n.get()))
}

/// One step of a motion (`motion`).
type Step = fn(&mut super::Window);

/// R1: the view moved by 2 points, zoomed by 2%, the pasted piece (the first object) or the arrow
/// (the second) moved by 2 pixels.
fn pan(w: &mut super::Window) {
    let (at, k) = w.shown;
    w.view = Some((at + eframe::egui::vec2(2.0, 0.0), k));
}

fn zoom(w: &mut super::Window) {
    let (at, k) = w.shown;
    w.view = Some((at, k * 1.02));
}

fn drag_piece(w: &mut super::Window) {
    if let Shape::Patch { area, .. } = &mut w.doc.objects[0].shape {
        area.centre.x += 2.0;
    }
}

fn drag_arrow(w: &mut super::Window) {
    if let Shape::Arrow(a, b, _) = &mut w.doc.objects[1].shape {
        a.x += 2.0;
        b.x += 2.0;
    }
}

/// R1 (#369), a measure: a piece of 3 and of 12 megapixels pasted (its PNG made before, as a
/// paste makes it aside) and an arrow over it; the view moved, zoomed, the piece dragged, the
/// arrow dragged, 20 frames each: how long a frame takes and what the processor draws in them.
/// Run by name, with `--release -- --ignored --nocapture`.
#[test]
#[ignore = "a measure: by name, in --release"]
fn r1_measure_the_frames_with_a_piece() {
    if own_folder("edit_page::frame_work::r1_measure_the_frames_with_a_piece") {
        return;
    }
    let mut h = Harness::new(&white("r1-frames"));
    editor(&mut h, "a.png", Tool::Select);
    for (pw, ph) in [(2000, 1500), (4000, 3000)] {
        let pixels = crate::edit::render::tests::photo_like(pw, ph);
        pixels.png_base64();
        let w = h.app.editor.as_mut().unwrap();
        w.doc.objects.clear();
        w.pasted_in(pixels);
        let arrow = Shape::Arrow(Pt::new(-100.0, 0.0), Pt::new(100.0, 60.0), None);
        w.doc.objects.push(Obj { shape: arrow, style: Style { width: 4.0, ..Style::default() } });
        w.selected = None;
        let moves: [(&str, Step); 4] = [("view moved", pan), ("zoom", zoom), ("piece dragged", drag_piece), ("arrow dragged", drag_arrow)];
        for (what, step) in moves {
            h.app.editor.as_mut().unwrap().view = None;
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            let (ms, drawn, pieces) = motion(&mut h, 20, step);
            eprintln!("R1 piece {pw} x {ph}, {what}: {ms:.1} ms a frame; in 20 frames the objects drawn by the processor {drawn} times, the piece {pieces}");
        }
    }
}

/// R1 (#369), a measure: Ctrl+V of a piece of 35 megapixels (its PNG made before, as a paste
/// makes it aside): how long the frame that shows it first takes, then a frame while it is
/// dragged. Run by name, with `--release -- --ignored --nocapture`.
#[test]
#[ignore = "a measure: by name, in --release"]
fn r1_measure_a_large_paste() {
    if own_folder("edit_page::frame_work::r1_measure_a_large_paste") {
        return;
    }
    let mut h = Harness::new(&white("r1-paste"));
    editor(&mut h, "a.png", Tool::Select);
    let pixels = crate::edit::render::tests::photo_like(7000, 5000);
    pixels.png_base64();
    let (first, drawn, pieces) = motion(&mut h, 1, |w| w.pasted_in(pixels.clone()));
    eprintln!("R1 piece 7000 x 5000 pasted: the first frame {first:.1} ms; the objects drawn by the processor {drawn} times, the piece {pieces}");
    let (ms, drawn, pieces) = motion(&mut h, 10, drag_piece);
    eprintln!("R1 piece 7000 x 5000 dragged: {ms:.1} ms a frame; in 10 frames the objects drawn by the processor {drawn} times, the piece {pieces}");
}

/// R1 (#369): a pasted piece dragged is drawn again neither by the processor nor with the arrow
/// over it, which is drawn again alone when it moves; the piece's picture made once. One wider
/// than the largest texture is shown from a smaller picture.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn r1_a_piece_dragged_is_not_drawn_again() {
    if own_folder("edit_page::frame_work::r1_a_piece_dragged_is_not_drawn_again") {
        return;
    }
    let mut h = Harness::new(&white("r1-dragged"));
    editor(&mut h, "a.png", Tool::Select);
    let w = h.app.editor.as_mut().unwrap();
    w.pasted_in(crate::edit::render::tests::photo_like(300, 200));
    w.doc.objects.push(Obj { shape: Shape::Arrow(Pt::new(-100.0, 0.0), Pt::new(100.0, 60.0), None), style: Style::default() });
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    let (_, drawn, pieces) = motion(&mut h, 5, drag_piece);
    assert_eq!((drawn, pieces), (0, 0), "the piece dragged: the objects drawn again, the piece among them");
    let (_, drawn, pieces) = motion(&mut h, 5, drag_arrow);
    assert_eq!((drawn, pieces), (5, 0), "the arrow dragged: the arrow drawn again in every frame, the piece never");
    assert_eq!(h.app.editor.as_ref().unwrap().objects.pieces.len(), 1);
    let w = h.app.editor.as_mut().unwrap();
    w.doc.objects.clear();
    w.pasted_in(crate::edit::render::tests::photo_like(9000, 8));
    h.frame(Vec::new());
    let pieces = &h.app.editor.as_ref().unwrap().objects.pieces;
    assert_eq!(pieces.len(), 1, "only the piece shown has a picture");
    assert_eq!(pieces[0].1.resolution()[0], crate::decode::MAX_SIDE as usize, "the picture of a piece 9000 pixels wide");
}
