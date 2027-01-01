//! Save, Save as and Extract of `pdf_pages`. The PDF engine makes the new file first, in the memory,
//! from the plan of the page (`make`): nothing is written while it does, and it can be given up. Save
//! as asks the folder and the name of the new file before it (`name`).
//! Then what is to be asked is asked (`ask`), and the file is written as Save does: over the
//! original only once it is whole under another name, read again, and the original still the file it
//! was made from (`kept::replace_pdf`); under a free name beside it, or in
//! the folder chosen, for the others (`save_stop::write_free`).

mod ask;
mod name;

use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};

use bytes::Bytes;
use eframe::egui;

use super::{Page, view};
use crate::App;
use crate::file_undo::Last;
use crate::pdf::{Doc, NewPdf, OnDisk, Seen};
use crate::save_back::pages::changed;
use crate::save_dialogs::After;
use crate::save_dialogs::saving::same_place;
use crate::save_stop::Stop;
use crate::source::{self, Error, Store};

/// What the buttons and the keys of the page ask.
#[derive(Clone, Debug)]
pub(crate) enum Ask {
    Save,
    SaveAs,
    /// The pages chosen into a new file.
    Extract,
    /// The page is left for something else, asked about first when its changes are not saved.
    Leave(After),
}

/// What writes a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum What {
    Save,
    SaveAs,
    Extract,
}

/// Bytes a plan may have: with the longest path, the engine takes no more (`pdf_engine::write`).
const PLAN_MAX: usize = 60 << 10;

/// Seconds the bottom of the page says what was written.
const SAID: f64 = 8.0;

/// What is asked, and what is being made or written.
#[derive(Default)]
pub(super) struct State {
    pub(super) step: Step,
    /// Where the file of the page open is.
    place: Option<Place>,
    /// What was asked when the page was left, once its changes are saved.
    after: Option<After>,
    /// "Don't save" before quitting: the ✕ that follows does not ask again (`quit_dropped_turn`).
    dropped: bool,
    /// Said at the bottom of the page, until when (egui's clock).
    pub(super) said: Option<(String, f64)>,
    /// New files the page let go while still being written (`pdf_pages_on_x`): their end, when it
    /// comes, is still of these; the place and the path of each.
    let_go: Vec<(String, String)>,
}

/// The place of a file. That of the page is taken when the page opens: a phone unplugged meanwhile
/// takes the window elsewhere, and a save must not follow it there.
#[derive(Clone)]
struct Place {
    path: String,
    base: String,
    store: Store,
}

/// Where a save has got to.
#[derive(Default)]
pub(super) enum Step {
    #[default]
    Idle,
    /// Asked: it starts at the end of the frame.
    Start(What, Option<After>),
    /// The question of leaving with changes not saved.
    Leaving(After),
    /// The folder and the name of Save as.
    Naming(Box<name::Naming>),
    Making(Making),
    /// The new file made, and the question before writing it.
    Asking(Box<Job>, Made),
    /// `undo`: what Undo has once a Save has ended.
    Writing(Box<Job>, Arc<OnceLock<Last>>),
}

/// The engine making the new file, on a thread of its own.
pub(super) struct Making {
    pub(super) job: Box<Job>,
    come: Receiver<Result<Made, String>>,
    /// Since when (egui's clock).
    pub(super) since: f64,
}

/// A new file in the memory.
#[derive(Clone)]
pub(super) struct Made {
    bytes: Bytes,
    /// What is written in the form fields of the pages left out stays in the file (`NewPdf::stuck`).
    pub(super) stuck: bool,
    /// So may the words for their pictures, and their comments (`NewPdf::words`).
    pub(super) words: bool,
}

/// One save, whole: it does not need the page any more.
#[derive(Clone)]
pub(super) struct Job {
    pub(super) what: What,
    place: Place,
    doc: Arc<Doc>,
    seen: Seen,
    plan: String,
    /// The file to write.
    to: Place,
    /// How many pages of the file the new one leaves out, and how many it has.
    pub(super) out: usize,
    pub(super) left: usize,
    /// What was asked when the page was left.
    then: Option<After>,
}

impl Job {
    pub(super) fn path(&self) -> &str {
        &self.place.path
    }

