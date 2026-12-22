//! Thumbnail grid: cells, the ".." cell and the trash strip, selection by mouse, keys and
//! rectangle, and the order thumbnails are made in (the scroll bar: `grid_bar.rs`).

use eframe::egui::{self, Align2, Color32, FontId, Label, Rect, ScrollArea, Sense, Ui, pos2, vec2};

use std::collections::HashSet;

use crate::actions::Act;
use crate::browser::{context_menu, focus_frame, selection_fill};
use crate::icons::{self, Icon};
use crate::{App, Focus, error_bar};
use crate::source;

/// Thumbnail rows loaded right after the visible ones, above and below.
const MARGIN_ROWS: usize = 3;
/// The height of a row of text under the thumbnails (the name, the line of details).
const LINE: f32 = 18.0;

/// Thumbnails kept in memory, in a window around the visible ones: beyond it, when scrolling, the
/// distant ones are reloaded from disk and disappear for a moment. At most 256×256 RGBA, so
/// about 250 MB in the worst case; a smaller folder stays entirely in memory.
const MAX_THUMBS: usize = 1000;

impl App {
    pub(crate) fn grid(&mut self, ui: &mut Ui) {
        if ui.input(|i| i.pointer.primary_pressed()) && ui.rect_contains_pointer(ui.max_rect()) {
            self.focus = Focus::Grid;
        }
        let band = self.grid_background(ui);
        if self.focus == Focus::Grid {
            focus_frame(ui);
        }
        self.trash_bar(ui);
        self.filter_keys(ui.ctx());
        self.filter_bar(ui);
        self.undo_files_key(ui.ctx());
        self.panel_esc(ui.ctx());
        let Some((ndirs, nfiles)) = self.grid_counts(ui) else { return self.hidden_keys(ui.ctx()) };
        let n = ndirs + nfiles;
        // First cell "..", to go up with the mouse too; not at the root, where there is no up.
        let up = usize::from(!self.dir.is_empty());
        let total = n + up;

        let (scroll, cell, cols) = self.grid_layout(ui);
        let rows = total.div_ceil(cols);

        let mut visible_rows = 0..0;
        // Double click and keys (Enter, Backspace) run once the grid is finished: changing folder
        // before or during drawing, the cells would read the new listing with the old counts
        // (crash of 2026-10-20 when re-entering a folder already visited).
        let mut open = None;
        let mut go_up = false;
        crate::grid_bar::bar_style(ui, scroll);
        let content = rows as f32 * cell.y;
        let area = self.grid_area(ui, content);
        let out = area.show_viewport(ui, |ui, viewport| {
            let origin = ui.max_rect().min;
            ui.set_height(rows as f32 * cell.y);
            // The width left over is shared among the columns: it used to stay as a gap on the right.
            let width = (ui.max_rect().width() / cols as f32).max(cell.x);
            // `p`: position in the grid, the ".." cell included.
            let cell_rect = |p: usize| {
                let pos = origin + vec2((p % cols) as f32 * width, (p / cols) as f32 * cell.y);
                Rect::from_min_size(pos, vec2(width, cell.y))
            };
            let first = (viewport.min.y / cell.y).floor().max(0.0) as usize;
            let last = ((viewport.max.y / cell.y).ceil() as usize).min(rows);
            visible_rows = first..last;
            for p in first * cols..(last * cols).min(total) {
                if p < up {
                    go_up |= self.up_cell(ui, cell_rect(p));
                } else if self.grid_cell(ui, cell_rect(p), p - up, ndirs) {
                    open = Some(p - up);
                }
            }
            // A drag from a cell outside its picture and name draws the rectangle too (#362).
            let down = ui.input(|i| i.pointer.primary_down());
            if !down {
                self.band = None;
            }
            let band = (band.0 || std::mem::take(&mut self.drag.band), band.1 || (down && self.band.is_some()), band.2);
            self.drag_band(ui, band, origin, &cell_rect, up, total);
            self.drag_scroll(ui);
            if std::mem::take(&mut self.scroll_to_selected) {
                let p = if self.cursor { self.selected + up } else { 0 };
                ui.scroll_to_rect(cell_rect(p), None);
            }
        });
        if n == 0 {
            let font = egui::TextStyle::Body.resolve(ui.style());
            ui.painter().text(out.inner_rect.center(), Align2::CENTER_CENTER, self.empty_text(), font, ui.visuals().text_color());
        }
        self.grid_rect = Some(out.inner_rect);
        self.jump_box(ui.ctx(), out.inner_rect);
        self.track_bar(ui, out.inner_rect, content, out.state.clamped_offset().y);
        self.prefetch_thumbs(visible_rows, cols, up, ndirs, nfiles);
        if go_up {
            self.go_up();
        } else if let Some(i) = open {
            self.activate(i);
        } else if self.focus == Focus::Grid {
            self.grid_keys(ui.ctx(), cols, n, up);
        }
    }

    /// The style of the scroll bar, the size of a cell and the number of columns.
    fn grid_layout(&self, ui: &Ui) -> (egui::style::ScrollStyle, egui::Vec2, usize) {
        // Bar always visible and wide: the thin one that widens on hover was hard to grab. If
        // egui loses the drag (see `BarDrag`), `bar_offset` continues it.
        // Handle grey like the weak text, darker under the mouse: with the button colour it was
        // barely distinguishable from the light background.
        let mut scroll = egui::style::ScrollStyle::solid();
        scroll.bar_width = 10.0;
        let side = self.thumb_size;
        // A row more when both the name and the line of details are shown (#139): always, so the
        // grid does not move when the details arrive.
        let rows_under = self.detail_rows().count();
        let cell = vec2(side + 16.0, side + 32.0 + rows_under.saturating_sub(1) as f32 * LINE);
        let cols = (((ui.available_width() - scroll.allocated_width()) / cell.x).floor() as usize).max(1);
        (scroll, cell, cols)
    }

