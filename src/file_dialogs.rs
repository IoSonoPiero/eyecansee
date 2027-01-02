//! File windows: paste and its conflicts, transfer progress, delete, rename, restore from the trash.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use eframe::egui::{self, Key};

use crate::{App, confirm, devices, source, theme, transfer};
use crate::human::human_time;
use crate::navigation::shown;

/// The questions of a deletion and the items put back from the trash, one at a time: part of
/// `App` (moved out of `main.rs` on 2026-12-15, audit A.3).
#[derive(Default)]
pub(crate) struct DeleteRestore {
    /// Item waiting for the user to confirm its deletion: path, size (images only), what deleting
    /// it does, on an NTFS disk (warning: Nautilus does not restore from there).
    pub(crate) delete_confirm: Option<crate::delete_plan::DeleteAsk>,
    /// Check of the folders about to be deleted for what the grid does not show (its button).
    pub(crate) delete_check: Option<DeleteCheck>,
    /// Items to put back from the trash, one at a time; one is on its way (`restore_busy`), or its
    /// name is taken and the user is asked what to do (`restore_conflict`: its path in the trash, the name there).
    pub(crate) restore_queue: std::collections::VecDeque<String>,
    pub(crate) restore_busy: bool,
    pub(crate) restore_conflict: Option<(String, String)>,
}

/// The number of the last check of the names a paste would take (`App::paste`); 0: none yet.
static PASTE_CHECK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The answer of the check `check` is the one the paste open waits for: the last one asked.
pub(crate) fn paste_check_wanted(check: u64) -> bool {
    check == PASTE_CHECK.load(Ordering::Relaxed)
}

/// The check of the folders about to be deleted: running (its stop flag), or what it found (the
/// first name not shown and its folder).
pub(crate) enum DeleteCheck {
    Checking(Arc<std::sync::atomic::AtomicBool>),
    Done(Result<Option<(String, String)>, source::Error>),
}

impl App {
    /// Ctrl+C / Ctrl+X: remembers the items and their source. The paths also go on the system
    /// clipboard as text: egui turns Ctrl+V into a paste only when the clipboard has something.
    pub(crate) fn clip(&mut self, ctx: &egui::Context, path: Option<String>, cut: bool) {
        let paths = self.chosen(path);
        let Some(loader) = &self.loader else { return };
        if paths.is_empty() || paths.iter().any(|p| source::is_trash(p) || source::in_trash(p)) {
            return;
        }
        log!("clip {paths:?} cut {cut}");
        let text = paths.iter().map(|p| self.display(p)).collect::<Vec<_>>().join("\n");
        ctx.copy_text(text.clone());
        self.clip = Some(transfer::Clip { op: loader.store(), base: self.base.clone(), paths, cut, text });
        self.grid_shown.copied.take();
    }

    /// Where a paste can go: a folder of the open source, not its root on a phone, not a trash.
    pub(crate) fn can_paste(&self, dir: &str) -> bool {
        self.clip.is_some()
            && self.transfer.is_none()
            && self.paste_ask.is_none()
            && !self.undoing_files()
            && !self.originals_in_use()
            && !(self.base.starts_with("mtp://") && dir.is_empty())
            && !source::is_trash(dir)
    }

    /// Paste from a menu or the toolbar: as Ctrl+V, only while the clipboard still holds the copy
    /// (#61). egui reads it and gives it as a paste in a later frame (`raw_input_hook`). With the
    /// image copied in the viewer still there, the files, without reading it (#430, C1-C3).
    pub(crate) fn ask_paste(&mut self, ctx: &egui::Context, dir: Option<String>) {
        let dir = dir.unwrap_or_else(|| self.dir.clone());
        // Not with a name being typed: the paste went to its field, as before.
        if self.viewing.is_none() && self.rename.is_none() && self.new_folder.is_none() && self.own_image_held() {
            log!("paste: the viewer's image still on the clipboard, the files without reading it");
            self.paste(Some(dir));
        } else if self.can_paste(&dir) && !self.clipboard_taken() {
            self.paste_to = Some((dir, std::time::Instant::now()));
            self.request_paste(ctx);
        }
    }

    /// Ctrl+V: into `dir` (`None` = the folder open). First the loader looks for names already there.
    pub(crate) fn paste(&mut self, dir: Option<String>) {
        let dir = dir.unwrap_or_else(|| self.dir.clone());
        if !self.can_paste(&dir) {
            return;
        }
        let (Some(loader), Some(clip)) = (&self.loader, &mut self.clip) else { return };
        log!("paste into {dir:?}");
        // The phone may have been unplugged and plugged in again since the copy: the session of now,
        // which is the grid's when the paste stays inside it (`transfer::announce`).
        clip.op = clip.op.in_use();
        let (clip, to) = (clip.clone(), transfer::Dest { op: loader.store(), base: self.base.clone(), dir, home: false });
        self.check_paste(clip, to, false);
    }

    /// The items dragged onto a folder (#362), `clip` (not the clipboard's: that one stays), into
    /// `to`, which may be another place than the one open: the same questions and copy box as Ctrl+V.
    pub(crate) fn paste_dropped(&mut self, clip: transfer::Clip, to: transfer::Dest) {
        if self.transfer.is_some() || self.paste_ask.is_some() || self.undoing_files() || self.originals_in_use() {
            return;
        }
        log!("drop: {} items {} into {:?} of {:?}", clip.paths.len(), if clip.cut { "moved" } else { "copied" }, to.dir, crate::address::without_password(&to.base));
        self.check_paste(clip, to, true);
    }

    /// First the loader looks for names already in the folder of `to`; `dropped`: `clip` is a drag's.
    /// A move of photos all still being saved is not begun; the clipboard keeps them.
    fn check_paste(&mut self, clip: transfer::Clip, to: transfer::Dest, dropped: bool) {
        if clip.cut && self.not_being_saved(&clip.base, clip.paths.clone()).is_none() {
            return;
        }
        let Some(loader) = &self.loader else { return };
        // Its own number: the answer of a check asked before (a slow phone or server, left
        // meanwhile) is dropped instead of answering this paste (audit 27/11 F.2).
        let check = PASTE_CHECK.fetch_add(1, Ordering::Relaxed) + 1;
        loader.paste_check(clip.clone(), to.clone(), check);
        let dir = to.dir.clone();
        self.paste_ask = Some(PasteAsk { dir, conflicts: None, files: HashMap::new(), choices: HashMap::new(), all: false, what: Some((clip, to)), dropped });
    }

    fn start_paste(&mut self, ask: PasteAsk) {
        let Some(loader) = &self.loader else { return };
        let dropped = ask.dropped;
        let (clip, mut to) = match (ask.what, &self.clip) {
            (Some(what), _) => what,
            (None, Some(clip)) => (clip.clone(), transfer::Dest { op: loader.store(), base: self.base.clone(), dir: String::new(), home: false }),
            (None, None) => return,
        };
        // The folder the check found (a server's home asked).
        (to.dir, to.home) = (ask.dir, false);
        let mut choices = ask.choices;
        // An item without an answer, whose name is taken after all (since the check, or a check
        // that missed it), keeps both instead of replacing; a free name stays its own (audit
        // 27/11 F.2).
        for p in &clip.paths {
            choices.entry(p.clone()).or_insert(transfer::Choice::KeepBoth);
        }
        if self.paste_waits_for_saves(&clip, &to, &mut choices) {
            return;
        }
        let Some(loader) = &self.loader else { return };
        // A file replaced on this computer goes to the trash, and Undo brings it back (#377).
        let progress = Arc::new(transfer::Progress { replaced: crate::replaced::Replaced::Trash, question: ask.files, ..Default::default() });
        loader.paste(clip.clone(), to.clone(), choices, progress.clone());
        self.transfer = Some((progress, clip.cut, to.base, to.dir));
        // A move dropped elsewhere takes its items out of the grid at its end (`moved_away`).
        self.drag.moved_from = dropped.then(|| clip.base.clone());
        // One paste per copy (chosen by the user): the clip, and its badges, go. A drop leaves it, and so
        // does a paste asked before something else was copied.
        if !dropped {
            self.clip.take_if(|c| (&c.base, &c.paths, c.cut) == (&clip.base, &clip.paths, clip.cut));
        }
    }

    /// Whether the paste asked can replace an item already in its folder (`transfer::can_replace`).
    fn paste_can_replace(&self, ask: &PasteAsk) -> bool {
        match (&ask.what, &self.loader) {
            (Some((_, to)), _) => transfer::can_replace(&to.op, &ask.dir),
            (None, Some(loader)) => transfer::can_replace(&loader.store(), &ask.dir),
            (None, None) => true,
        }
    }

