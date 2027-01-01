//! The page of `pdf_pages` drawn as the picture editor's (`page_bar`): the tools at the top with the
//! ✕ and Save at their right, the pages small in rows, the blue bar at the bottom. It changes nothing but its own `Look`: what is asked goes back to `App` as
//! `Do`, done once all is drawn. Only the pages in sight are laid out and have their small picture
//! made (`small_pages`), by a thread of its own; a page turned here is its picture drawn turned.

use std::collections::HashSet;
use std::sync::Arc;

use eframe::egui::{self, Align2, Id, Pos2, Rect, Sense, Stroke, StrokeKind, TextStyle, Vec2, pos2, vec2};

use super::order::{Order, Sheet};
use super::save::Ask;
use super::{Do, Page};
use crate::edit_page::bar_fit::{self, BarParts, SEPARATOR};
use crate::i18n::I18n;
use crate::icons::{self, Line};
use crate::page_bar::{close_button, keys_button, save_split, status, tip};
use crate::pdf_strip::{BOX, side, thumb_size};
use crate::small_pages::{KEPT, Pictures, Small};
use crate::{drag, theme};

/// A page with its number under it, and the room between two.
const CELL: Vec2 = vec2(BOX[0] + 24.0, BOX[1] + 42.0);
const GAP: f32 = 8.0;
const STEP: Vec2 = vec2(CELL.x + GAP, CELL.y + GAP);

/// How the page is looked at; nothing of it goes into the file.
#[derive(Default)]
pub(super) struct Look {
    pub(super) small: Arc<Small>,
    /// By page of the file, not by place: moving a page draws nothing again.
    pub(super) pictures: Pictures,
    /// The pixels per point `pictures` were made for.
    ppp: f32,
    /// The place of the page with the keyboard.
    pub(super) cursor: usize,
    /// The next frame shows that page and gives it the keyboard.
    pub(super) follow: bool,
    /// The page being dragged, by its place.
    pub(super) held: Option<usize>,
    /// Pages in a row, and rows in sight, as last drawn.
    pub(super) cols: usize,
    pub(super) rows: usize,
}

impl Look {
    /// The keyboard on the page at `at`, in sight.
    pub(super) fn go(&mut self, at: usize) {
        (self.cursor, self.follow) = (at, true);
    }

    /// The arrows are the pages': the keyboard is on one of them, or nowhere.
    pub(super) fn has_keys(&self, ctx: &egui::Context, order: &Order) -> bool {
        let page = order.sheets().get(self.cursor).map(|s| cell_id(s.from));
        ctx.memory(|m| m.focused()).is_none_or(|id| Some(id) == page)
    }
}

/// Why the buttons are off, in words.
#[derive(Default)]
pub(super) struct Offs {
    /// Nothing can be changed in this PDF.
    pub(super) barred: Option<String>,
    /// Save, Save as, Extract.
    pub(super) save: [Option<String>; 3],
    /// The new file is being written.
    pub(super) busy: bool,
}

/// What the bar at the bottom says of a file: being written, or written.
pub(super) enum Said {
    Writing,
    Done(String),
}

pub(super) struct Drawn {
    pub(super) asked: Vec<Do>,
    /// The Keys button, and the top of its bar.
    pub(super) keys: egui::Response,
    pub(super) bar_top: f32,
}

/// The page `from` of the file (from 0), wherever it is moved to.
pub(super) fn cell_id(from: u32) -> Id {
    Id::unique(("pdf-pages-cell", from))
}

pub(super) fn page(ui: &mut egui::Ui, page: &mut Page, i18n: &I18n, offs: &Offs, said: Option<&Said>) -> Drawn {
    // Before the pages are drawn: they show those that came in this frame.
    page.look.small.come(ui.ctx(), &mut page.look.pictures);
    let mut asked = Vec::new();
    egui::Panel::top("pdf-pages-head").show(ui, |ui| head(ui, page, i18n, offs, &mut asked));
    let foot = status(ui, "pdf-pages-foot", |ui| foot(ui, page, i18n, said));
    let frame = egui::Frame::central_panel(ui.style()).fill(theme::canvas(ui.visuals()));
    egui::CentralPanel::default().frame(frame).show(ui, |ui| pages(ui, page, i18n, offs, &mut asked));
    Drawn { asked, keys: foot.inner, bar_top: foot.response.rect.top() }
}