    /// The grid's scroll area, at the top of a folder just opened or where the scroll bar was
    /// dragged to.
    fn grid_area(&mut self, ui: &Ui, content: f32) -> ScrollArea {
        // One position per folder, so with `remember_scroll` each one is found where it was;
        // without it, every folder opened starts from the top.
        let mut area = ScrollArea::vertical().id_salt(("grid", &self.base, &self.dir)).auto_shrink(false);
        if std::mem::take(&mut self.scroll_top) && !self.settings.remember_scroll {
            area = area.vertical_scroll_offset(0.0);
        }
        if let Some(rect) = self.grid_rect
            && let Some(offset) = self.bar_offset(ui, rect, content)
        {
            area = area.vertical_scroll_offset(offset);
        }
        area
    }

    /// The empty space behind the cells: the right click gives the actions of the whole folder,
    /// a drag the selection rectangle. Returns the drag: started, going on, Ctrl held.
    pub(crate) fn grid_background(&mut self, ui: &mut Ui) -> (bool, bool, bool) {
        // Right click on the empty space: the actions of the whole folder. The cells come later
        // and are on top, so they keep their own menu.
        // Dragged, it draws a rectangle that selects the cells it touches.
        let background = ui.interact(ui.max_rect(), ui.scope_id().with("grid-background"), Sense::click_and_drag());
        let band = (background.drag_started(), background.dragged(), ui.input(|i| i.modifiers.command));
        if background.drag_stopped() {
            self.band = None;
        }
        background.context_menu(|ui| {
            let t = |id| self.i18n.t(id);
            let mut items = Vec::new();
            // The main action here, when there is something to paste.
            if self.can_paste(&self.dir) {
                items.push(Some((t("menu-paste"), t("key-paste"), Act::Paste(None))));
            }
            if self.items() > 0 {
                items.push(Some((t("menu-select-all"), t("key-select-all"), Act::SelectAll)));
            }
            if !items.is_empty() {
                items.push(None);
            }
            if self.can_make_folder() {
                items.push(Some((t("menu-new-folder"), t("key-new-folder"), Act::NewFolder(None))));
            }
            // As in View: the parent folder, then Refresh.
            items.push(None);
            if !self.dir.is_empty() {
                items.push(Some((t("menu-parent"), t("key-backspace"), Act::Up)));
            }
            items.push(Some((t("menu-refresh"), "F5".into(), Act::Refresh)));
            items.push(Some((t("show-menu"), String::new(), Act::Submenu(self.show_items()))));
            if !source::is_trash(&self.dir) {
                items.push(None);
                items.push(Some((t("menu-duplicates"), String::new(), Act::Duplicates(None))));
            }
            // Inside the trash: what its own right-click menu offered when it was a cell.
            if source::is_trash(&self.dir) {
                let dir = Some(self.dir.clone());
                items.push(None);
                items.push(Some((t("menu-restore-all"), String::new(), Act::Restore(dir.clone()))));
                items.push(Some((t("menu-empty-trash"), String::new(), Act::Delete(dir, true))));
            }
            if let Some(a) = context_menu(ui, items) {
                self.act = Some(a);
            }
        });
        band
    }

    /// Item counts of the open folder (folders, images); `None` when there is nothing to lay
    /// out: the folder still being read, an error, or empty at the root (the message drawn instead).
    pub(crate) fn grid_counts(&self, ui: &mut Ui) -> Option<(usize, usize)> {
        // A place still opening (`opening`), or a folder of a share waited for (`share_wait`): the
        // grid turns as while a folder is read.
        let turning = self.list_hidden();
        let Some(Ok(listing)) = self.listings.get(&self.dir).filter(|_| !turning) else {
            // The message is in the bar (`folder_error`): here only its start, faint, on one line.
            // A phone writing a big file: its folders wait, and the status bar says so (`menu::phone_line`).
            ui.centered_and_justified(|ui| match self.folder_error().filter(|_| !turning) {
                Some(e) => ui.add(egui::Label::new(error_bar::short_text(ui, &e).size(16.0)).truncate().selectable(false)),
                None => ui.spinner(),
            });
            return None;
        };
        let (ndirs, nfiles) = (listing.dirs.len(), listing.files.len());
        let n = ndirs + nfiles;
        // First cell "..", to go up with the mouse too; not at the root, where there is no up.
        let up = usize::from(!self.dir.is_empty());
        if n == 0 && up == 0 {
            // Not selectable: a selectable label filling the grid took the right click from the
            // background, so an empty drive offered no Paste.
            // A phone without storage: as an error above.
            let text = match self.folder_error() {
                Some(e) => error_bar::short_text(ui, &e).size(16.0),
                None => egui::RichText::new(self.empty_text()),
            };
            ui.centered_and_justified(|ui| ui.add(egui::Label::new(text).truncate().selectable(false)));
            return None;
        }
        Some((ndirs, nfiles))
    }

