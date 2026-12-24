//! Menu bar, toolbar and status bar.

pub(crate) mod keys;
pub(crate) mod keys_ui;

use std::cell::Cell;

use eframe::egui::{self, Color32};

use crate::navigation::Go;
use crate::actions::{Act, transform_items};
use crate::{App, icons, meta, settings, source, transform, version};
use crate::selection::{Kind, SAVED_AS, fits, none_of, starred};

/// The address bar's field: F1 while typing in it opens the page on addresses (`help_spot`).
pub(crate) fn address_id() -> egui::Id {
    egui::Id::unique("address")
}

/// The menus of the bar are not in the round of Tab (Piero, 24/11): they will be reached with Alt
/// and F10 (#322). One reached by Tab gives the keyboard on, in the same direction, to the next
/// control drawn (or, with Shift+Tab, to the last one: egui's way with nothing focused).
fn skip_tab(r: egui::Response) {
    let ctx = &r.ctx;
    let (now, tab, back) = (ctx.cumulative_frame_nr(), ctx.input(|i| i.key_pressed(egui::Key::Tab)), ctx.input(|i| i.modifiers.shift));
    let key = egui::Id::unique("menu-tab-frame");
    if tab {
        ctx.data_mut(|d| d.insert_temp(key, now));
    }
    // Shift+Tab gives the focus a frame later (egui's `id_next_frame`).
    let by_tab = ctx.data(|d| d.get_temp::<u64>(key)).is_some_and(|f| f + 1 >= now);
    if r.has_focus() && by_tab && !egui::Popup::is_any_open(ctx) {
        ctx.memory_mut(|m| {
            m.surrender_focus(r.id);
            m.move_focus(if back { egui::FocusDirection::Previous } else { egui::FocusDirection::Next });
        });
    }
}

