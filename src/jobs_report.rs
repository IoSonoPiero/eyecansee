//! One report when several jobs in the corner boxes end (#328), and messages that wait for the
//! one open instead of taking its place (#329).

use eframe::egui;

use crate::App;
use crate::batch_summary::{Group, Summary, group_ui};
use crate::notice_list::{self, Entry, common_folder};
use crate::save_dialogs::{Head, Notice, copy_button, ended_text, md, notice_text, plain};

/// What a job said at its end, as a part of the report: its title in bold, its text and its
/// lists, what Copy takes, and the guide's page it names.
#[derive(Clone)]
pub(crate) struct Part {
    pub(crate) title: String,
    pub(crate) text: String,
    pub(crate) groups: Vec<Group>,
    pub(crate) copy: String,
    pub(crate) warning: bool,
    pub(crate) help: Option<&'static str>,
    /// The folder a copy went to, not the one open: Open the folder of a report when Convert gave
    /// none (#356).
    pub(crate) folder: Option<String>,
}

impl Part {
    pub(crate) fn of_notice(n: &Notice) -> Self {
        let (mut text, mut copy) = (n.text.clone(), n.copy.clone().unwrap_or_else(|| plain(&n.text)));
        if let Some([over, whole]) = &n.counted {
            (text, copy) = (format!("{over}\n\n{text}"), format!("{whole}\n\n{copy}"));
        }
        Part { title: n.title.clone(), text, groups: Vec::new(), copy, warning: n.warning, help: n.help, folder: n.open.clone() }
    }

    pub(crate) fn of_summary(s: &Summary) -> Self {
        Part { title: s.title.clone(), text: s.text.clone(), groups: s.groups.clone(), copy: s.copy.clone(), warning: s.warning, help: Some("help:convert"), folder: None }
    }
}

/// The report of several jobs, until closed; `open`: Convert's folder, for Open the folder.
#[derive(Clone)]
pub(crate) struct Report {
    pub(crate) parts: Vec<Part>,
    pub(crate) open: Option<String>,
}

impl Report {
    /// What Copy takes: each part under its title, every name included, a line between the jobs as
    /// in the window (empty lines are inside each of them too).
    pub(crate) fn copied(&self) -> String {
        self.parts.iter().map(|p| format!("{}\n{}", p.title, p.copy)).collect::<Vec<_>>().join("\n\n----------\n\n")
    }

    /// Where Open the folder goes: Convert's folder, else the last copy's into a folder not open
    /// (#356; Convert's was the only one before).
    pub(crate) fn folder(&self) -> Option<String> {
        self.open.clone().or_else(|| self.parts.iter().rev().find_map(|p| p.folder.clone()))
    }

    /// The guide's page for F1: the copy's when a part names it, else the first a part gives.
    pub(crate) fn help(&self) -> &'static str {
        let named = self.parts.iter().filter_map(|p| p.help);
        named.clone().find(|h| *h == "help:copy-move").or(named.clone().next()).unwrap_or("help:copy-move")
    }
}

/// A window that waits for the one open to close (#329).
pub(crate) enum Waiting {
    Notice(Notice),
    Summary(Summary),
    Report(Report),
}

impl Waiting {
    /// A job's report, which another job's part joins.
    fn join(&mut self, part: Part, open: Option<String>) -> bool {
        let report = match self {
            Waiting::Report(r) => r,
            Waiting::Summary(s) => {
                *self = Waiting::Report(Report { parts: vec![Part::of_summary(s)], open: s.open.clone() });
                let Waiting::Report(r) = self else { unreachable!() };
                r
            }
            Waiting::Notice(n) if n.job => {
                *self = Waiting::Report(Report { parts: vec![Part::of_notice(n)], open: None });
                let Waiting::Report(r) = self else { unreachable!() };
                r
            }
            Waiting::Notice(_) => return false,
        };
        report.parts.push(part);
        report.open = report.open.take().or(open);
        true
    }
}

impl App {
    /// A message, a job's report or a report, or the window open (a message, a report) is
    /// already up: it waits (#329).
    fn reporting(&self) -> bool {
        self.notice.is_some() || self.batch_summary.is_some() || self.jobs_report.is_some()
    }

