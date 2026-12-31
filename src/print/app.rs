//! File > Print… and Ctrl + P (#385, feature `print`): what is printed, the pages of the TIFFs
//! (`tiff_pages`) and of the PDFs (PST, feature `pdf`) counted first, then EyeCanSee's print window
//! (`choose`), the print on a thread of its own (`print::print_pages`, one for each system, whose
//! first step is the system's print window) and what is said at its end.

use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::{self, ColorImage};
use image::DynamicImage;

pub(crate) use self::stop::Stop;
use super::options::Choices;
use super::phone::PhoneGone;
use super::sheets::{Counted, Part};
use super::tiff_pages::{self, Pages};
use super::{Outcome, Picture, text};
use crate::App;
use crate::loader::Msg;
use crate::print_layout::Paper;
use crate::source::{File, Store};
use crate::transform::Turn;

/// Where the files of a print are read from: the place open when it was asked for, and its files as
/// their folders list them. Another place can open before it is printed, with other files at the
/// same paths (#197).
pub(super) struct Origin {
    base: String,
    store: Store,
    listed: Vec<Option<File>>,
}

/// A print asked for.
#[derive(Clone)]
pub(crate) struct Job {
    /// Esc while it is prepared.
    stop: Stop,
    paths: Vec<String>,
    /// `None` until `App::placed`.
    origin: Option<Arc<Origin>>,
    /// The viewer's turn, not saved, of what it shows (`page`, of a file with more); none in the
    /// grid, whose images print upright.
    turn: Turn,
    /// The frame the viewer shows of an animated image; `None`: the file's first, as in the grid.
    frame: Option<Arc<ColorImage>>,
    /// The page (from 0) the viewer shows of a TIFF with several, or of a PDF: the sheet the print
    /// window opens on (`current`).
    page: Option<usize>,
    /// The pages of the TIFFs among `paths` that have several, by their place, once found; `None`:
    /// not looked for yet.
    tiffs: Option<Vec<Option<Pages>>>,
    /// Files chosen in the grid that do not print, said at the end.
    left_out: usize,
    /// PDFs left out for want of the PDF engine, or of one that starts here, said at the end.
    no_engine: usize,
    /// The PDFs among `paths`, by their place, once read: the one open in the viewer as it is
    /// there, the others when counted (`count`); an error for one the engine cannot open.
    #[cfg(feature = "pdf")]
    pub(super) docs: Vec<Option<Result<Arc<crate::pdf::Doc>, String>>>,
    /// The layers hidden in the PDF shown in the viewer (PDF38): its pages print as they are seen.
    #[cfg(feature = "pdf")]
    pub(super) hidden: Option<Vec<u32>>,
    /// A PDF whose owner forbids printing stays out (Options > PDF, on at first).
    #[cfg(feature = "pdf")]
    respect: bool,
    /// How the images and the PDFs' pages go on their sheets.
    pub(super) choices: Choices,
    /// PDFs left out because their owners forbid printing, once counted.
    denied: usize,
    /// PDFs left out because they ask a password, once counted.
    locked: usize,
    /// PDFs left out because they have no pages, once counted (D5).
    empty: usize,
    /// From the viewer: what it shows, alone.
    viewer: bool,
    /// The sheets, in their order, once counted.
    pub(super) parts: Vec<Part>,
}

impl Job {
    /// The addresses of its files, for the error of the print (`App::say_failed`).
    fn at(&self) -> Vec<String> {
        self.origin.iter().flat_map(|o| self.paths.iter().map(|p| crate::navigation::shown(&o.base, p))).collect()
    }

    fn new(paths: Vec<String>, turn: Turn, frame: Option<Arc<ColorImage>>, left_out: usize, no_engine: usize) -> Job {
        #[cfg(feature = "pdf")]
        let docs = vec![None; paths.len()];
        #[cfg(feature = "pdf")]
        return Job { stop: Stop::default(), paths, origin: None, turn, frame, page: None, tiffs: None, left_out, no_engine, docs, hidden: None, respect: true, choices: Choices::default(), denied: 0, locked: 0, empty: 0, viewer: false, parts: Vec::new() };
        #[cfg(not(feature = "pdf"))]
        Job { stop: Stop::default(), paths, origin: None, turn, frame, page: None, tiffs: None, left_out, no_engine, choices: Choices::default(), denied: 0, locked: 0, empty: 0, viewer: false, parts: Vec::new() }
    }

    /// One of the viewer: the file it shows. Of a TIFF with more pages than `page`, shown there, the
    /// others are looked for, so that the print window offers them; of anything else nothing is.
    fn shown(path: String, turn: Turn, frame: Option<Arc<ColorImage>>, page: Option<usize>) -> Job {
        Job { page, tiffs: page.is_none().then(Vec::new), viewer: true, ..Job::new(vec![path], turn, frame, 0, 0) }
    }

    /// The pages of the TIFFs, or of a PDF, still to be counted, on a thread (`count`).
    fn to_read(&self) -> bool {
        #[cfg(feature = "pdf")]
        if self.paths.iter().zip(&self.docs).any(|(p, d)| d.is_none() && super::sheets::document(p)) {
            return true;
        }
        self.tiffs.is_none()
    }

    /// The pages found of the file at `file`, a TIFF with several.
    fn tiff(&self, file: usize) -> Option<&Pages> {
        self.tiffs.as_ref()?.get(file)?.as_ref()
    }

    /// Whether the file at `file` is a PDF.
    fn pdf(&self, file: usize) -> bool {
        self.paths.get(file).is_some_and(|p| super::sheets::document(p))
    }

    /// The sheet (from 0) the viewer shows, once counted: a page of a file with more.
    fn current(&self) -> Option<usize> {
        let page = u32::try_from(self.page?).ok()?;
        self.parts.iter().position(|p| *p == Part::Page(0, page)).filter(|_| self.parts.len() > 1)
    }