impl App {
    /// Every keyboard or double-click action also has a menu item, with the shortcut next to it.
    /// The menus only record the chosen item; the action runs afterwards, with access to the whole app.
    pub(crate) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        // A Cell: the plain items, the radio buttons and the check boxes all record into it.
        let act = Cell::new(None);
        // As in most programs: XnView MP (Edit, Tools with the settings), Explorer and Dolphin
        // (Rename and Delete in File); no Go menu, as image viewers; Bookmarks as the browsers.
        // On more rows in a narrow window (`bar_rows`): Help was cut at 400 px.
        keys_ui::start(ui.ctx());
        egui::MenuBar::new().ui(ui, |ui| crate::bar_rows::rows(ui, |ui| {
            let t = |id| self.i18n.t(id);
            skip_tab(keys_ui::bar_menu(ui, t("menu-file"), |ui| self.file_menu(ui, &act)));
            skip_tab(keys_ui::bar_menu(ui, t("menu-edit"), |ui| self.edit_menu(ui, &act)));
            skip_tab(keys_ui::bar_menu(ui, t("menu-image"), |ui| self.image_menu(ui, &act)));
            skip_tab(keys_ui::bar_menu(ui, t("menu-view"), |ui| self.view_menu(ui, &act)));
            skip_tab(keys_ui::bar_menu(ui, t("menu-bookmarks"), |ui| {
                if let Some(a) = self.bookmark_items(ui, true) {
                    act.set(Some(a));
                }
            }));
            skip_tab(keys_ui::bar_menu(ui, t("menu-tools"), |ui| self.tools_menu(ui, &act)));
            skip_tab(keys_ui::bar_menu(ui, t("menu-help"), |ui| self.help_menu(ui, &act)));
            crate::bar_rows::right_end(ui, "menu", |ui| {
                // Left out of the guide's pictures, which it would date.
                #[cfg(feature = "shots")]
                let version_shown = !crate::shots::active();
                #[cfg(not(feature = "shots"))]
                let version_shown = true;
                // Only where it fits: in a narrow window it was drawn over the Help menu.
                let text = version_text(crate::test_copy::BUILT);
                let font = egui::TextStyle::Body.resolve(ui.style());
                let width = ui.painter().layout_no_wrap(text.clone(), font, ui.visuals().weak_text_color()).size().x;
                // Not counted in what the right end needs: shown only where it fits.
                let mut version_width = 0.0;
                if version_shown && ui.available_width() >= width + ui.spacing().item_spacing.x {
                    version_width = ui.weak(text).rect.width() + ui.spacing().item_spacing.x;
                }
                if let Some(r) = &self.update {
                    // Red: as a plain button it went unnoticed.
                    let id = if r.in_store() { "update-in-store" } else { "update-install" };
                    let text = self.i18n.t_args(id, &[("version", &r.version)]);
                    pick(&act, ui.add(crate::theme::alert_button(text)), Act::Update);
                }
                self.engine_bar(ui);
                self.cad_engine_bar(ui);
                #[cfg(feature = "pdf")]
                self.pdf_engine_bar(ui);
                self.magick_bar(ui);
                ((), (ui.min_rect().width() - version_width).max(0.0))
            });
        }));
        keys_ui::finish(ui.ctx());
        if let Some(a) = act.take() {
            self.run(ui.ctx(), a);
        }
    }

    fn file_menu(&self, ui: &mut egui::Ui, act: &Cell<Option<Act>>) {
        let t = |id| self.i18n.t(id);
        self.entry(ui, act, None, item(t("menu-new-window"), String::new()), Act::NewWindow);
        ui.separator();
        self.entry(ui, act, None, item(t("menu-open-location"), String::new()), Act::Address);
        self.entry(ui, act, None, item(t("menu-servers"), String::new()), Act::Servers);
        self.entry(ui, act, self.new_folder_off(), item(t("menu-new-folder"), t("key-new-folder")), Act::NewFolder(None));
        self.entry(ui, act, self.new_image_off(), item(t("menu-new-image"), t("key-new-image")), Act::NewImage);
        self.entry(ui, act, self.new_image_off(), item(t("menu-open-clipboard"), String::new()), Act::OpenClipboard);
        ui.separator();
        // Also when it cannot overwrite (FTP, gvfs, format): `ask_save` then says why and offers Save as….
        self.entry(ui, act, self.save_off(), item(t("menu-save"), t("key-save")), Act::Save);
        // As in the right-click menu: in the grid one picture, in the viewer also what a 3D model
        // or a CAD drawing shows.
        let files = self.files_chosen(None);
        let saved = if self.viewing.is_some() { Some(true) } else { fits(&files, SAVED_AS) };
        self.entry(ui, act, self.save_as_off(), item(starred(t(self.save_as_label()), saved != Some(false)), t("key-save-copy")), Act::Convert(None));
        // As in the right-click menus: the 3D models and the CAD drawings among the files chosen,
        // each with its window (issue #128).
        let model = fits(&files, &[Kind::Model]);
        let model_off = model.is_none().then(|| t(none_of(&[Kind::Model])));
        self.entry(ui, act, model_off, item(starred(t("menu-export-3d"), model != Some(false)), String::new()), Act::ExportModel(None));
        let drawing = fits(&files, &[Kind::Drawing]);
        let drawing_off = self.drawings_off(drawing);
        self.entry(ui, act, drawing_off, item(starred(t("menu-export-drawings"), drawing != Some(false)), String::new()), Act::ExportDrawings(None));
        self.entry(ui, act, self.compare_off(&files), item(t("menu-compare"), String::new()), Act::Compare);
        // In a trash, where nothing is changed, Restore has their place.
        if self.restore_entry().is_none() {
            for (op, label) in crate::pages_jobs::MENU {
                self.entry(ui, act, self.pages_off(op, None), item(t(label), String::new()), Act::Pages(op, None));
            }
        }
        let printed = self.print_item(ui, act);
        partial_note(ui, [model, drawing, saved, printed].contains(&Some(false)), &self.i18n);
        ui.separator();
        self.restore_item(ui, act);
        self.entry(ui, act, self.rename_off(), item(t("menu-rename"), "F2".into()), Act::Rename(None));
        self.entry(ui, act, self.delete_off(), item(t("menu-delete"), t("key-delete")), Act::Delete(None, false));
        self.entry(ui, act, self.delete_off(), item(t("menu-delete-permanent"), t("key-shift-delete")), Act::Delete(None, true));
        ui.separator();
        self.entry(ui, act, None, item(t("menu-quit"), String::new()), Act::Quit);
    }

    /// File > Print… (#385), with how it fits the files chosen ("*"); nothing without printing.
    #[cfg(feature = "print")]
    fn print_item(&self, ui: &mut egui::Ui, act: &Cell<Option<Act>>) -> Option<bool> {
        let fit = self.print_fit();
        let label = starred(self.i18n.t("menu-print"), fit != Some(false));
        self.entry(ui, act, self.print_off(), item(label, self.i18n.t("key-print")), Act::Print);
        fit
    }

    #[cfg(not(feature = "print"))]
    fn print_item(&self, _ui: &mut egui::Ui, _act: &Cell<Option<Act>>) -> Option<bool> {
        None
    }

    fn edit_menu(&self, ui: &mut egui::Ui, act: &Cell<Option<Act>>) {
        let t = |id| self.i18n.t(id);
        self.entry(ui, act, self.undo_files_off(), self.undo_files_item(), Act::UndoFiles);
        ui.separator();
        self.entry(ui, act, self.clip_off(), item(t("menu-cut"), t("key-cut")), Act::Cut(None));
        for (label, keys, off, a) in self.copy_entries() {
            self.entry(ui, act, off, item(label, keys), a);
        }
        self.entry(ui, act, self.paste_off(), item(t("menu-paste"), t("key-paste")), Act::Paste(None));
        // #384: out of the copy, the selected ones or everything (Esc in the grid).
        self.entry(ui, act, self.take_out_chosen_off(), item(self.clip_text("menu-take-out-chosen", &[]), t("key-take-out-chosen")), Act::TakeOutChosen(None));
        self.entry(ui, act, self.take_out_all_off(), item(self.clip_text("menu-take-out-all", &[]), t("key-esc")), Act::TakeOutAll);
        self.restore_item(ui, act);
        ui.separator();
        self.entry(ui, act, self.grid_off(), item(t("menu-select-all"), t("key-select-all")), Act::SelectAll);
    }

    /// Inside a trash, Restore (Restore all on the trash folder), as in the right-click menu (issue #126).
    fn restore_item(&self, ui: &mut egui::Ui, act: &Cell<Option<Act>>) {
        if let Some((label, off)) = self.restore_entry() {
            self.entry(ui, act, off, item(label, String::new()), Act::Restore(None));
        }
    }

    /// The flips and turns straight in the menu (in the right-click menu they are under
    /// Transform), then Rotate and crop.
    fn image_menu(&self, ui: &mut egui::Ui, act: &Cell<Option<Act>>) {
        let t = |id| self.i18n.t(id);
        // In the grid the pictures among the files chosen ("*" with other kinds).
        let fit = self.turns_fit();
        let star = |label| starred(label, fit != Some(false));
        for (op, label, keys) in transform_items() {
            let label = starred(t(label), self.turn_fits(op) != Some(false));
            self.entry(ui, act, self.turn_op_off(op), item(label, keys.map(t).unwrap_or_default()), Act::Transform(op, None));
            if op == transform::Op::FlipV {
                ui.separator();
            }
        }
        ui.separator();
        let (label, edit, off) = self.edit_entry(None);
        let text = if label == "menu-edit-image" { star(t(label)) } else { t(label) };
        self.entry(ui, act, off, item(text, t("key-edit")), edit);
        self.entry(ui, act, self.editor_off(), item(star(t("menu-rotate-crop")), String::new()), Act::RotateCrop(None));
        partial_note(ui, fit == Some(false), &self.i18n);
    }

    /// The View menu's entries of the first and the last (label, keys, what they do): First and
    /// Last, with Home and End. On a PDF in the viewer, as its keys (PDF35, choice 6; the names
    /// Piero's of 7/12): its first and last page with Home and End, then the first and last file
    /// with Ctrl + Home and Ctrl + End.
    pub(crate) fn first_last_items(&self) -> Vec<(&'static str, &'static str, Act)> {
        #[cfg(feature = "pdf")]
        if self.pdf_open().is_some() {
            use crate::pdf_column::Move;
            return vec![
                ("menu-first-page", "key-home", Act::Page(Move::First)),
                ("menu-last-page", "key-end", Act::Page(Move::Last)),
                ("menu-first-file", "key-ctrl-home", Act::Go(Go::First)),
                ("menu-last-file", "key-ctrl-end", Act::Go(Go::Last)),
            ];
        }
        vec![("menu-first", "key-home", Act::Go(Go::First)), ("menu-last", "key-end", Act::Go(Go::Last))]
    }

    fn view_menu(&self, ui: &mut egui::Ui, act: &Cell<Option<Act>>) {
        let t = |id| self.i18n.t(id);
        let viewing = self.viewing.is_some();
        self.entry(ui, act, self.open_off(), item(t("menu-open-selected"), t("key-enter")), Act::Open);
        self.entry(ui, act, self.back_off(), item(t("menu-back-to-grid"), self.back_key()), Act::Back);
        // As F11, in the grid too (#358).
        let full = crate::viewer::full_label(crate::viewer::full_screen(ui.ctx()));
        self.entry(ui, act, None, item(t(full), "F11".into()), Act::FullScreen);
        // Off without pictures and videos: the rest stays out of the slideshow.
        self.entry(ui, act, self.slideshow_off(), item(t("menu-slideshow"), String::new()), Act::Slideshow(None));
        ui.separator();
        // Moving around (once a menu of its own, "Go", with only these).
        self.entry(ui, act, self.go_off(), item(t("menu-next"), "→".into()), Act::Go(Go::Next));
        self.entry(ui, act, self.go_off(), item(t("menu-prev"), "←".into()), Act::Go(Go::Prev));
        for (label, keys, a) in self.first_last_items() {
            self.entry(ui, act, self.go_off(), item(t(label), t(keys)), a);
        }
        self.entry(ui, act, self.parent_off(), item(t("menu-parent"), t("key-backspace")), Act::Up);
        ui.separator();
        self.entry(ui, act, None, item(t("menu-refresh"), "F5".into()), Act::Refresh);
        self.entry(ui, act, self.redo_thumbs_off(), item(t("menu-redo-thumbs"), String::new()), Act::RedoThumbs(None));
        self.entry(ui, act, self.grid_off(), item(t("menu-redo-all-thumbs"), t("key-shift-f5")), Act::RedoAllThumbs);
        ui.separator();
        // How the grid is, the one it has ticked (#449): off in the viewer, where nothing would
        // change. Not a letter left for them.
        for view in [crate::grid_list::View::Grid, crate::grid_list::View::Details] {
            let tick = if self.settings.view == view { "✔ " } else { "" };
            self.entry(ui, act, self.grid_off(), item(format!("{tick}{}", t(view.label())), t(view.key())), Act::View(view));
        }
        keys_ui::sub_menu(ui, icons::menu_icon(ui, None), t("sort-by"), |ui| {
            for by in settings::SortBy::ALL {
                pick(act, keys_ui::radio(ui, self.settings.sort_by == by, t(by.label())), Act::Sort(by));
            }
            ui.separator();
            pick(act, keys_ui::check(ui, self.settings.sort_desc, t("sort-desc")), Act::SortDesc);
        });
        keys_ui::sub_menu(ui, icons::menu_icon(ui, None), t("show-menu"), |ui| {
            for show in settings::Show::ALL {
                pick(act, keys_ui::radio(ui, self.settings.show == show, t(show.label())), Act::Show(show));
            }
        });
        // #350: only the names that match, as Ctrl+I in Dolphin and Gwenview.
        self.entry(ui, act, self.grid_off(), item(t("menu-filter"), t("key-filter")), Act::Filter);
        // A CAD drawing or a PDF with layers (PDF38) in the viewer: its layers panel.
        #[cfg(feature = "pdf")]
        let pdf = self.pdf_layers().is_some().then(|| self.pdf_layers_shown());
        #[cfg(not(feature = "pdf"))]
        let pdf: Option<bool> = None;
        let (shown, off, name) = match pdf {
            Some(shown) => (shown, None, "menu-layers-pdf"),
            None => (self.cad_layers_shown(), self.cad_layers_off(), "menu-layers"),
        };
        let tick = if shown { "✔ " } else { "" };
        self.entry(ui, act, off, item(format!("{tick}{}", t(name)), t("key-layers")), Act::Layers);
        // A PDF of more than one page in the viewer: its strip of thumbnails (PDF36), as F9.
        #[cfg(feature = "pdf")]
        if self.pdf_strip_offered() {
            let tick = if self.settings.pdf_strip { "✔ " } else { "" };
            self.entry(ui, act, None, item(format!("{tick}{}", t("menu-pdf-strip")), "F9".into()), Act::PdfStrip);
        }
        let tick = if self.model.measure.on && self.measure_off().is_none() { "✔ " } else { "" };
        self.entry(ui, act, self.measure_off(), item(format!("{tick}{}", t("menu-measure")), "M".into()), Act::Measure);
        ui.add_enabled_ui(!viewing, |ui| {
            let r = keys_ui::sub_menu(ui, icons::menu_icon(ui, None), t("menu-meta"), |ui| {
                for g in meta::Group::ALL {
                    let label = self.i18n.t(&format!("meta-{}", g.key()));
                    pick(act, keys_ui::check(ui, self.meta_shown(g), label), Act::Meta(g));
                }
            });
            keys_ui::greyed(r, t("tb-off-viewer"));
        });
    }

    fn tools_menu(&self, ui: &mut egui::Ui, act: &Cell<Option<Act>>) {
        let t = |id| self.i18n.t(id);
        // As in the right-click menu: the same entries, greyed out with why or with "*".
        let partial = Cell::new(false);
        if let Some(a) = crate::browser::context_menu(ui, self.waiting_items(self.tool_items(None, self.tools_off(), &partial))) {
            act.set(Some(a));
        }
        self.entry(ui, act, self.duplicates_off(), item(t("menu-duplicates"), t("key-duplicates")), Act::Duplicates(None));
        for (label, off, a) in self.crypt_items(None) {
            self.entry(ui, act, off, item(label, String::new()), a);
        }
        partial_note(ui, partial.get(), &self.i18n);
        ui.separator();
        // Windows only, in the copies that can have one (#210).
        if crate::desktop_icon::me().is_some() {
            // Grey when the icon is there already, with the reason on hover.
            let off = crate::desktop_icon::present().then(|| t("desktop-icon-there"));
            self.entry(ui, act, off, item(t("menu-desktop-icon"), String::new()), Act::DesktopIcon);
        }
        self.entry(ui, act, None, item(t("menu-options"), String::new()), Act::Options);
    }

    fn help_menu(&self, ui: &mut egui::Ui, act: &Cell<Option<Act>>) {
        let t = |id| self.i18n.t(id);
        self.entry(ui, act, None, item(t("menu-manual"), "F1".into()), Act::Manual);
        ui.separator();
        self.entry(ui, act, None, item(t("menu-check-updates"), String::new()), Act::CheckUpdates);
        self.entry(ui, act, None, item(t("menu-about"), String::new()), Act::About);
    }

    pub(crate) fn toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // Line icons in square buttons with a border (Lucide).
        let mut below = None;
        ui.horizontal(|ui| {
            // What does not fit goes into the "More" menu (`toolbar::fit`).
            let fit = self.toolbar_fit(ui);
            if self.viewing.is_some() {
                if ui.add(icons::button(ui, icons::Line::Grid)).on_hover_text(self.i18n.t("menu-back-to-grid")).clicked() {
                    self.close_viewer();
                }
            } else if ui
                .add_enabled(!self.dir.is_empty(), icons::button(ui, icons::Line::Up))
                .on_hover_text(self.i18n.t("tb-up"))
                .clicked()
            {
                self.go_up();
            }
            // Not in the viewer: the image shown is read again by itself when it changes (F5 too).
            if fit.refresh() && ui.add(icons::button(ui, icons::Line::Refresh)).on_hover_text(self.i18n.t("menu-refresh")).clicked() {
                self.refresh();
            }
            self.toolbar_ops(ui, fit);
            // Metadata: closes all the boxes if one is open, otherwise reopens them all.
            if fit.meta() && ui.add(icons::toggle(ui, self.any_meta_shown(), icons::Line::Info)).on_hover_text(self.i18n.t("tb-meta")).clicked() {
                self.toggle_all_meta();
            }
            self.bookmark_button(ui, fit.star());
            below = self.address_field(ui, ctx);
        });
        if let Some(tail) = below {
            self.address_tail_row(ui, tail);
        }
    }

    /// The line of a phone at work in the status bars of the grid and the viewer (`phone_line`).
    pub(crate) fn phone_waiting(&self, ui: &mut egui::Ui) {
        let line = phone_line(&self.base, crate::mtp::turn::deaf(&self.base), crate::mtp::waiting(3), (cfg!(windows), self.transfer.is_some()));
        let Some((id, name, secs)) = line else { return };
        ui.add(egui::Spinner::new().color(Color32::WHITE));
        // As it is: the bold of these words is the message windows' (Piero, 28/11).
        ui.label(crate::theme::alert(self.i18n.t_plain(id, &[("s", &secs.to_string()), ("name", &name)])));
        ui.separator();
        // Gone soon after the phone answers.
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    }

    /// How many folders and images there are, and name and size of the selected item.
    /// On the solid accent colour (style "B"), all in white.
    /// The status bar of the grid; the ✕ beside the copy gives `Act::TakeOutAll`.
    pub(crate) fn status_bar(&self, ui: &mut egui::Ui) -> Option<Act> {
        ui.visuals_mut().override_text_color = Some(Color32::WHITE);
        // A stalled phone never sends the listing: the warning is all the bar has then.
        // Not the counts of a listing the grid does not show (`list_hidden`).
        let Some(l) = self.shown_listing() else {
            ui.horizontal(|ui| self.phone_waiting(ui));
            return None;
        };
        let mut act = None;
        ui.horizontal(|ui| {
            self.phone_waiting(ui);
            if self.deleting.left > 0 {
                ui.add(egui::Spinner::new().color(Color32::WHITE));
                ui.label(crate::theme::alert(self.i18n.t_args("status-deleting", &[("n", &self.deleting.left.to_string())])));
                ui.separator();
            }
            if !self.saving.is_empty() {
                ui.add(egui::Spinner::new().color(Color32::WHITE));
                ui.label(crate::theme::alert(self.i18n.t_args("status-saving-n", &[("n", &self.saving.len().to_string())])));
                ui.separator();
            }
            if let Some(note) = &self.status.status_note {
                ui.label(crate::theme::alert(note.clone()));
                ui.separator();
            }
            act = self.clip_status(ui);
            if let Some(f) = self.filter_on() {
                let (n, total) = ((l.dirs.len() + l.files.len()).to_string(), f.total().unwrap_or_default().to_string());
                // White as the rest of the bar: `strong` alone takes the theme's dark text (Piero, P2 of 30/11).
                ui.label(egui::RichText::new(self.i18n.t_args("status-filter", &[("text", &f.text), ("n", &n), ("total", &total)])).strong().color(Color32::WHITE));
                ui.separator();
            }
            ui.label(self.i18n.t_args("status-folders", &[("n", &l.dirs.len().to_string())]));
            let (videos, audio) = l.played();
            // The PDFs apart, 3D models and CAD drawings among the images (Piero, 12/12).
            let (pdfs, sealed) = (l.kinds().pdfs, l.kinds().encrypted);
            if videos + audio + pdfs + sealed < l.files.len() {
                ui.label(self.i18n.t_args("status-images", &[("n", &(l.files.len() - videos - audio - pdfs - sealed).to_string())]));
            }
            if pdfs > 0 {
                ui.label(self.i18n.t_args("status-documents", &[("n", &pdfs.to_string())]));
            }
            if sealed > 0 {
                ui.label(self.i18n.t_args("status-encrypted", &[("n", &sealed.to_string())]));
            }
            if audio > 0 {
                ui.label(self.i18n.t_args("status-audio", &[("n", &audio.to_string())]));
            }
            if videos > 0 {
                ui.label(self.i18n.t_args("status-videos", &[("n", &videos.to_string())]));
            }
            let (marked, size) = self.marked_weight();
            if marked > 0 {
                ui.separator();
                let size = self.human_size(size);
                ui.label(self.i18n.t_args("status-marked", &[("n", &marked.to_string()), ("size", &size)]));
                return;
            }
            if !self.cursor {
                return;
            }
            ui.separator();
            match self.selected.checked_sub(l.dirs.len()).and_then(|i| l.files.get(i)) {
                Some(f) => {
                    ui.label(source::shown(&f.path));
                    ui.label(self.human_size(f.size));
                    if let Some(date) = self.file_date(&f.modified) {
                        ui.label(date);
                    }
                }
                None => {
                    ui.label(l.dirs.get(self.selected).map_or("", |d| source::name(d)));
                }
            }
        });
        act
    }

}

