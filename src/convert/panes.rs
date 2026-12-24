//! The two images of Save as…: the original and, decoded back, the file it will write; fitted, or
//! both at 100% around the same point, moved together by dragging either; under them their formats
//! and sizes.

use eframe::egui;

use super::{GAP, Window};
use crate::App;
use crate::i18n::I18n;
use crate::mipmap::Picture;
use crate::paint::{paint_turned, paint_zoomed, turned_size};
use crate::transform::Turn;

/// The height of the title of an image.
pub(super) const TITLE: f32 = 22.0;

/// The original and the new image side by side, each under its title; in place of a new one that
/// could not be made, why (`error`): under it the message moved what is below.
pub(super) fn convert_images(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, tex: &Picture, pane: egui::Vec2, error: Option<&str>) {
    let half = pane.x;
    let t = |id| i18n.t(id);
    let result_tex = match &w.result {
        Some(Ok((_, Some(tex)))) => Some(tex),
        _ => None,
    };
    // Titles in rows of the same height (the spinner is taller than the text), so the
    // two images start at the same height.
    let title = |ui: &mut egui::Ui, text: String, busy: bool| {
        ui.allocate_ui_with_layout(egui::vec2(half, TITLE), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(egui::vec2(half, TITLE));
            ui.strong(text);
            if busy {
                ui.spinner();
                ui.weak(t("convert-working"));
            }
        });
    };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        ui.vertical(|ui| {
            title(ui, t("convert-original"), w.grabbing);
            // Turned and flipped as in the viewer, as the new image is: the same spot side by side.
            let r = preview(ui, pane, Some(tex), None, w.options.turn, w.actual, &mut w.pan);
            drag(&r, w.actual, &mut w.pan);
        });
        ui.vertical(|ui| {
            title(ui, t("convert-result"), w.busy || w.grabbing);
            let note = match &w.result {
                _ if w.busy && result_tex.is_none() => Some(t("convert-working")),
                Some(Ok((_, None))) => Some(t("convert-no-preview")),
                _ => None,
            };
            // The file written, decoded back: already turned.
            let r = preview(ui, pane, result_tex, note.as_deref(), Turn::default(), w.actual, &mut w.pan);
            drag(&r, w.actual, &mut w.pan);
            if let Some(e) = error {
                super::cards::column(ui, r.rect.shrink(12.0), "failed", |ui| _ = crate::error_bar::inline(ui, e));
            }
        });
    });
}

/// The image turned by `turn`, fitted into `size` (never enlarged), or at 100% around `pan`, a point
/// of the turned image (the same for both images); grey when none.
/// `note` is written in the middle when there is no image (converting, no preview for the format).
fn preview(ui: &mut egui::Ui, size: egui::Vec2, tex: Option<&Picture>, note: Option<&str>, turn: Turn, actual: bool, pan: &mut egui::Vec2) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::drag());
    let painter = ui.painter_at(rect);
    // Grey ground and a border: on the window's own colour the two images ran into each other.
    let ground = if ui.visuals().dark_mode { egui::Color32::from_gray(24) } else { egui::Color32::from_gray(200) };
    painter.rect_filled(rect, 2.0, ground);
    painter.rect_stroke(rect, 2.0, egui::Stroke::new(1.0, ui.visuals().weak_text_color()), egui::StrokeKind::Inside);
    let Some(tex) = tex else {
        if let Some(note) = note {
            let font = egui::TextStyle::Body.resolve(ui.style());
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, note, font, ui.visuals().text_color());
        }
        return response;
    };
    let ppp = ui.ctx().pixels_per_point();
    let t = turned_size(tex, turn);
    if actual {
        paint_zoomed(&painter, rect, tex, 1.0, pan, turn);
    } else {
        let scale = (rect.width() / t.x).min(rect.height() / t.y).min(1.0 / ppp);
        let dest = egui::Rect::from_center_size(rect.center(), t * scale);
        paint_turned(&painter, tex, dest, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), turn);
    }
    response
}

