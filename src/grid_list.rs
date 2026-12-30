//! The details view of the grid (#449): a row for each folder and file, with a small thumbnail and
//! the columns of `columns.rs`, under their titles, which stay in sight and sort when clicked. The
//! rows share with the cells the thumbnail, the clicks, the menu and the drag (`grid_cell.rs`), and
//! with the whole grid the scrolling, the selection and the keys (`grid.rs`, one column of them).

use eframe::egui::{self, Align2, Color32, CursorIcon, Rect, Role, Sense, Ui, WidgetInfo, pos2, vec2};
use serde::{Deserialize, Serialize};

use crate::actions::Act;
use crate::browser::selection_fill;
use crate::columns::{Column, Place, Texts, places};
use crate::icons::{self, Icon};
use crate::settings::SortBy;
use crate::{App, Focus, source};

/// The height of a row, and the side of its thumbnail.
pub(crate) const ROW: f32 = 48.0;
const SIDE: f32 = 40.0;
/// The height of the titles.
const TITLES: f32 = 28.0;
/// The room at the sides of a column's text.
const PAD: f32 = 8.0;
/// Where the names start: after the thumbnail.
const NAMES: f32 = PAD + SIDE + 10.0;
/// The arrow of the order beside a title, with the room before it.
const ARROW: f32 = 14.0;

/// How the grid shows a folder (#449), one choice for all of them.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum View {
    #[default]
    Grid,
    /// A row for each item, with its columns.
    Details,
}

impl View {
    /// The Fluent ids of its name, of its keys and of what the button that goes to it says.
    pub fn label(self) -> &'static str {
        if self == View::Grid { "view-grid" } else { "view-details" }
    }

    pub fn key(self) -> &'static str {
        if self == View::Grid { "key-view-grid" } else { "key-view-details" }
    }

    pub fn hint(self) -> &'static str {
        if self == View::Grid { "view-grid-hint" } else { "view-details-hint" }
    }

    pub fn other(self) -> View {
        if self == View::Grid { View::Details } else { View::Grid }
    }
}

/// Where the grid is, kept from a frame to the next, so that the other view opens on the same items.
#[derive(Default)]
pub(crate) struct Shown {
    /// The items whole in sight in the last frame (positions, ".." included).
    pub(crate) seen: std::ops::Range<usize>,
    /// The view was changed: the item to put at the top.
    pub(crate) top: Option<usize>,
    /// The item clicked last: a double click is two on the same one (`App::cell_clicks`).
    pub(crate) clicked: Option<String>,
    /// The open folder is in order of resolution (#449), not of the order chosen.
    pub(crate) by_pixels: Option<crate::pixel_order::ByPixels>,
    /// The paths of `App::clip`, for the marks of the cells (`App::clip_badge`); let go when they change.
    pub(crate) copied: std::cell::RefCell<Option<std::collections::HashSet<String>>>,
}

impl App {
    pub(crate) fn details_view(&self) -> bool {
        self.settings.view == View::Details
    }

    /// The other view, for every folder and at the next start too: on the same items, the selected
    /// one in sight if it was.
    pub(crate) fn set_view(&mut self, view: View) {
        if self.settings.view == view {
            return;
        }
        self.settings.view = view;
        self.settings.save();
        let up = usize::from(!self.dir.is_empty());
        self.scroll_to_selected |= self.cursor && self.grid_shown.seen.contains(&(self.selected + up));
        self.grid_shown.top = Some(self.grid_shown.seen.start);
        // Drags of a view: their places are of its cells.
        (self.band, self.bar_drag) = (None, None);
        // Each view reads its own details (`ask_infos`).
        self.thumb_state.info_asked.clear();
        self.thumb_state.info_retried.clear();
    }

    /// Ctrl + 1 and Ctrl + 2 on the grid, as Ctrl + I (`filter_keys`): not in the viewer, in a
    /// field or under a window. Exact: AltGr is Ctrl + Alt on Windows, and writes @ with the 2 on
    /// some keyboards.
    pub(crate) fn view_keys(&mut self, ctx: &egui::Context) {
        if self.viewing.is_some() || ctx.egui_wants_keyboard_input() || ctx.memory(|m| m.top_modal_layer()).is_some() {
            return;
        }
        let exact = |i: &egui::InputState, key| crate::viewer::presses(i, key).any(|m| m.command && !m.alt && !m.shift);
        let pressed = |key| ctx.input_mut(|i| exact(i, key) && i.consume_key(egui::Modifiers::COMMAND, key));
        for (key, view) in [(egui::Key::Num1, View::Grid), (egui::Key::Num2, View::Details)] {
            if pressed(key) {
                self.act = Some(Act::View(view));
            }
        }
    }

    /// A click on the title of a column: that order, ascending; on the one sorted by, the other
    /// direction.
    pub(crate) fn sort_column(&mut self, by: SortBy) {
        let desc = self.sorted_column() == (Some(by), false);
        self.set_sort(by, desc);
    }

