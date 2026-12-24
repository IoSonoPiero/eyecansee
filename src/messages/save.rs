//! What comes back of a save: the picture prepared for saving over itself, why it could not be,
//! and the file written over (also of a save from the grid, said once all are done). Moved out of
//! `messages.rs` on 2026-12-17, without changes, to keep it under 800 lines.

use eframe::egui;

use crate::save_dialogs::{Notice, md};
use crate::actions::Act;
use crate::{App, encode, loader, source, transform};

impl App {
    pub(super) fn on_prepared(&mut self, base: &str, path: String, (turn, page): (transform::Turn, usize), r: Result<loader::Made, source::Error>) {
        self.preparing.take_if(|p| *p == path);
        // The viewer may show something else since this frame's messages before this one.
        self.turn_keeps_to_its_file();
        // Of a picture left meanwhile: the save goes on by itself.
        let Some(r) = self.left_prepared(base, &path, (turn, page), r) else { return };
        self.saving.remove(&path);
        // Only for the image still open, on the same page with the same turn: the confirmation is
        // about it.
        let same = base == self.base && self.viewed(&path) && turn == self.turn && page == self.page_on_screen(&path);
        match r {
            Ok(made) if same => {
                self.save_ready = Some((path, turn, made));
            }
            // Turned again meanwhile, say: the Save on leaving is no more of what is shown.
            Ok(_) => self.leaving_gone(&path, (turn, page)),
            // Too large for the memory once decoded: asked (`view_memory::save_big_window`).
            Err((crate::replace::TOO_LARGE, need)) if same => self.save_big = need.parse().ok().map(|need| (path, turn, need)),
            Err((crate::replace::TOO_LARGE, _)) => self.leaving_gone(&path, (turn, page)),
            Err(e) => {
                // Not under the name of a video, whose Save as… saves its frame (#16).
                let save_as = (self.viewed(&path) && !self.viewing_video()).then_some(Act::Convert(None));
                self.save_failed(e, save_as);
            }
        }
    }

    /// Why an image could not be prepared for saving over itself: what would be lost, or the
    /// error. `save_as`: what the message's Save as… does, if it can be offered.
    pub(crate) fn save_failed(&mut self, e: source::Error, save_as: Option<Act>) {
        // Save chosen on the way out of the image and not possible: the image stays.
        self.after_save = None;
        self.tell_save_failed(e, save_as);
    }

    /// The message of `save_failed`, also for a picture left (`save_dialogs::left`).
    pub(crate) fn tell_save_failed(&mut self, e: source::Error, save_as: Option<Act>) {
        match e {
            (loader::SKIPPED, detail) => {
                // Say exactly what would be lost, from what the file is, not from its name (#440).
                let (name, real) = detail.split_once('\u{1}').unwrap_or((&detail, &detail));
                let id = match encode::Format::of_file(real) {
                    Some(encode::Format::Jpeg) => "save-extra",
                    Some(_) => "save-animated",
                    None => "save-format",
                };
                let text = self.i18n.t_args(id, &[("detail", &md(name)), ("name", &md(name))]);
                self.tell_notice(Notice { save_as, warning: true, ..Notice::new(self.i18n.t("save-not-possible"), text) });
            }
            // The editor's original, another file now: its work goes in a new one.
            (id, detail) if save_as.is_some() && id == crate::save_back::pages::changed(false) => {
                log!("save: {detail} changed since it was opened");
                let text = self.i18n.t_args(id, &[("detail", &md(&detail))]);
                self.tell_notice(Notice { save_as, warning: true, ..Notice::new(self.i18n.t("save-not-possible"), text) });
            }
            (id, detail) => {
                log!("save: ERROR {id} {detail}");
                // A PSD saved over itself without the additional formats (`psd::encode` says so
                // while the picture is prepared): the menu bar offers them.
                self.downloads.magick_wanted |= detail == crate::decode::MAGICK_MISSING;
                self.error = Some(self.i18n.save_failed(&(id, detail)));
            }
        }
    }

