//! Metadata panel under the grid, and the status bar of the viewer.

use eframe::egui::{self, Align2, Color32, Rect, ScrollArea, Sense, Ui, pos2, vec2};

use crate::i18n::I18n;
use crate::meta::Group;
use crate::{App, human, meta};
use crate::source;

/// The note of the status bar, when it goes away by itself and the video that said it: part of
/// `App` (moved out of `main.rs` on 2026-12-15, audit A.3).
#[derive(Default)]
pub(crate) struct Status {
    /// In the status bar until the next source: the phone is open through the desktop's mount.
    pub(crate) status_note: Option<String>,
    /// When a passing `status_note` goes away by itself (`egui` time), such as a file removed.
    pub(crate) note_until: Option<f64>,
    /// The video that said `status_note` and what it said (subtitles chosen, frames kept): the
    /// note goes once the viewer leaves that video (`video_subs::video_note_left`).
    pub(crate) video_note: Option<(String, String)>,
    /// The error of a work that failed, as the error bar was given it, and the addresses it is of
    /// (`App::say_failed`).
    pub(crate) failed_said: Option<(String, Vec<String>)>,
    /// What the error bar said last of the home folder opened in place of one out of reach, and the
    /// address of that place (`App::go_home_saying`, `place_root`).
    pub(crate) home_said: Option<(String, String)>,
}

impl App {
    pub(crate) fn meta_shown(&self, g: meta::Group) -> bool {
        !self.settings.meta_hidden.iter().any(|k| k == g.key())
    }

    /// Opens or closes a metadata box (X, menu, button) and remembers it.
    pub(crate) fn show_meta(&mut self, g: meta::Group, show: bool) {
        self.settings.meta_hidden.retain(|k| k != g.key());
        if !show {
            self.settings.meta_hidden.push(g.key().to_string());
        }
        self.settings.save();
    }

    /// Whether a metadata box is open: the ℹ button is on then.
    pub(crate) fn any_meta_shown(&self) -> bool {
        meta::Group::ALL.into_iter().any(|g| self.meta_shown(g))
    }

    /// The ℹ button: closes all the boxes if one is open, otherwise reopens them all.
    pub(crate) fn toggle_all_meta(&mut self) {
        let any = self.any_meta_shown();
        for g in meta::Group::ALL {
            self.show_meta(g, !any);
        }
    }

