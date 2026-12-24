use super::*;
use crate::audit_family_1::{Harness, folder, own_folder};
use crate::heic_write::State;

/// A name about as long as a name goes, without its extension.
fn long() -> String {
    "made-up-name-".repeat(18)
}

/// Save as… on the made-up "a.jpg" (next to a photo with a long name) in a window of `size`, its
/// new file made.
fn opened(name: &str, size: (f32, f32), lang: &str) -> Harness {
    let mut h = Harness::new(&folder(name, &["a.jpg", "b.svg", &format!("{}.jpg", long())]));
    h.app.i18n = crate::i18n::I18n::new(lang);
    h.size = size.into();
    h.keep_painted = true;
    let a = h.app.files()[0].path.clone();
    h.app.open_convert(Some(a));
    h.app.convert.as_mut().unwrap().choose(Format::Jpeg);
    made(&mut h);
    h
}

fn made(h: &mut Harness) {
    h.until(|a| a.convert.as_ref().is_some_and(Window::result_ready), "the new file made");
    still(h);
}

/// Frames enough for a row that opens (egui moves it) to stand still.
fn still(h: &mut Harness) {
    for _ in 0..25 {
        h.frame(Vec::new());
    }
}

/// Where `text` is, seen whole.
fn seen(h: &Harness, text: &str) -> Rect {
    let whole = h.painted.iter().zip(&h.painted_clip).find(|((t, r), clip)| t == text && clip.expand(0.5).contains_rect(*r));
    whole.unwrap_or_else(|| panic!("{text:?} not seen whole: {:?}", h.painted)).0.1
}

/// The two images, then the parts that never move: the 100% box, the names of the format, of the
/// folder and of the file, Browse…, Save and Cancel.
fn places(h: &Harness) -> Vec<Rect> {
    let ground = |c| c == egui::Color32::from_gray(24) || c == egui::Color32::from_gray(200);
    let mut out: Vec<Rect> = h.shapes.iter().filter_map(|s| if let egui::Shape::Rect(r) = s { ground(r.fill).then_some(r.rect) } else { None }).collect();
    assert_eq!(out.len(), 2, "the two images not found");
    let named = |id| before(&h.app.i18n, &h.app.i18n.t(id));
    let texts = [h.app.i18n.t("convert-actual"), named("convert-format"), named("convert-folder"), named("convert-name"), h.app.i18n.t("batch-browse"), h.app.i18n.t("convert-save"), h.app.i18n.t("convert-cancel")];
    out.extend(texts.iter().map(|t| seen(h, t)));
    out
}

/// Piero, 24/12: nothing moves on the page. The images, the format, the name of the file, Save and
/// Cancel are at the same points with every format, with the name free, taken, or long,
/// and with the options seldom changed open or closed, at 1200 × 800 and in a narrower window; and
/// every name is before its control, with its colon.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn nothing_moves() {
    if own_folder("convert::cards::tests::nothing_moves") {
        return;
    }
    for (size, wide) in [((1200.0, 800.0), true), ((1199.0, 800.0), false), ((800.0, 700.0), false), ((675.0, 800.0), false)] {
        for lang in ["en", "it"] {
            let mut h = opened(&format!("save-as-still-{}-{lang}", size.0), size, lang);
            let first = places(&h);
            println!("{size:?} {lang}: {first:?}");
            assert_eq!(first[2].top() < first[3].top() - 20.0 && first[3].left() < first[5].left(), wide, "{size:?}: the wide page");
            let (usual, others) = Format::listed();
            let formats: Vec<_> = usual.into_iter().chain(others).filter(|f| *f != Format::Heic || crate::heic_write::state() == State::Ready).collect();
            assert!(formats.len() >= 15, "{formats:?}");
            for open in [false, true] {
                h.app.convert.as_mut().unwrap().choose(Format::Jpeg);
                still(&mut h);
                if open {
                    let row = seen(&h, &h.app.i18n.t_args("batch-format-options", &[("format", "JPEG")])).center();
                    h.click(row);
                    still(&mut h);
                    seen(&h, &named_text(&h, "convert-chroma"));
                }
                for &f in &formats {
                    h.app.convert.as_mut().unwrap().choose(f);
                    made(&mut h);
                    for name in ["free", "a.jpg", &"made-up name ".repeat(12), "free.mp4", "b.svg"] {
                        h.app.convert.as_mut().unwrap().name = name.into();
                        for _ in 0..3 {
                            h.frame(Vec::new());
                            assert_eq!(places(&h), first, "{size:?} {lang} {f:?}, open {open}, {name:?}");
                        }
                    }
                    for id in ["convert-format", "convert-quality", "convert-chroma", "convert-png-filter", "convert-compression", "convert-pdf-page", "convert-effort", "convert-speed", "convert-folder", "convert-name"] {
                        let bare = h.app.i18n.t(id);
                        // The title of the card is "Format" too.
                        assert_eq!(h.painted.iter().filter(|(t, _)| *t == bare).count(), usize::from(id == "convert-format"), "{f:?}: {bare} without its colon");
                    }
                }
            }
        }
    }
}

