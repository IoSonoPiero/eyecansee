//! Save as…: the page under its title. The preview (`split`) has all the room that grows; at its
//! right a panel says, from the top, what the new file is, its format, the options of that format,
//! where it goes, and saves it. The options grow down from the top, where the file goes and the
//! buttons stay at the bottom, with room kept for the lines that may come under the name: nothing
//! moves with the format, its options or the name (Piero, 24/12). In a low window only the options
//! scroll; in one lower still, everything but the buttons.

use eframe::egui;
use egui::{Rect, RichText, UiBuilder, pos2, vec2};

use super::format_ui::{before, format_choice, format_note, has_options, loss_note, meta_alerts, meta_row, wide};
use super::measures::{self, BETWEEN, GAP};
use super::name_row::{Press, other_ext, other_ext_text, taken_line};
use super::{Names, Window, folder, format_ui};
use crate::App;
use crate::encode::{Format, Original};
use crate::mipmap::Picture;

/// Under the page's last line.
const FOOT: f32 = 8.0;
/// Between the preview and what is written under it.
const UNDER: f32 = 6.0;
/// The room of the size of the new file, large.
const SIZE: f32 = 36.0;
/// The least width of what is said of the original beside the 100% box: with less, the box goes
/// under it.
const ORIGINAL_LEAST: f32 = 260.0;
/// Around what scrolls: the yellow of a line and the edge of the control with the keyboard go a
/// little out of its place, and were cut there.
const EDGE: f32 = 3.0;
/// The margin of the page, where the bar of the options goes: it takes nothing from them.
const MARGIN: f32 = 8.0;

/// What the page writes of the two images: their sizes in pixels and on disk (none without a file)
/// and the size the new one is compared with; the original itself, and the folder shown.
pub(super) struct Shown<'a> {
    pub original: &'a Original,
    pub pixels: String,
    pub saved: String,
    pub size: Option<u64>,
    pub compared: Option<u64>,
    pub folder: &'a str,
}

/// The height of `text` in a column `width` wide.
fn height(ui: &egui::Ui, text: impl Into<egui::WidgetText>, width: f32) -> f32 {
    text.into().into_galley(ui, Some(egui::TextWrapMode::Wrap), width, egui::TextStyle::Body).size().y
}

