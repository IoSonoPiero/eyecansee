//! The OCR under way, one at a time: its box in the corner ("Page 3 of 12", Cancel), and what is said at
//! the end: a line in the status bar when all went well, a message for pages not read or without any text.
//! The new PDF is made and written in `written`.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui;

use super::{Target, languages};
#[cfg(feature = "pdf")]
use super::written::{Over, Writing};
use crate::App;
use crate::ocr_job::{self, NO_TEXT, Picture, Progress, Reader};
use crate::save_dialogs::Notice;
use crate::source::{self, Error};

/// Seconds the status bar says what was done.
const SAID: f64 = 8.0;

pub(super) struct Job {
    pub(super) target: Target,
    /// The thread has it too, until it ends.
    pub(super) progress: Arc<Progress>,
    pub(super) cancelled: bool,
    pub(super) step: Step,
}

pub(super) enum Step {
    /// The text of a picture, for the clipboard, in the languages named.
    Text(Receiver<Result<String, Error>>, String),
    /// The searchable PDF; with the original when it goes over it, and how that one goes, as it was said.
    #[cfg(feature = "pdf")]
    Pdf(Receiver<Result<ocr_job::Made, ocr_job::NotMade>>, Option<Over>),
    #[cfg(feature = "pdf")]
    Writing(Writing),
}

impl Job {
    /// It reads: the writing that follows is a save as the others, for the ✕ too.
    fn reading(&self) -> bool {
        #[cfg(feature = "pdf")]
        if matches!(self.step, Step::Writing(_)) {
            return false;
        }
        !self.cancelled || Arc::strong_count(&self.progress) > 1
    }

    fn cancel(&mut self) {
        log!("ocr: cancelled at {:?}", self.progress.pages());
        self.cancelled = true;
        self.progress.cancel();
    }
}

impl App {
    /// The OCR reads, or its Cancel is not over yet: for the question of the ✕.
    pub(crate) fn ocr_reading(&self) -> bool {
        self.ocr.job.as_ref().is_some_and(Job::reading)
    }

    /// EyeCanSee closes: as by its Cancel. Its writing is stopped, or waited for, as every save.
    pub(crate) fn ocr_cancel_for_close(&mut self) {
        self.ocr.job.iter_mut().filter(|j| j.reading()).for_each(Job::cancel);
    }

    /// A job can begin: none is there, whose place it would take without a word. An area still to be drawn
    /// goes: let go at its end, it would ask for another job over this one.
    pub(super) fn ocr_begins(&mut self) -> bool {
        self.ocr.area = None;
        self.ocr.job.is_none()
    }

    /// The text of `target` read, to be copied: with the choices of the settings.
    pub(super) fn ocr_read(&mut self, ctx: &egui::Context, target: Target) {
        if !self.ocr_begins() {
            return;
        }
        let (choices, rt, of) = (self.settings.ocr.clone(), self.rt.handle().clone(), target.clone());
        let (named, progress) = (languages::named(&choices, &self.i18n), Arc::new(Progress::default()));
        log!("ocr: the text of {:?}, {:?} {:?}, area {:?}", target.path, choices.languages, choices.quality, target.area);
        self.ocr.last = Some(target.clone());
        let p = progress.clone();
        let come = ocr_job::start(ctx, move || {
            let reader = Reader::of(&choices)?;
            let picture = rt.block_on(Picture::read(&of.store, (&of.base, &of.path), of.listed.as_ref(), (of.turn, of.page)))?;
            picture.text(of.page, of.area, &reader, &p)
        });
        self.ocr.job = Some(Job { target, progress, cancelled: false, step: Step::Text(come, named) });
    }