fn named_text(h: &Harness, id: &str) -> String {
    before(&h.app.i18n, &h.app.i18n.t(id))
}

/// What the page says of a photo (its metadata left out, a write that failed) and a new file that
/// cannot be made move nothing either, and are seen.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn messages_move_nothing() {
    if own_folder("convert::cards::tests::messages_move_nothing") {
        return;
    }
    for size in [(1200.0, 800.0), (1000.0, 700.0)] {
        let mut h = opened(&format!("save-as-said-{}", size.0), size, "it");
        let first = places(&h);
        let said = |h: &Harness, words: &str| h.painted.iter().zip(&h.painted_clip).any(|((t, r), clip)| t.contains(words) && clip.expand(0.5).contains_rect(*r));
        h.app.convert.as_mut().unwrap().left_out = crate::encoders::LeftOut { exif: true, ..Default::default() };
        still(&mut h);
        assert!(said(&h, "troppo grandi per un file JPEG"), "{:?}", h.painted);
        assert_eq!(places(&h), first, "{size:?}: metadata left out");
        h.app.convert.as_mut().unwrap().error = Some("Made-up error.".into());
        still(&mut h);
        assert!(said(&h, "Made-up error."), "{:?}", h.painted);
        assert_eq!(places(&h), first, "{size:?}: not written");
        h.app.convert.as_mut().unwrap().result = Some(Err(crate::encode::pdf::PAST_LIMIT.into()));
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
    if own_folder("convert::cards::tests::an_extension_of_another_format_is_said") {
        return;
    }
    for size in [(1200.0, 800.0), (1199.0, 800.0), (675.0, 760.0)] {
        for lang in ["en", "it"] {
            let mut h = opened(&format!("save-as-ext-{}-{lang}", size.0), size, lang);
            let first = places(&h);
            let ext = |h: &Harness, ext: &str, format: Format| other_ext_text(&h.app.i18n, ext, format).text().to_string();
            let taken = |h: &Harness, name: &str| crate::theme::alert(h.app.i18n.t_plain("convert-exists", &[("name", name)])).text().to_string();
            let drawn = |h: &Harness, text: &str| h.painted.iter().any(|(t, _)| t == text);
            let said = |h: &mut Harness, name: &str| {
                h.app.convert.as_mut().unwrap().name = name.into();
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
            h.app.convert.as_mut().unwrap().choose(Format::Tiff);
            made(&mut h);
            assert!(!drawn(&h, &line) && !drawn(&h, &ext(&h, "png", Format::Tiff)));
            assert_eq!(h.app.convert.as_ref().unwrap().name, "free.tif");
        }
    }
    // Saved with the name typed, in the format chosen.
    let mut h = opened("save-as-ext-saved", (1200.0, 800.0), "en");
    h.app.convert.as_mut().unwrap().name = "typed.png".into();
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
    if own_folder("convert::cards::tests::a_long_message_is_read_whole") {
        return;
    }
    let file = format!("{}.pdf", long());
    for size in [(1200.0, 800.0), (1200.0, 420.0), (1000.0, 700.0), (675.0, 760.0), (675.0, 480.0)] {
        let mut h = opened(&format!("save-as-long-{}-{}", size.0, size.1), size, "it");
        let first = places(&h);
        let not_written = h.app.i18n.error(crate::fault::NAME_NOT_HERE, &file);
        assert!(not_written.contains(&file), "{not_written}");
        h.app.convert.as_mut().unwrap().error = Some(not_written);
        still(&mut h);
        assert_eq!(places(&h), first, "{size:?}: not written");
        read_whole(&mut h, &file, &format!("{size:?}, not written"));

        let w = h.app.convert.as_mut().unwrap();
        w.error = None;
        w.name = format!("{}.jpg", long());
        still(&mut h);
        assert_eq!(places(&h), first, "{size:?}: taken");
        read_whole(&mut h, &format!("{} (2).jpg", long()), &format!("{size:?}, taken"));

        let w = h.app.convert.as_mut().unwrap();
        w.choose(Format::Pdf);
        w.name = file.clone();
        made(&mut h);
        h.app.convert.as_mut().unwrap().result = Some(Err(crate::encode::pdf::PAST_LIMIT.into()));
        still(&mut h);
        assert_eq!(places(&h), first, "{size:?}: not made");
        let limit = h.app.result_error(h.app.convert.as_ref().unwrap()).unwrap();
        assert!(limit.contains(&file), "{limit}");
        // Not the text in the field of the name, which scrolls on its own.
        read_whole(&mut h, limit.split_once(&file).unwrap().1.trim(), &format!("{size:?}, not made"));
    }
}

/// The text with `words` in it is inside its place from side to side, and all its height is seen
/// there, at once or by the wheel over it.
fn read_whole(h: &mut Harness, words: &str, what: &str) {
    let find = |h: &Harness| h.painted.iter().zip(&h.painted_clip).find(|((t, _), _)| t.contains(words)).map(|((_, r), clip)| (*r, *clip)).unwrap_or_else(|| panic!("{what}: {words:?} not drawn: {:?}", h.painted));
    let (text, clip) = find(h);
    assert!(text.left() >= clip.left() - 0.5 && text.right() <= clip.right() + 0.5, "{what}: cut at a side, {text:?} in {clip:?}");
    assert!(text.top() >= clip.top() - 0.5, "{what}: its start not seen, {text:?} in {clip:?}");
    assert!(clip.height() >= 30.0, "{what}: hardly a line seen, {clip:?}");
    assert!(clip.right() <= h.size.x && clip.bottom() <= h.size.y, "{what}: {clip:?} out of the window");
    h.frame(vec![egui::Event::PointerMoved(pos2(text.center().x, clip.center().y))]);
    for _ in 0..60 {
        h.frame(vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -40.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: egui::Modifiers::NONE }]);
    }
    still(h);
    let (text, clip) = find(h);
    assert!(text.bottom() <= clip.bottom() + 0.5, "{what}: its end is never seen, {text:?} in {clip:?}");
}

