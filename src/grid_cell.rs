//! The cells of the thumbnail grid: "..", folders and files, the picture of each with its signs, and
//! what a click on one does. Moved out of `grid.rs`, which was past 800 lines (#449).

use eframe::egui::{self, Align2, Color32, FontId, Label, Rect, Sense, Ui, pos2, vec2};

use crate::actions::Act;
use crate::browser::{context_menu, selection_fill};
use crate::grid::{LINE, engine_sign, too_large_sign};
#[cfg(feature = "pdf")]
use crate::grid::locked_sign;
use crate::icons::{self, Icon};
use crate::source;
use crate::tab_order::said;
use crate::{App, Focus};

/// Under this side a thumbnail has no room for the signs over it: the least of the slider.
const SMALL: f32 = 64.0;

impl App {
    /// Whether a cell shows its tooltip: not under a confirmation, and only with the pointer on
    /// the cell itself. egui keeps an open tooltip while the pointer stays inside the widget's
    /// rectangle, also with a window come over it: the guide opened with F1 stayed under the
    /// tooltip of the cell beneath (Windows, 2026-11-10).
    pub(crate) fn cell_tip(&self, response: &egui::Response) -> bool {
        !self.asking() && response.hovered()
    }

    /// Draws the ".." cell, which goes up one level; returns `true` if it was double-clicked.
    pub(crate) fn up_cell(&mut self, ui: &mut Ui, rect: Rect) -> bool {
        let name = self.i18n.t("menu-parent");
        let parent = source::parent(&self.dir);
        let label = if parent.is_empty() { self.display(&parent) } else { self.item_name(&parent) };
        self.drop_zone(ui, rect, crate::drag::To::Here(parent), &label);
        let mut response = ui.interact(rect, said::cell(ui, "cell-up"), Sense::click());
        crate::grid_list::said(&response, &name, self.up_selected && !self.cursor);
        self.reader_on_up(&response);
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
        self.up_clicks(&response);
        response.double_clicked()
    }

    /// Click and right-click menu of "..".
    pub(crate) fn up_clicks(&mut self, response: &egui::Response) {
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
    }

