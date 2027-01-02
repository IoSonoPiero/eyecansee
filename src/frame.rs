//! What runs at every frame around the drawing: messages, retries, keys, title and window size
//! (`before_frame`), the panels and the windows. Split from `main.rs` on 2026-11-01.

use eframe::egui::{self, Color32};

use crate::window_close::Step;
use crate::{App, save_dialogs, theme};

/// The least size of the window, in points (#374, #231): as narrow as no command of the address
/// bar and of the video bar goes past its right edge, in English and in Italian, as for the
/// address bar alone (`toolbar`, down to 400). The video bar is the widest: with chapters, the
/// Subtitles and Audio track buttons (#193), full screen, a speed written beside the gear and a
/// video of more than 10 hours its last button ends 670 points from the left (`video_bar`,
/// `the_widest_bar_fits_the_least_window`; 585.25 before #193); 675 leaves a few points to spare.
/// 300 high: the bars and a strip of the picture.
pub(crate) const LEAST_WINDOW: [f32; 2] = [675.0, 300.0];

impl App {
    /// Every frame, before drawing: messages, retries, keys, title and window size.
    pub(crate) fn before_frame(&mut self, ctx: &egui::Context) {
        self.ctrl_plus_of(ctx);
        // Before the ✕ asks about it.
        self.drop_turn_of_sound(ctx);
        let asked = ctx.input(|i| i.viewport().close_requested());
        if asked {
            log!("close requested (the window's ✕ or the system), editor open {}, EyeCanSee closing itself {}", self.editor.is_some(), self.ending.quitting.is_some());
        }
        self.quit_held_back(ctx, asked);
        // Closing during a copy asks first (`quit_phone`): cancelled, the window closes once the
        // file being copied is finished; while a phone copies by itself, at once.
        self.close_during_copy(ctx);
        self.close_during_undo(ctx);
        // Closing during a conversion of videos or audio files asks first (`quit_convert`).
        let converting = self.close_during_convert(ctx);
        // And during the other long jobs, once those have asked (`quit_jobs`, LL3 and LL4).
        let others = converting || self.transfer.is_some() || self.undoing_files();
        // After "Close EyeCanSee" to the phone at work alone nothing of the copy holds the ✕: the
        // other jobs ask, or a file being saved elsewhere was cut off.
        let jobs = self.close_during_jobs(ctx, others && self.ending.quit_phone.confirmed.is_none()) || self.close_during_master(ctx);
        // The editor closed after the ✕ with the option off: EyeCanSee now.
        self.quit_after_editor(ctx);
        // The ✕ (`window_close`): over the editor the page takes it (`edit_page`); in the viewer
        // back to the grid, as Esc, when chosen in the Options (on at first), or EyeCanSee; a
        // turned image not saved is asked about first, as when leaving it.
        // Over the pages of a PDF it is theirs first (`pdf_pages::save`).
        if !others && !jobs && self.editor.is_none() && ctx.input(|i| i.viewport().close_requested()) && !self.close_over_pdf_pages(ctx) {
            let close = self.on_close(self.turn_unsaved() && !self.ending.quit_dropped_turn);
            match close.step {
                Step::Viewer => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    self.close_viewer();
                }
                Step::Quit if close.ask && self.hold_for_turn(save_dialogs::After::Quit) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                _ => {}
            }
        }
        self.receive(ctx);
        // Where an original left by a save cut short goes, as the Options say now.
        crate::save_left::follow(&self.settings);
        self.leave_encrypted();
        self.poll_opening(ctx);
        self.poll_drive_moved(ctx);
        self.give_up_waiting(ctx);
        self.watch_place(ctx);
        self.poll_bookmark_check(ctx);
        self.give_up_deleting(ctx);
        self.end_turn_saved_as();
        self.open_held(ctx);
        self.phone_events(ctx);
        self.phone_stall();
        self.notice_gone(ctx);
        self.error_leaves_with_page(ctx);
        self.video_note_left();
        self.retry(ctx);
        self.reread_changed(ctx);
        self.reread_network(ctx);
        // F1 everywhere, also over the pages, the dialogs and in a field: the guide on the page of
        // what is in front (`help_spot`).
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            let spot = self.help_spot(ctx);
            log!("help spot {spot}");
            self.toggle_help(spot);
        }
        // Esc over the guide is the guide's: taken here, before the pages under it read it.
        self.help_esc(ctx);
        // Esc with a menu open closes the menu only: left in the input, the page under it read it
        // too and closed the viewer or the editor with the menu.
        if egui::Popup::is_any_open(ctx) && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            egui::Popup::close_all(ctx);
        }
        crate::browser::menu_keys(ctx);
        self.options_esc(ctx);
        self.first_start_esc(ctx);
        #[cfg(feature = "print")]
        self.print_esc(ctx);
        if self.keys_free() {
            self.global_keys(ctx);
            if self.viewing.is_some() {
                self.viewer_keys(ctx);
            }
        }
        // Ctrl+P in the editor, which has no File menu: why it does not print there (#385).
        #[cfg(feature = "print")]
        if self.editor.is_some() && !self.asking() && !ctx.egui_wants_keyboard_input() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::P)) {
            self.ask_print(ctx);
        }
        self.turn_keeps_to_its_file();
        self.hold_for_viewer();
        if self.card_lets_go()
            && let Some(gpu) = &mut self.model.gpu
        {
            gpu.forget();
        }
        self.probe_chosen(ctx);
        self.update_title(ctx);
        self.name_window(ctx);
        self.note_window(ctx);
    }

    /// The keys reach the grid and the viewer: "Save in another format" and the duplicates cover the
    /// window, and the keys must not reach the grid under them. Nor those of a window that asks:
    /// typed in its field, F5 and F11 went past it (#311).
    pub(crate) fn keys_free(&self) -> bool {
        self.convert.is_none() && self.editor.is_none() && self.show.is_none() && !self.page_over() && !self.asking()
    }

    /// A page of its own over the grid or the viewer: the duplicates, or the pages of a PDF.
    pub(crate) fn page_over(&self) -> bool {
        #[cfg(feature = "pdf")]
        if self.pdf_pages_shown() {
            return true;
        }
        self.dup_page_shown()
    }

    /// The panels of the window: the "Save in another format" page, or the bars with the viewer
    /// or with the tree, the metadata and the grid.
    pub(crate) fn panels(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // On Windows, one black frame before the window goes to full screen (#171).
        crate::viewer::full_step(ctx);
        // First, so that it is at the very bottom on every page, under their own bars (issue #85).
        self.error_bar(ui);
        // Its bars are panels of its own.
        #[cfg(feature = "pdf")]
        if self.pdf_pages_shown() {
            self.pdf_pages_page(ui);
            return;
        }
        if self.show.is_some() {
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(egui::Color32::BLACK)).show(ui, |ui| crate::viewer::ahead(ui, |ui| self.show_page(ui)));
        } else if self.convert.is_some() {
            egui::CentralPanel::default().show(ui, |ui| self.convert_page(ui));
        } else if self.editor.is_some() {
            // The editor's bars are panels of their own: no margin around them.
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.edit_page(ui));
        } else if self.dup_page_shown() {
            self.dup_page(ui);
        } else {
            // Full screen in the viewer: the picture (or video, model, drawing) alone, no bars
            // (issue #43 asked it for videos).
            let bare = self.viewing.is_some() && crate::viewer::bare(ctx);
            if !bare {
                crate::browser::menu_bar_at(ctx, egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui)).response.rect);
                egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui, ctx));
            }
            match self.viewing {
                Some(current) if bare => {
                    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::BLACK)).show(ui, |ui| crate::viewer::ahead(ui, |ui| self.viewer(ui, current)));
                }
                Some(current) => {
                    // The frame of an animation moves before the status bar says which it is (the
                    // viewer calls it again: a second call in the same frame changes nothing).
                    self.frames_tick(ctx, current);
                    let bar = egui::Frame::side_top_panel(ui.style()).fill(theme::solid(ui.visuals()));
                    let status = egui::Panel::bottom("viewer-status").frame(bar).show(ui, |ui| self.viewer_status(ui, current));
                    // The keys of the viewer: listed while the button is pointed at, or until it is
                    // clicked again.
                    let ([keys, layers, copy], zoom_asked) = status.inner;
                    // The arrows and the field of a PDF's page in the bar.
                    #[cfg(feature = "pdf")]
                    self.pdf_page_asked(ctx);
                    if zoom_asked.is_some() {
                        self.zoom_bar.ask = zoom_asked;
                    }
                    self.section_slider(ctx);
                    if copy.is_some_and(|b| b.clicked()) {
                        self.copy_measure(ctx);
                    }
                    if layers.is_some_and(|b| b.clicked()) {
                        self.layers_clicked();
                    }
                    if let (Some(button), Some(id)) = (keys, self.keys_hint(current)) {
                        if button.clicked() {
                            self.keys_open = !self.keys_open;
                        }
                        if self.keys_open || button.hovered() {
                            self.keys_window(ctx, crate::keys_list::viewer_lists(id), status.response.rect.top());
                        }
                    }
                    if self.cad_layers_shown() {
                        self.cad_layers_panel(ui);
                    }
                    // A PDF's thumbnails at the left of its pages (PDF36), its panels at the right.
                    #[cfg(feature = "pdf")]
                    self.pdf_strip(ui);
                    #[cfg(feature = "pdf")]
                    self.pdf_panels(ui);
                    egui::CentralPanel::default()
                        .frame(egui::Frame::central_panel(ui.style()).fill(Color32::from_gray(18)))
                        .show(ui, |ui| self.viewer(ui, current));
                }
                None => {
                    self.video = None;
                    self.grid_status(ui, ctx);
                    self.meta_bottom(ui, ctx);
                    egui::Panel::left("tree").resizable(true).default_size(240.0).show(ui, |ui| self.tree(ui));
                    let canvas = theme::canvas(ui.visuals());
                    egui::CentralPanel::default()
                        .frame(egui::Frame::central_panel(ui.style()).fill(canvas))
                        .show(ui, |ui| self.grid(ui));
                    // After the tree and the grid, where it can drop (#362).
                    self.drag_end(ctx);
                    if let Some(back) = self.tab.take() {
                        self.tab(ctx, back);
                    }
                }
            }
        }
    }

    /// The status bar of the grid, with the Keys button on its right (issue #150) and the ✕ beside
    /// the copy (#384).
    fn grid_status(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let bar = egui::Frame::side_top_panel(ui.style()).fill(theme::solid(ui.visuals()));
        // The grid's keys too (issue #150): the button on the right, the rest of the bar
        // on its left.
        let mut bar_act = None;
        let status = egui::Panel::bottom("status").frame(bar).show(ui, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = self.keys_button(ui);
                bar_act = ui
                    .with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        // In a narrow window the texts stop before Keys, the one that does not fit
                        // cut with "…", whole under the mouse (382WN, Piero 19/12).
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                        let mut clip = ui.clip_rect();
                        clip.max.x = clip.max.x.min(ui.max_rect().max.x);
                        ui.set_clip_rect(clip);
                        self.status_bar(ui)
                    })
                    .inner;
                button
            })
            .inner
        });
        // The ✕ beside the copy (#384).
        if bar_act.is_some() {
            self.act = bar_act;
        }
        if status.inner.clicked() {
            self.keys_open = !self.keys_open;
        }
        if self.keys_open || status.inner.hovered() {
            self.keys_window(ctx, &self.grid_key_lists(), status.response.rect.top());
        }
    }

    /// The error goes away with the page it was shown on: the editor, Save in another format, the
    /// duplicates, the slideshow, the viewer, or the folder of the grid (it
    /// stayed until its ✕). The page it was first shown on is kept in egui's memory.
    fn error_leaves_with_page(&mut self, ctx: &egui::Context) {
        let id = egui::Id::unique("page-of-the-error");
        let Some(error) = self.error.clone() else {
            ctx.data_mut(|d| d.remove::<(String, String)>(id));
            return;
        };
        let page = self.page_key();
        match ctx.data(|d| d.get_temp::<(String, String)>(id)) {
            Some(seen) if seen.0 == error => {
                if left_page(&seen, &error, &page) {
                    self.error = None;
                    ctx.data_mut(|d| d.remove::<(String, String)>(id));
                }
            }
            _ => ctx.data_mut(|d| {
                d.insert_temp(id, (error, page));
            }),
        }
    }

    /// The page in front, as a key: the pages that cover the window, the viewer, or the folder.
    fn page_key(&self) -> String {
        #[cfg(feature = "pdf")]
        if self.pdf_pages_shown() {
            return "pdf-pages".into();
        }
        // Save in another format first: it can be open over the editor.
        if self.convert.is_some() {
            "convert".into()
        } else if self.editor.is_some() {
            "editor".into()
        } else if self.show.is_some() {
            "slideshow".into()
        } else if self.dup_page_shown() {
            "duplicates".into()
        } else if self.viewing.is_some() {
            "viewer".into()
        } else {
            format!("grid {}{}", self.base, self.dir)
        }
    }

    /// The windows over the panels (guide, dialogs, confirmations) and the chosen menu item.
    pub(crate) fn windows(&mut self, ctx: &egui::Context) {
        self.help_window(ctx);
        self.about_window(ctx);
        self.update_window(ctx);
        self.options_window(ctx);
        self.tip_window(ctx);
        self.first_start_window(ctx);
        if let Some(a) = self.act.take().filter(|a| !self.refused_hidden(a)) {
            self.run(ctx, a);
        }
        self.duplicates_window(ctx);
        self.batch_window(ctx);
        self.delete_window(ctx);
        self.turn_leave_window(ctx);
        self.left_save_window(ctx);
        self.save_window(ctx);
        self.save_big_window(ctx);
        self.ffmpeg_window(ctx);
        self.batch_turn_window(ctx);
        self.rewritten_servers_notice();
        self.tell_in_clear();
        self.notice_window(ctx);
        self.batch_summary_window(ctx);
        self.jobs_report_window(ctx);
        self.kept_window(ctx);
        self.kept_start_windows(ctx);
        self.crypt_left_windows(ctx);
        self.kiod_window(ctx);
        #[cfg(feature = "print")]
        self.print_window(ctx);
        self.ocr_windows(ctx);
        self.host_window(ctx);
        self.address_window(ctx);
        self.server_manager_window(ctx);
        self.quit_after_master(ctx);
        self.bookmarks_window(ctx);
        self.unlock_window(ctx);
        #[cfg(feature = "pdf")]
        self.pdf_password_window(ctx);
        self.paste_window(ctx);
        self.transfer_window(ctx);
        self.undo_files_window(ctx);
        self.deletion_window(ctx);
        self.phone_left_window(ctx);
        self.quit_phone_window(ctx);
        self.quit_convert_window(ctx);
        self.quit_jobs_window(ctx);
        self.quit_undo_window(ctx);
        self.export_window(ctx);
        self.rename_window(ctx);
        self.new_folder_window(ctx);
        self.new_image_window(ctx);
        self.model_export_window(ctx);
        self.encrypt_window(ctx);
        self.decrypt_window(ctx);
        self.crypt_window(ctx);
        self.pages_window(ctx);
        #[cfg(feature = "pdf")]
        self.pdf_pages_windows(ctx);
        self.restore_window(ctx);
        self.next_restore();
        self.pdf_default_waiting();
        self.first_start_failed(ctx);
        self.first_start_later(ctx);
        self.kept_start_later(ctx);
        self.crypt_left_later(ctx);
        // Enter or Esc that no window took (the one on top was not asking): forgotten, or it would
        // answer the window under it once that one is on top (#196).
        self.key_answer = None;
        crate::confirm::drop_nav(ctx);
        // Once all that changes or saves something has run.
        #[cfg(target_os = "linux")]
        self.hold_log_out();
    }
}

