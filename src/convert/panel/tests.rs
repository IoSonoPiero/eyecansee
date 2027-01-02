use super::*;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::heic_write::State;

/// The windows of the drawing Piero chose on 24/12: the largest, the usual one, the last width with
/// the names above the controls, and the narrowest.
const WIDTHS: [f32; 4] = [2560.0, 1200.0, 1055.0, 675.0];

/// A name about as long as a name goes, without its extension.
fn long() -> String {
    "made-up-name-".repeat(18)
}

/// Save as… on the made-up "a.jpg" (next to a photo with a long name) in a window of `size`, its
/// new file made.
pub(in crate::convert) fn opened(name: &str, size: (f32, f32), lang: &str) -> Harness {
    let dir = folder(name, &["b.svg", &format!("{}.jpg", long())]);
    // Not of one colour, so that the formats have something to do.
    let photo = image::RgbImage::from_fn(900, 600, |x, y| image::Rgb([(x / 4) as u8, (y / 3) as u8, 90]));
    photo.save(dir.join("a.jpg")).unwrap();
    let mut h = Harness::new(&dir);
    h.app.i18n = crate::i18n::I18n::new(lang);
    h.size = size.into();
    h.keep_painted = true;
    let a = h.app.files().iter().find(|f| f.path.ends_with("a.jpg")).unwrap().path.clone();
    h.app.open_convert(Some(a));
    page(&mut h).choose(Format::Jpeg);
    made(&mut h);
    h
}

/// The page open.
pub(in crate::convert) fn page(h: &mut Harness) -> &mut Window {
    h.app.convert.as_mut().unwrap()
}

pub(in crate::convert) fn made(h: &mut Harness) {
    h.until(|a| a.convert.as_ref().is_some_and(Window::result_ready), "the new file made");
    still(h);
}

/// Frames enough for a list that scrolls (egui moves it) to stand still.
pub(in crate::convert) fn still(h: &mut Harness) {
    for _ in 0..25 {
        h.frame(Vec::new());
    }
}

/// The formats this computer writes.
fn formats() -> Vec<Format> {
    let (usual, others) = Format::listed();
    let all: Vec<_> = usual.into_iter().chain(others).filter(|f| *f != Format::Heic || crate::heic_write::state() == State::Ready).collect();
    assert!(all.len() >= 15, "{all:?}");
    all
}

/// Where `text` is, seen whole.
fn seen(h: &Harness, text: &str) -> Rect {
    let whole = h.painted.iter().zip(&h.painted_clip).find(|((t, r), clip)| t == text && clip.expand(0.5).contains_rect(*r));
    whole.unwrap_or_else(|| panic!("{text:?} not seen whole: {:?}", h.painted)).0.1
}

/// The name of a control, as the panel writes it before it.
fn named(h: &Harness, id: &str) -> String {
    before(&h.app.i18n, &h.app.i18n.t(id))
}

/// The preview: its neutral ground.
pub(in crate::convert) fn preview(h: &Harness) -> Rect {
    let ground = crate::theme::stage(&h.ctx.global_style().visuals);
    let mut found = h.shapes.iter().filter_map(|s| if let egui::Shape::Rect(r) = s { (r.fill == ground).then_some(r.rect) } else { None });
    let rect = found.next().expect("the preview not found");
    assert!(found.next().is_none(), "two previews");
    rect
}

/// The edges of the cards, seen whole or not, from the top.
fn cards_seen(h: &Harness) -> Vec<Rect> {
    let c = crate::theme::card(&h.ctx.global_style().visuals);
    let card = |r: &egui::epaint::RectShape| r.fill == c.fill && r.stroke == c.stroke && r.corner_radius == c.corner_radius;
    h.shapes.iter().filter_map(|s| if let egui::Shape::Rect(r) = s { card(r).then_some(r.rect) } else { None }).collect()
}

