//! Thumbnail grid: cells, the ".." cell and the trash strip, selection by mouse, keys and
//! rectangle, and the order thumbnails are made in (the cells: `grid_cell.rs`; the scroll bar:
//! `grid_bar.rs`).

use eframe::egui::{self, Rect, ScrollArea, Sense, Ui, pos2, vec2};

use std::collections::HashSet;

use crate::actions::Act;
use crate::browser::{context_menu, focus_frame};
use crate::icons::{self, Icon};
use crate::{App, Focus, error_bar};
use crate::source;

/// Thumbnail rows loaded right after the visible ones, above and below.
const MARGIN_ROWS: usize = 3;
/// Around the text of an empty folder.
const GAP: f32 = 8.0;
/// The height of a row of text under the thumbnails (the name, the line of details).
pub(crate) const LINE: f32 = 18.0;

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
        self.view_keys(ui.ctx());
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

        // The columns of the details view; none in the cells.
        let columns = if self.details_view() { self.list_titles(ui, scroll.allocated_width()) } else { Vec::new() };
        let mut visible_rows = 0..0;
        // Double click and keys (Enter, Backspace) run once the grid is finished: changing folder
        // before or during drawing, the cells would read the new listing with the old counts
        // (crash of 2026-10-20 when re-entering a folder already visited).
        let mut open = None;
        let mut go_up = false;
        crate::grid_bar::bar_style(ui, scroll);
        let empty = (n == 0).then(|| {
            let room = vec2(ui.available_width() - scroll.allocated_width(), ui.available_height());
            self.empty_said(ui, room, vec2((room.x / cols as f32).max(cell.x), cell.y))
        });
        // The text of an empty folder can be under its row.
        let content = empty.as_ref().map_or(0.0, |(_, at)| at.max.y).max(rows as f32 * cell.y);
        let area = self.grid_area(ui, content, cell.y, cols);
        let out = area.show_viewport(ui, |ui, viewport| {
            let origin = ui.max_rect().min;
            ui.set_height(content);
            if let Some((said, at)) = empty {
                ui.painter().galley(origin + at.center_top().to_vec2(), said, ui.visuals().text_color());
            }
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
            let whole = |y: f32| y as usize * cols;
            self.grid_shown.seen = whole((viewport.min.y / cell.y).ceil())..whole((viewport.max.y / cell.y).floor()).min(total);
            for p in first * cols..(last * cols).min(total) {
                if p < up {
                    go_up |= if columns.is_empty() { self.up_cell(ui, cell_rect(p)) } else { self.up_row(ui, cell_rect(p)) };
                } else if self.grid_item(ui, cell_rect(p), p - up, ndirs, &columns) {
                    open = Some(p - up);
                }
            }
            self.reader_out_of_view(ui, first * cols..(last * cols).min(total), &cell_rect, (up, ndirs), &columns);
            // A drag from a cell outside its picture and name draws the rectangle too (#362).
            // It marks from the frame it starts in to the one it is let go in: when the program is
            // slow there may be no other.
            let (down, let_go) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_released()));
            let started = band.0 || std::mem::take(&mut self.drag.band);
            let band = (started, band.1 || ((down || let_go) && (started || self.band.is_some())), band.2);
            self.drag_band(ui, band, origin, &cell_rect, up, total);
            // Pressed again in the same slow frame: another gesture.
            if !down || let_go {
                self.band = None;
            }
            self.drag_scroll(ui);
            if std::mem::take(&mut self.scroll_to_selected) {
                let p = if self.cursor { self.selected + up } else { 0 };
                ui.scroll_to_rect(cell_rect(p), None);
            }
        });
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

    /// What a folder with nothing in it says, its lines centred on their own zero, and where it
    /// goes from the top left of the grid, `room` large: in the middle, or, in a small window, beside
    /// its only cell, "..", of the size `up`, or under it when that takes the whole row.
    fn empty_said(&self, ui: &Ui, room: egui::Vec2, up: egui::Vec2) -> (std::sync::Arc<egui::Galley>, Rect) {
        let laid = |width: f32| {
            let mut job = egui::text::LayoutJob::simple(self.empty_text(), egui::TextStyle::Body.resolve(ui.style()), ui.visuals().text_color(), width);
            job.halign = egui::Align::Center;
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let (cell, middle) = (Rect::from_min_size(egui::Pos2::ZERO, up), (room / 2.0).to_pos2());
        let said = laid(room.x - 2.0 * GAP);
        let at = Rect::from_center_size(middle, said.size());
        if !at.intersects(cell.expand(GAP)) {
            return (said, at);
        }
        let beside = room.x - up.x - 2.0 * GAP;
        if up.x < room.x && beside > 0.0 {
            let said = laid(beside);
            let at = Rect::from_center_size(pos2(f32::midpoint(up.x, room.x), middle.y.max(said.size().y / 2.0)), said.size());
            return (said, at);
        }
        let at = Rect::from_center_size(pos2(middle.x, up.y + said.size().y / 2.0), said.size());
        (said, at)
    }

    /// The style of the scroll bar, the size of a cell and the number of columns.
    fn grid_layout(&self, ui: &Ui) -> (egui::style::ScrollStyle, egui::Vec2, usize) {
        // Bar always visible and wide: the thin one that widens on hover was hard to grab. If
        // egui loses the drag (see `BarDrag`), `bar_offset` continues it.
        // Handle grey like the weak text, darker under the mouse: with the button colour it was
        // barely distinguishable from the light background.
        let mut scroll = egui::style::ScrollStyle::solid();
        scroll.bar_width = 10.0;
        if self.details_view() {
            return (scroll, vec2(0.0, crate::grid_list::ROW), 1);
        }
        let side = self.thumb_size;
        // A row more when both the name and the line of details are shown (#139): always, so the
        // grid does not move when the details arrive.
        let rows_under = self.detail_rows().count();
        let cell = vec2(side + 16.0, side + 32.0 + rows_under.saturating_sub(1) as f32 * LINE);
        let cols = (((ui.available_width() - scroll.allocated_width()) / cell.x).floor() as usize).max(1);
        (scroll, cell, cols)
    }

    /// Draws item `i`: its row in the details view, with the `columns` that fit, otherwise its cell;
    /// returns `true` if it was double-clicked.
    fn grid_item(&mut self, ui: &mut Ui, rect: Rect, i: usize, ndirs: usize, columns: &[crate::columns::Place]) -> bool {
        if columns.is_empty() { self.grid_cell(ui, rect, i, ndirs) } else { self.list_row(ui, rect, i, ndirs, columns) }
    }

    /// The grid's scroll area, at the top of a folder just opened, where the scroll bar was
    /// dragged to, or on the items in sight before the view changed. `row`: the height of a row of
    /// `cols` items.
    fn grid_area(&mut self, ui: &Ui, content: f32, row: f32, cols: usize) -> ScrollArea {
        // One position per folder, so with `remember_scroll` each one is found where it was;
        // without it, every folder opened starts from the top. Another one in the details view,
        // whose rows are of another height.
        let view = if self.details_view() { "list" } else { "grid" };
        let mut area = ScrollArea::vertical().id_salt((view, &self.base, &self.dir)).auto_shrink(false);
        let (opened, top) = (std::mem::take(&mut self.scroll_top), self.grid_shown.top.take());
        if opened && !self.settings.remember_scroll {
            area = area.vertical_scroll_offset(0.0);
        } else if let Some(top) = top.filter(|_| !opened) {
            let end = (content - ui.available_height()).max(0.0);
            area = area.vertical_scroll_offset(((top / cols) as f32 * row).min(end));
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
        // Dragged, it draws a rectangle that selects the cells it touches. For the mouse only: Tab
        // does not stop on it.
        let background = ui.interact(ui.max_rect(), ui.scope_id().with("grid-background"), Sense::CLICK | Sense::DRAG);
        let band = (background.drag_started(), background.dragged(), crate::input_hook::at_move(ui.ctx()).command);
        // Given up (Esc), from the edge of a cell too, whose drag is not of the background: let go, it
        // ends once it has marked what it touches (`drag_band`).
        let (esc, let_go) = ui.input(|i| (i.key_pressed(egui::Key::Escape), i.pointer.primary_released()));
        if esc || (background.drag_stopped() && !let_go) {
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
            if let Some(a) = context_menu(ui, self.waiting_items(items)) {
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
        let (let_go, pressed, pointer) = ui.input(|i| (crate::input_hook::drag_let_go(i).map(|(at, _)| at), i.pointer.press_origin(), i.pointer.interact_pos()));
        let pointer = let_go.or(pointer);
        // From where the button went down: in a slow frame the pointer is far from there already.
        if let (true, _, keep, Some(at)) = (band.0, band.1, band.2, pressed.or(pointer)) {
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
            if let_go.is_none() {
                crate::drag::edge_scroll(ui, at);
            }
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

    /// View > Show in the right-click menu: the current choice ticked.
    fn show_items(&self) -> Vec<crate::browser::MenuItem> {
        let tick = |s| if self.settings.show == s { "✔ " } else { "    " };
        crate::settings::Show::ALL.into_iter().map(|s| Some((format!("{}{}", tick(s), self.i18n.t(s.label())), String::new(), Act::Show(s)))).collect()
    }

    /// Double click or Enter: enters the folder or opens the image in the viewer.
    pub(crate) fn activate(&mut self, i: usize) {
        let Some(Ok(listing)) = self.listings.get(&self.dir) else { return };
        match listing.dirs.get(i) {
            Some(dir) => self.set_dir(dir.clone()),
            None => {
                let file = i - listing.dirs.len();
                // An encrypted file asks its password (#19): there is nothing to look at.
                if let Some(f) = listing.files.get(file).filter(|f| crate::decode::is_encrypted(&f.path)) {
                    return self.open_decrypt(Some(f.path.clone()));
                }
                // A place still opening (`opening`) gives way: it would take the viewer away.
                self.opening = None;
                self.viewing = Some(file);
            }
        }
    }

    /// Rewrites the thumbnail queue when the visible rows or the selection change.
    /// Priority: the selected image, then the visible ones from top to bottom, then the nearby
    /// rows, then all the others in the folder from top to bottom (saved to disk only).
    /// `up`: 1 if the grid starts with the ".." cell.
    pub(crate) fn prefetch_thumbs(&mut self, rows: std::ops::Range<usize>, cols: usize, up: usize, ndirs: usize, nfiles: usize) {
        if self.loader.is_none() || !matches!(self.listings.get(&self.dir), Some(Ok(_))) || self.no_thumbs_emptying() || self.closing_itself() {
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
        // No thumbnail of an encrypted file, which is not read.
        let sealed = |i: usize| listing.files.get(i).is_some_and(|f| crate::decode::is_encrypted(&f.path));
        let order = thumb_order(selected, visible, near, keep, nfiles, |i| self.thumbs.contains_key(&i) || sealed(i), |i| {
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
pub(crate) fn engine_sign(error: &str, path: &str) -> Option<Icon> {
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

    /// An empty folder says so without covering "..", from the least window to a large one, with
    /// thumbnails small and large, in the cells and in the rows; in the middle where there is room.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_empty_folder_is_said_beside_its_up_cell() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use crate::grid_list::{ROW, View};
        use eframe::egui::{Rect, vec2};
        if own_folder("grid::tests::an_empty_folder_is_said_beside_its_up_cell") {
            return;
        }
        let dir = folder("grid-empty", &["a.png"]);
        std::fs::create_dir(dir.join("nothing here")).unwrap();
        let mut h = Harness::new(&dir);
        let inside = h.app.item_path(0).unwrap();
        h.app.set_dir(inside);
        h.until(|a| matches!(a.listings.get(&a.dir), Some(Ok(l)) if l.files.is_empty()), "the empty folder");
        h.keep_painted = true;
        for view in [View::Grid, View::Details] {
            h.app.act = Some(crate::actions::Act::View(view));
            for (size, thumb) in [(crate::frame::LEAST_WINDOW.into(), 160.0), (crate::frame::LEAST_WINDOW.into(), 256.0), (vec2(900.0, 500.0), 256.0), (vec2(1280.0, 800.0), 160.0)] {
                for lang in ["it", "en"] {
                    (h.size, h.app.thumb_size, h.app.i18n) = (size, thumb, crate::i18n::I18n::new(lang));
                    (0..3).for_each(|_| h.frame(Vec::new()));
                    // From the top, whatever the size before left in sight.
                    (h.app.scroll_top, h.app.settings.remember_scroll) = (true, false);
                    h.frame(Vec::new());
                    let what = format!("{view:?}, {size:?}, {thumb}, {lang}");
                    let grid = h.app.grid_rect.unwrap();
                    let said = h.painted.iter().find(|(t, _)| *t == h.app.empty_text()).unwrap_or_else(|| panic!("{what}: not said")).1;
                    // The first cell, "..", at the least; or its row.
                    let up = if view == View::Details { vec2(grid.width(), ROW) } else { vec2(h.app.thumb_size + 16.0, h.app.thumb_size + 32.0) };
                    assert!(!said.intersects(Rect::from_min_size(grid.min, up)), "{what}: {said:?} over the first {up:?} of {grid:?}");
                    if grid.width() > 2.0 * up.x + 20.0 {
                        assert!(grid.contains_rect(said), "{what}: {said:?} out of {grid:?}");
                    }
                    if size.x == 1280.0 {
                        assert!((said.center() - grid.center()).length() < 12.0, "{what}: not in the middle");
                    }
                }
            }
        }
    }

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