    /// The sheets of the files as counted: an image one, a TIFF and a PDF their pages.
    fn counted(mut self) -> Job {
        let counted: Vec<Counted> = (0..self.paths.len())
            .map(|i| {
                #[cfg(feature = "pdf")]
                if let Some(doc) = &self.docs[i] {
                    return super::pdf_pages::sheets(doc, self.respect);
                }
                self.tiff(i).map_or(Counted::Image, Pages::counted)
            })
            .collect();
        self.parts = super::sheets::parts(&counted);
        self.no_engine += counted.iter().filter(|c| **c == Counted::NoEngine).count();
        self.denied = counted.iter().filter(|c| **c == Counted::Denied).count();
        self.locked = counted.iter().filter(|c| **c == Counted::Locked).count();
        self.empty = counted.iter().filter(|c| **c == Counted::Empty).count();
        self
    }
}

#[derive(Default)]
pub(crate) struct State {
    /// EyeCanSee's print window, open.
    asking: Option<choose::Open>,
    /// A print under way: Ctrl + P waits for it to end.
    running: bool,
    /// Its sheets are being counted, or made after the print window: Esc gives it up (`print_esc`).
    waiting: Option<Stop>,
    /// Its sheets go to the printer one by one as they are made (Windows, after the print window):
    /// too late to give it up, the ✕ still asks (`quit_jobs`).
    sending: bool,
    /// The print with the system's window open, or past it.
    stop: Stop,
    /// The paper the system's print window chose, once known (`print_pages`), for the preview of the
    /// next print (`keep_paper`).
    paper: Arc<Mutex<Option<Paper>>>,
    /// The phone the print under way reads from, once gone.
    phone: PhoneGone,
    /// The Esc that gave up a print is still held down.
    esc_held: bool,
    /// The files left out of the print under way, the PDFs for want of the engine, and those
    /// whose owners forbid printing.
    left_out: (usize, usize, usize),
    /// The PDFs left out of it because they ask a password.
    locked: usize,
    /// The PDFs left out of it because they have no pages (D5).
    empty: usize,
    /// The addresses of its files (`Job::at`).
    at: Vec<String>,
}

impl App {
    /// Why File > Print… is off: neither the viewer nor the grid has an image (or a PDF) to print;
    /// a PDF in the viewer without the PDF engine, whose owner forbids printing, or whose password
    /// was not given, says so.
    pub(crate) fn print_off(&self) -> Option<String> {
        self.print_job().err().map(|id| self.i18n.t(if [no_engine_id(), text::DENIED, text::LOCKED].contains(&id) { id } else { text::OFF }))
    }

    /// How File > Print… fits what is chosen: `Some(false)` with files that do not print among
    /// those of the grid ("*").
    pub(crate) fn print_fit(&self) -> Option<bool> {
        self.print_job().ok().map(|job| job.left_out + job.no_engine == 0)
    }