/// The parts that never move: the preview, what is said of the original and the 100% box, the names
/// of the format, of the folder and of the file, Browse…, Save and Cancel, the size of the new file;
/// and the sides of the card of the format, which its bar must not narrow.
fn places(h: &Harness) -> Vec<Rect> {
    let mut out = vec![preview(h)];
    let t = |id| h.app.i18n.t(id);
    let texts = [t("convert-actual-one"), named(h, "convert-format"), named(h, "convert-folder"), named(h, "convert-name"), t("batch-browse"), t("convert-save"), t("convert-cancel"), t("batch-where")];
    out.extend(texts.iter().map(|text| seen(h, text)));
    let cards = cards_seen(h);
    out.push(cards[0]);
    out.push(Rect::from_x_y_ranges(cards[1].x_range(), cards[1].top()..=cards[1].top()));
    out
}

/// Piero, 24/12: nothing moves on the page. The image, the format, the metadata, the folder, the
/// name of the file, Save and Cancel are at the same points with every format, with its options
/// changed, with the name free, taken, or long, from a window of 2560 points to the narrowest, and in
/// a low one, where the options scroll; at the usual height every option is seen without scrolling.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nothing_moves() {
    if own_folder("convert::panel::tests::nothing_moves") {
        return;
    }
    let sizes = WIDTHS.map(|w| (w, 800.0)).into_iter().chain([(1200.0, 560.0), (675.0, 560.0)]);
    for (size, lang) in sizes.flat_map(|s| [(s, "en"), (s, "it")]) {
        let mut h = opened(&format!("save-as-still-{}-{}-{lang}", size.0, size.1), size, lang);
        let first = places(&h);
        let meta = seen(&h, &named(&h, "meta-keep"));
        for lossless in [false, true] {
            let o = &mut page(&mut h).options;
            (o.jpeg_lossless, o.webp_lossless, o.pdf_lossless) = (lossless, lossless, lossless);
            for f in formats() {
                page(&mut h).choose(f);
                made(&mut h);
                for name in ["free", "a.jpg", &"made-up name ".repeat(12), "free.mp4", "b.svg"] {
                    page(&mut h).name = name.into();
                    for _ in 0..3 {
                        h.frame(Vec::new());
                        assert_eq!(places(&h), first, "{size:?} {lang} {f:?}, lossless {lossless}, {name:?}");
                    }
                }
                if f.holds_meta() {
                    assert_eq!(seen(&h, &named(&h, "meta-keep")), meta, "{size:?} {lang} {f:?}");
                } else {
                    let row = seen(&h, &h.app.i18n.t(f.meta_label()));
                    assert!((row.center().y - meta.center().y).abs() < 4.0, "{size:?} {lang} {f:?}: {row:?}, {meta:?}");
                }
                let last: &[&str] = match f {
                    Format::Jpeg => &["convert-jpeg-lossless"],
                    Format::Avif => &["convert-avif-rgb"],
                    Format::Webp | Format::Pdf => &["convert-lossless-mode"],
                    Format::Tiff => &["convert-predictor"],
                    _ => &[],
                };
                if size.1 >= 800.0 {
                    last.iter().for_each(|id| _ = seen(&h, &h.app.i18n.t(id)));
                }
            }
        }
    }
}

/// A row of text as painted: its words, where it is with its ground (the yellow of an alert goes a
/// point past the row on every side), where its letters alone are, and the text it is a row of.
struct Line {
    text: String,
    at: Rect,
    ink: Rect,
    of: usize,
}

/// Every row of the texts of the page seen, none cut with "…" nor by the edge of what it is in.
fn texts(h: &Harness, what: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for (of, (s, clip)) in h.shapes.iter().zip(&h.shapes_clip).enumerate() {
        let egui::Shape::Text(t) = s else { continue };
        assert!(!t.galley.elided, "{what}: {:?} cut", t.galley.text());
        for row in &t.galley.rows {
            let (by, v) = (t.pos.to_vec2() + row.pos.to_vec2(), &row.row.visuals);
            let at = v.mesh_bounds.translate(by);
            if row.text().trim().is_empty() || !clip.intersects(at) {
                continue;
            }
            assert!(clip.expand(0.5).contains_rect(at), "{what}: {:?} at {at:?} out of {clip:?}", row.text());
            let letters: Vec<_> = v.mesh.vertices[v.glyph_vertex_range.clone()].iter().map(|p| p.pos).collect();
            out.push(Line { text: row.text().to_string(), at, ink: Rect::from_points(&letters).translate(by), of });
        }
    }
    out
}