    /// A message from something that ended in the background (a batch rotation, an export): it
    /// waits while another message is open, instead of taking its place (#329).
    pub(crate) fn tell_notice(&mut self, n: Notice) {
        self.show_or_wait(Waiting::Notice(n));
    }

    /// In the queue, behind those waiting already: a new one does not pass them (audit 27/11 F.5).
    fn show_or_wait(&mut self, w: Waiting) {
        self.waiting.push_back(w);
        self.next_waiting();
    }

    /// The window closed: the next one waiting comes.
    pub(crate) fn next_waiting(&mut self) {
        if self.reporting() {
            return;
        }
        match self.waiting.pop_front() {
            Some(Waiting::Notice(n)) => self.notice = Some(n),
            Some(Waiting::Summary(s)) => self.batch_summary = Some(s),
            Some(Waiting::Report(r)) => self.jobs_report = Some(r),
            None => {}
        }
    }

    /// A job ended with `part` to say (`alone`: its window when no other job's report is up):
    /// it joins the job report open or waiting; else the copies remembered come with it.
    pub(crate) fn job_ended(&mut self, part: Part, open: Option<String>, alone: Waiting) {
        if self.join_report(part.clone(), open.clone()) {
            return;
        }
        if self.jobs_quiet.is_empty() {
            self.show_or_wait(alone);
        } else {
            let mut parts = std::mem::take(&mut self.jobs_quiet);
            parts.push(part);
            self.show_or_wait(Waiting::Report(Report { parts, open }));
        }
    }

    /// A copy or an export ended with nothing to say alone (`part`): in the job report up, else remembered
    /// while another job runs, else nothing, as before.
    pub(crate) fn quiet_job(&mut self, part: Part) {
        if self.join_report(part.clone(), None) {
            return;
        }
        self.jobs_quiet.push(part);
        self.quiet_dropped();
    }

    /// Those that ended with nothing to say are no more to be told, once no other job is under way: a
    /// Convert, a copy, an export (#312) or an encryption. Also at the end of one that says nothing
    /// itself, cancelled: they would come up in the report of another job later (audit 30/12 N23.1).
    pub(crate) fn quiet_dropped(&mut self) {
        if !self.job_running() {
            self.jobs_quiet.clear();
        }
    }

    fn job_running(&self) -> bool {
        self.batch.as_ref().is_some_and(crate::batch_page::Window::running) || self.transfer.is_some() || self.export_said.running() || self.crypt.job.is_some()
    }

    /// The files encrypted by Windows that what was being written (a save, a paste, the settings) left in clear
    /// (`in_clear`), told once nothing is any more: in the report of the copy when it has one.
    pub(crate) fn tell_in_clear(&mut self) {
        if !crate::replace::in_clear::any() || self.job_running() || !self.saving.is_empty() {
            return;
        }
        let paths: Vec<String> = crate::replace::in_clear::take().iter().map(|p| crate::source::shown_path(&p.to_string_lossy()).into_owned()).collect();
        if paths.is_empty() {
            return;
        }
        let top = common_folder(paths.iter().map(String::as_str));
        let part = notice_list::Part::of(&self.i18n, "in-clear-heading", "in-clear-why", paths.iter().map(|p| Entry::below(top, p)).collect());
        let notice = Notice { job: true, ..notice_list::told(&self.i18n, self.i18n.t("in-clear-title"), ["", ""], vec![part]) };
        self.job_ended(Part::of_notice(&notice), None, Waiting::Notice(notice));
    }

    /// `part` added to the job report open (or to a job's report open, which becomes one), or
    /// to one waiting behind a message.
    fn join_report(&mut self, part: Part, open: Option<String>) -> bool {
        let up = if let Some(r) = self.jobs_report.take() {
            Some(Waiting::Report(r))
        } else if let Some(s) = self.batch_summary.take() {
            Some(Waiting::Summary(s))
        } else if self.notice.as_ref().is_some_and(|n| n.job) {
            self.notice.take().map(Waiting::Notice)
        } else {
            None
        };
        if let Some(mut w) = up {
            w.join(part, open);
            let Waiting::Report(r) = w else { unreachable!("joined is a report") };
            self.jobs_report = Some(r);
            return true;
        }
        self.waiting.iter_mut().any(|w| w.join(part.clone(), open.clone()))
    }