    /// What File > Print… prints now: in the viewer the image or PDF shown, in the grid the images
    /// (and PDFs) among the files chosen; `Err` with why nothing (a Fluent id).
    fn print_job(&self) -> Result<Job, &'static str> {
        if let Some(i) = self.viewing {
            let path = self.files().get(i).map(|f| f.path.clone()).ok_or(text::OFF)?;
            if super::printable(&path) {
                // Also of a TIFF whose pages the viewer is still reading, or are too large for it.
                let page = self.page_shown(&path).or_else(|| self.has_pages(&path).then(|| self.page_last_shown(&path)));
                let frame = self.frame_shown(&path);
                return Ok(Job { choices: self.settings.print_choices(), ..Job::shown(path, self.turn, frame, page) });
            }
            return self.print_pdf_shown(path);
        }
        let chosen = super::sheets::split(&self.grid_items(None), engine_there());
        if chosen.files.is_empty() {
            return Err(if chosen.no_engine > 0 { no_engine_id() } else { text::NOTHING });
        }
        let mut job = Job::new(chosen.files, Turn::default(), None, chosen.left_out, chosen.no_engine);
        #[cfg(feature = "pdf")]
        {
            job.respect = self.settings.pdf_print_rule;
        }
        job.choices = self.settings.print_choices();
        Ok(job)
    }

    /// The PDF shown in the viewer, as it is there (PST): its pages are counted already, its
    /// layers as chosen there (PDF38).
    #[cfg(feature = "pdf")]
    fn print_pdf_shown(&self, path: String) -> Result<Job, &'static str> {
        if !super::sheets::document(&path) {
            return Err(text::OFF);
        }
        if !engine_there() {
            return Err(no_engine_id());
        }
        let error = self.viewing.and_then(|i| self.full.get(&i)).and_then(|r| r.as_ref().err());
        if error.is_some_and(|e| crate::pdf_password::locked(e)) {
            return Err(text::LOCKED);
        }
        let open = self.pdf.docs.get(&path);
        if self.settings.pdf_print_rule && open.is_some_and(|o| !o.doc.print) {
            return Err(text::DENIED);
        }
        let (doc, hidden, page) = (open.map(|o| Ok(o.doc.clone())), open.and_then(|o| o.hidden()), open.map(|o| o.shown));
        let mut job = Job { page, ..Job::shown(path, Turn::default(), None, None) };
        (job.docs[0], job.hidden, job.respect, job.choices) = (doc, hidden, self.settings.pdf_print_rule, self.settings.print_choices());
        Ok(job)
    }

    #[cfg(not(feature = "pdf"))]
    fn print_pdf_shown(&self, _path: String) -> Result<Job, &'static str> {
        Err(text::OFF)
    }

    /// File > Print… and Ctrl + P: the sheets counted, then EyeCanSee's print window.
    pub(crate) fn ask_print(&mut self, ctx: &egui::Context) {
        if self.editor.is_some() {
            self.error = Some(self.i18n.t("print-off-editor"));
            return;
        }
        if self.print.running || self.print.asking.is_some() {
            log!("print: one under way already");
            self.status.status_note = Some(self.i18n.t("print-under-way"));
            self.status.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
            return;
        }
        match self.print_job().map(|job| self.placed(job)) {
            Ok(job) if job.to_read() => self.count_pages(ctx, job),
            Ok(job) => self.print_counted(ctx, job.counted()),
            Err(id) => {
                self.status.status_note = Some(self.i18n.t(id));
                self.status.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
            }
        }
    }

    /// `job` with where its files are read from: the place open now, if it has none yet.
    fn placed(&self, mut job: Job) -> Job {
        if let (None, Some(loader)) = (&job.origin, &self.loader) {
            let listed = job.paths.iter().map(|p| self.listed(p)).collect();
            job.origin = Some(Arc::new(Origin { base: self.base.clone(), store: loader.store(), listed }));
        }
        job
    }

    /// The files of `job` with pages read and their pages counted on a thread of their own, before
    /// the print window, which offers them; then `on_print_counted`. Ctrl + P waits for it.
    fn count_pages(&mut self, ctx: &egui::Context, job: Job) {
        let Some(origin) = job.origin.clone() else { return };
        #[cfg(test)]
        stop_tests::COUNTS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        (self.print.running, self.print.waiting) = (true, Some(job.stop.clone()));
        // A PDF of a phone or a server is copied first: said until the print window, where
        // nothing was seen and Ctrl + P did nothing (Piero, 9/12).
        self.status.status_note = Some(self.i18n.t("status-print-counting"));
        self.status.note_until = None;
        let (tx, ctx, rt, stop) = (self.tx.clone(), ctx.clone(), self.rt.handle().clone(), job.stop.clone());
        self.rt.spawn_blocking(move || {
            let msg = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| count(&rt, &origin.store, job, &origin.listed))) {
                Ok(job) => Msg::PrintCounted(Box::new(job)),
                // A fault while counted ends the print, said; given up, nothing more.
                Err(payload) if stop.go() => Msg::Printed(fault(&*payload)),
                Err(_) => return,
            };
            let _ = tx.send(msg);
            ctx.request_repaint();
        });
    }

    /// The pages of the files counted (`count_pages`).
    pub(crate) fn on_print_counted(&mut self, ctx: &egui::Context, job: Job) {
        #[cfg(test)]
        stop_tests::COUNTED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if job.stop.stopped() {
            return;
        }
        (self.print.running, self.print.waiting) = (false, None);
        if self.status.status_note.as_deref() == Some(self.i18n.t("status-print-counting").as_str()) {
            self.status.status_note = None;
        }
        self.print_counted(ctx, job.counted());
    }

    /// EyeCanSee's print window (`open_print`); with only PDFs whose owners forbid
    /// printing, that ask a password, that the engine does not start for or without pages (D5: the
    /// system's opened on Linux and printed nothing, nothing said), no print window, said.
    fn print_counted(&mut self, ctx: &egui::Context, job: Job) {
        if job.parts.is_empty() && job.denied + job.locked + job.no_engine + job.empty > 0 {
            let note = match job.no_engine {
                // In the viewer not "open it in the viewer".
                0 if job.viewer && job.locked > 0 => Some(self.i18n.t(text::LOCKED)),
                0 if job.paths.len() == 1 && job.empty == 1 => Some(self.i18n.t(text::EMPTY)),
                0 => self.left_out_said(job.denied, job.empty),
                _ => Some(self.i18n.t(no_engine_id())),
            };
            if note.is_some() {
                self.status.status_note = note;
                self.status.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
            }
            if !job.viewer && let Some(said) = self.not_printed(0, job.locked, false) {
                self.say_failed(&job.at(), said);
            }
            return;
        }
        self.open_print(ctx, job);
    }

    /// The print window of the system and the print, on a thread of their own: each image read,
    /// or page of a PDF drawn, once its sheet is chosen, one at a time; the outcome comes as
    /// `Msg::Printed`.
    fn start_print(&mut self, ctx: &egui::Context, job: Job) {
        let Some(origin) = job.origin.clone() else { return };
        log!("print: {} files, {} sheets, {} left out, {} PDFs without the engine", job.paths.len(), job.parts.len(), job.left_out, job.no_engine);
        (self.print.running, self.print.stop) = (true, job.stop.clone());
        self.keep_left_out(&job);
        let (paper, phone) = (self.print.paper.clone(), PhoneGone::default());
        self.print.phone = phone.clone();
        let (tx, ctx, rt, stop) = (self.tx.clone(), ctx.clone(), self.rt.handle().clone(), job.stop.clone());
        self.rt.spawn_blocking(move || {
            let name = super::doc_name(&job.paths);
            let said = |n: usize| {
                let _ = tx.send(Msg::PrintPreparing(n));
                ctx.request_repaint();
            };
            let seen = |p: Paper| *paper.lock().unwrap_or_else(PoisonError::into_inner) = Some(p);
            let mut open = None;
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                #[cfg(test)]
                fault_tests::fault(&job.paths, fault_tests::PRINTING);
                super::print_pages(&name, job.parts.len(), said, seen, |i| read_sheet(&rt, &origin.store, &job, &origin.listed, i, (&mut open, &phone)), &job.stop)
            }))
            .unwrap_or_else(|payload| fault(&*payload));
            log!("print: {outcome:?}");
            // Given up, it was said at once, and another one can be under way.
            if stop.go() {
                let _ = tx.send(Msg::Printed(outcome));
                ctx.request_repaint();
            }
        });
    }

    /// The paper of the print just ended, if the system's print window chose one, kept in the
    /// settings for the preview of the next print.
    fn keep_paper(&mut self) {
        let seen = self.print.paper.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(paper) = seen.filter(|p| *p != self.settings.print_paper) {
            self.settings.print_paper = paper;
            self.settings.save();
        }
    }

    /// What `job` leaves out, said when its print ends.
    fn keep_left_out(&mut self, job: &Job) {
        self.print.left_out = (job.left_out, job.no_engine, job.denied);
        (self.print.locked, self.print.empty, self.print.at) = (job.locked, job.empty, job.at());
    }

    /// What the status bar says of the PDFs left out because their owners forbid printing them
    /// and of those without pages, each in its sentence; `None` with none.
    fn left_out_said(&self, denied: usize, empty: usize) -> Option<String> {
        let said: Vec<String> = [(text::SKIPPED_DENIED, denied), (text::SKIPPED_EMPTY, empty)].iter().filter(|s| s.1 > 0).map(|(id, n)| self.i18n.t_args(id, &[("n", &n.to_string())])).collect();
        (!said.is_empty()).then(|| said.join(" "))
    }

    /// The window closed and the pages being made: said until the print ends, or Esc. Not Esc on
    /// Windows, where each sheet goes to the printer as soon as it is made.
    pub(crate) fn on_print_preparing(&mut self, n: usize) {
        self.print_pages_made(n, cfg!(windows));
    }

    /// `on_print_preparing`, the sheets going to the printer one by one (`sheet_by_sheet`, Windows)
    /// or handed over at the end (Linux).
    pub(crate) fn print_pages_made(&mut self, n: usize, sheet_by_sheet: bool) {
        self.print.waiting = (!sheet_by_sheet).then(|| self.print.stop.clone());
        self.print.sending = sheet_by_sheet;
        self.status.status_note = Some(self.i18n.t_args("status-preparing-print", &[("n", &n.to_string())]));
        self.status.note_until = None;
    }

    /// What the error bar says of the sheets not read, of the PDFs that ask a password and of
    /// those that the engine does not start for (`no_engine_id`), a line each; `None` with none.
    fn not_printed(&self, unreadable: usize, locked: usize, not_started: bool) -> Option<String> {
        let said = [(text::UNREADABLE, unreadable), (text::SKIPPED_LOCKED, locked), (no_engine_id(), usize::from(not_started))];
        let lines: Vec<String> = said.iter().filter(|s| s.1 > 0).map(|(id, n)| self.i18n.t_args(id, &[("n", &n.to_string())])).collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// The print ended: how many pages went, the files left out, the images not read; an error
    /// in the error bar, with why the home folder opened when the place of the files went
    /// (`say_failed`; a phone unplugged, Piero, 27/12).
    pub(crate) fn on_printed(&mut self, ctx: &egui::Context, outcome: Outcome) {
        (self.print.running, self.print.waiting, self.print.sending) = (false, None, false);
        self.keep_paper();
        let (left_out, no_engine, denied) = std::mem::take(&mut self.print.left_out);
        let (locked, empty) = (std::mem::take(&mut self.print.locked), std::mem::take(&mut self.print.empty));
        let (phone, at) = (std::mem::take(&mut self.print.phone).why(), std::mem::take(&mut self.print.at));
        let n = |v: usize| v.to_string();
        let mut note = Vec::new();
        let error = match outcome {
            Outcome::Cancelled => None,
            Outcome::NoPortal => Some(self.i18n.t("print-no-portal")),
            Outcome::NoPrinter => Some(self.i18n.t("print-no-printer")),
            // Never English in the sentence: in brackets under it (audit 15/12, E.2).
            Outcome::Failed(detail) => Some(self.i18n.told_plainly_under("print-failed", &detail, "print-failed-other")),
            Outcome::Printed { pages, unreadable } => {
                if pages > 0 {
                    note.push(self.i18n.t_args("status-printed", &[("n", &n(pages))]));
                } else if unreadable == 0 {
                    // The pages written in the system's print window are past the last sheet.
                    note.push(self.i18n.t("print-none-in-range"));
                }
                if left_out > 0 {
                    note.push(self.i18n.t_args(text::SKIPPED, &[("n", &n(left_out))]));
                }
                let not_started = no_engine > 0 && no_engine_id() != text::NO_ENGINE;
                if no_engine > 0 && !not_started {
                    note.push(self.i18n.t_args("print-skipped-no-engine", &[("n", &n(no_engine))]));
                }
                note.extend(self.left_out_said(denied, empty));
                let mut said = self.not_printed(unreadable, locked, not_started);
                // The phone gone first: it is why.
                if let (Some(said), Some(id)) = (&mut said, phone.filter(|_| unreadable > 0)) {
                    *said = format!("{}\n{said}", self.i18n.error(id, ""));
                }
                said
            }
        };
        // None: the error already in the bar stays.
        if let Some(error) = error {
            self.say_failed(&at, error);
        }
        self.status.status_note = (!note.is_empty()).then(|| note.join(" "));
        self.status.note_until = self.status.status_note.is_some().then(|| ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
    }
}

/// The PDF engine is there to draw the PDFs' pages: not without the feature `pdf`, where PDFs do
/// not print.
fn engine_there() -> bool {
    #[cfg(feature = "pdf")]
    return crate::pdf::ready().is_ok();
    #[cfg(not(feature = "pdf"))]
    false
}

/// Why the PDFs do not print without `engine_there`: the engine missing, or not starting here.
fn no_engine_id() -> &'static str {
    #[cfg(feature = "pdf")]
    if crate::pdf_engine::known_unsafe() {
        return text::UNSAFE;
    }
    text::NO_ENGINE
}