/// Name and shortcut of a menu item; its icon comes from the action (`Act::icon`).
fn item(label: String, keys: String) -> (String, String) {
    (label, keys)
}

/// Records the item chosen; it runs after the menus are drawn.
fn pick(act: &Cell<Option<Act>>, r: egui::Response, a: Act) {
    if r.clicked() {
        act.set(Some(a));
    }
}

impl App {
    /// An entry of the menu bar; greyed out with why (`off`) on hover, as in the right-click menus,
    /// also while it waits for the originals being destroyed (`crypt_wait`).
    fn entry(&self, ui: &mut egui::Ui, act: &Cell<Option<Act>>, off: Option<String>, (label, keys): (String, String), a: Act) {
        let off = off.or_else(|| self.waits(&a));
        let button = icons::menu_item(ui, a.icon(), label, keys);
        let r = ui.add_enabled(off.is_none(), button);
        pick(act, match off {
            Some(why) => keys_ui::greyed(r, why),
            None => crate::browser::with_about(ui, r, &a),
        }, a);
    }
}

/// At the bottom of a menu with an entry marked "*": what the mark means.
fn partial_note(ui: &mut egui::Ui, partial: bool, i18n: &crate::i18n::I18n) {
    if partial {
        ui.separator();
        ui.weak(i18n.t("menu-partial")).on_hover_text(i18n.t("menu-partial-hint"));
    }
}
/// The version at the right end of the menu bar, with the test copy's build time when it has one.
fn version_text(built: Option<&str>) -> String {
    match built {
        Some(when) => format!("EyeCanSee {} · {when}", version()),
        None => format!("EyeCanSee {}", version()),
    }
}


