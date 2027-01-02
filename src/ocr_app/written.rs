//! The searchable PDF of the OCR (`job`): made in the background, then written as "Edit pages…" writes its
//! own, over the original or in a new file beside it, and what is said then.

use std::sync::{Arc, OnceLock};

use eframe::egui;

use super::Target;
use super::job::{Job, Step};
use super::pages::{Document, Open};
use crate::App;
use crate::file_undo::Last;
use crate::i18n::I18n;
use crate::loader::{Msg, replaced};
use crate::ocr_job::{self, Made, NotMade, Picture, Progress, Reader, Save, Scan, Unread};
use crate::pdf_pages::remade::{Opened, Place, write_new};
use crate::save_dialogs::md;
use crate::save_dialogs::saving::same_place;
use crate::source::{self, Deletion, Error};

/// The original to write over, and how it goes.
pub(super) type Over = (Opened, Deletion);

/// The new PDF being written.
pub(super) struct Writing {
    /// The path asked for, or the original.
    at: String,
    unread: Vec<Unread>,
    /// Over the original: what Undo has then.
    pub(super) over: Option<Arc<OnceLock<Last>>>,
}

impl App {
    /// The OCR under way is to write over the PDF `path` of the place open.
    pub(crate) fn ocr_replaces(&self, path: &str) -> bool {
        self.ocr.job.as_ref().is_some_and(|j| {
            let over = match &j.step {
                Step::Pdf(_, from) => from.is_some(),
                Step::Writing(w) => w.over.is_some(),
                Step::Text(..) => false,
            };
            over && j.target.path == path && same_place(&j.target.base, &self.base)
        })
    }

    /// The searchable PDF of `document`, made in the background with the choices of the settings.
    pub(super) fn ocr_make(&mut self, ctx: &egui::Context, target: Target, document: Arc<Document>) {
        if !self.ocr_begins() {
            return;
        }
        let choices = self.settings.ocr.clone();
        // A picture goes always in a new file.
        let over = match &document.open {
            Open::Pdf(from, _) if choices.save == Save::Replace => Some((from.clone(), from.how(&self.settings))),
            _ => None,
        };
        // Not after all the work, if it is known already.
        if over.is_some() && self.told_held(&target.base, &target.path) {
            return;
        }
        let (rule, progress) = (self.pdf_change_rule(), Arc::new(Progress::default()));
        log!("ocr: a searchable PDF of {:?}, {choices:?}", target.path);
        let p = progress.clone();
        let come = ocr_job::start(ctx, move || {
            let reader = Reader::of(&choices)?;
            match &document.open {
                Open::Pdf(from, _) => Scan { from: from.clone(), skip: choices.skip, save: choices.save, rule }.make(&reader, &p),
                Open::Picture(picture) => picture.searchable(&reader, &p),
            }
        });
        self.ocr.job = Some(Job { target, progress, cancelled: false, step: Step::Pdf(come, over) });
    }

    /// The new PDF made, to be written (over the original, `from`); or why it was not.
    pub(super) fn ocr_made(&mut self, ctx: &egui::Context, job: Job, from: Option<Over>, r: Result<Made, NotMade>) {
        match r {
            _ if job.cancelled => {}
            Ok(made) => self.ocr_write(ctx, job, from, made),
            Err(NotMade { unread, .. }) if unread.len() > 1 => {
                let text = self.i18n.t_args("ocr-not-read", &[("n", &unread.len().to_string())]);
                self.ocr_said(&job.target.path, format!("{text}\n\n{}", list(&self.i18n, &unread)), true);
            }
            Err(NotMade { error, .. }) => {
                self.ocr_failed(&job.target, &error);
                if [true, false].map(crate::save_back::pages::changed).contains(&error.0) {
                    self.pdf_pages_stale(&job.target.base, &job.target.path);
                }
            }
        }
    }

