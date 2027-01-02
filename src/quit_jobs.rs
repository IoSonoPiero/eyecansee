//! The window's ✕ during the other long jobs (LL3 and LL4, Piero, 16/12): an Export as a 3D model,
//! a Save as… being written, a deletion (into the trash, for good, or the trash emptied), a print
//! being prepared, a search for duplicates and an add-on's download; then (Piero, 19/12 evening)
//! a print whose sheets go to the printer one by one (Windows), an update of EyeCanSee being
//! downloaded and a restore from the trash. It closed EyeCanSee without a word, the job cut off. It asks first, in the window of the question of a copy (`quit_phone`), as
//! a conversion does (`quit_convert`). "Close EyeCanSee": an export is cancelled as by its Cancel
//! (the model under way removed) and EyeCanSee closes once it has stopped; a Save as… is
//! stopped too, its file cut short removed (Piero, 22/12: a slow server kept EyeCanSee open to the
//! end of the file; `save_stop`), but to a phone, which is given the whole file: EyeCanSee closes
//! once it is written, however long it takes. So is a Save being written over its file, wherever it
//! is (CHISAL, 25/12: the ✕ cut it off, the turn lost or the original left hidden); one only
//! prepared is given up. A phone or a share that no longer answers may never end it: the ✕ once more
//! offers to close anyway (`Quit::stuck`). An encryption or a decryption is cancelled as by its
//! Cancel, waited for as an export; originals being destroyed, to the end of the file under way (#19),
//! the ✕ once more offering to close anyway there too (D492). One that fails by itself calls the close off, its
//! error on the page. The others stop with EyeCanSee, not waited for (a print given up first, so that
//! nothing comes out). "Keep …" changes nothing. Files being saved that are all written before the
//! answer: EyeCanSee closes by itself, the ✕ was pressed already (D399, 26/12); with one that failed
//! it stays open, and at the end of any other job. A copy, an undo or a
//! conversion under way ask their own question first; this one comes when theirs closes.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use eframe::egui;

use crate::App;
use crate::crypt::Phase;
use crate::save_dialogs::saving::same_place;

/// Seconds after "Close EyeCanSee" before EyeCanSee closes anyway, an export or a Save as… not
/// stopped (a server that no longer answers): as after an undo (`file_undo_app::CLOSE_AT_MOST`).
/// Never while a Save as… goes to a phone, nor while a Save writes over its file: they are waited
/// for to their end; nor while an original is being destroyed (#19): it ends with the file under way,
/// which must not stay half written over unless the user says so, at the ✕ once more (`Quit::stuck`).
const CLOSE_AT_MOST: f64 = 40.0;

/// A job whose ✕ asks here, in the order the question names them when more than one runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Job {
    Export,
    /// An encryption, or the originals being destroyed after it, or a decryption (#19).
    Encrypt,
    Destroy,
    Decrypt,
    /// Files being saved over themselves (`App::saves_being_written`): photos turned, a TIFF or a PDF
    /// with other pages, the editor's file, one kept sent again. Never stopped, waited for to the end.
    Write,
    SaveAs,
    /// The text of a picture or of a PDF being read (`ocr_app`): cancelled, and waited for, as its engine
    /// ends with it. Its file being written is a `SaveAs` or a `Write`.
    Ocr,
    /// A picture turned, Save chosen on leaving it or with Ctrl+S, its file still being prepared or
    /// asked about: nothing of it written yet, so it stops with EyeCanSee. Once written, `Write`.
    Save,
    Delete,
    /// Emptying a trash: a deletion said as such.
    Empty,
    /// Items put back from a trash, one at a time.
    Restore,
    Print,
    /// A print past the system's window on Windows, its sheets going to the printer one by one:
    /// too late to give it up.
    Sheets,
    Duplicates,
    Download,
    /// An update of EyeCanSee being downloaded (`update::check`), the user having asked for it:
    /// the one of the check at startup does not hold the ✕ (Piero, 21/12).
    Update,
}

impl Job {
    /// EyeCanSee waits for its end after "Close EyeCanSee": it would leave a file half written.
    fn waited(self) -> bool {
        matches!(self, Job::Export | Job::Encrypt | Job::Destroy | Job::Decrypt | Job::Write | Job::SaveAs | Job::Ocr)
    }

    /// A file being saved: the question goes on to close by itself once it is written (`Quit::of_saves`).
    fn saves(self) -> bool {
        matches!(self, Job::Write | Job::SaveAs | Job::Save)
    }

    /// The text of the question, its button "Keep …", and the page of the guide (F1).
    fn texts(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Job::Export => ("quit-export-ask", "quit-export-no", "help:model-export"),
            Job::Encrypt => ("quit-encrypt-ask", "quit-encrypt-no", crate::crypt_said::HELP),
            Job::Destroy => ("quit-destroy-ask", "quit-destroy-no", crate::crypt_said::HELP),
            Job::Decrypt => ("quit-decrypt-ask", "quit-decrypt-no", crate::crypt_said::HELP),
            Job::Write => ("quit-save-as-ask", "quit-save-as-no", "help:rotate"),
            Job::SaveAs => ("quit-save-as-ask", "quit-save-as-no", "help:save-as"),
            Job::Ocr => ("quit-ocr-ask", "quit-ocr-no", "help:ocr"),
            Job::Save => ("quit-save-as-ask", "quit-save-as-no", "help:rotate"),
            Job::Delete => ("quit-delete-ask", "quit-delete-no", "help:delete"),
            Job::Empty => ("quit-empty-ask", "quit-empty-no", "help:delete"),
            Job::Restore => ("quit-restore-ask", "quit-restore-no", "help:delete"),
            Job::Print => ("quit-print-ask", "quit-print-no", "help:print"),
            Job::Sheets => ("quit-print-sheets-ask", "quit-print-sheets-no", "help:print"),
            Job::Duplicates => ("quit-duplicates-ask", "quit-duplicates-no", "help:duplicates"),
            Job::Download => ("quit-download-ask", "quit-download-no", "help:components"),
            Job::Update => ("quit-update-ask", "quit-download-no", "help:updates"),
        }
    }
}

/// A Save as… being written.
#[derive(Debug, Default)]
pub(crate) struct SaveAs {
    /// Its place and the path asked for, as its answer gives them back (`Msg::Saved`): another place
    /// may be writing the same path.
    pub base: String,
    pub path: String,
    /// To a phone: waited for to its end, stopped only by "Close anyway" (`mtp/let_go.rs`).
    pub phone: bool,
    pub stop: crate::save_stop::Stop,
}