/// A fault (a panic) in the work of a print, while its sheets are counted or made, as its
/// outcome: the print ends with an error. Without it, Ctrl + P did nothing until the app was
/// closed, and on Windows "Preparing N pages…" stayed (audit 15/12, E.3).
fn fault(payload: &(dyn std::any::Any + Send)) -> Outcome {
    Outcome::Failed(format!("a fault in the print: {}", crate::edit_page::fault_text(payload)))
}

/// The pages of the files of `job` counted (`listed`: as their folders list them): the TIFFs with
/// several, and the PDFs not yet read, with the engine: a copy of a phone's or a server's is kept
/// until the print ends. Given up (`Stop`), or with their phone gone (`PhoneGone`), no other file is
/// read. On a thread of its own, blocking.
fn count(rt: &tokio::runtime::Handle, store: &Store, mut job: Job, listed: &[Option<File>]) -> Job {
    #[cfg(test)]
    drop(stop_tests::HOLD.lock());
    #[cfg(test)]
    fault_tests::fault(&job.paths, fault_tests::COUNTING);
    let phone = PhoneGone::default();
    if job.tiffs.is_none() {
        job.tiffs = Some(tiff_pages::find(rt, store, &job.paths, listed, &job.stop, &phone));
    }
    #[cfg(feature = "pdf")]
    for (i, path) in job.paths.iter().enumerate() {
        if job.stop.stopped() || job.docs[i].is_some() || !super::sheets::document(path) {
            continue;
        }
        let doc = if phone.stopped() {
            Err(String::new())
        } else {
            crate::loader::pdf_on_disk(rt, store, path, listed.get(i).and_then(Option::as_ref), |e| rt.block_on(phone.failed(store, e))).and_then(super::pdf_pages::counted)
        };
        // Of a phone gone, whatever the error was: its sheet says it (`PhoneGone::not_counted`).
        let doc = doc.map_err(|e| phone.why().map_or(e, |id| format!("{id}\u{1}")));
        if let Err(e) = &doc {
            log!("print: {path} not counted: {e}");
        }
        job.docs[i] = Some(doc);
    }
    job
}

