//! Save as…: what is under the two images. In a wide window the card of the format under both of
//! them, on two columns, and at its right where the file goes, with Save and Cancel under it; in a
//! narrower one the format under the new image and the rest under the original. Every part has a
//! place that depends only on the window and on the file opened: room is kept for the format with
//! the most options and for the line of a name taken, and what needs more than that scrolls in its
//! own place. So no field, button or image moves with the format, its options or the name.

use eframe::egui;
use egui::{Rect, RichText, UiBuilder, pos2, vec2};

use super::format_ui::{before, format_choice, format_note, loss_note, meta_alerts, meta_row, named, rare_names, rare_options, usual_options, wide};
use super::name_row::{Press, other_ext, other_ext_text, taken_line};
use super::{GAP, Names, Window, folder};
use crate::App;
use crate::confirm::LIST_WIDTH;
use crate::encode::{Format, Original};

/// The page is this wide in a window of 1200 points: from here the format goes under both images.
const WIDE: f32 = 1184.0;
/// Rows of options with room of their own: a TIFF of several pages as PDF in the wide card, a JPEG
/// with its options open in the other.
const WIDE_ROWS: usize = 7;
const NARROW_ROWS: usize = 9;
/// The least height of the images, as before the cards: lower than this window, the cards shrink.
const PANE_LEAST: f32 = 120.0;
/// The room of the page's last line, under the cards.
const FOOT: f32 = 8.0;
/// Between two parts, one under the other or side by side.
const BETWEEN: f32 = 8.0;
/// Between what is said of the images and the cards.
const ABOVE: f32 = 6.0;
/// The column of the names, in the wide card and at most in the narrow one.
const WIDE_NAMES: f32 = 124.0;
const NARROW_NAMES: f32 = 148.0;
/// Around what scrolls: the yellow of a line and the edge of the control with the keyboard go a
/// little out of its place, and were cut there.
const EDGE: f32 = 3.0;
/// The field of the name is never wider than this.
const NAME_MOST: f32 = 420.0;

/// What the page writes of the two images: their sizes in pixels and on disk (none without a file)
/// and the size the new one is compared with; the picture itself, and the folder shown.
pub(super) struct Shown<'a> {
    pub original: &'a Original,
    pub pixels: String,
    pub saved: String,
    pub size: Option<u64>,
    pub compared: Option<u64>,
    pub folder: &'a str,
}

/// The heights of the parts under the images.
pub(super) struct Below {
    wide: bool,
    half: f32,
    /// The lines on the two images.
    info: f32,
    /// The card of where the file goes.
    place: f32,
    /// The cards, with the buttons.
    band: f32,
}

/// `n` rows of controls, one under the other.
fn rows(ui: &egui::Ui, n: usize) -> f32 {
    let s = ui.spacing();
    n as f32 * (s.interact_size.y + s.item_spacing.y) - s.item_spacing.y
}

/// What a card takes around its rows: its margins and its title.
fn around(ui: &egui::Ui) -> f32 {
    let title = RichText::new("X").family(egui::FontFamily::Name(crate::BOLD.into()));
    crate::theme::card(ui.visuals()).total_margin().sum().y + height(ui, title, f32::INFINITY) + 8.0
}

/// The height of `text` in a column `width` wide.
fn height(ui: &egui::Ui, text: impl Into<egui::WidgetText>, width: f32) -> f32 {
    text.into().into_galley(ui, Some(egui::TextWrapMode::Wrap), width, egui::TextStyle::Body).size().y
}