    /// Metadata boxes of the selected image, side by side below the grid; each one closes with
    /// its X and reopens from the View menu or the ℹ button.
    pub(crate) fn meta_panel(&mut self, ui: &mut Ui) {
        self.meta_title_bar(ui);
        if self.settings.meta_collapsed {
            return;
        }
        // Of the listing as the grid shows it: none while the grid turns over one not shown
        // (Piero, 9/12: nothing of it shown meanwhile).
        let shown = self.shown_listing();
        let file = self.selected.checked_sub(shown.map_or(0, |l| l.dirs.len())).filter(|_| self.cursor);
        let file = file.and_then(|i| shown?.files.get(i).map(|f| (i, f.clone())));
        // Of a TIFF of several pages, the one the viewer showed last (#439).
        let page = file.as_ref().map_or(0, |(_, f)| self.page_last_shown(&f.path));
        if let (Some((i, f)), Some(loader)) = (&file, &self.loader)
            && (self.meta_asked != Some((self.generation, *i)) || self.meta_wait.page != page)
        {
            loader.load_meta(self.generation, *i, f.clone(), page);
            if self.meta_asked == Some((self.generation, *i)) {
                // Those of another page of the same file.
                self.meta = None;
            }
            (self.meta_asked, self.meta_wait.page) = (Some((self.generation, *i)), page);
        }
        // While the new data arrive the previous image's stay for a moment: the values that do
        // not change (make, model, lens…) stay still instead of blinking through "Reading…",
        // which comes only when the answer is slow (`meta_wait`).
        let (meta, reading) = self.meta_for_boxes(file.as_ref().map(|(i, _)| *i), ui.ctx());
        let t = |id: &str| self.i18n.t(id);
        let drawing = file.as_ref().is_some_and(|(_, f)| crate::cad_convert::can_convert(&f.path));
        let note = match (&file, &meta) {
            (None, _) => t("meta-none-selected"),
            (Some(_), None) if reading => t("meta-loading"),
            (Some(_), None) => String::new(),
            (_, Some(Err(e))) => self.i18n.told(e),
            (_, Some(Ok(None))) if drawing => t("cad-props-none"),
            (_, Some(Ok(None))) => t("meta-no-exif"),
            _ => String::new(),
        };
        // A video or an audio file without the video engine: no box but File has anything, so
        // the note once beside it, not repeated in every box.
        let played = file.as_ref().is_some_and(|(_, f)| crate::decode::is_played(&f.path));
        let alone = matches!(meta, Some(Err(_))) && played && !crate::mpv::available();
        let meta = meta.and_then(|m| m.ok().flatten());
        let mut close = None;
        // A fixed height (`meta_size`): a taller box scrolls, a shorter one leaves room below,
        // and the grid above never jumps from one file to the next.
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                for g in boxes(alone, drawing, |g| self.meta_shown(g)) {
                    egui::Frame::group(ui.style()).show(ui, |ui| ui.vertical(|ui| {
                        self.meta_box(ui, g, file.as_ref().map(|(_, f)| f), meta.as_ref(), &note, &mut close);
                    }));
                }
                if alone {
                    egui::Frame::group(ui.style()).show(ui, |ui| ui.vertical(|ui| {
                        ui.set_width(NOTE_WIDTH);
                        ui.add(egui::Label::new(&note).wrap());
                    }));
                }
            });
        });
        if let Some(g) = close {
            self.show_meta(g, false);
        }
    }

    /// The metadata panel under the grid, when a box is open.
    pub(crate) fn meta_bottom(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if !self.any_meta_shown() {
            return;
        }
        // Collapsed, its own id: the open panel's remembered height does not hold the bar.
        let panel = if self.settings.meta_collapsed {
            egui::Panel::bottom("meta-bar")
        } else {
            egui::Panel::bottom("meta").exact_size(self.meta_size(ctx))
        };
        panel.show(ui, |ui| self.meta_panel(ui));
    }

    /// Height of the open metadata panel: its part of the window, between the title bar with
    /// two lines and half the window.
    pub(crate) fn meta_size(&self, ctx: &egui::Context) -> f32 {
        let window = ctx.content_rect().height();
        (self.settings.meta_size * window).clamp(META_MIN.min(window / 2.0), window / 2.0)
    }

    /// The top edge of the open panel, dragged up or down: its height, kept as a part of the window.
    /// For the mouse only: Tab does not stop on it.
    fn meta_resize(&mut self, ui: &Ui) {
        let top = ui.max_rect().top() - ui.spacing().item_spacing.y;
        let edge = Rect::from_x_y_ranges(ui.max_rect().x_range(), top - 4.0..=top + 4.0);
        let drag = ui.interact(edge, egui::Id::unique("meta-resize"), Sense::DRAG).on_hover_cursor(egui::CursorIcon::ResizeVertical);
        if let Some(d) = crate::input_hook::drag_moved(ui, &drag) {
            let window = ui.ctx().content_rect().height();
            let size = self.meta_size(ui.ctx()) - d.y;
            self.settings.meta_size = size.clamp(META_MIN.min(window / 2.0), window / 2.0) / window;
        }
        if drag.drag_stopped() {
            self.settings.save();
        }
    }

    /// Title bar of the metadata panel.
    pub(crate) fn meta_title_bar(&mut self, ui: &mut Ui) {
        // Title bar: a click anywhere, or on the button on the right, collapses and reopens the
        // panel; dragging its top edge changes the panel's height (`meta_resize`).
        let collapsed = self.settings.meta_collapsed;
        let (rect, bar) = ui.allocate_exact_size(vec2(ui.available_width(), ui.spacing().interact_size.y), Sense::click());
        let font = egui::TextStyle::Body.resolve(ui.style());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, self.i18n.t("meta-title"), font, ui.visuals().strong_text_color());
        let button_rect = Rect::from_min_max(pos2(rect.right() - 26.0, rect.top()), rect.max);
        let hint = self.i18n.t(if collapsed { "meta-expand" } else { "meta-collapse" });
        let button = ui.put(button_rect, crate::icons::small(ui, if collapsed { crate::icons::Line::ChevronUp } else { crate::icons::Line::Down })).on_hover_text(&hint);
        let bar = bar.on_hover_text(hint).on_hover_cursor(egui::CursorIcon::PointingHand);
        if !collapsed {
            self.meta_resize(ui);
        }
        if bar.clicked() || button.clicked() {
            self.settings.meta_collapsed = !collapsed;
            log!("metadata collapsed: {}", !collapsed);
            self.settings.save();
        }
    }

    /// One metadata box (`g`) with its X (`close`), its fields, or `note` without metadata.
    pub(crate) fn meta_box(&self, ui: &mut Ui, g: Group, file: Option<&source::File>, meta: Option<&meta::Meta>, note: &str, close: &mut Option<Group>) {
        let t = |id: &str| self.i18n.t(id);
        ui.set_width(250.0);
        ui.horizontal(|ui| {
            ui.strong(t(&format!("meta-{}", g.key())));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(crate::icons::small(ui, crate::icons::Line::Close)).on_hover_text(t("meta-close")).clicked() {
                    *close = Some(g);
                }
            });
        });
        ui.separator();
        if g == Group::File {
            self.file_box(ui, file, meta);
            return;
        }
        let Some(m) = meta else {
            ui.weak(note);
            return;
        };
        let fields: Vec<_> = m.fields.iter().filter(|(fg, _, _)| *fg == g).collect();
        let gps = m.gps.filter(|_| g == Group::Gps);
        if fields.is_empty() && gps.is_none() {
            ui.weak(t("meta-empty"));
        }
        egui::Grid::new(("meta", g.key())).num_columns(2).show(ui, |ui| {
            if let Some((lat, lon)) = gps {
                ui.weak(t("meta-coords"));
                ui.label(format!("{lat:.6}, {lon:.6}"));
                ui.end_row();
            }
            for (_, label, value) in fields {
                // A name the drawing gives (`cad_meta`) as it is; a heading in bold.
                match label.strip_prefix('=') {
                    Some(own) => ui.weak(own),
                    None if value.is_empty() => ui.strong(t(label)),
                    None => ui.weak(t(label)),
                };
                ui.label(self.meta_value(label, value));
                ui.end_row();
            }
        });
        if let Some((lat, lon)) = gps {
            let url = format!("https://www.openstreetmap.org/?mlat={lat}&mlon={lon}#map=16/{lat}/{lon}");
            ui.hyperlink_to(t("meta-map"), url);
        }
    }

    /// The File box: name, size on disk (exact too), file date and, once the metadata are read,
    /// the pixels; shown also for files without metadata.
    fn file_box(&self, ui: &mut Ui, file: Option<&source::File>, meta: Option<&meta::Meta>) {
        let t = |id: &str| self.i18n.t(id);
        let Some(f) = file else {
            ui.weak(t("meta-none-selected"));
            return;
        };
        egui::Grid::new(("meta", "file")).num_columns(2).show(ui, |ui| {
            for (label, value) in file_rows(&self.i18n, f, meta) {
                ui.weak(t(label));
                ui.add(egui::Label::new(value).truncate());
                ui.end_row();
            }
        });
    }

    /// Tooltip of a file of the grid (`file`: index among the images): the File box's lines, the
    /// pixels only if its metadata were already read (no file is read for a tooltip). Two columns
    /// (#118): the labels in bold and right-aligned, so every value starts at the same place.
    pub(crate) fn file_tooltip(&self, ui: &mut Ui, file: usize) {
        let Some(f) = self.files().get(file) else { return };
        let meta = match &self.meta {
            Some((i, Ok(Some(m)))) if *i == file => Some(m),
            _ => None,
        };
        let mut rows = file_hint(&self.i18n, f, meta);
        // What the grid read for the line under the thumbnail (#139): the size in pixels if the
        // metadata are not read yet, and the date inside the file beside the file's own date.
        if let Some(info) = self.thumb_state.thumb_infos.get(&crate::thumb_details::version(f)) {
            let pixels = self.i18n.t("meta-pixels");
            if let Some([w, h]) = info.pixels.filter(|_| !rows.iter().any(|(l, _)| *l == pixels)) {
                rows.push((pixels, format!("{w} × {h}")));
            }
            let pages = self.i18n.t("meta-pages");
            if let Some(n) = info.pages.filter(|n| *n > 1 && !rows.iter().any(|(l, _)| *l == pages)) {
                rows.push((pages, n.to_string()));
            }
            if let Some(taken) = &info.taken {
                let label = if crate::decode::is_played(&f.path) { "tip-recorded" } else { "tip-taken" };
                let at = rows.iter().position(|(l, _)| *l == self.i18n.t("meta-file-date")).map_or(rows.len(), |i| i + 1);
                rows.insert(at, (self.i18n.t(label), self.meta_value("meta-taken", taken)));
            }
        }
        if crate::decode::is_encrypted(&f.path) {
            ui.label(self.i18n.t("crypt-tip"));
        }
        let font = egui::FontId::new(egui::TextStyle::Body.resolve(ui.style()).size, egui::FontFamily::Name(crate::fonts::BOLD.into()));
        let color = ui.visuals().text_color();
        // The labels' column as wide as the longest label, each one right-aligned in it.
        let size = rows.iter().map(|(label, _)| ui.painter().layout_no_wrap(label.clone(), font.clone(), color).size()).fold(egui::Vec2::ZERO, egui::Vec2::max);
        egui::Grid::new("file-tooltip").num_columns(2).show(ui, |ui| {
            for (label, value) in rows {
                ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    ui.label(egui::RichText::new(label).font(font.clone()));
                });
                ui.label(value);
                ui.end_row();
            }
        });
        // A PDF without its thumbnail because the engine does not start here: why (the viewer's words).
        #[cfg(feature = "pdf")]
        if matches!(self.thumbs.get(&file), Some(Err(e)) if crate::pdf::is_unsafe(e)) {
            ui.add(egui::Label::new(self.i18n.t(crate::pdf_engine::UNSAFE)).wrap());
        }
    }

    /// The frame or page shown of the open file, in the status bar: of a PDF with the arrows and
    /// the number to type over (`pdf_page`, #396); an animation's or a TIFF's as a text.
    /// Nothing until the file is `there`, but the place of a PDF's.
    fn place_status(&self, ui: &mut Ui, path: &str, there: bool) {
        #[cfg(feature = "pdf")]
        if self.pdf_page_status(ui, path) {
            return;
        }
        if !there {
            return;
        }
        if let Some((id, place)) = self.frames_status(path) {
            ui.separator();
            crate::frames_view::counter(ui, &self.i18n, id, place, egui::RichText::new);
        }
    }

    /// The size in the viewer's status bar: of a PDF the page shown, in millimetres (#396; not the
    /// pixels its first page was drawn at); of the others the pixels.
    fn size_text(&self, path: &str, [w, h]: [u32; 2]) -> String {
        #[cfg(feature = "pdf")]
        if let Some([w, h]) = self.pdf_page_mm(path) {
            return self.i18n.t_args("status-page-mm", &[("w", &w.to_string()), ("h", &h.to_string())]);
        }
        #[cfg(not(feature = "pdf"))]
        let _ = path;
        self.pixels_text([w, h])
    }

    fn pixels_text(&self, [w, h]: [u32; 2]) -> String {
        self.i18n.t_args("convert-pixels", &[("w", &w.to_string()), ("h", &h.to_string())])
    }

    /// The size of a picture or a video in the status bar, its place kept before it is known.
    fn pixels_status(&self, ui: &mut Ui, size: Option<String>) {
        crate::bar_rows::kept(ui, size.as_deref(), &self.pixels_text([10000; 2]));
    }

    /// A 3D model in the status bar of the viewer: its triangles, what its reader did differently,
    /// the frames a second while it moves, the zoom and the section.
    fn model_status(&self, ui: &mut Ui) {
        let mesh = self.viewed_mesh().map(|(_, mesh)| mesh);
        let triangles = |n: usize| self.i18n.t_args("model-triangles", &[("n", &n.to_string())]);
        crate::bar_rows::kept(ui, mesh.as_ref().map(|m| triangles(m.tris.len())).as_deref(), &triangles(1_000_000));
        if let Some(mesh) = &mesh {
            self.model_warnings(ui, mesh);
        }
        // Its place also while the model is still: it comes with the first frames drawn.
        let fps = mesh.as_ref().and_then(|_| self.model_fps()).map(|n| fps_text(&self.i18n, &n.to_string()));
        crate::bar_rows::kept(ui, fps.as_deref(), &fps_text(&self.i18n, "000"));
        crate::bar_rows::kept(ui, mesh.as_ref().map(|_| format!("{:.0}%", self.zoom_shown * 100.0)).as_deref(), "0000%");
        if mesh.is_some() {
            self.section_bar(ui);
        }
    }

    /// Status bar of the viewer, like the grid's: name, position, pixels, size on disk, date
    /// taken (or modified, without EXIF or with the metadata boxes closed).
    /// The Keys button (`keys_window`), on a CAD drawing with layers the Layers button, and while
    /// measuring with results Copy; on a picture the zoom group beside Keys (`zoom_bar`), with
    /// what it asks for.
    pub(crate) fn viewer_status(&self, ui: &mut Ui, current: usize) -> ([Option<egui::Response>; 3], Option<crate::zoom::Ask>) {
        let files = self.files();
        let Some(f) = files.get(current) else { return ([None, None, None], None) };
        ui.visuals_mut().override_text_color = Some(Color32::WHITE);
        let top_copy = self.measure_row(ui);
        // On more rows in a narrow window (`bar_rows`): the date went under Keys at 520 px.
        let (mut buttons, zoom) = crate::bar_rows::rows(ui, |ui| {
            self.phone_waiting(ui);
            // The same note as the grid's bar: a file gone from the device, say.
            if let Some(note) = &self.status.status_note {
                ui.label(crate::theme::alert(note.clone()));
                ui.separator();
            }
            ui.label(source::shown(&f.path));
            ui.separator();
            // As in the title: it was "5 / 8" with "4 of 6" there, in a folder with encrypted files.
            let (at, total) = self.viewer_place(current);
            crate::bar_rows::steady(ui, &format!("{at} / {total}"), &format!("{total} / {total}"));
            // The picture (or the page) shown; `None` for what has no zoom beside Keys. What comes
            // with the file has its place, blank, before it is read (`bar_rows::kept`, D316).
            let mut picture = None;
            if crate::model::is_model(&f.path) {
                self.model_status(ui);
            } else if crate::cad::is_cad(&f.path) {
                self.cad_status(ui, current);
            } else if crate::decode::is_video(&f.path) {
                self.pixels_status(ui, self.video_size().map(|size| self.pixels_text(size)));
            } else if !crate::decode::is_played(&f.path) {
                let shown = self.full.get(&current).and_then(|r| r.as_ref().ok());
                // Its own size, as the metadata panel: not the reduced one beyond 8192 px, nor the
                // 2048 px an SVG is drawn at.
                let size = shown.map(|tex| {
                    let [w, h] = self.own_sizes.get(&f.path).copied().unwrap_or_else(|| tex.resolution().map(|n| n as u32));
                    self.size_text(&f.path, if self.turn.sideways() { [h, w] } else { [w, h] })
                });
                self.pixels_status(ui, size);
                self.place_status(ui, &f.path, shown.is_some());
                picture = Some(shown.is_some());
            }
            self.save_status(ui, &f.path);
            ui.separator();
            ui.label(self.human_size(f.size));
            let taken = match &self.meta {
                Some((i, Ok(Some(m)))) if *i == current && m.page().is_none_or(|(at, _)| at == self.page_last_shown(&f.path)) => m.fields.iter().find(|(_, l, _)| *l == "meta-taken").map(|(_, l, v)| self.meta_value(l, v)),
                _ => None,
            };
            // The date taken, read after the picture, in the place of the file's.
            let widest = shown_value(&self.i18n, "meta-taken", "2000-10-20 00:00:00");
            crate::bar_rows::kept(ui, taken.or_else(|| self.file_date(&f.modified)).as_deref(), &widest);
            self.status_buttons(ui, current, picture)
        });
        if top_copy.is_some() {
            buttons[2] = top_copy;
        }
        (buttons, zoom)
    }

    /// A drawing in the status bar of the viewer: its size, sheet, comparison, their warnings
    /// and the zoom.
    fn cad_status(&self, ui: &mut Ui, current: usize) {
        // A drawing has no pixels: its own size, in its unit.
        // Never more digits than here (`cad::readable`), nor a longer unit.
        let widest = crate::cad::size_text(9999.0, 9999.0, &self.i18n.t("cad-units"), "");
        crate::bar_rows::kept(ui, self.cad_size_text(current).as_deref(), &widest);
        for text in [self.cad_sheet_name(current), self.compare_text(current)].into_iter().flatten() {
            ui.separator();
            ui.label(text);
        }
        for warning in [self.compare_units(current), self.cad_pictures_note(current)].into_iter().flatten() {
            ui.separator();
            ui.label(crate::theme::alert(warning));
        }
        crate::bar_rows::kept(ui, Some(&format!("{:.0}%", self.zoom_shown * 100.0)), "0000%");
    }

    /// What the model's reader did differently from the file (a glTF node with two parents,
    /// #179), in the status bar.
    fn model_warnings(&self, ui: &mut Ui, mesh: &crate::model::Mesh) {
        for id in &mesh.warnings {
            ui.separator();
            ui.label(crate::theme::alert(self.i18n.t(id)));
        }
    }

    /// While measuring, when the results do not fit beside the file's details: on a row of their
    /// own above them, on more lines if needed, with Copy; before, they were cut short with "…".
    fn measure_row(&self, ui: &mut Ui) -> Option<egui::Response> {
        let (parts, results) = self.measure_parts()?;
        if ui.data(|d| d.get_temp::<bool>(measure_fits_id())).unwrap_or(true) {
            return None;
        }
        let copy = ui.horizontal_top(|ui| {
            let button = crate::icons::bar_text(ui, self.i18n.t("measure-copy"));
            let width = ui.available_width() - if results { 80.0 } else { 0.0 };
            ui.scope(|ui| {
                ui.set_max_width(width);
                ui.add(egui::Label::new(measure_text(ui, &parts)).wrap());
            });
            results.then(|| ui.add(button).on_hover_text(self.i18n.t("key-copy")))
        });
        ui.separator();
        copy.inner
    }

    /// The right of the viewer's status bar: Keys, on a `picture` the zoom group beside it
    /// (#152; its place alone until the picture is there, `Some(false)`), Layers on a drawing with
    /// layers (its place on the others), and while measuring the results (or how to go on) with
    /// Copy. Together they go on a row of their own when they do not fit (`bar_rows`).
    fn status_buttons(&self, ui: &mut Ui, current: usize, picture: Option<bool>) -> ([Option<egui::Response>; 3], Option<crate::zoom::Ask>) {
        // On the right, out of the way: the keys, listed when asked. Blue on white (`bar_text`).
        let button = |id: &str| crate::icons::bar_text(ui, self.i18n.t(id));
        let (layers, copy) = (button("cad-layers-title"), button("measure-copy"));
        let layers_on = self.cad_layers_off().is_none();
        // A PDF with layers too (PDF38).
        #[cfg(feature = "pdf")]
        let layers_on = layers_on || self.pdf_layers().is_some();
        // What may have them, known only once read: the button's place, blank (D316).
        let may_layers = self.files().get(current).is_some_and(|f| crate::cad::is_cad(&f.path) || crate::decode::is_pdf(&f.path));
        let measure = self.measure_parts();
        crate::bar_rows::right_end(ui, "viewer-status", |ui| {
            let keys = self.keys_hint(current).map(|_| self.keys_button(ui));
            let zoom = picture.and_then(|there| {
                ui.add_visible(there, egui::Separator::default());
                self.zoom_group(ui, there)
            });
            let layers = may_layers.then(|| ui.add_visible(layers_on, layers).on_hover_text(self.i18n.t("key-layers"))).filter(|_| layers_on);
            // While measuring: the results (or how to go on) take the room left, Copy beside.
            // The results on a row of their own (`measure_row`) when they did not fit here last time.
            let fits = ui.data(|d| d.get_temp::<bool>(measure_fits_id())).unwrap_or(true);
            let copy = measure.as_ref().filter(|_| fits).and_then(|(_, results)| results.then(|| ui.add(copy).on_hover_text(self.i18n.t("key-copy"))));
            // The buttons need their room; the results are cut to what is left.
            let need = ui.min_rect().width();
            if let Some((parts, _)) = measure {
                // Measured the same way wherever the results are, so the choice does not swing.
                let job = measure_text(ui, &parts);
                let wide = ui.painter().layout_job(job.clone()).size().x;
                let room = ui.available_width() - if fits { 0.0 } else { ui.spacing().interact_size.x + 30.0 };
                let now = wide + 16.0 <= room;
                if now != fits {
                    ui.data_mut(|d| d.insert_temp(measure_fits_id(), now));
                    ui.ctx().request_discard("the measure's row chosen");
                }
                if fits {
                    ui.separator();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| crate::theme::one_line(ui, job, crate::measure_view::joined(&parts)));
                }
            }
            (([keys, layers, copy], zoom), need)
        })
    }

    /// Value of a metadata field as shown (`shown_value`).
    pub(crate) fn meta_value(&self, label: &str, value: &str) -> String {
        shown_value(&self.i18n, label, value)
    }
}