/// The tools, wrapped onto more rows in a narrow window, with the ✕ and Save at the right end of the
/// first; under them why they are off, or what a change does.
fn head(ui: &mut egui::Ui, page: &Page, i18n: &I18n, offs: &Offs, asked: &mut Vec<Do>) {
    let width = bar_fit::save_width(BarParts::measure(ui, i18n.t("menu-save"), false));
    bar_fit::split(ui, width, asked, |ui, asked| tools(ui, page, i18n, offs, asked), |ui, asked| saves(ui, i18n, offs, asked));
    let signed = page.signed().then(|| i18n.t("pdfpages-signed"));
    if let Some(said) = offs.barred.clone().or(signed) {
        ui.add_space(2.0);
        theme::warning_frame(ui.visuals()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.colored_label(theme::warning_text(ui.visuals()), said);
        });
        ui.add_space(2.0);
    }
}

fn tools(ui: &mut egui::Ui, page: &Page, i18n: &I18n, offs: &Offs, asked: &mut Vec<Do>) {
    let tools = [
        (Line::Undo, "edit-undo", Some("key-undo"), Do::Undo),
        (Line::Redo, "edit-redo", Some("key-redo"), Do::Redo),
        (Line::Restore, "menu-restore-all", None, Do::Restore),
        (Line::RotateCcw, "tf-rotate-ccw", Some("key-rotate-ccw"), Do::Turn(3)),
        (Line::RotateCw, "tf-rotate-cw", Some("key-rotate-cw"), Do::Turn(1)),
        (Line::Delete, "pdfpages-remove", Some("key-delete"), Do::Remove),
    ];
    let line = |ui: &mut egui::Ui| _ = ui.add(egui::Separator::default().spacing(SEPARATOR));
    for (icon, name, key, what) in tools {
        if matches!(what, Do::Turn(3) | Do::Remove) {
            line(ui);
        }
        let off = offs.barred.clone().or_else(|| page.off(&what).map(|id| i18n.t(id)));
        let name = i18n.t(name);
        let r = ui.add_enabled(off.is_none() && !offs.busy, icons::button(ui, icon));
        // Its name for a screen reader too, as egui takes it from the hint.
        let r = r.on_hover_text(key.map_or_else(|| name.clone(), |key| format!("{name} ({})", i18n.t(key))));
        let r = if let Some(why) = off { r.on_disabled_hover_text(format!("{name}: {why}")) } else { r };
        if r.clicked() {
            asked.push(what);
        }
    }
    // As tall as the buttons with an icon.
    let button = |id| egui::Button::new(i18n.t(id)).min_size(vec2(0.0, icons::BUTTON.y));
    let off = offs.save[2].as_ref();
    let mut extract = ui.add_enabled(off.is_none() && !offs.busy, button("menu-pages-extract"));
    if let Some(why) = off {
        extract = extract.on_disabled_hover_text(why);
    }
    if extract.clicked() {
        asked.push(Do::Ask(Ask::Extract));
    }
    line(ui);
    for (id, on) in [("pages-all", true), ("pages-none", false)] {
        if ui.add(button(id)).clicked() {
            asked.push(Do::All(on));
        }
    }
}

/// Save with its arrow, whose menu has Save as…, and the ✕: drawn right to left.
fn saves(ui: &mut egui::Ui, i18n: &I18n, offs: &Offs, asked: &mut Vec<Do>) {
    let [save, save_as, _] = offs.save.clone().map(|off| off.or_else(|| offs.busy.then(|| i18n.t("status-saving"))));
    let clicked = save_split(ui, i18n, (i18n.t("menu-save"), tip(i18n, "menu-save", &i18n.t("key-save")), save), |ui| {
        let item = egui::Button::image_and_text(icons::line(ui, Line::SaveAs, 16.0), i18n.t("menu-save-copy")).shortcut_text(i18n.t("key-save-copy"));
        let mut r = ui.add_enabled(save_as.is_none(), item);
        if let Some(why) = save_as {
            r = r.on_disabled_hover_text(why);
        }
        if crate::browser::chosen(&r) {
            asked.push(Do::Ask(Ask::SaveAs));
        }
    });
    if clicked {
        asked.push(Do::Ask(Ask::Save));
    }
    if close_button(ui, i18n) {
        asked.push(Do::Close);
    }
}

/// The least a long name of the file is cut to.
const NAME_LEAST: f32 = 90.0;