/// `read_sheet` of a sheet on its own: the phone is asked for it whatever happened to the one before.
pub(super) fn sheet(rt: &tokio::runtime::Handle, store: &Store, job: &Job, listed: &[Option<File>], i: usize, open: &mut tiff_pages::Open) -> Option<Picture> {
    read_sheet(rt, store, job, listed, i, (open, &PhoneGone::default()))
}

/// Sheet `i` of `job` as it is to be printed: an image or a page of a TIFF read, a page of a PDF
/// drawn; `None` when it cannot be. `open`: the TIFF of the sheet before, read once for all its
/// pages; `phone`: whether the phone of the files went away at one of the sheets before. On the
/// print's thread.
fn read_sheet(rt: &tokio::runtime::Handle, store: &Store, job: &Job, listed: &[Option<File>], i: usize, (open, phone): (&mut tiff_pages::Open, &PhoneGone)) -> Option<Picture> {
    let part = *job.parts.get(i)?;
    if let Part::Page(f, page) = part
        && let Some(pages) = job.tiff(f)
    {
        let picture = tiff_pages::page(rt, store, (job.paths.get(f)?, listed.get(f).and_then(Option::as_ref)), pages, (f, page), job.choices.layout(false), (open, phone))?;
        // The viewer's turn is of the page it shows.
        return Some(if job.page == Some(page as usize) { turned(picture, job.turn) } else { picture });
    }
    *open = None;
    match part {
        Part::Image(f) => picture(rt, store, job, listed.get(f).and_then(Option::as_ref), f, phone),
        #[cfg(feature = "pdf")]
        Part::Page(f, page) => match job.docs.get(f)? {
            Some(Ok(doc)) => super::pdf_pages::page(doc, page, job.hidden.as_deref(), job.choices.layout(true)),
            _ => None,
        },
        #[cfg(not(feature = "pdf"))]
        Part::Page(..) => None,
        Part::Unreadable(f) => {
            log!("print: {} cannot be read", job.paths.get(f)?);
            #[cfg(feature = "pdf")]
            if let Some(Some(Err(e))) = job.docs.get(f) {
                phone.not_counted(e);
            }
            None
        }
    }
}

/// Image `i` of `job` as it is to be printed: read through `store` (`listed`: as its folder's
/// listing gives it), upright, turned as the viewer shows it; the frame shown in the viewer in
/// place of the file's first, or the page shown of a TIFF, from the file. `None` when it cannot be read, or is too large for the
/// memory. On the print's thread.
fn picture(rt: &tokio::runtime::Handle, store: &Store, job: &Job, listed: Option<&File>, i: usize, phone: &PhoneGone) -> Option<Picture> {
    let path = job.paths.get(i)?;
    let mut bytes = phone.read(rt, store, path, listed)?;
    if let Some(page) = job.page {
        let shown = crate::tiff_file::pages(&mut std::io::Cursor::new(&bytes)).map_err(|e| format!("{e:?}")).and_then(|p| p.list.get(page).map(|p| p.at).ok_or_else(|| "no such page".into()));
        return match shown.and_then(|at| tiff_pages::picture(&mut bytes, at, job.choices.layout(false))) {
            Ok(picture) => Some(turned(picture, job.turn)),
            Err(e) => {
                log!("print: {path}, page {page}: {e}");
                None
            }
        };
    }
    let image = match &job.frame {
        Some(frame) => DynamicImage::ImageRgba8(crate::frames::unmultiplied(frame)),
        None => match crate::decode::decode_full(&bytes, path) {
            Ok(image) => image,
            Err(e) => {
                log!("print: {path} not decoded: {e}");
                return None;
            }
        },
    };
    let original = crate::encode::Original::with_meta_of(image, &bytes, path).turned(job.turn);
    let density = original.density();
    let mut image = original.image;
    job.turn.apply(&mut image);
    Some(Picture { pixels: image.into_rgba8(), density, layout: job.choices.layout(false) })
}

/// `picture` turned by `turn`, as the viewer shows it.
fn turned(picture: Picture, turn: Turn) -> Picture {
    let mut image = DynamicImage::ImageRgba8(picture.pixels);
    turn.apply(&mut image);
    let density = if turn.sideways() { picture.density.map(|d| d.swapped()) } else { picture.density };
    Picture { pixels: image.into_rgba8(), density, ..picture }
}

mod choose;
mod stop;

#[cfg(test)]
mod choose_tests;
#[cfg(all(test, feature = "pdf"))]
mod empty_tests;
#[cfg(test)]
mod fault_tests;
#[cfg(all(test, feature = "pdf"))]
mod locked_tests;
#[cfg(test)]
mod phone_tests;
#[cfg(test)]
mod stop_tests;
#[cfg(test)]
mod tiff_tests;