/// In the four widths and in both languages, with every format and the two lines under the name, no
/// text is cut, runs over another or goes out of its card, and every list and slider ends at the
/// same edge.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nothing_cut_nor_over_another() {
    if own_folder("convert::panel::tests::nothing_cut_nor_over_another") {
        return;
    }
    for (width, lang) in WIDTHS.into_iter().flat_map(|w| [(w, "en"), (w, "it")]) {
        let mut h = opened(&format!("save-as-cut-{width}-{lang}"), (width, 1000.0), lang);
        for f in formats() {
            for lossless in [false, true] {
                page(&mut h).choose(f);
                let o = &mut page(&mut h).options;
                (o.jpeg_lossless, o.webp_lossless, o.pdf_lossless) = (lossless, lossless, lossless);
                page(&mut h).name = "b.svg".into();
                made(&mut h);
                let what = format!("{width} {lang} {f:?}, lossless {lossless}");
                let all = texts(&h, &what);
                assert!(all.len() > 14, "{what}: {} rows", all.len());
                for (i, a) in all.iter().enumerate() {
                    assert!(a.at.left() >= 0.0 && a.at.right() <= width - 8.0, "{what}: {:?} at {:?}", a.text, a.at);
                    for b in &all[..i] {
                        // Two rows of one text: the yellow of an alert goes a point past each row, onto
                        // the yellow of the row before, which is no text over another; there the row
                        // painted last, with its ground, must stay off the letters of the one before.
                        let over = a.at.intersect(if a.of == b.of { b.ink } else { b.at });
                        assert!(over.width() <= 0.5 || over.height() <= 0.5, "{what}: {:?} at {:?} ({:?}) over {:?} at {:?} ({:?})", a.text, a.at, a.ink, b.text, b.at, b.ink);
                    }
                }
                let cards = cards_seen(&h);
                assert_eq!(cards.len(), if has_options(f) { 4 } else { 3 }, "{what}: {cards:?}");
                assert!(cards.windows(2).all(|c| c[0].bottom() < c[1].top() && c[0].x_range() == c[1].x_range()), "{what}: {cards:?}");
                assert!(cards.iter().all(|c| c.left() > preview(&h).right()), "{what}: {cards:?}");
                // The lists: their boxes and the numbers after the sliders end where the field does.
                let inside: Vec<f32> = h.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter()).filter(|w| w.sense.interactive() && w.rect.width() > 200.0 && cards.iter().any(|c| c.contains_rect(w.rect))).map(|w| w.rect.right()).collect());
                let edge = cards[0].right() - crate::theme::card(&h.ctx.global_style().visuals).total_margin().sum().x / 2.0;
                assert!(!inside.is_empty() && inside.iter().all(|r| *r <= edge + 1.0), "{what}: {inside:?} past {edge}");
            }
        }
    }
}

/// What the page says of a photo (its metadata left out, a write that failed) and a new file that
/// cannot be made move nothing either, and are seen.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn messages_move_nothing() {
    if own_folder("convert::panel::tests::messages_move_nothing") {
        return;
    }
    for size in [(2560.0, 1408.0), (1200.0, 800.0), (675.0, 700.0)] {
        let mut h = opened(&format!("save-as-said-{}", size.0), size, "it");
        let first = places(&h);
        let said = |h: &Harness, words: &str| h.painted.iter().zip(&h.painted_clip).any(|((t, r), clip)| t.contains(words) && clip.expand(0.5).contains_rect(*r));
        page(&mut h).left_out = crate::encoders::LeftOut { exif: true, ..Default::default() };
        still(&mut h);
        assert_eq!(places(&h), first, "{size:?}: metadata left out");
        read_whole(&mut h, "troppo grandi per un file JPEG", &format!("{size:?}, metadata left out"));
        // An original without its end, with metadata that cannot be read (JXLTRONCO, METMUTI).
        page(&mut h).left_out = crate::encoders::LeftOut { cut: true, unread: true, ..Default::default() };
        still(&mut h);
        assert_eq!(places(&h), first, "{size:?}: not read whole");
        read_whole(&mut h, "manca la fine", &format!("{size:?}, without its end"));
        read_whole(&mut h, "metadati di questa foto non si legge", &format!("{size:?}, metadata not read"));
        page(&mut h).error = Some("Made-up error.".into());
        still(&mut h);
        assert!(said(&h, "Made-up error."), "{:?}", h.painted);
        assert_eq!(places(&h), first, "{size:?}: not written");
        page(&mut h).result = Some(Err(crate::encode::pdf::PAST_LIMIT.into()));
        still(&mut h);
        assert!(said(&h, "1 GB"), "{:?}", h.painted);
        assert_eq!(places(&h), first, "{size:?}: not made");
    }
}