    /// The order there is (none of `SortBy` by resolution, `pixel_order`), and whether descending.
    fn sorted_column(&self) -> (Option<SortBy>, bool) {
        match &self.grid_shown.by_pixels {
            Some(order) => (None, order.desc),
            None => (Some(self.settings.sort_by), self.settings.sort_desc),
        }
    }

    /// The titles of the columns, above the rows and always in sight; `bar`: the width of the
    /// scroll bar at the right of the rows. Returns the columns that fit.
    pub(crate) fn list_titles(&mut self, ui: &mut Ui, bar: f32) -> Vec<Place> {
        ui.spacing_mut().item_spacing.y = 0.0;
        let (strip, _) = ui.allocate_exact_size(vec2(ui.available_width(), TITLES), Sense::hover());
        // The empty space behind (its menu, the selection rectangle) does not start here.
        ui.interact(strip, ui.scope_id().with("titles"), Sense::CLICK | Sense::DRAG);
        let visuals = ui.visuals();
        ui.painter().rect_filled(strip, 0.0, visuals.widgets.noninteractive.weak_bg_fill);
        ui.painter().hline(strip.x_range(), strip.bottom(), visuals.widgets.noninteractive.bg_stroke);
        let places = places(strip.width() - bar);
        for place in &places {
            self.list_title(ui, across(strip, place), place.column);
        }
        places
    }

