//! Undo of the last move or copy of files in the app (#377): Ctrl+Z in the grid and Edit > Undo
//! start it (`file_undo::undo`, in the background), a box in the corner shows it when it takes
//! more than a moment (a move back from another disk), and its end is said in the status bar, or
//! in a message listing what was left as it was. The logic is in `file_undo`.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use eframe::egui::{self, Key, Modifiers};

use crate::App;
use crate::file_undo::{Last, Record, Report, Undoing, Why};
use crate::jobs_report::{Part as JobPart, Waiting};
use crate::notice_list::{Entry, Part, told};
use crate::save_dialogs::{Notice, md};

/// Seconds an undo runs before its box shows: a rename is done before.
pub(crate) const BOX_AFTER: f64 = 0.5;

/// Seconds after the ✕ during an undo before EyeCanSee closes anyway, the undo not stopped: as a
/// copy after "Close EyeCanSee" (`quit_phone::AT_MOST`).
const CLOSE_AT_MOST: f64 = 40.0;

/// What Undo of files can do, and the undo running.
#[derive(Default)]
pub(crate) struct Files {
    pub(crate) last: Last,
    running: Option<Running>,
    /// When the window was closed during an undo (egui's clock): it closes once the undo stopped,
    /// or `CLOSE_AT_MOST` later all the same.
    quit: Option<f64>,
    /// The question of the ✕ during an undo is open (LL, 16/12).
    asking: bool,
    /// The last paste, ended, whose undo is still being made (`file_undo::seal`, after the end:
    /// audit 6/12, F.4): Undo waits for it, never undoing the paste before.
    sealing: Option<Arc<crate::transfer::Progress>>,
    /// The open folder, read again after an undo that may have taken it away: gone, the bar keeps
    /// what it says of the undo (`folder_gone`).
    pub(crate) reread: Option<String>,
}

struct Running {
    u: Arc<Undoing>,
    rec: Record,
    since: f64,
}

/// Why Undo of files is off (Fluent id), for the key and for the menu (ANNMUT): a copy, a move or an undo
/// under way; nothing to undo; the last move or copy had a phone or a server; in the viewer (`viewing`, but
/// for the file just saved: `App::save_in_view`) something of other files, which the grid undoes.
pub(crate) fn undo_id(viewing: bool, busy: bool, last: &Last) -> Option<&'static str> {
    match last {
        _ if busy => Some("off-undo-busy"),
        Last::Nothing => Some("edit-off-undo"),
        Last::Remote => Some("off-undo-remote"),
        Last::Saved(why) => Some(why),
        Last::Local(_) if viewing => Some("tb-off-viewer"),
        Last::Local(_) => None,
    }
}

/// The menu's label for what can be undone: the move or the copy, by name.
pub(crate) fn undo_label(last: &Last) -> &'static str {
    match last {
        Last::Local(r) if r.saved => "menu-undo-save",
        Last::Local(r) if r.cut => "menu-undo-move",
        Last::Local(_) => "menu-undo-copy",
        _ => "menu-undo",
    }
}

impl Files {
    /// The close at the end of an undo held back (Cancel to the question about a turned image):
    /// the next undo does not close EyeCanSee at its end. One under way keeps it.
    pub(crate) fn stay_open(&mut self) {
        if self.running.is_none() {
            self.quit = None;
        }
    }
}

impl App {
    pub(crate) fn undoing_files(&self) -> bool {
        self.files_undo.running.is_some()
    }

    /// The question of the ✕ during an undo is open.
    pub(crate) fn undo_quit_asking(&self) -> bool {
        self.files_undo.asking
    }

    /// That question is open, or EyeCanSee closes once the undo has stopped.
    pub(crate) fn undo_quit_waits(&self) -> bool {
        self.files_undo.asking || self.files_undo.quit.is_some() && self.undoing_files()
    }

    pub(crate) fn undo_files_off(&self) -> Option<String> {
        undo_id(self.viewing.is_some() && !self.save_in_view(), self.undo_busy(), &self.files_undo.last).map(|id| self.i18n.t(id))
    }

    fn undo_busy(&self) -> bool {
        self.transfer.is_some() || self.paste_ask.is_some() || self.undoing_files() || self.files_undo.sealing.is_some()
    }

    /// The viewer shows the file of the last save, with no turn of its own to take back: Undo takes
    /// the save back from there too (ANNVIS; Piero, 2/1).
    fn save_in_view(&self) -> bool {
        let (Last::Local(rec), Some(shown)) = (&self.files_undo.last, self.viewing.and_then(|i| self.files().get(i))) else { return false };
        rec.saved && self.turn.is_none() && self.place_open(&rec.to_base) && rec.entries.first().is_some_and(|e| e.to_path == shown.path)
    }

    /// Ctrl+Z in the viewer, with no turn to take back: the save of the file shown, or the status bar says
    /// why not: nothing to undo anywhere, or something of another file, which the grid undoes.
    pub(crate) fn undo_save_in_view(&mut self, ctx: &egui::Context) {
        let why = self.undo_files_off().or_else(|| self.waits(&crate::Act::UndoFiles));
        self.undo_files_or_say(ctx, why);
    }

    /// Undoes, or says in the status bar `why` not.
    fn undo_files_or_say(&mut self, ctx: &egui::Context, why: Option<String>) {
        match why {
            Some(why) => {
                // One line: the status bar keeps its height.
                self.status.status_note = Some(crate::save_dialogs::plain(&why).replace('\n', " "));
                self.status.note_until = Some(ctx.input(|i| i.time) + 6.0);
            }
            None => self.undo_files(ctx),
        }
    }

    /// Edit > Undo, with the shortcut.
    pub(crate) fn undo_files_item(&self) -> (String, String) {
        (self.i18n.t(undo_label(&self.files_undo.last)), self.i18n.t("key-undo"))
    }