    /// `made` written in the background: its end comes as that of a Save (`on_replaced`), or of a Save as
    /// (`Msg::Saved`).
    fn ocr_write(&mut self, ctx: &egui::Context, mut job: Job, from: Option<Over>, made: Made) {
        log!("ocr: {:?}: {} pages read, {} skipped, {} turned, {} not read", job.target.path, made.read, made.skipped, made.turned, made.unread.len());
        let over = from.is_some();
        let (at, undo) = match from {
            Some((from, how)) => {
                // Begun since the start.
                if self.told_held(&job.target.base, &job.target.path) {
                    return;
                }
                (job.target.path.clone(), Some(self.ocr_write_over(ctx, from, how, made.bytes)))
            }
            None => (self.ocr_write_new(ctx, &job, made.bytes), None),
        };
        log!("ocr: into {at:?}, over the original: {over}");
        job.step = Step::Writing(Writing { at, unread: made.unread, over: undo });
        self.ocr.job = Some(job);
    }

    /// What Undo has then.
    fn ocr_write_over(&mut self, ctx: &egui::Context, from: Opened, how: Deletion, bytes: Vec<u8>) -> Arc<OnceLock<Last>> {
        let (tx, ctx, undo) = (self.tx.clone(), ctx.clone(), Arc::new(OnceLock::new()));
        let Place { path, base, .. } = from.place.clone();
        self.saving.begin(&base, path.clone());
        self.note_original(&base, &path);
        let slot = undo.clone();
        self.rt.spawn(crate::save_end::under_way(async move {
            let r = from.replace(bytes.into(), how).await.map(|last| _ = slot.set(last));
            let _ = tx.send(replaced(base, path, r));
            ctx.request_repaint();
        }));
        undo
    }

    /// The path asked for: "scan (with text).pdf" of a PDF, "photo.pdf" of a picture, beside it.
    fn ocr_write_new(&mut self, ctx: &egui::Context, job: &Job, bytes: Vec<u8>) -> String {
        let (tx, ctx, stop, mut to) = (self.tx.clone(), ctx.clone(), job.progress.stop.clone(), job.target.place());
        if crate::decode::is_pdf(&to.path) {
            to = ocr_job::beside(&to, &self.i18n);
        } else {
            to.path = format!("{}{}", source::parent(&to.path), Picture::pdf_name(source::name(&to.path)));
        }
        let (base, asked) = (to.base.clone(), to.path.clone());
        let phone = matches!(to.store, source::Store::Mtp(_));
        self.ending.quit_jobs.saves.push(crate::quit_jobs::SaveAs { base: base.clone(), path: asked.clone(), phone, stop: stop.clone() });
        let at = asked.clone();
        self.rt.spawn(async move {
            let r = write_new(to, bytes, &stop).await;
            let _ = tx.send(Msg::Saved(base, asked, r));
            ctx.request_repaint();
        });
        at
    }

    /// The job that wrote the file `at` of the place `base`, over the original or not: ended.
    fn ocr_written(&mut self, base: &str, at: &str, over: bool) -> Option<(Target, Writing)> {
        let ours = |j: &mut Job| matches!(&j.step, Step::Writing(w) if w.at == at && w.over.is_some() == over) && same_place(&j.target.base, base);
        let job = self.ocr.job.take_if(ours)?;
        match job.step {
            Step::Writing(writing) => Some((job.target, writing)),
            _ => None,
        }
    }

    /// The end of a new file `asked` for in the place `base`: `true` when it was this one. Asked from the
    /// grid it is selected there; of a PDF still in the viewer, it is shown in its place.
    pub(crate) fn on_ocr_saved(&mut self, ctx: &egui::Context, base: &str, asked: &str, r: &Result<String, Error>) -> bool {
        let Some((target, writing)) = self.ocr_written(base, asked, false) else { return false };
        self.ending.quit_jobs.saved(base, asked);
        match r {
            Ok(path) => {
                log!("ocr: saved {path:?}");
                if self.place_open(base) {
                    if source::parent(path) == self.dir {
                        let pdf = crate::decode::is_pdf(&target.path);
                        if pdf && self.viewing.is_some() {
                            self.ocr_show_new(target.path, path);
                        } else if self.viewing.is_none() && !(pdf && target.viewed) {
                            self.select_after = Some(path.clone());
                        }
                    }
                    self.relist(source::parent(path));
                }
                self.ocr_ended(ctx, "ocr-made", path, &writing.unread);
            }
            Err(e) if ocr_job::cancelled(e) => log!("ocr: {asked:?} stopped"),
            Err((id, detail)) => {
                log!("ocr: {asked:?}: ERROR {id} {detail}");
                // After "Close EyeCanSee" it stays open, the error to be read.
                self.a_save_failed();
                self.say_failed(&[crate::navigation::shown(base, asked)], self.i18n.save_failed(&(id, detail.clone())));
            }
        }
        true
    }