/// Closing EyeCanSee: what is in the background (the decoding of a large image, the neighbours
/// read ahead, thumbnails) gets half a second, then is left. No save is waited for here: the ✕ has
/// waited for it before, with the window open (`quit_jobs::Job::Write`), or `App::closed` has. Only a
/// window that died by a panic (winit's when X goes), with no `on_exit`, waits here
/// (`waits_for_saves`). The runtime waited for
/// every one of them, and the window stayed frozen for seconds on
/// Windows after a 45-megapixel HEIC. The video players closing on threads of their own (#276)
/// end first, 2 s at most: mpv's threads cut off by the end of the process crashed it (a test's
/// own process, 15 times in 20, 22/11).
impl Drop for crate::App {
    fn drop(&mut self) {
        log!("quitting");
        self.waits_for_saves();
        self.video = None;
        crate::mpv::wait_closed(std::time::Duration::from_secs(2));
        if let Ok(small) = tokio::runtime::Builder::new_current_thread().build() {
            std::mem::replace(&mut self.rt, small).shutdown_timeout(std::time::Duration::from_millis(500));
        }
    }
}

/// The error first shown on `seen.1` is still `error`, and the page in front is another one.
fn left_page(seen: &(String, String), error: &str, page: &str) -> bool {
    seen.0 == error && seen.1 != page
}