    /// Draws a cell; returns `true` if it was double-clicked.
    pub(crate) fn grid_cell(&mut self, ui: &mut Ui, rect: Rect, i: usize, ndirs: usize) -> bool {
        let Some(Ok(listing)) = self.listings.get(&self.dir) else { return false };
        let path = if i < ndirs { listing.dirs[i].clone() } else { listing.files[i - ndirs].path.clone() };
        let name = self.item_name(&path);
        // Dragged, from the picture or the name, it carries the selection (#362).
        // Known by its path (`cell_clicks`).
        let mut response = ui.interact(rect, said::cell(ui, ("cell", &path)), Sense::click_and_drag());
        let selected = self.is_selected(i, &path);
        crate::grid_list::said(&response, &name, selected);
        self.reader_on_item(&response, i);
        if i < ndirs {
            self.folder_said(&response, &name);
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

        let opened = self.cell_clicks(ui, &response, i, &path);
        let grip = Rect::from_x_y_ranges(thumb_rect.expand(4.0).x_range(), thumb_rect.top() - 4.0..=rect.bottom());
        self.cell_drag(ui, &response, grip, i, &path);
        opened
    }

    /// ".." drawn in `r`: said to a screen reader when the keys are on it (`reader_on`).
    pub(crate) fn reader_on_up(&self, r: &egui::Response) {
        if self.focus == Focus::Grid && self.up_selected && !self.cursor {
            self.reader_on(r);
        }
    }

    /// Item `i` drawn in `r`: as `reader_on_up`. Of several selected, the one the arrows move.
    pub(crate) fn reader_on_item(&self, r: &egui::Response, i: usize) {
        if self.focus == Focus::Grid && self.cursor && i == self.selected {
            self.reader_on(r);
        }
    }

    /// The item the keys are on is not among those `drawn` (positions): the grid is still scrolling
    /// to it, or was scrolled away from it. A screen reader is told of it all the same, in its
    /// place and with the id and the words of its cell or row: the window alone would have the
    /// keyboard meanwhile, and its title would be said at every row the arrows scroll. Nothing is
    /// drawn, and it is no stop of Tab.
    pub(crate) fn reader_out_of_view(&self, ui: &Ui, drawn: std::ops::Range<usize>, cell_rect: &impl Fn(usize) -> Rect, (up, ndirs): (usize, usize), columns: &[crate::columns::Place]) {
        let p = if self.cursor { self.selected + up } else { 0 };
        if self.focus != Focus::Grid || !(self.cursor || self.up_selected && up == 1) || drawn.contains(&p) || !crate::tab_order::reader_asked(ui.ctx()) {
            return;
        }
        let (cell, up_cell) = if columns.is_empty() { ("cell", "cell-up") } else { ("row", "row-up") };
        let at = |id| ui.interact(cell_rect(p), id, Sense::hover());
        if !self.cursor {
            let r = at(said::cell(ui, up_cell));
            crate::grid_list::said(&r, &self.i18n.t("menu-parent"), true);
            return self.reader_on(&r);
        }
        let Some((path, texts)) = self.item_texts(self.selected, ndirs) else { return };
        let (r, name) = (at(said::cell(ui, (cell, &path))), self.item_name(&path));
        crate::grid_list::said(&r, &texts.said(&name, columns), self.is_selected(self.selected, &path));
        if columns.is_empty() && self.selected < ndirs {
            self.folder_said(&r, &name);
        }
        self.reader_on(&r);
    }

    /// Whether item `i` (`path`) is shown selected: the marked items, if any, are the selection;
    /// otherwise the cursor's item.
    pub(crate) fn is_selected(&self, i: usize, path: &str) -> bool {
        match self.marked.is_empty() {
            true => self.cursor && i == self.selected,
            false => self.marked.contains(path),
        }
    }

    /// The tile of an image (`file`: index among the images) with its thumbnail.
    pub(crate) fn image_tile(&self, painter: &egui::Painter, visuals: &egui::Visuals, thumb_rect: Rect, file: usize, selected: bool, active: bool) {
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
        self.thumb_picture(painter, visuals, thumb_rect, file);
    }

    /// The thumbnail of an image (`file`: index among the images) in the square `thumb_rect`, a
    /// sign while it is made or if it failed. In a small square (a row of the details view, whose
    /// columns say the kind of file) the signs are larger, and those over the thumbnail left out.
    pub(crate) fn thumb_picture(&self, painter: &egui::Painter, visuals: &egui::Visuals, thumb_rect: Rect, file: usize) {
        let side = thumb_rect.width();
        let small = side < SMALL;
        let sign = Rect::from_center_size(thumb_rect.center(), egui::Vec2::splat(side * if small { 0.7 } else { 0.45 }));
        let dim = visuals.weak_text_color();
        match self.thumbs.get(&file) {
            // An encrypted file (#19): the lock, by its name; it is never read here.
            _ if self.files().get(file).is_some_and(|f| crate::decode::is_encrypted(&f.path)) => icons::paint(painter, Icon::Lock, sign),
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
                    _ if small => {}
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
                icons::paint(painter, icon, sign);
                let beside = Rect::from_min_size(sign.right_bottom() - vec2(side * 0.08, side * 0.14), vec2(side * 0.18, side * 0.18));
                icons::paint(painter, Icon::Download, if small { Rect::from_min_max(thumb_rect.max - vec2(16.0, 16.0), thumb_rect.max) } else { beside });
            }
            // Too large for the computer's memory (#177), or a model beyond its cap: a sign and why, in
            // place of the warning.
            Some(Err(e)) if let Some(icon) = too_large_sign(e).filter(|_| small) => icons::paint(painter, icon, sign),
            Some(Err(e)) if let Some(icon) = too_large_sign(e) => self.paint_too_large(painter, thumb_rect, side, dim, icon),
            // A PDF that asks a password (#425): a lock, not the warning of the damaged files.
            #[cfg(feature = "pdf")]
            Some(Err(e)) if let Some(icon) = locked_sign(e) => icons::paint(painter, icon, sign),
            // An audio file without a cover has no picture: a note in place of the warning.
            Some(Err(_)) if self.files().get(file).is_some_and(|f| crate::decode::is_audio(&f.path)) => icons::paint(painter, Icon::Audio, sign),
            Some(Err(_)) => {
                painter.text(thumb_rect.center(), Align2::CENTER_CENTER, "⚠", FontId::proportional(side * if small { 0.5 } else { 0.3 }), dim);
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
                if !small && self.files().get(file).is_some_and(|f| crate::decode::is_video(&f.path)) {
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

    /// Whether `path` is among those of `clip`. Of many, from a set made once: each cell went through
    /// the whole list at every frame (audit 30/12 N26.5).
    pub(crate) fn copied(&self, clip: &crate::transfer::Clip, path: &String) -> bool {
        if clip.paths.len() < 100 {
            return clip.paths.contains(path);
        }
        self.grid_shown.copied.borrow_mut().get_or_insert_with(|| clip.paths.iter().cloned().collect()).contains(path)
    }

    /// Copied or cut, waiting for Ctrl+V: a badge in the corner; cut items also fade.
    pub(crate) fn clip_badge(&self, painter: &egui::Painter, visuals: &egui::Visuals, thumb_rect: Rect, path: &String) {
        if let Some(clip) = &self.clip
            && clip.base == self.base
            && self.copied(clip, path)
        {
            if clip.cut {
                painter.rect_filled(thumb_rect.expand(4.0), 6.0, crate::theme::canvas(visuals).gamma_multiply(0.55));
            }
            let badge = Rect::from_center_size(thumb_rect.right_top() + vec2(-8.0, 8.0), if thumb_rect.width() < SMALL { vec2(16.0, 16.0) } else { vec2(22.0, 22.0) });
            icons::paint(painter, if clip.cut { Icon::Cut } else { Icon::Copied }, badge);
        }
    }

    /// Click (with Shift or Ctrl), right click and right-click menu of the cell of item `i`; returns
    /// `true` if it was double-clicked. The items move while the mouse is busy with one (a folder
    /// read again, the order by resolution): `response` is of `path`, not of the position, so the
    /// menu open and the button held stay with it, and of a double click both must be on it. By
    /// position, Delete went to the file that had taken its place. On a slow computer both clicks
    /// may come in one frame, where egui tells only the last (CLIUNO): there the presses tell.
    pub(crate) fn cell_clicks(&mut self, ui: &mut Ui, response: &egui::Response, i: usize, path: &String) -> bool {
        let mut opened = false;
        if response.clicked() {
            let before = self.grid_shown.clicked.replace(path.clone());
            opened = response.double_clicked() && (before.as_ref() == Some(path) || pressed_twice(ui, response.rect));
            let mods = ui.input(crate::input_hook::at_release);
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
        opened
    }
}

/// Whether the main button was pressed twice in `rect` in this frame alone.
fn pressed_twice(ui: &Ui, rect: Rect) -> bool {
    let here = |e: &&egui::Event| matches!(e, egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } if rect.contains(*pos));
    ui.input(|i| i.events.iter().filter(here).count() > 1)
}