    /// Rectangle dragged on the grid (`band`: started, going on, Ctrl held): the cells it touches
    /// are marked. `origin`: top left of the grid, so the corner follows scrolling.
    pub(crate) fn drag_band(&mut self, ui: &mut Ui, band: (bool, bool, bool), origin: egui::Pos2, cell_rect: &impl Fn(usize) -> Rect, up: usize, total: usize) {
        let pointer = ui.ctx().pointer_interact_pos();
        if let (true, _, keep, Some(at)) = (band.0, band.1, band.2, pointer) {
            let before = if keep { self.marked.clone() } else { HashSet::new() };
            self.band = Some(((at - origin).to_pos2(), before));
        }
        if let (Some((start, before)), true, Some(at)) = (&self.band, band.1, pointer) {
            let start = origin + start.to_vec2();
            let r = Rect::from_two_pos(start, at);
            let mut marked = before.clone();
            marked.extend((up..total).filter(|&p| cell_rect(p).shrink(6.0).intersects(r)).filter_map(|p| self.item_path(p - up)));
            self.marked = marked.into();
            let accent = crate::theme::accent(ui.visuals());
            ui.painter().rect(r, 2.0, accent.gamma_multiply(0.15), egui::Stroke::new(1.0, accent), egui::StrokeKind::Inside);
            // Near the top or bottom edge the grid scrolls, to reach the cells out of sight.
            crate::drag::edge_scroll(ui, at);
        }
    }