/// What the status bar says of a phone at work: the Fluent id, the file, the seconds.
/// - A call the phone has not answered for 3 s (`waiting`): on Windows after `mtp::STALL_SECS`
///   it is taken for WPD's stall, a short line here and what to do in the window of
///   `phone_stall`. Not a copy or a move the phone makes itself while the copy's window says so:
///   the same line twice (Piero, 25/11).
/// - The phone answering nothing until it has written a big file (`deaf`), while that phone is
///   open (`base`): said at once, as its folders wait (Piero, 26/11), in place of the line above
///   for the same call; Windows's stall comes first.
fn phone_line(base: &str, deaf: Option<(String, String)>, waiting: Option<(String, u64, String)>, (windows, transfer): (bool, bool)) -> Option<(&'static str, String, u64)> {
    let waiting = waiting.filter(|(_, _, what)| !(transfer && (what == "copy" || what == "move")));
    if let Some((name, secs, _)) = &waiting
        && windows
        && *secs >= crate::mtp::STALL_SECS
    {
        return Some(("status-phone-stalled", name.clone(), *secs));
    }
    if let Some((serial, name)) = deaf
        && base == format!("mtp://{serial}/")
    {
        return Some(("status-phone-deaf", name, 0));
    }
    let (name, secs, _) = waiting?;
    Some((if name.is_empty() { "status-phone-waiting-open" } else { "status-phone-waiting" }, name, secs))
}