/// Piero, 24/12: a name with the extension of another format is said under it, with that of a name
/// taken when both hold, both seen whole; it comes and goes with the name and with the format, moves
/// nothing, and the file is written all the same, as typed.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn an_extension_of_another_format_is_said() {
    if own_folder("convert::panel::tests::an_extension_of_another_format_is_said") {
        return;
    }
    for size in [(2560.0, 1408.0), (1200.0, 800.0), (675.0, 800.0)] {
        for lang in ["en", "it"] {
            let mut h = opened(&format!("save-as-ext-{}-{lang}", size.0), size, lang);
            let first = places(&h);
            let ext = |h: &Harness, ext: &str, format: Format| other_ext_text(&h.app.i18n, ext, format).text().to_string();
            let taken = |h: &Harness, name: &str| crate::theme::alert(h.app.i18n.t_plain("convert-exists", &[("name", name)])).text().to_string();
            let drawn = |h: &Harness, text: &str| h.painted.iter().any(|(t, _)| t == text);
            let said = |h: &mut Harness, name: &str| {
                page(h).name = name.into();
                h.frame(Vec::new());
                h.frame(Vec::new());
            };
            said(&mut h, "free.png");
            seen(&h, &ext(&h, "png", Format::Jpeg));
            assert_eq!(places(&h), first, "{size:?} {lang}: the extension");
            // Both: the svg is there already.
            said(&mut h, "b.svg");
            let (up, down) = (seen(&h, &taken(&h, "b (2).svg")), seen(&h, &ext(&h, "svg", Format::Jpeg)));
            assert!(up.bottom() <= down.top() + 0.5, "{up:?} over {down:?}");
            assert_eq!(places(&h), first, "{size:?} {lang}: both");
            for name in ["free.jpeg", "free.JFIF", "free", "free.2024", "holiday.sea"] {
                said(&mut h, name);
                assert!(!h.painted.iter().any(|(t, _)| t.starts_with(ext(&h, "", Format::Jpeg).split('.').next().unwrap())), "{name}: {:?}", h.painted);
            }
            // The format chosen gives the name its extension.
            said(&mut h, "free.png");
            let line = ext(&h, "png", Format::Jpeg);
            assert!(drawn(&h, &line));
            page(&mut h).choose(Format::Tiff);
            made(&mut h);
            assert!(!drawn(&h, &line) && !drawn(&h, &ext(&h, "png", Format::Tiff)));
            assert_eq!(h.app.convert.as_ref().unwrap().name, "free.tif");
        }
    }
    // Saved with the name typed, in the format chosen.
    let mut h = opened("save-as-ext-saved", (1200.0, 800.0), "en");
    page(&mut h).name = "typed.png".into();
    still(&mut h);
    let save = seen(&h, &h.app.i18n.t("convert-save")).center();
    h.click(save);
    h.until(|a| a.convert.is_none(), "saved");
    let path = h.app.files().iter().map(|f| f.path.clone()).find(|p| p.ends_with("a.jpg")).unwrap();
    let file = std::path::Path::new("/").join(path).with_file_name("typed.png");
    assert_eq!(std::fs::read(&file).unwrap_or_else(|e| panic!("{file:?}: {e}"))[..2], [0xFF, 0xD8]);
}