/// Value of a metadata field as shown: Fluent ids translated, dates in the language's format,
/// numbers with the language's decimal separator (saved with a dot, MBN).
fn shown_value(i18n: &I18n, label: &str, value: &str) -> String {
    if value.starts_with("meta-") || label == "meta-xmp-label" {
        // Colour labels: one id each ("meta-label-red, meta-label-blue"), or Lightroom's own names.
        return value.split(", ").map(|v| if v.starts_with("meta-") { i18n.t(v) } else { v.to_string() }).collect::<Vec<_>>().join(", ");
    }
    let formatted = match label {
        "meta-taken" if value.contains(' ') => value.parse::<jiff::civil::DateTime>().ok().map(|d| d.strftime(&i18n.t("date-format")).to_string()),
        // Only the day when the IPTC or the XMP says no time.
        "meta-taken" => value.parse::<jiff::civil::Date>().ok().map(|d| d.strftime(&i18n.t("date-day-format")).to_string()),
        "meta-gps-date" => value.parse::<jiff::civil::Date>().ok().map(|d| d.strftime(&i18n.t("date-day-format")).to_string()),
        "meta-fps" => Some(fps_value(i18n, value)),
        "meta-audio" => Some(audio_value(i18n, value)),
        // As the EXIF library writes them: "f/1.8", "4.2 mm" (MBN).
        "meta-aperture" | "meta-focal" => Some(human::decimal(i18n, value)),
        _ => unit(label).map(|id| format!("{} {}", human::decimal(i18n, value), i18n.t(id))),
    };
    formatted.unwrap_or_else(|| value.to_string())
}