    pub(crate) fn on_replaced(&mut self, ctx: &egui::Context, path: String, r: Result<(), source::Error>) {
        // The editor's file on its place, which the grid no longer shows: a file of the same
        // path here is another one. So of a picture left, with another place open since.
        let left = self.left_written(&path);
        let elsewhere = left == Some(false) || self.editor.as_ref().is_some_and(|w| w.saves_elsewhere(&self.base, &path));
        self.saving.remove(&path);
        #[cfg(feature = "pdf")]
        self.on_pdf_replaced(ctx, &path, &r);
        self.edit_saved(&path, r.is_ok());
        if r.is_err() {
            self.frames.removing(&path, None);
        }
        // Not written: the picture shown is right as it is, with its turn still to save.
        if r.is_err() && self.held.as_ref().is_some_and(|h| h.path == path) {
            self.held = None;
        }
        self.leave_saved(ctx, &path, r.is_ok());
        match r {
            Ok(()) if elsewhere => log!("saved {path:?}, in the editor's place"),
            Ok(()) => {
                log!("saved {path:?}");
                if left.is_none()
                    && let Some((_, n, videos)) = &mut self.grid_save.batch_saved
                {
                    *n += 1;
                    *videos += crate::decode::is_video(&path) as usize;
                }
                self.hold_page(&path);
                // Same name, maybe the same size: what is in memory is the old image (a Save from
                // the viewer holds it until the new one is read, `held`).
                if let Some(i) = self.files().iter().position(|f| f.path == path) {
                    self.full.remove(&i);
                }
                if self.page_count(&path).is_some() {
                    self.pages_reread(&path);
                }
                // Also with the slideshow in front, begun from it.
                if self.viewed(&path) || self.turn_of.as_ref() == Some(&path) {
                    self.turn = Default::default();
                }
                if self.viewed(&path) {
                    // A video saved turned: opened again, with its new rotation (#125).
                    if crate::decode::is_video(&path) {
                        // Where it was, kept for it to open there again (#211).
                        self.keep_place(&path);
                        self.video = None;
                    }
                }
                self.relist(source::parent(&path));
                self.redo_thumbs(ctx, vec![path]);
            }
            // Not of the grid's save, which may be under way too; an image kept has its own window.
            Err(e) if left.is_some() => {
                if !self.kept.iter().any(|k| k.path == path) {
                    self.tell_save_failed(e, None);
                }
            }
            Err((loader::SKIPPED, detail)) => self.grid_save.skipped.push(detail),
            Err((crate::replace::TOO_LARGE, _)) => self.grid_save.skipped_large.push(source::name(&path).to_string()),
            // As the editor was writing it; an image kept has its own window.
            Err(e) if e.0 == crate::save_back::pages::changed(false) && self.editor.as_ref().is_some_and(|w| w.path == path) => {
                if !self.kept.iter().any(|k| k.path == path) {
                    self.tell_save_failed(e, Some(Act::RotateSaveAs));
                }
            }
            Err((id, detail)) => {
                log!("save: ERROR {id} {detail}");
                // A PSD saved over itself without the additional formats: the menu bar offers them.
                self.downloads.magick_wanted |= detail == crate::decode::MAGICK_MISSING;
                // With the image kept, its own window says what happened.
                if self.kept.iter().any(|k| k.path == path) {
                } else if self.grid_save.batch_saved.is_some() {
                    self.grid_save.not_turned.push((source::name(&path).to_string(), (id, detail)));
                } else {
                    self.error = Some(self.i18n.save_failed(&(id, detail)));
                }
            }
        }
        self.tell_batch_saved();
    }

    /// The flips or turns of the grid all saved: how they went. A picture left while it is saved
    /// (`save_dialogs::left`) is not waited for.
    fn tell_batch_saved(&mut self) {
        if self.saving.iter().all(|p| self.left_saving(p))
            && let Some((op, n, videos)) = self.grid_save.batch_saved.take()
            // Nothing saved and every failure in its own window (`kept.rs`): "saved: 0" said nothing more.
            && !(n == 0 && self.grid_save.skipped.is_empty() && self.grid_save.skipped_large.is_empty() && self.grid_save.not_turned.is_empty() && !self.kept.is_empty())
        {
            // What was done, in the title and in the text ("Images saved: 2." alone
            // did not say what had happened).
            let what = crate::save_dialogs::saved_what(n, videos);
            let args = [("n", n.to_string()), ("op", crate::save_dialogs::op_id(op).to_string()), ("what", what.to_string())];
            let args = args.each_ref().map(|(k, v)| (*k, v.as_str()));
            let title = self.i18n.t_args("batch-done-title", &args);
            let text = self.i18n.t_args("batch-done", &args);
            let (skipped, large, failed) = (std::mem::take(&mut self.grid_save.skipped), std::mem::take(&mut self.grid_save.skipped_large), std::mem::take(&mut self.grid_save.not_turned));
            self.tell_notice(crate::notice_list::turned(&self.i18n, title, &text, &skipped, &large, &failed));
        }
    }
}