    /// The report of several jobs, until closed (Close, Enter or Esc close it all).
    pub(crate) fn jobs_report_window(&mut self, ctx: &egui::Context) {
        let Some(r) = self.jobs_report.take() else { return };
        let id = "jobs-report";
        let mut close = crate::confirm::answer(ctx, &mut self.key_answer, id) == Some(false);
        let mut go = None;
        let covered = self.folder_covered();
        let t = |id| self.i18n.t(id);
        let (title, open_label, covered_hint, close_label, tip) = (t("jobs-report-title"), t("summary-open-folder"), t("summary-open-covered"), t("notice-close"), t("notice-copy"));
        let warning = r.parts.iter().any(|p| p.warning);
        // As every message window (`save_dialogs::message`).
        let sign = Head { title: &title, warning }.sign();
        crate::ask_look::modal(ctx, id, |ui| {
            crate::ask_look::told(ui, sign, &title, "", crate::ask_look::LISTS, &mut |ui| {
                for (i, p) in r.parts.iter().enumerate() {
                    // A line between the parts, and each title in bold as the headings of the
                    // lists (Piero, 24/11: `strong` only darkened it).
                    if i > 0 {
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(6.0);
                    }
                    notice_text(ui, &format!("**{}**", md(&p.title)));
                    ui.add_space(2.0);
                    ended_text(ui, &p.text);
                    p.groups.iter().for_each(|g| group_ui(ui, g, None));
                }
            });
            let mut labels = vec![(close_label.clone(), true)];
            if r.folder().is_some() {
                labels.push((open_label.clone(), !covered));
            }
            match crate::ask_look::buttons(ui, id, &labels, 0, &[None, Some(covered_hint.clone())]) {
                Some(0) => close = true,
                Some(_) => go = r.folder(),
                None => {}
            }
            copy_button(ui, id, &tip, || r.copied());
        });
        if let Some(address) = go {
            log!("jobs report: Open the folder {:?}", crate::address::without_password(&address));
            self.open_folder_after_batch(ctx, address);
            close = true;
        }
        if close {
            log!("jobs report: closed");
            self.next_waiting();
        } else {
            self.jobs_report = Some(r);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use crate::audit_family_1::{Harness, folder, own_folder};
    use crate::loader::Msg;

    fn message(title: &str) -> crate::save_dialogs::Notice {
        crate::save_dialogs::Notice::new(title.into(), "Read me".into())
    }

    /// A copy into the folder open ends as `r`, with a link left out when `say` (something to
    /// say alone).
    pub(crate) fn copy_ends(h: &mut Harness, say: bool, r: Result<(), crate::source::Error>) -> Arc<crate::transfer::Progress> {
        let p = Arc::new(crate::transfer::Progress::default());
        if say {
            // Found below a folder, which arrived.
            p.links_skipped.lock().unwrap().push("collegamenti/self".to_string());
            p.did.lock().unwrap().push(crate::file_undo::Did::Item { from: "collegamenti/".into(), to: "collegamenti/".into() });
        }
        h.app.transfer = Some((p.clone(), false, h.app.base.clone(), h.app.dir.clone()));
        h.frame(Vec::new());
        h.app.tx.send(Msg::Pasted(Vec::new(), r)).unwrap();
        h.frame(Vec::new());
        h.frame(Vec::new());
        p
    }

    /// A Convert starts on the first file; `end` ends it.
    pub(crate) fn convert_runs(h: &mut Harness) -> Arc<crate::batch::Progress> {
        let (w, p) = crate::batch_page::running(&h.app.dir.clone(), vec![format!("{}a.png", h.app.dir)]);
        h.app.batch = Some(w);
        h.frame(Vec::new());
        p
    }

    pub(crate) fn convert_ends(h: &mut Harness, p: &crate::batch::Progress) {
        p.finished.store(true, Ordering::Relaxed);
        h.frame(Vec::new());
        h.frame(Vec::new());
    }

    /// #329: the end of a batch rotation does not take the place of a message open.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_rotation_ending_keeps_the_message_open() {
        if own_folder("jobs_report::tests::a_rotation_ending_keeps_the_message_open") {
            return;
        }
        let mut h = Harness::new(&folder("rotation-over-message", &["a.png"]));
        h.app.notice = Some(message("First message"));
        h.app.grid_save.batch_saved = Some((crate::transform::Op::Cw, 0, 0));
        h.app.grid_save.batch = vec![(h.app.base.clone(), format!("{}a.png", h.app.dir))];
        h.app.tx.send(Msg::Replaced(h.app.base.clone(), format!("{}a.png", h.app.dir), Err((crate::loader::SKIPPED, "a.png".into())))).unwrap();
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert_eq!(h.app.notice.as_ref().map(|n| n.title.as_str()), Some("First message"), "the end of the rotation replaced the message open");
    }

    /// A file of the editor saved while a flip of the grid is being saved: the grid's window counts
    /// the files of the grid only, and does not call its own one that failed meanwhile.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn another_save_is_not_of_the_batch() {
        if own_folder("jobs_report::tests::another_save_is_not_of_the_batch") {
            return;
        }
        let mut h = Harness::new(&folder("batch-and-another", &["a.png", "b.png"]));
        let (base, dir) = (h.app.base.clone(), h.app.dir.clone());
        for other in [Ok(()), Err(("error-detail", "made up".to_string()))] {
            (h.app.notice, h.app.error) = (None, None);
            h.app.saving.begin(&base, format!("{dir}a.png"));
            h.app.saving.begin(&base, format!("{dir}b.png"));
            h.app.grid_save.batch_saved = Some((crate::transform::Op::FlipH, 0, 0));
            h.app.grid_save.batch = vec![(base.clone(), format!("{dir}a.png"))];
            for (name, r) in [("b.png", other), ("a.png", Ok(()))] {
                h.app.tx.send(Msg::Replaced(base.clone(), format!("{dir}{name}"), r)).unwrap();
            }
            h.until(|a| a.notice.is_some(), "the end of the flip");
            let one = h.app.i18n.t_args("batch-done", &[("n", "1"), ("op", "tf-flip-h"), ("what", "images")]);
            assert_eq!(h.app.notice.as_ref().map(|n| n.text.as_str()), Some(one.as_str()));
        }
    }