    /// Asks about each item whose name is already in the destination; then the copy starts.
    pub(crate) fn paste_window(&mut self, ctx: &egui::Context) {
        let over = self.paste_ask.as_ref().is_none_or(|ask| self.paste_can_replace(ask));
        let Some(ask) = &mut self.paste_ask else { return };
        let Some(conflicts) = &ask.conflicts else { return };
        let Some((path, there)) = conflicts.first().cloned() else {
            let ask = self.paste_ask.take().unwrap();
            self.start_paste(ask);
            return;
        };
        let many = conflicts.len() > 1;
        let t = |id| self.i18n.t(id);
        let mut text = self.i18n.t_args("paste-taken", &[("name", &crate::save_dialogs::md(&there))]);
        let first = if path.ends_with('/') { t("restore-merge") } else { t("restore-replace") };
        let mut buttons = vec![
            (first, transfer::Choice::Replace),
            (t("paste-skip"), transfer::Choice::Skip),
            (t("restore-keep-both"), transfer::Choice::KeepBoth),
        ];
        // Under gvfs nothing is replaced (issue #91): the reason, and no Replace or Merge.
        if !over {
            text = format!("{text}\n\n{}", t("paste-gvfs"));
            buttons.remove(0);
        }
        let (cancel, all_label, title) = (t("delete-no"), t("paste-all"), t("taken-title"));
        let id = "paste";
        let mut answer = crate::confirm::answer(ctx, &mut self.key_answer, id).and_then(|yes| (!yes).then_some(None));
        // As the name taken when restoring (FD): the triangle, Replace loses what is there.
        crate::ask_look::modal(ctx, id, |ui| {
            crate::ask_look::top(ui, Some(crate::ask_look::Sign::Warning), &title, &text, true, &mut |ui| {
                if many {
                    ui.add_space(6.0);
                    crate::confirm::join(id, &ui.checkbox(&mut ask.all, all_label.as_str()));
                }
            });
            // Keep both highlighted: nothing is lost and the paste goes on (#311).
            let mut labels: Vec<(String, bool)> = buttons.iter().map(|(l, _)| (l.clone(), true)).collect();
            labels.push((cancel, true));
            let keep = labels.len() - 2;
            if let Some(i) = crate::ask_look::buttons(ui, id, &labels, keep, &[]) {
                answer = Some(buttons.into_iter().nth(i).map(|(_, c)| c));
            }
        });
        match answer {
            Some(Some(choice)) => {
                let conflicts = ask.conflicts.as_mut().unwrap();
                let n = if ask.all { conflicts.len() } else { 1 };
                for (p, _) in conflicts.drain(..n) {
                    ask.choices.insert(p, choice);
                }
            }
            Some(None) => self.paste_ask = None,
            None => {}
        }
    }

