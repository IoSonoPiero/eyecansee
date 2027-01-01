//! EyeCanSee's print window (#385, PS4), before the system's: the preview of a sheet on the paper
//! of the last print, how the pictures go on it, and which sheets print. The printer and the paper
//! are chosen after it, in the system's window, and the window says so. This file draws, and says
//! what was asked (`Answer`); the sheets of the preview are made by `preview`, the print by `app`.
//!
//! One of the windows with fields (`confirm::other_forms`): with nothing focused Enter and Esc come
//! as `App::key_answer`, for `ID`.

use eframe::egui::{self, Color32, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, vec2};

use super::LONG;
use super::options::{Choices, Paper, Which, parse_ranges};
use super::preview::Preview;
use crate::ask_look;
use crate::confirm::{self, FollowArea, FollowList};
use crate::i18n::I18n;
use crate::icons::{self, Line};
use crate::print_layout::{POINTS_PER_INCH, Placed, Position, Sheet, natural_dpi, page_at};
use crate::settings::PrintScaling;
use crate::theme::{card_gap, plain_card, titled_card};

/// The window's name for the keys (`confirm::answer`).
pub(super) const ID: &str = "print";

/// The width of the choices, at the right of the preview, and the room between the two.
const CHOICES: f32 = 340.0;
const GAP: f32 = 20.0;
/// The most a margin can be, in millimetres: beyond it the layout has its own limit, by the paper.
const MOST_MARGIN_MM: f32 = 100.0;
/// A cell of the nine positions, and the room between two.
const CELL: f32 = 20.0;

/// The window while it is open.
pub(crate) struct Window {
    pub(crate) choices: Choices,
    pub(crate) which: Which,
    /// The sheet shown (from 0), and how many there are.
    pub(crate) sheet: usize,
    pub(crate) sheets: usize,
    /// `sheet`, once made (`preview::preview`).
    pub(crate) preview: Option<Preview>,
    /// The sheet the viewer shows (from 0), when it is a page of a file with more: `Which::Current`.
    current: Option<usize>,
    /// Whether there are images (or pages of TIFFs) and PDFs' pages among the sheets: each has its
    /// scaling.
    images: bool,
    pdfs: bool,
    /// `sheet` could not be read.
    unreadable: bool,
    picture: Option<TextureHandle>,
    /// The ranges as typed, kept while another choice is on.
    typed: String,
    /// The field of the ranges takes the keyboard.
    to_field: bool,
    /// Print was greyed out in the pass before.
    was_off: bool,
    /// Sizes in inches, where the system is in the English of the United States.
    inches: bool,
}

/// What was asked of the window in a pass.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Answer {
    None,
    /// Another sheet to show, from 0 (already in `Window::sheet`): `Window::came` once made.
    Show(usize),
    Print,
    Cancel,
}

impl Window {
    /// Opened on the sheet the viewer shows (`current`, which `Which::Current` needs), or on the
    /// first. `images`, `pdfs`: whether the print has some of each.
    pub(super) fn new(choices: Choices, which: Which, sheets: usize, current: Option<usize>, (images, pdfs): (bool, bool)) -> Window {
        let inches = sys_locale::get_locale().is_some_and(|l| american(&l));
        let sheet = current.unwrap_or(0);
        let typed = if let Which::Ranges(text) = &which { text.clone() } else { String::new() };
        Window { choices, which, sheet, sheets, preview: None, current, images, pdfs, unreadable: false, picture: None, typed, to_field: false, was_off: false, inches }
    }

    /// Sheet `sheet` was made, or cannot be read (`None`); one no longer shown is dropped.
    pub(super) fn came(&mut self, sheet: usize, made: Option<Preview>) {
        if sheet == self.sheet {
            (self.unreadable, self.preview, self.picture) = (made.is_none(), made, None);
        }
    }

    /// Print can be pressed: some sheet is chosen.
    pub(super) fn ready(&self) -> bool {
        self.chosen().is_some()
    }

    /// How many sheets print; `None` while the ranges are not written in full.
    fn chosen(&self) -> Option<usize> {
        match &self.which {
            Which::All => Some(self.sheets),
            Which::Current => self.current.map(|_| 1),
            Which::Ranges(text) if unfinished(text) => None,
            Which::Ranges(text) => parse_ranges(text, self.sheets).map(|s| s.len()),
        }
    }

    fn show(&mut self, sheet: usize) -> Answer {
        (self.sheet, self.preview, self.picture, self.unreadable) = (sheet, None, None, false);
        Answer::Show(sheet)
    }
}