/// Whether the measure's results fit on the status bar's row (`measure_row`).
fn measure_fits_id() -> egui::Id {
    egui::Id::unique("measure-fits")
}

/// Measure's line in the status bar: a yellow label, as the other things under way (#367); before,
/// white like the rest of the bar, it could hardly be seen. Its names in the bold font, values and
/// explanations in the regular one (#383).
fn measure_text(ui: &Ui, parts: &[(String, bool)]) -> egui::text::LayoutJob {
    crate::theme::alert_parts(parts, ui.style(), ui.text_valign())
}

/// Width of the note that stands for the boxes without data (two boxes and the gap between).
const NOTE_WIDTH: f32 = 512.0;
/// Smallest height of the open metadata panel: the title bar and two lines of a box.
const META_MIN: f32 = 110.0;

/// The boxes drawn, those not closed (`shown`); `alone`: only File, the others have nothing to
/// show and one note says why (the video engine missing).
/// The boxes for a file: with `alone` only File; a CAD `drawing` has File and Drawing, the
/// others have every box but Drawing.
fn boxes(alone: bool, drawing: bool, shown: impl Fn(Group) -> bool) -> Vec<Group> {
    let fits = |g: Group| match g {
        Group::File => true,
        _ if alone => false,
        Group::Drawing => drawing,
        _ => !drawing,
    };
    Group::ALL.into_iter().filter(|&g| shown(g) && fits(g)).collect()
}