    /// Progress of the copy, with Cancel; the window stays until the copy ends.
    pub(crate) fn transfer_window(&mut self, ctx: &egui::Context) {
        self.relist_touched(ctx);
        let Some((p, cut, base, dest)) = &self.transfer else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        // The phone copying by itself inside one storage: a modal in the middle instead (#354).
        if self.phone_copy_modal() {
            self.phone_copy_window(ctx);
            return;
        }
        let phase = p.phase();
        let (current, counts, left) = self.transfer_lines(p, &phase);
        // Two lines that stay in their place (they took turns on one, "it changes all the time",
        // Piero 25/11): the speed and the time left, then what the phone is doing (`phone_line`).
        // Plain text: the bold of the message at the end is not this window's (Piero, 28/11).
        let (to, whole) = to_line(&self.i18n, base, dest);
        let cancelling = p.cancel.load(Ordering::Relaxed);
        let phone = self.phone_line(p, cancelling);
        let staged = p.staging.lock().unwrap().is_some();
        let mut why = false;
        let shown = egui::Window::new(self.i18n.t(if *cut { "transfer-moving" } else { "transfer-copying" }))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, crate::box_keys::offset(ctx, "copy"))
            .show(ctx, |ui| {
                ui.set_width(360.0);
                // The app's bold font: `strong()` is only a darker colour (Piero, 25/11: "bold?").
                ui.add(egui::Label::new(egui::RichText::new(current).family(egui::FontFamily::Name(crate::BOLD.into()))).truncate());
                theme::one_line(ui, to, whole);
                ui.label(counts);
                // Even empty, so the window keeps its height.
                ui.label(left);
                ui.horizontal(|ui| match phone {
                    Some(line) => {
                        ui.spinner();
                        ui.add(egui::Label::new(line).truncate());
                    }
                    None => {
                        ui.label("");
                    }
                });
                // Accent fill on a grey track: the default (selection blue on white) hid the empty part.
                ui.scope(|ui| {
                    ui.visuals_mut().extreme_bg_color = ui.visuals().widgets.inactive.bg_fill;
                    let fill = theme::accent(ui.visuals());
                    ui.add(egui::ProgressBar::new(phase.fraction()).fill(fill).desired_height(16.0).show_percentage());
                });
                // Reached with Tab after the folders of the tree (`box_keys`, #311).
                ui.horizontal(|ui| {
                    // No "Stop waiting" after Cancel (Piero, 27/11): Cancel waits for the phone and
                    // removes the copy; the window's ✕ asks before closing EyeCanSee.
                    let cancel = ui.add_enabled(!cancelling, egui::Button::new(self.i18n.t("delete-no")));
                    crate::box_keys::mark(&cancel);
                    if cancel.clicked() {
                        p.cancel.store(true, Ordering::Relaxed);
                    }
                    // A link on the row of Cancel, not a line more: the box keeps its height.
                    if staged {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let link = ui.link(self.i18n.t("transfer-why-pc"));
                            crate::box_keys::mark(&link);
                            why = link.clicked();
                        });
                    }
                });
            });
        if let Some(r) = shown {
            crate::box_keys::drawn(ctx, "copy", r.response.rect.height());
        }
        if why {
            let title = self.i18n.t("transfer-why-pc-section");
            self.open_help_at("phone", &title);
        }
    }

    /// Folders being filled, read again once a second if they are on screen. Local ones too: the
    /// watcher sees only the folder open when the change happens, so a folder listed before and
    /// opened during the copy stayed old. After every file it was ten listings a second, slowing the copy down.
    fn relist_touched(&mut self, ctx: &egui::Context) {
        let Some((p, _, base, _)) = &self.transfer else { return };
        let now = ctx.input(|i| i.time);
        if now - self.touched_at >= 1.0 {
            self.touched_at = now;
            let touched: HashSet<String> = p.touched.lock().unwrap().drain(..).collect();
            if *base == self.base {
                for dir in touched {
                    if self.listings.contains_key(&dir) {
                        self.relist(dir);
                    }
                }
            }
        }
    }

    /// The line of the phone in the copy box: the half of a big file going through this computer
    /// (`transfer::Staging`), or the phone copying or moving a file itself, which says nothing of
    /// how far it is (a small file now: seconds).
    pub(crate) fn phone_line(&self, p: &transfer::Progress, cancelling: bool) -> Option<String> {
        let name = p.current.lock().unwrap().clone();
        let staging = p.staging.lock().unwrap().clone();
        match staging {
            Some(transfer::Staging::Writing(_)) if cancelling => Some(self.i18n.t_args("transfer-stop-at-end", &[("name", &name)])),
            Some(transfer::Staging::Writing(storage)) => Some(self.i18n.t_args("transfer-writing-phone", &[("name", &name), ("storage", &storage)])),
            Some(transfer::Staging::Reading) => Some(self.i18n.t_args("transfer-reading-phone", &[("name", &name)])),
            None => crate::mtp::working().map(|(what, name, s)| self.i18n.t_args("status-phone-working", &[("what", &what), ("name", &name), ("s", &s.to_string())])),
        }
    }

    /// The lines of the copy box (`transfer_window`) for `phase`: what it is on (the file copied),
    /// the counts, and the speed with the time left, which only a copy has.
    fn transfer_lines(&self, p: &transfer::Progress, phase: &transfer::Phase) -> (String, String, String) {
        match *phase {
            // Until the copy starts it is still looking inside the folders, even with nothing found yet.
            transfer::Phase::Looking(found) => (p.current.lock().unwrap().clone(), self.i18n.t_args("transfer-looking", &[("n", &found.to_string())]), String::new()),
            transfer::Phase::Removing { removed, total } => {
                (self.i18n.t("transfer-removing"), self.i18n.t_args("transfer-removed", &[("n", &removed.to_string()), ("total", &total.to_string())]), String::new())
            }
            transfer::Phase::Copying { files, files_total, done, total } => {
                let counts = self.i18n.t_args("transfer-counts", &[
                    ("n", &files.to_string()),
                    ("total", &files_total.to_string()),
                    ("done", &self.human_size(done)),
                    ("size", &self.human_size(total)),
                ]);
                // The speed of the last seconds, the time left from the average since the copy
                // started; the first second gives no meaningful estimate.
                let left = p.started.get().map(|t| t.elapsed().as_secs_f64()).filter(|&secs| secs >= 1.0 && done > 0).map(|secs| {
                    let average = done as f64 / secs;
                    // No bytes in the last seconds while the phone copies a file itself (they come all
                    // at once at its end): the average then, not "0 KB/s" (Piero, 25/11).
                    let speed = p.recent.lock().unwrap().speed(secs, done).filter(|s| *s > 0.0).unwrap_or(average);
                    self.i18n.t_args("transfer-left", &[
                        ("percent", &(done * 100 / total.max(1)).to_string()),
                        ("speed", &self.human_size(speed as u64)),
                        ("time", &human_time(&self.i18n, (total.saturating_sub(done) as f64 / average) as u64)),
                    ])
                });
                (p.current.lock().unwrap().clone(), counts, left.unwrap_or_default())
            }
        }
    }

    pub(crate) fn ask_delete(&mut self, path: Option<String>, permanent: bool) {
        // Not while a deletion runs: a click repeated while waiting landed on the next item
        // (Download/Pipe, 2026-10-22).
        if self.deleting.left > 0 {
            return;
        }
        let paths = self.chosen(path);
        self.ask_delete_paths(paths, permanent, None);
    }

    /// The confirmation for `paths`; `size` of their images, when the open folder cannot tell it
    /// (the duplicates, from any folder).
    pub(crate) fn ask_delete_paths(&mut self, paths: Vec<String>, permanent: bool, size: Option<u64>) {
        // Without what is left out, still being saved.
        let size = size.map(|s| s.saturating_sub(self.images_size(&paths.iter().filter(|p| self.saves_in(&self.base, p)).cloned().collect::<Vec<_>>())));
        let Some(paths) = self.not_being_saved(&self.base.clone(), paths) else { return };
        let Some(path) = paths.first().cloned() else { return };
        let Some(loader) = &self.loader else { return };
        let (hows, off) = self.delete_hows(loader, &paths, permanent);
        log!("delete? {paths:?} {hows:?} {off:?}");
        let size = size.or_else(|| match paths.len() {
            1 => self.listings.get(&source::listed_in(&path)).and_then(|l| l.as_ref().ok()).and_then(|l| {
                l.files.iter().find(|f| f.path == path).map(|f| f.size)
            }),
            _ => Some(self.images_size(&paths)),
        });
        let ntfs = hows[0] == source::Deletion::SystemTrash && !self.base.contains("://") && devices::on_ntfs(&format!("/{}", path.trim_end_matches('/')));
        // Folders: their first level read at once for what the grid does not show (the warning).
        let dirs: Vec<String> = paths.iter().filter(|p| p.ends_with('/') && !source::is_trash(p)).cloned().collect();
        let check = (!dirs.is_empty()).then(|| {
            let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
            loader.check_unseen(dirs, stop.clone());
            DeleteCheck::Checking(stop)
        });
        self.stop_delete_check();
        self.delete_restore.delete_check = check;
        self.delete_restore.delete_confirm = Some(crate::delete_plan::DeleteAsk { paths, size, hows, ntfs, off });
    }

    /// How each of `paths` goes, by its disk (#432 c), and why Windows' Recycle Bin of one going
    /// for good when nobody chose it is switched off (#432 d). In the trash everything goes for
    /// good: there is no trash of the trash.
    fn delete_hows(&self, loader: &crate::loader::Loader, paths: &[String], permanent: bool) -> (Vec<source::Deletion>, Option<crate::recycle_bin::Off>) {
        // The Recycle Bins read again: one switched off meanwhile in Windows counts (#432).
        crate::recycle_bin::forget();
        let chosen = |p: &str| crate::delete_plan::chosen_for_good(permanent, p);
        let hows = crate::delete_plan::hows(paths, permanent, |p| loader.deletion(p, self.settings.local_permanent, self.settings.remote_delete, crate::recycle_bin::Check::Delete));
        let off = match self.settings.local_permanent {
            true => None,
            false => paths.iter().zip(&hows).filter(|(p, how)| **how == source::Deletion::Permanent && !chosen(p)).find_map(|(p, _)| loader.bin_off(p)),
        };
        (hows, off)
    }

    /// Confirmation of the deletion: what will happen, name and size. Enter confirms, Esc cancels;
    /// with a folder chosen Enter cancels too, Delete waits for the reading of the folders' first
    /// level, and a warning appears if they hold something the grid does not show.
    pub(crate) fn delete_window(&mut self, ctx: &egui::Context) {
        // Taken, not copied at every frame with all its items (audit 30/12 N04.7): put back unless answered.
        let Some(asked) = self.delete_restore.delete_confirm.take() else { return };
        let (paths, how) = (&asked.paths, asked.how());
        let folders = paths.iter().any(|p| p.ends_with('/')) && !source::is_trash(&paths[0]);
        // The button says what happens: to the trash, or deleted for good.
        let words = crate::delete_plan::words(paths, &asked.hows);
        let yes = self.i18n.t(words.button);
        let mut text = self.delete_text(&asked);
        let reading = matches!(self.delete_restore.delete_check, Some(DeleteCheck::Checking(_)));
        // A folder's check waits for a phone busy copying or moving a file itself: said, or the
        // grey Delete looked broken (Piero, 25/11).
        if reading && let Some((what, name, s)) = self.base.starts_with("mtp://").then(crate::mtp::working).flatten() {
            text = format!("{text}\n\n{}", self.i18n.t_args("delete-phone-busy", &[("what", &what), ("name", &crate::save_dialogs::md(&name)), ("s", &s.to_string()), ("button", &yes)]));
        } else if reading && let Some((_, name)) = crate::mtp::turn::deaf(&self.base) {
            // Writing a big file (`transfer::through_pc`): the same words as the status bar.
            text = format!("{text}\n\n{}", self.i18n.t_args("status-phone-deaf", &[("name", &crate::save_dialogs::md(&name))]));
        }
        if reading {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let no = self.i18n.t("delete-no");
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, "delete").map(|enter| enter && !folders);
        // Cancel highlighted when the deletion cannot be undone, and for folders (#311).
        let safe = folders || how == source::Deletion::Permanent || source::is_trash(&paths[0]);
        let title = self.i18n.t(words.title);
        // Deleting for good: the triangle, and Delete in red (FD); to a trash, a plain question.
        let permanent = how == source::Deletion::Permanent;
        let ask = confirm::Ask::signed(permanent, title, text);
        let ask = if permanent { ask.red() } else { ask };
        match confirm::yes_no(ctx, "delete", ask, yes, !reading, no, keys, safe) {
            Some(true) => {
                self.stop_delete_check();
                if !self.dup_confirmed(ctx, &asked.items()) {
                    self.start_delete_each(asked.items());
                }
                self.marked.clear();
                self.delete_restore.delete_confirm = None;
            }
            Some(false) => {
                self.stop_delete_check();
                self.delete_restore.delete_confirm = None;
            }
            None => self.delete_restore.delete_confirm = Some(asked),
        }
    }

    /// `start_delete_each`, all the items one way (the tests).
    #[cfg(test)]
    pub(crate) fn start_delete(&mut self, paths: Vec<String>, how: source::Deletion) {
        self.start_delete_each(paths.into_iter().map(|p| (p, how)).collect());
    }

    /// The deletion confirmed, each item its own way (#432 c): on its way in the background,
    /// counted in the status bar; on a share of the network, waited for `share_wait::GIVE_UP`
    /// (`wait_for_deletion`).
    pub(crate) fn start_delete_each(&mut self, items: Vec<(String, source::Deletion)>) {
        let Some(loader) = &self.loader else { return };
        log!("delete confirmed: {} items", items.len());
        self.deleting.left += items.len();
        self.deleting.emptying = crate::emptying::Emptying::of(&items);
        let paths = items.iter().map(|(p, _)| p.clone()).collect();
        let shown = crate::deletion_box::DeletionBox::of(&loader.store(), &items);
        loader.delete_each(items, shown.as_ref().map(|b| b.stop.clone()).unwrap_or_default());
        self.deleting.shown = shown;
        self.deleting.place = Some((self.place_root(), self.place_name()));
        self.wait_for_deletion(paths);
    }

    /// The text of the deletion window: what happens, and the warning about the folders if needed.
    fn delete_text(&self, ask: &crate::delete_plan::DeleteAsk) -> String {
        let (paths, how) = (&ask.paths, ask.how());
        let path = &paths[0];
        let (_, k) = crate::delete_plan::many_id(&ask.hows);
        let id = crate::delete_plan::words(paths, &ask.hows).question;
        let size = ask.size.map(|s| self.human_size(s)).unwrap_or_default();
        let (n, k) = (paths.len().to_string(), k.to_string());
        let many_folders = match paths.iter().any(|p| p.ends_with('/')) {
            true => format!(" {}", self.i18n.t("delete-many-folders")),
            false => String::new(),
        };
        let args = [("name", &crate::save_dialogs::md(source::shown(path))), ("size", &size), ("n", &n), ("k", &k), ("folders", &many_folders)];
        let mut text = self.i18n.t_args(&id, &args.map(|(k, v)| (k, v.as_str())));
        if let Some(off) = ask.off {
            text = format!("{text}\n\n{}", self.i18n.t(crate::delete_plan::off_id(off)));
        }
        if ask.ntfs {
            text = format!("{text}\n\n{}", self.i18n.t("delete-ntfs"));
        }
        if let Some(warning) = self.unseen_text(paths.iter().filter(|p| p.ends_with('/')).count(), how) {
            text = format!("{text}\n\n{warning}");
        }
        text
    }

    /// The warning when the folders about to be deleted (`folders` of them) hold something the grid
    /// does not show, or could not be read; nothing while reading or when there is nothing.
    fn unseen_text(&self, folders: usize, how: source::Deletion) -> Option<String> {
        match &self.delete_restore.delete_check {
            Some(DeleteCheck::Done(Ok(Some((name, dir))))) => {
                let (name, dir, n) = (crate::save_dialogs::md(name), crate::save_dialogs::md(source::name(dir)), folders.to_string());
                let how = if how == source::Deletion::Permanent { "permanent" } else { "trash" };
                Some(self.i18n.t_args("delete-unseen-found", &[("name", &name), ("folder", &dir), ("n", &n), ("how", how)]))
            }
            Some(DeleteCheck::Done(Err(e))) => {
                log!("delete: first level not read: {e:?}");
                Some(self.i18n.t("delete-unseen-failed"))
            }
            _ => None,
        }
    }

    /// Stops a check of the folders still running, and forgets its answer.
    pub(crate) fn stop_delete_check(&mut self) {
        if let Some(DeleteCheck::Checking(stop)) = &self.delete_restore.delete_check {
            stop.store(true, Ordering::Relaxed);
        }
        self.delete_restore.delete_check = None;
    }

    pub(crate) fn ask_rename(&mut self, path: Option<String>) {
        // One at a time, also from F2: with several marked it renamed only the one under the cursor.
        if self.chosen(path.clone()).len() > 1 {
            return;
        }
        let path = path.or_else(|| self.target()).filter(|p| self.can_change(p) && !source::is_trash(p) && !source::in_trash(p));
        if let Some(path) = path.filter(|p| self.not_being_saved(&self.base.clone(), vec![p.clone()]).is_some()) {
            log!("rename? {path:?}");
            self.rename = Some((source::name(&path).to_string(), path, true));
        }
    }

    /// New name, in a text field with the old one. Enter confirms, Esc cancels. The name is
    /// checked here: not empty, no separators, not already in the folder; a name the grid would not
    /// show any more (a file's extension changed or taken away, a hidden file or folder) is said,
    /// and goes.
    pub(crate) fn rename_window(&mut self, ctx: &egui::Context) {
        let Some((mut name, path, first)) = self.rename.clone() else { return };
        let old = source::name(&path).to_string();
        self.ask_folds(ctx, &source::parent(&path), first);
        let line = |name: &str| match self.name_problem(&source::parent(&path), name, Some(&old)) {
            Some(problem) => Some(NameLine::Problem(problem)),
            None => crate::name_case::out_of_the_grid(&old, name, path.ends_with('/')).map(|id| NameLine::Warning(self.i18n.t(id))),
        };
        // The name selected without the extension, as file managers do.
        let end = if path.ends_with('/') { old.chars().count() } else { old.rfind('.').map_or(old.chars().count(), |i| old[..i].chars().count()) };
        let texts = (self.i18n.t("rename-title"), self.i18n.t("rename-ok"), self.i18n.t("delete-no"));
        let mut key = self.key_answer;
        let answer = name_window(ctx, "rename", texts, &mut name, first.then_some(end), line, &mut key);
        self.key_answer = key;
        match answer {
            Some(true) => {
                if name.trim() != old
                    && let Some(loader) = &self.loader
                {
                    loader.rename(path, name.trim().to_string());
                }
                self.rename = None;
            }
            Some(false) => self.rename = None,
            None => self.rename = Some((name, path, false)),
        }
    }

    pub(crate) fn ask_restore(&mut self, path: Option<String>) {
        let Some(path) = path.or_else(|| self.target()) else { return };
        log!("restore? {path:?}");
        if source::is_trash(&path) {
            if let Some(loader) = &self.loader {
                loader.trash_items(path);
            }
        } else if source::in_trash(&path) {
            self.delete_restore.restore_queue.push_back(path);
        }
    }

    /// Sends the next item of the queue, when the previous one is done and nothing is being asked.
    pub(crate) fn next_restore(&mut self) {
        if self.delete_restore.restore_busy || self.delete_restore.restore_conflict.is_some() {
            return;
        }
        if let (Some(path), Some(loader)) = (self.delete_restore.restore_queue.pop_front(), &self.loader) {
            self.delete_restore.restore_busy = true;
            loader.restore(path, source::Conflict::Ask, self.delete_restore.restore_queue.is_empty());
        }
    }

    /// The name of an item being put back is taken: files can replace or be kept both, folders
    /// can merge or be kept both. Cancel also stops the rest of a Restore all.
    pub(crate) fn restore_window(&mut self, ctx: &egui::Context) {
        // The name as it is in the folder: "A.JPG" for "a.jpg" coming back (Q45).
        let Some((path, there)) = self.delete_restore.restore_conflict.clone() else { return };
        let folder = path.ends_with('/');
        let place = source::name(&source::restore_place(&path).0).to_string();
        let text = self.i18n.t_args("restore-taken", &[("name", &crate::save_dialogs::md(&there)), ("folder", &crate::save_dialogs::md(&place))]);
        let t = |id| self.i18n.t(id);
        let first = if folder {
            (t("restore-merge"), source::Conflict::Merge)
        } else {
            (t("restore-replace"), source::Conflict::Replace)
        };
        let buttons = vec![(first.0, true, first.1), (t("restore-keep-both"), true, source::Conflict::KeepBoth)];
        let cancel = t("delete-no");
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, "restore").and_then(|yes| (!yes).then_some(None));
        match confirm::choose(ctx, "restore", confirm::Ask::warning(t("taken-title"), text), buttons, cancel, keys, 1) {
            Some(Some(conflict)) => {
                if let Some(loader) = &self.loader {
                    self.delete_restore.restore_busy = true;
                    loader.restore(path, conflict, self.delete_restore.restore_queue.is_empty());
                }
                self.delete_restore.restore_conflict = None;
            }
            Some(None) => {
                self.delete_restore.restore_conflict = None;
                self.delete_restore.restore_queue.clear();
            }
            None => {}
        }
    }
}