/// A long message (the name of a file as long as names go) is read whole, on more lines and by
/// scrolling, never cut: why the file was not written, why it could not be made, and the line of a
/// name taken; in Italian, down to the narrowest window and in a low one.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_long_message_is_read_whole() {
    if own_folder("convert::panel::tests::a_long_message_is_read_whole") {
        return;
    }
    let file = format!("{}.pdf", long());
    for size in [(2560.0, 1408.0), (1200.0, 800.0), (1200.0, 420.0), (1000.0, 700.0), (675.0, 760.0), (675.0, 480.0)] {
        let mut h = opened(&format!("save-as-long-{}-{}", size.0, size.1), size, "it");
        let first = places(&h);
        let not_written = h.app.i18n.error(crate::fault::NAME_NOT_HERE, &file);
        assert!(not_written.contains(&file), "{not_written}");
        page(&mut h).error = Some(not_written);
        still(&mut h);
        assert_eq!(places(&h), first, "{size:?}: not written");
        read_whole(&mut h, &file, &format!("{size:?}, not written"));

        let w = page(&mut h);
        w.error = None;
        w.name = format!("{}.jpg", long());
        still(&mut h);
        assert_eq!(places(&h), first, "{size:?}: taken");
        read_whole(&mut h, &format!("{} (2).jpg", long()), &format!("{size:?}, taken"));

        let w = page(&mut h);
        w.choose(Format::Pdf);
        w.name = file.clone();
        made(&mut h);
        page(&mut h).result = Some(Err(crate::encode::pdf::PAST_LIMIT.into()));
        still(&mut h);
        assert_eq!(places(&h), first, "{size:?}: not made");
        let limit = h.app.result_error(h.app.convert.as_ref().unwrap()).unwrap();
        assert!(limit.contains(&file), "{limit}");
        // Not the text in the field of the name, which scrolls on its own.
        read_whole(&mut h, limit.split_once(&file).unwrap().1.trim(), &format!("{size:?}, not made"));
    }
}

/// The rows of the first text with `words` in it: where each is, and what it is seen in.
fn rows_of(h: &Harness, words: &str) -> Vec<(Rect, Rect)> {
    let found = h.shapes.iter().zip(&h.shapes_clip).find_map(|(s, clip)| match s {
        egui::Shape::Text(t) if t.galley.text().contains(words) => Some((t, *clip)),
        _ => None,
    });
    let Some((t, clip)) = found else { return Vec::new() };
    assert!(!t.galley.elided, "{words:?} cut");
    let rows = t.galley.rows.iter().filter(|row| !row.text().trim().is_empty());
    rows.map(|row| (row.row.visuals.mesh_bounds.translate(t.pos.to_vec2() + row.pos.to_vec2()), clip)).collect()
}

/// The text with `words` in it is read whole where it is: every row of it is seen whole, at once or
/// by the wheel over it (a text longer than its room is never seen all at once, and one out of sight
/// is not drawn at all), and what it is seen in is in the window.
fn read_whole(h: &mut Harness, words: &str, what: &str) {
    // The mouse over what the text scrolls in, which is as wide as the page for egui: at the text,
    // then. A text not in sight yet is among the options, or in a page that scrolls whole.
    let over = match rows_of(h, words).first() {
        Some((at, clip)) if clip.is_positive() => pos2(at.center().x, clip.center().y),
        _ => cards_seen(h)[1].center_top() + vec2(0.0, 40.0),
    };
    let mut whole: Vec<bool> = Vec::new();
    let mut last = Vec::new();
    let mut frame = |h: &mut Harness, events: Vec<egui::Event>| {
        h.frame(events);
        let rows = rows_of(h, words);
        if rows.is_empty() {
            return;
        }
        whole.resize(whole.len().max(rows.len()), false);
        assert_eq!(rows.len(), whole.len(), "{what}: the rows of {words:?} changed while scrolling");
        for (seen, (at, clip)) in whole.iter_mut().zip(&rows) {
            *seen |= clip.expand(0.5).contains_rect(*at) && clip.right() <= h.size.x && clip.bottom() <= h.size.y;
        }
        last = rows;
    };
    frame(h, vec![egui::Event::PointerMoved(over)]);
    // Down to the end and back, a few points at a time: no row is jumped over.
    for by in [-12.0, 12.0] {
        for _ in 0..80 {
            frame(h, vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, by), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE }]);
        }
        for _ in 0..25 {
            frame(h, Vec::new());
        }
    }
    assert!(!whole.is_empty(), "{what}: {words:?} not drawn: {:?}", h.painted);
    assert!(whole.iter().all(|seen| *seen), "{what}: rows of {words:?} never seen whole ({whole:?}), at last {last:?}");
}