    /// #329: the end of a model export does not take the place of a message open.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_export_ending_keeps_the_message_open() {
        if own_folder("jobs_report::tests::an_export_ending_keeps_the_message_open") {
            return;
        }
        let mut h = Harness::new(&folder("export-over-message", &["a.png"]));
        h.app.notice = Some(message("First message"));
        h.app.export_said.start(1);
        h.app.tx.send(Msg::Exported(Err(("a.obj".into(), "boom".into())))).unwrap();
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert_eq!(h.app.notice.as_ref().map(|n| n.title.as_str()), Some("First message"), "the end of the export replaced the message open");
    }

    /// #328: a copy with something to say and a Convert that end together give one window, in
    /// both orders, not one over the other.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_copy_and_a_convert_end_in_one_window() {
        if own_folder("jobs_report::tests::a_copy_and_a_convert_end_in_one_window") {
            return;
        }
        for convert_first in [false, true] {
            let mut h = Harness::new(&folder(if convert_first { "jobs-convert-copy" } else { "jobs-copy-convert" }, &["a.png"]));
            let p = convert_runs(&mut h);
            if convert_first {
                convert_ends(&mut h, &p);
                copy_ends(&mut h, true, Ok(()));
            } else {
                copy_ends(&mut h, true, Ok(()));
                convert_ends(&mut h, &p);
            }
            let open = [h.app.notice.is_some(), h.app.batch_summary.is_some()];
            assert_eq!(open, [false, false], "convert first {convert_first}: a window of one of the two alone");
            assert!(h.app.jobs_report.as_ref().is_some_and(|r| r.parts.len() == 2) && h.app.waiting.is_empty(), "convert first {convert_first}: not one window with both");
        }
    }

    /// EFSDIR: the files that Windows encrypted and whose new version it refused to encrypt are told once,
    /// all together, when nothing is being written any more: in the window of the copy when it has one, else
    /// in their own. Not one that is no longer there.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn files_left_in_clear_are_told_once_at_the_end() {
        if own_folder("jobs_report::tests::files_left_in_clear_are_told_once_at_the_end") {
            return;
        }
        for say in [false, true] {
            let dir = folder(if say { "in-clear-beside" } else { "in-clear-alone" }, &["a.png", "b.png"]);
            let mut h = Harness::new(&dir);
            h.app.transfer = Some((Arc::default(), false, h.app.base.clone(), h.app.dir.clone()));
            ["a.png", "gone.png", "b.png"].iter().for_each(|name| crate::replace::in_clear::left(&dir.join(name)));
            h.frame(Vec::new());
            assert!(h.app.notice.is_none() && h.app.jobs_report.is_none(), "told before the copy ended");
            copy_ends(&mut h, say, Ok(()));
            let text = match (&h.app.notice, &h.app.jobs_report) {
                (Some(n), None) if !say => n.copy.clone().unwrap_or_default(),
                (None, Some(r)) if say => r.copied(),
                (n, r) => panic!("say {say}: {:?}, {:?}", n.as_ref().map(|n| &n.text), r.as_ref().map(|r| r.copied())),
            };
            assert!(["a.png", "b.png"].iter().all(|name| text.contains(&*dir.join(name).to_string_lossy())) && !text.contains("gone.png"), "{text}");
            (h.app.notice, h.app.jobs_report) = (None, None);
            h.frame(Vec::new());
            assert!(h.app.notice.is_none() && h.app.waiting.is_empty(), "told again");
        }
    }

    /// Audit 30/12 N23.1: a copy that ended with nothing to say while an encryption ran, which is then
    /// cancelled: no report of the two comes, and the Convert after them has its own window alone. With the
    /// Convert still running at Cancel, its report has the copy.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_copy_beside_a_cancelled_encryption_is_not_told_later() {
        if own_folder("jobs_report::tests::a_copy_beside_a_cancelled_encryption_is_not_told_later") {
            return;
        }
        for beside in [false, true] {
            let mut h = Harness::new(&folder(&format!("jobs-crypt-cancelled-{beside}"), &["a.png"]));
            let job = crate::crypt_app::tests::made_up(&h, crate::crypt::Phase::Encrypting);
            job.cancel();
            h.app.crypt.job = Some(job);
            let running = beside.then(|| convert_runs(&mut h));
            copy_ends(&mut h, false, Ok(()));
            assert_eq!(h.app.jobs_quiet.len(), 1);
            h.app.tx.send(Msg::Crypt(Box::new(crate::crypt_job::Ended::Encrypted(Err(crate::crypt::Error::Stopped))))).unwrap();
            h.frame(Vec::new());
            assert_eq!(h.app.jobs_quiet.len(), usize::from(beside), "Convert beside {beside}");
            let p = running.unwrap_or_else(|| convert_runs(&mut h));
            convert_ends(&mut h, &p);
            let told = (h.app.batch_summary.is_some(), h.app.jobs_report.as_ref().map(|r| r.parts.len()), h.app.jobs_quiet.len());
            assert_eq!(told, if beside { (false, Some(2), 0) } else { (true, None, 0) }, "Convert beside {beside}");
        }
    }

    /// Audit 30/12 R16.2: the same with a password that does not open the file to decrypt, asked again and
    /// then given up.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_copy_beside_a_wrong_password_is_not_told_later() {
        if own_folder("jobs_report::tests::a_copy_beside_a_wrong_password_is_not_told_later") {
            return;
        }
        for beside in [false, true] {
            let dir = folder(&format!("jobs-password-wrong-{beside}"), &["a.png"]);
            // Never read: the job is made up.
            std::fs::write(dir.join("b.png.age"), b"made up").unwrap();
            let mut h = Harness::new(&dir);
            h.until(|a| a.files().len() == 2, "the folder");
            h.app.open_decrypt(Some(h.app.files()[1].path.clone()));
            h.app.crypt.decrypt.as_mut().expect("the password not asked").trying = true;
            h.app.crypt.job = Some(crate::crypt_app::tests::made_up(&h, crate::crypt::Phase::Decrypting));
            let running = beside.then(|| convert_runs(&mut h));
            copy_ends(&mut h, false, Ok(()));
            assert_eq!(h.app.jobs_quiet.len(), 1);
            h.app.tx.send(Msg::Crypt(Box::new(crate::crypt_job::Ended::Decrypted(Err(crate::crypt::Error::WrongPassword))))).unwrap();
            h.frame(Vec::new());
            assert!(h.app.crypt.decrypt.as_ref().is_some_and(|w| !w.trying), "not asked again");
            assert_eq!(h.app.jobs_quiet.len(), usize::from(beside), "Convert beside {beside}");
            h.key(egui::Key::Escape);
            h.frame(Vec::new());
            assert!(h.app.crypt.decrypt.is_none(), "the password still asked");
            let p = running.unwrap_or_else(|| convert_runs(&mut h));
            convert_ends(&mut h, &p);
            let told = (h.app.batch_summary.is_some(), h.app.jobs_report.as_ref().map(|r| r.parts.len()), h.app.jobs_quiet.len());
            assert_eq!(told, if beside { (false, Some(2), 0) } else { (true, None, 0) }, "Convert beside {beside}");
        }
    }

    /// #312: an export that ends while a Convert runs joins its report, as a copy does: with
    /// nothing to say, its line (remembered until the Convert ends); with a model not exported,
    /// its message as a part, whose title says whether another one was (#454).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_export_joins_the_report_of_a_convert() {
        if own_folder("jobs_report::tests::an_export_joins_the_report_of_a_convert") {
            return;
        }
        for (dir, models, title) in [("quiet", &[true][..], "model-export-done-title"), ("failed", &[false], "model-export-none-title"), ("one-failed", &[true, false], "model-export-partly-title")] {
            let failed = models.contains(&false);
            let mut h = Harness::new(&folder(&format!("export-convert-{dir}"), &["a.png"]));
            let p = convert_runs(&mut h);
            h.app.export_said.start(models.len());
            let dir = h.app.dir.clone();
            for ok in models {
                let r = if *ok { Ok((format!("{dir}a.obj"), format!("{dir}a.ply"), Vec::new())) } else { Err((format!("{dir}b.ply"), "boom".to_string())) };
                h.app.tx.send(Msg::Exported(r)).unwrap();
            }
            h.frame(Vec::new());
            convert_ends(&mut h, &p);
            let r = h.app.jobs_report.clone().unwrap_or_else(|| panic!("failed {failed}: no report of the two jobs"));
            assert_eq!(r.parts.len(), 2, "failed {failed}");
            assert!(r.parts.iter().any(|p| p.title == h.app.i18n.t(title) && p.warning == failed), "{title}: no part of the export");
            assert!(h.app.notice.is_none() && h.app.batch_summary.is_none(), "failed {failed}: a window besides the report");
        }
    }

    /// #328: Enter closes the whole report of two jobs, and nothing is left under it; the
    /// report has a part for each, in the order they ended, under "Jobs finished".
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn one_report_for_two_jobs_closed_at_once() {
        if own_folder("jobs_report::tests::one_report_for_two_jobs_closed_at_once") {
            return;
        }
        let mut h = Harness::new(&folder("jobs-enter", &["a.png"]));
        let p = convert_runs(&mut h);
        convert_ends(&mut h, &p);
        copy_ends(&mut h, true, Ok(()));
        let r = h.app.jobs_report.clone().expect("no jobs report");
        let titles: Vec<&str> = r.parts.iter().map(|p| p.title.as_str()).collect();
        let t = |id| h.app.i18n.t(id);
        assert_eq!(titles, [t("batch-title"), t("transfer-copied-partly")], "the parts and their order");
        assert!(r.copied().contains("\n\n----------\n\n"), "no line between the jobs: {}", r.copied());
        assert!(r.copied().contains(&format!("{}\n", t("batch-title"))) && r.copied().contains("collegamenti/self"), "{}", r.copied());
        assert_eq!(h.app.help_spot(&h.ctx), "help:copy-move", "F1: the copy's page, which a part names");
        crate::window_keys::tab_goes_through(&mut h, crate::window_keys::modal("jobs-report"), |a| a.jobs_report.is_some(), 1, true);
        h.key(egui::Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.jobs_report.is_none() && h.app.notice.is_none() && h.app.batch_summary.is_none(), "Enter left a window");
    }

    /// #328: a copy that ends quietly while a Convert runs shows nothing, then is at the top of
    /// Convert's report; cancelled, it says so with what was done before Cancel.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_quiet_copy_joins_the_next_report() {
        if own_folder("jobs_report::tests::a_quiet_copy_joins_the_next_report") {
            return;
        }
        let mut h = Harness::new(&folder("jobs-quiet", &["a.png"]));
        let p = convert_runs(&mut h);
        let copy = copy_ends(&mut h, false, Ok(()));
        assert!(h.app.notice.is_none() && h.app.jobs_report.is_none(), "a quiet copy opened a window");
        drop(copy);
        let cancelled = {
            let p = Arc::new(crate::transfer::Progress::default());
            p.files.store(2, Ordering::Relaxed);
            p.files_total.store(5, Ordering::Relaxed);
            p
        };
        h.app.transfer = Some((cancelled, false, h.app.base.clone(), h.app.dir.clone()));
        h.frame(Vec::new());
        h.app.tx.send(Msg::Pasted(Vec::new(), Err(("error-cancelled", String::new())))).unwrap();
        h.frame(Vec::new());
        p.cancel.store(true, Ordering::Relaxed);
        convert_ends(&mut h, &p);
        let r = h.app.jobs_report.clone().expect("no jobs report");
        let titles: Vec<&str> = r.parts.iter().map(|p| p.title.as_str()).collect();
        let t = |id| h.app.i18n.t(id);
        assert_eq!(titles, [t("transfer-copied"), t("transfer-copy-cancelled"), t("batch-title")], "the quiet copies at the top");
        // The line with the counts, whatever the folder: what comes before and after it.
        let line = h.app.i18n.t_args("transfer-done-before-cancel", &[("n", "2"), ("total", "5"), ("dir", "\u{1}")]);
        let (before, after) = line.split_once('\u{1}').unwrap();
        assert!(r.parts[1].text.starts_with(before) && r.parts[1].text.ends_with(after), "{}", r.parts[1].text);
        h.key(egui::Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.jobs_quiet.is_empty() && h.app.jobs_report.is_none());
    }

    /// #328: with the first report closed, the job that ends later has its own, as before; a
    /// quiet copy with no other job running says nothing and is not kept.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_report_closed_leaves_the_next_job_alone() {
        if own_folder("jobs_report::tests::a_report_closed_leaves_the_next_job_alone") {
            return;
        }
        let mut h = Harness::new(&folder("jobs-alone", &["a.png"]));
        let p = convert_runs(&mut h);
        convert_ends(&mut h, &p);
        assert!(h.app.batch_summary.is_some() && h.app.jobs_report.is_none(), "one job: Convert's summary as before");
        h.key(egui::Key::Enter);
        h.frame(Vec::new());
        copy_ends(&mut h, true, Ok(()));
        assert!(h.app.notice.as_ref().is_some_and(|n| n.title == h.app.i18n.t("transfer-copied-partly")) && h.app.jobs_report.is_none(), "the copy's message alone");
        h.key(egui::Key::Enter);
        h.frame(Vec::new());
        copy_ends(&mut h, false, Ok(()));
        assert!(h.app.notice.is_none() && h.app.jobs_quiet.is_empty(), "a quiet copy alone said something, or was kept");
    }

    /// #356: a report of a Convert and a copy into a folder not open opens Convert's folder, in
    /// both orders, as before copies had one; the copy's when Convert has none, or with an export.
    #[test]
    fn convert_folder_before_the_copy_folder() {
        use super::{Part, Waiting};
        let copy = || Waiting::Notice(crate::save_dialogs::Notice { job: true, open: Some("/copied/".into()), ..message("Copy finished") });
        let copy_part = || match copy() {
            Waiting::Notice(n) => Part::of_notice(&n),
            _ => unreachable!(),
        };
        let convert = |open: Option<&str>| crate::batch_summary::Summary { title: "Convert".into(), text: String::new(), warning: false, groups: Vec::new(), open: open.map(String::from), copy: String::new() };
        let joined = |mut w: Waiting, part: Part, open: Option<&str>| {
            assert!(w.join(part, open.map(String::from)));
            let Waiting::Report(r) = w else { panic!("not a report") };
            r.folder()
        };
        let convert_part = |open| Part::of_summary(&convert(open));
        // The triangle of a Convert that left files out stays in the report (FINOP).
        assert!(!convert_part(None).warning && Part::of_summary(&crate::batch_summary::Summary { warning: true, ..convert(None) }).warning);
        assert_eq!(joined(copy(), convert_part(Some("/converted/")), Some("/converted/")).as_deref(), Some("/converted/"), "copy first");
        assert_eq!(joined(Waiting::Summary(convert(Some("/converted/"))), copy_part(), None).as_deref(), Some("/converted/"), "Convert first");
        assert_eq!(joined(Waiting::Summary(convert(None)), copy_part(), None).as_deref(), Some("/copied/"), "Convert saved in the folder open");
        assert_eq!(joined(copy(), Part { folder: None, ..copy_part() }, None).as_deref(), Some("/copied/"), "a copy, then a job with no folder");
    }

    /// #329: a message that comes while another is open waits and shows when the first is
    /// closed; Enter closes one at a time.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_message_waits_for_the_one_open() {
        if own_folder("jobs_report::tests::a_message_waits_for_the_one_open") {
            return;
        }
        let mut h = Harness::new(&folder("jobs-wait", &["a.png"]));
        h.app.notice = Some(message("First message"));
        copy_ends(&mut h, true, Ok(()));
        h.app.tell_notice(message("Third message"));
        h.frame(Vec::new());
        let shown = |h: &Harness| h.app.notice.as_ref().map(|n| n.title.clone());
        assert_eq!(shown(&h).as_deref(), Some("First message"));
        for next in [h.app.i18n.t("transfer-copied-partly"), "Third message".to_string()] {
            h.key(egui::Key::Enter);
            h.frame(Vec::new());
            assert_eq!(shown(&h).as_deref(), Some(next.as_str()), "after Enter");
        }
        h.key(egui::Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.notice.is_none() && h.app.waiting.is_empty());
    }

    /// Audit 27/11 F.5 (Windows): the message "The phone is not answering" closes by itself when
    /// the phone answers; the end of the copy, come in the same frame and waiting behind it, was
    /// left in the queue, and a message come after it went in front of it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_message_waiting_behind_the_stall_comes_when_it_closes() {
        if own_folder("jobs_report::tests::a_message_waiting_behind_the_stall_comes_when_it_closes") {
            return;
        }
        let mut h = Harness::new(&folder("jobs-stall", &["a.png"]));
        h.app.phone_stall_on(Some(("a.jpg".into(), 20, "upload".into())));
        assert!(h.app.stall_notice.is_some() && h.app.notice.is_some(), "the stall message not shown");
        h.app.tell_notice(message("Copy finished"));
        h.app.phone_stall_on(None);
        let shown = |h: &Harness| h.app.notice.as_ref().map(|n| n.title.clone());
        assert_eq!(shown(&h).as_deref(), Some("Copy finished"), "the message waiting behind the stall did not come");
        h.app.notice = None;
        h.app.waiting.push_back(super::Waiting::Notice(message("Second")));
        h.app.tell_notice(message("Third"));
        assert_eq!(shown(&h).as_deref(), Some("Second"), "a message passed the one waiting before it");
    }

    /// Audit 27/11 A.3 (F.6 a): the messages of other jobs ended in the background (a kept copy
    /// saved, a Save not possible) took the place of the message open, as before #329; they wait
    /// behind it, and come one at a time.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn background_messages_wait_for_the_one_open() {
        if own_folder("jobs_report::tests::background_messages_wait_for_the_one_open") {
            return;
        }
        let mut h = Harness::new(&folder("jobs-tell", &["a.png"]));
        h.app.notice = Some(message("First message"));
        h.app.tx.send(Msg::KeptSaved("/kept/a.jpg".into(), "/copies/a.jpg".into(), Ok("/copies/a.jpg".into()))).unwrap();
        h.app.tx.send(Msg::Prepared(h.app.base.clone(), "a.tif".into(), Default::default(), Err((crate::loader::SKIPPED, "a.tif".into())))).unwrap();
        h.frame(Vec::new());
        let shown = |h: &Harness| h.app.notice.as_ref().map(|n| n.title.clone());
        assert_eq!(shown(&h).as_deref(), Some("First message"), "a message from the background took the place of the one open");
        for next in [h.app.i18n.t("kept-saved-title"), h.app.i18n.t("save-not-possible")] {
            h.key(egui::Key::Enter);
            h.frame(Vec::new());
            assert_eq!(shown(&h).as_deref(), Some(next.as_str()), "after Enter");
        }
        assert!(h.app.notice.as_ref().is_some_and(|n| n.warning), "a Save not possible without the triangle");
    }
}
