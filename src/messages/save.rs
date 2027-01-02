//! What comes back of a save: the picture prepared for saving over itself, why it could not be,
//! and the file written over (also of a save from the grid, said once all are done). Moved out of
//! `messages.rs` on 2026-12-17, without changes, to keep it under 800 lines.

use eframe::egui;

use crate::save_dialogs::saving::same_place;
use crate::save_dialogs::{Notice, md};
use crate::actions::Act;
use crate::i18n::I18n;
use crate::{App, encode, loader, source, transform};

impl I18n {
    /// `save_failed` of the picture `name`, when it is not on the screen: "Cannot save a.png.". Not when the
    /// reason names it already.
    pub(crate) fn save_failed_of(&self, name: Option<&str>, e: &source::Error) -> String {
        let why = self.error(e.0, &e.1);
        match name {
            Some(name) if !why.contains(name) => self.t_args("save-failed-name", &[("name", name), ("detail", &crate::fault::apart(why, &e.1, &e.1))]),
            _ => self.save_failed(e),
        }
    }
}

impl App {
    pub(super) fn on_prepared(&mut self, base: &str, path: String, (turn, page): (transform::Turn, usize), r: Result<loader::Made, source::Error>) {
        let here = self.place_open(base);
        self.preparing.take_if(|p| here && *p == path);
        // The viewer may show something else since this frame's messages before this one.
        self.turn_keeps_to_its_file();
        // Of a picture left meanwhile: the save goes on by itself.
        let Some(r) = self.left_prepared(base, &path, (turn, page), r) else { return };
        self.saving.end(base, &path);
        // Of a place left meanwhile: nothing here waits for it.
        if !here {
            return;
        }
        // Only for the image still open, on the same page with the same turn: the confirmation is
        // about it.
        let same = self.viewed(&path) && turn == self.turn && page == self.page_on_screen(&path);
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
                // As `save_failed`, naming it if it is no longer shown.
                self.after_save = None;
                self.tell_save_failed(crate::navigation::shown(base, &path), e, save_as, self.off_screen(base, &path));
            }
        }
    }

    /// The name of the file `path` of the place `base`, for a message about it once it is no longer on the
    /// screen: not in the viewer, in the editor nor in the page of a PDF (SALNOM).
    pub(crate) fn off_screen<'a>(&self, base: &str, path: &'a str) -> Option<&'a str> {
        let edited = self.editor.as_ref().is_some_and(|w| w.saves(base, path) || w.path == path && w.placed_in(base));
        #[cfg(feature = "pdf")]
        let edited = edited || self.pdf_pages_of(base, path);
        (!edited && !(self.place_open(base) && self.viewed(path))).then(|| source::name(path))
    }

    /// Why the image at the address `at` could not be prepared for saving over itself: what would be
    /// lost, or the error. `save_as`: what the message's Save as… does, if it can be offered.
    pub(crate) fn save_failed(&mut self, at: String, e: source::Error, save_as: Option<Act>) {
        // Save chosen on the way out of the image and not possible: the image stays.
        self.after_save = None;
        self.tell_save_failed(at, e, save_as, None);
    }

    /// The message of `save_failed`, also for a picture left (`save_dialogs::left`). `name`: of one no
    /// longer on the screen (`off_screen`).
    pub(crate) fn tell_save_failed(&mut self, at: String, e: source::Error, save_as: Option<Act>, name: Option<&str>) {
        self.save_not_made();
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
                // A PSD saved over itself without the additional formats (`psd::encode_turned` says so
                // while the picture is prepared): the menu bar offers them.
                self.downloads.magick_wanted |= detail == crate::decode::MAGICK_MISSING;
                self.say_failed(&[at], self.i18n.save_failed_of(name, &(id, detail)));
            }
        }
    }

    /// The save over the file `path` of the place `base` ended, or failed. That place may have been
    /// left since, or not be the one open ("Try again" of a file kept): a file of the same path here
    /// is another one, and nothing of it changes.
    pub(crate) fn on_replaced(&mut self, ctx: &egui::Context, base: &str, path: String, r: Result<(), source::Error>) {
        let here = self.place_open(base);
        // Before what follows, which may close its page.
        let name = self.off_screen(base, &path);
        let left = self.left_written(base, &path);
        // With the image kept, its own window says what happened.
        let kept = self.kept.iter().any(|k| k.path == path && same_place(&k.base, base));
        // Of the flip or turn of the grid under way: only its files count in its message.
        let of_batch = self.grid_save.batch.iter().position(|(b, p)| *p == path && same_place(b, base));
        self.saving.end(base, &path);
        #[cfg(feature = "pdf")]
        {
            self.on_pdf_replaced(ctx, base, &path, &r);
            self.on_ocr_replaced(ctx, base, &path, &r);
        }
        self.edit_saved(base, &path, r.is_ok());
        if here {
            self.save_ended_here(ctx, &path, r.is_ok());
        }
        if r.is_err() {
            self.a_save_failed();
        }
        match r {
            Ok(()) => {
                log!("saved {path:?}{}", if here { "" } else { ", of a place not open now" });
                if let (Some(at), Some((_, n, videos))) = (of_batch, &mut self.grid_save.batch_saved) {
                    self.grid_save.batch.swap_remove(at);
                    *n += 1;
                    *videos += crate::decode::is_video(&path) as usize;
                }
                if here {
                    self.show_written(ctx, path);
                }
            }
            // Not of the grid's save, which may be under way too.
            Err(e) if left => {
                if !kept {
                    self.tell_save_failed(crate::navigation::shown(base, &path), e, None, name);
                }
            }
            Err((loader::SKIPPED, detail)) => self.grid_save.skipped.push(detail),
            Err((crate::replace::TOO_LARGE, _)) => self.grid_save.skipped_large.push(source::name(&path).to_string()),
            // As the editor was writing it.
            Err(e) if e.0 == crate::save_back::pages::changed(false) && self.editor.as_ref().is_some_and(|w| w.path == path && w.placed_in(base)) => {
                if !kept {
                    self.tell_save_failed(crate::navigation::shown(base, &path), e, Some(Act::RotateSaveAs), None);
                }
            }
            Err((id, detail)) => {
                log!("save: ERROR {id} {detail}");
                // A PSD saved over itself without the additional formats: the menu bar offers them.
                self.downloads.magick_wanted |= detail == crate::decode::MAGICK_MISSING;
                if kept {
                } else if of_batch.is_some() {
                    self.grid_save.not_turned.push((source::name(&path).to_string(), (id, detail)));
                } else {
                    self.say_failed(&[crate::navigation::shown(base, &path)], self.i18n.save_failed_of(name, &(id, detail)));
                }
            }
        }
        self.tell_batch_saved();
        if self.grid_save.batch_saved.is_none() {
            self.grid_save.batch.clear();
        }
    }

    /// The save over `path`, of the place open, ended (`ok`), before what is shown of it changes.
    fn save_ended_here(&mut self, ctx: &egui::Context, path: &str, ok: bool) {
        // Not written: the picture shown is right as it is, with its turn still to save.
        if !ok {
            self.frames.removing(path, None);
            self.held.take_if(|h| h.path == path);
        }
        self.leave_saved(ctx, path, ok);
    }

    /// The file `path` of the place open was written over: the grid and the viewer show the new one.
    fn show_written(&mut self, ctx: &egui::Context, path: String) {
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
        // A video saved turned: opened again, with its new rotation (#125), where it was, kept for it
        // to open there again (#211).
        if self.viewed(&path) && crate::decode::is_video(&path) {
            self.keep_place(&path);
            self.video = None;
        }
        self.relist(source::parent(&path));
        self.redo_thumbs(ctx, vec![path]);
    }

    /// The flips or turns of the grid all saved: how they went. A picture left while it is saved
    /// (`save_dialogs::left`) is not waited for.
    fn tell_batch_saved(&mut self) {
        if self.saving.iter().all(|(base, p)| self.left_saving(base, p))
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