/// The name of the file, how many pages are ticked, why the last key did nothing or what is said of
/// a file written; at the right the Keys button, given back.
fn foot(ui: &mut egui::Ui, page: &Page, i18n: &I18n, said: Option<&Said>) -> egui::Response {
    let row = |ui: &mut egui::Ui| {
        let keys = keys_button(ui, i18n);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let (n, total) = (page.choice.pages(true).len().to_string(), page.order.sheets().len().to_string());
            let count = i18n.t_args("pages-chosen", &[("n", &n), ("total", &total)]);
            let note = match (page.note, said) {
                (_, Some(Said::Writing)) => Some(i18n.t("status-saving")),
                (Some(id), _) => Some(i18n.t(id)),
                (None, Some(Said::Done(said))) => Some(said.clone()),
                (None, None) => None,
            };
            // A long name leaves the others whole, as far as it can.
            let wide = |ui: &egui::Ui, text: egui::WidgetText| text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, TextStyle::Body).size().x + ui.spacing().item_spacing.x;
            let mut others = wide(ui, count.clone().into());
            if let Some(note) = &note {
                others += wide(ui, theme::alert(note.clone()).into());
            }
            if matches!(said, Some(Said::Writing)) {
                others += ui.spacing().interact_size.y + ui.spacing().item_spacing.x;
            }
            ui.scope(|ui| {
                ui.set_max_width((ui.available_width() - others).max(NAME_LEAST));
                ui.add(egui::Label::new(crate::source::name(&page.path)).truncate());
            });
            ui.label(count);
            if matches!(said, Some(Said::Writing)) {
                ui.add(egui::Spinner::new().color(egui::Color32::WHITE));
            }
            if let Some(note) = note {
                ui.add(egui::Label::new(theme::alert(note)).truncate());
            }
        });
        keys
    };
    ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), row).inner).inner
}

/// The pages in rows, as many in one as fit: those in sight only.
fn pages(ui: &mut egui::Ui, page: &mut Page, i18n: &I18n, offs: &Offs, asked: &mut Vec<Do>) {
    let height = ui.available_height();
    let len = page.order.sheets().len();
    let area = egui::ScrollArea::vertical().id_salt("pdf-pages-list").auto_shrink(false);
    let on = theme::solid_bars(ui, area, |ui| {
        let cols = (((ui.available_width() + GAP) / STEP.x) as usize).max(1);
        let (total, seen) = (len.div_ceil(cols), (height / STEP.y) as usize);
        (page.look.cols, page.look.rows) = (cols, seen.max(1));
        let room = ui.available_width();
        let (all, _) = ui.allocate_exact_size(vec2(room, total as f32 * STEP.y), Sense::hover());
        let spare = (room + GAP - cols as f32 * STEP.x).max(0.0);
        let grid = Rows { origin: all.min + vec2((spare / 2.0).floor(), 0.0), cols, len };
        let clip = ui.clip_rect();
        let on = in_sight(clip.top() - all.top(), clip.bottom() - all.top(), cols, len);
        // The page with the keyboard also out of sight: egui takes the focus from what is not there.
        let cursor = Some(page.look.cursor).filter(|c| !on.contains(c) && *c < len);
        for at in on.clone().chain(cursor) {
            cell(ui, page, i18n, offs, at, grid.cell(at), asked);
        }
        dragged(ui, page, i18n, &grid, asked);
        on
    });
    want(ui, page, on);
}

/// The places of the pages, of `len` in rows of `cols`, seen from `top` to `bottom`, counted from
/// the top of the first row; none with the bottom above the top.
fn in_sight(top: f32, bottom: f32, cols: usize, len: usize) -> std::ops::Range<usize> {
    let first = (top / STEP.y).max(0.0) as usize;
    let last = ((bottom / STEP.y).ceil().max(0.0) as usize).max(first);
    (first * cols).min(len)..(last * cols).min(len)
}

/// Where the pages are.
struct Rows {
    origin: Pos2,
    cols: usize,
    len: usize,
}

impl Rows {
    fn cell(&self, at: usize) -> Rect {
        let (row, col) = (at / self.cols, at % self.cols);
        Rect::from_min_size(self.origin + vec2(col as f32 * STEP.x, row as f32 * STEP.y), CELL)
    }

    /// The place a page let go at `at` goes before, and the line that shows it.
    fn gap(&self, at: Pos2) -> (usize, [Pos2; 2]) {
        let to = (at - self.origin) / STEP;
        let row = (to.y.max(0.0) as usize).min((self.len - 1) / self.cols);
        let col = (to.x.round().max(0.0) as usize).min(self.cols).min(self.len - row * self.cols);
        let top = self.origin + vec2(col as f32 * STEP.x - GAP / 2.0, row as f32 * STEP.y);
        (row * self.cols + col, [top, top + vec2(0.0, CELL.y)])
    }
}

