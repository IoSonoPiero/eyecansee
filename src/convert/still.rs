//! Save as…: the rooms of the parts under the images, which depend only on the window and on the file
//! opened. Kept for the format with the most options and for the lines under the name, all at once:
//! no field, button or image moves with the format, its options or the name (Piero, 24/12). What
//! needs more than its room scrolls there.

use eframe::egui;
use egui::{Rect, UiBuilder, pos2, vec2};

use super::name_row::{other_ext, other_ext_text, taken_line};
use super::{Window, folder, format_ui, name_row};
use crate::App;
use crate::encode::{Format, Options, Original};
use crate::meta_strip::Keep;

/// Between two parts, one under the other: a little more than between two rows.
pub(super) const BETWEEN: f32 = 9.0;
/// The least height of the images: in a window lower than that, the options scroll.
pub(super) const PANE_LEAST: f32 = 120.0;
/// Around what scrolls: the yellow of a line and the edge of the control with the keyboard go a
/// little out of its place, and were cut there.
const EDGE: f32 = 3.0;

/// The heights of the images and, under the new one, of what is said of it, of its options, of the
/// folder and the name with Save and Cancel, and of the lines under them.
pub(super) struct Room {
    pub pane: f32,
    pub info: f32,
    pub options: f32,
    pub name: f32,
    pub lines: f32,
}

/// What the heights of the options and of the rows of the name depend on, and the two of them.
#[derive(PartialEq)]
pub(super) struct Measured {
    asked: u64,
    width: f32,
    pages: Option<usize>,
    frames: bool,
    options: f32,
    name: f32,
}

/// `add` drawn in `rect`, which takes no room of `ui`, with ids of its own whatever is drawn before.
pub(super) fn at<R>(ui: &mut egui::Ui, rect: Rect, id: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    add(&mut ui.new_child(UiBuilder::new().id_salt(id).max_rect(rect)))
}

/// `add` in a column as tall as `rect`: what is longer scrolls in it, following the keyboard.
pub(super) fn column(ui: &mut egui::Ui, rect: Rect, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    let rect = rect.expand(EDGE);
    at(ui, rect, id, |ui| {
        let area = egui::ScrollArea::vertical().id_salt(id).max_height(rect.height()).min_scrolled_height(0.0).auto_shrink([false, false]);
        crate::theme::solid_bars(ui, area, |ui| {
            egui::Frame::new().inner_margin(EDGE).show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(ui);
            });
            crate::confirm::follow_focus(ui);
        });
    });
}

/// The height of `text` in a column `width` wide.
fn height(ui: &egui::Ui, text: impl Into<egui::WidgetText>, width: f32) -> f32 {
    text.into().into_galley(ui, Some(egui::TextWrapMode::Wrap), width, egui::TextStyle::Body).size().y
}

/// The height of what `add` draws, unseen.
fn drawn(ui: &mut egui::Ui, id: (&str, bool), add: impl FnOnce(&mut egui::Ui)) -> f32 {
    let mut out = ui.new_child(UiBuilder::new().id_salt(id).max_rect(ui.max_rect()).invisible());
    add(&mut out);
    out.min_rect().height()
}

impl App {
    /// The rooms in what `ui` has for the whole page, `half` the width of each side.
    pub(super) fn room(&self, ui: &mut egui::Ui, w: &mut Window, original: &Original, half: f32, pixels: &str) -> Room {
        let i18n = &self.i18n;
        let (gap, all) = (ui.spacing().item_spacing.y, ui.available_height());
        // The longest that may be written of the new file.
        let big = self.human_size(888 << 20);
        let size = format!("{} ({})", i18n.t_args("convert-file-size", &[("size", &big)]), i18n.t_args("convert-ratio", &[("percent", "8888")]));
        let pages = self.convert_page_count(w).map(|n| n.to_string()).map_or(String::new(), |n| i18n.t_args("convert-page-size", &[("n", &n), ("total", &n), ("size", &big)]));
        let info = height(ui, format!("{} · {pixels}", Format::Hdr.label()), half) + gap + height(ui, size, half).max(height(ui, pages, half));
        // The line of a name taken, two lines of it at least, and that of an extension.
        let taken = crate::theme::alert(i18n.t_plain("convert-exists", &[("name", "a name of thirty letters or so (2).jpeg")]));
        let lines = height(ui, taken, half).max(2.0 * height(ui, "X", half)) + gap + height(ui, other_ext_text(i18n, "jpeg", Format::Hdr), half);
        let (options, name) = self.measured(ui, w, original, half);
        // The titles of the images and the spaces between them and what is under them, to the end.
        let rest = 22.0 + 16.0 + info + BETWEEN + BETWEEN + name + gap + lines + 8.0;
        let options = options.min(all - rest - PANE_LEAST).max(2.0 * (ui.spacing().interact_size.y + gap));
        Room { pane: (all - rest - options).max(PANE_LEAST), info, options, name, lines }
    }

