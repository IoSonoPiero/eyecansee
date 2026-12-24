//! EyeCanSee's print window in the app (#385, PS4): opened by Ctrl + P and File > Print… once the
//! sheets are counted, before the system's. Print keeps its choices for the next time and opens
//! the system's window; Cancel leaves everything as it was. What it prints is what it was opened
//! on, from the place open then (`Origin`), whatever comes under it meanwhile.

use eframe::egui;

use super::Job;
use crate::App;
use crate::print::options::{Which, pick};
use crate::print::preview::Maker;
use crate::print::sheets::Part;
use crate::print::window::{self, Answer, Window};

/// The window, the print it is of, and the sheets of its preview as they are made.
pub(super) struct Open {
    pub(super) job: Job,
    pub(super) window: Window,
    maker: Maker,
}

impl Job {
    /// Whether there are images (or pages of TIFFs) and PDFs' pages among the sheets.
    pub(super) fn kinds(&self) -> (bool, bool) {
        let pdf = |p: &Part| {
            let (Part::Image(f) | Part::Page(f, _) | Part::Unreadable(f)) = *p;
            self.pdf(f)
        };
        (!self.parts.iter().all(pdf), self.parts.iter().any(pdf))
    }

    /// The sheets chosen, laid out as chosen, in place of all; `None` with none.
    pub(super) fn chosen(mut self, w: &Window) -> Option<Job> {
        let current = self.current().map(|i| self.parts[i]);
        self.parts = pick(&self.parts, &w.which, current)?;
        self.choices = w.choices;
        Some(self)
    }
}

impl App {
    /// The window on the sheets of `job`: all of them at first, but for a TIFF in the viewer, of
    /// which only the page shown there.
    pub(super) fn open_print(&mut self, ctx: &egui::Context, job: Job) {
        let job = self.placed(job);
        let Some(origin) = job.origin.clone().filter(|_| !job.parts.is_empty()) else { return };
        let (current, (images, pdfs)) = (job.current(), job.kinds());
        let which = if current.is_some() && !pdfs { Which::Current } else { Which::All };
        let window = Window::new(job.choices, which, job.parts.len(), current, (images, pdfs));
        let repaint = ctx.clone();
        let maker = Maker::new(self.rt.handle(), origin.store.clone(), job.clone(), origin.listed.clone(), move || repaint.request_repaint());
        maker.show(window.sheet);
        self.print.asking = Some(Open { job, window, maker });
    }

    /// The window drawn, and its answer.
    pub(crate) fn print_window(&mut self, ctx: &egui::Context) {
        let Some(open) = &mut self.print.asking else { return };
        if let Some((sheet, made)) = open.maker.take() {
            open.window.came(sheet, made);
        }
        // Enter is the highlighted button's, which the window reads by itself.
        let esc = crate::confirm::answer(ctx, &mut self.key_answer, window::ID) == Some(false);
        match window::draw(ctx, &mut open.window, &self.i18n, &self.settings.print_paper) {
            _ if esc => self.close_print(),
            Answer::None => {}
            Answer::Show(sheet) => open.maker.show(sheet),
            Answer::Cancel => self.close_print(),
            Answer::Print => {
                let Some(open) = self.print.asking.take() else { return };
                self.settings.keep_print_choices(&open.window.choices);
                self.settings.save();
                if let Some(job) = open.job.chosen(&open.window) {
                    self.start_print(ctx, job);
                }
            }
        }
    }

    /// The window is open.
    pub(crate) fn print_asking(&self) -> bool {
        self.print.asking.is_some()
    }

    /// The window closed without printing: by Cancel, or because an address opens (a file handed
    /// over by another program, a disk unplugged), which it would hide.
    pub(crate) fn close_print(&mut self) {
        if self.print.asking.take().is_some() {
            log!("print: EyeCanSee's window closed without printing");
        }
    }
}
