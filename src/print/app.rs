//! File > Print… and Ctrl + P (#385, feature `print`): what is printed, the PDFs' pages counted
//! first (PST, feature `pdf`), the question before many sheets, the print on a thread of its own
//! (`print::print_pages`, one for each system) and what is said at its end.

use std::sync::Arc;

use eframe::egui::{self, ColorImage};
use image::DynamicImage;

use super::sheets::{Counted, Part};
use super::{Outcome, Picture, text};
use crate::App;
use crate::loader::Msg;
use crate::settings::PrintScaling;
use crate::source::{File, Store};
use crate::transform::Turn;

/// A print asked for.
pub(crate) struct Job {
    paths: Vec<String>,
    /// The viewer's turn, not saved; none in the grid, whose images print upright.
    turn: Turn,
    /// The frame or page the viewer shows of an animated image or one with pages; `None`: the
    /// file's first, as in the grid.
    frame: Option<Arc<ColorImage>>,
    /// Files chosen in the grid that do not print, said at the end.
    left_out: usize,
    /// PDFs left out for want of the PDF engine, or of one that starts here, said at the end.
    no_engine: usize,
    /// The PDFs among `paths`, by their place, once read: the one open in the viewer as it is
    /// there, the others when counted (`count`); an error for one the engine cannot open.
    #[cfg(feature = "pdf")]
    docs: Vec<Option<Result<Arc<crate::pdf::Doc>, String>>>,
    /// The layers hidden in the PDF shown in the viewer (PDF38): its pages print as they are seen.
    #[cfg(feature = "pdf")]
    hidden: Option<Vec<u32>>,
    /// A PDF whose owner forbids printing stays out (Options > PDF, on at first).
    #[cfg(feature = "pdf")]
    respect: bool,
    /// How the PDFs' pages are scaled on the sheet (Options > PDF, Print scaling).
    #[cfg(feature = "pdf")]
    scaling: PrintScaling,
    /// PDFs left out because their owners forbid printing, once counted.
    denied: usize,
    /// The sheets, in their order, once counted.
    parts: Vec<Part>,
}

impl Job {
    fn new(paths: Vec<String>, turn: Turn, frame: Option<Arc<ColorImage>>, left_out: usize, no_engine: usize) -> Job {
        #[cfg(feature = "pdf")]
        let docs = vec![None; paths.len()];
        #[cfg(feature = "pdf")]
        return Job { paths, turn, frame, left_out, no_engine, docs, hidden: None, respect: true, scaling: PrintScaling::None, denied: 0, parts: Vec::new() };
        #[cfg(not(feature = "pdf"))]
        Job { paths, turn, frame, left_out, no_engine, denied: 0, parts: Vec::new() }
    }

    /// A PDF of the job still to be read and counted, on a thread (`count`).
    fn to_read(&self) -> bool {
        #[cfg(feature = "pdf")]
        return self.paths.iter().zip(&self.docs).any(|(p, d)| d.is_none() && super::sheets::document(p));
        #[cfg(not(feature = "pdf"))]
        false
    }

    /// The sheets of the files as counted: an image one, a PDF its pages.
    fn counted(mut self) -> Job {
        let counted: Vec<Counted> = (0..self.paths.len())
            .map(|_i| {
                #[cfg(feature = "pdf")]
                if let Some(doc) = &self.docs[_i] {
                    return super::pdf_pages::sheets(doc, self.respect);
                }
                Counted::Image
            })
            .collect();
        self.parts = super::sheets::parts(&counted);
        self.no_engine += counted.iter().filter(|c| **c == Counted::NoEngine).count();
        self.denied = counted.iter().filter(|c| **c == Counted::Denied).count();
        self
    }
}

#[derive(Default)]
pub(crate) struct State {
    /// More than `MANY` sheets: the question before the print window (`question`).
    asking: Option<Job>,
    /// A print under way: Ctrl + P waits for it to end.
    running: bool,
    /// The files left out of the print under way, the PDFs for want of the engine, and those
    /// whose owners forbid printing.
    left_out: (usize, usize, usize),
}