/// Lower windows: the options scroll, then everything but the buttons; Save, Cancel and the image
/// stay in the window at every height it can have, and the name down to 420 points.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn save_stays_in_a_low_window() {
    if own_folder("convert::panel::tests::save_stays_in_a_low_window") {
        return;
    }
    for size in [(1200.0, 600.0), (1200.0, 560.0), (1200.0, 420.0), (1000.0, 480.0), (675.0, 500.0), (1200.0, 300.0), (675.0, 300.0)] {
        for lang in ["en", "it"] {
            let mut h = opened(&format!("save-as-low-{}-{}-{lang}", size.0, size.1), size, lang);
            for f in [Format::Jpeg, Format::Pdf, Format::Webp] {
                page(&mut h).choose(f);
                page(&mut h).name = "b.svg".into();
                made(&mut h);
                let what = format!("{size:?} {lang} {f:?}");
                let t = |id: &str| h.app.i18n.t(id);
                let mut at = vec![seen(&h, &t("convert-save")), seen(&h, &t("convert-cancel")), seen(&h, &t("convert-actual-one"))];
                if size.1 >= 420.0 {
                    at = places(&h);
                    at.push(seen(&h, other_ext_text(&h.app.i18n, "svg", f).text()));
                }
                assert!(preview(&h).height() >= 150.0, "{what}: {:?}", preview(&h));
                assert!(at.iter().all(|r| r.bottom() <= size.1 - 8.0 && r.right() <= size.0 - 8.0), "{what}: {at:?}");
            }
            // The keyboard brings the name in sight, where it scrolls too.
            let order = round(&mut h, 40);
            assert!(order.iter().any(|t| t == "b.svg") && order.iter().any(|t| *t == h.app.i18n.t("convert-lossless-mode")), "{size:?} {lang}: {order:?}");
        }
    }
}

/// Tab goes as the page is read: the format, its options, all of them, the folder, the name, Save and
/// Cancel, then the 100% box and the line between the images, also where the options scroll.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_down_the_page() {
    if own_folder("convert::panel::tests::tab_goes_down_the_page") {
        return;
    }
    let order = ["JPEG", "Quarter (4:2:0)", "Progressive (appears blurry first while loading)", "Optimised compression (smaller, same quality)", "Arithmetic coding (smaller, but many programs cannot open it)", "Lossless JPEG (many programs cannot open it)", "Browse…", "a.jpg", "Save", "Cancel", "100% (drag the image to move around)"];
    for size in [(2560.0, 1408.0), (1200.0, 800.0), (1200.0, 500.0)] {
        let mut h = opened(&format!("save-as-tab-{}-{}", size.0, size.1), size, "en");
        page(&mut h).options.chroma = crate::encode::Chroma::Quarter;
        made(&mut h);
        assert_eq!(round(&mut h, order.len()), order, "{size:?}");
        // Then the line: its keys move it.
        h.key(egui::Key::Tab);
        h.key(egui::Key::ArrowRight);
        assert!((page(&mut h).split - 0.52).abs() < 1e-4, "{size:?}: {}", page(&mut h).split);
    }
}

/// The text of the control that has the keyboard; none for the sliders, their numbers left out.
fn focused(h: &Harness) -> Option<String> {
    let r = h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id))?.rect;
    let seen = |(t, clip): (&(String, Rect), &Rect)| (clip.contains(t.1.center()) && r.expand(1.0).contains(t.1.center())).then(|| t.0.clone());
    let text = h.painted.iter().zip(&h.painted_clip).find_map(seen)?;
    (!text.is_empty() && text.parse::<f32>().is_err()).then_some(text)
}

/// The first `n` controls Tab stops at, from nothing focused.
fn round(h: &mut Harness, n: usize) -> Vec<String> {
    h.blur();
    h.frame(Vec::new());
    let mut out = Vec::new();
    for _ in 0..40 {
        h.key(egui::Key::Tab);
        still(h);
        out.extend(focused(h));
        if out.len() == n {
            break;
        }
    }
    out
}