/// Lower windows: the images give up their room, then the cards, and Save, Cancel and the name stay
/// in the window, the images still seen.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn save_stays_in_a_low_window() {
    if own_folder("convert::cards::tests::save_stays_in_a_low_window") {
        return;
    }
    for size in [(1200.0, 600.0), (1200.0, 420.0), (1000.0, 600.0), (1000.0, 480.0), (675.0, 500.0)] {
        for lang in ["en", "it"] {
            let mut h = opened(&format!("save-as-low-{}-{}-{lang}", size.0, size.1), size, lang);
            for f in [Format::Jpeg, Format::Pdf, Format::Webp] {
                h.app.convert.as_mut().unwrap().choose(f);
                made(&mut h);
                let at = places(&h);
                println!("{size:?} {lang} {f:?}: images {}", at[0].height());
                assert!(at[0].height() >= PANE_LEAST, "{size:?} {lang}: {at:?}");
                assert!(at.iter().all(|r| r.bottom() <= size.1 - 8.0), "{size:?} {lang}: {at:?}");
            }
        }
    }
}

/// Tab goes from the options to where the file goes, then Save and Cancel; the options closed are
/// not in its way, and Space opens them. In the wide page the 100% box, over the cards, is first.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn tab_goes_down_the_page() {
    if own_folder("convert::cards::tests::tab_goes_down_the_page") {
        return;
    }
    for (width, wide) in [(1200.0, true), (1000.0, false)] {
        let mut h = opened(&format!("save-as-tab-{width}"), (width, 800.0), "en");
        let actual = "100% (drag the images to move around)";
        let closed = ["JPEG", "JPEG options", "Browse…", "a.jpg", "Save", "Cancel"];
        let mut order: Vec<&str> = closed.into();
        order.insert(if wide { 0 } else { 2 }, actual);
        assert_eq!(round(&mut h, order.len()), order, "{width}");
        // Space on the row that opens the options: they come after it.
        while focused(&h).as_deref() != Some("JPEG options") {
            h.key(egui::Key::Tab);
            h.frame(Vec::new());
        }
        h.key(egui::Key::Space);
        still(&mut h);
        let at = order.iter().position(|t| *t == "JPEG options").unwrap() + 1;
        let inside = ["Quarter (4:2:0)", "Progressive (appears blurry first while loading)", "Optimised compression (smaller, same quality)", "Arithmetic coding (smaller, but many programs cannot open it)", "Lossless JPEG (many programs cannot open it)"];
        order.splice(at..at, inside);
        assert_eq!(round(&mut h, order.len()), order, "{width}, open");
    }
}

/// The text of the control that has the keyboard; none for the sliders, their numbers left out.
fn focused(h: &Harness) -> Option<String> {
    let r = h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id))?.rect;
    let text = h.painted.iter().find(|(_, t)| r.expand(1.0).contains(t.center()))?.0.clone();
    (!text.is_empty() && text.parse::<f32>().is_err()).then_some(text)
}

/// The first `n` controls Tab stops at, from nothing focused.
fn round(h: &mut Harness, n: usize) -> Vec<String> {
    h.blur();
    h.frame(Vec::new());
    let mut out = Vec::new();
    for _ in 0..40 {
        h.key(egui::Key::Tab);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        out.extend(focused(h));
        if out.len() == n {
            break;
        }
    }
    out
}