/// `text` as large as the rest, or a little smaller where that keeps it on one line `width` wide.
/// With not even the small letters enough, as large as the rest, on more lines.
fn on_one_line(ui: &egui::Ui, text: String, width: f32) -> RichText {
    let [most, least] = [egui::TextStyle::Body, egui::TextStyle::Small].map(|s| s.resolve(ui.style()).size);
    let wide = |size: f32| egui::WidgetText::from(RichText::new(&text).size(size)).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x;
    let mut sizes = std::iter::successors(Some(most), |size| Some(size - 0.5)).take_while(|size| *size >= least);
    let size = sizes.find(|size| wide(*size) <= width).unwrap_or(most);
    RichText::new(text).size(size)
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

/// `column` for the cards of the panel, as wide as `rect` with its bar or without: the bar goes in
/// the margin at their right.
fn cards(ui: &mut egui::Ui, rect: Rect, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    let room = Rect::from_min_max(rect.min - vec2(EDGE, 0.0), rect.max + vec2(MARGIN, 0.0));
    at(ui, room, id, |ui| {
        let area = egui::ScrollArea::vertical().id_salt(id).max_height(room.height()).min_scrolled_height(0.0).auto_shrink([false, false]);
        let style = ui.style().clone();
        let scroll = egui::style::ScrollStyle { bar_inner_margin: 2.0, bar_width: 6.0, ..egui::style::ScrollStyle::solid() };
        crate::grid_bar::bar_style(ui, scroll);
        area.show(ui, |ui| {
            ui.set_style(style.clone());
            egui::Frame::new().inner_margin(egui::Margin { left: EDGE as i8, ..Default::default() }).show(ui, |ui| {
                ui.set_width(rect.width());
                add(ui);
            });
            crate::confirm::follow_focus(ui);
        });
    });
}

/// What the margins of a card take, from side to side and from top to bottom.
fn margins(ui: &egui::Ui) -> egui::Vec2 {
    crate::theme::card(ui.visuals()).total_margin().sum()
}

fn bold(text: impl Into<String>) -> RichText {
    RichText::new(text).family(egui::FontFamily::Name(crate::BOLD.into()))
}

/// The two heights of the card of where the file goes: with nothing under the name, and the room
/// kept for the lines that may come there.
struct Place {
    card: f32,
    lines: f32,
}

impl App {
    /// The whole page under its title, and the button pressed.
    pub(super) fn save_page(&self, ui: &mut egui::Ui, w: &mut Window, s: &Shown, tex: &Picture) -> Option<Press> {
        let full = ui.available_rect_before_wrap();
        let full = Rect::from_min_max(full.min, pos2(full.right(), full.bottom() - FOOT));
        let panel = full.with_min_x(full.right() - measures::panel(full.width()));
        let left = full.with_max_x(panel.left() - GAP);
        // First the panel, as Tab goes: the format, its options, where, Save.
        let press = self.panel(ui, w, s, panel);
        let foot = self.original_foot(ui, w, s, left);
        self.split_view(ui, w, tex, left.with_max_y(left.bottom() - foot - UNDER));
        ui.advance_cursor_after_rect(full);
        press
    }

    /// Under the preview: what the original is, on its left, and the 100% box at its right, or under
    /// it in a narrow window. Its height.
    fn original_foot(&self, ui: &mut egui::Ui, w: &mut Window, s: &Shown, left: Rect) -> f32 {
        let i18n = &self.i18n;
        let title = i18n.t("convert-original");
        let mut text = self.original_line(w, &s.pixels);
        if let Some(size) = s.size {
            text = format!("{text} · {}", i18n.t_args("convert-file-size", &[("size", &self.human_size(size))]));
        }
        let actual = i18n.t("convert-actual-one");
        let row = ui.spacing().interact_size.y;
        let icon = ui.spacing().icon_width + ui.spacing().icon_spacing;
        let boxed = icon + wide(ui, &actual) + 2.0;
        let beside = left.width() - boxed - 2.0 * GAP >= ORIGINAL_LEAST;
        let room = if beside { left.width() - boxed - 2.0 * GAP } else { left.width() };
        let words = height(ui, format!("{title}   {text}"), room).max(row);
        let ticked = if beside { row } else { height(ui, actual.as_str(), room - icon).max(row) };
        let tall = if beside { words } else { words + ticked };
        let top = left.bottom() - tall;
        at(ui, Rect::from_min_size(pos2(left.left(), top), vec2(room, words)), "original", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.set_min_height(row);
                ui.label(bold(title));
                ui.label(text);
            });
        });
        let (place, to) = if beside {
            (Rect::from_min_size(pos2(left.right() - boxed, top), vec2(boxed, row)), egui::Layout::right_to_left(egui::Align::Center))
        } else {
            (Rect::from_min_size(pos2(left.left(), top + words), vec2(room, ticked)), egui::Layout::left_to_right(egui::Align::Center))
        };
        at(ui, place, "actual", |ui| ui.with_layout(to, |ui| ui.checkbox(&mut w.actual, actual)));
        tall
    }

    fn panel(&self, ui: &mut egui::Ui, w: &mut Window, s: &Shown, panel: Rect) -> Option<Press> {
        let row = ui.spacing().interact_size.y;
        let result = margins(ui).y + self.result_height(ui, w, panel.width() - margins(ui).x);
        let place = self.place_heights(ui, panel.width() - margins(ui).x);
        let buttons = panel.with_min_y(panel.bottom() - row);
        let part = |top: f32, tall: f32| Rect::from_min_size(pos2(panel.left(), top), vec2(panel.width(), tall));
        if let Some(options) = measures::middle(panel.height(), result, place.card + place.lines, row) {
            at(ui, part(panel.top(), result), "result", |ui| self.result_card(ui, w, s));
            cards(ui, part(panel.top() + result + BETWEEN, options), "options", |ui| self.format_cards(ui, w, s));
            let top = buttons.top() - BETWEEN - place.card - place.lines;
            at(ui, part(top, place.card + place.lines), "where", |ui| self.place_card(ui, w, s.folder, place.lines));
        } else {
            cards(ui, panel.with_max_y(buttons.top() - BETWEEN), "all", |ui| {
                self.result_card(ui, w, s);
                crate::theme::card_gap(ui);
                self.format_cards(ui, w, s);
                crate::theme::card_gap(ui);
                self.place_card(ui, w, s.folder, f32::INFINITY);
            });
        }
        self.save_cancel(ui, w, buttons)
    }

    /// The height of what is in the card of the new file: the same whatever is said there.
    fn result_height(&self, ui: &egui::Ui, w: &Window, inner: f32) -> f32 {
        let size = self.human_size(888 << 20);
        let pages = self.convert_page_count(w).map(|n| n.to_string()).map_or(0.0, |n| height(ui, self.i18n.t_args("convert-page-size", &[("n", &n), ("total", &n), ("size", &size)]), inner));
        ui.spacing().interact_size.y + 4.0 + pages.ceil().max(SIZE)
    }

    /// The card of the new file: its format and its pixels, and under them its size on disk, large,
    /// with how much of the original's that is.
    fn result_card(&self, ui: &mut egui::Ui, w: &Window, s: &Shown) {
        let row = ui.spacing().interact_size.y;
        crate::theme::plain_card(ui, ui.available_width(), |ui| {
            let inner = ui.available_width();
            let tall = self.result_height(ui, w, inner);
            ui.set_height(tall);
            ui.spacing_mut().item_spacing.y = 0.0;
            let line = |ui: &mut egui::Ui, tall: f32, add: &mut dyn FnMut(&mut egui::Ui)| {
                ui.allocate_ui_with_layout(vec2(inner, tall), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_size(vec2(inner, tall));
                    add(ui);
                });
            };
            line(ui, row, &mut |ui| {
                ui.label(bold(self.i18n.t("convert-result")));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.weak(format!("{} · {}", w.options.format.label(), s.saved)));
            });
            ui.add_space(4.0);
            line(ui, tall - row - 4.0, &mut |ui| self.result_size(ui, w, s, inner));
        });
    }

    /// The size of the new file, large, and at the end of its row how much of the original's it is;
    /// nothing if it failed.
    fn result_size(&self, ui: &mut egui::Ui, w: &Window, s: &Shown, inner: f32) {
        let i18n = &self.i18n;
        // Options changed, new file not made yet: the old size would pass for the new one (the user
        // saw 100 KB, saved, and got 150).
        if !w.result_ready() {
            if w.busy || w.grabbing || matches!(w.result, Some(Ok(_))) {
                ui.add(egui::Spinner::new().size(ui.text_style_height(&egui::TextStyle::Body)));
                ui.label(i18n.t("convert-calculating"));
            }
            return;
        }
        let Some(Ok((bytes, _))) = &w.result else { return };
        let (on_disk, strong) = (self.human_size(bytes.len() as u64), ui.visuals().strong_text_color());
        // Of all the pages only the one shown is made before Save (`pages`).
        if let Some(total) = self.convert_page_count(w).filter(|_| self.convert_whole(w)) {
            let text = i18n.t_args("convert-page-size", &[("n", &(w.at.unwrap_or(0) + 1).to_string()), ("total", &total.to_string()), ("size", &on_disk)]);
            ui.set_max_width(inner);
            ui.add(egui::Label::new(on_one_line(ui, text, inner).color(strong)).wrap());
            return;
        }
        ui.label(RichText::new(i18n.t_args("convert-file-size", &[("size", &on_disk)])).size(22.0).color(strong));
        if let Some(percent) = super::panes::ratio(bytes.len() as u64, s.compared) {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(i18n.t_args("convert-ratio", &[("percent", &percent.to_string())])));
        }
    }

    /// The cards of the format and of its options, and under them what is to know of the new file.
    fn format_cards(&self, ui: &mut egui::Ui, w: &mut Window, s: &Shown) {
        let i18n = &self.i18n;
        let width = ui.available_width();
        let cols = measures::columns(width - margins(ui).x, ui.spacing().item_spacing.x);
        crate::theme::titled_card(ui, width, &i18n.t("convert-format"), |ui| {
            format_choice(ui, w, cols, i18n);
            meta_row(ui, &mut w.options, s.original, cols, i18n);
            if let Some(with) = &mut w.subtitles {
                ui.checkbox(with, i18n.t("save-frame-subtitles"));
            }
        });
        // None for a format with nothing to choose: no empty card.
        if has_options(w.options.format) {
            crate::theme::card_gap(ui);
            let title = i18n.t_args("batch-format-options", &[("format", w.options.format.label())]);
            crate::theme::titled_card(ui, width, &title, |ui| {
                format_ui::options(ui, &mut w.options, s.original.image.color().has_alpha(), Names::Before(cols), i18n);
                self.pages_box(ui, w);
            });
        }
        let notes = self.notes(w, s.original);
        if !notes.is_empty() {
            let side = crate::theme::card(ui.visuals()).inner_margin.left;
            // Under the last line too: its yellow goes a point past the row, and at the end of what
            // scrolls it was cut there.
            egui::Frame::new().inner_margin(egui::Margin { left: side, right: side, top: 6, bottom: EDGE as i8 }).show(ui, |ui| {
                for n in notes {
                    ui.add(egui::Label::new(n).wrap());
                }
            });
        }
    }

    /// What is to know of the new file as chosen: in grey what the format does, in yellow what is
    /// left out.
    fn notes(&self, w: &Window, original: &Original) -> Vec<RichText> {
        let (i18n, o, image) = (&self.i18n, &w.options, &original.image);
        let big = image.width().max(image.height()) > crate::encode::ICO_SIDE;
        let grey = format_note(o, image.color().has_alpha(), big, i18n).into_iter().chain(loss_note(o, original, i18n));
        let mut yellow = meta_alerts(o, original, w, i18n);
        yellow.extend(self.pages_note(w));
        // A 3D model read otherwise than its file says (#179): the new file has it so.
        yellow.extend(crate::model::saved_lines(i18n, crate::source::name(&w.path), &original.notes));
        // The original without its end, or with metadata that cannot be read, known as what follows.
        yellow.extend(w.left_out.not_whole().map(|id| i18n.t(id)));
        // Metadata too large for a JPEG (#217), for the file shown: kept, as its preview, while the
        // next one is made (the line came and went, SL2).
        if w.left_out.any() {
            yellow.push(i18n.t_args("convert-meta-too-large", &[("parts", &w.left_out.parts(&i18n.t("list-and")))]));
        }
        grey.map(|t| RichText::new(t).weak()).chain(yellow.into_iter().map(crate::theme::alert)).collect()
    }

    /// The heights of the card of where the file goes, `inner` wide inside: the lines of a name taken,
    /// two lines of it at least, and of an extension of another format, both at once (Piero, 24/12).
    fn place_heights(&self, ui: &egui::Ui, inner: f32) -> Place {
        let i18n = &self.i18n;
        let (row, gap, line) = (ui.spacing().interact_size.y, ui.spacing().item_spacing.y, height(ui, "X", f32::INFINITY));
        let title = height(ui, bold("X"), f32::INFINITY) + 8.0;
        let taken = crate::theme::alert(i18n.t_plain("convert-exists", &[("name", "a name of thirty letters or so (2).jpeg")]));
        let lines = height(ui, taken, inner).max(2.0 * line) + gap + height(ui, other_ext_text(i18n, "jpeg", Format::Hdr), inner);
        Place { card: (margins(ui).y + title + 2.0 * (line + gap + row) + gap).ceil(), lines: (gap + LINES_FROM + lines).ceil() }
    }

    /// The folder and the name, each under what it is; then the lines under the name, for which the
    /// card grows down into the room kept for them, `room` at most.
    fn place_card(&self, ui: &mut egui::Ui, w: &mut Window, shown: &str, room: f32) {
        let i18n = &self.i18n;
        let name = |id| before(i18n, &i18n.t(id));
        crate::theme::titled_card(ui, ui.available_width(), &i18n.t("batch-where"), |ui| {
            let inner = ui.available_width();
            ui.label(name("convert-folder"));
            ui.horizontal(|ui| {
                let browse = i18n.t("batch-browse");
                // At the end of the field under it: it stays there whatever the folder.
                let address = inner - ui.spacing().item_spacing.x - wide(ui, &browse) - 2.0 * ui.spacing().button_padding.x;
                ui.scope(|ui| {
                    ui.set_width(address);
                    folder::address_line(ui, shown);
                });
                w.browse |= ui.add_enabled(w.saving.is_none(), egui::Button::new(browse)).clicked();
            });
            let label = ui.label(name("convert-name"));
            ui.add(egui::TextEdit::singleline(&mut w.name).id_salt("save-as-name").desired_width(f32::INFINITY)).labelled_by(label.id);
            self.under_name(ui, w, room - ui.spacing().item_spacing.y - LINES_FROM);
        });
    }

    /// Under the name that it is taken, and that its extension is of another format, in at most
    /// `room`; longer, they scroll.
    fn under_name(&self, ui: &mut egui::Ui, w: &Window, room: f32) {
        let i18n = &self.i18n;
        // Of the name as typed in this frame, not of the one of before, which came in the line for a
        // frame at every letter (SCL, #445).
        let typed = crate::batch::typed_name(&w.name, w.options.format);
        let last = Some(self.convert_dest(w).1).filter(|last| *last != typed && !w.name.trim().is_empty());
        let taken = last.as_ref().map(|last| crate::theme::alert(i18n.t_plain("convert-exists", &[("name", last)])));
        let ext = other_ext(&typed, w.options.format).map(|ext| other_ext_text(i18n, ext, w.options.format));
        let (inner, gap) = (ui.available_width(), ui.spacing().item_spacing.y);
        let need: Vec<f32> = taken.into_iter().chain(ext.clone()).map(|t| height(ui, t, inner)).collect();
        if need.is_empty() {
            return;
        }
        let tall = (need.iter().sum::<f32>() + gap * (need.len() - 1) as f32).min(room);
        ui.add_space(LINES_FROM);
        let under = Rect::from_min_size(ui.cursor().min, vec2(inner, tall));
        column(ui, under, "taken", |ui| {
            if let Some(last) = &last {
                _ = taken_line(ui, i18n, ui.available_width(), &typed, Some(last));
            }
            if let Some(ext) = ext {
                ui.add(egui::Label::new(ext).wrap());
            }
        });
        ui.allocate_space(under.size());
    }

    /// Save and Cancel at the right end of `rect`: the one pressed. The sign of the work while saving
    /// goes before them, and moves neither.
    fn save_cancel(&self, ui: &mut egui::Ui, w: &Window, rect: Rect) -> Option<Press> {
        // Also while the folder chosen has not answered: until then the file would go beside the original.
        let waits = w.saving.is_some() || w.opening.is_some();
        let ready = w.result_ready() && !waits && !w.name.trim().is_empty() && !w.name.contains(['/', '\\']);
        at(ui, rect, "buttons", |ui| {
            let (save, cancel) = (self.i18n.t("convert-save"), self.i18n.t("convert-cancel"));
            ui.horizontal(|ui| {
                let (gap, pad, spinner) = (ui.spacing().item_spacing.x, ui.spacing().button_padding.x, ui.spacing().interact_size.y);
                let before = rect.width() - wide(ui, &save) - wide(ui, &cancel) - 4.0 * pad - gap;
                ui.add_space(before - if waits { spinner + gap } else { 0.0 });
                if waits {
                    ui.add(egui::Spinner::new().size(spinner));
                }
                let mut press = None;
                if ui.add_enabled(ready, crate::theme::main_button(ui, save)).clicked() {
                    press = Some(Press::Save);
                }
                // Not while the file is being written: it would be written all the same.
                if ui.add_enabled(w.saving.is_none(), egui::Button::new(cancel)).clicked() {
                    press = Some(Press::Cancel);
                }
                press
            })
            .inner
        })
    }
}

/// From the field of the name to the first line under it, over the space between two rows.
const LINES_FROM: f32 = 2.0;

#[cfg(test)]
pub(super) mod tests;