    /// Once a frame: the end of the reading, or its box.
    pub(super) fn ocr_follow(&mut self, ctx: &egui::Context) {
        let Some(mut job) = self.ocr.job.take() else { return };
        match &mut job.step {
            Step::Text(come, named) => match come.try_recv() {
                Ok(r) => {
                    let named = std::mem::take(named);
                    self.ocr_text_read(ctx, &job, &named, r);
                }
                Err(TryRecvError::Disconnected) => {}
                Err(TryRecvError::Empty) => self.ocr.job = Some(job),
            },
            #[cfg(feature = "pdf")]
            Step::Pdf(come, from) => match come.try_recv() {
                Ok(r) => {
                    let from = from.take();
                    self.ocr_made(ctx, job, from, r);
                }
                Err(TryRecvError::Disconnected) => {}
                Err(TryRecvError::Empty) => self.ocr.job = Some(job),
            },
            #[cfg(feature = "pdf")]
            Step::Writing(_) => self.ocr.job = Some(job),
        }
        self.ocr_box(ctx);
    }

    fn ocr_text_read(&mut self, ctx: &egui::Context, job: &Job, named: &str, r: Result<String, Error>) {
        match r {
            _ if job.cancelled => {}
            Ok(text) => {
                log!("ocr: {} characters of {:?} copied", text.trim().chars().count(), job.target.path);
                ctx.copy_text(text.trim().to_string());
                self.ocr_done(ctx, self.i18n.t_plain("ocr-copied", &[("languages", named)]));
            }
            Err(e) => self.ocr_failed(&job.target, &e),
        }
    }

    /// `text` in the status bar for some seconds.
    pub(super) fn ocr_done(&mut self, ctx: &egui::Context, text: String) {
        self.status.status_note = Some(text);
        self.status.note_until = Some(ctx.input(|i| i.time) + SAID);
    }

    /// A message at the end, about the file `of`: with those of the other jobs (`jobs_report`).
    pub(super) fn ocr_said(&mut self, of: &str, text: String, warning: bool) {
        let n = Notice { warning, job: true, ..Notice::new(source::name(of).to_string(), text) };
        self.job_ended(crate::jobs_report::Part::of_notice(&n), None, crate::jobs_report::Waiting::Notice(n));
    }

    /// Nothing came of `target`: without a text it is no error.
    pub(super) fn ocr_failed(&mut self, target: &Target, e: &Error) {
        log!("ocr: {:?}: {} {}", target.path, e.0, e.1);
        #[cfg(feature = "pdf")]
        let nothing = [NO_TEXT, ocr_job::ALL_HAVE_TEXT].contains(&e.0);
        #[cfg(not(feature = "pdf"))]
        let nothing = e.0 == NO_TEXT;
        if nothing {
            self.ocr_said(&target.path, self.i18n.t(e.0), false);
        } else if !ocr_job::cancelled(e) {
            let text = self.i18n.t_args("ocr-failed", &[("name", source::name(&target.path)), ("detail", &self.i18n.error(e.0, &e.1))]);
            self.say_failed(&[crate::navigation::shown(&target.base, &target.path)], text);
        }
    }

    /// The box in the corner: the file, the page, and Cancel, grey while the original is written over.
    fn ocr_box(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.ocr.job else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        let (done, total) = job.progress.pages();
        let (title, held) = match &job.step {
            Step::Text(..) => ("menu-copy-text", false),
            #[cfg(feature = "pdf")]
            Step::Pdf(..) => ("ocr-title", false),
            #[cfg(feature = "pdf")]
            Step::Writing(w) => ("ocr-title", w.over.is_some()),
        };
        let counts = match total {
            0 => self.i18n.t("ocr-at-reading"),
            _ if done >= total => self.i18n.t("ocr-at-making"),
            _ => self.i18n.t_args("ocr-at-page", &[("n", &(done + 1).to_string()), ("total", &total.to_string())]),
        };
        let fraction = (done < total).then(|| done as f32 / total as f32);
        if crate::box_keys::work_box(ctx, &self.i18n, ("ocr", title), (source::name(&job.target.path), &counts), fraction, job.cancelled || held) {
            job.cancel();
        }
    }
}