/// The File box's lines (label id, value): name, size on disk (exact too), file date and, once
/// the metadata are read (`meta`), the pixels. Lines without a value are left out.
fn file_rows(i18n: &I18n, f: &source::File, meta: Option<&meta::Meta>) -> Vec<(&'static str, String)> {
    let t = |id: &str| i18n.t(id);
    let field = |label: &str| meta.and_then(|m| m.fields.iter().find(|(_, l, _)| *l == label).map(|(_, _, v)| v.clone()));
    let pixels = field("meta-width").zip(field("meta-height")).map(|(w, h)| format!("{w} × {h} {}", t("unit-px")));
    let mut size = human::size(i18n, f.size);
    if f.size >= 1024 {
        size += &format!(" ({} {})", grouped(f.size, &t("thousands-separator")), human::bytes_word(i18n, f.size));
    }
    let pages = meta.and_then(|m| m.page()).filter(|(_, total)| *total > 1);
    let pages = pages.map(|(at, total)| i18n.t_args("meta-pages-of", &[("total", &total.to_string()), ("n", &(at + 1).to_string())]));
    let rows = [
        ("meta-file-name", Some(source::shown(&f.path).trim_end_matches('/').to_string())),
        ("meta-file-size", Some(size)),
        ("meta-file-date", human::date(i18n, &f.modified)),
        ("meta-pixels", pixels),
        ("meta-pages", pages),
    ];
    rows.into_iter().filter_map(|(label, value)| value.map(|v| (label, v))).collect()
}