#[cfg(test)]
mod tests {
    /// #354: "The phone is writing NAME", from the start of the write, only while
    /// that phone is open, in place of the line of the same call that has not answered; the
    /// computer's folders say nothing. Windows's stall comes first.
    #[test]
    fn the_phone_writing_a_big_file_is_said_at_once() {
        let deaf = || Some(("ABC".to_string(), "big.mp4".to_string()));
        let waiting = |secs: u64, what: &str| Some(("big.mp4".to_string(), secs, what.to_string()));
        let line = |base: &str, deaf, waiting, windows, transfer| super::phone_line(base, deaf, waiting, (windows, transfer)).map(|(id, _, s)| (id, s));
        let on_phone = "mtp://ABC/";
        assert_eq!(line(on_phone, deaf(), None, false, true), Some(("status-phone-deaf", 0)), "at once");
        assert_eq!(line(on_phone, deaf(), waiting(5, "upload"), false, true), Some(("status-phone-deaf", 0)), "one line for the call");
        assert_eq!(line("/home/me/Photos/", deaf(), None, false, true), None, "the computer's folders");
        assert_eq!(line("mtp://OTHER/", deaf(), None, false, false), None, "another phone");
        assert_eq!(line("mtp://ABCD/", deaf(), None, false, false), None, "another phone whose serial starts the same");
        assert_eq!(line(on_phone, deaf(), waiting(20, "upload"), true, true), Some(("status-phone-stalled", 20)));
        assert_eq!(line(on_phone, None, None, false, false), None, "the phone answered: gone");
        // As before without a big file: the phone not answering, not repeated under the copy's window.
        assert_eq!(line(on_phone, None, waiting(4, "names"), false, false), Some(("status-phone-waiting", 4)));
        assert_eq!(line(on_phone, None, waiting(40, "copy"), false, true), None);
        assert_eq!(line(on_phone, None, waiting(40, "copy"), false, false), Some(("status-phone-waiting", 40)));
        assert_eq!(line(on_phone, None, Some((String::new(), 3, "open".into())), false, false), Some(("status-phone-waiting-open", 3)));
    }