/// A range without its end ("3-") is one still being written, though `parse_ranges` takes it as
/// "to the last": Enter there would print hundreds of sheets nobody asked for.
fn unfinished(text: &str) -> bool {
    text.split(',').any(|part| part.trim().ends_with('-'))
}

fn american(locale: &str) -> bool {
    locale.replace('_', "-").to_ascii_lowercase().starts_with("en-us")
}

pub(super) fn draw(ctx: &egui::Context, w: &mut Window, i18n: &I18n, paper: &Paper) -> Answer {
    let screen = ctx.content_rect().size();
    let width = (screen.x - 56.0).clamp(CHOICES + GAP + 200.0, CHOICES + GAP + 380.0);
    // An open list has its own keys, and a button or a list with the keyboard its own Enter.
    // Another window over it (a message, the ✕'s question) has the keys.
    let list = egui::Popup::is_any_open(ctx) || !confirm::on_top(ctx, ID);
    let enter = !list && (!ctx.egui_wants_keyboard_input() || ctx.text_edit_focused()) && ctx.input(|i| i.key_pressed(egui::Key::Enter));
    let esc = !list && ctx.input(|i| i.key_pressed(egui::Key::Escape));
    ask_look::modal_at(ctx, ID, width, |ui| {
        ask_look::heading(ui, &i18n.t("print-win-title"));
        ui.add_space(10.0);
        // Everything but the choices is always in sight, also in a window as low as can be.
        let room = (screen.y - 210.0).max(80.0);
        let area = egui::ScrollArea::vertical().id_salt("print-body").max_height(room).auto_shrink([false, true]);
        let (shown, left) = area.show_follow(ui, |ui| body(ui, w, i18n, paper, room)).inner;
        ui.add_space(8.0);
        let about = i18n.t_args("print-win-paper", &[("paper", &paper_name(paper, w.inches, i18n))]);
        ui.add(egui::Label::new(egui::RichText::new(about).color(crate::theme::faint(ui.visuals()))).wrap());
        let pressed = buttons(ui, w, i18n);
        if esc {
            return Answer::Cancel;
        }
        if enter && w.ready() {
            return Answer::Print;
        }
        // Enter in a field with Print greyed out: the field keeps the keyboard, not Cancel.
        if let Some(field) = left.filter(|_| enter) {
            ui.memory_mut(|m| m.request_focus(field));
        }
        pressed.unwrap_or(shown)
    })
}

/// Print and Cancel.
fn buttons(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) -> Option<Answer> {
    let off = !w.ready();
    // On again: Enter is Print's, not of Cancel, which took the highlight meanwhile; a field, or
    // another control, keeps the keyboard.
    if std::mem::replace(&mut w.was_off, off) && !off {
        crate::confirm::keyboard_off_buttons(ui.ctx());
    }
    let why = off.then(|| range_hint(w, i18n));
    let labels = [(i18n.t("menu-print"), !off), (i18n.t("delete-no"), true)];
    ask_look::buttons(ui, ID, &labels, 0, &[why]).map(|i| if i == 0 { Answer::Print } else { Answer::Cancel })
}

/// The preview at the left, the choices at its right: a card for how the pictures go on the sheets,
/// and with more than one sheet a card for which of them print. The sheet asked for, and the field
/// that Enter left.
fn body(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, paper: &Paper, room: f32) -> (Answer, Option<egui::Id>) {
    let wide = ui.available_width() - CHOICES - GAP;
    let mut asked = Answer::None;
    let mut left = None;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.vertical(|ui| {
            ui.set_width(wide);
            ui.spacing_mut().item_spacing.x = 8.0;
            asked = preview(ui, w, i18n, paper, vec2(wide, (room - 60.0).clamp(150.0, 400.0)));
        });
        ui.add_space(GAP);
        ui.vertical(|ui| {
            ui.set_width(CHOICES);
            ui.spacing_mut().item_spacing.x = 8.0;
            left = plain_card(ui, CHOICES, |ui| layout_choices(ui, w, i18n));
            if w.sheets > 1 {
                card_gap(ui);
                left = titled_card(ui, CHOICES, &i18n.t("print-win-which"), |ui| sheet_choices(ui, w, i18n)).or(left);
            }
        });
    });
    (asked, left)
}