    /// Strip at the top of the grid, only where there is a trash: in a folder that has one, the
    /// button to open it; inside a trash, whose it is and the actions on all of it. The buttons
    /// run at the end of the frame (`App::act`).
    pub(crate) fn trash_bar(&mut self, ui: &mut Ui) {
        let inside = source::is_trash(&self.dir);
        let trash = match self.listings.get(&self.dir) {
            Some(Ok(l)) => l.trash.clone(),
            _ => None,
        };
        if trash.is_none() && !inside {
            return;
        }
        let t = |id| self.i18n.t(id);
        let mut act = None;
        let [fill, stroke, text, button] = crate::theme::strip(ui.visuals());
        let frame = egui::Frame::group(ui.style()).fill(fill).stroke(egui::Stroke::new(1.0, stroke)).inner_margin(egui::Margin::symmetric(10, 6));
        frame.show(ui, |ui| {
            // Buttons with their border always shown: without it they looked like plain text.
            ui.visuals_mut().override_text_color = Some(text);
            ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, button);
            ui.visuals_mut().widgets.hovered.bg_stroke = egui::Stroke::new(1.5, button);
            ui.horizontal(|ui| {
                ui.add(icons::image(ui.ctx(), Icon::Trash, 20.0));
                if inside {
                    let folder = source::parent(&self.dir);
                    let name = if folder.is_empty() { self.base.clone() } else { source::name(&folder).to_string() };
                    ui.label(self.i18n.t_args("trash-bar-inside", &[("folder", &name)]));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let dir = Some(self.dir.clone());
                        if ui.button(t("menu-empty-trash")).clicked() {
                            act = Some(Act::Delete(dir.clone(), true));
                        }
                        if ui.button(t("menu-restore-all")).clicked() {
                            act = Some(Act::Restore(dir));
                        }
                    });
                } else if let Some(trash) = trash {
                    ui.label(t("trash-bar-has"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(t("trash-open")).clicked() {
                            act = Some(Act::OpenDir(trash));
                        }
                    });
                }
            });
        });
        if act.is_some() {
            self.act = act;
        }
    }

    /// Whether a cell shows its tooltip: not under a confirmation, and only with the pointer on
    /// the cell itself. egui keeps an open tooltip while the pointer stays inside the widget's
    /// rectangle, also with a window come over it: the guide opened with F1 stayed under the
    /// tooltip of the cell beneath (Windows, 2026-11-10).
    fn cell_tip(&self, response: &egui::Response) -> bool {
        !self.asking() && response.hovered()
    }

    /// Draws the ".." cell, which goes up one level; returns `true` if it was double-clicked.
    pub(crate) fn up_cell(&mut self, ui: &mut Ui, rect: Rect) -> bool {
        let name = self.i18n.t("menu-parent");
        let parent = source::parent(&self.dir);
        let label = if parent.is_empty() { self.display(&parent) } else { self.item_name(&parent) };
        self.drop_zone(ui, rect, crate::drag::To::Here(parent), &label);
        let mut response = ui.interact(rect, ui.scope_id().with("cell-up"), Sense::click());
        if self.cell_tip(&response) {
            response = response.on_hover_text(&name);
        }
        let painter = ui.painter_at(rect);
        let fill = selection_fill(ui, self.focus == Focus::Grid);
        let visuals = ui.visuals();
        if self.up_selected && !self.cursor {
            painter.rect_filled(rect.shrink(2.0), 6.0, fill);
        } else if response.hovered() {
            painter.rect_filled(rect.shrink(2.0), 6.0, visuals.widgets.hovered.weak_bg_fill);
        }
        let side = self.thumb_size;
        let thumb_rect = Rect::from_min_size(pos2(rect.center().x - side / 2.0, rect.min.y + 6.0), vec2(side, side));
        icons::paint(&painter, Icon::Up, Rect::from_center_size(thumb_rect.center(), vec2(side, side) * 0.45));
        let label_rect = Rect::from_min_size(pos2(rect.min.x + 4.0, thumb_rect.max.y + 7.0), vec2(rect.width() - 8.0, 18.0));
        ui.put(label_rect, Label::new(egui::RichText::new("..").color(visuals.text_color())).selectable(false));
        if response.clicked() || response.secondary_clicked() {
            self.up_selected = true;
            self.cursor = false;
            self.focus = Focus::Grid;
        }
        response.context_menu(|ui| {
            let items = vec![Some((self.i18n.t("menu-parent"), self.i18n.t("key-backspace"), Act::Up))];
            if let Some(a) = context_menu(ui, items) {
                self.act = Some(a);
            }
        });
        response.double_clicked()
    }

    /// Draws a cell; returns `true` if it was double-clicked.
    pub(crate) fn grid_cell(&mut self, ui: &mut Ui, rect: Rect, i: usize, ndirs: usize) -> bool {
        let Some(Ok(listing)) = self.listings.get(&self.dir) else { return false };
        let path = if i < ndirs { listing.dirs[i].clone() } else { listing.files[i - ndirs].path.clone() };
        let name = self.item_name(&path);
        // Dragged, from the picture or the name, it carries the selection (#362).
        let mut response = ui.interact(rect, ui.scope_id().with(("cell", i)), Sense::click_and_drag());
        if i < ndirs {
            self.drop_zone(ui, rect, crate::drag::To::Here(path.clone()), &name);
        }
        // Not under a confirmation: the name popping up next to it looked like a highlighted item.
        // A file shows its details (the name under it is often cut, issue #89), a folder its name.
        let rows = self.detail_rows();
        let side = self.thumb_size;
        let label_top = rect.min.y + 6.0 + side + 7.0;
        // Each row in its place in every cell (#139): the name, dimensions and size, the date.
        let row_rect = |k: usize| Rect::from_min_size(pos2(rect.min.x + 4.0, label_top + k as f32 * LINE), vec2(rect.width() - 8.0, 18.0));
        let measures_rect = row_rect(usize::from(rows.name));
        let date_rect = row_rect(usize::from(rows.name) + usize::from(rows.measures));
        let (measures, date) = match i.checked_sub(ndirs).and_then(|f| self.files().get(f)) {
            Some(file) if rows.measures || rows.date => self.details_of(file),
            _ => (None, None),
        };
        if self.cell_tip(&response) {
            // Over the date: which date it is (#139), instead of the file's details.
            let date_tip = date.as_ref().filter(|_| rows.date && ui.rect_contains_pointer(date_rect)).and_then(|(_, tip)| tip.clone());
            response = match (i.checked_sub(ndirs), date_tip) {
                (_, Some(tip)) => response.on_hover_text(tip),
                (Some(file), None) => response.on_hover_ui(|ui| self.file_tooltip(ui, file)),
                (None, None) => response.on_hover_text(&name),
            };
        }
        let painter = ui.painter_at(rect);
        let active = self.focus == Focus::Grid;
        let fill = selection_fill(ui, active);
        let visuals = ui.visuals();
        // Marked items, if any, are the selection; otherwise the cursor's item.
        let selected = match self.marked.is_empty() {
            true => self.cursor && i == self.selected,
            false => self.marked.contains(&path),
        };
        // A selected folder fills its cell; a selected image colours its tile instead.
        if selected && i < ndirs {
            painter.rect_filled(rect.shrink(2.0), 6.0, fill);
        } else if response.hovered() {
            painter.rect_filled(rect.shrink(2.0), 6.0, visuals.widgets.hovered.weak_bg_fill);
        }
        // Centred: cells widen to fill the row.
        let thumb_rect = Rect::from_min_size(pos2(rect.center().x - side / 2.0, rect.min.y + 6.0), vec2(side, side));
        let accent = crate::theme::accent(visuals);
        if i < ndirs {
            icons::paint(&painter, Icon::Folder, Rect::from_center_size(thumb_rect.center(), vec2(side, side) * 0.7));
        } else {
            self.image_tile(&painter, visuals, thumb_rect, i - ndirs, selected, active);
        }
        self.clip_badge(&painter, visuals, thumb_rect, &path);
        let label_rect = row_rect(0);
        // Image names brighter than folder names (they used to be all grey on grey).
        let color = if i < ndirs { visuals.text_color() } else { visuals.text_color().lerp_to_gamma(visuals.strong_text_color(), 0.6) };
        let weak = visuals.weak_text_color();
        let mut text = egui::RichText::new(name).color(color);
        if selected && i >= ndirs {
            text = text.color(accent).strong();
        }
        // Folders keep their name even with the name off: they have no details.
        if rows.name || i < ndirs {
            ui.put(label_rect, Label::new(text).truncate().selectable(false));
        }
        for (shown, text, at) in [(rows.measures, measures, measures_rect), (rows.date, date.map(|(t, _)| t), date_rect)] {
            if let Some(text) = text.filter(|_| shown) {
                ui.put(at, Label::new(egui::RichText::new(text).color(weak)).truncate().selectable(false));
            }
        }

        self.cell_clicks(ui, &response, i, &path);
        let grip = Rect::from_x_y_ranges(thumb_rect.expand(4.0).x_range(), thumb_rect.top() - 4.0..=rect.bottom());
        self.cell_drag(ui, &response, grip, i, &path);
        response.double_clicked()
    }

    /// View > Show in the right-click menu: the current choice ticked.
    fn show_items(&self) -> Vec<crate::browser::MenuItem> {
        let tick = |s| if self.settings.show == s { "✔ " } else { "    " };
        crate::settings::Show::ALL.into_iter().map(|s| Some((format!("{}{}", tick(s), self.i18n.t(s.label())), String::new(), Act::Show(s)))).collect()
    }

    /// The tile of an image (`file`: index among the images) with its thumbnail, a sign while it
    /// is made or if it failed.
    pub(crate) fn image_tile(&self, painter: &egui::Painter, visuals: &egui::Visuals, thumb_rect: Rect, file: usize, selected: bool, active: bool) {
        let side = self.thumb_size;
        let dim = visuals.weak_text_color();
        let accent = crate::theme::accent(visuals);
        // Every image in its own tile, so you can see where one photo ends and the next begins
        // (not folders: they stay recognisable at a glance). Selected: thick border, tinted tile.
        let (tile, tile_stroke) = crate::theme::tile(visuals);
        let tinted = crate::theme::tile_selected(visuals);
        let (tile, stroke) = match (selected, active) {
            (true, true) => (tinted, egui::Stroke::new(3.0, accent)),
            (true, false) => (tinted, egui::Stroke::new(2.0, accent.gamma_multiply(0.6))),
            _ => (tile, egui::Stroke::new(1.0, tile_stroke)),
        };
        painter.rect(thumb_rect.expand(4.0), 6.0, tile, stroke, egui::StrokeKind::Inside);
        match self.thumbs.get(&file) {
            Some(Ok(tex)) => {
                let size = tex.resolution_vec2();
                let scale = (side / size.x).min(side / size.y).min(1.0);
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                // In the centre of the tile: the tile keeps the photo together with its name.
                let image = Rect::from_center_size(thumb_rect.center(), size * scale);
                // Smaller than its pixels: from the halved copy of its size (`mipmap`).
                painter.image(tex.id_at(image.width() * painter.ctx().pixels_per_point() / size.x), image, uv, Color32::WHITE);
                let badge = Rect::from_min_size(image.left_bottom() + vec2(4.0, -28.0), vec2(24.0, 24.0));
                match self.files().get(file).map(|f| f.path.as_str()) {
                    Some(p) if crate::decode::is_video(p) => icons::paint(painter, Icon::Video, badge),
                    // An audio file with its cover.
                    Some(p) if crate::decode::is_audio(p) => icons::paint(painter, Icon::Audio, badge),
                    _ => self.page_mark(painter, image, file),
                }
            }
            // Waiting for an engine to download (#71): the file's sign with the download badge
            // beside it, for an audio file too. The warning is kept for files that are damaged or
            // not supported (2026-11-08).
            Some(Err(e)) if let Some(icon) = engine_sign(e, self.files().get(file).map_or("", |f| f.path.as_str())) => {
                let sign = Rect::from_center_size(thumb_rect.center(), vec2(side * 0.45, side * 0.45));
                icons::paint(painter, icon, sign);
                icons::paint(painter, Icon::Download, Rect::from_min_size(sign.right_bottom() - vec2(side * 0.08, side * 0.14), vec2(side * 0.18, side * 0.18)));
            }
            // Too large for the computer's memory (#177), or a model beyond its cap: a sign and why, in
            // place of the warning.
            Some(Err(e)) if let Some(icon) = too_large_sign(e) => self.paint_too_large(painter, thumb_rect, side, dim, icon),
            // A PDF that asks a password (#425): a lock, not the warning of the damaged files.
            #[cfg(feature = "pdf")]
            Some(Err(e)) if let Some(icon) = locked_sign(e) => {
                icons::paint(painter, icon, Rect::from_center_size(thumb_rect.center(), vec2(side * 0.45, side * 0.45)));
            }
            // An audio file without a cover has no picture: a note in place of the warning.
            Some(Err(_)) if self.files().get(file).is_some_and(|f| crate::decode::is_audio(&f.path)) => {
                icons::paint(painter, Icon::Audio, Rect::from_center_size(thumb_rect.center(), vec2(side * 0.45, side * 0.45)));
            }
            Some(Err(_)) => {
                painter.text(thumb_rect.center(), Align2::CENTER_CENTER, "⚠", FontId::proportional(side * 0.3), dim);
            }
            // Being made: a turning arc, as egui's spinner, so a slow phone does not look stuck
            // (a still "…" looked like nothing happening, 2026-11-08); a video also shows its sign.
            None => {
                let ctx = painter.ctx();
                ctx.request_repaint();
                let turn = ctx.input(|i| i.time) * std::f64::consts::TAU;
                let radius = (side * 0.1).clamp(8.0, 16.0);
                let centre = thumb_rect.center();
                let arc = (0..=24).map(|k| {
                    let a = turn + k as f64 / 24.0 * std::f64::consts::PI * 1.5;
                    centre + radius * vec2(a.cos() as f32, a.sin() as f32)
                });
                painter.add(egui::Shape::line(arc.collect(), egui::Stroke::new(3.0, dim)));
                if self.files().get(file).is_some_and(|f| crate::decode::is_video(&f.path)) {
                    icons::paint(painter, Icon::Video, Rect::from_center_size(centre + vec2(0.0, radius + 18.0), vec2(24.0, 24.0)));
                }
            }
        }
    }

    /// How many pages the TIFF `file` has, when more than one (Piero, 12/12, #439): a number in a
    /// small square at the bottom right of its picture `image`.
    fn page_mark(&self, painter: &egui::Painter, image: Rect, file: usize) {
        let Some(count) = self.files().get(file).and_then(|f| self.pages_known(f)).filter(|n| *n > 1) else { return };
        let text = painter.layout_no_wrap(count.to_string(), FontId::proportional(13.0), Color32::WHITE);
        let size = vec2((text.size().x + 8.0).max(20.0), 20.0);
        let square = Rect::from_min_size(image.right_bottom() - vec2(4.0, 4.0) - size, size);
        painter.rect(square, 3.0, Color32::from_black_alpha(190), egui::Stroke::new(1.0, Color32::from_white_alpha(120)), egui::StrokeKind::Inside);
        painter.galley(square.center() - text.size() / 2.0, text, Color32::WHITE);
    }

    /// The pages of the TIFF `f`, when they were counted: opened, or with its thumbnail.
    pub(crate) fn pages_known(&self, f: &crate::source::File) -> Option<usize> {
        self.page_count(&f.path).or_else(|| self.thumb_state.thumb_infos.get(&crate::thumb_details::version(f))?.pages.map(|n| n as usize))
    }

    /// The thumbnail of a file too large (`too_large_sign`): its sign and, under it, the words.
    fn paint_too_large(&self, painter: &egui::Painter, thumb_rect: Rect, side: f32, dim: Color32, icon: Icon) {
        let sign = Rect::from_center_size(thumb_rect.center() - vec2(0.0, side * 0.12), vec2(side * 0.4, side * 0.4));
        icons::paint(painter, icon, sign);
        let mut job = egui::text::LayoutJob::simple(self.i18n.t("thumb-too-large"), FontId::proportional(12.0), dim, side - 8.0);
        job.halign = egui::Align::Center;
        painter.galley(pos2(thumb_rect.center().x, sign.max.y + 4.0), painter.layout_job(job), dim);
    }

    /// Copied or cut, waiting for Ctrl+V: a badge in the corner; cut items also fade.
    pub(crate) fn clip_badge(&self, painter: &egui::Painter, visuals: &egui::Visuals, thumb_rect: Rect, path: &String) {
        if let Some(clip) = &self.clip
            && clip.base == self.base
            && clip.paths.contains(path)
        {
            if clip.cut {
                painter.rect_filled(thumb_rect.expand(4.0), 6.0, crate::theme::canvas(visuals).gamma_multiply(0.55));
            }
            let badge = Rect::from_center_size(thumb_rect.right_top() + vec2(-8.0, 8.0), vec2(22.0, 22.0));
            icons::paint(painter, if clip.cut { Icon::Cut } else { Icon::Copied }, badge);
        }
    }

    /// Click (with Shift or Ctrl), right click and right-click menu of the cell of item `i`.
    pub(crate) fn cell_clicks(&mut self, ui: &mut Ui, response: &egui::Response, i: usize, path: &String) {
        if response.clicked() {
            let mods = ui.input(|i| i.modifiers);
            if mods.shift {
                self.mark_range(i);
            } else if mods.command {
                // The item selected before is marked too, so Ctrl+click adds to it.
                if self.marked.is_empty()
                    && self.cursor
                    && let Some(p) = self.item_path(self.selected)
                {
                    self.marked.insert(p);
                }
                if !self.marked.remove(path) {
                    self.marked.insert(path.clone());
                }
                self.anchor = i;
            } else {
                self.marked.clear();
                self.anchor = i;
            }
            self.selected = i;
            self.up_selected = false;
            self.cursor = true;
        }
        // The right click selects the item too, so the menu acts on it (on all the marked ones, if
        // it is one of them).
        if response.secondary_clicked() {
            if !self.marked.contains(path) {
                self.marked.clear();
                self.anchor = i;
            }
            self.selected = i;
            self.up_selected = false;
            self.cursor = true;
            self.focus = Focus::Grid;
        }
        response.context_menu(|ui| {
            let items = self.item_menu(Some(path.clone()), Some(Act::Open));
            if let Some(a) = context_menu(ui, items) {
                self.act = Some(a);
            }
        });
    }

    /// Double click or Enter: enters the folder or opens the image in the viewer.
    pub(crate) fn activate(&mut self, i: usize) {
        let Some(Ok(listing)) = self.listings.get(&self.dir) else { return };
        match listing.dirs.get(i) {
            Some(dir) => self.set_dir(dir.clone()),
            None => {
                // A place still opening (`opening`) gives way: it would take the viewer away.
                self.opening = None;
                self.viewing = Some(i - listing.dirs.len());
            }
        }
    }

    /// Rewrites the thumbnail queue when the visible rows or the selection change.
    /// Priority: the selected image, then the visible ones from top to bottom, then the nearby
    /// rows, then all the others in the folder from top to bottom (saved to disk only).
    /// `up`: 1 if the grid starts with the ".." cell.
    pub(crate) fn prefetch_thumbs(&mut self, rows: std::ops::Range<usize>, cols: usize, up: usize, ndirs: usize, nfiles: usize) {
        if self.loader.is_none() || !matches!(self.listings.get(&self.dir), Some(Ok(_))) || self.no_thumbs_emptying() {
            return;
        }
        let to_file = |cell: usize| cell.saturating_sub(up + ndirs).min(nfiles);
        let visible = to_file(rows.start * cols)..to_file(rows.end * cols);
        let near = to_file(rows.start.saturating_sub(MARGIN_ROWS) * cols)..to_file((rows.end + MARGIN_ROWS) * cols);
        self.ask_infos(visible.clone());
        let (Some(loader), Some(Ok(listing))) = (&self.loader, self.listings.get(&self.dir)) else { return };
        let end = (visible.start.saturating_sub(MAX_THUMBS / 2) + MAX_THUMBS).min(nfiles);
        let keep = end.saturating_sub(MAX_THUMBS)..end;
        self.thumbs.retain(|i, _| keep.contains(i));
        self.thumb_state.thumb_keep = keep.clone();

        let selected = self.selected.checked_sub(ndirs).filter(|&i| i < nfiles);
        let key = (visible.clone(), selected, self.generation);
        if self.thumb_state.thumb_queue_key.as_ref() == Some(&key) {
            return;
        }
        let order = thumb_order(selected, visible, near, keep, nfiles, |i| self.thumbs.contains_key(&i), |i| {
            self.thumb_state.generated.contains(&i)
        });
        loader.set_thumb_queue(self.generation, order, || listing.files.clone());
        self.thumb_state.thumb_queue_key = Some(key);
    }
}