/// The page at the place `at`, in `rect`: a click ticks it, a drag moves it.
fn cell(ui: &mut egui::Ui, page: &mut Page, i18n: &I18n, offs: &Offs, at: usize, rect: Rect, asked: &mut Vec<Do>) {
    let sheet = page.order.sheets()[at];
    let (id, on, cursor) = (cell_id(sheet.from), page.choice.has(at), at == page.look.cursor);
    // One stop of Tab for all the pages, on the one with the keyboard: the arrows go to the others.
    let sense = Sense::CLICK | Sense::DRAG | if cursor { Sense::FOCUSABLE } else { Sense::empty() };
    let r = ui.interact(rect, id, sense);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name(i18n, at, sheet)));
    if cursor {
        let arrows = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, arrows));
        if std::mem::take(&mut page.look.follow) {
            r.request_focus();
            ui.scroll_to_rect_animation(rect, None, egui::style::ScrollAnimation::none());
        }
    }
    if r.clicked() {
        asked.push(Do::Tick { at, shift: ui.input(crate::input_hook::at_click).shift });
    }
    if r.drag_started_by(egui::PointerButton::Primary) && offs.barred.is_none() && !offs.busy {
        page.look.held = Some(at);
    }
    if ui.is_rect_visible(rect) {
        paint(ui, page, i18n, at, rect, &r);
    }
}

/// What a screen reader says of the page: its number, where it was, how it is turned.
fn name(i18n: &I18n, at: usize, sheet: Sheet) -> String {
    let mut said = vec![i18n.t_args("pages-page", &[("n", &(at + 1).to_string())])];
    if sheet.from as usize != at {
        said.push(i18n.t_args("pdfpages-was", &[("n", &(sheet.from + 1).to_string())]));
    }
    if sheet.turn != 0 {
        said.push(i18n.t_args("pdfpages-turned", &[("degrees", &(u32::from(sheet.turn) * 90).to_string())]));
    }
    said.join(", ")
}

fn paint(ui: &egui::Ui, page: &Page, i18n: &I18n, at: usize, rect: Rect, r: &egui::Response) {
    let (painter, v) = (ui.painter(), ui.visuals());
    let (sheet, on) = (page.order.sheets()[at], page.choice.has(at));
    let (tile, edge) = theme::tile(v);
    let line = if on { Stroke::new(2.0, theme::accent(v)) } else { Stroke::new(1.0, if r.hovered() { theme::accent(v) } else { edge }) };
    painter.rect(rect, 4.0, if on { theme::tile_selected(v) } else { tile }, line, StrokeKind::Inside);
    if r.has_focus() {
        painter.rect_stroke(rect.expand(2.0), 5.0, Stroke::new(2.0, v.strong_text_color()), StrokeKind::Inside);
    }
    let room = Rect::from_center_size(pos2(rect.center().x, rect.top() + 8.0 + BOX[1] / 2.0), BOX.into());
    let [w, h] = page.doc.sizes.get(sheet.from as usize).copied().unwrap_or(BOX);
    let turned = sheet.turn % 2 == 1;
    let sheet_rect = Rect::from_center_size(room.center(), thumb_size(if turned { [h, w] } else { [w, h] }).into());
    let ink = v.weak_text_color();
    match page.look.pictures.get(&(sheet.from as usize)) {
        Some(Ok(tex)) => _ = painter.add(turned_picture(tex.id(), sheet_rect, sheet.turn)),
        Some(Err(())) => _ = painter.text(room.center(), Align2::CENTER_CENTER, i18n.t("pages-unreadable"), TextStyle::Small.resolve(ui.style()), ink),
        None => {
            painter.rect_filled(sheet_rect, 0.0, v.faint_bg_color);
            egui::Spinner::new().paint_at(ui, Rect::from_center_size(room.center(), Vec2::splat(20.0)));
        }
    }
    painter.rect_stroke(sheet_rect, 0.0, Stroke::new(1.0, edge), StrokeKind::Outside);
    let n = (at + 1).to_string();
    let number = if sheet.from as usize == at { n } else { i18n.t_args("pdfpages-number-was", &[("n", &n), ("was", &(sheet.from + 1).to_string())]) };
    painter.text(pos2(rect.center().x, rect.bottom() - 6.0), Align2::CENTER_BOTTOM, number, TextStyle::Body.resolve(ui.style()), v.text_color());
    tick(ui, rect.min + vec2(6.0, 6.0), on);
}