#[cfg(test)]
pub(crate) mod tests {
    /// The PDFs (`b.pdf` shown in the viewer, then those of the grid) where the engine is known not
    /// to start for want of protection (S8.4): `why` each time, also once an image chosen with them
    /// is printed, and when a print finds it out while it counts their pages.
    #[cfg(feature = "pdf")]
    pub(crate) fn prints_say_why(h: &mut crate::audit_family_1::Harness, why: &str) {
        use super::super::sheets::Counted;
        assert_eq!(h.app.print_off().as_deref(), Some(why), "Print… in the viewer");
        h.app.close_viewer();
        h.frame(Vec::new());
        h.app.select_all();
        let job = h.app.print_job().unwrap();
        assert_eq!((job.paths.len(), job.no_engine), (1, 3), "the image alone");
        h.app.print.left_out = (job.left_out, job.no_engine, 0);
        let ctx = h.ctx.clone();
        h.app.on_printed(&ctx, crate::print::Outcome::Printed { pages: 1, unreadable: 0 });
        assert_eq!(h.app.error.take().as_deref(), Some(why), "after the image");
        h.app.marked = h.app.files().iter().map(|f| f.path.clone()).filter(|p| p.ends_with(".pdf")).collect();
        assert_eq!(h.app.print_off().as_deref(), Some(why), "Print… in the grid");
        // Found out while counting: the PDF is not a sheet that cannot be read.
        let mut job = super::Job::new(vec!["x/b.pdf".into()], Default::default(), None, 0, 0);
        job.docs[0] = Some(Err(crate::pdf::ready().unwrap_err()));
        assert_eq!(crate::print::pdf_pages::sheets(job.docs[0].as_ref().unwrap(), true), Counted::NoEngine);
        h.app.status.status_note = None;
        h.app.print_counted(&ctx, job.counted());
        assert_eq!(h.app.status.status_note.as_deref(), Some(why), "while counting");
        assert!(!h.app.print.running, "a print started");
        // With a PDF that asks a password in the same print: both said, each with its words, with
        // an image that prints and without.
        let locked = h.app.i18n.t_args(super::text::SKIPPED_LOCKED, &[("n", "1")]);
        for image in [false, true] {
            let paths = ["x/b.pdf", "x/l.pdf", "x/a.png"][..2 + usize::from(image)].iter().map(|p| p.to_string()).collect();
            let mut job = super::Job::new(paths, Default::default(), None, 0, 0);
            job.docs[0] = Some(Err(crate::pdf::ready().unwrap_err()));
            job.docs[1] = Some(Err(crate::pdf_password::LOCKED.to_string()));
            let job = job.counted();
            assert_eq!((job.parts.len(), job.no_engine, job.locked), (usize::from(image), 1, 1));
            (h.app.status.status_note, h.app.error) = (None, None);
            if image {
                h.app.keep_left_out(&job);
                h.app.on_printed(&ctx, crate::print::Outcome::Printed { pages: 1, unreadable: 0 });
                assert_eq!(h.app.error.take(), Some(format!("{locked}\n{why}")), "both, after the image");
            } else {
                h.app.print_counted(&ctx, job);
                assert_eq!((h.app.status.status_note.as_deref(), h.app.error.take()), (Some(why), Some(locked.clone())), "both, no sheet");
                assert!(!h.app.print.running && h.app.print.asking.is_none(), "a print started");
            }
        }
    }