#[cfg(test)]
mod tests {
    use eframe::egui;

    use super::{LEAST_WINDOW, left_page};
    use crate::audit_family_1::{Harness, folder, own_folder};

    #[test]
    fn error_goes_with_its_page() {
        let seen = ("Cannot save".to_string(), "editor".to_string());
        assert!(!left_page(&seen, "Cannot save", "editor"));
        assert!(left_page(&seen, "Cannot save", "viewer"));
        // Another error is a new one, shown on the page in front.
        assert!(!left_page(&seen, "Disk full", "viewer"));
    }

    /// The commands drawn in the last frame (anything that takes a click) whose right edge is past
    /// the window's, with where they are.
    /// Commands past the window's right edge. One clipped by a panel inside the window (a long
    /// folder name in the left panel's tree, as in `/tmp` with `systemd-private-…`) does not count:
    /// nobody sees it or clicks it past the edge; one clipped only by the window does.
    fn past_the_edge(h: &Harness) -> Vec<egui::Rect> {
        let edge = h.size.x + 0.5;
        h.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, w)| w.iter().filter(|w| w.visible && w.sense.interactive() && w.rect.right() > edge && w.interact_rect.right() >= edge - 1.5).map(|w| w.rect).collect::<Vec<_>>()).collect())
    }

    /// Frames at the least size, then nothing past the window's right edge in `what`.
    fn nothing_past(h: &mut Harness, what: &str) {
        h.size = egui::Vec2::from(LEAST_WINDOW);
        for _ in 0..4 {
            h.frame(Vec::new());
        }
        let past = past_the_edge(h);
        assert!(past.is_empty(), "{what}: past the right edge of a window {LEAST_WINDOW:?} wide: {past:?}");
    }

    /// 382WN (P66 of 8/12): in a narrow window a long sentence in the status bar of the grid ran
    /// over Keys, the counts and the name of the file after it. Now the texts stop before Keys,
    /// the one that does not fit cut with "…" (Piero, 19/12); the sentence is there, its start
    /// in sight.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_status_bar_stops_before_keys() {
        if own_folder("frame::tests::the_status_bar_stops_before_keys") {
            return;
        }
        let dir = folder("status-narrow", &["a-photo-with-a-rather-long-name.png", "b.png"]);
        let mut h = Harness::new(&dir);
        h.size = egui::vec2(940.0, 700.0);
        (h.app.cursor, h.app.selected) = (true, 0);
        let note = crate::save_dialogs::plain(&h.app.i18n.t("drag-out-local"));
        h.app.status.status_note = Some(note.clone());
        h.keep_painted = true;
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        let keys_text = h.app.i18n.t("keys-button");
        let keys = h.painted.iter().filter(|(t, _)| *t == keys_text).map(|(_, r)| *r).max_by(|a, b| a.top().total_cmp(&b.top())).expect("Keys not painted");
        let seen = |(t, r): &(String, egui::Rect), c: &egui::Rect| (t.clone(), r.intersect(*c));
        let over: Vec<(String, egui::Rect)> = h.painted.iter().zip(&h.painted_clip).map(|(p, c)| seen(p, c)).filter(|(t, r)| *t != keys_text && r.is_positive() && (r.center().y - keys.center().y).abs() < 10.0 && r.intersects(keys)).collect();
        assert!(over.is_empty(), "drawn over Keys ({keys:?}): {over:?}");
        let start: String = note.chars().take(12).collect();
        assert!(h.painted.iter().zip(&h.painted_clip).any(|((t, r), c)| t.trim_start().starts_with(&start) && c.expand(0.5).contains_rect(*r)), "the sentence not in the bar");
        // The name of the file, cut, read whole under the mouse.
        let name = "a-photo-with-a-rather-long-name.png";
        let in_bar = |r: &egui::Rect| (r.center().y - keys.center().y).abs() < 10.0;
        let cut = h.painted.iter().zip(&h.painted_clip).map(|(p, c)| seen(p, c)).find(|(t, r)| t.starts_with("a-photo") && in_bar(r) && r.is_positive()).map(|(_, r)| r).expect("the name of the file not in the bar");
        h.frame(vec![egui::Event::PointerMoved(cut.center())]);
        for _ in 0..60 {
            h.frame(Vec::new());
        }
        assert!(h.painted.iter().zip(&h.painted_clip).any(|((t, r), c)| t == name && !in_bar(r) && c.expand(0.5).contains_rect(*r)), "the whole name not shown under the mouse");
    }

    /// An MKV of more than 10 hours with chapters, made with ffmpeg in `dir`.
    fn long_video(dir: &std::path::Path) {
        let mut meta = String::from(";FFMETADATA1\n");
        for i in 0..11 {
            meta += &format!("[CHAPTER]\nTIMEBASE=1/1\nSTART={}\nEND={}\ntitle=Part {}\n", i * 3600, (i + 1) * 3600, i + 1);
        }
        let chapters = dir.join("chapters.txt");
        std::fs::write(&chapters, meta).unwrap();
        let out = dir.join("long.mkv");
        let made = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "color=c=gray:s=64x36:r=1:d=39600", "-i"])
            .arg(&chapters)
            .args(["-map", "0", "-map_metadata", "1", "-map_chapters", "1", "-r", "1", "-g", "3600", "-c:v", "libx264", "-preset", "ultrafast"])
            .arg(&out)
            .status();
        std::fs::remove_file(&chapters).unwrap();
        assert!(made.is_ok_and(|s| s.success()), "ffmpeg made no video");
    }

    /// #374, #231: at the least size of the window, in English and in Italian, no command past its
    /// right edge: in the grid (an empty folder, the metadata panel folded: thumbnails and boxes
    /// scroll), in the viewer on
    /// a picture and, with libmpv and ffmpeg, on a video with the widest bar (chapters, a speed
    /// written beside the gear, "10:30:00 / 11:00:00"). Without them the bar is tried by
    /// `video_bar`'s `the_widest_bar_fits_the_least_window`, which needs no player.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn nothing_past_the_least_window() {
        if own_folder("frame::tests::nothing_past_the_least_window") {
            return;
        }
        let dir = folder("least-window", &["a.png"]);
        let empty = folder("least-window-empty", &[]);
        let lacks = if crate::mpv_load::available() { crate::test_skip::ffmpeg_lacks(&["libx264"]) } else { Some("no libmpv".into()) };
        match &lacks {
            Some(why) => crate::test_skip::skip(&format!("only its part on a video: {why}")),
            None => long_video(&dir),
        }
        let mut grid = Harness::start(&format!("{}/", empty.display()));
        grid.until(|a| a.listings.get(&a.dir).is_some_and(|l| l.is_ok()), "the empty folder listed");
        // The metadata boxes side by side scroll sideways past the edge, as meant: only their title bar.
        grid.app.settings.meta_collapsed = true;
        let mut h = Harness::new(&dir);
        h.app.settings.video_mute = true;
        for lang in ["en", "it"] {
            grid.app.i18n = crate::i18n::I18n::new(lang);
            nothing_past(&mut grid, &format!("{lang}, the grid"));
            h.app.i18n = crate::i18n::I18n::new(lang);
            let picture = h.app.files().iter().position(|f| f.path.ends_with("a.png")).unwrap();
            h.app.activate(picture);
            h.until(|a| a.zoom_of == Some(picture), "the picture shown");
            nothing_past(&mut h, &format!("{lang}, the viewer on a picture"));
            if lacks.is_none() {
                h.app.activate(h.app.files().iter().position(|f| f.path.ends_with("long.mkv")).unwrap());
                h.size = egui::vec2(1280.0, 800.0);
                h.until(|a| a.video_has_chapters(), "the chapters of the video read");
                h.app.video_speed(1.75);
                h.app.video_jump(37_800.0);
                h.until(|a| a.playing().is_some_and(|(_, p)| p.position() >= 37_800.0 && !p.seeking()), "the video at ten hours and a half");
                nothing_past(&mut h, &format!("{lang}, the viewer on a video"));
            }
        }
    }
}