    /// The viewer goes from the PDF `original` to `new`, just made of it, as after Save as…: only while the
    /// original is what it shows.
    pub(super) fn ocr_show_new(&mut self, original: String, new: &str) {
        if !self.ocr_in_sight(&original) {
            return;
        }
        self.ocr_same_view(&original, new);
        self.saved_as_beside(new, None);
        self.ocr.opens = Some([original, new.to_string()]);
    }

    /// The viewer shows `path`, with no page of its own (the editor, "Edit pages…") over it.
    fn ocr_in_sight(&self, path: &str) -> bool {
        let covered = self.show.is_some() || self.convert.is_some() || self.editor.is_some() || self.pdf_pages_shown();
        self.viewed(path) && !covered
    }

    /// `new` opens on the page of `original`, as large, and with its password.
    fn ocr_same_view(&mut self, original: &str, new: &str) {
        if let Some(place) = self.pdf.places.get(original).copied() {
            self.pdf.places.insert(new.to_string(), place);
        }
        crate::pdf_password::give_same(&(self.base.clone(), original.to_string()), (self.base.clone(), new.to_string()));
    }

    /// The folder open was read, and may have the new file the viewer waits for: not gone to when the
    /// original was left meanwhile; otherwise where the original is now.
    pub(crate) fn ocr_new_listed(&mut self) {
        let Some([original, new]) = self.ocr.opens.take() else { return };
        // Shown already, or another file is waited for.
        if self.select_after.as_deref() != Some(new.as_str()) {
            return;
        }
        if !self.ocr_in_sight(&original) {
            log!("ocr: {original:?} left meanwhile, {new:?} not shown");
            self.select_after = None;
            return;
        }
        self.ocr_same_view(&original, &new);
        self.ocr.opens = Some([original, new]);
    }

    /// The end of the file `path` of the place `base` saved over itself (`on_replaced`, which says an
    /// error): what Undo has, and the viewer reads it again.
    pub(crate) fn on_ocr_replaced(&mut self, ctx: &egui::Context, base: &str, path: &str, r: &Result<(), Error>) {
        let Some((_, writing)) = self.ocr_written(base, path, true) else { return };
        if r.is_ok() {
            self.files_undo.last = writing.over.and_then(|undo| undo.get().cloned()).unwrap_or(Last::Nothing);
            let undo = matches!(self.files_undo.last, Last::Local(_));
            self.ocr_ended(ctx, if undo { "pdfpages-saved-undo" } else { "pdfpages-saved" }, path, &writing.unread);
        }
        self.pdf_pages_stale(base, path);
    }

    /// The PDF `path` is there: a line (`id`), and a message with the pages not read.
    fn ocr_ended(&mut self, ctx: &egui::Context, id: &str, path: &str, unread: &[Unread]) {
        let name = source::name(path);
        self.ocr_done(ctx, self.i18n.t_plain(id, &[("name", name)]));
        if !unread.is_empty() {
            let text = self.i18n.t_args("ocr-unread", &[("name", &md(name)), ("n", &unread.len().to_string())]);
            self.ocr_said(path, format!("{text}\n\n{}", list(&self.i18n, unread)), true);
        }
    }
}

/// "- Page 3: why", the first ones, in Markdown.
fn list(i18n: &I18n, unread: &[Unread]) -> String {
    let item = |u: &Unread| i18n.t_args("ocr-unread-page", &[("n", &(u.page + 1).to_string()), ("detail", &i18n.error_md(u.error.0, &u.error.1))]);
    // "Pagine" is feminine in Italian, as "immagini".
    crate::notice_list::shortened(i18n, &unread.iter().map(item).collect::<Vec<_>>(), "list-more-images")
}