    /// PST in the whole app, with the stand-in for the PDF engine: the PDF shown in the viewer
    /// prints its pages, counted already (its `Doc` taken from the viewer, nothing read again);
    /// in the grid the images and the PDFs chosen print, a video is left out, and the PDF is read
    /// and counted on the print's thread: an image, the PDF's three pages, an image, its broken
    /// page not drawn. A PDF the engine cannot open is one sheet not read.
    #[cfg(feature = "pdf")]
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_pdf_prints_its_pages_from_the_viewer_and_the_grid() {
        use super::super::sheets::Part;
        use crate::settings::PrintScaling;
        use crate::audit_family_1::{Harness, folder, own_folder_with};
        use crate::pdf::fake;
        if own_folder_with("print::app::tests::a_pdf_prints_its_pages_from_the_viewer_and_the_grid", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("print-pst", &["a.png", "c.png", "d.mp4"]);
        std::fs::write(dir.join("b.pdf"), fake::with_layers(fake::file(3, Some(2)), false)).unwrap();
        std::fs::write(dir.join("e.pdf"), b"not a PDF").unwrap();
        let mut h = Harness::new(&dir);
        h.app.activate(1);
        h.until(|a| a.pdf.docs.contains_key(&a.files()[1].path), "the PDF shown");
        assert_eq!(h.app.print_off(), None, "Print… off on a PDF");
        let job = h.app.print_job().unwrap();
        assert!(!job.to_read(), "the PDF of the viewer read again");
        assert_eq!(job.page, Some(0), "the page shown");
        assert_eq!(job.hidden, None, "the layers as the file has them");
        let job = job.counted();
        assert_eq!(job.parts, [Part::Page(0, 0), Part::Page(0, 1), Part::Page(0, 2)]);
        assert_eq!(crate::print::doc_name(&job.paths), "b.pdf");
        // A layer hidden in the viewer (PDF38) stays hidden on paper: the stand-in's green less.
        let b = h.app.files()[1].path.clone();
        h.until(|a| matches!(a.pdf.docs[&b].layers, Some(crate::pdf_layers::Known::Some(_))), "the layers read");
        if let Some(crate::pdf_layers::Known::Some(l)) = &mut h.app.pdf.docs.get_mut(&b).unwrap().layers {
            l.set(0, false);
        }
        let job = h.app.print_job().unwrap().counted();
        assert_eq!(job.hidden, Some(vec![0, 1, 2]));
        let (store, rt) = (h.app.loader.as_ref().unwrap().store(), h.app.rt.handle().clone());
        let first = super::sheet(&rt, &store, &job, &[None], 0, &mut None).unwrap();
        assert_eq!(first.pixels.get_pixel(0, 0).0[1], 70, "the hidden layers printed");
        // The scaling: the true size at first, then as last chosen.
        assert_eq!(first.layout.scaling, PrintScaling::None);
        h.app.settings.pdf_print_scaling = PrintScaling::Fit;
        let job = h.app.print_job().unwrap().counted();
        assert_eq!(super::sheet(&rt, &store, &job, &[None], 0, &mut None).unwrap().layout.scaling, PrintScaling::Fit);

        h.app.close_viewer();
        h.frame(Vec::new());
        h.app.select_all();
        assert_eq!(h.app.print_fit(), Some(false), "the video not said with \"*\"");
        let job = h.app.print_job().unwrap();
        assert_eq!((job.paths.len(), job.left_out, job.no_engine, job.hidden.as_ref()), (4, 1, 0, None), "the grid's PDFs as the files are");
        assert!(job.to_read());
        let store = h.app.loader.as_ref().unwrap().store();
        let listed: Vec<_> = job.paths.iter().map(|p| h.app.listed(p)).collect();
        let rt = h.app.rt.handle().clone();
        let job = std::thread::spawn(move || super::count(&rt, &store, job, &listed).counted()).join().unwrap();
        assert_eq!(job.parts, [Part::Image(0), Part::Page(1, 0), Part::Page(1, 1), Part::Page(1, 2), Part::Image(2), Part::Unreadable(3)]);
        let store = h.app.loader.as_ref().unwrap().store();
        let rt = h.app.rt.handle().clone();
        let sheet = |i: usize| super::sheet(&rt, &store, &job, &[None, None, None, None], i, &mut None);
        let drawn: Vec<bool> = (0..job.parts.len()).map(|i| sheet(i).is_some()).collect();
        assert_eq!(drawn, [true, true, true, false, true, false], "the broken page and the file not read");
        assert_eq!(sheet(1).unwrap().pixels.get_pixel(0, 0).0, fake::colour(0));
        // The PDF's pages as last chosen for PDFs; the images as always.
        assert_eq!((sheet(0).unwrap().layout.scaling, sheet(1).unwrap().layout.scaling), (PrintScaling::Shrink, PrintScaling::Fit));
    }

    /// While the pages of the PDFs chosen are counted (a PDF of a phone or a server is copied
    /// first) the bar at the bottom says "Preparing to print…", until EyeCanSee's print window; a
    /// second Ctrl + P meanwhile starts no second print (Piero, 9/12).
    #[cfg(feature = "pdf")]
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn preparing_to_print_while_the_pages_are_counted() {
        use crate::audit_family_1::{Harness, folder, own_folder_with};
        use crate::pdf::fake;
        if own_folder_with("print::app::tests::preparing_to_print_while_the_pages_are_counted", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("print-counting", &["a.png"]);
        std::fs::write(dir.join("b.pdf"), fake::file(25, None)).unwrap();
        let mut h = Harness::new(&dir);
        h.app.marked = h.app.files().iter().map(|f| f.path.clone()).filter(|p| p.ends_with(".pdf")).collect();
        let (ctx, preparing) = (h.ctx.clone(), h.app.i18n.t("status-print-counting"));
        h.app.ask_print(&ctx);
        assert!(h.app.print.running);
        assert_eq!(h.app.status.status_note.as_ref(), Some(&preparing), "said while the pages are counted");
        assert_eq!(h.app.status.note_until, None, "until the pages are counted");
        // Ctrl + P again meanwhile.
        h.app.ask_print(&ctx);
        let under_way = h.app.i18n.t("print-under-way");
        assert_eq!(h.app.status.status_note.take().as_ref(), Some(&under_way), "why nothing happens");
        assert!(h.app.status.note_until.is_some(), "for a while");
        h.until(|a| a.print.asking.is_some(), "the pages counted");
        assert!(!h.app.print.running);
        // And with the print window open.
        h.app.ask_print(&ctx);
        assert_eq!(h.app.status.status_note.take(), Some(under_way));
        assert_ne!(h.app.status.status_note.as_ref(), Some(&preparing), "no more once counted");
        assert_eq!(h.app.print.asking.as_ref().map(|o| o.job.parts.len()), Some(25));
        h.app.print.asking = None;
        // A second count would bring its window back.
        super::stop_tests::settle(&mut h);
        assert_eq!(super::stop_tests::COUNTS.load(std::sync::atomic::Ordering::SeqCst), 1, "the pages counted twice");
        assert!(h.app.print.asking.is_none(), "a second print started");
    }

    /// A PDF whose owner forbids printing (PST): in the viewer Print… is off with why, and Ctrl + P
    /// says it; from the grid it stays out and is said, and with only such PDFs no print window.
    /// With the rule off (Options > PDF) it prints.
    #[cfg(feature = "pdf")]
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_pdf_that_forbids_printing() {
        use super::super::sheets::Part;
        use crate::audit_family_1::{Harness, folder, own_folder_with};
        use crate::pdf::fake;
        if own_folder_with("print::app::tests::a_pdf_that_forbids_printing", &[(fake::VAR, std::ffi::OsStr::new("1"))]) {
            return;
        }
        let dir = folder("print-pst-denied", &["a.png"]);
        for name in ["b.pdf", "c.pdf"] {
            std::fs::write(dir.join(name), fake::no_print(fake::file(2, None))).unwrap();
        }
        let mut h = Harness::new(&dir);
        h.app.activate(1);
        h.until(|a| a.pdf.docs.contains_key(&a.files()[1].path), "the PDF shown");
        let denied = h.app.i18n.t(super::text::DENIED);
        assert!(denied.ends_with("> PDF."), "{denied}");
        assert_eq!(h.app.print_off(), Some(denied.clone()));
        let ctx = h.ctx.clone();
        h.app.ask_print(&ctx);
        assert_eq!(h.app.status.status_note, Some(denied), "Ctrl + P says why");
        h.app.settings.pdf_print_rule = false;
        assert_eq!(h.app.print_off(), None, "printed with the rule off");
        assert_eq!(h.app.print_job().unwrap().counted().parts.len(), 2);
        h.app.settings.pdf_print_rule = true;

        h.app.close_viewer();
        h.frame(Vec::new());
        h.app.select_all();
        let count = |h: &Harness| {
            let job = h.app.print_job().unwrap();
            let (store, rt) = (h.app.loader.as_ref().unwrap().store(), h.app.rt.handle().clone());
            let listed: Vec<_> = job.paths.iter().map(|p| h.app.listed(p)).collect();
            std::thread::spawn(move || super::count(&rt, &store, job, &listed).counted()).join().unwrap()
        };
        let job = count(&h);
        assert_eq!((job.parts.as_slice(), job.denied), ([Part::Image(0)].as_slice(), 2));
        h.app.marked = h.app.files().iter().map(|f| f.path.clone()).filter(|p| p.ends_with(".pdf")).collect();
        let job = count(&h);
        assert_eq!((job.parts.len(), job.denied), (0, 2));
        h.app.status.status_note = None;
        h.app.print_counted(&ctx, job);
        assert!(h.app.print.asking.is_none() && !h.app.print.running, "no print window");
        assert_eq!(h.app.status.status_note, Some(h.app.i18n.t_args(super::text::SKIPPED_DENIED, &[("n", "2")])));
        h.app.settings.pdf_print_rule = false;
        assert_eq!(count(&h).parts.len(), 4, "printed with the rule off");
    }

    /// Without the PDF engine (PST): on a PDF in the viewer Print… is off with the viewer's own
    /// words; in the grid the PDFs are left out, apart from the other files ("*"), and with only
    /// PDFs chosen nothing prints and the engine is said.
    #[cfg(feature = "pdf")]
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn without_the_engine_the_pdfs_stay_out() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use crate::pdf::fake;
        if own_folder("print::app::tests::without_the_engine_the_pdfs_stay_out") {
            return;
        }
        let dir = folder("print-pst-no-engine", &["a.png"]);
        for name in ["b.pdf", "c.pdf"] {
            std::fs::write(dir.join(name), fake::file(2, None)).unwrap();
        }
        let mut h = Harness::new(&dir);
        assert!(crate::pdf::ready().is_err(), "a PDF engine in the test");
        h.app.activate(1);
        h.frame(Vec::new());
        assert_eq!(h.app.viewing, Some(1));
        assert_eq!(h.app.print_off(), Some(h.app.i18n.t(super::text::NO_ENGINE)));
        assert_eq!(h.app.print_job().err(), Some(super::text::NO_ENGINE));

        h.app.close_viewer();
        h.frame(Vec::new());
        h.app.select_all();
        let job = h.app.print_job().unwrap();
        assert_eq!((job.paths.len(), job.left_out, job.no_engine), (1, 0, 2));
        assert_eq!(h.app.print_fit(), Some(false), "the PDFs left out not said with \"*\"");
        h.app.marked = h.app.files().iter().map(|f| f.path.clone()).filter(|p| p.ends_with(".pdf")).collect();
        assert_eq!(h.app.print_job().err(), Some(super::text::NO_ENGINE));
        assert_eq!(h.app.print_off(), Some(h.app.i18n.t(super::text::NO_ENGINE)));
    }

    /// PS4: an image prints as last chosen for images, whatever the PDFs' choice; the paper of the
    /// system's print window is kept, in the file too, for the preview of the next print, also when
    /// the print then ended badly, and a print cancelled in that window leaves the one before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_last_choices_and_the_last_paper() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use crate::print::Outcome;
        use crate::print_layout::{Layout, Paper, Position};
        use crate::settings::{PrintScaling, Settings};
        if own_folder("print::app::tests::the_last_choices_and_the_last_paper") {
            return;
        }
        let dir = folder("print-ps4-last", &["a.png"]);
        let mut h = Harness::new(&dir);
        h.app.select_all();
        let (store, rt) = (h.app.loader.as_ref().unwrap().store(), h.app.rt.handle().clone());
        let layout = |h: &Harness| {
            let job = super::Job { tiffs: Some(Vec::new()), ..h.app.print_job().unwrap() }.counted();
            super::sheet(&rt, &store, &job, &[None], 0, &mut None).unwrap().layout
        };
        assert_eq!(layout(&h), Layout::plain(PrintScaling::Shrink), "as before the window");
        h.app.settings.pdf_print_scaling = PrintScaling::Fit;
        assert_eq!(layout(&h), Layout::plain(PrintScaling::Shrink), "the choice for PDFs");
        (h.app.settings.print_scaling, h.app.settings.print_position) = (PrintScaling::Fill, Position::Top);
        for viewer in [false, true] {
            if viewer {
                h.app.activate(0);
            }
            assert_eq!(layout(&h), Layout { position: Position::Top, ..Layout::plain(PrintScaling::Fill) }, "viewer: {viewer}");
        }

        let ctx = h.ctx.clone();
        let small = Paper { width: 100.0, height: 150.0, margins: [3.0; 4] };
        let letter = Paper { width: 215.9, height: 279.4, margins: [6.0; 4] };
        for (seen, outcome, kept) in [
            (Some(small), Outcome::Printed { pages: 1, unreadable: 0 }, small),
            (None, Outcome::Cancelled, small),
            (Some(letter), Outcome::Failed("made up".into()), letter),
        ] {
            *h.app.print.paper.lock().unwrap() = seen;
            h.app.on_printed(&ctx, outcome);
            assert_eq!((h.app.settings.print_paper, Settings::load().print_paper), (kept, kept));
        }
    }
}