/// The sheet on its paper, its size, and the buttons to the ones beside it.
fn preview(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, paper: &Paper, size: egui::Vec2) -> Answer {
    let (rect, r) = ui.allocate_exact_size(size, Sense::hover());
    let n = i18n.t_args("print-win-sheet", &[("n", &(w.sheet + 1).to_string()), ("total", &w.sheets.to_string())]);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &n));
    ui.painter().rect_filled(rect, 4.0, crate::theme::stage(ui.visuals()));
    let layout = w.preview.as_ref().and_then(|p| page_at(&p.item, &paper.sheet(), &w.choices.layout(p.pdf)));
    if w.preview.is_none() && !w.unreadable {
        // Without its paper, upright until the picture says how it lies: it turned when a wide one came.
        egui::Spinner::new().paint_at(ui, Rect::from_center_size(rect.center(), vec2(28.0, 28.0)));
    } else {
        let (sheet, on) = paper_rect(rect.shrink(10.0), &layout.map_or(paper.sheet(), |(sheet, _)| sheet));
        ui.painter().rect_filled(on, 0.0, Color32::WHITE);
        if let (Some((sheet_of, placed)), Some(p)) = (layout, &w.preview) {
            let picture = w.picture.get_or_insert_with(|| ui.ctx().load_texture("print-preview", p.thumb.clone(), TextureOptions::LINEAR));
            paint_sheet(ui, on, sheet, &sheet_of, &placed, picture.id());
        } else {
            // Black on the paper, white in both themes.
            let text = i18n.t("pages-unreadable");
            ui.painter().text(on.center(), egui::Align2::CENTER_CENTER, text, egui::TextStyle::Body.resolve(ui.style()), Color32::BLACK);
        }
        ui.painter().rect_stroke(on, 0.0, Stroke::new(1.0, Color32::GRAY), StrokeKind::Outside);
    }
    ui.add_space(4.0);
    // Its line is there also while the sheet is made: the window does not change height.
    let said = match (layout, &w.preview) {
        (Some((_, placed)), Some(p)) => on_paper(&p.item, &placed, w.inches, i18n),
        _ => String::new(),
    };
    ui.add_sized(vec2(size.x, ui.text_style_height(&egui::TextStyle::Body)), egui::Label::new(said).truncate());
    if w.sheets > 1 { turn(ui, w, i18n, n) } else { Answer::None }
}

/// The paper as large as it fits in `room`, in its middle; and the points of the screen for each of
/// the sheet's.
fn paper_rect(room: Rect, sheet: &Sheet) -> (f32, Rect) {
    let (width, height) = (sheet.width as f32, sheet.height as f32);
    let k = (room.width() / width).min(room.height() / height);
    (k, Rect::from_center_size(room.center(), vec2(width, height) * k))
}

/// The picture where it prints, the part of it that prints, and the edge of what the printer reaches.
fn paint_sheet(ui: &egui::Ui, on: Rect, k: f32, sheet: &Sheet, placed: &Placed, picture: egui::TextureId) {
    let to_screen = |r: &crate::print_layout::Rect| Rect::from_min_size(on.min + vec2(r.x as f32, r.y as f32) * k, vec2(r.width as f32, r.height as f32) * k);
    let keep = &placed.keep;
    let uv = Rect::from_min_size(egui::pos2(keep.x as f32, keep.y as f32), vec2(keep.width as f32, keep.height as f32));
    let painter = ui.painter().with_clip_rect(on.intersect(ui.clip_rect()));
    painter.image(picture, to_screen(&placed.image), uv, Color32::WHITE);
    let area = to_screen(&sheet.printable);
    if on.shrink(0.5).contains_rect(area) {
        let corners = [area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom(), area.left_top()];
        painter.extend(egui::Shape::dashed_line(&corners, Stroke::new(1.0, Color32::from_gray(150)), 3.0, 3.0));
    }
}

/// ◀ sheet 3 of 12 ▶
fn turn(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n, n: String) -> Answer {
    let mut to = None;
    let height = icons::BUTTON.y;
    ui.allocate_ui_with_layout(vec2(ui.available_width(), height), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let mut arrow = |ui: &mut egui::Ui, icon, name, target: Option<usize>| {
            let r = ui.add_enabled(target.is_some(), icons::button(ui, icon)).on_hover_text(i18n.t(name));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, target.is_some(), i18n.t(name)));
            if r.clicked() {
                to = target;
            }
        };
        arrow(ui, Line::Back, "print-win-previous", w.sheet.checked_sub(1));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            arrow(ui, Line::Forward, "print-win-next", Some(w.sheet + 1).filter(|s| *s < w.sheets));
            ui.add_sized(vec2(ui.available_width(), height), egui::Label::new(n).truncate());
        });
    });
    to.map_or(Answer::None, |sheet| w.show(sheet))
}