    /// #330: the status bar line of a phone Windows stopped answering also says what to do, in
    /// the window's words, and it fits the bar of a window 1280 px wide with the counts after it.
    #[test]
    fn stalled_phone_line_says_what_to_do_and_fits() {
        let (ctx, _) = crate::addons_ui::tests::headless();
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            let line = i18n.t_args("status-phone-stalled", &[("s", "15")]);
            let (unplug, wait) = if lang == "en" { ("unplug the cable and plug it in again", "5-6 minutes") } else { ("scollega e ricollega il cavo", "5-6 minuti") };
            assert!(line.contains(wait) && line.ends_with(unplug), "{lang}: {line}");
            let mut width = 0.0;
            crate::addons_ui::tests::frame(&ctx, Vec::new(), &mut |ui: &mut eframe::egui::Ui| {
                let font = eframe::egui::TextStyle::Body.resolve(ui.style());
                width = ui.painter().layout_no_wrap(line.clone(), font, eframe::egui::Color32::WHITE).size().x;
            });
            // The spinner and the separator before it, the counts and the selected file after it.
            assert!(width < 1280.0 - 420.0, "{lang}: {width} px, too wide for the bar at 1280 px");
        }
    }

    /// Piero, 12/12: the PDFs counted apart, after the images, where the 3D models and the CAD
    /// drawings stay; no count of none, so a folder of PDFs only says folders and documents.
    #[cfg(feature = "pdf")]
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_documents_counted_apart() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("menu::tests::the_documents_counted_apart") {
            return;
        }
        let counts = |name: &str, dirs: usize, files: &[&str]| {
            let dir = folder(name, files);
            for d in 0..dirs {
                std::fs::create_dir(dir.join(format!("sub{d}"))).unwrap();
            }
            let mut h = Harness::new(&dir);
            h.app.i18n = crate::i18n::I18n::new("it");
            h.until(|app| app.files().len() == files.len() && app.listing_pending.is_empty(), "the folder listed");
            h.keep_painted = true;
            h.frame(Vec::new());
            let starts = ["Cartelle: ", "Immagini: ", "Documenti: ", "Audio: ", "Video: "];
            h.painted.iter().map(|(t, _)| t.clone()).filter(|t| starts.iter().any(|s| t.starts_with(s))).collect::<Vec<_>>()
        };
        let mixed = ["a.png", "b.png", "c.png", "part.stl", "plan.dxf", "one.pdf", "two.PDF", "song.mp3", "clip.mp4"];
        assert_eq!(counts("count-mixed", 2, &mixed), ["Cartelle: 2", "Immagini: 5", "Documenti: 2", "Audio: 1", "Video: 1"]);
        assert_eq!(counts("count-pdfs", 1, &["one.pdf", "two.pdf"]), ["Cartelle: 1", "Documenti: 2"]);
        assert_eq!(counts("count-images", 0, &["a.png"]), ["Cartelle: 0", "Immagini: 1"]);
    }

    /// The test copy shows when it was built next to the version; the published app only the version.
    #[test]
    fn version_with_build_time() {
        let v = crate::version();
        assert_eq!(super::version_text(None), format!("EyeCanSee {v}"));
        assert_eq!(super::version_text(Some("2026-11-23 16:05:12")), format!("EyeCanSee {v} · 2026-11-23 16:05:12"));
        if !cfg!(feature = "test-copy") {
            assert_eq!(crate::test_copy::BUILT, None);
        }
    }
}