/// The grid's tooltip on a file: the File box's lines, as (label, value) in the interface's language.
fn file_hint(i18n: &I18n, f: &source::File, meta: Option<&meta::Meta>) -> Vec<(String, String)> {
    file_rows(i18n, f, meta).into_iter().map(|(label, v)| (i18n.t(label), v)).collect()
}

/// A number of frames a second as shown: "30 fps", the unit from the language files.
fn fps_text(i18n: &crate::i18n::I18n, n: &str) -> String {
    format!("{n} {}", i18n.t("unit-fps"))
}

/// The unit of a value saved as a number (`meta`), as a Fluent id; `None` for the other labels.
fn unit(label: &str) -> Option<&'static str> {
    Some(match label {
        "meta-width" | "meta-height" => "unit-px",
        "meta-altitude" => "unit-m",
        "meta-speed-avg" | "meta-speed-max" => "unit-kmh",
        "meta-bitrate" => "unit-mbits",
        "meta-exposure" => "unit-seconds",
        _ => return None,
    })
}

/// A video's audio (`meta::from_video`: codec, kHz and channels apart) as shown: "AAC 48 kHz
/// stereo", the units and the channels in the user's language.
fn audio_value(i18n: &I18n, value: &str) -> String {
    let mut parts = value.split(meta::APART);
    let mut text = parts.next().unwrap_or_default().to_string();
    if let Some(rate) = parts.next().filter(|r| !r.is_empty()) {
        text += &format!(" {} {}", human::decimal(i18n, rate), i18n.t("unit-khz"));
    }
    let channels = match parts.next().and_then(|n| n.parse::<i64>().ok()) {
        Some(1) => i18n.t("meta-audio-mono"),
        Some(2) => i18n.t("meta-audio-stereo"),
        Some(n) => i18n.t_args("meta-audio-channels", &[("n", &n.to_string())]),
        None => return text,
    };
    format!("{text} {channels}")
}