    /// Ctrl+Z over the grid (in the viewer it undoes the turns, `turn_undo`, then the save of the file
    /// shown, `undo_save_in_view`), whichever has the
    /// keyboard, the grid or a block of the panel on the left: a click there to open the folder of
    /// a paste left Ctrl+Z without effect (CZPAN). Not from a field, nor while the grid turns
    /// (`list_hidden`). When there is nothing it can undo, the status bar says why, as the tip of
    /// the menu's entry.
    pub(crate) fn undo_files_key(&mut self, ctx: &egui::Context) {
        // A window that asks or tells is on top, or the guide: the keys are not the grid's.
        let elsewhere = self.asking() || self.help.open || self.list_hidden() || ctx.egui_wants_keyboard_input();
        // Ctrl+Z alone: Shift or Alt held too is another shortcut (Ctrl+Shift+Z is Redo elsewhere, D530),
        // which `consume_key` takes for it.
        let other = |e: &egui::Event| matches!(e, egui::Event::Key { key: Key::Z, pressed: true, modifiers, .. } if modifiers.shift || modifiers.alt);
        if elsewhere || ctx.input(|i| i.events.iter().any(other)) || !ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) {
            return;
        }
        let why = self.undo_files_off().or_else(|| self.waits(&crate::Act::UndoFiles));
        self.undo_files_or_say(ctx, why);
    }

    /// The end of a paste: its undo, if it did something, takes the place of the one before. It is
    /// made after the end (`file_undo::seal`): until then Undo waits, and the one before is gone.
    pub(crate) fn undo_after_paste(&mut self, p: &Arc<crate::transfer::Progress>) {
        if p.did.lock().unwrap().is_empty() {
            return;
        }
        self.files_undo.last = Last::Nothing;
        self.files_undo.sealing = Some(p.clone());
        self.undo_made();
    }

    /// Each frame: the undo of the last paste, once made, can be done.
    pub(crate) fn undo_made(&mut self) {
        if let Some(last) = self.files_undo.sealing.as_ref().and_then(|p| p.undo.get().cloned()) {
            self.files_undo.last = last;
            self.files_undo.sealing = None;
        }
    }

    /// Undoes the last move or copy, in the background; once only (no redo, as GNOME Files).
    pub(crate) fn undo_files(&mut self, ctx: &egui::Context) {
        if self.undo_files_off().is_some() {
            return;
        }
        let Last::Local(rec) = std::mem::take(&mut self.files_undo.last) else { return };
        log!("undo of the last {}: {} items", if rec.saved { "save" } else if rec.cut { "move" } else { "copy" }, rec.entries.len());
        let u = Arc::new(Undoing { total: rec.items(), ..Default::default() });
        let (task_rec, task_u, task_ctx) = (rec.clone(), u.clone(), ctx.clone());
        self.rt.spawn(async move {
            let report = crate::file_undo::undo(task_rec, None, task_u.clone()).await;
            let _ = task_u.report.set(report);
            task_ctx.request_repaint();
        });
        self.files_undo.running = Some(Running { u, rec, since: ctx.input(|i| i.time) });
    }

    /// The ✕ during an undo: it asks first (LL, 16/12: stopped without a word, the files were left
    /// part back, part where they were put, and no Ctrl+Z for them after the close), in the window
    /// of the question of a copy (`quit_undo_window`). After "Close EyeCanSee", or with the undo
    /// cancelled already by its Cancel, nothing is asked: the window closes once it stopped (a file
    /// copied back from another disk would be left halfway). An undo that does not stop (a network
    /// folder that no longer answers holds a reading in the system, and Cancel is never looked at)
    /// kept it open for ever (D16, 16/12): `CLOSE_AT_MOST` after the answer it closes all the same,
    /// the undo left to end or stop by itself; the item moved stays whole where it was put.
    pub(crate) fn close_during_undo(&mut self, ctx: &egui::Context) {
        let Some(run) = &self.files_undo.running else {
            self.files_undo.asking = false;
            return;
        };
        let now = ctx.input(|i| i.time);
        if self.files_undo.quit.is_some_and(|at| now - at >= CLOSE_AT_MOST) {
            log!("{}", forced_close(&run.u));
            self.files_undo.running = None;
            self.quit(ctx);
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.files_undo.quit.is_none() && !run.u.cancel.load(Ordering::Relaxed) {
                log!("close during an undo: asking first");
                self.files_undo.asking = true;
                return;
            }
            run.u.cancel.store(true, Ordering::Relaxed);
            self.files_undo.quit.get_or_insert(now);
        }
    }

    /// The question of the ✕ during an undo. "Close EyeCanSee": the undo stopped, as by its
    /// Cancel, and EyeCanSee closed once it has (`close_during_undo`). "Keep undoing" (the one
    /// highlighted, and Esc): nothing changes.
    pub(crate) fn quit_undo_window(&mut self, ctx: &egui::Context) {
        if !self.files_undo.asking {
            return;
        }
        let Some(u) = self.files_undo.running.as_ref().map(|r| r.u.clone()) else {
            self.files_undo.asking = false;
            return;
        };
        let question = (self.i18n.t("quit-copy-title"), self.i18n.t("quit-undo-ask"));
        match self.quit_question(ctx, question, (self.i18n.t("quit-copy-yes"), self.i18n.t("quit-undo-no"))) {
            Some(true) => {
                log!("close during an undo: stopping it, closing at its end");
                u.cancel.store(true, Ordering::Relaxed);
                self.files_undo.quit.get_or_insert(ctx.input(|i| i.time));
                self.files_undo.asking = false;
            }
            Some(false) => self.files_undo.asking = false,
            None => {}
        }
    }

    /// The box of the undo running, in the corner with the copy's; its end.
    pub(crate) fn undo_files_window(&mut self, ctx: &egui::Context) {
        self.undo_made();
        let Some(run) = &self.files_undo.running else { return };
        if run.u.report.get().is_some() {
            let run = self.files_undo.running.take().unwrap();
            self.undo_files_ended(ctx, run);
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        if ctx.input(|i| i.time) - run.since < BOX_AFTER {
            return;
        }
        let (u, title) = (run.u.clone(), if run.rec.saved { "undo-saving-title" } else if run.rec.cut { "undo-moving-title" } else { "undo-copying-title" });
        // A folder undone file by file (`in_part::split`) was counted as one.
        let (done, total) = (u.items.load(Ordering::Relaxed).min(u.total), u.total);
        let (bytes, size) = (u.bytes.load(Ordering::Relaxed), u.size.load(Ordering::Relaxed));
        let fraction = if size > 0 { bytes as f32 / size as f32 } else { done as f32 / total.max(1) as f32 };
        let counts = self.i18n.t_args("undo-counts", &[("n", &done.to_string()), ("total", &total.to_string())]);
        let current = u.current.lock().unwrap().clone();
        let cancelling = u.cancel.load(Ordering::Relaxed);
        if crate::box_keys::work_box(ctx, &self.i18n, ("undo", title), (&current, &counts), fraction, cancelling) {
            u.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn undo_files_ended(&mut self, ctx: &egui::Context, run: Running) {
        let Running { u, rec, .. } = run;
        let Some(report) = u.report.get() else { return };
        log!("undo ended: {} done, {} left as they were, {} not looked at (Cancel)", report.done, report.left.len(), report.rest.len());
        for (left, why) in &report.left {
            log!("undo: {left:?} left as it is: {why:?}");
        }
        if self.files_undo.quit.is_some() {
            self.quit(ctx);
            return;
        }
        // Stopped by Cancel, or the copies kept by a No in Windows' question: they can still be undone.
        let again: Vec<_> = report.kept.iter().chain(&report.rest).cloned().collect();
        if !again.is_empty() {
            self.files_undo.last = Last::Local(Record { entries: again, ..rec.clone() });
        }
        // Before the folders: the viewer finds its file by the list there is now.
        #[cfg(feature = "pdf")]
        for e in &rec.entries {
            if rec.saved {
                self.pdf_pages_stale(&rec.to_base, &e.to_path);
            } else {
                // What was pasted is gone, and what it had replaced may be back.
                self.pdf.forget_place(&e.to_path);
            }
        }
        self.reread_undone(&rec);
        if rec.saved {
            self.undone_save(ctx, rec, report);
            return;
        }
        // Only cancelled: nothing to say.
        if report.done == 0 && !report.kept.is_empty() && report.left.is_empty() && report.rest.is_empty() {
            return;
        }
        let dir = crate::navigation::shown(&rec.from_base, &rec.entries.first().map(|e| crate::source::parent(&e.from_path)).unwrap_or_default());
        let called = self.folder_called(&dir);
        let intro = [called.as_str(), &crate::navigation::as_text(&dir)].map(|dir| undone(&self.i18n, rec.cut, report, dir));
        if report.left.is_empty() && report.rest.is_empty() {
            self.status.status_note = Some(crate::save_dialogs::plain(&intro[1]));
            self.status.note_until = Some(ctx.input(|i| i.time) + 6.0);
            return;
        }
        let n = Notice { job: true, ..undone_notice(&self.i18n, rec.cut, &intro, report) };
        self.job_ended(JobPart::of_notice(&n), None, Waiting::Notice(n));
    }

    /// The end of the undo of a save: said in the status bar, or in a message why it was not done.
    fn undone_save(&mut self, ctx: &egui::Context, rec: Record, report: &Report) {
        let name = rec.entries.first().map(|e| md(crate::source::name(&e.to_path))).unwrap_or_default();
        let Some((_, why)) = report.left.first() else {
            if report.done > 0 {
                self.status.status_note = Some(crate::save_dialogs::plain(&self.i18n.t_args("undo-save-done", &[("name", &name)])));
                self.status.note_until = Some(ctx.input(|i| i.time) + 6.0);
            }
            return;
        };
        let id = match why {
            Why::Cancelled => {
                self.files_undo.last = Last::Local(rec);
                return;
            }
            Why::Changed | Why::Arrived => "undo-save-changed",
            Why::Gone | Why::InTrash => "undo-save-gone",
            Why::BothInTrash => "undo-save-not-back",
            Why::OneInTrash => "undo-save-one-left",
            Why::NoneInTrash => "undo-save-none-left",
            Why::Taken | Why::Failed(_) => "undo-save-failed",
        };
        let mut text = self.i18n.t_args(id, &[("name", &name)]);
        if let Why::Failed(e) = why {
            if !e.is_empty() {
                text = format!("{text}\n\n({})", md(&self.i18n.undo_failed(e)));
            }
            // Everything is as it was: it can be tried again.
            self.files_undo.last = Last::Local(rec);
        }
        let n = Notice { job: true, warning: true, ..Notice::new(self.i18n.t("menu-undo-save"), text) };
        self.job_ended(JobPart::of_notice(&n), None, Waiting::Notice(n));
    }

    /// The folders the undo changed, read again; the others forget what they held.
    fn reread_undone(&mut self, rec: &Record) {
        let open = self.dir.clone();
        for (base, dir) in rec.folders() {
            if base != self.base {
                continue;
            }
            self.listings.retain(|k, _| !k.starts_with(&dir) || *k == open);
            if open.starts_with(&dir) {
                self.files_undo.reread = Some(open.clone());
                self.relist(open.clone());
            }
        }
    }
}

/// What the undo did, one line (Markdown): the items put back into `dir`, or the copies trashed.
fn undone_text(i18n: &crate::i18n::I18n, cut: bool, n: usize, dir: &str) -> String {
    match cut {
        true => i18n.t_args("undo-moved", &[("n", &n.to_string()), ("dir", &md(dir))]),
        false => i18n.t_args("undo-trashed", &[("n", &n.to_string())]),
    }
}

/// `undone_text` of `report`: in a move, the copies of originals that had stayed in their place are
/// said as trashed, not as put back, after the items that did go back, if any.
fn undone(i18n: &crate::i18n::I18n, cut: bool, report: &Report, dir: &str) -> String {
    let trashed = if cut { report.trashed } else { 0 };
    match report.done - trashed {
        0 if trashed > 0 => undone_text(i18n, false, trashed, dir),
        back if trashed > 0 => format!("{} {}", undone_text(i18n, true, back, dir), undone_text(i18n, false, trashed, dir)),
        done => undone_text(i18n, cut, done, dir),
    }
}

/// The log line of the close that did not wait for the undo `u` (D16, 16/12), with the copy it
/// leaves halfway at the item's place of origin (Piero, 16/12).
fn forced_close(u: &Undoing) -> String {
    let half = match u.half.lock().unwrap().as_ref() {
        Some(path) => format!("the copy back left halfway: {path:?}"),
        None => "no copy left halfway".to_string(),
    };
    format!("undo: not stopped {CLOSE_AT_MOST} s after the ✕, closing all the same; {half}")
}

/// The message of an undo that left items as they were, or that Cancel stopped. `intro`: what it
/// did (`undone_text`), with the folder's name and with its address, for Copy.
fn undone_notice(i18n: &crate::i18n::I18n, cut: bool, intro: &[String; 2], report: &Report) -> Notice {
    let shown = |path: &std::path::Path| crate::source::shown_path(&path.to_string_lossy()).trim_end_matches(['/', '\\']).to_string();
    let left: Vec<(String, &Why)> = report.left.iter().map(|(path, why)| (shown(path), why)).collect();
    let top = crate::notice_list::common_folder(left.iter().map(|(path, _)| path.as_str()));
    let entries = |f: fn(&Why) -> bool| -> Vec<Entry> {
        let named = left.iter().filter(|(_, why)| f(why));
        named
            .map(|(path, why)| match why {
                Why::Failed(e) if !e.is_empty() => {
                    let why = i18n.undo_failed(e);
                    Entry { whole: Some(format!("{path}: {why}")), why, ..Entry::below(top, path) }
                }
                _ => Entry::below(top, path),
            })
            .collect()
    };
    let parts = vec![
        Part::of(i18n, "undo-changed-heading", if cut { "undo-changed-why-move" } else { "undo-changed-why-copy" }, entries(|w| *w == Why::Changed)),
        Part::of(i18n, "undo-taken-heading", "undo-taken-why", entries(|w| *w == Why::Taken)),
        Part::of(i18n, "undo-in-trash-heading", "undo-in-trash-why", entries(|w| *w == Why::InTrash)),
        Part::of(i18n, "undo-gone-heading", "undo-gone-why", entries(|w| *w == Why::Gone)),
        Part::of(i18n, "move-left-heading", "move-left-why", entries(|w| *w == Why::Arrived)),
        Part::of(i18n, "undo-failed-heading", "", entries(|w| matches!(w, Why::Failed(_)))),
    ];
    let stopped = !report.rest.is_empty();
    let intro = intro.each_ref().map(|intro| if stopped { format!("{intro}\n{}", i18n.t("undo-stopped-rest")) } else { intro.clone() });
    let title = i18n.t(if stopped { "undo-stopped-title" } else { "undo-partly-title" });
    told(i18n, title, [&intro[0], &intro[1]], parts)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::i18n::I18n;
    use crate::save_dialogs::plain;
    use std::path::PathBuf;

    /// The ✕ during an undo, then "Close EyeCanSee" to its question (LL), the button not
    /// highlighted: whether the window stayed.
    fn close_and_answer(h: &mut crate::audit_family_1::Harness) -> bool {
        let held = !h.close();
        h.frame(Vec::new());
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        h.frame(Vec::new());
        held && !h.commands.contains(&egui::ViewportCommand::Close)
    }

    pub(crate) fn record(cut: bool) -> Last {
        let op = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        Last::Local(Record { cut, saved: false, to: op, to_base: "/".into(), from_base: "/".into(), entries: Vec::new() })
    }

    /// Off in the viewer (Ctrl+Z is the turns' there), with nothing to undo, after a phone or a
    /// server, and while a copy, a move or an undo runs; the label names the move or the copy.
    #[test]
    fn when_undo_is_off() {
        assert_eq!(undo_id(true, false, &record(true)), Some("tb-off-viewer"));
        assert_eq!([&Last::Nothing, &Last::Remote].map(|last| undo_id(true, false, last)), [Some("edit-off-undo"), Some("off-undo-remote")]);
        assert_eq!(undo_id(false, false, &Last::Nothing), Some("edit-off-undo"));
        assert_eq!(undo_id(false, false, &Last::Remote), Some("off-undo-remote"));
        assert_eq!(undo_id(false, true, &record(true)), Some("off-undo-busy"));
        assert_eq!(undo_id(false, true, &Last::Nothing), Some("off-undo-busy"), "the undo under way, not nothing to undo");
        assert_eq!(undo_id(false, false, &record(false)), None);
        assert_eq!(undo_id(false, false, &Last::Saved("off-undo-save-gone")), Some("off-undo-save-gone"));
        // The saves of the pages of a PDF are undone too: only of a copy or a move is one named.
        for id in ["edit-off-undo", "off-undo-save-gone", "off-undo-save-remote"] {
            for (lang, words) in [("en", ["move", "copy"]), ("it", ["spostament", "copia"])] {
                let said = crate::i18n::I18n::new(lang).t(id).to_lowercase();
                assert!(said != id && !words.iter().any(|w| said.contains(w)), "{said}");
            }
        }
        let Last::Local(mut save) = record(false) else { unreachable!() };
        save.saved = true;
        assert_eq!(undo_label(&Last::Local(save)), "menu-undo-save");
        assert_eq!((undo_label(&record(true)), undo_label(&record(false)), undo_label(&Last::Remote)), ("menu-undo-move", "menu-undo-copy", "menu-undo"));
    }

    /// FINOP: the undo of a save that could not be done says why with the triangle.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_save_not_undone_has_the_triangle() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::a_save_not_undone_has_the_triangle") {
            return;
        }
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder("undo-save-sign", &["a.png"]));
        let Last::Local(rec) = record(false) else { unreachable!() };
        let ctx = h.ctx.clone();
        h.app.undone_save(&ctx, rec, &Report { left: vec![(PathBuf::from("a.png"), Why::Changed)], ..Report::default() });
        assert!(h.app.notice.as_ref().is_some_and(|n| n.warning && n.title == h.app.i18n.t("menu-undo-save")));
    }

    /// RIMSOS: neither version of a save undone came back: the message says whether both are in the trash.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_save_that_does_not_come_back_is_told() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::a_save_that_does_not_come_back_is_told") {
            return;
        }
        let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder("undo-save-both", &["a.png"]));
        let ctx = h.ctx.clone();
        let cases = [
            ("en", Why::BothInTrash, "could not be put back in its place: the original and the saved version are in the trash."),
            ("it", Why::BothInTrash, "non si è potuto rimettere al suo posto: l'originale e la versione salvata sono nel cestino."),
            ("en", Why::OneInTrash, "could not be put back in its place: only one of the two versions is in the trash."),
            ("it", Why::OneInTrash, "non si è potuto rimettere al suo posto: nel cestino c'è solo una delle due versioni."),
            ("en", Why::NoneInTrash, "could not be put back in its place: neither of the two versions is in the trash."),
            ("it", Why::NoneInTrash, "non si è potuto rimettere al suo posto: nel cestino non c'è nessuna delle due versioni."),
        ];
        for (lang, why, sentence) in cases {
            let Last::Local(rec) = record(false) else { unreachable!() };
            h.app.i18n = I18n::new(lang);
            h.app.notice = None;
            h.app.undone_save(&ctx, rec, &Report { left: vec![(PathBuf::from("a.png"), why)], ..Report::default() });
            assert!(h.app.notice.as_ref().is_some_and(|n| n.warning && plain(&n.text).ends_with(sentence)), "{lang}");
        }
    }

    /// ANNMUT: in the viewer, on a picture and on a 3D model, Ctrl+Z says in the status bar why it undoes nothing, in the
    /// words of Edit > Undo, greyed there: nothing to undo, or something of other files, which the grid undoes.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_key_and_the_menu_say_the_same_in_the_viewer() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::the_key_and_the_menu_say_the_same_in_the_viewer") {
            return;
        }
        for (name, lang) in [("a.png", "en"), ("a.png", "it"), ("a.stl", "en"), ("a.stl", "it")] {
            let mut h = crate::audit_family_1::Harness::new(&crate::audit_family_1::folder(&format!("undo-said-{lang}-{name}"), &[name]));
            h.app.i18n = I18n::new(lang);
            let model = name.ends_with(".stl");
            if model {
                let path = h.app.files()[0].path.clone();
                h.app.model.meshes.insert(path, Arc::new(crate::model_measure::hills(2)));
                h.app.viewing = Some(0);
            } else {
                h.app.activate(0);
                h.until(|a| a.zoom_of == Some(0), "the picture shown");
            }
            for (last, why) in [(Last::Nothing, "edit-off-undo"), (Last::Remote, "off-undo-remote"), (record(true), "tb-off-viewer")] {
                h.app.files_undo.last = last;
                h.app.status.status_note = None;
                h.key_with(Key::Z, Modifiers::COMMAND);
                let why = Some(h.app.i18n.t(why));
                assert_eq!((&h.app.status.status_note, &h.app.undo_files_off()), (&why, &why), "{name}, {lang}");
            }
        }
    }

    /// The whole app: a file cut and pasted into a folder, then Ctrl+Z in the grid puts it back,
    /// and the status bar says so; Ctrl+Z again has nothing to undo, and says that.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_z_puts_a_move_back() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::ctrl_z_puts_a_move_back") {
            return;
        }
        let dir = crate::audit_family_1::folder("undo-move", &["a.png", "b.png"]);
        std::fs::create_dir_all(dir.join("dest")).unwrap();
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == 2 && app.listing_pending.is_empty(), "the folder listed");
        let here = h.app.dir.clone();
        let op = h.app.loader.as_ref().unwrap().store();
        h.app.clip = Some(crate::transfer::Clip { op, base: h.app.base.clone(), paths: vec![format!("{here}a.png")], cut: true, text: String::new() });
        h.app.paste(Some(format!("{here}dest/")));
        h.until(|app| app.paste_ask.is_none() && app.transfer.is_none() && app.files_undo.sealing.is_none(), "the move done");
        assert!(dir.join("dest/a.png").exists() && !dir.join("a.png").exists());
        assert!(matches!(h.app.files_undo.last, Last::Local(_)));
        h.key_with(Key::Z, Modifiers::COMMAND);
        h.until(|app| !app.undoing_files() && app.status.status_note.is_some(), "the undo done");
        assert!(dir.join("a.png").exists() && !dir.join("dest/a.png").exists());
        let said = plain(&undone_text(&h.app.i18n, true, 1, &crate::navigation::shown(&h.app.base, &here)));
        assert_eq!(h.app.status.status_note.as_deref(), Some(said.as_str()));
        assert!(said.contains(&*dir.to_string_lossy()), "{said}");
        h.key_with(Key::Z, Modifiers::COMMAND);
        assert_eq!(h.app.status.status_note, Some(h.app.i18n.t("edit-off-undo")));
        h.until(|app| app.files().len() == 2, "the file back in the grid");
    }

    /// CZPAN: the whole app, a move into a folder opened from the panel on the left, then Ctrl+Z
    /// with the keyboard still in the panel (on the bookmark clicked, on the folders): one press
    /// undoes it, once. Nothing with the cursor in a field, under a message or under the guide
    /// (nor while the grid turns: `share_wait`).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn czpan_ctrl_z_with_the_keyboard_in_the_panel() {
        use crate::Focus;
        if crate::audit_family_1::own_folder("file_undo_app::tests::czpan_ctrl_z_with_the_keyboard_in_the_panel") {
            return;
        }
        let dir = crate::audit_family_1::folder("undo-panel", &["a.png", "b.png"]);
        let to = dir.join("dest");
        std::fs::create_dir_all(&to).unwrap();
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == 2 && app.listing_pending.is_empty(), "the folder listed");
        let here = h.app.dir.clone();
        let mark = |name: &str, address: String| crate::bookmarks::Bookmark { name: name.into(), address };
        h.app.settings.bookmarks = vec![mark("Made up", format!("{}/", to.display()))];
        h.keep_painted = true;
        h.frame(Vec::new());
        let at = |h: &crate::audit_family_1::Harness, text: &str| h.painted.iter().find(|p| p.0 == text && p.1.max.x < 260.0).unwrap_or_else(|| panic!("{text} not in the panel")).1.center();
        let title = h.app.i18n.t("bm-title").to_uppercase();
        for (row, focus) in [("Made up", Focus::Bookmarks(0)), (title.as_str(), Focus::Tree)] {
            h.click(at(&h, row));
            h.until(|app| app.listing_pending.is_empty(), "the folder of the panel listed");
            let op = h.app.loader.as_ref().unwrap().store();
            h.app.clip = Some(crate::transfer::Clip { op, base: h.app.base.clone(), paths: vec![format!("{here}a.png")], cut: true, text: String::new() });
            h.app.paste(Some(format!("{here}dest/")));
            h.until(|app| app.paste_ask.is_none() && app.transfer.is_none() && app.files_undo.sealing.is_none(), "the move done");
            assert_eq!(h.app.focus, focus, "the keyboard not in the panel");
            let still = |h: &mut crate::audit_family_1::Harness, why: &str| {
                h.key_with(Key::Z, Modifiers::COMMAND);
                assert!(!h.app.undoing_files() && matches!(h.app.files_undo.last, Last::Local(_)) && to.join("a.png").exists(), "undone {why}");
            };
            h.app.notice = Some(Notice::new("t".into(), "x".into()));
            still(&mut h, "behind a message");
            h.app.notice = None;
            h.app.help.open = true;
            still(&mut h, "under the guide");
            h.app.help.open = false;
            h.frame(Vec::new());
            h.focus_somewhere();
            still(&mut h, "from a field");
            h.blur();
            h.app.status.status_note = None;
            h.key_with(Key::Z, Modifiers::COMMAND);
            // A second one in the same press would find the undo running, and say so.
            assert_ne!(h.app.status.status_note, Some(h.app.i18n.t("off-undo-busy")), "twice for one press");
            assert!(!matches!(h.app.files_undo.last, Last::Local(_)), "Ctrl+Z did nothing with the keyboard on {focus:?}");
            h.until(|app| !app.undoing_files() && app.status.status_note.is_some(), "the undo done");
            assert!(dir.join("a.png").exists() && !to.join("a.png").exists(), "{focus:?}");
        }
    }

    /// The whole app: a copy into a folder, then Ctrl+Z sends the copy to the trash (the one of
    /// this run's data folder: never the user's), the original stays; with a message open over the
    /// grid Ctrl+Z does nothing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_z_trashes_a_copy() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::ctrl_z_trashes_a_copy") {
            return;
        }
        let dir = crate::audit_family_1::folder("undo-copy", &["a.png", "b.png"]);
        std::fs::create_dir_all(dir.join("dest")).unwrap();
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == 2 && app.listing_pending.is_empty(), "the folder listed");
        let here = h.app.dir.clone();
        let op = h.app.loader.as_ref().unwrap().store();
        h.app.clip = Some(crate::transfer::Clip { op, base: h.app.base.clone(), paths: vec![format!("{here}a.png")], cut: false, text: String::new() });
        h.app.paste(Some(format!("{here}dest/")));
        h.until(|app| app.paste_ask.is_none() && app.transfer.is_none() && app.files_undo.sealing.is_none(), "the copy done");
        assert!(dir.join("dest/a.png").exists() && dir.join("a.png").exists());
        // A message over the grid: its keys are its own.
        h.app.notice = Some(Notice::new("t".into(), "x".into()));
        h.key_with(Key::Z, Modifiers::COMMAND);
        assert!(!h.app.undoing_files() && matches!(h.app.files_undo.last, Last::Local(_)), "undone behind a message");
        h.app.notice = None;
        // As if the copy were a PDF zoomed in (PDFZOOM): gone with the undo, its zoom is for no other.
        #[cfg(feature = "pdf")]
        h.app.pdf.places.insert(format!("{here}dest/a.png"), Default::default());
        // Audit 30/12 N51.d1 (D530): Ctrl + Shift + Z is Redo elsewhere: in the grid it undoes nothing.
        h.key_with(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
        assert!(!h.app.undoing_files() && matches!(h.app.files_undo.last, Last::Local(_)) && h.app.status.status_note.is_none(), "undone with Ctrl + Shift + Z");
        h.key_with(Key::Z, Modifiers::COMMAND);
        h.until(|app| !app.undoing_files() && app.status.status_note.is_some(), "the undo done");
        assert!(!dir.join("dest/a.png").exists() && dir.join("a.png").exists());
        #[cfg(feature = "pdf")]
        assert!(h.app.pdf.places.is_empty(), "the zoom of the copy kept for another file");
        let data = std::path::PathBuf::from(std::env::var("XDG_DATA_HOME").unwrap());
        assert!(data.join("Trash/files/a.png").exists(), "the copy in the trash of the run");
    }

    /// #377: the whole app, a file pasted with Replace over one already there, as a copy and then
    /// as a move. The file replaced goes to the trash (the one of this run's data folder: never the
    /// user's); Ctrl+Z takes away what came (the copy to the trash, the move back where it was)
    /// and puts the file replaced back at its place.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ctrl_z_brings_back_a_replaced_file() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::ctrl_z_brings_back_a_replaced_file") {
            return;
        }
        let dir = crate::audit_family_1::folder("undo-replace", &["a.png", "b.png"]);
        std::fs::create_dir_all(dir.join("dest")).unwrap();
        let png = std::fs::read(dir.join("a.png")).unwrap();
        let trash = std::path::PathBuf::from(std::env::var("XDG_DATA_HOME").unwrap()).join("Trash/files");
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == 2 && app.listing_pending.is_empty(), "the folder listed");
        let here = h.app.dir.clone();
        for cut in [false, true] {
            std::fs::write(dir.join("dest/a.png"), b"there before").unwrap();
            let op = h.app.loader.as_ref().unwrap().store();
            h.app.clip = Some(crate::transfer::Clip { op, base: h.app.base.clone(), paths: vec![format!("{here}a.png")], cut, text: String::new() });
            h.app.paste(Some(format!("{here}dest/")));
            h.until(|app| app.paste_ask.as_ref().is_some_and(|a| a.conflicts.as_ref().is_some_and(|c| !c.is_empty())), "asked about a.png");
            let ask = h.app.paste_ask.as_mut().unwrap();
            for (p, _) in ask.conflicts.as_mut().unwrap().drain(..) {
                ask.choices.insert(p, crate::transfer::Choice::Replace);
            }
            h.until(|app| app.paste_ask.is_none() && app.transfer.is_none() && app.files_undo.sealing.is_none(), "the paste done");
            assert_eq!(std::fs::read(dir.join("dest/a.png")).unwrap(), png, "cut {cut}");
            assert_eq!(dir.join("a.png").exists(), !cut);
            let kept = |name: &str| std::fs::read(trash.join(name)).ok();
            assert_eq!(kept("a.png").as_deref(), Some(&b"there before"[..]), "the file replaced in the trash of the run");
            h.app.status.status_note = None;
            h.key_with(Key::Z, Modifiers::COMMAND);
            h.until(|app| !app.undoing_files() && app.status.status_note.is_some(), "the undo done");
            assert_eq!(std::fs::read(dir.join("dest/a.png")).unwrap(), b"there before", "cut {cut}: back at its place");
            assert_eq!(std::fs::read(dir.join("a.png")).unwrap(), png);
            assert!(std::fs::read_dir(&trash).unwrap().flatten().all(|e| std::fs::read(e.path()).unwrap() != b"there before"), "still in the trash");
        }
    }

    /// Audit 6/12, F.4: the end of a move waited for the undo to be made, a look at every file
    /// arrived (seconds for a folder of many files on a slow disk), and the box of the move, Ctrl+V,
    /// the drags and Ctrl+Z stayed waiting with it. The move ends at once now; Ctrl+Z says to wait
    /// until the undo is made (never the move before), then undoes it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn f4_the_end_of_a_move_does_not_wait_for_its_undo() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::f4_the_end_of_a_move_does_not_wait_for_its_undo") {
            return;
        }
        let dir = crate::audit_family_1::folder("undo-f4", &["a.png", "b.png"]);
        std::fs::create_dir_all(dir.join("f4-held")).unwrap();
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == 2 && app.listing_pending.is_empty(), "the folder listed");
        let gate = Arc::new(tokio::sync::Notify::new());
        crate::file_undo::HOLD.lock().unwrap().push(("f4-held/".into(), gate.clone()));
        let here = h.app.dir.clone();
        let op = h.app.loader.as_ref().unwrap().store();
        h.app.clip = Some(crate::transfer::Clip { op, base: h.app.base.clone(), paths: vec![format!("{here}a.png")], cut: true, text: String::new() });
        h.app.paste(Some(format!("{here}f4-held/")));
        h.until(|app| app.paste_ask.is_none() && app.transfer.is_none(), "the move ended while its undo is made");
        assert!(dir.join("f4-held/a.png").exists() && !dir.join("a.png").exists());
        h.key_with(Key::Z, Modifiers::COMMAND);
        assert!(!h.app.undoing_files(), "undone before the undo was made");
        assert_eq!(h.app.status.status_note, Some(plain(&h.app.i18n.t("off-undo-busy"))));
        gate.notify_one();
        crate::file_undo::HOLD.lock().unwrap().retain(|(k, _)| k != "f4-held/");
        h.until(|app| app.undo_files_off().is_none(), "the undo made");
        h.key_with(Key::Z, Modifiers::COMMAND);
        h.until(|app| !app.undoing_files() && dir.join("a.png").exists(), "the move undone");
        assert!(!dir.join("f4-held/a.png").exists());
    }

    /// CQ2: the ✕ during an undo cancels it and closes EyeCanSee once it stopped; with the viewer
    /// open (on "The window's ✕ goes back to the grid", as at first) that close went back to the
    /// grid, EyeCanSee open. It closes EyeCanSee.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn cq2_the_end_of_an_undo_closes_eyecansee_over_the_viewer() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::cq2_the_end_of_an_undo_closes_eyecansee_over_the_viewer") {
            return;
        }
        let mut h = crate::window_close::tests::viewer("quit-undo-viewer");
        let Last::Local(rec) = record(true) else { unreachable!() };
        let u = Arc::new(Undoing { total: 1, ..Default::default() });
        h.app.files_undo.running = Some(Running { u: u.clone(), rec, since: 0.0 });
        assert!(close_and_answer(&mut h), "the window closed during the undo");
        assert!(u.cancel.load(Ordering::Relaxed) && h.app.files_undo.quit.is_some(), "Close EyeCanSee did not cancel the undo");
        let _ = u.report.set(Report::default());
        h.frame(Vec::new());
        assert!(h.commands.contains(&egui::ViewportCommand::Close), "no close at the end of the undo");
        assert!(h.close(), "the close at the end of the undo held back over the viewer");
        assert!(h.app.viewing.is_some(), "the close at the end of the undo closed the viewer");
    }

    /// CQ2: the close at the end of an undo held back by Cancel to the question about a turned
    /// image: EyeCanSee stays open, and the next undo no longer closes it at its end.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn cq2_cancel_before_closing_after_an_undo_keeps_eyecansee_open() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::cq2_cancel_before_closing_after_an_undo_keeps_eyecansee_open") {
            return;
        }
        let mut h = crate::audit_family_1::turned_middle("quit-undo-turned");
        let Last::Local(rec) = record(true) else { unreachable!() };
        let u = Arc::new(Undoing { total: 1, ..Default::default() });
        h.app.files_undo.running = Some(Running { u: u.clone(), rec, since: 0.0 });
        assert!(close_and_answer(&mut h) && h.app.files_undo.quit.is_some(), "the ✕ during the undo");
        let _ = u.report.set(Report::default());
        h.frame(Vec::new());
        assert!(h.commands.contains(&egui::ViewportCommand::Close), "no close at the end of the undo");
        assert!(!h.close() && matches!(h.app.after_turn, Some(crate::save_dialogs::After::Quit)), "not asked about the turned image");
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(h.app.after_turn.is_none() && h.app.viewing.is_some(), "Cancel: the viewer left");
        assert!(h.app.files_undo.quit.is_none(), "after Cancel the next undo would close EyeCanSee at its end");
    }

    /// The same, held back by "Keep saving": a photo of the viewer still being written once the undo has
    /// stopped. EyeCanSee stays open, and the next undo does not close it at its end, nor is it cut short.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn keep_saving_after_an_undo_keeps_eyecansee_open() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::keep_saving_after_an_undo_keeps_eyecansee_open") {
            return;
        }
        let undoing = |h: &mut crate::audit_family_1::Harness| {
            let Last::Local(rec) = record(true) else { unreachable!() };
            let u = Arc::new(Undoing { total: 1, ..Default::default() });
            h.app.files_undo.running = Some(Running { u: u.clone(), rec, since: 0.0 });
            u
        };
        let closing = |h: &crate::audit_family_1::Harness| h.commands.contains(&egui::ViewportCommand::Close);
        let mut h = crate::audit_family_1::turned_middle("quit-undo-saving");
        let write = crate::save_dialogs::closing_tests::save_shown(&mut h);
        let u = undoing(&mut h);
        assert!(close_and_answer(&mut h), "the ✕ during the undo");
        let _ = u.report.set(Report::default());
        h.frame(Vec::new());
        assert!(closing(&h), "no close at the end of the undo");
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "not asked about the photo being written");
        h.frame(Vec::new());
        h.key(Key::Escape);
        assert!(!h.app.ending.quit_jobs.asking && h.app.saving.len() == 1, "Keep saving");
        assert!(h.app.files_undo.quit.is_none(), "after Keep saving the next undo would close EyeCanSee at its end");
        let next = undoing(&mut h);
        h.frame(Vec::new());
        let _ = next.report.set(Report::default());
        h.frame(Vec::new());
        assert!(!h.app.undoing_files() && !closing(&h), "the next undo closed EyeCanSee");
        write.go();
        h.until(|a| a.saving.is_empty(), "the photo written");
    }

    /// D16 (audit of 16/12): the ✕ during an undo that never stops (a network folder that no
    /// longer answers holds its reading in the system, and Cancel is never looked at) kept the
    /// window open for ever: every ✕ cancelled again and waited. It closes `CLOSE_AT_MOST` after
    /// "Close EyeCanSee" (LL), the undo left to end or stop by itself; not before. The clock is egui's.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn d16_the_x_closes_eyecansee_with_an_undo_that_never_stops() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::d16_the_x_closes_eyecansee_with_an_undo_that_never_stops") {
            return;
        }
        let dir = crate::audit_family_1::folder("undo-d16", &["a.png"]);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        h.until(|app| app.files().len() == 1 && app.listing_pending.is_empty(), "the folder listed");
        let Last::Local(rec) = record(true) else { unreachable!() };
        // An undo whose report never comes.
        let u = Arc::new(Undoing { total: 1, ..Default::default() });
        h.clock = Some(1000.0);
        h.app.files_undo.running = Some(Running { u: u.clone(), rec, since: 1000.0 });
        assert!(close_and_answer(&mut h), "the window closed at once during the undo");
        assert!(u.cancel.load(Ordering::Relaxed), "Close EyeCanSee did not cancel the undo");
        h.clock = Some(1000.0 + CLOSE_AT_MOST - 1.0);
        assert!(!h.close(), "a second ✕ closed before the time");
        h.frame(Vec::new());
        assert!(!h.commands.contains(&egui::ViewportCommand::Close), "closed before the time");
        h.clock = Some(1000.0 + CLOSE_AT_MOST + 0.1);
        h.frame(Vec::new());
        assert!(h.commands.contains(&egui::ViewportCommand::Close), "still open {CLOSE_AT_MOST} s after the ✕, the undo stuck");
        assert!(h.close(), "the close held back");
    }

    /// LL (Piero, 16/12): the ✕ during an undo stopped it without a word, and EyeCanSee closed:
    /// part of the files back, the rest where they were put, and no more Ctrl+Z for them. It asks
    /// first, as a copy does. "Keep undoing" (highlighted, and Esc): nothing changes, and the ✕
    /// again asks again. "Close EyeCanSee": stopped as by its Cancel, closed once it has stopped.
    /// An undo ended while the question is open takes it away. Cancelled already: no question.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn ll_the_x_asks_during_an_undo() {
        if crate::audit_family_1::own_folder("file_undo_app::tests::ll_the_x_asks_during_an_undo") {
            return;
        }
        let undoing = |h: &mut crate::audit_family_1::Harness| {
            let Last::Local(rec) = record(true) else { unreachable!() };
            let u = Arc::new(Undoing { total: 2, ..Default::default() });
            h.app.files_undo.running = Some(Running { u: u.clone(), rec, since: 0.0 });
            u
        };
        let dir = crate::audit_family_1::folder("undo-ll", &["a.png"]);
        let mut h = crate::audit_family_1::Harness::new(&dir);
        let u = undoing(&mut h);
        assert!(!h.close(), "the window closed during the undo");
        assert!(!u.cancel.load(Ordering::Relaxed) && h.app.asking(), "the ✕ stopped the undo without asking");
        h.frame(Vec::new());
        assert_eq!(h.app.help_spot(&h.ctx), "help:copy-move", "F1 on the question");
        for key in [Key::Enter, Key::Escape] {
            h.key(key);
            h.frame(Vec::new());
            assert!(!u.cancel.load(Ordering::Relaxed) && !h.app.asking(), "{key:?}: keep undoing");
            assert!(!h.close() && h.app.asking(), "{key:?}: the ✕ again did not ask");
            h.frame(Vec::new());
        }
        // Close EyeCanSee, the button not highlighted.
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert!(u.cancel.load(Ordering::Relaxed) && !h.app.asking(), "Close EyeCanSee: the undo not stopped");
        assert!(!h.commands.contains(&egui::ViewportCommand::Close), "closed before the undo stopped");
        let _ = u.report.set(Report::default());
        h.frame(Vec::new());
        assert!(h.commands.contains(&egui::ViewportCommand::Close), "not closed when the undo stopped");

        // The undo ends while the question is open: the question goes, EyeCanSee stays.
        let mut h = crate::audit_family_1::Harness::new(&dir);
        let u = undoing(&mut h);
        assert!(!h.close() && h.app.asking(), "the ✕ did not ask");
        let _ = u.report.set(Report::default());
        h.frame(Vec::new());
        h.frame(Vec::new());
        assert!(!h.app.asking() && !h.commands.contains(&egui::ViewportCommand::Close), "the question stayed, or EyeCanSee closed");

        // Cancel pressed in its box: no question, closed once it has stopped.
        let mut h = crate::audit_family_1::Harness::new(&dir);
        let u = undoing(&mut h);
        u.cancel.store(true, Ordering::Relaxed);
        assert!(!h.close() && !h.app.asking(), "cancelled already: asked, or closed at once");
        let _ = u.report.set(Report::default());
        h.frame(Vec::new());
        assert!(h.commands.contains(&egui::ViewportCommand::Close), "not closed when the cancelled undo stopped");
    }

    /// D16 (Piero, 16/12): the close that does not wait for the undo writes in the log the copy
    /// it leaves halfway at the item's place of origin, if there is one. Made-up path.
    #[test]
    fn d16_the_log_names_the_half_copy() {
        let u = Undoing::default();
        let none = forced_close(&u);
        assert!(none.contains("no copy left halfway"), "{none}");
        *u.half.lock().unwrap() = Some(PathBuf::from("/made-up/a/sub"));
        let half = forced_close(&u);
        assert!(half.contains("\"/made-up/a/sub\"") && half.contains(&format!("{CLOSE_AT_MOST}")), "{half}");
    }

    /// What was left as it was, under a heading for each reason, named from the folder that holds
    /// them all, the whole paths in Copy; in both languages.
    #[test]
    fn what_was_left_is_listed() {
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            let report = Report {
                done: 2,
                left: vec![(PathBuf::from("/d/b/x.jpg"), Why::Changed), (PathBuf::from("/d/a/v.jpg"), Why::Taken), (PathBuf::from("/d/b/sub/"), Why::Changed), (PathBuf::from("/d/b/w.jpg"), Why::InTrash), (PathBuf::from("/d/b/u.jpg"), Why::Gone)],
                ..Report::default()
            };
            let intro = ["a", "/d/a"].map(|dir| undone_text(&i18n, true, 2, dir));
            let n = undone_notice(&i18n, true, &intro, &report);
            let text = plain(&n.text);
            assert!(n.warning && text.contains("- b/sub\n- b/x.jpg") && text.contains("- a/v.jpg") && !text.contains("/d/"), "{text}");
            let copy = n.copy.unwrap();
            assert!(copy.contains("/d/a") && copy.contains("- /d/b/sub\n- /d/b/x.jpg") && copy.contains("- /d/a/v.jpg"), "{copy}");
            // #377: the files replaced, under headings of their own.
            for (path, heading, why) in [("b/w.jpg", "undo-in-trash-heading", "undo-in-trash-why"), ("b/u.jpg", "undo-gone-heading", "undo-gone-why")] {
                let one = |id: &str| plain(&i18n.t_args(id, &[("n", "1")]));
                assert!(text.contains(&format!("{}\n- {path}\n\n{}", one(heading), one(why))), "{lang}: {text}");
            }
            assert_eq!(n.title, i18n.t("undo-partly-title"));
            let stopped = undone_notice(&i18n, false, &["", ""].map(|dir| undone_text(&i18n, false, 1, dir)), &Report { done: 1, ..Report::default() });
            assert!(!stopped.warning, "nothing left: no list");
        }
    }

    /// D245: copies of originals that had stayed in their place are said as trashed, not as put
    /// back; with items that did go back, both.
    #[test]
    fn d245_copies_trashed_are_not_said_put_back() {
        for lang in ["en", "it"] {
            let i18n = I18n::new(lang);
            let said = |done, trashed| undone(&i18n, true, &Report { done, trashed, ..Report::default() }, "a");
            let (back, copies) = (undone_text(&i18n, true, 1, "a"), undone_text(&i18n, false, 2, "a"));
            assert_eq!((said(2, 2), said(1, 0)), (copies.clone(), back.clone()));
            assert_eq!(said(3, 2), format!("{back} {copies}"));
            assert_eq!(said(0, 0), undone_text(&i18n, true, 0, "a"));
        }
    }

    /// D459: why an item was not undone is said in words, in the list and in Copy: the disk unplugged, a
    /// refusal of the system; anything else is "unexpected error", never the text as it came, but what
    /// Windows says of its Recycle Bin. Made-up paths.
    #[test]
    fn an_error_of_an_undo_is_said_in_words() {
        let denied = format!("Permission denied (os error {})", if cfg!(windows) { 5 } else { 13 });
        let [other, bin] = [crate::fault::tests::trash_unsaid_texts()[0].clone(), crate::fault::tests::trash_hresult_texts()[0].clone()];
        for (lang, disk, access, unexpected) in [("en", "the disk was disconnected", "access denied", "unexpected error"), ("it", "il disco è stato scollegato", "accesso negato", "errore imprevisto")] {
            let i18n = I18n::new(lang);
            for (raw, said) in [(crate::stick::GONE.to_string(), disk), (denied.clone(), access), (other.clone(), unexpected), ("made up".into(), unexpected), (bin.clone(), &bin)] {
                let left = vec![(PathBuf::from("/d/b/x.jpg"), Why::Failed(raw)), (PathBuf::from("/d/b/w.jpg"), Why::InTrash)];
                let n = undone_notice(&i18n, false, &Default::default(), &Report { left, ..Report::default() });
                let (text, copy) = (plain(&n.text), n.copy.unwrap());
                let heading = plain(&i18n.t_args("undo-failed-heading", &[("n", "1")]));
                assert!(text.contains(&format!("{heading}\n- x.jpg: {said}")) && copy.contains(&format!("- /d/b/x.jpg: {said}")), "{lang}: {text}\n{copy}");
            }
        }
    }

    /// Audit 30/12 N51.2 and N20.8: the undo of a copy, and of a save, cancelled in Windows' own question: nothing is said, and
    /// it can be asked again; that of a save failed says why in words, never as the system gave it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_undo_cancelled_can_be_asked_again() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("file_undo_app::tests::an_undo_cancelled_can_be_asked_again") {
            return;
        }
        let mut h = Harness::new(&folder("undo-no", &["a.png"]));
        let ctx = h.ctx.clone();
        let entry = || crate::file_undo::Entry { from: "/a/x.jpg".into(), to: "/b/x.jpg".into(), to_path: "b/x.jpg".into(), from_path: "a/x.jpg".into(), stamp: None, replaced: None, original: None };
        let mut ended = |saved: bool, report: Report| {
            let Last::Local(mut rec) = record(false) else { unreachable!() };
            (rec.saved, rec.entries) = (saved, vec![entry()]);
            (h.app.files_undo.last, h.app.status.status_note, h.app.notice) = (Last::Nothing, None, None);
            let u = Arc::new(Undoing::default());
            let _ = u.report.set(report);
            h.app.undo_files_ended(&ctx, Running { u, rec, since: 0.0 });
            let again = matches!(&h.app.files_undo.last, Last::Local(r) if r.entries.len() == 1);
            (again, h.app.status.status_note.take(), h.app.notice.take().map(|n| n.text))
        };
        let copy = ended(false, Report { kept: vec![entry()], ..Report::default() });
        let left = |why| Report { left: vec![("/b/x.jpg".into(), why)], ..Report::default() };
        let save = ended(true, left(Why::Cancelled));
        let (again, _, text) = ended(true, left(Why::Failed("made up".into())));
        assert_eq!((copy, save), ((true, None, None), (true, None, None)));
        let said = text.expect("nothing said");
        let words = h.app.i18n.undo_failed("made up");
        assert!(again && !said.contains("made up") && said.ends_with(&format!("({words})")), "{said}");
    }

    /// #377 on Windows: the items left are listed as File Explorer writes them, without the "\\?\"
    /// of the paths the undo works on (seen on Windows 11, 30/11: "\\?\C:\prova-377\…").
    #[test]
    fn left_listed_without_the_prefix_of_windows() {
        let i18n = I18n::new("en");
        let left = vec![(PathBuf::from(r"\\?\C:\Photos\In\x.jpg"), Why::Changed), (PathBuf::from(r"\\?\C:\Photos\In\w.jpg"), Why::InTrash), (PathBuf::from(r"\\?\E:\Old\sub\"), Why::Taken)];
        let text = plain(&undone_notice(&i18n, true, &Default::default(), &Report { left, ..Report::default() }).text);
        assert!(!text.contains(r"\\?\"), "{text}");
        for path in [r"- C:\Photos\In\x.jpg", r"- C:\Photos\In\w.jpg", r"- E:\Old\sub"] {
            assert!(text.contains(path), "{path} in {text}");
        }
    }
}