/// The Fluent id of what is wrong with `name` for an item of a folder (Rename and New folder, also
/// in the folder chooser): not a name, also in a folder of Windows (`windows`), or `taken` by
/// another item there. The name of EyeCanSee's trash folder is not one either (#435: a folder of
/// the user's with it would be taken for the trash, and emptied with it), also with other
/// capitals where the folder takes them for the same name (`folds`).
pub(crate) fn name_problem_id(windows: bool, folds: bool, name: &str, taken: bool) -> Option<&'static str> {
    let trash = name == source::TRASH_DIR || (folds && source::same_name(name, source::TRASH_DIR));
    if trash || !source::typed_name_fits(windows, name) {
        Some("rename-bad")
    } else if taken {
        Some("rename-taken")
    } else {
        None
    }
}

/// `name_problem_id` for an item of the folder `dir` of `store` (Rename, New folder): a folder of Windows
/// has its own names (`source::windows_folder`), and on a phone a name that ends with a dot or a
/// blank is not a valid one (`mtp::typed_badly`, D322), on each of its storages.
pub(crate) fn name_problem_in(store: Option<&source::Store>, dir: &str, folds: bool, name: &str, taken: bool) -> Option<&'static str> {
    if store.is_some_and(|s| crate::mtp::typed_badly(s, dir, name)) {
        return Some("rename-bad");
    }
    name_problem_id(store.is_some_and(|s| source::windows_folder(cfg!(windows), s)), folds, name, taken)
}