/// The sign of a file whose thumbnail waits for an engine to download: the model for the CAD
/// engine, the picture for the additional formats (ImageMagick, #389), the red "PDF" of the add-on for
/// a PDF without the PDF engine (Piero, 12/12), the note for an audio file and the film for a video
/// without the video engine.
fn engine_sign(error: &str, path: &str) -> Option<Icon> {
    #[cfg(feature = "pdf")]
    if crate::pdf::is_missing(error) {
        return Some(Icon::Pdf);
    }
    if error == crate::occt::MISSING {
        Some(Icon::Model)
    } else if error == crate::decode::MAGICK_MISSING {
        Some(Icon::Picture)
    } else if error != crate::video_read::NO_ENGINE {
        None
    } else if crate::decode::is_audio(path) {
        Some(Icon::Audio)
    } else {
        Some(Icon::Video)
    }
}

/// The sign of a thumbnail not made because its file is too large: a picture too large for the
/// memory (`thumb_memory::TOO_LARGE`), a 3D model beyond the cap of its format (`model_limit`).
pub(crate) fn too_large_sign(error: &str) -> Option<Icon> {
    if error == crate::thumb_memory::TOO_LARGE {
        Some(Icon::Picture)
    } else {
        let model = error.split_once('\u{1}').is_some_and(|(id, _)| crate::model_limit::is_error(id)) || crate::occt_engine::is_too_large(error);
        model.then_some(Icon::Model)
    }
}