/// `add` drawn in `rect`, which takes no room of `ui`, with ids of its own whatever is drawn before.
fn at<R>(ui: &mut egui::Ui, rect: Rect, id: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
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

/// A card that fills `rect`, a little lighter than the page, with `add` in what its title leaves.
fn card<R>(ui: &mut egui::Ui, rect: Rect, title: &str, add: impl FnOnce(&mut egui::Ui, Rect) -> R) -> R {
    at(ui, rect, title, |ui| {
        ui.visuals_mut().panel_fill = ui.visuals().window_fill;
        let under = crate::theme::card(ui.visuals()).total_margin().bottom;
        crate::theme::titled_card(ui, rect.width(), title, |ui| {
            let from = ui.cursor().min;
            let room = Rect::from_min_max(from, pos2(from.x + ui.available_width(), rect.bottom() - under));
            let r = add(ui, room);
            ui.advance_cursor_after_rect(room);
            r
        })
    })
}

impl App {
    /// The places of what is under the images, in the room `ui` has for the whole page.
    pub(super) fn below(&self, ui: &egui::Ui, w: &Window, s: &Shown) -> Below {
        let i18n = &self.i18n;
        let (room, gap) = (ui.available_size(), ui.spacing().item_spacing.y);
        let (wide, half) = (room.x + 0.5 >= WIDE, (room.x - GAP) / 2.0);
        // The longest that may be written of the new file, so that another format moves nothing.
        let tall = |text: &str| height(ui, text, half);
        let most = |id: &str, args: &[(&str, &str)]| tall(&i18n.t_args(id, args));
        let size = format!("{} ({})", i18n.t_args("convert-file-size", &[("size", &self.human_size(888 << 20))]), i18n.t_args("convert-ratio", &[("percent", "8888")]));
        let pages = self.convert_page_count(w).map_or(0.0, |n| most("convert-page-size", &[("n", &n.to_string()), ("total", &n.to_string()), ("size", &self.human_size(888 << 20))]));
        let new = tall(&format!("{} · {}", Format::Hdr.label(), s.pixels)) + tall(&size).max(pages);
        let info = gap + new.max(tall(&self.original_line(w, &s.pixels)) + tall(&size));
        let around = around(ui);
        let inner = if wide { (room.x / 3.0).round() } else { half } - crate::theme::card(ui.visuals()).total_margin().sum().x;
        // The folder, the name, the line of a name taken, two lines of it at least, and that of an
        // extension of another format: both at once (Piero, 24/12).
        let line = crate::theme::alert(i18n.t_plain("convert-exists", &[("name", "a name of thirty letters or so (2).jpeg")]));
        let taken = height(ui, line, inner).max(2.0 * height(ui, "X", f32::INFINITY));
        let fields = if self.place_names(ui, inner) > 0.0 { rows(ui, 2) } else { rows(ui, 4) };
        let ext = height(ui, other_ext_text(i18n, "jpeg", Format::Hdr), inner);
        let row = ui.spacing().interact_size.y;
        let sizes = |place: f32| {
            if wide {
                (place, around + rows(ui, WIDE_ROWS), place + BETWEEN + row)
            } else {
                let words = 2.0 * (gap + height(ui, "X", f32::INFINITY));
                (place, around + rows(ui, NARROW_ROWS) + words, row + BETWEEN + place + BETWEEN + row + BETWEEN + words)
            }
        };
        // In a low window the cards give up room, down to what Save needs, before it goes out of it;
        // the lines under the name then scroll.
        let left = room.y - self::images(ui, PANE_LEAST) - info - ABOVE - FOOT;
        let both = around + fields + gap + taken + gap + ext;
        let (place, full, least) = Some(sizes(both)).filter(|s| s.2 <= left).unwrap_or_else(|| sizes(both - gap - ext));
        Below { wide, half, info, place, band: full.min(left).max(least) }
    }

    /// The column of the names in the card of where the file goes, `inner` wide: 0 with no room for it.
    fn place_names(&self, ui: &egui::Ui, inner: f32) -> f32 {
        let col = ["convert-folder", "convert-name"].map(|id| wide(ui, &before(&self.i18n, &self.i18n.t(id)))).into_iter().fold(0.0, f32::max).ceil();
        if inner - col < 170.0 { 0.0 } else { col }
    }

    /// Everything under the images; the button pressed.
    pub(super) fn under_images(&self, ui: &mut egui::Ui, w: &mut Window, s: &Shown, b: &Below) -> Option<Press> {
        let (from, width) = (ui.cursor().min, ui.available_width());
        let right = from.x + b.half + GAP;
        let info = vec2(b.half, b.info);
        at(ui, Rect::from_min_size(from, info), "original", |ui| self.original_info(ui, w, &s.pixels, s.size));
        at(ui, Rect::from_min_size(pos2(right, from.y), info), "result", |ui| self.result_info(ui, w, &s.saved, s.compared));
        let band = Rect::from_min_size(pos2(from.x, from.y + b.info + ABOVE), vec2(width, b.band));
        let row = ui.spacing().interact_size.y;
        let title = |id| self.i18n.t(id);
        let press = if b.wide {
            self.actual_box(ui, w, self.actual_place(ui, w, s, Rect::from_min_size(from, info)), true);
            // As wide as in the drawings Piero chose: a third of the page for where the file goes.
            let side = band.right() - (width / 3.0).round();
            card(ui, Rect::from_min_max(band.min, pos2(side - BETWEEN, band.bottom())), &title("convert-format"), |ui, room| self.format_wide(ui, w, s.original, room));
            let place = Rect::from_min_max(pos2(side, band.top()), pos2(band.right(), band.bottom() - row - BETWEEN));
            card(ui, place, &title("batch-where"), |ui, room| self.place_rows(ui, w, s.folder, room, true));
            self.save_cancel(ui, w, Rect::from_min_max(pos2(side, band.bottom() - row), band.max), true)
        } else {
            // First the format, as Tab goes: the rest is chosen after it.
            card(ui, Rect::from_min_max(pos2(right, band.top()), band.max), &title("convert-format"), |ui, room| self.format_narrow(ui, w, s.original, room));
            let part = |top: f32, high: f32| Rect::from_min_size(pos2(band.left(), top), vec2(b.half, high));
            self.actual_box(ui, w, part(band.top(), row), false);
            let place = part(band.top() + row + BETWEEN, b.place);
            card(ui, place, &title("batch-where"), |ui, room| self.place_rows(ui, w, s.folder, room, false));
            let buttons = part(place.bottom() + BETWEEN, row);
            let press = self.save_cancel(ui, w, buttons, false);
            if let Some(e) = &w.error {
                let under = Rect::from_min_max(buttons.left_bottom() + vec2(0.0, BETWEEN), pos2(buttons.right(), band.bottom()));
                column(ui, under, "error", |ui| _ = crate::error_bar::inline(ui, e));
            }
            press
        };
        ui.advance_cursor_after_rect(band);
        press
    }

    /// Where the 100% box goes in a wide window: at the end of the line with the size in pixels, or
    /// of the line under it when that one is long (a photo turned in the viewer).
    fn actual_place(&self, ui: &egui::Ui, w: &Window, s: &Shown, info: Rect) -> Rect {
        let (line, row) = (height(ui, "X", f32::INFINITY), ui.spacing().interact_size.y);
        let around = ui.spacing().icon_width + ui.spacing().icon_spacing + 2.0 * GAP;
        let fits = wide(ui, &self.original_line(w, &s.pixels)) + around + wide(ui, &self.i18n.t("convert-actual")) <= info.width();
        let middle = info.top() + line / 2.0 + if fits { 0.0 } else { line + ui.spacing().item_spacing.y };
        Rect::from_min_max(pos2(info.left(), middle - row / 2.0), pos2(info.right(), middle + row / 2.0))
    }

    /// The box to see both images at 100%.
    fn actual_box(&self, ui: &mut egui::Ui, w: &mut Window, rect: Rect, right: bool) {
        let to = if right { egui::Layout::right_to_left(egui::Align::Center) } else { egui::Layout::left_to_right(egui::Align::Center) };
        at(ui, rect, "actual", |ui| ui.with_layout(to, |ui| ui.checkbox(&mut w.actual, self.i18n.t("convert-actual"))));
    }

    /// The format, its metadata and the options always in view.
    fn format_rows(&self, ui: &mut egui::Ui, w: &mut Window, original: &Original, col: f32) {
        let i18n = &self.i18n;
        format_choice(ui, w, col, i18n);
        meta_row(ui, &mut w.options, original, col, i18n);
        usual_options(ui, &mut w.options, original.image.color().has_alpha(), Names::Before(col), i18n);
        if let Some(with) = &mut w.subtitles {
            ui.checkbox(with, i18n.t("save-frame-subtitles"));
        }
        self.pages_box(ui, w);
    }

    /// "JPEG options": the row that opens those seldom changed, `indent`ed under it in one column.
    fn rare_rows(&self, ui: &mut egui::Ui, w: &mut Window, col: Option<f32>) {
        let Some(name) = rare_names(w.options.format) else { return };
        let i18n = &self.i18n;
        let title = i18n.t_args("batch-format-options", &[("format", w.options.format.label())]);
        let header = egui::CollapsingHeader::new(title).id_salt("save-as-options");
        match col {
            Some(col) => {
                let col = (col - ui.spacing().indent).max(0.0);
                header.show(ui, |ui| rare_options(ui, &mut w.options, Names::Before(col), i18n));
            }
            None => {
                let col = wide(ui, &before(i18n, &i18n.t(name))).ceil();
                header.show_unindented(ui, |ui| rare_options(ui, &mut w.options, Names::Before(col), i18n));
            }
        }
    }

    fn format_wide(&self, ui: &mut egui::Ui, w: &mut Window, original: &Original, room: Rect) {
        // The names, and beside them the longest list, that of the metadata.
        let half = room.left() + (room.width() * 0.543).round();
        column(ui, Rect::from_min_max(room.min, pos2(half, room.bottom())), "format", |ui| self.format_rows(ui, w, original, WIDE_NAMES));
        let rest = Rect::from_min_max(pos2(half + GAP, room.top()), room.max);
        self.with_notes(ui, w, original, rest, |ui, w| self.rare_rows(ui, w, None));
    }

    fn format_narrow(&self, ui: &mut egui::Ui, w: &mut Window, original: &Original, room: Rect) {
        // What a list leaves; with less than the short names need, every name goes above.
        let col = (room.width() - LIST_WIDTH - 2.0 * GAP).min(NARROW_NAMES);
        let col = if col < 80.0 { 0.0 } else { col };
        self.with_notes(ui, w, original, room, |ui, w| {
            self.format_rows(ui, w, original, col);
            self.rare_rows(ui, w, Some(col));
        });
    }

    /// `rows` in `room`, with what is to know of the new file at its bottom, in sight while the rows
    /// above scroll: three of these stay at least, and then the sentences scroll too.
    fn with_notes(&self, ui: &mut egui::Ui, w: &mut Window, original: &Original, room: Rect, rows: impl FnOnce(&mut egui::Ui, &mut Window)) {
        let gap = ui.spacing().item_spacing.y;
        let most = room.height() - self::rows(ui, 3);
        let top = |ui: &egui::Ui, notes: &[RichText]| {
            let tall: f32 = notes.iter().map(|n| gap + height(ui, n.clone(), room.width())).sum();
            room.bottom() - tall.ceil().min(most)
        };
        let above = top(ui, &self.notes(w, original));
        column(ui, Rect::from_min_max(room.min, pos2(room.right(), above)), "options", |ui| rows(ui, w));
        // Of the options as they are now.
        let notes = self.notes(w, original);
        if notes.is_empty() {
            return;
        }
        let under = Rect::from_min_max(pos2(room.left(), top(ui, &notes) + gap), room.max);
        column(ui, under, "notes", |ui| {
            for n in notes {
                ui.add(egui::Label::new(n).wrap());
            }
        });
    }

    /// What is to know of the new file as chosen: in grey what the format does, in yellow what is
    /// left out.
    fn notes(&self, w: &Window, original: &Original) -> Vec<RichText> {
        let (i18n, o, image) = (&self.i18n, &w.options, &original.image);
        let big = image.width().max(image.height()) > crate::encode::ICO_SIDE;
        let grey = format_note(o, image.color().has_alpha(), big, i18n).into_iter().chain(loss_note(o, original, i18n));
        let mut yellow = meta_alerts(o, original, w.covered, i18n);
        yellow.extend(self.pages_note(w));
        // A 3D model read otherwise than its file says (#179): the new file has it so.
        yellow.extend(crate::model::saved_lines(i18n, crate::source::name(&w.path), &original.notes));
        // Metadata too large for a JPEG (#217), for the file shown: kept, as its preview, while the
        // next one is made (the line came and went, SL2).
        if w.left_out.any() {
            yellow.push(i18n.t_args("convert-meta-too-large", &[("parts", &w.left_out.parts(&i18n.t("list-and")))]));
        }
        grey.map(|t| RichText::new(t).weak()).chain(yellow.into_iter().map(crate::theme::alert)).collect()
    }

    /// The folder, the name and under them, in the room left, that the name is taken; in a wide
    /// window also why the file was not written (`error`).
    fn place_rows(&self, ui: &mut egui::Ui, w: &mut Window, shown: &str, room: Rect, error: bool) {
        let i18n = &self.i18n;
        let name = |id| before(i18n, &i18n.t(id));
        let (gap, pad) = (ui.spacing().item_spacing.x, ui.spacing().button_padding.x);
        let col = self.place_names(ui, room.width());
        let field = (room.width() - if col > 0.0 { col + gap } else { 0.0 }).min(NAME_MOST);
        let browse = i18n.t("batch-browse");
        // At the end of the field under it: it stays there whatever the folder.
        let address = field - gap - wide(ui, &browse) - 2.0 * pad;
        w.browse |= named(ui, col, field, name("convert-folder"), |ui, _| {
            ui.scope(|ui| {
                ui.set_width(address);
                folder::address_line(ui, shown);
            });
            ui.add_enabled(!w.saving, egui::Button::new(browse)).clicked()
        });
        named(ui, col, field, name("convert-name"), |ui, label| {
            let text = egui::TextEdit::singleline(&mut w.name).id_salt("save-as-name").desired_width(f32::INFINITY);
            ui.scope(|ui| {
                ui.set_width(field);
                ui.add(text).labelled_by(label.id);
            });
        });
        // Of the name as typed in this frame, not of the one of before, which came in the line for a
        // frame at every letter (SCL, #445).
        let typed = crate::batch::typed_name(&w.name, w.options.format);
        let last = self.convert_dest(w).1;
        let taken = last != typed && !w.name.trim().is_empty();
        let under = Rect::from_min_max(pos2(room.left(), ui.cursor().top()), room.max);
        let failed = w.error.as_ref().filter(|_| error);
        // Scrolled each on its own: an error read to its end leaves the lines after it at their start.
        column(ui, under, if failed.is_some() { "failed" } else { "taken" }, |ui| {
            if let Some(e) = failed {
                crate::error_bar::inline(ui, e);
            }
            // Its room is kept by the card: no need of the empty one `taken_line` leaves.
            if taken {
                _ = taken_line(ui, i18n, ui.available_width(), &typed, Some(&last));
            }
            if let Some(ext) = other_ext(&typed, w.options.format) {
                ui.add(egui::Label::new(other_ext_text(i18n, ext, w.options.format)).wrap());
            }
        });
    }

    /// Save and Cancel in `rect`, at its right end or its left: the one pressed. The sign of the work
    /// while saving goes beside them, on the side with room.
    fn save_cancel(&self, ui: &mut egui::Ui, w: &Window, rect: Rect, right: bool) -> Option<Press> {
        let (save, cancel) = (self.i18n.t("convert-save"), self.i18n.t("convert-cancel"));
        let ready = w.result_ready() && !w.saving && !w.name.trim().is_empty() && !w.name.contains(['/', '\\']);
        at(ui, rect, "buttons", |ui| {
            ui.horizontal(|ui| {
                let (gap, pad, spinner) = (ui.spacing().item_spacing.x, ui.spacing().button_padding.x, ui.spacing().interact_size.y);
                if right {
                    let before = rect.width() - wide(ui, &save) - wide(ui, &cancel) - 4.0 * pad - gap;
                    ui.add_space(before - if w.saving { spinner + gap } else { 0.0 });
                    if w.saving {
                        ui.spinner();
                    }
                }
                let mut press = None;
                if ui.add_enabled(ready, crate::theme::main_button(ui, save)).clicked() {
                    press = Some(Press::Save);
                }
                // Not while the file is being written: it would be written all the same.
                if ui.add_enabled(!w.saving, egui::Button::new(cancel)).clicked() {
                    press = Some(Press::Cancel);
                }
                if w.saving && !right {
                    ui.spinner();
                }
                press
            })
            .inner
        })
    }
}

/// The height of the two images, `pane` tall, with their titles and the space under them.
fn images(ui: &egui::Ui, pane: f32) -> f32 {
    super::panes::TITLE + pane + 2.0 * ui.spacing().item_spacing.y + super::UNDER_IMAGES
}

impl Below {
    /// The size of each image in the room `ui` has: what the parts under them leave.
    pub(super) fn pane(&self, ui: &egui::Ui) -> egui::Vec2 {
        let left = ui.available_height() - images(ui, 0.0) - self.info - ABOVE - self.band - FOOT;
        vec2(self.half, left.max(PANE_LEAST))
    }
}

#[cfg(test)]
mod tests;