/// The line under the name field: what is wrong with the name (OK greyed out), or what the name
/// will do (OK stays on).
pub(crate) enum NameLine {
    Problem(String),
    Warning(String),
}

/// A name in a text field, as Rename and New folder ask it: `select` = on the first frame, the
/// field takes the focus with the first characters selected. Enter in the field confirms (when
/// there is no problem); OK and Cancel as every question's buttons (#311), OK highlighted (greyed
/// out with the problem over it); Esc cancels, also as `key` (`App::key_answer`, nothing
/// focused). The `line` under the field, of the name (trimmed) as it is after the field: a character and
/// Enter can come in one frame (RILDUB R04.1). `Some(true)` OK, `Some(false)` cancelled.
pub(crate) fn name_window(ctx: &egui::Context, id: &str, (title, ok, cancel): (String, String, String), name: &mut String, select: Option<usize>, line: impl Fn(&str) -> Option<NameLine>, key: &mut Option<bool>) -> Option<bool> {
    let esc = crate::confirm::answer(ctx, key, id) == Some(false) || ctx.input(|i| i.key_pressed(Key::Escape));
    let mut answer = esc.then_some(false);
    egui::Modal::new(egui::Id::unique(id)).show(ctx, |ui| {
        ui.set_width(420.0);
        crate::theme::title(ui, title.clone());
        ui.add_space(4.0);
        let mut out = egui::TextEdit::singleline(name).desired_width(f32::INFINITY).show(ui);
        ui.ctx().accesskit_node_builder(out.response.id, |node| node.set_label(title));
        if let Some(end) = select {
            out.response.request_focus();
            let range = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(end));
            out.state.cursor.set_char_range(Some(range));
            out.state.store(ui.ctx(), out.response.id);
        }
        let line = line(name.trim());
        let problem = match &line {
            Some(NameLine::Problem(p)) => Some(p.clone()),
            _ => None,
        };
        let enter = out.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if enter && problem.is_some() {
            // The field keeps the keyboard: without it Cancel took the highlight (OK is greyed out).
            out.response.request_focus();
        }
        if let Some(NameLine::Problem(text) | NameLine::Warning(text)) = &line {
            crate::error_bar::hint(ui, text);
        }
        ui.add_space(8.0);
        let labels = [(ok, problem.is_none()), (cancel, true)];
        match ui.horizontal(|ui| crate::confirm::buttons_hint(ui, id, &labels, 0, std::slice::from_ref(&problem))).inner {
            Some(0) => answer = Some(true),
            Some(_) => answer = Some(false),
            None if enter && problem.is_none() => answer = Some(true),
            None => {}
        }
    });
    answer
}

/// A paste waiting for answers about names already in the destination.
pub(crate) struct PasteAsk {
    pub(crate) dir: String,
    /// Still to ask, each with the name of the item in the way; `None` until the loader has looked.
    pub(crate) conflicts: Option<Vec<(String, String)>>,
    /// The files in the way, as they were when the loader looked (`transfer::question`).
    pub(crate) files: transfer::AsListed,
    pub(crate) choices: HashMap<String, transfer::Choice>,
    /// "Apply to all".
    pub(crate) all: bool,
    /// What it takes, as it was when asked (audit 30/12 N50.3: files cut since were moved in its place), and
    /// where it goes; `None` (tests): the clipboard's into the place open.
    pub(crate) what: Option<(transfer::Clip, transfer::Dest)>,
    /// Dropped (#362): `what` is a drag's, not the clipboard's.
    pub(crate) dropped: bool,
}

/// The line of the copy box that says where the copy goes, and the whole place for its tip: the
/// name of the destination folder, as file managers say it (G3, 30/11: the whole path, cut at the
/// box's width, did not show it), or the whole place at the top of a disk, phone or server.
fn to_line(i18n: &crate::i18n::I18n, base: &str, dest: &str) -> (String, String) {
    let whole = crate::navigation::as_text(&shown(base, dest)).into_owned();
    let name = match source::name(dest) {
        "" => whole.as_str(),
        name => name,
    };
    (i18n.t_plain("transfer-to", &[("dir", name)]), whole)
}

#[cfg(test)]
mod tests {
    /// Q9 (audit 27/11, DS6): in a folder of Windows a typed name is also one Windows can write
    /// ("a:b" would make a hidden stream of a file "a", "NUL" no file at all), refused with the
    /// sentence of a name that is not valid; elsewhere (Linux, a phone, a server) it goes as before.
    #[test]
    fn typed_names_in_a_folder_of_windows() {
        for bad in ["a:b", "NUL", "nul.txt", "COM1.jpg", "name.", "what?", "x|y"] {
            assert_eq!(super::name_problem_id(true, true, bad, false), Some("rename-bad"), "{bad:?}");
            assert_eq!(super::name_problem_id(false, true, bad, false), None, "{bad:?}");
        }
        for bad in ["", ".", "..", "a/b", "a\\b"] {
            assert_eq!((super::name_problem_id(true, true, bad, false), super::name_problem_id(false, true, bad, false)), (Some("rename-bad"), Some("rename-bad")), "{bad:?}");
        }
        for good in ["Beach 12.30", "Città", "a (2)", ".hidden"] {
            assert_eq!((super::name_problem_id(true, true, good, false), super::name_problem_id(false, true, good, false)), (None, None), "{good:?}");
        }
        assert_eq!(super::name_problem_id(true, true, "a", true), Some("rename-taken"));
    }