/// The frames a second of a video (`meta::from_video`) as shown. Saved in the cache as the
/// number; with " fps" after it by the versions before 0.79.0 (audit 4.16), shown the same.
fn fps_value(i18n: &crate::i18n::I18n, value: &str) -> String {
    fps_text(i18n, &human::decimal(i18n, value.strip_suffix(" fps").unwrap_or(value)))
}

/// 245464190 → "245.464.190" with `sep` between the groups of three digits.
fn grouped(n: u64, sep: &str) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod bar_rows_tests;

#[cfg(test)]
mod bar_tests;

#[cfg(test)]
mod tests {
    /// The panel dragged by its top edge is as high as where the button is let go, also when the last
    /// move comes in one frame with it and the pointer goes on: that move was lost.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn height_let_go_in_a_slow_frame() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::{Event, Id, Modifiers, PointerButton, vec2};
        if own_folder("meta_panel::tests::height_let_go_in_a_slow_frame") {
            return;
        }
        let mut h = Harness::new(&folder("meta-slow", &["a.png"]));
        h.app.show_meta(crate::meta::Group::File, true);
        (h.app.settings.meta_collapsed, h.app.settings.meta_size) = (false, 0.25);
        (0..3).for_each(|_| h.frame(Vec::new()));
        let start = h.app.meta_size(&h.ctx);
        let at = h.ctx.read_response(Id::unique("meta-resize")).expect("no edge of the panel").rect.center();
        let up = |by: f32| at - vec2(0.0, by);
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        for e in [Event::PointerMoved(at), button(at, true), Event::PointerMoved(up(20.0))] {
            h.frame(vec![e]);
        }
        h.frame(vec![Event::PointerMoved(up(50.0)), button(up(50.0), false), Event::PointerMoved(up(90.0))]);
        h.frame(Vec::new());
        let now = h.app.meta_size(&h.ctx);
        assert!((now - start - 50.0).abs() < 0.5, "from {start} to {now}, not 50 more");
    }

    /// Audit 4.16: the units of the frames a second come from the language files, the text as
    /// before; a value saved with its unit by an earlier version is shown the same.
    #[test]
    fn frames_a_second_as_before() {
        for (lang, fps) in [("en", "29.97 fps"), ("it", "29,97 fps")] {
            let i18n = crate::i18n::I18n::new(lang);
            assert_eq!(super::fps_text(&i18n, "000"), "000 fps");
            assert_eq!((super::fps_value(&i18n, "29.97"), super::fps_value(&i18n, "30 fps")), (fps.to_string(), "30 fps".to_string()));
            // MBN: as saved by the versions before, with its unit, in the language's numbers too.
            assert_eq!(super::fps_value(&i18n, "29.97 fps"), fps);
        }
    }

    /// Audit 4.16 (MU): the units and the words of the values saved as numbers (`meta`) come
    /// from the language files where they are shown; the audio's channels said in each language.
    #[test]
    fn units_and_channels_in_every_language() {
        use crate::i18n::I18n;
        let (en, it) = (I18n::new("en"), I18n::new("it"));
        for (i18n, sep) in [(&en, "."), (&it, ",")] {
            let shown = |label: &str, value: &str| super::shown_value(i18n, label, value);
            assert_eq!((shown("meta-width", "4000"), shown("meta-height", "3000")), ("4000 px".to_string(), "3000 px".to_string()));
            assert_eq!(shown("meta-altitude", "-123.4"), format!("-123{sep}4 m"));
            assert_eq!((shown("meta-speed-avg", "32"), shown("meta-speed-max", "51")), ("32 km/h".to_string(), "51 km/h".to_string()));
            assert_eq!(shown("meta-bitrate", "2"), "2 Mbit/s");
            assert_eq!((shown("meta-exposure", "1/33"), shown("meta-exposure", "2.5")), ("1/33 s".to_string(), format!("2{sep}5 s")));
            // MBN: the aperture and the focal length as the EXIF library writes them.
            assert_eq!((shown("meta-aperture", "f/1.8"), shown("meta-focal", "4.2 mm")), (format!("f/1{sep}8"), format!("4{sep}2 mm")));
            assert_eq!(shown("meta-audio", "AAC\u{1}48\u{1}2"), "AAC 48 kHz stereo");
            assert_eq!(shown("meta-audio", "OPUS\u{1}48\u{1}1"), "OPUS 48 kHz mono");
            assert_eq!(shown("meta-audio", "PCM\u{1}\u{1}"), "PCM");
            assert_eq!(shown("meta-audio", "H.265 (HEVC)\u{1}\u{1}2"), "H.265 (HEVC) stereo");
        }
        assert_eq!(super::shown_value(&en, "meta-audio", "AAC\u{1}44.1\u{1}6"), "AAC 44.1 kHz 6 channels");
        // MBN: the language's decimal separator in kHz and Mbit/s, never in the codec's name.
        assert_eq!(super::shown_value(&it, "meta-audio", "AAC\u{1}44.1\u{1}6"), "AAC 44,1 kHz 6 canali");
        assert_eq!(super::shown_value(&it, "meta-audio", "H.265 (HEVC)\u{1}44.1\u{1}2"), "H.265 (HEVC) 44,1 kHz stereo");
        assert_eq!(super::shown_value(&en, "meta-bitrate", "2.5"), "2.5 Mbit/s");
        assert_eq!(super::shown_value(&it, "meta-bitrate", "2.5"), "2,5 Mbit/s");
    }

    /// The grid's tooltip on a file: full name, size, date, and the pixels only once known.
    #[test]
    fn file_tooltip_lines() {
        use crate::i18n::I18n;
        use crate::meta::{Group, Meta};
        let f = crate::source::File { path: "DCIM/Camera/a rather long holiday name.jpg".into(), size: 4_089_123, modified: String::new() };
        let en = I18n::new("en");
        let row = |label: &str, value: &str| (label.to_string(), value.to_string());
        assert_eq!(super::file_hint(&en, &f, None), [row("Name", "a rather long holiday name.jpg"), row("Size", "3.9\u{a0}MB (4,089,123 bytes)")]);
        let bytes = |i18n: &I18n, size| super::file_hint(i18n, &crate::source::File { size, ..f.clone() }, None).remove(1).1;
        assert_eq!([0, 1, 2].map(|n| bytes(&en, n)), ["0\u{a0}bytes", "1\u{a0}byte", "2\u{a0}bytes"], "once, under 1 KB");
        assert_eq!(bytes(&I18n::new("it"), 1), "1\u{a0}byte");
        let meta = Meta { fields: vec![(Group::Image, "meta-width", "4000".into()), (Group::Image, "meta-height", "3000".into())], gps: None };
        let it = I18n::new("it");
        let dated = crate::source::File { modified: "1776333600".into(), ..f };
        let rows = super::file_hint(&it, &dated, Some(&meta));
        assert_eq!(rows.len(), 4, "{rows:?}");
        assert_eq!(rows[0], row("Nome", "a rather long holiday name.jpg"));
        assert_eq!(rows[1], row("Dimensione", "3,9\u{a0}MB (4.089.123 byte)"));
        assert!(rows[2].0 == "Data del file" && rows[2].1.contains("/2026 "), "{:?}", rows[2]);
        assert_eq!(rows[3], row("Pixel", "4000 × 3000 px"));
    }

    /// Without the video engine only the File box stays, if not closed: the note is said once,
    /// not in every box.
    #[test]
    fn engine_note_once() {
        use crate::meta::Group;
        assert_eq!(super::boxes(false, false, |_| true), [Group::File, Group::Camera, Group::Shot, Group::Image, Group::Gps, Group::Info]);
        assert_eq!(super::boxes(true, false, |_| true), [Group::File]);
        assert!(super::boxes(true, false, |g| g != Group::File).is_empty());
        assert_eq!(super::boxes(false, false, |g| g != Group::Camera).len(), 5);
        // A drawing: its properties beside the File box, nothing of a photo.
        assert_eq!(super::boxes(false, true, |_| true), [Group::File, Group::Drawing]);
    }

    #[test]
    fn digits_in_groups() {
        assert_eq!(super::grouped(245464190, "."), "245.464.190");
        assert_eq!(super::grouped(999, "."), "999");
        assert_eq!(super::grouped(1000, " "), "1 000");
    }
}