/// The question of the ✕ during these jobs, and its answer.
#[derive(Default)]
pub(crate) struct Quit {
    /// The question is open.
    pub asking: bool,
    /// The question open is about files being saved, the first of the jobs under way (`Job::saves`):
    /// EyeCanSee closes by itself once they are written (D399).
    of_saves: bool,
    /// Another job was under way beside them since the question opened: what it says at its end is
    /// to be read before EyeCanSee closes by itself.
    beside: bool,
    /// A save failed, or was given up, since the question opened: EyeCanSee does not close by itself.
    not_saved: bool,
    /// "Close EyeCanSee" answered (egui's clock): EyeCanSee closes once the jobs it waits for
    /// (`Job::waited`) have ended, or `CLOSE_AT_MOST` later all the same.
    answered: Option<f64>,
    /// The ✕ once more while a file waited for to its end is still written, or destroyed: its question,
    /// to close anyway, is open.
    pub stuck: bool,
    /// "Close anyway" answered: a Save still being written is let go too, as long as `let_go` lasts.
    given_up: bool,
    /// EyeCanSee closes itself after that answer: its close is let through, whatever still runs;
    /// dropped when the close is held back (a question about a turned picture, `quit_held_back`).
    let_go: bool,
    /// Save as… files sent to be written and not written yet: the page may be closed meanwhile.
    pub saves: Vec<SaveAs>,
    /// Downloads of an update of EyeCanSee the user started under way, counted by `update::check`
    /// on its thread (`update_count`).
    updating: Arc<AtomicUsize>,
}

impl Quit {
    /// The count an update's download is kept in (`App::check_updates`): the ✕ asks for one the
    /// user started (Help > Check for updates, or the red button looking again), not for the one
    /// of the check at startup (Piero, 21/12), downloaded again at the next start.
    pub(crate) fn update_count(&self, by_user: bool) -> Arc<AtomicUsize> {
        if by_user { self.updating.clone() } else { Arc::default() }
    }

    /// The Save as… of `path` in the place `base` ended: `true` if "Close EyeCanSee" had stopped it.
    pub(crate) fn saved(&mut self, base: &str, path: &str) -> bool {
        self.saves.iter().position(|s| s.path == path && same_place(&s.base, base)).is_some_and(|at| self.saves.remove(at).stop.raised())
    }

    /// One of the questions is open.
    pub(crate) fn asks(&self) -> bool {
        self.asking || self.stuck
    }

    /// The question is open, or EyeCanSee closes once the jobs it waits for have ended.
    pub(crate) fn waits(&self) -> bool {
        self.asking || self.answered.is_some()
    }

    /// EyeCanSee closes after "Close anyway".
    pub(crate) fn given_up(&self) -> bool {
        self.given_up
    }

    /// A Save as… to a phone under way.
    fn to_a_phone(&self) -> bool {
        self.saves.iter().any(|s| s.phone)
    }
}

impl App {
    /// The jobs of this question under way, in the order of `Job`.
    pub(crate) fn quit_jobs(&self) -> Vec<Job> {
        let crypt = self.crypt.job.as_ref().map(crate::crypt_app::Job::phase);
        let emptying = self.deleting.emptying.trash.is_some();
        let downloads = &self.downloads;
        let downloading = [&downloads.video, &downloads.cad, &downloads.ffmpeg, &downloads.magick, &downloads.pdf, &downloads.ocr].into_iter().any(crate::downloads::running) || downloads.languages.iter().any(crate::ocr_options::Flight::running);
        [
            (Job::Export, self.export_said.running()),
            (Job::Encrypt, matches!(crypt, Some(Phase::Encrypting | Phase::Checking))),
            (Job::Destroy, crypt == Some(Phase::Destroying)),
            (Job::Decrypt, crypt == Some(Phase::Decrypting)),
            (Job::Write, self.saves_being_written() > 0),
            (Job::SaveAs, !self.ending.quit_jobs.saves.is_empty()),
            (Job::Ocr, self.ocr_reading()),
            (Job::Save, self.save_being_prepared()),
            (Job::Empty, self.deleting.left > 0 && emptying),
            (Job::Delete, self.deleting.left > 0 && !emptying),
            (Job::Restore, self.delete_restore.restore_busy || !self.delete_restore.restore_queue.is_empty()),
            (Job::Print, self.print_preparing()),
            (Job::Sheets, self.print_sheets_going()),
            (Job::Duplicates, self.duplicates.as_ref().is_some_and(crate::dup_page::Window::searching)),
            (Job::Download, downloading),
            (Job::Update, self.ending.quit_jobs.updating.load(Ordering::Relaxed) > 0),
        ]
        .into_iter()
        .filter_map(|(job, on)| on.then_some(job))
        .collect()
    }

    /// Which text the question about saves has, and of how many files waited for to their end.
    fn saves_told(&self, jobs: &[Job]) -> (&'static str, usize) {
        let (writing, saves) = (self.saves_being_written(), &self.ending.quit_jobs.saves);
        let given_up = jobs.contains(&Job::Save) || saves.iter().any(|s| !s.phone);
        let to_the_end = writing + saves.iter().filter(|s| s.phone).count();
        let to = match to_the_end {
            _ if writing > 0 && given_up => "mixed",
            0 => "other",
            1 => "phone",
            _ => "many",
        };
        (to, to_the_end)
    }