    /// D322 (24/12): on a phone, Rename and New folder take no name that ends with a dot or a
    /// blank, taken or not: a memory card drops them, and the item was written over the one named
    /// without them. In a folder of this computer such a name is its system's to judge.
    #[test]
    fn typed_names_on_a_phone() {
        // A made-up serial: the phone is never asked.
        let phone = crate::source::Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new("eyecansee-test-no-phone")));
        let here = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        for bad in ["photo.jpg.", "photo.jpg..", "photo.jpg ", "photo.jpg. .", "album.", "album "] {
            for taken in [false, true] {
                assert_eq!(super::name_problem_in(Some(&phone), "", true, bad, taken), Some("rename-bad"), "{bad:?}, taken {taken}");
            }
            assert_eq!(super::name_problem_in(Some(&here), "", true, bad, false), cfg!(windows).then_some("rename-bad"), "{bad:?} on this computer");
        }
        for good in ["photo.jpg", "a.b.jpg", ".hidden", "album", "a (2)", "what?"] {
            assert_eq!(super::name_problem_in(Some(&phone), "", true, good, false), None, "{good:?}");
        }
        assert_eq!(super::name_problem_in(Some(&phone), "", true, "photo.jpg", true), Some("rename-taken"));
        assert_eq!(super::name_problem_in(None, "", true, "album.", false), None, "no place open");
    }

    /// Audit 30/12 T30.1: the same on a phone reached through the file manager (gvfs), whose folders are of
    /// this computer; not in its other folders. Made-up mounts.
    #[cfg(unix)]
    #[test]
    fn typed_names_on_a_phone_through_gvfs() {
        let here = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root("/")).unwrap());
        let problem = |dir: &str, name: &str| super::name_problem_in(Some(&here), dir, true, name, false);
        for bad in ["photo.jpg.", "album ", "album."] {
            assert_eq!(problem("run/user/1000/gvfs/mtp:host=made-up/Card/DCIM/", bad), Some("rename-bad"), "{bad:?}");
            assert_eq!(problem("run/user/1000/gvfs/smb-share:server=made-up,share=x/", bad), None, "{bad:?} on a server");
            assert_eq!(problem("home/made-up/", bad), None, "{bad:?} on this computer");
        }
        assert_eq!(problem("run/user/1000/gvfs/mtp:host=made-up/Card/DCIM/", "photo.jpg"), None);
    }

    /// #435: the name of EyeCanSee's trash folder is not valid on every place, before a name
    /// taken; with other capitals only where they do not count (`folds`).
    #[test]
    fn the_trash_name_is_not_a_name() {
        use crate::source::TRASH_DIR;
        for windows in [true, false] {
            for folds in [true, false] {
                assert_eq!(super::name_problem_id(windows, folds, TRASH_DIR, false), Some("rename-bad"), "{windows} {folds}");
                assert_eq!(super::name_problem_id(windows, folds, TRASH_DIR, true), Some("rename-bad"), "{windows} {folds}, taken");
                for other in [".eyecansee-trash", ".EYECANSEE-TRASH"] {
                    assert_eq!(super::name_problem_id(windows, folds, other, false), folds.then_some("rename-bad"), "{other:?} {windows} {folds}");
                }
                for good in [".EyeCanSee-trash2", "EyeCanSee-trash", ".EyeCanSee"] {
                    assert_eq!(super::name_problem_id(windows, folds, good, false), None, "{good:?}");
                }
            }
        }
    }

    /// #432 (c, d): the question by its items: the reason line when Windows' Recycle Bin is
    /// switched off (for the disk, or on this computer), none otherwise; both trashes said when
    /// the items go to both; how many go for good when some do.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_deletion_says_why_and_where() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use crate::delete_plan::DeleteAsk;
        use crate::recycle_bin::Off;
        use crate::source::Deletion::{Permanent, SystemTrash, TrashFolder};
        if own_folder("file_dialogs::tests::the_deletion_says_why_and_where") {
            return;
        }
        let dir = folder("delete-why", &["a.png", "b.png"]);
        let h = Harness::new(&dir);
        let (a, b) = (format!("{}a.png", h.app.dir), format!("{}b.png", h.app.dir));
        let i18n = &h.app.i18n;
        let (disk, computer) = (i18n.t("delete-bin-off-disk"), i18n.t("delete-bin-off-computer"));
        let ask = |paths: &[&String], hows: &[crate::source::Deletion], off| DeleteAsk { paths: paths.iter().map(|p| p.to_string()).collect(), size: Some(1), hows: hows.to_vec(), ntfs: false, off };
        let text = h.app.delete_text(&ask(&[&a], &[Permanent], Some(Off::Disk)));
        assert!(text.ends_with(&disk) && !text.contains(&computer), "{text}");
        let text = h.app.delete_text(&ask(&[&a], &[Permanent], Some(Off::Policy)));
        assert!(text.ends_with(&computer), "{text}");
        let text = h.app.delete_text(&ask(&[&a], &[Permanent], None));
        assert!(!text.contains(&disk) && !text.contains(&computer), "{text}");
        let mixed = h.app.delete_text(&ask(&[&a, &b], &[SystemTrash, TrashFolder], None));
        assert!(mixed.contains(".EyeCanSee-trash") && !mixed.contains(&disk), "{mixed}");
        let some = h.app.delete_text(&ask(&[&a, &b], &[SystemTrash, Permanent], Some(Off::Disk))).replace(['\u{2068}', '\u{2069}'], "");
        assert!(some.contains("**1 ") && some.ends_with(&disk), "{some}");
    }

    /// What the guide says (`delete.md`, audit 30/12 N36.1 and N36.d5): with a folder chosen, or a file
    /// deleted for good, Cancel is highlighted and Enter deletes nothing; Tab goes to Delete, and
    /// Enter presses it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn enter_cancels_and_tab_reaches_delete() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::Key;
        if own_folder("file_dialogs::tests::enter_cancels_and_tab_reaches_delete") {
            return;
        }
        let dir = folder("delete-tab", &["a.png", "b.png"]);
        std::fs::create_dir(dir.join("album")).unwrap();
        let mut h = Harness::new(&dir);
        for name in ["album/", "a.png"] {
            let path = format!("{}{name}", h.app.dir);
            let ask = |h: &mut Harness| {
                h.app.ask_delete_paths(vec![path.clone()], true, None);
                h.until(|a| !matches!(a.delete_restore.delete_check, Some(super::DeleteCheck::Checking(_))), "the folder looked into");
                h.frame(Vec::new());
                h.frame(Vec::new());
            };
            ask(&mut h);
            h.key(Key::Enter);
            h.frame(Vec::new());
            assert!(h.app.delete_restore.delete_confirm.is_none() && h.app.deleting.left == 0 && dir.join(name).exists(), "{name}: Enter did not cancel");
            ask(&mut h);
            h.key(Key::Tab);
            h.key(Key::Enter);
            h.frame(Vec::new());
            assert!(h.app.delete_restore.delete_confirm.is_none(), "{name}: Enter on Delete did not press it");
            h.until(|a| a.deleting.left == 0 && !dir.join(name).exists(), "deleted");
        }
    }

    /// G3: the copy box names the destination folder, with its whole place in the tip; at the top
    /// of a place, the place.
    #[test]
    fn the_copy_box_names_the_folder() {
        let i18n = crate::i18n::I18n::new("it");
        // A made-up folder.
        assert_eq!(super::to_line(&i18n, "/", "home/me/Arrivo_it/"), ("In Arrivo_it".to_string(), "/home/me/Arrivo_it/".to_string()));
        assert_eq!(super::to_line(&i18n, "/", ""), ("In /".to_string(), "/".to_string()));
        assert_eq!(super::to_line(&i18n, "sftp://host/", ""), ("In sftp://host/".to_string(), "sftp://host/".to_string()));
        assert_eq!(super::to_line(&i18n, "sftp://host/", "foto/2026/").0, "In 2026");
        assert_eq!(super::to_line(&i18n, r"C:\", "Users/Demo/").1, r"C:\Users\Demo\");
        // A name with "%20" in it as it is, not as its address has it (R05.3).
        assert_eq!(super::to_line(&i18n, "sftp://host/", "Mia%20foto/"), ("In Mia%20foto".to_string(), "sftp://host/Mia%20foto/".to_string()));
    }

    /// #311: Rename and New folder keep their keys, also with nothing focused (a click on the
    /// body of the window): the grid and the shortcuts under them get none. Enter with nothing
    /// focused presses OK, Esc cancels; Enter in the field on a name that does not go leaves the
    /// field where it is (the highlight went to Cancel, and the next Enter opened the picture).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn name_windows_keep_their_keys() {
        use crate::audit_family_1::{Harness, folder, keys_stay_in_window, own_folder};
        use eframe::egui::Key;
        if own_folder("file_dialogs::tests::name_windows_keep_their_keys") {
            return;
        }
        let dir = folder("name-keys", &["a.png", "b.png", "c.png"]);
        let mut h = Harness::new(&dir);
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
        h.app.ask_rename(None);
        h.frame(Vec::new());
        keys_stay_in_window(&mut h, |a| a.rename.is_some());
        h.blur();
        h.key(Key::Escape);
        assert!(h.app.rename.is_none(), "Esc did not close Rename");
        h.app.ask_rename(None);
        h.frame(Vec::new());
        h.blur();
        h.key(Key::Enter);
        assert!(h.app.rename.is_none() && h.app.viewing.is_none() && dir.join("a.png").exists(), "Enter did not press OK, or reached the grid");
        // A name with a separator: Enter in the field twice, the window stays and the grid has nothing.
        h.app.ask_rename(None);
        h.frame(Vec::new());
        h.app.rename.as_mut().unwrap().0 = "x/y.png".into();
        for _ in 0..2 {
            h.key(Key::Enter);
            h.frame(Vec::new());
            assert!(h.app.rename.is_some() && h.app.viewing.is_none() && h.ctx.text_edit_focused(), "Enter on a name that does not go");
        }
        h.app.rename = None;
        h.app.ask_new_folder(None);
        h.frame(Vec::new());
        keys_stay_in_window(&mut h, |a| a.new_folder.is_some());
        h.blur();
        h.key(Key::Escape);
        assert!(h.app.new_folder.is_none(), "Esc did not close New folder");
    }

    /// RILDUB R04.1: the last character and Enter in one frame, as a slow PC gives them: the name is the one
    /// in the field, and is looked at as it is there. It was the one before that character.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_character_and_enter_in_one_frame() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::{Event, Key, Modifiers};
        if own_folder("file_dialogs::tests::a_character_and_enter_in_one_frame") {
            return;
        }
        let dir = folder("name-at-once", &["a.png", "b.png"]);
        let mut h = Harness::new(&dir);
        let type_and_enter = |h: &mut Harness, text: &str| {
            let enter = |pressed| Event::Key { key: Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
            h.frame(vec![Event::Text(text.to_string()), enter(true), enter(false)]);
        };
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
        h.app.ask_rename(None);
        h.frame(Vec::new());
        // Over the "a" selected: the name of the other file.
        type_and_enter(&mut h, "b");
        assert_eq!(h.app.rename.as_ref().map(|r| r.0.as_str()), Some("b.png"), "a name taken, not looked at");
        h.frame(Vec::new());
        type_and_enter(&mut h, "c");
        assert!(h.app.rename.is_none(), "a name that goes");
        h.until(|_| dir.join("bc.png").exists(), "the file renamed");
        assert!(dir.join("b.png").exists() && !dir.join("a.png").exists());
        h.app.ask_new_folder(None);
        h.frame(Vec::new());
        type_and_enter(&mut h, "x/");
        assert_eq!(h.app.new_folder.as_ref().map(|n| n.0.as_str()), Some("x/"), "not a name, not looked at");
        h.app.new_folder = None;
        h.app.ask_new_folder(None);
        h.frame(Vec::new());
        type_and_enter(&mut h, "album");
        assert!(h.app.new_folder.is_none(), "a name that goes");
        h.until(|_| dir.join("album").is_dir(), "the folder made");
    }

    /// Piero 11/12 (#435): Rename to a name the grid does not show ("b.jgp", "b", "b.jpg.", or
    /// ".b.jpg", a hidden file) says under the field that the file will not show any more, and why
    /// (the extension when both), and Rename stays on; another extension the grid shows, other
    /// capitals and another name keep it there and say nothing.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_name_out_of_the_grid_is_said() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::Key;
        if own_folder("file_dialogs::tests::a_name_out_of_the_grid_is_said") {
            return;
        }
        let dir = folder("rename-unseen", &["b.jpg"]);
        let mut h = Harness::new(&dir);
        (h.app.cursor, h.app.selected, h.app.focus, h.keep_painted) = (true, 0, crate::Focus::Grid, true);
        let (unseen, hidden) = (h.app.i18n.t("rename-unseen"), h.app.i18n.t("rename-hidden"));
        h.app.ask_rename(None);
        h.frame(Vec::new());
        let mut said = |name: &str| {
            h.app.rename.as_mut().unwrap().0 = name.into();
            h.frame(Vec::new());
            (h.visible(&unseen), h.visible(&hidden))
        };
        for name in ["b.jgp", "b", "b.jpg.", ".b.jgp"] {
            assert_eq!(said(name), (true, false), "{name:?}");
        }
        assert_eq!(said(".b.jpg"), (false, true), "a hidden file");
        for name in ["b.png", "B.JPG", "c.jpg", "b.jpg"] {
            assert_eq!(said(name), (false, false), "{name:?}");
        }
        said("b.jgp");
        h.key(Key::Enter);
        h.until(|a| a.rename.is_none(), "Rename answered");
        h.until(|_| dir.join("b.jgp").is_file(), "the file renamed");
    }

    /// Piero 11/12 (#435): Rename of a folder to a name starting with a dot (".Album") says under
    /// the field that the folder becomes hidden, and Rename stays on; its extension, other capitals
    /// and another name say nothing; a file made hidden keeps the file's line.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_folder_out_of_the_grid_is_said() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::Key;
        if own_folder("file_dialogs::tests::a_folder_out_of_the_grid_is_said") {
            return;
        }
        let dir = folder("rename-folder-hidden", &["b.jpg"]);
        std::fs::create_dir_all(dir.join("Album")).unwrap();
        let mut h = Harness::new(&dir);
        h.keep_painted = true;
        h.until(|a| a.listing_dirs() == 1 && a.listing_pending.is_empty(), "the folder listed");
        let texts = ["rename-folder-hidden", "rename-hidden", "rename-unseen"].map(|id| h.app.i18n.t(id));
        let base = h.app.dir.clone();
        h.app.ask_rename(Some(format!("{base}Album/")));
        h.frame(Vec::new());
        let mut said = |path: &str, name: &str| {
            h.app.rename = Some((name.into(), format!("{base}{path}"), false));
            h.frame(Vec::new());
            texts.clone().map(|t| h.visible(&t))
        };
        assert_eq!(said("Album/", ".Album"), [true, false, false], "a hidden folder");
        for name in ["Album.jgp", "Album.", "ALBUM", "Photos", "Album"] {
            assert_eq!(said("Album/", name), [false, false, false], "{name:?}");
        }
        assert_eq!(said("b.jpg", ".b.jpg"), [false, true, false], "a hidden file");
        assert_eq!(said("Album/", ".Album"), [true, false, false], "a hidden folder again");
        h.key(Key::Enter);
        h.until(|a| a.rename.is_none(), "Rename answered");
        h.until(|_| dir.join(".Album").is_dir(), "the folder renamed");
    }

    /// Piero 11/12 (#435): New folder and Rename to `.EyeCanSee-trash`, the name of EyeCanSee's
    /// trash folder, say under the field that the name is not valid; Enter leaves the window
    /// open and nothing is made or renamed.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_trash_name_is_refused() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use crate::trash::TRASH_DIR;
        use eframe::egui::Key;
        if own_folder("file_dialogs::tests::the_trash_name_is_refused") {
            return;
        }
        let dir = folder("trash-name-refused", &["b.jpg"]);
        let mut h = Harness::new(&dir);
        (h.app.cursor, h.app.selected, h.app.focus, h.keep_painted) = (true, 0, crate::Focus::Grid, true);
        let bad = h.app.i18n.t("rename-bad");
        h.app.ask_new_folder(None);
        h.frame(Vec::new());
        h.app.new_folder.as_mut().unwrap().0 = TRASH_DIR.into();
        h.frame(Vec::new());
        assert!(h.visible(&bad), "New folder: the name not said not valid");
        for _ in 0..2 {
            h.key(Key::Enter);
            h.frame(Vec::new());
            assert!(h.app.new_folder.is_some(), "New folder: Enter on the trash's name");
        }
        h.app.new_folder = None;
        h.app.ask_rename(None);
        h.frame(Vec::new());
        h.app.rename.as_mut().unwrap().0 = TRASH_DIR.into();
        h.frame(Vec::new());
        assert!(h.visible(&bad), "Rename: the name not said not valid");
        for _ in 0..2 {
            h.key(Key::Enter);
            h.frame(Vec::new());
            assert!(h.app.rename.is_some(), "Rename: Enter on the trash's name");
        }
        h.app.rename = None;
        for _ in 0..5 {
            h.frame(Vec::new());
        }
        assert!(!dir.join(TRASH_DIR).exists() && dir.join("b.jpg").is_file(), "a folder made or the file renamed");
    }

    /// #311: F5 typed in the field of Rename (and of every window with fields: the field has
    /// the keys) did not stay there: the folder under the window was read again.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn f5_in_a_field_stays_in_the_window() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("file_dialogs::tests::f5_in_a_field_stays_in_the_window") {
            return;
        }
        let mut h = Harness::new(&folder("f5-field", &["a.png"]));
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
        h.app.ask_rename(None);
        h.frame(Vec::new());
        assert!(h.ctx.text_edit_focused(), "the name field has the keys");
        h.key(eframe::egui::Key::F5);
        assert!(h.app.rename.is_some() && h.app.listings.contains_key(&h.app.dir), "F5 in the field read the folder under the window again");
    }

    /// #311: with the guide over Rename, Enter answers nothing under it, also once a button of
    /// Rename has the highlight (a window that asks highlights its default button when nothing
    /// has the keys).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn enter_under_the_guide_answers_nothing() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use eframe::egui::Key;
        if own_folder("file_dialogs::tests::enter_under_the_guide_answers_nothing") {
            return;
        }
        let mut h = Harness::new(&folder("guide-over", &["a.png"]));
        (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
        h.app.ask_rename(None);
        h.frame(Vec::new());
        h.key(Key::F1);
        assert!(h.app.help.open, "F1 did not open the guide");
        h.blur();
        for _ in 0..2 {
            h.key(Key::Enter);
            h.frame(Vec::new());
            assert!(h.app.rename.is_some() && h.app.help.open, "Enter under the guide answered Rename");
        }
    }

    /// Audit 27/11 F.2 (#197): the answer of the check of an older paste (into a slow phone or
    /// server, left meanwhile: `leave_source`) came to the paste asked now, which then started at
    /// once, and the file of the same name in the new folder was replaced without a question.
    /// Here the old answer ("no name taken", true for the folder of the first paste) is in the
    /// channel before the check of the new one.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn an_old_paste_check_does_not_answer_the_new_paste() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("file_dialogs::tests::an_old_paste_check_does_not_answer_the_new_paste") {
            return;
        }
        let dir = folder("paste-old-check", &["a.png"]);
        std::fs::create_dir_all(dir.join("b")).unwrap();
        std::fs::write(dir.join("b/a.png"), b"there before").unwrap();
        let mut h = Harness::new(&dir);
        let a = h.app.files().iter().find(|f| f.path.ends_with("a.png")).unwrap().path.clone();
        let ctx = h.ctx.clone();
        h.app.clip(&ctx, Some(a), false);
        let into = format!("{}b/", h.app.dir);
        h.app.tx.send(crate::loader::Msg::PasteCheck(0, Ok((String::new(), Vec::new(), Default::default())))).unwrap();
        h.app.paste(Some(into.clone()));
        // The question, or the paste that started without it.
        h.until(|a| a.paste_ask.as_ref().is_some_and(|p| p.conflicts.is_some()) || !matches!(a.files_undo.last, crate::file_undo::Last::Nothing), "the check of the paste answered");
        assert_eq!(std::fs::read(dir.join("b/a.png")).unwrap(), b"there before", "b/a.png replaced without a question");
        let asked = h.app.paste_ask.as_ref().and_then(|p| p.conflicts.clone());
        assert_eq!(asked, Some(vec![(format!("{}a.png", h.app.dir), "a.png".to_string())]), "the name taken in b/ not asked about");
        let size = h.app.paste_ask.as_ref().and_then(|p| p.files.get("a.png")?.size);
        assert_eq!(size, Some(b"there before".len() as u64), "b/a.png as the question found it (INCSOSDOM)");
        assert!(h.app.transfer.is_none(), "the paste started");
    }

    /// Audit 30/12 N50.3: files cut while the names of a paste are still looked for: the paste asked goes on
    /// with its own, and those cut since stay where they are, waiting for a paste.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_paste_takes_what_was_copied_when_asked() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("file_dialogs::tests::a_paste_takes_what_was_copied_when_asked") {
            return;
        }
        let dir = folder("paste-then-cut", &["a.png", "c.png"]);
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let mut h = Harness::new(&dir);
        let of = |h: &Harness, name: &str| h.app.files().iter().find(|f| f.path.ends_with(name)).unwrap().path.clone();
        let (a, c, ctx, into) = (of(&h, "a.png"), of(&h, "c.png"), h.ctx.clone(), format!("{}b/", h.app.dir));
        h.app.clip(&ctx, Some(a.clone()), false);
        h.app.paste(Some(into.clone()));
        h.app.clip(&ctx, Some(c.clone()), true);
        h.until(|a| a.paste_ask.is_none() && a.transfer.is_none(), "the paste ended");
        assert!(dir.join("b/a.png").is_file() && dir.join("c.png").is_file() && !dir.join("b/c.png").exists(), "the files cut since were moved");
        assert_eq!(h.app.clip.as_ref().map(|c| (c.paths.clone(), c.cut)), Some((vec![c], true)), "what was cut since no longer waits");
        // One paste per copy, as before.
        h.app.clip(&ctx, Some(a), false);
        h.app.paste(Some(into));
        h.until(|a| a.paste_ask.as_ref().is_none_or(|p| p.conflicts.is_some()), "the names looked for");
        h.app.paste_ask.as_mut().expect("a.png is in b/ already").conflicts = Some(Vec::new());
        h.until(|a| a.paste_ask.is_none() && a.transfer.is_none(), "the second paste ended");
        assert!(h.app.clip.is_none(), "the copy pasted still waits");
    }

    /// Audit 27/11 F.2, the belt: a paste that starts with no answer for a name taken in the
    /// destination (taken after the check, or a check that saw no name) keeps both, as Keep both
    /// highlighted in the question; it replaced it without a question.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_name_taken_without_an_answer_keeps_both() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("file_dialogs::tests::a_name_taken_without_an_answer_keeps_both") {
            return;
        }
        let dir = folder("paste-no-answer", &["a.png"]);
        std::fs::create_dir_all(dir.join("b")).unwrap();
        std::fs::write(dir.join("b/a.png"), b"there before").unwrap();
        let mut h = Harness::new(&dir);
        let a = h.app.files().iter().find(|f| f.path.ends_with("a.png")).unwrap().path.clone();
        let ctx = h.ctx.clone();
        h.app.clip(&ctx, Some(a), false);
        h.app.paste_ask = Some(crate::PasteAsk { dir: format!("{}b/", h.app.dir), conflicts: Some(Vec::new()), files: Default::default(), choices: Default::default(), all: false, what: None, dropped: false });
        h.frame(Vec::new());
        h.until(|app| app.transfer.is_none(), "the paste ended");
        assert_eq!(std::fs::read(dir.join("b/a.png")).unwrap(), b"there before", "b/a.png replaced without an answer");
        assert!(dir.join("b/a (2).png").is_file(), "the copy not beside it: {:?}", std::fs::read_dir(dir.join("b")).unwrap().flatten().map(|e| e.file_name()).collect::<Vec<_>>());
    }

    /// TELRIC, in the app: a photo copied or cut on a phone, the phone unplugged and plugged in again,
    /// and opened again in another folder. Ctrl+V there pastes with the grid's session, not with the
    /// dead one of the copy: the photo arrives whole, and only a move takes the original away.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_paste_after_the_phone_came_back() {
        use crate::audit_family_1::{Harness, own_folder};
        use crate::mtp::unplugged::Plugged;
        use crate::source::Store;
        if own_folder("file_dialogs::tests::a_paste_after_the_phone_came_back") {
            return;
        }
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let png = |w: u32| {
            let mut png = Vec::new();
            image::DynamicImage::new_rgb8(w, 6).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
            png
        };
        for cut in [false, true] {
            let phone = Plugged::new(if cut { "app-cut" } else { "app-copy" }, &[("DCIM/a.png", png(8)), ("Arrivo/there.png", png(9))]);
            let mut h = Harness::open(&format!("{}{}", phone.base(), phone.path("DCIM/")));
            let (ctx, a) = (h.ctx.clone(), h.app.files()[0].path.clone());
            h.app.clip(&ctx, Some(a), cut);
            let old = h.app.clip.as_ref().unwrap().op.clone();
            phone.lost_in(&mut h);
            phone.back_in(&mut h, &old);
            h.app.open_source(&ctx, &format!("{}{}", phone.base(), phone.path("Arrivo/")));
            h.until(|a| a.base.starts_with("mtp://") && !a.files().is_empty(), "the phone opened again");
            h.app.paste(None);
            let grid = h.app.loader.as_ref().unwrap().store();
            assert!(matches!((&h.app.clip.as_ref().unwrap().op, &grid), (Store::Mtp(a), Store::Mtp(b)) if std::sync::Arc::ptr_eq(a, b)), "cut {cut}: not the session of the grid");
            h.until(|a| a.paste_ask.is_none() && a.transfer.is_none(), "the paste ended");
            assert!(h.app.error.is_none() && h.app.notice.is_none(), "cut {cut}: {:?}", h.app.error);
            assert_eq!(phone.names("Arrivo"), ["a.png", "there.png"], "cut {cut}");
            assert!(std::fs::read(phone.file("Arrivo/a.png")).unwrap() == png(8), "cut {cut}: not whole");
            assert_eq!(phone.names("DCIM"), if cut { vec![] } else { vec!["a.png"] });
        }
    }

    /// The phone back and held by another program, by KDE, or not opened directly: the paste says to open
    /// it and try again, not the F5 or the button of the grid (D433). Nothing moves.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_paste_from_a_phone_held_by_another_program() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        use crate::mtp::unplugged::{HELD, Plugged, said_out_of_the_grid};
        if own_folder("file_dialogs::tests::a_paste_from_a_phone_held_by_another_program") {
            return;
        }
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let phone = Plugged::new("app-held", &[("DCIM/a.png", b"made up".to_vec())]);
        let mut h = Harness::open(&format!("{}{}", phone.base(), phone.path("DCIM/")));
        let (ctx, a) = (h.ctx.clone(), h.app.files()[0].path.clone());
        h.app.clip(&ctx, Some(a), true);
        let clip = h.app.clip.clone();
        phone.lost_in(&mut h);
        phone.back_in(&mut h, &clip.as_ref().unwrap().op);
        let to = folder("paste-held", &["there.png"]);
        h.app.open_source(&ctx, &to.to_string_lossy());
        h.until(|a| a.files().iter().any(|f| f.path.ends_with("there.png")), "the folder of this computer open");
        for id in HELD {
            phone.shut(id);
            (h.app.clip, h.app.error) = (clip.clone(), None);
            h.app.paste(None);
            h.until(|a| a.paste_ask.is_none() && a.transfer.is_none(), "the paste ended");
            let said = [h.app.error.take(), h.app.notice.take().map(|n| n.text)].into_iter().flatten().collect::<String>();
            said_out_of_the_grid(&h.app.i18n, id, &crate::save_dialogs::plain(&said));
            assert_eq!((phone.names("DCIM"), std::fs::read_dir(&to).unwrap().count()), (vec!["a.png".to_string()], 1), "{id}");
        }
    }
}