impl App {
    /// Why File > Print… is off: neither the viewer nor the grid has an image (or a PDF) to print;
    /// a PDF in the viewer without the PDF engine, or whose owner forbids printing, says so.
    pub(crate) fn print_off(&self) -> Option<String> {
        self.print_job().err().map(|id| self.i18n.t(if [no_engine_id(), text::DENIED].contains(&id) { id } else { text::OFF }))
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
                let frame = self.frame_shown(&path);
                return Ok(Job::new(vec![path], self.turn, frame, 0, 0));
            }
            return self.print_pdf_shown(path);
        }
        let chosen = super::sheets::split(&self.grid_items(None), engine_there());
        if chosen.files.is_empty() {
            return Err(if chosen.no_engine > 0 { no_engine_id() } else { text::NOTHING });
        }
        #[cfg_attr(not(feature = "pdf"), allow(unused_mut))]
        let mut job = Job::new(chosen.files, Turn::default(), None, chosen.left_out, chosen.no_engine);
        #[cfg(feature = "pdf")]
        {
            (job.respect, job.scaling) = (self.settings.pdf_print_rule, self.settings.pdf_print_scaling);
        }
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
        let open = self.pdf.docs.get(&path);
        if self.settings.pdf_print_rule && open.is_some_and(|o| !o.doc.print) {
            return Err(text::DENIED);
        }
        let (doc, hidden) = (open.map(|o| Ok(o.doc.clone())), open.and_then(|o| o.hidden()));
        let mut job = Job::new(vec![path], Turn::default(), None, 0, 0);
        (job.docs[0], job.hidden, job.respect, job.scaling) = (doc, hidden, self.settings.pdf_print_rule, self.settings.pdf_print_scaling);
        Ok(job)
    }

    #[cfg(not(feature = "pdf"))]
    fn print_pdf_shown(&self, _path: String) -> Result<Job, &'static str> {
        Err(text::OFF)
    }

    /// File > Print… and Ctrl + P: the question first above `MANY` images, then the print.
    pub(crate) fn ask_print(&mut self, ctx: &egui::Context) {
        if self.editor.is_some() {
            self.error = Some(self.i18n.t("print-off-editor"));
            return;
        }
        if self.print.running {
            log!("print: one under way already");
            return;
        }
        match self.print_job() {
            Ok(job) if job.to_read() => self.count_pages(ctx, job),
            Ok(job) => self.print_counted(ctx, job.counted()),
            Err(id) => {
                self.status_note = Some(self.i18n.t(id));
                self.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
            }
        }
    }

    /// The PDFs of `job` read and their pages counted on a thread of their own, before the print
    /// window, which offers them all; then `on_print_counted`. Ctrl + P waits for it.
    fn count_pages(&mut self, ctx: &egui::Context, job: Job) {
        #[cfg(feature = "pdf")]
        {
            let Some(loader) = &self.loader else { return };
            let store = loader.store();
            let listed: Vec<Option<File>> = job.paths.iter().map(|p| self.listed(p)).collect();
            self.print.running = true;
            // A PDF of a phone or a server is copied first: said until the print window, where
            // nothing was seen and Ctrl + P did nothing (Piero, 9/12).
            self.status_note = Some(self.i18n.t("status-print-counting"));
            self.note_until = None;
            let (tx, ctx, rt) = (self.tx.clone(), ctx.clone(), self.rt.handle().clone());
            self.rt.spawn_blocking(move || {
                let job = count(&rt, &store, job, &listed);
                let _ = tx.send(Msg::PrintCounted(Box::new(job)));
                ctx.request_repaint();
            });
        }
        #[cfg(not(feature = "pdf"))]
        self.print_counted(ctx, job.counted());
    }

    /// The pages of the PDFs counted (`count_pages`).
    #[cfg(feature = "pdf")]
    pub(crate) fn on_print_counted(&mut self, ctx: &egui::Context, job: Job) {
        self.print.running = false;
        if self.status_note.as_deref() == Some(self.i18n.t("status-print-counting").as_str()) {
            self.status_note = None;
        }
        self.print_counted(ctx, job.counted());
    }

    /// The question first above `MANY` sheets, then the print; with only PDFs whose owners forbid
    /// printing, or that the engine does not start for, no print window, said.
    fn print_counted(&mut self, ctx: &egui::Context, job: Job) {
        if job.parts.is_empty() && job.denied + job.no_engine > 0 {
            let denied = || self.i18n.t_args(text::SKIPPED_DENIED, &[("n", &job.denied.to_string())]);
            self.status_note = Some(if job.no_engine > 0 { self.i18n.t(no_engine_id()) } else { denied() });
            self.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
            return;
        }
        if super::question(job.parts.len()).is_some() {
            self.print.asking = Some(job);
        } else {
            self.start_print(ctx, job);
        }
    }

    /// The question before many sheets (`print-many-confirm`), or before a long print.
    pub(crate) fn print_window(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.print.asking else { return };
        let n = job.parts.len();
        let id = super::question(n).unwrap_or(text::MANY);
        let ask = crate::confirm::Ask::question(self.i18n.t("menu-print"), self.i18n.t_args(id, &[("n", &n.to_string())]));
        let (yes, no) = (self.i18n.t("desktop-icon-yes"), self.i18n.t("desktop-icon-no"));
        let answer = crate::confirm::answer(ctx, &mut self.key_answer, "print-many");
        match crate::confirm::yes_no(ctx, "print-many", ask, yes, true, no, answer, false) {
            Some(true) => {
                if let Some(job) = self.print.asking.take() {
                    self.start_print(ctx, job);
                }
            }
            Some(false) => self.print.asking = None,
            None => {}
        }
    }

    /// The question of `print_window` is open.
    pub(crate) fn print_asking(&self) -> bool {
        self.print.asking.is_some()
    }

    /// The print window of the system and the print, on a thread of their own: each image read,
    /// or page of a PDF drawn, once its sheet is chosen, one at a time; the outcome comes as
    /// `Msg::Printed`.
    fn start_print(&mut self, ctx: &egui::Context, job: Job) {
        let Some(loader) = &self.loader else { return };
        let store = loader.store();
        let listed: Vec<Option<File>> = job.paths.iter().map(|p| self.listed(p)).collect();
        log!("print: {} files, {} sheets, {} left out, {} PDFs without the engine", job.paths.len(), job.parts.len(), job.left_out, job.no_engine);
        self.print.running = true;
        self.print.left_out = (job.left_out, job.no_engine, job.denied);
        let (tx, ctx, rt) = (self.tx.clone(), ctx.clone(), self.rt.handle().clone());
        self.rt.spawn_blocking(move || {
            let name = super::doc_name(&job.paths);
            let said = |n: usize| {
                let _ = tx.send(Msg::PrintPreparing(n));
                ctx.request_repaint();
            };
            let outcome = super::print_pages(&name, job.parts.len(), said, |i| sheet(&rt, &store, &job, &listed, i));
            log!("print: {outcome:?}");
            let _ = tx.send(Msg::Printed(outcome));
            ctx.request_repaint();
        });
    }

    /// The window closed and the pages being made: said until the print ends.
    pub(crate) fn on_print_preparing(&mut self, n: usize) {
        self.status_note = Some(self.i18n.t_args("status-preparing-print", &[("n", &n.to_string())]));
        self.note_until = None;
    }

    /// The print ended: how many pages went, the files left out, the images not read; an error
    /// in the error bar.
    pub(crate) fn on_printed(&mut self, ctx: &egui::Context, outcome: Outcome) {
        self.print.running = false;
        let (left_out, no_engine, denied) = std::mem::take(&mut self.print.left_out);
        let n = |v: usize| v.to_string();
        let mut note = Vec::new();
        match outcome {
            Outcome::Cancelled => {}
            Outcome::NoPortal => self.error = Some(self.i18n.t("print-no-portal")),
            Outcome::NoPrinter => self.error = Some(self.i18n.t("print-no-printer")),
            Outcome::Failed(detail) => self.error = Some(self.i18n.t_args("print-failed", &[("detail", &detail)])),
            Outcome::Printed { pages, unreadable } => {
                if pages > 0 {
                    note.push(self.i18n.t_args("status-printed", &[("n", &n(pages))]));
                }
                if left_out > 0 {
                    note.push(self.i18n.t_args(text::SKIPPED, &[("n", &n(left_out))]));
                }
                if no_engine > 0 && no_engine_id() != text::NO_ENGINE {
                    self.error = Some(self.i18n.t(no_engine_id()));
                } else if no_engine > 0 {
                    note.push(self.i18n.t_args("print-skipped-no-engine", &[("n", &n(no_engine))]));
                }
                if denied > 0 {
                    note.push(self.i18n.t_args(text::SKIPPED_DENIED, &[("n", &n(denied))]));
                }
                if unreadable > 0 {
                    self.error = Some(self.i18n.t_args(text::UNREADABLE, &[("n", &n(unreadable))]));
                }
            }
        }
        self.status_note = (!note.is_empty()).then(|| note.join(" "));
        self.note_until = self.status_note.is_some().then(|| ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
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

/// The PDFs of `job` not yet read, read (`listed`: as their folders list them) and counted with
/// the engine: a copy of a phone's or a server's is kept until the print ends. On a thread of its
/// own, blocking.
#[cfg(feature = "pdf")]
fn count(rt: &tokio::runtime::Handle, store: &Store, mut job: Job, listed: &[Option<File>]) -> Job {
    for (i, path) in job.paths.iter().enumerate() {
        if job.docs[i].is_some() || !super::sheets::document(path) {
            continue;
        }
        let doc = crate::loader::pdf_on_disk(rt, store, path, listed.get(i).and_then(Option::as_ref)).and_then(super::pdf_pages::counted);
        if let Err(e) = &doc {
            log!("print: {path} not counted: {e}");
        }
        job.docs[i] = Some(doc);
    }
    job
}

/// Sheet `i` of `job` as it is to be printed: an image read, a page of a PDF drawn; `None` when
/// it cannot be. On the print's thread.
fn sheet(rt: &tokio::runtime::Handle, store: &Store, job: &Job, listed: &[Option<File>], i: usize) -> Option<Picture> {
    match *job.parts.get(i)? {
        Part::Image(f) => picture(rt, store, job, listed.get(f).cloned().flatten(), f),
        #[cfg(feature = "pdf")]
        Part::Page(f, page) => match job.docs.get(f)? {
            Some(Ok(doc)) => super::pdf_pages::page(doc, page, job.hidden.as_deref(), job.scaling),
            _ => None,
        },
        #[cfg(not(feature = "pdf"))]
        Part::Page(..) => None,
        Part::Unreadable(f) => {
            log!("print: {} cannot be read", job.paths.get(f)?);
            None
        }
    }
}

/// Image `i` of `job` as it is to be printed: read through `store` (`listed`: as its folder's
/// listing gives it), upright, turned as the viewer shows it; the frame or page shown in the
/// viewer in place of the file's first. `None` when it cannot be read, or is too large for the
/// memory. On the print's thread.
fn picture(rt: &tokio::runtime::Handle, store: &Store, job: &Job, listed: Option<File>, i: usize) -> Option<Picture> {
    let path = job.paths.get(i)?;
    let bytes = match rt.block_on(crate::view_memory::read(store, path, listed.as_ref(), crate::view_memory::Use::Whole, false)) {
        Ok(b) => b,
        Err(e) => {
            log!("print: {path} not read: {}", e.message(|e| format!("{e:?}")));
            return None;
        }
    };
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
    Some(Picture { pixels: image.into_rgba8(), density, scaling: PrintScaling::Shrink })
}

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
        h.app.status_note = None;
        h.app.print_counted(&ctx, job.counted());
        assert_eq!(h.app.status_note.as_deref(), Some(why), "while counting");
        assert!(!h.app.print.running, "a print started");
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
        let first = super::sheet(&rt, &store, &job, &[None], 0).unwrap();
        assert_eq!(first.pixels.get_pixel(0, 0).0[1], 70, "the hidden layers printed");
        // Print scaling (Options > PDF): the true size at first, then as chosen.
        assert_eq!(first.scaling, PrintScaling::None);
        h.app.settings.pdf_print_scaling = PrintScaling::Fit;
        let job = h.app.print_job().unwrap().counted();
        assert_eq!(super::sheet(&rt, &store, &job, &[None], 0).unwrap().scaling, PrintScaling::Fit);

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
        let sheet = |i: usize| super::sheet(&rt, &store, &job, &[None, None, None, None], i);
        let drawn: Vec<bool> = (0..job.parts.len()).map(|i| sheet(i).is_some()).collect();
        assert_eq!(drawn, [true, true, true, false, true, false], "the broken page and the file not read");
        assert_eq!(sheet(1).unwrap().pixels.get_pixel(0, 0).0, fake::colour(0));
        // The PDF's pages as chosen in Options > PDF; the images as always.
        assert_eq!((sheet(0).unwrap().scaling, sheet(1).unwrap().scaling), (PrintScaling::Shrink, PrintScaling::Fit));
    }

    /// While the pages of the PDFs chosen are counted (a PDF of a phone or a server is copied
    /// first) the bar at the bottom says "Preparing to print…", until the question or the print
    /// window; a second Ctrl + P meanwhile starts no second print (Piero, 9/12).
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
        // 25 pages: the question of many sheets, never the system's print window, in a test.
        std::fs::write(dir.join("b.pdf"), fake::file(25, None)).unwrap();
        let mut h = Harness::new(&dir);
        h.app.marked = h.app.files().iter().map(|f| f.path.clone()).filter(|p| p.ends_with(".pdf")).collect();
        let (ctx, preparing) = (h.ctx.clone(), h.app.i18n.t("status-print-counting"));
        h.app.ask_print(&ctx);
        assert!(h.app.print.running);
        assert_eq!(h.app.status_note.as_ref(), Some(&preparing), "said while the pages are counted");
        assert_eq!(h.app.note_until, None, "until the pages are counted");
        // Ctrl + P again meanwhile.
        h.app.ask_print(&ctx);
        h.until(|a| a.print.asking.is_some(), "the pages counted");
        assert!(!h.app.print.running);
        assert_ne!(h.app.status_note.as_ref(), Some(&preparing), "no more once counted");
        assert_eq!(h.app.print.asking.as_ref().map(|j| j.parts.len()), Some(25));
        h.app.print.asking = None;
        // A second count would bring its question back.
        for _ in 0..10 {
            h.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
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
        assert_eq!(h.app.status_note, Some(denied), "Ctrl + P says why");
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
        h.app.status_note = None;
        h.app.print_counted(&ctx, job);
        assert!(h.app.print.asking.is_none() && !h.app.print.running, "no print window");
        assert_eq!(h.app.status_note, Some(h.app.i18n.t_args(super::text::SKIPPED_DENIED, &[("n", "2")])));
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
        assert!(!job.to_read());
        assert_eq!(h.app.print_fit(), Some(false), "the PDFs left out not said with \"*\"");
        h.app.marked = h.app.files().iter().map(|f| f.path.clone()).filter(|p| p.ends_with(".pdf")).collect();
        assert_eq!(h.app.print_job().err(), Some(super::text::NO_ENGINE));
        assert_eq!(h.app.print_off(), Some(h.app.i18n.t(super::text::NO_ENGINE)));
    }
}