    /// The height of the options of the format that needs the most, and of the rows of the folder and
    /// of the name: drawn out of sight, once for the window and the file as they are.
    fn measured(&self, ui: &mut egui::Ui, w: &mut Window, original: &Original, half: f32) -> (f32, f32) {
        let pages = self.convert_page_count(w);
        let now = Measured { asked: w.asked, width: half, pages, frames: self.animated.contains(&w.path), options: 0.0, name: 0.0 };
        // Always the one child, or the ids of what comes after would change with it.
        at(ui, Rect::from_min_size(pos2(0.0, -1e5), vec2(half, 1e4)), "measured", |ui| {
            if let Some(m) = w.measured.as_ref().filter(|m| Measured { options: 0.0, name: 0.0, ..**m } == now) {
                return (m.options, m.name);
            }
            let (chosen, all_pages) = (w.options, std::mem::take(&mut w.all_pages));
            let (usual, others) = Format::listed();
            let mut options: f32 = 0.0;
            for f in usual.into_iter().chain(others) {
                // Each with every line it may have: exact copies said as such, the place kept.
                for exact in [false, true] {
                    w.options = Options { format: f, jpeg_lossless: exact, webp_lossless: exact, near_lossless: 100, pdf_lossless: exact, meta: Keep::All, ..chosen };
                    options = options.max(drawn(ui, (f.label(), exact), |ui| self.options_rows(ui, w, original)));
                }
            }
            (w.options, w.all_pages) = (chosen, all_pages);
            if original.large_meta() && !w.left_out.any() {
                options += ui.spacing().item_spacing.y + height(ui, self.left_out(crate::encoders::LeftOut { exif: true, xmp: true, iptc: true, pictures: false }), half);
            }
            let name = drawn(ui, ("name", false), |ui| {
                _ = folder::folder_row(ui, &self.i18n, "/", true);
                _ = name_row::name_row(ui, w, &self.i18n, half);
            });
            w.measured = Some(Measured { options, name, ..now });
            (options, name)
        })
    }

    /// The format, its options and what is to know of the new file.
    pub(super) fn options_rows(&self, ui: &mut egui::Ui, w: &mut Window, original: &Original) {
        let i18n = &self.i18n;
        format_ui::format_choice(ui, w, i18n);
        let image = &original.image;
        format_ui::format_options(ui, &mut w.options, image.color().has_alpha(), image.width().max(image.height()) > crate::encode::ICO_SIDE, i18n);
        format_ui::meta_options(ui, &mut w.options, (original, w.covered), i18n);
        if let Some(with) = &mut w.subtitles {
            ui.checkbox(with, i18n.t("save-frame-subtitles"));
        }
        self.pages_choice(ui, w);
        // A 3D model read otherwise than its file says (#179): the new file has it so.
        for line in crate::model::saved_lines(i18n, crate::source::name(&w.path), &original.notes) {
            ui.label(crate::theme::alert(line));
        }
        // Metadata too large for a JPEG (#217), for the file shown: kept, as its preview, while the
        // next one is made (the line came and went, SL2).
        if w.left_out.any() {
            ui.label(self.left_out(w.left_out));
        }
    }

    fn left_out(&self, parts: crate::encoders::LeftOut) -> egui::RichText {
        crate::theme::alert(self.i18n.t_args("convert-meta-too-large", &[("parts", &parts.parts(&self.i18n.t("list-and")))]))
    }

    /// Under the name, in `rect`: why the file was not written, that the name is taken, and that its
    /// extension is of another format.
    pub(super) fn under_name(&self, ui: &mut egui::Ui, w: &Window, rect: Rect) {
        // Of the name as typed in this frame, not of the one of before, which came in the line for a
        // frame at every letter (SCL, #445).
        let typed = crate::batch::typed_name(&w.name, w.options.format);
        let last = self.convert_dest(w).1;
        // Scrolled each on its own: an error read to its end leaves the lines after it at their start.
        column(ui, rect, if w.error.is_some() { "failed" } else { "taken" }, |ui| {
            if let Some(e) = &w.error {
                crate::error_bar::inline(ui, e);
            }
            // Its room is kept already: no need of the empty one `taken_line` leaves.
            if last != typed && !w.name.trim().is_empty() {
                _ = taken_line(ui, &self.i18n, ui.available_width(), &typed, Some(&last));
            }
            if let Some(ext) = other_ext(&typed, w.options.format) {
                ui.add(egui::Label::new(other_ext_text(&self.i18n, ext, w.options.format)).wrap());
            }
        });
    }
}

#[cfg(test)]
mod tests;