/// The sign of a PDF that asks a password to be opened (`pdf_password::locked`, by the error's
/// id): the lock, also once opened with its password, as its first page is never kept
/// (`pdf_load::thumbnail`). A damaged PDF keeps the warning.
#[cfg(feature = "pdf")]
pub(crate) fn locked_sign(error: &str) -> Option<Icon> {
    crate::pdf_password::locked(error).then_some(Icon::Lock)
}

/// Order in which thumbnails are generated: selected, visible, nearby rows, the rest of those to
/// keep in memory (even if already on disk, they must be reloaded), then the rest of the folder
/// not yet generated.
fn thumb_order(
    selected: Option<usize>,
    visible: std::ops::Range<usize>,
    near: std::ops::Range<usize>,
    keep: std::ops::Range<usize>,
    nfiles: usize,
    in_memory: impl Fn(usize) -> bool,
    generated: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let mut queued = HashSet::new();
    let near = selected.into_iter().chain(visible).chain(near).chain(keep);
    near.chain((0..nfiles).filter(|&i| !generated(i)))
        .filter(|&i| !in_memory(i) && queued.insert(i))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{engine_sign, thumb_order, too_large_sign};
    use crate::icons::Icon;

    /// Audit 1.9: a row scrolled rewrites the thumbnail queue with the positions only: it held a
    /// copy of the file (path, size, date) of nearly every file of the folder, at every row.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn thumbnail_queue_without_copies_of_the_files() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("grid::tests::thumbnail_queue_without_copies_of_the_files") {
            return;
        }
        const N: usize = 3000;
        let names: Vec<String> = (0..N).map(|i| format!("a-photo-with-the-long-name-a-camera-gives-it-{i:05}.png")).collect();
        let mut h = Harness::new(&folder("queue-copies", &names.iter().map(String::as_str).collect::<Vec<_>>()));
        h.until(|app| app.files().len() == N && app.listing_pending.is_empty(), "the folder listed");
        h.frame(Vec::new());
        h.app.prefetch_thumbs(10..14, 8, 1, 0, N);
        let ((), held) = crate::test_alloc::peak(|| h.app.prefetch_thumbs(20..24, 8, 1, 0, N));
        let per_file = held / N;
        eprintln!("{held} bytes held to queue {N} thumbnails, {per_file} a file");
        assert!(per_file < 64, "{held} bytes held to queue {N} thumbnails: {per_file} a file");
    }

    #[test]
    fn engine_sign_audio() {
        // An audio file without the video engine: the note with the download arrow, as a video.
        assert_eq!(engine_sign(crate::video_read::NO_ENGINE, "a/song.mp3"), Some(Icon::Audio));
        assert_eq!(engine_sign(crate::video_read::NO_ENGINE, "a/clip.mp4"), Some(Icon::Video));
        assert_eq!(engine_sign(crate::occt::MISSING, "a/part.step"), Some(Icon::Model));
        assert_eq!(engine_sign(crate::decode::MAGICK_MISSING, "a/drawing.xcf"), Some(Icon::Picture));
        assert_eq!(engine_sign("damaged", "a/song.mp3"), None);
        #[cfg(feature = "pdf")]
        assert_eq!(engine_sign(&crate::pdf::missing(), "a/contract.pdf"), Some(Icon::Pdf));
    }

    /// #425: a PDF that asks a password gets the lock, by the error's id, whatever its detail or
    /// the language; a damaged PDF keeps the warning; one without the engine the red "PDF" with
    /// the download badge.
    #[cfg(feature = "pdf")]
    #[test]
    fn locked_sign_of_a_pdf_with_a_password() {
        use super::locked_sign;
        use crate::pdf_password::{ASK, LOCKED, WRONG};
        for e in [LOCKED, ASK, WRONG, "pdf-error-password\u{1}the engine's detail"] {
            assert_eq!(locked_sign(e), Some(Icon::Lock), "{e:?}");
            assert_eq!(engine_sign(e, "a/contract.pdf"), None, "{e:?}");
        }
        let said = crate::i18n::I18n::new("it").load_error(LOCKED);
        for e in ["pdf-error-open\u{1}damaged", "pdf-error-passwords\u{1}", "pdf-error-password", said.as_str(), &crate::pdf::missing()] {
            assert_eq!(locked_sign(e), None, "{e:?}");
        }
        assert_eq!(engine_sign(&crate::pdf::missing(), "a/contract.pdf"), Some(Icon::Pdf));
    }

    /// #425, in the grid: the two PDFs that ask a password (the engine able to take it, and one
    /// before 1.4) are drawn with the lock; the damaged one with the warning, the plain one with
    /// its page.
    #[cfg(feature = "pdf")]
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_grid_draws_a_lock_on_a_pdf_with_a_password() {
        use crate::audit_family_1::{Harness, folder, own_folder_with};
        use crate::pdf::fake;
        use eframe::egui::Shape;
        if own_folder_with("grid::tests::the_grid_draws_a_lock_on_a_pdf_with_a_password", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("grid-lock", &[]);
        std::fs::write(dir.join("a.pdf"), fake::file(1, None)).unwrap();
        std::fs::write(dir.join("b.pdf"), fake::locked(fake::file(2, None), "pw", false)).unwrap();
        std::fs::write(dir.join("c.pdf"), fake::locked(fake::file(1, None), "pw", true)).unwrap();
        std::fs::write(dir.join("d.pdf"), b"not a PDF").unwrap();
        let mut h = Harness::new(&dir);
        h.until(|a| a.files().len() == 4 && (0..4).all(|i| a.thumbs.contains_key(&i)), "the thumbnails");
        assert!(h.app.thumbs[&0].is_ok());
        for i in [1, 2] {
            assert_eq!(h.app.thumbs[&i].as_ref().err().and_then(|e| super::locked_sign(e)), Some(Icon::Lock), "{:?}", h.app.thumbs[&i].as_ref().err());
        }
        assert_eq!(h.app.thumbs[&3].as_ref().err().and_then(|e| super::locked_sign(e)), None);
        h.keep_painted = true;
        h.frame(Vec::new());
        let lock = crate::icons::texture(&h.ctx, Icon::Lock, h.app.thumb_size * 0.45).id();
        let locks = h.shapes.iter().filter(|s| matches!(s, Shape::Mesh(m) if m.texture_id == lock)).count();
        assert_eq!(locks, 2, "the locks drawn");
        assert_eq!(h.painted.iter().filter(|(t, _)| t == "⚠").count(), 1, "the warning of the damaged PDF only");
    }

    /// A 3D model beyond the cap of its format gets no thumbnail: in its place the model's sign
    /// with "Too large for a thumbnail", as a picture too large for the memory (Piero, 22/11/2026).
    #[test]
    fn model_over_its_cap_too_large_d1() {
        let mut obj = String::from("v 0 0 0\nv 1 0 0\nv 0 1 0\nf");
        for i in 0..crate::model_limit::OBJ.max + 3 {
            obj.push_str([" 1", " 2", " 3"][i % 3]);
        }
        let e = crate::decode::model_picture(obj.as_bytes(), "a.obj", 64, 48).unwrap_err();
        assert_eq!(too_large_sign(&e), Some(Icon::Model));
        assert_eq!(too_large_sign(&crate::model_limit::PLY_BINARY.check_points(usize::MAX).unwrap_err()), Some(Icon::Model));
        assert_eq!(too_large_sign(crate::thumb_memory::TOO_LARGE), Some(Icon::Picture));
        assert_eq!(too_large_sign("unexpected end of file"), None);
    }

    /// egui keeps a tooltip already open while the pointer stays inside the widget's rectangle,
    /// also when a window has come over it: the guide opened with F1 over a cell stayed under the
    /// cell's tooltip (Windows, 2026-11-10). Asking `hovered` first closes it.
    #[test]
    fn tooltip_not_over_a_window() {
        use eframe::egui::{self, Event, Pos2, RawInput, Rect, Sense, vec2};
        let shown_over_window = |gated: bool| {
            let ctx = egui::Context::default();
            let cell = Rect::from_min_size(Pos2::new(100.0, 100.0), vec2(120.0, 140.0));
            let mut shown = false;
            for frame in 0..40 {
                let window = frame >= 20;
                let time = f64::from(frame) * 0.1;
                let events = if frame == 0 { vec![Event::PointerMoved(cell.center())] } else { vec![] };
                let input = RawInput { time: Some(time), events, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
                shown = false;
                ctx.run_ui(input, |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        let r = ui.interact(cell, ui.scope_id().with("cell"), Sense::click());
                        if !gated || r.hovered() {
                            r.on_hover_ui(|ui| {
                                shown = true;
                                ui.label("tip");
                            });
                        }
                    });
                    if window {
                        egui::Window::new("guide").order(egui::Order::Foreground).fixed_pos(Pos2::new(10.0, 10.0)).show(ui.ctx(), |ui| ui.allocate_space(vec2(600.0, 400.0)));
                    }
                })
                .textures_delta
                .clear();
                if frame == 19 {
                    assert!(shown, "the tooltip opens on the cell first");
                }
            }
            shown
        };
        assert!(shown_over_window(false), "egui keeps it: if this changes, the check in the cells can go");
        assert!(!shown_over_window(true));
    }

    #[test]
    pub(crate) fn order() {
        // 12 images, visible 4..8, nearby 2..10, in memory 1..11, number 9 selected, number 5
        // already in memory, 0 and 11 already on disk.
        let order = thumb_order(Some(9), 4..8, 2..10, 1..11, 12, |i| i == 5, |i| i == 0 || i == 11);
        assert_eq!(order, vec![9, 4, 6, 7, 2, 3, 8, 1, 10]);
    }
}