/// Dragging either preview moves both, at 100%.
fn drag(response: &egui::Response, actual: bool, pan: &mut egui::Vec2) {
    if actual && response.dragged() {
        *pan -= response.drag_delta() * response.ctx.pixels_per_point();
    }
}

impl App {
    /// The original's format and size as shown above, and what the viewer did to it.
    pub(super) fn original_line(&self, w: &Window, pixels: &str) -> String {
        let i18n = &self.i18n;
        let ext = crate::source::name(&w.path).rsplit_once('.').map_or(String::new(), |(_, e)| e.to_uppercase());
        match (turn_note(w.options.turn), w.frame) {
            (Some(turn), _) => format!("{ext} · {pixels} · {}", i18n.t_args("convert-turned", &[("turn", turn)])),
            (None, Some(at)) => format!("{ext} · {pixels} · {}", i18n.t_args("convert-frame-at", &[("time", &super::frame_clock(at))])),
            (None, None) => format!("{ext} · {pixels}"),
        }
    }

    /// Under the original its `original_line` and its size on disk.
    pub(super) fn original_info(&self, ui: &mut egui::Ui, w: &Window, pixels: &str, size: Option<u64>) {
        ui.label(self.original_line(w, pixels));
        if let Some(size) = size {
            ui.label(self.i18n.t_args("convert-file-size", &[("size", &self.human_size(size))]));
        }
    }

    /// Format and size of the new file, against the original's; nothing if it failed.
    pub(super) fn result_info(&self, ui: &mut egui::Ui, w: &Window, pixels: &str, size: Option<u64>) {
        let i18n = &self.i18n;
        match &w.result {
            // Options changed, new file not made yet: the old size would pass for the new one
            // (the user saw 100 KB, saved, and got 150).
            Some(Ok(_)) if !w.result_ready() => {
                ui.label(format!("{} · {pixels}", w.options.format.label()));
                // In a row as tall as the size it stands for: a taller one (a row's own height,
                // the spinner's) moved the previews at every change (SL2, Piero 5/12 evening).
                let line = ui.text_style_height(&egui::TextStyle::Body);
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), line), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Spinner::new().size(line));
                    ui.label(i18n.t("convert-calculating"));
                });
            }
            Some(Ok((bytes, _))) => {
                ui.label(format!("{} · {pixels}", w.options.format.label()));
                let on_disk = self.human_size(bytes.len() as u64);
                // Of all the pages only the one shown is made before Save (`pages`).
                let on_disk = match self.convert_page_count(w).filter(|_| self.convert_whole(w)) {
                    Some(total) => i18n.t_args("convert-page-size", &[("n", &(w.at.unwrap_or(0) + 1).to_string()), ("total", &total.to_string()), ("size", &on_disk)]),
                    None => i18n.t_args("convert-file-size", &[("size", &on_disk)]),
                };
                match ratio(bytes.len() as u64, size) {
                    Some(percent) => ui.label(format!("{on_disk} ({})", i18n.t_args("convert-ratio", &[("percent", &percent.to_string())]))),
                    None => ui.label(on_disk),
                };
            }
            Some(Err(_)) | None => {}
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

/// The original's size as the image above shows it, turned as in the viewer: the same numbers as
/// the new file's on the right (decided in chat for Piero, 6/12/2026: "4000 × 3000" on both sides,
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
    use super::*;
    use crate::transform::Op;

    /// The eight orientations a viewer's flips and turns make.
    fn all_turns() -> Vec<Turn> {
        let mut out = vec![Turn::default()];
        for op in [Op::Cw, Op::Cw, Op::Cw, Op::FlipH, Op::Cw, Op::Cw, Op::Cw] {
            out.push(out.last().unwrap().then(op));
        }
        out
    }

    /// The original drawn turned (each point of the pane taking the texture point `source_uv`
    /// gives) shows at every point the pixel the new file has there (pixels turned by `apply`,
    /// as `encode` does): the two panes show the same spot, fitted or at 100% around the same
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