    /// The title of `column` in `rect`. The click runs at the end of the frame (`App::act`): sorted
    /// while the grid draws, the rows would read the new order with the old positions.
    fn list_title(&mut self, ui: &Ui, rect: Rect, column: Column) {
        let label = self.i18n.t(column.label());
        let id = ui.scope_id().with(("title", column.label()));
        let (by, desc) = self.sorted_column();
        let sorted = column.sort() == by;
        let mut color = ui.visuals().text_color();
        let response = ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let order = if desc { "sort-desc" } else { "sort-asc" };
        let said = if sorted { format!("{label}, {}", self.i18n.t(order)) } else { label.clone() };
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &said));
        if response.hovered() {
            ui.painter().rect_filled(rect.shrink2(vec2(1.0, 2.0)), 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
            color = ui.visuals().strong_text_color();
        }
        if response.clicked() {
            self.act = Some(column.sort().map_or(Act::SortPixels, Act::SortColumn));
        }
        // The arrow after the title; before it where the texts end at the right, so that it does
        // not move the title.
        let at_right = column.at_right();
        let left = if column == Column::Name { NAMES } else { PAD };
        let mut room = Rect::from_min_max(pos2(rect.left() + left, rect.top()), pos2(rect.right() - PAD, rect.bottom()));
        if at_right { room.min.x += ARROW } else { room.max.x -= ARROW }
        let text = one_line(ui.painter(), &label, room, color, at_right);
        if sorted {
            let x = if at_right { text.left() - ARROW / 2.0 - 2.0 } else { text.right() + ARROW / 2.0 + 2.0 };
            let (tip, foot) = if desc { (3.0, -2.5) } else { (-3.0, 2.5) };
            let y = rect.center().y;
            let points = vec![pos2(x, y + tip), pos2(x + 4.5, y + foot), pos2(x - 4.5, y + foot)];
            ui.painter().add(egui::Shape::convex_polygon(points, color, egui::Stroke::NONE));
        }
    }

    /// The row "..", which goes up one level; returns `true` if it was double-clicked.
    pub(crate) fn up_row(&mut self, ui: &Ui, rect: Rect) -> bool {
        let parent = source::parent(&self.dir);
        let label = if parent.is_empty() { self.display(&parent) } else { self.item_name(&parent) };
        self.drop_zone(ui, rect, crate::drag::To::Here(parent), &label);
        let mut response = ui.interact(rect, crate::tab_order::said::cell(ui, "row-up"), Sense::click());
        let name = self.i18n.t("menu-parent");
        let selected = self.up_selected && !self.cursor;
        said(&response, &name, selected);
        self.reader_on_up(&response);
        if self.cell_tip(&response) {
            response = response.on_hover_text_at_pointer(name);
        }
        let painter = ui.painter_at(rect);
        self.row_fill(ui, &painter, rect, selected, response.hovered());
        icons::paint(&painter, Icon::Up, thumb_square(rect).shrink(SIDE * 0.15));
        let room = Rect::from_min_max(pos2(rect.left() + NAMES, rect.top()), rect.max);
        one_line(&painter, "..", room, ui.visuals().text_color(), false);
        self.up_clicks(&response);
        response.double_clicked()
    }

    /// The path of item `i`, and what the columns say of it.
    pub(crate) fn item_texts(&self, i: usize, ndirs: usize) -> Option<(String, Texts)> {
        let Some(Ok(listing)) = self.listings.get(&self.dir) else { return None };
        if let Some(f) = i.checked_sub(ndirs) {
            let f = listing.files.get(f)?;
            let info = self.thumb_state.thumb_infos.get(&crate::thumb_details::version(f));
            return Some((f.path.clone(), Texts::of_file(&self.i18n, f, info)));
        }
        let dir = listing.dirs.get(i)?;
        Some((dir.clone(), Texts::of_folder(&self.i18n, listing.dir_dates.get(dir).map_or("", String::as_str))))
    }

    /// The row of item `i` with the columns `shown`; returns `true` if it was double-clicked.
    pub(crate) fn list_row(&mut self, ui: &mut Ui, rect: Rect, i: usize, ndirs: usize, shown: &[Place]) -> bool {
        let Some((path, texts)) = self.item_texts(i, ndirs) else { return false };
        let file = i.checked_sub(ndirs);
        let name = self.item_name(&path);
        // Dragged, from the picture or the name, it carries the selection, as a cell (#362).
        // Known by its path, as a cell (`cell_clicks`).
        let mut response = ui.interact(rect, crate::tab_order::said::cell(ui, ("row", &path)), Sense::click_and_drag());
        if file.is_none() {
            self.drop_zone(ui, rect, crate::drag::To::Here(path.clone()), &name);
        }
        let selected = self.is_selected(i, &path);
        said(&response, &texts.said(&name, shown), selected);
        self.reader_on_item(&response, i);
        if self.cell_tip(&response) {
            // At the pointer: a row is as wide as the grid.
            response = match file {
                Some(f) => response.on_hover_ui_at_pointer(|ui| self.row_tooltip(ui, f)),
                None => response.on_hover_text_at_pointer(&name),
            };
        }
        let painter = ui.painter_at(rect);
        self.row_fill(ui, &painter, rect, selected, response.hovered());
        let thumb = thumb_square(rect);
        match file {
            Some(f) => self.thumb_picture(&painter, ui.visuals(), thumb, f),
            None => icons::paint(&painter, Icon::Folder, thumb.shrink(SIDE * 0.1)),
        }
        self.clip_badge(&painter, ui.visuals(), thumb, &path);
        let named = row_texts(ui, &painter, rect, (&name, &texts), shown, selected);
        let opened = self.cell_clicks(ui, &response, i, &path);
        let grip = Rect::from_x_y_ranges(rect.left()..=named.right(), rect.y_range());
        self.cell_drag(ui, &response, grip, i, &path);
        opened
    }

    /// What a file's row says under the pointer: its details, as over its cell, and why it has no
    /// thumbnail when it is too large (written in the cell, where there is room).
    fn row_tooltip(&self, ui: &mut Ui, file: usize) {
        self.file_tooltip(ui, file);
        if matches!(self.thumbs.get(&file), Some(Err(e)) if crate::grid::too_large_sign(e).is_some()) {
            ui.label(self.i18n.t("thumb-too-large"));
        }
    }

    /// The background of a row: selected, under the pointer, or none.
    fn row_fill(&self, ui: &Ui, painter: &egui::Painter, rect: Rect, selected: bool, hovered: bool) {
        let rect = rect.shrink2(vec2(2.0, 1.0));
        if selected {
            painter.rect_filled(rect, 4.0, selection_fill(ui, self.focus == Focus::Grid));
        } else if hovered {
            painter.rect_filled(rect, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
    }
}

/// The name and the columns `shown` of a row in `rect`; returns where the name is written.
fn row_texts(ui: &Ui, painter: &egui::Painter, rect: Rect, (name, texts): (&str, &Texts), shown: &[Place], selected: bool) -> Rect {
    let (text, weak) = (ui.visuals().text_color(), ui.visuals().weak_text_color());
    let mut named = Rect::NOTHING;
    for place in shown {
        let mut room = across(rect, place).shrink2(vec2(PAD, 0.0));
        if place.column == Column::Name {
            room.min.x = rect.left() + NAMES;
            named = one_line(painter, name, room, text, false);
        } else {
            one_line(painter, texts.get(place.column), room, if selected { text } else { weak }, place.column.at_right());
        }
    }
    named
}

/// Where `place` is in a row or in the titles (`rect`).
fn across(rect: Rect, place: &Place) -> Rect {
    Rect::from_x_y_ranges(rect.left() + place.start..=rect.left() + place.end, rect.y_range())
}

/// The square of the thumbnail in a row.
fn thumb_square(rect: Rect) -> Rect {
    Rect::from_center_size(pos2(rect.left() + PAD + SIDE / 2.0, rect.center().y), vec2(SIDE, SIDE))
}

/// `text` on one line in the middle of `room`, cut with "…" when it is longer, from its left or
/// up to its right; returns where it is.
fn one_line(painter: &egui::Painter, text: &str, room: Rect, color: Color32, at_right: bool) -> Rect {
    let font = egui::TextStyle::Body.resolve(&painter.ctx().global_style());
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.width().max(0.0));
    let galley = painter.layout_job(job);
    let align = if at_right { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
    let at = align.anchor_size(align.pos_in_rect(&room), galley.size());
    painter.galley(at.min, galley, color);
    at
}

/// A row, or a cell, for the screen reader: an entry of a list, with what it says and whether it is
/// selected.
pub(crate) fn said(response: &egui::Response, text: &str, selected: bool) {
    response.widget_info(|| WidgetInfo::labeled(Role::ListBoxOption, true, text));
    response.ctx.accesskit_node_builder(response.id, |node| node.set_selected(selected));
}

#[cfg(test)]
#[path = "grid_list_tests.rs"]
pub(crate) mod tests;