/// The scaling of the images and of the PDFs, the position, the margin. The field that Enter left.
fn layout_choices(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) -> Option<egui::Id> {
    let c = &mut w.choices;
    egui::Grid::new("print-layout").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        for (on, label, scaling) in [(w.images, "print-win-images", &mut c.images), (w.pdfs, "print-win-pdfs", &mut c.pdf)] {
            if on {
                scaling_list(ui, i18n, label, scaling);
                ui.end_row();
            }
        }
        ui.label(i18n.t("print-win-position"));
        position_choice(ui, i18n, &mut c.position);
        ui.end_row();
        let label = ui.label(i18n.t("edit-margin"));
        let field = egui::DragValue::new(&mut c.margin_mm).range(0.0..=MOST_MARGIN_MM).speed(0.2).max_decimals(1).suffix(crate::human::suffix(i18n, "unit-mm"));
        let margin = ui.add(crate::human::decimals(field, i18n)).labelled_by(label.id).on_hover_text(i18n.t("print-win-margin-hint"));
        ui.end_row();
        margin.lost_focus().then_some(margin.id)
    }).inner
}

fn scaling_list(ui: &mut egui::Ui, i18n: &I18n, label: &str, scaling: &mut PrintScaling) {
    let name = |s: PrintScaling| {
        i18n.t(match s {
            PrintScaling::None => "opt-pdf-print-scaling-none",
            PrintScaling::Shrink => "opt-pdf-print-scaling-shrink",
            PrintScaling::Fit => "opt-pdf-print-scaling-fit",
            PrintScaling::Fill => "print-win-fill",
        })
    };
    let title = ui.label(i18n.t(label));
    let list = egui::ComboBox::from_id_salt(label).width(ui.available_width()).truncate().selected_text(name(*scaling)).show_list(ui, |ui| {
        for s in [PrintScaling::None, PrintScaling::Shrink, PrintScaling::Fit, PrintScaling::Fill] {
            confirm::choice(ui, scaling, s, name(s));
        }
    });
    list.response.labelled_by(title.id);
}

/// The nine positions as they are on the sheet, and the name of the one chosen.
fn position_choice(ui: &mut egui::Ui, i18n: &I18n, chosen: &mut Position) {
    let step = CELL + 3.0;
    let side = 3.0 * step - 3.0;
    ui.allocate_ui_with_layout(vec2(ui.available_width(), side), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        let (all, _) = ui.allocate_exact_size(egui::Vec2::splat(side), Sense::hover());
        for (n, p) in Position::ALL.into_iter().enumerate() {
            let at = all.min + vec2((n % 3) as f32, (n / 3) as f32) * step;
            let cell = Rect::from_min_size(at, egui::Vec2::splat(CELL));
            if position_cell(ui, cell, i18n.t(position_name(p)), p == *chosen).clicked() {
                *chosen = p;
            }
        }
        ui.label(i18n.t(position_name(*chosen)));
    });
}

fn position_cell(ui: &egui::Ui, rect: Rect, name: String, chosen: bool) -> egui::Response {
    let r = ui.interact(rect, ui.scope_id().with(&name), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, chosen, &name));
    let look = ui.style().interact(&r);
    let (fill, dot) = if chosen { (crate::theme::solid(ui.visuals()), Color32::WHITE) } else { (look.weak_bg_fill, look.fg_stroke.color) };
    let p = ui.painter();
    p.rect(rect, look.corner_radius, fill, look.bg_stroke, StrokeKind::Inside);
    p.circle_filled(rect.center(), if chosen { 4.0 } else { 2.0 }, dot);
    if r.has_focus() {
        p.rect_stroke(rect, look.corner_radius, Stroke::new(1.5, crate::theme::accent(ui.visuals())), StrokeKind::Outside);
    }
    r.on_hover_text(name)
}

fn position_name(p: Position) -> &'static str {
    match p {
        Position::TopLeft => "print-win-top-left",
        Position::Top => "print-win-top",
        Position::TopRight => "print-win-top-right",
        Position::Left => "print-win-left",
        Position::Centre => "print-win-centre",
        Position::Right => "print-win-right",
        Position::BottomLeft => "print-win-bottom-left",
        Position::Bottom => "print-win-bottom",
        Position::BottomRight => "print-win-bottom-right",
    }
}

