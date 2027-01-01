//! What Save as… says of its two images: the original's format and size with what the viewer did to
//! it, the new one's size against it, and why the new one could not be made.

use super::Window;
use crate::App;
use crate::transform::Turn;

impl App {
    /// The original's format and size as shown, and what the viewer did to it.
    pub(super) fn original_line(&self, w: &Window, pixels: &str) -> String {
        let i18n = &self.i18n;
        let ext = crate::source::name(&w.path).rsplit_once('.').map_or(String::new(), |(_, e)| e.to_uppercase());
        match (turn_note(w.options.turn), w.frame) {
            (Some(turn), _) => format!("{ext} · {pixels} · {}", i18n.t_args("convert-turned", &[("turn", turn)])),
            (None, Some(at)) => format!("{ext} · {pixels} · {}", i18n.t_args("convert-frame-at", &[("time", &super::frame_clock(at))])),
            (None, None) => format!("{ext} · {pixels}"),
        }
    }

    /// Why the new file could not be made.
    pub(super) fn result_error(&self, w: &Window) -> Option<String> {
        let Some(Err(e)) = &w.result else { return None };
        // Said with the name of the PDF, as Convert… says it.
        if e == crate::encode::pdf::PAST_LIMIT {
            let file = crate::batch::typed_name(&w.name, w.options.format);
            return Some(self.i18n.t_plain(e, &[("detail", &file)]));
        }
        // Never a library's English (Piero, 7/12, 17:42): logged by `convert_encoded`.
        Some(self.i18n.told_plainly("convert-error", e, "convert-error-other"))
    }
}

/// The new file's size in percent of the original's; none without an original file (a new image,
/// issue #99).
pub(super) fn ratio(new: u64, original: Option<u64>) -> Option<u64> {
    original.filter(|&s| s > 0).map(|s| new * 100 / s)
}

/// The original's size as the preview shows it, turned as in the viewer: the same numbers as
/// the new file's (decided in chat for Piero, 6/12/2026: "4000 × 3000" on both sides,
/// not the size on disk too).
pub(super) fn shown_size((w, h): (u32, u32), turn: Turn) -> (u32, u32) {
    if turn.sideways() { (h, w) } else { (w, h) }
}

/// What the viewer did to the image, said under the original (`convert-turned`); none when nothing.
pub(super) fn turn_note(turn: Turn) -> Option<&'static str> {
    Some(match turn.parts() {
        (false, 0) => return None,
        (false, 1) => "cw",
        (false, 2) => "half",
        (false, _) => "ccw",
        (true, 0) => "flip-h",
        (true, 2) => "flip-v",
        (true, 1) => "flip-h-cw",
        (true, _) => "flip-h-ccw",
    })
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    use super::*;
    use crate::i18n::I18n;
    use crate::transform::Op;

    /// The eight orientations a viewer's flips and turns make.
    fn all_turns() -> Vec<Turn> {
        let mut out = vec![Turn::default()];
        for op in [Op::Cw, Op::Cw, Op::Cw, Op::FlipH, Op::Cw, Op::Cw, Op::Cw] {
            out.push(out.last().unwrap().then(op));
        }
        out
    }

    /// The original drawn turned (each point of the preview taking the texture point `source_uv`
    /// gives) shows at every point the pixel the new file has there (pixels turned by `apply`,
    /// as `encode` does): the two sides of the line show the same spot, fitted or at 100% around the same
    /// `pan`, for every turn and flip.
    #[test]
    fn original_shown_as_the_new_file() {
        let (w, h) = (5u32, 3u32);
        let img = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
        let turns = all_turns();
        assert_eq!(turns.iter().map(|t| t.parts()).collect::<std::collections::HashSet<_>>().len(), 8);
        for turn in turns {
            let mut saved = image::DynamicImage::ImageRgba8(img.clone());
            turn.apply(&mut saved);
            let saved = saved.to_rgba8();
            let (sw, sh) = saved.dimensions();
            assert_eq!(turn.sideways(), (sw, sh) == (h, w), "{turn:?}");
            for y in 0..sh {
                for x in 0..sw {
                    let shown = egui::pos2((x as f32 + 0.5) / sw as f32, (y as f32 + 0.5) / sh as f32);
                    let src = turn.source_uv(shown);
                    let (ox, oy) = ((src.x * w as f32) as u32, (src.y * h as f32) as u32);
                    assert_eq!(img.get_pixel(ox, oy), saved.get_pixel(x, y), "{turn:?} at {x},{y}");
                }
            }
        }
    }

    /// Under the original: nothing when the viewer did nothing, else what it did, in each language.
    #[test]
    fn note_under_the_original() {
        let say = |lang: &str, turn: Turn| turn_note(turn).map(|k| I18n::new(lang).t_args("convert-turned", &[("turn", k)]));
        let cw = Turn::default().then(Op::Cw);
        assert_eq!(say("en", Turn::default()), None);
        assert_eq!(say("it", cw).as_deref(), Some("ruotata di 90° in senso orario nel visore"));
        assert_eq!(say("en", cw).as_deref(), Some("rotated 90° clockwise in the viewer"));
        assert_eq!(say("it", Turn::default().then(Op::FlipV)).as_deref(), Some("riflessa verticalmente nel visore"));
        let notes: std::collections::HashSet<_> = all_turns().into_iter().skip(1).map(|t| turn_note(t).unwrap()).collect();
        assert_eq!(notes.len(), 7, "one note for each turn");
        for lang in ["en", "it"] {
            for t in all_turns().into_iter().skip(1) {
                let text = say(lang, t).unwrap();
                assert!(!text.contains("convert-turned") && !text.contains('{'), "{lang} {t:?}: {text}");
            }
        }
    }

    /// Under the original its size as shown: turned by a quarter turn, as on the right; the same
    /// after a half turn or a flip.
    #[test]
    fn original_size_as_shown() {
        let size = (3000, 4000);
        assert_eq!(shown_size(size, Turn::default()), size);
        assert_eq!(shown_size(size, Turn::default().then(Op::Cw)), (4000, 3000));
        assert_eq!(shown_size(size, Turn::default().then(Op::FlipH).then(Op::Ccw)), (4000, 3000));
        assert_eq!(shown_size(size, Turn::default().then(Op::Half)), size);
        assert_eq!(shown_size(size, Turn::default().then(Op::FlipV)), size);
    }
}