    /// What is said when the file is no longer the one the page was opened on.
    fn changed(&self) -> &'static str {
        changed(self.doc.pages > 1)
    }

    /// How the original goes.
    pub(super) fn how(&self, settings: &crate::settings::Settings) -> source::Deletion {
        self.place.store.deletion(&self.place.path, settings.local_permanent, settings.remote_delete, crate::recycle_bin::Check::Keep)
    }
}

/// Whether the file is still `seen`, the one the page was opened on. `now`: its bytes just read, of
/// a phone or a server, whose copy is what the engine has.
fn still(file: &OnDisk, seen: &Seen, now: Option<&[u8]>) -> bool {
    match now {
        Some(bytes) => file.is_copy() && file.is(bytes),
        None => !file.is_copy() && file.unchanged(seen),
    }
}

/// The new file of `job`; an error as text (`I18n::told`). Not on the interface's thread: the engine
/// may take two minutes.
fn make(job: &Job) -> Result<Made, String> {
    let file = &job.doc.file;
    let same = || match file.is_copy() || file.unchanged(&job.seen) {
        true => Ok(()),
        false => Err(format!("{}\u{1}{}", job.changed(), source::name(job.path()))),
    };
    same()?;
    let made = crate::pdf_engine::for_viewer(|| file.rebuild(job.doc.pages, &job.plan));
    // First: a file changed while it was read is why the engine did not find its pages.
    same()?;
    let NewPdf { bytes, stuck, words } = made?.ok_or("pdf-error-write\u{1}")?;
    if !bytes.starts_with(b"%PDF-") {
        return Err("pdf-error-write\u{1}".into());
    }
    Ok(Made { stuck, words, bytes: bytes.into() })
}

/// Why a PDF of `len` bytes cannot be saved with `ram` bytes of memory (a Fluent id). In the memory
/// at once: the new file, the same read again, and the original of a phone or a server read before
/// it is replaced.
fn memory_off(len: u64, ram: u64) -> Option<&'static str> {
    crate::thumb_memory::over_half(len.saturating_mul(3), ram).then_some("pdfpages-too-large")
}

impl App {
    pub(crate) fn pdf_pages_ask(&mut self, what: Ask) {
        if self.pdf_pages_busy() || self.pdf_pages_save_off(&what).is_some() {
            return;
        }
        self.pdf_pages.save.step = match what {
            Ask::Save => Step::Start(What::Save, None),
            Ask::SaveAs => Step::Start(What::SaveAs, None),
            Ask::Extract => Step::Start(What::Extract, None),
            Ask::Leave(after) => Step::Leaving(after),
        };
    }

    /// Why `what` is off: a file not to be changed, nothing changed or chosen, its place, a
    /// signature.
    pub(crate) fn pdf_pages_save_off(&self, what: &Ask) -> Option<String> {
        let t = |id: &str| Some(self.i18n.t(id));
        let what = match what {
            Ask::Leave(_) => return None,
            Ask::Save => What::Save,
            Ask::SaveAs => What::SaveAs,
            Ask::Extract => What::Extract,
        };
        let Some(page) = &self.pdf_pages.page else { return Some(String::new()) };
        let barred = page.barred(&self.i18n, self.pdf_change_rule());
        if barred.is_some() {
            return barred;
        }
        let place = self.pdf_pages.save.place.as_ref();
        let kept_out = place.and_then(|p| p.store.no_overwrite(&p.path));
        let chosen = (what == What::Extract).then(|| page.choice.pages(true));
        match what {
            _ if source::in_trash(&page.path) => t("off-trash-change"),
            // A new file next to a temporary copy of Windows would be lost with it.
            _ if kept_out == Some("save-temp-copy") => t("pages-off-temp"),
            What::Extract if chosen.as_ref().is_some_and(Vec::is_empty) => t("pages-none-chosen"),
            What::Save | What::SaveAs if !page.order.changed() => t("pdfpages-nothing"),
            What::Save if page.signed() => t("pdfpages-signed"),
            What::Save if kept_out.is_some() => t(kept_out.unwrap_or_default()).map(|s| crate::save_dialogs::plain(&s)),
            _ if page.order.plan_over(PLAN_MAX, chosen.as_deref()) => t("pdfpages-too-many"),
            _ => memory_off(page.seen.len(), crate::thumb_memory::ram()).and_then(t),
        }
    }

    /// The new file is being made, asked about or written.
    pub(crate) fn pdf_pages_busy(&self) -> bool {
        !matches!(self.pdf_pages.save.step, Step::Idle | Step::Leaving(_))
    }