/// The box with the tick, as large as a check box, over the picture's corner.
fn tick(ui: &egui::Ui, at: Pos2, on: bool) {
    let (painter, v) = (ui.painter(), ui.visuals());
    let square = Rect::from_min_size(at, Vec2::splat(18.0));
    let fill = if on { theme::solid(v) } else { v.extreme_bg_color };
    painter.rect(square, 3.0, fill, Stroke::new(1.0, if on { fill } else { v.weak_text_color() }), StrokeKind::Inside);
    if on {
        let p = |x: f32, y: f32| square.min + vec2(x, y);
        painter.line(vec![p(4.5, 9.5), p(7.5, 12.5), p(13.5, 5.5)], Stroke::new(2.0, egui::Color32::WHITE));
    }
}

/// The picture `tex` in `rect`, turned by `turn` quarters clockwise.
fn turned_picture(tex: egui::TextureId, rect: Rect, turn: u8) -> egui::Mesh {
    let corners = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    let uv = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
    let mut mesh = egui::Mesh::with_texture(tex);
    for (n, pos) in corners.into_iter().enumerate() {
        // Clockwise: at the top left what was at the bottom left.
        let uv = uv[(n + 4 - usize::from(turn % 4)) % 4];
        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color: egui::Color32::WHITE });
    }
    mesh.indices = vec![0, 1, 2, 0, 2, 3];
    mesh
}

/// A page being dragged: a line where it would go, how many pages go; let go there, or not (Esc,
/// or outside the pages).
fn dragged(ui: &mut egui::Ui, page: &mut Page, i18n: &I18n, grid: &Rows, asked: &mut Vec<Do>) {
    let Some(held) = page.look.held else { return };
    // Let go: there, not where a slow frame brought the pointer after.
    let let_go = ui.input(crate::input_hook::drag_let_go).map(|(at, _)| at);
    let (at, down) = ui.input(|i| (let_go.or(i.pointer.latest_pos()), i.pointer.primary_down() && let_go.is_none()));
    let over = at.filter(|at| ui.clip_rect().contains(*at));
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) || !down {
        page.look.held = None;
        if let Some(at) = over.filter(|_| !down) {
            asked.push(Do::Drop { held, before: grid.gap(at).0 });
        }
        return;
    }
    let Some(at) = at else { return };
    drag::edge_scroll(ui, at);
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    if over.is_none() {
        return;
    }
    let (v, painter) = (ui.visuals(), ui.painter());
    painter.line_segment(grid.gap(at).1, Stroke::new(4.0, theme::accent(v)));
    let n = if page.choice.has(held) { page.choice.pages(true).len() } else { 1 };
    let text = i18n.t_args("pdfpages-moving", &[("n", &n.to_string())]);
    let text = painter.layout_no_wrap(text, TextStyle::Body.resolve(ui.style()), egui::Color32::WHITE);
    let label = Rect::from_min_size(at + vec2(14.0, 14.0), text.size() + vec2(12.0, 6.0));
    painter.rect_filled(label, 4.0, theme::solid(v));
    painter.galley(label.min + vec2(6.0, 3.0), text, egui::Color32::WHITE);
}

/// The small pictures of the pages at the places `on`, in sight.
fn want(ui: &egui::Ui, page: &mut Page, on: std::ops::Range<usize>) {
    let ctx = ui.ctx();
    let ppp = ctx.pixels_per_point();
    let look = &mut page.look;
    // The window on another screen: made again, as sharp as it shows them.
    if std::mem::replace(&mut look.ppp, ppp) != ppp {
        look.pictures.clear();
    }
    let sheets = page.order.sheets();
    let from = |s: &Sheet| s.from as usize;
    let near: HashSet<usize> = sheets[on.start.saturating_sub(KEPT)..(on.end + KEPT).min(sheets.len())].iter().map(from).collect();
    let (doc, side) = (page.doc.clone(), side(BOX, ppp));
    let draw = move |n: usize| crate::pdf_engine::for_viewer(|| doc.file.page(n as u32, side)).map(crate::pdf::picture);
    look.small.want(ctx, &mut look.pictures, sheets[on].iter().map(from), |n| near.contains(&n), draw);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// N16.d2 (audit 30/12): in a window so low that the bars above the pages go past its bottom
    /// no page is in sight, and the places are still a range that can be taken.
    #[test]
    fn no_page_in_sight_with_the_bottom_above_the_top() {
        let row = STEP.y;
        assert_eq!(in_sight(0.0, 2.5 * row, 4, 50), 0..12);
        assert_eq!(in_sight(1.5 * row, 3.0 * row, 4, 10), 4..10);
        for (top, bottom) in [(3.5 * row, 0.5 * row), (2.0 * row, -row)] {
            let on = in_sight(top, bottom, 4, 50);
            assert!(on.start == on.end && [0; 50].get(on.clone()).is_some(), "{on:?}");
        }
    }
}