    /// Which text the question to close anyway has.
    fn stuck_told(&self) -> &'static str {
        match self.saves_being_written() {
            _ if !self.save_over_a_file() => "new",
            1 => "one",
            _ => "many",
        }
    }

    /// A print being prepared (`print::State::waiting`); none without the feature.
    fn print_preparing(&self) -> bool {
        #[cfg(feature = "print")]
        return self.print_being_prepared();
        #[cfg(not(feature = "print"))]
        false
    }

    /// A print whose sheets go to the printer one by one (Windows); none without the feature.
    fn print_sheets_going(&self) -> bool {
        #[cfg(feature = "print")]
        return self.print_sending();
        #[cfg(not(feature = "print"))]
        false
    }

    /// Every frame, after the ✕ of a copy, an undo or a conversion (`others`: one of them took it,
    /// or runs and asks first): `true` when the ✕ of this frame is this question's, which asks
    /// first or waits for the end of an export or a Save as…; the ✕ is then taken out of the
    /// input, so that the page under it (Save as…) does not close too.
    pub(crate) fn close_during_jobs(&mut self, ctx: &egui::Context, others: bool) -> bool {
        self.ending.quit_jobs.let_go &= self.ending.quitting.is_some();
        let jobs = self.quit_jobs();
        let writing = jobs.contains(&Job::Write);
        let q = &mut self.ending.quit_jobs;
        q.given_up &= q.let_go;
        // Nothing ends these: a phone, a share or a disk that no longer answers would keep EyeCanSee open.
        let no_limit = writing || q.to_a_phone() || jobs.contains(&Job::Destroy);
        q.stuck &= q.answered.is_some() && no_limit;
        if self.end_the_wait(ctx, ctx.input(|i| i.time), &jobs) {
            return false;
        }
        self.question_follows(ctx, &jobs);
        if jobs.is_empty() {
            return false;
        }
        if self.jobs_let_go(&jobs) || others || !ctx.input(|i| i.viewport().close_requested()) {
            return false;
        }
        // A file being saved over itself does not hold the ✕ that only closes a page (Piero's rule,
        // D393): asked once EyeCanSee would close.
        if jobs == [Job::Write] && !self.ending.quit_jobs.waits() && self.x_goes_back() {
            return false;
        }
        let q = &mut self.ending.quit_jobs;
        if q.answered.is_none() {
            log!("close during a job: {jobs:?}, asking first");
            if !std::mem::replace(&mut q.asking, true) {
                (q.beside, q.not_saved) = (false, false);
            }
            // This close is of these jobs now, no more of a copy left to its phone.
            self.ending.quit_after_transfer = false;
            self.question_follows(ctx, &jobs);
        } else if no_limit && !q.stuck {
            log!("close during a job: asked again with a file still being saved or destroyed");
            q.stuck = true;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        ctx.input_mut(|i| {
            let id = i.raw.viewport_id;
            if let Some(v) = i.raw.viewports.get_mut(&id) {
                v.events.retain(|e| *e != egui::ViewportEvent::Close);
            }
        });
        true
    }

    /// The question open follows the jobs still under way. None left: it goes, and if it was about
    /// files being saved, all of them written, EyeCanSee closes as by the ✕ pressed already (D399);
    /// what else the ✕ asks about (changes not saved, a copy) is asked then. Not under the question of a
    /// copy, an undo or a conversion, whose answer says whether to close.
    fn question_follows(&mut self, ctx: &egui::Context, jobs: &[Job]) {
        let other = self.other_quit_question();
        let q = &mut self.ending.quit_jobs;
        if !q.asking {
            return;
        }
        if let Some(first) = jobs.first() {
            q.of_saves = first.saves();
            q.beside |= !jobs.iter().all(|j| j.saves());
            return;
        }
        q.asking = false;
        if !q.of_saves || q.not_saved || other {
            return;
        }
        if q.beside && (self.error.is_some() || self.answering()) {
            return;
        }
        log!("close during a job: every file saved before the answer, closing now");
        // As after an answer (`quit_question`): over the editor the ✕ would only end a typing.
        crate::confirm::keyboard_off_buttons(ctx);
        self.quit(ctx);
    }

    /// The question of the ✕ during a copy, an undo or a conversion is open: it comes first.
    fn other_quit_question(&self) -> bool {
        self.ending.quit_phone.asking.is_some() || self.ending.quit_convert.asking || self.undo_quit_asking()
    }

    /// After "Close EyeCanSee" (`jobs` under way, `now` egui's clock): `true` once EyeCanSee closes.
    /// Only the jobs that write are waited for (`Job::waited`): the others stop with EyeCanSee. A Save
    /// and a Save as… to a phone to their end, the rest `CLOSE_AT_MOST` at most.
    fn end_the_wait(&mut self, ctx: &egui::Context, now: f64, jobs: &[Job]) -> bool {
        let q = &mut self.ending.quit_jobs;
        let Some(at) = q.answered else { return false };
        let waited: Vec<Job> = jobs.iter().copied().filter(|j| j.waited()).collect();
        let to_the_end = q.to_a_phone() || jobs.contains(&Job::Write) || jobs.contains(&Job::Destroy);
        if waited.is_empty() || now - at >= CLOSE_AT_MOST && !to_the_end {
            if waited.is_empty() {
                log!("close during a job: those that write have ended, closing now");
            } else {
                log!("close during a job: {waited:?} not ended in {CLOSE_AT_MOST} s, closing all the same");
                // Its page would let the ✕ through over the editor's changes (`convert_saved`).
                if waited.contains(&Job::SaveAs) {
                    self.convert = None;
                }
            }
            self.ending.quit_jobs.answered = None;
            self.close_after_jobs(ctx);
            return true;
        }
        // Nothing else may ask for a frame until then. Past the limit it is the end of the job that
        // asks for one.
        let left = at + CLOSE_AT_MOST - now;
        if left > 0.0 {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        false
    }

    /// The same with the window not shown, no frame drawn (`window_close::hidden`), `now` the clock of
    /// this pass: what the jobs send back is read here, or EyeCanSee would close only once its window
    /// is shown again. The question about files being saved still open too: closed once they are
    /// written. `true` when a save failed, and EyeCanSee stays open to say so.
    pub(crate) fn end_the_wait_hidden(&mut self, ctx: &egui::Context, now: f64) -> bool {
        let q = &self.ending.quit_jobs;
        if q.asking && q.of_saves {
            let before = q.not_saved;
            self.receive(ctx);
            self.question_follows(ctx, &self.quit_jobs());
            return self.ending.quit_jobs.not_saved && !before;
        }
        if q.answered.is_none() {
            return false;
        }
        self.receive(ctx);
        let failed = self.ending.quit_jobs.answered.is_none();
        self.end_the_wait(ctx, now, &self.quit_jobs());
        failed
    }

    /// EyeCanSee is closing itself: its close sent, or what it waited for after "Close EyeCanSee" ended.
    /// The viewer and the grid ask for nothing more: a big photo of a phone, read again once saved,
    /// held the phone past the limit of its closing (Redmi Note 9 Pro, 25/12, `mtp/let_go.rs`).
    pub(crate) fn closing_itself(&self) -> bool {
        self.ending.quitting.is_some() || self.ending.quit_jobs.answered.is_some() && !self.quit_jobs().into_iter().any(Job::waited)
    }

    /// EyeCanSee closes itself over `jobs`, answered already: but not over a save begun since.
    fn jobs_let_go(&self, jobs: &[Job]) -> bool {
        let q = &self.ending.quit_jobs;
        q.let_go && (q.given_up || !jobs.contains(&Job::Write))
    }

    /// The ✕ would ask here about the jobs under way.
    pub(crate) fn jobs_would_ask(&self) -> bool {
        let jobs = self.quit_jobs();
        !jobs.is_empty() && !self.jobs_let_go(&jobs)
    }

    /// A Save as… (`convert_saved`) or a Save (`on_replaced`) failed: a close waiting for it after
    /// "Close EyeCanSee" is called off, as if never asked, so that the error is read and nothing
    /// (the editor's drawing) is lost; the reviewer, 19/12, point 1. With the question still open
    /// EyeCanSee does not close by itself.
    pub(crate) fn a_save_failed(&mut self) {
        self.save_not_made();
        if self.ending.quit_jobs.answered.take().is_some() {
            self.ending.quit_jobs.stuck = false;
            // The turn of the picture shown is asked about again (`drop_saves_prepared`).
            self.ending.quit_dropped_turn = false;
            log!("close during a job: a save failed, EyeCanSee stays open");
        }
    }

    /// A save came to nothing, failed or given up, one only prepared too: with the question of the ✕
    /// open, EyeCanSee does not close by itself at the end of the others.
    pub(crate) fn save_not_made(&mut self) {
        self.ending.quit_jobs.not_saved = true;
    }

    /// EyeCanSee closes, the jobs still under way stopping with it.
    fn close_after_jobs(&mut self, ctx: &egui::Context) {
        self.ending.quit_jobs.let_go = true;
        self.quit(ctx);
    }

    /// The page of the guide for the question (F1).
    pub(crate) fn quit_jobs_spot(&self) -> &'static str {
        match self.quit_jobs().first() {
            Some(Job::Write) if self.saving.iter().all(|(_, path)| path.to_ascii_lowercase().ends_with(".pdf")) => "help:pdf",
            Some(Job::Write) if self.editor.is_some() => "help:editor-save",
            job => job.map_or("help:start", |job| job.texts().2),
        }
    }

    /// The question of the ✕ during these jobs, of the first under way. Under the question of a
    /// copy, an undo or a conversion it waits for that one. "Close EyeCanSee": the export cancelled,
    /// the Save as… stopped, the print given up, and EyeCanSee closed, at once or once the export or
    /// the Save as… has ended (`close_during_jobs`). "Keep …" (the one highlighted, and Esc): nothing changes.
    /// No answer, and every file saved: closed too (`question_follows`).
    pub(crate) fn quit_jobs_window(&mut self, ctx: &egui::Context) {
        if self.other_quit_question() {
            return;
        }
        if self.ending.quit_jobs.stuck {
            return self.quit_stuck_window(ctx);
        }
        if !self.ending.quit_jobs.asking {
            return;
        }
        let jobs = self.quit_jobs();
        // Here too, not only at the next ✕ or frame: nothing else may ask for one.
        self.question_follows(ctx, &jobs);
        let Some(&job) = jobs.first() else { return };
        let (ask, no, _) = job.texts();
        let (to, n) = self.saves_told(&jobs);
        let question = (self.i18n.t("quit-convert-title"), self.i18n.t_args(ask, &[("to", to), ("n", &n.to_string())]));
        match self.quit_question(ctx, question, (self.i18n.t("quit-copy-yes"), self.i18n.t(no))) {
            Some(true) => {
                self.ending.quit_jobs.asking = false;
                self.stop_jobs_for_close();
                if jobs.iter().any(|j| j.waited()) {
                    log!("close during a job: {jobs:?}, closing at the end of those that write");
                    self.ending.quit_jobs.answered = Some(ctx.input(|i| i.time));
                    // `close_during_jobs` counts from the next frame.
                    ctx.request_repaint();
                } else {
                    log!("close during a job: {jobs:?}, closing now");
                    self.close_after_jobs(ctx);
                }
            }
            Some(false) => {
                self.ending.quit_jobs.asking = false;
                self.ending.quit_phone.confirmed = None;
                // The save of the picture shown would keep the mark of this close to its end, and what
                // was to come after it (`quit_held_back`).
                if !self.after_save.as_ref().is_some_and(|l| matches!(l.after, Some(crate::save_dialogs::After::Quit))) {
                    self.stays_open();
                }
            }
            None => {}
        }
    }

    /// What the question to close anyway says: of the original being destroyed, then of the files being
    /// saved. The original is named only for a Save: a Save as… goes over none.
    fn stuck_text(&self) -> String {
        let destroying = self.crypt.job.as_ref().filter(|job| job.phase() == Phase::Destroying);
        let destroying = destroying.map(|job| self.i18n.t_args("quit-destroy-stuck-ask", &[("name", &crate::save_dialogs::md(&job.progress.name.lock().unwrap()))]));
        let saving = self.saves_being_written() > 0 || self.ending.quit_jobs.to_a_phone();
        let saving = saving.then(|| self.i18n.t_args("quit-save-stuck-ask", &[("to", self.stuck_told())]));
        destroying.into_iter().chain(saving).collect::<Vec<_>>().join("\n\n")
    }

    /// The ✕ again while a Save, a Save as… to a phone or an original being destroyed (D492) is waited
    /// for: "Close anyway" leaves it as it is, "Keep waiting" (the one highlighted, and Esc) changes
    /// nothing. It goes by itself when the file is done.
    fn quit_stuck_window(&mut self, ctx: &egui::Context) {
        let question = (self.i18n.t("quit-convert-title"), self.stuck_text());
        let Some(yes) = self.quit_question(ctx, question, (self.i18n.t("quit-save-stuck-yes"), self.i18n.t("quit-save-stuck-no"))) else { return };
        self.ending.quit_jobs.stuck = false;
        if yes {
            log!("close during a job: closing anyway, still under way: {:?}, saves {:?}, {:?}", self.quit_jobs(), self.saving, self.ending.quit_jobs.saves);
            // Its page would let the ✕ through over the editor's changes (`convert_saved`).
            if !self.ending.quit_jobs.saves.is_empty() {
                self.convert = None;
            }
            (self.ending.quit_jobs.answered, self.ending.quit_jobs.given_up) = (None, true);
            self.close_after_jobs(ctx);
        }
    }

    /// "Close EyeCanSee": an export cancelled, as by its Cancel; a print being prepared given up,
    /// as by Esc, so that it does not reach the printer while EyeCanSee ends; a search for
    /// duplicates cancelled; a Save being prepared dropped; a Save as… stopped, its file cut short removed (`save_stop`), but to a
    /// phone, where it goes on to its end, as a Save being written does. A deletion, a restore, a
    /// download, an update's download and a print going to the printer sheet by sheet stop with
    /// EyeCanSee.
    fn stop_jobs_for_close(&mut self) {
        if let Some(p) = self.export_said.progress() {
            p.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(job) = &self.crypt.job {
            job.cancel();
        }
        self.ocr_cancel_for_close();
        for save in self.ending.quit_jobs.saves.iter().filter(|s| !s.phone) {
            save.stop.raise();
        }
        self.drop_saves_prepared();
        #[cfg(feature = "print")]
        self.give_up_print_for_close();
        if let Some(w) = &self.duplicates {
            w.cancel();
        }
    }
}

#[cfg(test)]
impl App {
    /// The Save as… page open, if any, writing `path` in the place open, made up: counted by hand,
    /// nothing written. Its stop.
    pub(crate) fn save_as_made_up(&mut self, path: &str, phone: bool) -> crate::save_stop::Stop {
        let (base, stop) = (self.base.clone(), crate::save_stop::Stop::default());
        if let Some(w) = &mut self.convert {
            w.saving = Some((base.clone(), path.into()));
        }
        self.ending.quit_jobs.saves.push(SaveAs { base, path: path.into(), phone, stop: stop.clone() });
        stop
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use eframe::egui::{Key, ViewportCommand};

    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// Close EyeCanSee, the button not highlighted, pressed: the commands of that frame and the
    /// next (`Harness::commands` holds a frame's only).
    fn close_eyecansee(h: &mut Harness) -> Vec<ViewportCommand> {
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        let mut sent = h.commands.clone();
        h.frame(Vec::new());
        sent.extend(h.commands.iter().cloned());
        sent
    }

    /// The ✕ during `what`: it asks instead of closing; Esc ("Keep …", highlighted) changes
    /// nothing, and the next ✕ asks again.
    fn asks(h: &mut Harness, what: &str, spot: &str) {
        assert!(!h.close(), "{what}: the window closed during the job");
        assert!(h.app.ending.quit_jobs.asking, "{what}: nothing asked");
        h.frame(Vec::new());
        assert_eq!(h.app.help_spot(&h.ctx), spot, "{what}: F1 on the question");
        h.key(Key::Escape);
        assert!(!h.app.ending.quit_jobs.asking && !h.commands.contains(&ViewportCommand::Close), "{what}: Esc did not keep it open");
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "{what}: the ✕ after Keep did not ask again");
    }

    /// LL4 (Piero, 16/12): the ✕ during a deletion, a trash emptied, a search for duplicates or a
    /// download of an add-on closed EyeCanSee without a word. It asks first; "Close EyeCanSee"
    /// closes at once (nothing of them is left half done: a search only reads, a download is
    /// unpacked aside and moved in whole), the search cancelled; the close then goes through.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ll4_the_x_asks_during_a_deletion_a_search_or_a_download() {
        if own_folder("quit_jobs::tests::ll4_the_x_asks_during_a_deletion_a_search_or_a_download") {
            return;
        }
        for what in ["deletion", "emptying", "duplicates", "download", "language"] {
            let mut h = Harness::new(&folder("quit-jobs-ll4", &["a.png"]));
            let dir = h.app.dir.clone();
            let (spot, job) = match what {
                "deletion" => {
                    h.app.deleting.left = 1;
                    ("help:delete", Job::Delete)
                }
                "emptying" => {
                    h.app.deleting.left = 1;
                    h.app.deleting.emptying.trash = Some(format!("{dir}.EyeCanSee-trash/"));
                    ("help:delete", Job::Empty)
                }
                "duplicates" => {
                    h.app.open_duplicates(None);
                    h.app.duplicates.as_mut().unwrap().search_forever();
                    ("help:duplicates", Job::Duplicates)
                }
                "language" => {
                    h.app.downloads.languages.push(crate::ocr_options::Flight::forever());
                    ("help:components", Job::Download)
                }
                _ => {
                    // Made up: a download that never ends, no network reached.
                    h.app.downloads.ffmpeg = Some(Arc::new(crate::component::Download::default()));
                    ("help:components", Job::Download)
                }
            };
            h.frame(Vec::new());
            assert_eq!(h.app.quit_jobs(), [job], "{what}");
            asks(&mut h, what, spot);
            h.key(Key::ArrowLeft);
            h.key(Key::Enter);
            assert!(h.commands.contains(&ViewportCommand::Close), "{what}: Close EyeCanSee did not close: {:?}", h.commands);
            if what == "duplicates" {
                assert!(h.app.duplicates.as_ref().is_some_and(crate::dup_page::Window::cancelled), "{what}: the search not cancelled");
            }
            // The close egui gives back in the next frame goes through, the job still under way.
            assert!(h.close(), "{what}: the close of Close EyeCanSee held back");
        }
    }

    /// The question during a download, of an add-on or of a language (Piero, 1/1/2027).
    #[test]
    fn a_download_stops() {
        for (lang, wanted) in [("it", "Uno scaricamento è ancora in corso.\n\nSe chiudi adesso, lo scaricamento si ferma."), ("en", "A download is still in progress.\n\nIf you close now, the download stops.")] {
            assert_eq!(crate::save_dialogs::plain(&crate::i18n::I18n::new(lang).t("quit-download-ask")), wanted);
        }
    }

    /// Audit 30/12 G30.d4: F1 on the question during a save of the editor opens the page about saving in
    /// the editor, not the one of the rotations.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn f1_during_a_save_of_the_editor() {
        if own_folder("quit_jobs::tests::f1_during_a_save_of_the_editor") {
            return;
        }
        let mut h = Harness::new(&folder("quit-jobs-editor", &["a.png"]));
        // The ✕ closes EyeCanSee from every page.
        h.app.settings.close_to_grid = false;
        let (base, path) = (h.app.base.clone(), h.app.files()[0].path.clone());
        h.app.open_editor(Some(path.clone()), crate::edit_page::Tool::Select);
        h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the picture in the editor");
        // Its save under way, made up: nothing is written.
        h.app.saving.begin(&base, path);
        asks(&mut h, "editor", "help:editor-save");
    }

    /// LL3 (Piero, 16/12): the ✕ during an Export as a 3D model closed EyeCanSee without a word,
    /// the model under way cut off. It asks first; "Close EyeCanSee" cancels it as its Cancel
    /// (the file under way removed, `model_export_job::write`) and closes once it has stopped.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ll3_the_x_asks_during_an_export() {
        if own_folder("quit_jobs::tests::ll3_the_x_asks_during_an_export") {
            return;
        }
        let mut h = Harness::new(&folder("quit-jobs-export", &["a.png"]));
        let dir = h.app.dir.clone();
        let p = h.app.export_said.start(1);
        h.frame(Vec::new());
        asks(&mut h, "export", "help:model-export");
        let sent = close_eyecansee(&mut h);
        assert!(p.cancel.load(Ordering::Relaxed), "Close EyeCanSee: the export not cancelled");
        assert!(!sent.contains(&ViewportCommand::Close), "closed before the export stopped: {sent:?}");
        assert!(!h.close() && !h.app.ending.quit_jobs.asking, "a ✕ while it stops: asked again, or closed");
        h.app.tx.send(crate::loader::Msg::Exported(Err((format!("{dir}a.stl"), crate::model_export_job::CANCELLED.into())))).unwrap();
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(h.commands.contains(&ViewportCommand::Close), "not closed when the export stopped");
        assert!(h.close(), "the close of Close EyeCanSee held back");
    }

    /// LL3 (Piero, 16/12): the ✕ during Save as… being written closed the page, and a second ✕
    /// EyeCanSee, the file cut off. It asks first, the page staying; "Close EyeCanSee" lets the
    /// file be written and closes then. A save counts from Save to its answer (`convert_saved`).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ll3_the_x_asks_during_a_save_as() {
        if own_folder("quit_jobs::tests::ll3_the_x_asks_during_a_save_as") {
            return;
        }
        let mut h = Harness::new(&folder("quit-jobs-save-as", &["a.png"]));
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a));
        h.until(|app| app.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "the picture encoded");
        let mut w = h.app.convert.take().unwrap();
        let (to, name) = h.app.convert_dest(&w);
        h.app.convert_save(&h.ctx.clone(), &mut w, &to, &name);
        assert_eq!(h.app.ending.quit_jobs.saves.len(), 1, "Save not counted");
        h.app.convert = Some(w);
        h.until(|app| app.convert.is_none(), "saved");
        assert!(h.app.ending.quit_jobs.saves.is_empty(), "the file written still counted");
        // A save held by a slow server, made up: counted by hand, the page open.
        h.app.open_convert(Some(h.app.files()[0].path.clone()));
        h.until(|app| app.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "the picture encoded again");
        let stop = made_up(&mut h, false);
        asks(&mut h, "save as", "help:save-as");
        assert!(h.app.convert.is_some(), "the ✕ closed the page too");
        let sent = close_eyecansee(&mut h);
        assert!(!sent.contains(&ViewportCommand::Close), "closed before the save stopped: {sent:?}");
        assert!(stop.raised(), "Close EyeCanSee did not stop the save");
        // Its answer, stopped: no error, and EyeCanSee closes.
        h.app.tx.send(crate::loader::Msg::Saved(h.app.base.clone(), MADE_UP.into(), Err((crate::save_stop::STOPPED, String::new())))).unwrap();
        h.frame(Vec::new());
        assert!(h.app.convert.is_none() && h.app.error.is_none(), "the save stopped said as an error: {:?}", h.app.error);
        h.frame(Vec::new());
        assert!(h.commands.contains(&ViewportCommand::Close), "not closed once the save had stopped");
        assert!(h.close(), "the close of Close EyeCanSee held back");
    }

    /// The path of `made_up`.
    const MADE_UP: &str = "made-up.png";

    /// A Save as… held by a slow place (`phone`: a phone), made up: counted by hand.
    fn made_up(h: &mut Harness, phone: bool) -> crate::save_stop::Stop {
        h.app.save_as_made_up(MADE_UP, phone)
    }

    /// Piero, 22/12 (P162): "Close EyeCanSee" during a Save as… to a slow server waited for the
    /// whole file. The app, the save and the server for real (`ftp::tests::fake`, a file it takes
    /// slowly, then one it stops answering for): closed soon, the file cut short gone from the
    /// server, the picture as it was, no error.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn close_stops_a_save_as_to_a_slow_server() {
        if own_folder("quit_jobs::tests::close_stops_a_save_as_to_a_slow_server") {
            return;
        }
        for file in ["loop/slow-up.png", "loop/mute-up.png"] {
            let (target, seen) = crate::ftp::tests::fake::start();
            let store = crate::source::Store::Ftp(crate::ftp::Server::shared(target));
            let mut h = Harness::new(&folder("quit-jobs-save-as-ftp", &["a.png"]));
            let picture = std::path::Path::new("/").join(h.app.files()[0].path.trim_start_matches('/'));
            let before = std::fs::read(&picture).unwrap();
            let (stop, data) = (crate::save_stop::Stop::default(), Arc::new(vec![7; 24 << 20]));
            assert!(h.app.save_in_place(&h.ctx.clone(), store, h.app.base.clone(), file.into(), data, stop.clone()));
            h.app.ending.quit_jobs.saves.push(SaveAs { base: h.app.base.clone(), path: file.into(), phone: false, stop });
            let at = format!("/{file}");
            h.until(|_| seen.stored.lock().unwrap().get(&at).is_some_and(|d| !d.is_empty()), "the file on its way");
            assert!(!h.close() && h.app.ending.quit_jobs.asking, "{file}: the ✕ did not ask");
            let mut closed = close_eyecansee(&mut h).contains(&ViewportCommand::Close);
            let wait = crate::test_wait::Wait::new();
            while !closed {
                wait.check(|| format!("{file}: closed after Close EyeCanSee"));
                std::thread::sleep(std::time::Duration::from_millis(20));
                h.frame(Vec::new());
                closed = h.commands.contains(&ViewportCommand::Close);
            }
            // At the end of the save, stopped: at `CLOSE_AT_MOST` it would still be under way.
            assert!(h.app.ending.quit_jobs.saves.is_empty(), "{file}: closed without the save having stopped");
            assert!(h.app.error.is_none(), "{file}: {:?}", h.app.error);
            if file.contains("slow") {
                assert!(!seen.stored.lock().unwrap().contains_key(&at), "the file cut short left on the server");
            }
            assert_eq!(std::fs::read(&picture).unwrap(), before, "{file}: the original touched");
        }
    }

    /// LL3, second pass (the reviewer, 19/12, point 1): a Save as… that failed after "Close
    /// EyeCanSee" closed EyeCanSee all the same, its error never seen. The close is called off:
    /// EyeCanSee stays, the page with its error, as if closing had never been asked.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ll3_a_save_as_that_fails_calls_the_close_off() {
        if own_folder("quit_jobs::tests::ll3_a_save_as_that_fails_calls_the_close_off") {
            return;
        }
        let mut h = Harness::new(&folder("quit-jobs-save-as-fails", &["a.png"]));
        let a = h.app.files()[0].path.clone();
        h.app.open_convert(Some(a.clone()));
        h.until(|app| app.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "the picture encoded");
        // A save under way, made up: counted by hand; its answer below, a failure, made up too.
        made_up(&mut h, false);
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ during Save as… did not ask");
        let sent = close_eyecansee(&mut h);
        assert!(!sent.contains(&ViewportCommand::Close), "closed before the file was written: {sent:?}");
        h.app.tx.send(crate::loader::Msg::Saved(h.app.base.clone(), MADE_UP.into(), Err((crate::fault::NAME_NOT_HERE, "made up".into())))).unwrap();
        for _ in 0..3 {
            h.frame(Vec::new());
            assert!(!h.commands.contains(&ViewportCommand::Close), "closed after a Save as… that failed");
        }
        assert!(h.app.convert.as_ref().is_some_and(|w| w.error_shown().is_some()), "the error not on the page");
        // The ✕ is the page's again, as before the question: it closes the page, not EyeCanSee.
        assert!(!h.close(), "the next ✕ closed EyeCanSee");
    }

    /// The reviewer, 19/12 (minor): with an export and a deletion, a search or a download, "Close
    /// EyeCanSee" waited for those too (40 s at most), though they stop with EyeCanSee. It waits
    /// for the export only.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ll_close_waits_only_for_the_jobs_that_write() {
        if own_folder("quit_jobs::tests::ll_close_waits_only_for_the_jobs_that_write") {
            return;
        }
        let mut h = Harness::new(&folder("quit-jobs-export-and-delete", &["a.png"]));
        let dir = h.app.dir.clone();
        let p = h.app.export_said.start(1);
        // A deletion under way, made up: one file left, never ending.
        h.app.deleting.left = 1;
        h.frame(Vec::new());
        assert_eq!(h.app.quit_jobs(), [Job::Export, Job::Delete]);
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ did not ask");
        let sent = close_eyecansee(&mut h);
        assert!(p.cancel.load(Ordering::Relaxed), "Close EyeCanSee: the export not cancelled");
        assert!(!sent.contains(&ViewportCommand::Close), "closed before the export stopped: {sent:?}");
        h.app.tx.send(crate::loader::Msg::Exported(Err((format!("{dir}a.stl"), crate::model_export_job::CANCELLED.into())))).unwrap();
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(h.commands.contains(&ViewportCommand::Close), "the export stopped: still waiting, for the deletion");
        assert!(h.close(), "the close of Close EyeCanSee held back");
    }

    /// Save as…, third pass (Piero, 19/12 evening: "Save as waits for the end, always", as the
    /// viewer's Save): after "Close EyeCanSee" EyeCanSee closed `CLOSE_AT_MOST` later all the same,
    /// a slow write cut off under the file's true name. To a phone it waits to the end, however
    /// long, never stopped (Piero, 22/12: elsewhere the save is stopped); a save elsewhere and an
    /// export that never stop keep the limit.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ll3_save_as_is_waited_for_past_the_limit() {
        if own_folder("quit_jobs::tests::ll3_save_as_is_waited_for_past_the_limit") {
            return;
        }
        let mut h = Harness::new(&folder("quit-jobs-save-as-slow", &["a.png"]));
        h.app.open_convert(Some(h.app.files()[0].path.clone()));
        h.until(|app| app.convert.as_ref().is_some_and(crate::convert::Window::result_ready), "the picture encoded");
        h.clock = Some(1000.0);
        let stop = made_up(&mut h, true);
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ during Save as… did not ask");
        let sent = close_eyecansee(&mut h);
        assert!(!sent.contains(&ViewportCommand::Close), "closed before the file was written: {sent:?}");
        assert!(!stop.raised(), "a save to a phone stopped");
        for late in [CLOSE_AT_MOST + 0.1, 10.0 * CLOSE_AT_MOST] {
            h.clock = Some(1000.0 + late);
            h.frame(Vec::new());
            assert!(!h.commands.contains(&ViewportCommand::Close), "closed {late} s after Close EyeCanSee, the file still being written");
        }
        h.app.ending.quit_jobs.saves.clear();
        h.frame(Vec::new());
        assert!(h.commands.contains(&ViewportCommand::Close), "not closed once the file was written");

        // To a server that no longer answers, the save told to stop: closed at the limit.
        let mut h = Harness::new(&folder("quit-jobs-save-as-mute", &["a.png"]));
        h.clock = Some(1000.0);
        made_up(&mut h, false);
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ during Save as… did not ask");
        close_eyecansee(&mut h);
        h.clock = Some(1000.0 + CLOSE_AT_MOST + 0.1);
        h.frame(Vec::new());
        assert!(h.commands.contains(&ViewportCommand::Close), "a server that never answers kept EyeCanSee open past the limit");

        // An export that never stops (a server that no longer answers): closed at the limit.
        let mut h = Harness::new(&folder("quit-jobs-export-stuck", &["a.png"]));
        let _p = h.app.export_said.start(1);
        h.clock = Some(1000.0);
        h.frame(Vec::new());
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ during the export did not ask");
        close_eyecansee(&mut h);
        h.clock = Some(1000.0 + CLOSE_AT_MOST - 1.0);
        h.frame(Vec::new());
        assert!(!h.commands.contains(&ViewportCommand::Close), "closed before the limit");
        h.clock = Some(1000.0 + CLOSE_AT_MOST + 0.1);
        h.frame(Vec::new());
        assert!(h.commands.contains(&ViewportCommand::Close), "an export that never stops kept EyeCanSee open past the limit");
    }

    /// The window drawn only when egui asks, as eframe does, nobody moving the mouse: a job stuck after
    /// "Close EyeCanSee" still lets EyeCanSee close at the limit (audit 24/12, area 9).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_limit_does_not_wait_for_the_mouse() {
        if own_folder("quit_jobs::tests::the_limit_does_not_wait_for_the_mouse") {
            return;
        }
        let mut h = Harness::new(&folder("quit-jobs-still-window", &["a.png"]));
        let mut now = 1000.0;
        h.clock = Some(now);
        made_up(&mut h, false);
        // The shortest wait asked for since it was last taken.
        let asked = Arc::new(std::sync::Mutex::new(None::<f64>));
        let to = asked.clone();
        h.ctx.set_request_repaint_callback(move |info| {
            let mut asked = to.lock().unwrap();
            let delay = info.delay.as_secs_f64();
            *asked = Some(asked.map_or(delay, |a| a.min(delay)));
        });
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ during Save as… did not ask");
        h.key(Key::ArrowLeft);
        asked.lock().unwrap().take();
        h.key(Key::Enter);
        assert!(h.app.ending.quit_jobs.answered.is_some(), "Close EyeCanSee not pressed");
        while !h.commands.contains(&ViewportCommand::Close) {
            let wait = asked.lock().unwrap().take().filter(|d| *d <= CLOSE_AT_MOST + 1.0);
            let wait = wait.unwrap_or_else(|| panic!("{:.1} s after Close EyeCanSee no other frame is asked for: open until the mouse moves", now - 1000.0));
            // A frame asked for at once comes with the next of the screen.
            now += wait.max(1.0 / 60.0);
            h.clock = Some(now);
            h.frame(Vec::new());
            assert!(now < 1000.0 + CLOSE_AT_MOST + 2.0, "still open past the limit");
        }
        assert!(now >= 1000.0 + CLOSE_AT_MOST, "closed before the limit, at {now}");
    }

    /// Third pass (Piero, 19/12 evening): the ✕ during a restore from the trash and during the
    /// download of an update of EyeCanSee closed without a word. It asks first; "Close EyeCanSee"
    /// closes at once (a restore moves each item whole, an update is downloaded under another name
    /// and put in place only once checked, `update::download`).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ll4_the_x_asks_during_a_restore_or_an_update() {
        if own_folder("quit_jobs::tests::ll4_the_x_asks_during_a_restore_or_an_update") {
            return;
        }
        for what in ["restore", "update"] {
            let mut h = Harness::new(&folder("quit-jobs-restore-update", &["a.png"]));
            let (spot, job) = if what == "restore" {
                // Restore all, made up: the next item waiting (no frame yet sends it).
                h.app.delete_restore.restore_queue.push_back(format!("{}.EyeCanSee-trash/made-up.png", h.app.dir));
                assert_eq!(h.app.quit_jobs(), [Job::Restore], "between two items of a Restore all");
                h.app.delete_restore.restore_queue.clear();
                // An item on its way, made up: its answer never comes.
                h.app.delete_restore.restore_busy = true;
                ("help:delete", Job::Restore)
            } else {
                // A download of an update asked for by the user, made up: counted as
                // `update::check` counts it.
                h.app.ending.quit_jobs.update_count(true).fetch_add(1, Ordering::Relaxed);
                ("help:updates", Job::Update)
            };
            h.frame(Vec::new());
            assert_eq!(h.app.quit_jobs(), [job], "{what}");
            asks(&mut h, what, spot);
            h.key(Key::ArrowLeft);
            h.key(Key::Enter);
            assert!(h.commands.contains(&ViewportCommand::Close), "{what}: Close EyeCanSee did not close: {:?}", h.commands);
            assert!(h.close(), "{what}: the close of Close EyeCanSee held back");
        }
    }

    /// LL4, the update (Piero, 21/12): the ✕ asked during every download of an update, the one
    /// started by itself at startup too. It asks only for one the user started (Help > Check for
    /// updates, or the red button looking again); the one of the check at startup lets the ✕ close
    /// at once, without a word.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ll4_the_x_does_not_ask_during_the_update_at_startup() {
        if own_folder("quit_jobs::tests::ll4_the_x_does_not_ask_during_the_update_at_startup") {
            return;
        }
        let mut h = Harness::new(&folder("quit-jobs-update-startup", &["a.png"]));
        // The download of the check at startup, made up: counted as `update::check` counts it.
        let at_start = h.app.ending.quit_jobs.update_count(false);
        at_start.fetch_add(1, Ordering::Relaxed);
        h.frame(Vec::new());
        assert_eq!(h.app.quit_jobs(), [], "the update downloaded by itself at startup held the ✕");
        assert!(h.close() && !h.app.ending.quit_jobs.asking, "the ✕ during the update at startup asked");

        // The same, then one asked for by the user meanwhile: that one asks.
        let mut h = Harness::new(&folder("quit-jobs-update-startup", &["a.png"]));
        h.app.ending.quit_jobs.update_count(false).fetch_add(1, Ordering::Relaxed);
        h.app.ending.quit_jobs.update_count(true).fetch_add(1, Ordering::Relaxed);
        h.frame(Vec::new());
        assert_eq!(h.app.quit_jobs(), [Job::Update], "the update asked for by the user");
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "the ✕ during the update asked for did not ask");
    }

    /// A question of a copy or of a conversion open: this one waits under it, never two at once.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ll_the_question_waits_for_a_conversions() {
        if own_folder("quit_jobs::tests::ll_the_question_waits_for_a_conversions") {
            return;
        }
        let mut h = Harness::new(&folder("quit-jobs-two", &["a.png"]));
        let dir = h.app.dir.clone();
        h.app.deleting.left = 1;
        let (w, p) = crate::batch_page::running(&dir, vec![format!("{dir}a.png")]);
        h.app.batch = Some(w);
        h.frame(Vec::new());
        assert!(!h.close(), "closed during a conversion and a deletion");
        assert!(h.app.ending.quit_convert.asking && !h.app.ending.quit_jobs.asking, "the conversion's question not alone");
        h.key(Key::Escape);
        assert!(!h.close() && h.app.ending.quit_convert.asking && !h.app.ending.quit_jobs.asking, "asked twice");
        h.key(Key::Escape);
        p.finished.store(true, Ordering::Relaxed);
        h.frame(Vec::new());
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "the conversion ended: the deletion's question did not come");
    }
}