    /// A window of this asks, or can be given up (`confirm::answering`).
    pub(crate) fn pdf_pages_asking(&self) -> bool {
        matches!(self.pdf_pages.save.step, Step::Leaving(_) | Step::Naming(_) | Step::Making(_) | Step::Asking(..))
    }

    /// The close of EyeCanSee waits for an answer or for a save (`quit_held_back`).
    pub(crate) fn pdf_pages_quit_waits(&self) -> bool {
        let quits = |then: &Option<After>| matches!(then, Some(After::Quit));
        let save = &self.pdf_pages.save;
        quits(&save.after)
            || match &save.step {
                Step::Idle => false,
                Step::Leaving(after) => matches!(after, After::Quit),
                Step::Start(_, then) => quits(then),
                Step::Naming(n) => quits(&n.then),
                Step::Making(m) => quits(&m.job.then),
                Step::Asking(job, _) | Step::Writing(job, _) => quits(&job.then),
            }
    }

    /// The file is being written over the original, and the page closes after it: a ✕ came already, or
    /// Save was chosen on leaving.
    pub(crate) fn pdf_pages_close_after(&self) -> bool {
        matches!(&self.pdf_pages.save.step, Step::Writing(job, _) if job.what == What::Save && job.then.is_some())
    }

    /// The window's ✕ over the page: `true` when it is held here. Changes not saved are asked about
    /// first; a new file being made is given up, as by its Cancel, for nothing was written. Over
    /// the original being written the page closes after it, when the ✕ goes back to the grid;
    /// otherwise, and while a new file is written, the ✕ is not this page's: `quit_jobs` asks about
    /// it first (`close_during_jobs`).
    pub(crate) fn pdf_pages_on_x(&mut self, ctx: &egui::Context) -> bool {
        if !self.pdf_pages_shown() || self.pdf_pages.save.dropped {
            return false;
        }
        let step_back = self.step_back();
        let after = if step_back { After::Close } else { After::Quit };
        // A ✕ that gets here over a new file being written is the close of "Close EyeCanSee",
        // the file told to stop and not ended in time (`quit_jobs::CLOSE_AT_MOST`, a server that
        // no longer answers): the page lets the file go, or it held that close for good.
        if let Step::Writing(job, _) = &self.pdf_pages.save.step
            && job.what != What::Save
        {
            let to = (job.to.base.clone(), job.to.path.clone());
            log!("pdf pages: close while {:?} is still written: the page lets it go", to.1);
            self.pdf_pages.save.let_go.push(to);
            self.pdf_pages.save.step = Step::Idle;
        }
        if let Step::Writing(job, _) = &mut self.pdf_pages.save.step {
            // Over one still written over the original: the close of "Close anyway".
            if !step_back {
                return false;
            }
            log!("pdf pages: close while {:?} is written: the page closes after it", job.to.path);
            job.then = Some(after);
        } else if self.pdf_pages.page.as_ref().is_some_and(|p| p.order.changed()) {
            log!("pdf pages: close with changes not saved: asking first");
            self.pdf_pages.save.step = Step::Leaving(after);
        } else if step_back {
            self.close_pdf_pages();
        } else {
            return false;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        true
    }

    /// The questions, the wait, and what goes on from frame to frame; also with the page closed.
    pub(crate) fn pdf_pages_windows(&mut self, ctx: &egui::Context) {
        self.pdf_pages_place();
        self.pdf_pages.save.dropped &= self.ending.quitting.is_some();
        if let Some(after) = self.pdf_pages.save.after.take() {
            self.pdf_pages_leave(ctx, after);
        }
        // The page gone, only what is being written goes on.
        if self.pdf_pages.page.is_none() && !matches!(self.pdf_pages.save.step, Step::Writing(..)) {
            self.pdf_pages.save.step = Step::Idle;
        }
        match std::mem::take(&mut self.pdf_pages.save.step) {
            Step::Idle => {}
            Step::Start(what, then) => self.pdf_pages_start(ctx, what, then),
            Step::Leaving(after) => self.pdf_pages_leave_window(ctx, after),
            Step::Naming(naming) => self.pdf_pages_name_window(ctx, naming),
            Step::Making(making) => self.pdf_pages_making(ctx, making),
            Step::Asking(job, made) => self.pdf_pages_save_window(ctx, job, made),
            writing => self.pdf_pages.save.step = writing,
        }
    }

    /// The place of the page just opened.
    fn pdf_pages_place(&mut self) {
        let path = self.pdf_pages.page.as_ref().map(|p| &p.path);
        if self.pdf_pages.save.place.as_ref().map(|p| &p.path) != path {
            self.pdf_pages.save.place = path.zip(self.loader.as_ref()).map(|(path, l)| Place { path: path.clone(), base: self.base.clone(), store: l.store() });
        }
    }

    /// What was asked when the page was left, with nothing left to save on it.
    pub(super) fn pdf_pages_leave(&mut self, ctx: &egui::Context, after: After) {
        match after {
            After::Close => self.close_pdf_pages(),
            // The page stays as it is for the last frames.
            After::Quit => {
                self.pdf_pages.save.dropped = true;
                self.quit(ctx);
            }
            after => {
                self.close_pdf_pages();
                self.run_after(ctx, after);
            }
        }
    }

    /// What was asked begins: Save as with its window, the others with the engine.
    pub(super) fn pdf_pages_start(&mut self, ctx: &egui::Context, what: What, then: Option<After>) {
        let Some(mut to) = self.pdf_pages.save.place.clone() else { return };
        // Not after the engine's work, if it is known already.
        if what == What::Save && self.told_held(&to.base, &to.path) {
            return;
        }
        let (Some(page), Some(place)) = (&self.pdf_pages.page, &self.pdf_pages.save.place) else { return };
        match what {
            What::SaveAs => return self.pdf_pages_ask_name(then),
            What::Extract => to.path = format!("{}{}", source::parent(&place.path), self.pdf_pages_new_name(page, what, &page.choice.pages(true))),
            What::Save => {}
        }
        self.pdf_pages_make(ctx, what, to, then);
    }

    /// The new file asked to the engine, to be written in `to`.
    fn pdf_pages_make(&mut self, ctx: &egui::Context, what: What, to: Place, then: Option<After>) {
        let (Some(page), Some(place)) = (&self.pdf_pages.page, self.pdf_pages.save.place.clone()) else { return };
        let chosen = page.choice.pages(true);
        let (plan, left) = match what {
            What::Extract => (page.order.plan_of(&chosen), chosen.len()),
            _ => (page.order.plan(), page.order.sheets().len()),
        };
        let job = Box::new(Job { what, doc: page.doc.clone(), seen: page.seen, plan, to, out: (page.doc.pages as usize).saturating_sub(left), left, then, place });
        log!("pdf pages: {what:?} of {:?}: {left} pages, {} left out, plan of {} bytes", job.path(), job.out, job.plan.len());
        let (tx, come) = std::sync::mpsc::channel();
        let (work, ctx2) = (job.clone(), ctx.clone());
        crate::logging::spawn_named("pdf-pages-make", move || {
            let _ = tx.send(make(&work));
            #[cfg(test)]
            tests::MADE.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            ctx2.request_repaint();
        });
        self.pdf_pages.save.step = Step::Making(Making { job, come, since: ctx.input(|i| i.time) });
    }

    /// The name proposed for a new file, that of the original: "scan (pages 2-4).pdf", by the numbers its pages
    /// have in the original, or "scan (edited).pdf".
    fn pdf_pages_new_name(&self, page: &Page, what: What, chosen: &[usize]) -> String {
        let mut from: Vec<usize> = chosen.iter().filter_map(|&n| page.order.sheets().get(n)).map(|s| s.from as usize).collect();
        from.sort_unstable();
        crate::pages_jobs::new_name(source::name(&page.path), &from, &["pdf"], |n, list| match what {
            What::Extract => {
                let known = if list.is_some() { "yes" } else { "no" };
                self.i18n.t_args("pages-new-name", &[("known", known), ("n", &n.to_string()), ("pages", list.unwrap_or_default())])
            }
            _ => self.i18n.t("pdfpages-copy-word"),
        })
    }

    /// The new file made: asked about, or written; or why it was not made.
    fn pdf_pages_making(&mut self, ctx: &egui::Context, making: Making) {
        let made = match making.come.try_recv() {
            Err(TryRecvError::Empty) => return self.pdf_pages_wait_window(ctx, making),
            Err(TryRecvError::Disconnected) => Err("pdf-engine-failed\u{1}".to_string()),
            Ok(made) => made,
        };
        let job = making.job;
        match made {
            Ok(made) if job.what == What::Save || made.stuck || made.words => self.pdf_pages.save.step = Step::Asking(job, made),
            Ok(made) => self.pdf_pages_write(ctx, job, made),
            Err(e) => {
                log!("pdf pages: {:?} not made: ERROR {e}", job.to.path);
                let at = [&job.place, &job.to].map(|p| crate::navigation::shown(&p.base, &p.path));
                match e.split_once('\u{1}') {
                    Some((id, name)) if id == job.changed() => {
                        self.say_failed(&at, self.i18n.save_failed(&(job.changed(), name.to_string())));
                        self.pdf_pages_stale(&job.place.base, job.path());
                    }
                    _ => self.say_failed(&at, self.i18n.t_args("save-failed", &[("detail", &self.i18n.load_error(&e))])),
                }
            }
        }
    }

    /// The page open is of the file `path` of the place `base`.
    fn pdf_pages_of(&self, base: &str, path: &str) -> bool {
        self.pdf_pages.page.as_ref().is_some_and(|p| p.path == path) && self.pdf_pages.save.place.as_ref().is_some_and(|p| same_place(&p.base, base))
    }

    /// The file `path` of the place `base` is no longer the one of the page: the page closes, and the
    /// viewer reads it again, if it shows that place.
    fn pdf_pages_stale(&mut self, base: &str, path: &str) {
        if self.pdf_pages_of(base, path) {
            self.close_pdf_pages();
        }
        if !self.place_open(base) {
            return;
        }
        self.pdf.docs.remove(path);
        if let Some(i) = self.files().iter().position(|f| f.path == path) {
            self.full.remove(&i);
        }
        self.relist(source::parent(path));
    }

    /// The new file written, in the background: its end comes as that of a Save (`Msg::Replaced`,
    /// `Msg::NotReplaced`), or of a Save as (`Msg::Saved`).
    pub(super) fn pdf_pages_write(&mut self, ctx: &egui::Context, job: Box<Job>, made: Made) {
        let (tx, ctx, undo, work) = (self.tx.clone(), ctx.clone(), Arc::new(OnceLock::new()), job.clone());
        let Place { path, base, store } = job.to.clone();
        // A phone may have been unplugged and plugged in again since the page opened.
        let store = store.in_use();
        // Begun since the question: the page stays with its changes.
        if job.what == What::Save && self.told_held(&base, &path) {
            return;
        }
        if job.what == What::Save {
            let (how, slot) = (job.how(&self.settings), undo.clone());
            log!("pdf pages: save {path:?}, {how:?}");
            self.saving.begin(&base, path.clone());
            self.note_original(&base, &path);
            self.rt.spawn(crate::save_end::under_way(async move {
                let same: crate::replace::Still = Arc::new(move |now| still(&work.doc.file, &work.seen, now).then_some(()).ok_or(work.changed()));
                let r = store.told_kept(crate::kept::replace_pdf(&store, &base, &path, made.bytes, how, same).await).await;
                let r = r.map(|away| _ = slot.set(crate::file_undo::saved::last(&store, &base, &path, away)));
                let _ = tx.send(crate::loader::replaced(base, path, r));
                ctx.request_repaint();
            }));
        } else {
            let stop = Stop::default();
            log!("pdf pages: {:?} into {path:?}", job.what);
            self.ending.quit_jobs.saves.push(crate::quit_jobs::SaveAs { base: base.clone(), path: path.clone(), phone: matches!(store, Store::Mtp(_)), stop: stop.clone() });
            self.rt.spawn(async move {
                let r = match crate::save_stop::write_free(&store, &path, made.bytes.into(), &stop).await {
                    Err(e) => Err(store.told(e).await),
                    saved => saved,
                };
                let _ = tx.send(crate::loader::Msg::Saved(base, path, r));
                ctx.request_repaint();
            });
        }
        self.pdf_pages.save.step = Step::Writing(job, undo);
    }

    /// The end of the file `path` of the place `base` saved over itself (`on_replaced`), also by "Try
    /// again" of one kept.
    pub(crate) fn on_pdf_replaced(&mut self, ctx: &egui::Context, base: &str, path: &str, r: &Result<(), Error>) {
        let ours = matches!(&self.pdf_pages.save.step, Step::Writing(job, _) if job.what == What::Save && job.path() == path && same_place(&job.place.base, base));
        if ours
            && let Step::Writing(job, undo) = std::mem::take(&mut self.pdf_pages.save.step)
            && r.is_ok()
        {
            // What Undo had is older than this save.
            self.files_undo.last = undo.get().cloned().unwrap_or(Last::Nothing);
            self.pdf_pages.save.after = job.then;
            let undo = matches!(self.files_undo.last, Last::Local(_));
            self.pdf_pages_done(ctx, if undo { "pdfpages-saved-undo" } else { "pdfpages-saved" }, source::name(path));
        }
        let shown = self.pdf_pages_of(base, path);
        if (ours || shown) && (r.is_ok() || matches!(r, Err((id, _)) if [true, false].map(changed).contains(id))) {
            self.pdf_pages_stale(base, path);
        }
    }

    /// The end of a new file, `asked` for in the place `base`: `true` when it was one of these. After Save as the page
    /// closes, and the new file is selected, or shown by the viewer; after Extract it stays.
    pub(crate) fn on_pdf_saved(&mut self, ctx: &egui::Context, base: &str, asked: &str, r: &Result<String, Error>) -> bool {
        // Let go: not the end of a Save as… open since then (`convert_saved`).
        if let Some(at) = self.pdf_pages.save.let_go.iter().position(|(b, to)| to == asked && same_place(b, base)) {
            self.pdf_pages.save.let_go.remove(at);
            self.ending.quit_jobs.saved(base, asked);
            log!("pdf pages: {asked:?}, let go, ended: {:?}", r.as_ref().map_err(|e| e.0));
            return true;
        }
        if !matches!(&self.pdf_pages.save.step, Step::Writing(job, _) if job.what != What::Save && job.to.path == asked && same_place(&job.to.base, base)) {
            return false;
        }
        let Step::Writing(job, _) = std::mem::take(&mut self.pdf_pages.save.step) else { return false };
        self.ending.quit_jobs.saved(base, asked);
        match r {
            Ok(path) => {
                log!("pdf pages: saved {path:?}");
                // In another folder than the original's: where, too.
                let beside = job.to.base == job.place.base && source::parent(path) == source::parent(job.path());
                let shown = if beside { source::name(path).to_string() } else { crate::navigation::as_text(&crate::address::without_password(&crate::navigation::shown(&job.to.base, path))).into_owned() };
                self.pdf_pages_done(ctx, "pages-extracted", &shown);
                let here = job.to.base == self.base && source::parent(path) == self.dir;
                if job.what == What::SaveAs {
                    self.close_pdf_pages();
                    self.pdf_pages.save.after = job.then.filter(|a| !matches!(a, After::Close));
                    self.select_after = here.then(|| path.clone());
                } else if here && self.viewing.is_none() {
                    self.select_after = Some(path.clone());
                }
                if job.to.base == self.base {
                    self.relist(source::parent(path));
                }
            }
            Err((crate::save_stop::STOPPED, _)) => log!("pdf pages: {asked:?} stopped"),
            Err((id, detail)) => {
                log!("pdf pages: {asked:?}: ERROR {id} {detail}");
                // After "Close EyeCanSee" (a file a phone is given whole): it stays open, the
                // error to be read, as after any Save as… that failed.
                self.a_save_failed();
                self.say_failed(&[crate::navigation::shown(base, asked)], self.i18n.save_failed(&(id, detail.clone())));
            }
        }
        true
    }

    /// What the bar at the bottom of the page says: that the file is being written, then its name for
    /// some seconds.
    pub(super) fn pdf_pages_said(&mut self, ctx: &egui::Context) -> Option<view::Said> {
        let now = ctx.input(|i| i.time);
        self.pdf_pages.save.said.take_if(|(_, until)| *until <= now);
        if matches!(self.pdf_pages.save.step, Step::Writing(..)) {
            return Some(view::Said::Writing);
        }
        let (said, until) = self.pdf_pages.save.said.as_ref()?;
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(until - now));
        Some(view::Said::Done(said.clone()))
    }

    /// `name` written: said in the status bar, and at the bottom of the page while it stays open.
    fn pdf_pages_done(&mut self, ctx: &egui::Context, id: &str, name: &str) {
        let (text, until) = (self.i18n.t_plain(id, &[("name", name)]), ctx.input(|i| i.time) + SAID);
        self.status.status_note = Some(text.clone());
        self.status.note_until = Some(until);
        self.pdf_pages.save.said = Some((text, until));
    }
}

#[cfg(test)]
mod tests;