/// All the sheets, the one the viewer shows, or those written; under them how many print, or how
/// the ranges are written. The field that Enter left.
fn sheet_choices(ui: &mut egui::Ui, w: &mut Window, i18n: &I18n) -> Option<egui::Id> {
    ui.radio_value(&mut w.which, Which::All, i18n.t_args("print-win-all", &[("total", &w.sheets.to_string())]));
    if let Some(n) = w.current {
        ui.radio_value(&mut w.which, Which::Current, i18n.t_args("print-win-current", &[("n", &(n + 1).to_string())]));
    }
    let bad = !w.ready();
    let red = crate::theme::danger(ui.visuals());
    let field = ui.horizontal(|ui| {
        let radio = ui.radio(matches!(w.which, Which::Ranges(_)), i18n.t("print-win-ranges"));
        let colour = (bad && !w.typed.trim().is_empty()).then_some(red);
        let edit = egui::TextEdit::singleline(&mut w.typed).hint_text("1-3, 5").desired_width(f32::INFINITY).text_color_opt(colour);
        let field = ui.add(edit).labelled_by(radio.id);
        // Asked again until the field has it: the click on the radio button takes it away again at
        // the end of its pass (`confirm::follow_focus`).
        w.to_field = (w.to_field || radio.clicked()) && !field.has_focus();
        if w.to_field {
            field.request_focus();
        }
        if radio.clicked() || field.clicked() || field.changed() {
            w.which = Which::Ranges(w.typed.clone());
        }
        field
    }).inner;
    ui.add_space(2.0);
    // Where a long print can be, the room of its two lines: the window does not change height.
    let line = ui.text_style_height(&egui::TextStyle::Body);
    let lines = if w.sheets > LONG { 2.0 } else { 1.0 };
    ui.vertical(|ui| {
        // Two lines written are a hair taller than twice one: rounded up, both are the same.
        ui.set_min_height((line * lines).ceil());
        let (text, colour) = match w.chosen() {
            Some(n) if n > LONG => (i18n.t_args("print-win-long", &[("n", &n.to_string())]), ui.visuals().warn_fg_color),
            Some(n) => (i18n.t_args("print-win-count", &[("n", &n.to_string())]), crate::theme::faint(ui.visuals())),
            None if w.typed.trim().is_empty() => (range_hint(w, i18n), crate::theme::faint(ui.visuals())),
            None => (range_hint(w, i18n), red),
        };
        ui.add(egui::Label::new(egui::RichText::new(text).color(colour)).wrap());
    });
    field.lost_focus().then_some(field.id)
}

/// How the ranges are written: also why Print is greyed out.
fn range_hint(w: &Window, i18n: &I18n) -> String {
    i18n.t_args("print-win-ranges-hint", &[("total", &w.sheets.to_string())])
}

/// The size of the picture on the paper, and against its true size.
fn on_paper(item: &crate::print_layout::Item, placed: &Placed, inches: bool, i18n: &I18n) -> String {
    let natural = f64::from(item.width) / natural_dpi(item.density.as_ref()) * POINTS_PER_INCH;
    let percent = (placed.image.width / placed.keep.width / natural * 100.0).round();
    let size = size(placed.image.width / POINTS_PER_INCH, placed.image.height / POINTS_PER_INCH, inches, i18n);
    i18n.t_args("print-win-size", &[("size", &size), ("percent", &percent.to_string())])
}

/// "21 × 29.7 cm", from inches.
fn size(width: f64, height: f64, inches: bool, i18n: &I18n) -> String {
    let (k, decimals, unit) = if inches { (1.0, 100.0, "unit-in") } else { (2.54, 10.0, "unit-cm") };
    let side = |v: f64| crate::human::decimal(i18n, &((v * k * decimals).round() / decimals).to_string());
    format!("{} × {} {}", side(width), side(height), i18n.t(unit))
}

/// The paper by its name, or by its size.
fn paper_name(paper: &Paper, inches: bool, i18n: &I18n) -> String {
    const KNOWN: [(&str, f64, f64); 5] = [("A3", 297.0, 420.0), ("A4", 210.0, 297.0), ("A5", 148.0, 210.0), ("new-letter", 215.9, 279.4), ("new-legal", 215.9, 355.6)];
    // As the preview has it: numbers that make no paper are A4 there (`Paper::sheet`).
    let sheet = paper.sheet();
    let (width, height) = (sheet.width / POINTS_PER_INCH, sheet.height / POINTS_PER_INCH);
    let known = KNOWN.iter().find(|(_, w, h)| (w - width * 25.4).abs() < 1.0 && (h - height * 25.4).abs() < 1.0);
    match known {
        Some((id, ..)) if id.starts_with("new-") => i18n.t(id),
        Some((name, ..)) => name.to_string(),
        None => size(width, height, inches, i18n),
    }
}

#[cfg(test)]
mod tests;
