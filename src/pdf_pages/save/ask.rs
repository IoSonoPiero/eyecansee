//! The windows of a save of `pdf_pages` but the name of Save as (`name`): the questions before the file is written, the wait while
//! the engine makes it, and the line at the bottom of the page.

use eframe::egui;

use super::{Ask, Job, Made, Making, Step, What};
use crate::App;
use crate::confirm::{self, Ask as Question};
use crate::save_dialogs::{After, md};
use crate::source::{self, Deletion};

/// Seconds the engine works before its window shows: most PDFs are made sooner.
const WAIT_AFTER: f64 = 0.4;

/// Answers to the question of leaving.
#[derive(Clone, Copy)]
enum Leave {
    Save,
    SaveAs,
    Discard,
}

impl App {
    /// Changes not saved: Save, Save as…, Don't save, or Cancel (the page stays), as the viewer's
    /// (`turn_leave_window`). Save goes on to its own question.
    pub(super) fn pdf_pages_leave_window(&mut self, ctx: &egui::Context, after: After) {
        let Some(page) = &self.pdf_pages.page else { return };
        let text = self.i18n.t_args("rc-leave", &[("name", &md(source::name(&page.path)))]);
        let offs = [self.pdf_pages_save_off(&Ask::Save), self.pdf_pages_save_off(&Ask::SaveAs), None];
        let choices = vec![
            (self.i18n.t("rc-save"), offs[0].is_none(), Leave::Save),
            (self.i18n.t("menu-save-copy"), offs[1].is_none(), Leave::SaveAs),
            (self.i18n.t("rc-discard"), true, Leave::Discard),
        ];
        let id = "pdf-pages-leave";
        // Esc: back to the page; Enter presses the one highlighted.
        let keys = confirm::answer(ctx, &mut self.key_answer, id).filter(|yes| !yes).map(|_| None);
        let question = Question::warning(self.i18n.t("leave-title"), text);
        match confirm::choose_hint(ctx, id, question, (choices, &offs), self.i18n.t("delete-no"), keys, 0) {
            Some(Some(Leave::Save)) => self.pdf_pages_start(ctx, What::Save, Some(after)),
            Some(Some(Leave::SaveAs)) => self.pdf_pages_start(ctx, What::SaveAs, Some(after)),
            Some(Some(Leave::Discard)) => self.pdf_pages_leave(ctx, after),
            Some(None) => {}
            None => self.pdf_pages.save.step = Step::Leaving(after),
        }
    }

    /// The engine at work: Cancel or Esc gives up what it is making. Nothing was written; the engine
    /// goes on to its end by itself, and other PDFs wait for it.
    pub(super) fn pdf_pages_wait_window(&mut self, ctx: &egui::Context, making: Making) {
        let id = "pdf-pages-making";
        let since = ctx.input(|i| i.time) - making.since;
        let given_up = confirm::answer(ctx, &mut self.key_answer, id) == Some(false);
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let mut cancel = given_up;
        if !given_up && since >= WAIT_AFTER {
            let about = self.i18n.t_args("pdfpages-making-about", &[("name", &md(source::name(making.job.path())))]);
            crate::ask_look::modal(ctx, id, |ui| {
                crate::ask_look::top(ui, None, &self.i18n.t("pdfpages-making"), &about, false, &mut |ui| {
                    ui.add_space(8.0);
                    ui.add(egui::Spinner::new());
                });
                cancel = crate::ask_look::buttons(ui, id, &[(self.i18n.t("delete-no"), true)], 0, &[]).is_some();
            });
        }
        match cancel {
            true => log!("pdf pages: {:?} given up while it was made", making.job.to.path),
            false => self.pdf_pages.save.step = Step::Making(making),
        }
    }

    /// Before the file is written: over the original always; into a new file when what is written in
    /// the form fields of the pages left out stays in it.
    pub(super) fn pdf_pages_save_window(&mut self, ctx: &egui::Context, job: Box<Job>, made: Made) {
        let how = job.how(&self.settings);
        let text = self.pdf_pages_save_text(&job, made.stuck, how);
        let id = "pdf-pages-save";
        let key = confirm::answer(ctx, &mut self.key_answer, id);
        let (title, yes) = match job.what {
            What::Save => ("save-title", "save-yes"),
            What::SaveAs => ("menu-save-copy", "save-yes"),
            What::Extract => ("pages-extract-title", "pages-extract-ok"),
        };
        let safe = job.what == What::Save && how == Deletion::Permanent;
        let question = Question::signed(safe, self.i18n.t(title), text);
        match confirm::yes_no(ctx, id, question, self.i18n.t(yes), true, self.i18n.t("delete-no"), key, safe) {
            Some(true) => self.pdf_pages_write(ctx, job, made),
            Some(false) => log!("pdf pages: {:?} not saved", job.to.path),
            None => self.pdf_pages.save.step = Step::Asking(job, made),
        }
    }

    fn pdf_pages_save_text(&self, job: &Job, stuck: bool, how: Deletion) -> String {
        let mut text = match job.what {
            What::Save => self.save_confirm_text(job.path(), how, false),
            _ => self.i18n.t_args("pages-new-file", &[("name", &md(source::name(&job.to.path)))]),
        };
        if job.what == What::Save && job.out > 0 {
            let out = self.i18n.t_args("pdfpages-save-removed", &[("n", &job.out.to_string())]);
            text = format!("{text}\n\n{out} {}", self.i18n.t_args("pages-remove-left", &[("left", &job.left.to_string())]));
        }
        if stuck {
            text = format!("{text}\n\n{}", self.i18n.t("pdfpages-form"));
        }
        text
    }

    /// At the bottom of the page: that the file is being written, then its name for some seconds.
    pub(super) fn pdf_pages_said(&mut self, ctx: &egui::Context) {
        let writing = matches!(self.pdf_pages.save.step, Step::Writing(..));
        let now = ctx.input(|i| i.time);
        self.pdf_pages.save.said.take_if(|(_, until)| *until <= now);
        let said = if writing { Some(self.i18n.t("status-saving")) } else { self.pdf_pages.save.said.as_ref().map(|s| s.0.clone()) };
        let Some(said) = said.filter(|_| self.pdf_pages_shown()) else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        egui::Area::new(egui::Id::unique("pdf-pages-said")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -56.0]).interactable(false).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).inner_margin(12.0).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if writing {
                        ui.add(egui::Spinner::new());
                    }
                    ui.label(said);
                });
            });
        });
    }
}
