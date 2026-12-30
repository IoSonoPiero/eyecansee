//! Find duplicates: the window that asks where and shows the search, then a page of its own with
//! the groups of identical images, where the copies to delete are chosen (`duplicates`).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use eframe::egui::{self, ColorImage, Key};

use crate::duplicates::{Group, Keep, Order, Progress};
use crate::mipmap::{self, Picture};
use crate::navigation::as_text;
use crate::{App, BOLD, browser, icons, source, theme};
use crate::confirm::FollowList;
use crate::confirm::FollowArea;

/// Side of the thumbnail of each group.
const THUMB: f32 = 96.0;

/// How many thumbnails are kept: a page of them is some dozens, each some hundred KB.
const KEPT: usize = 500;

/// How long after its end a check still says how the files are: the page reads it at its next frame.
const FRESH: Duration = Duration::from_secs(5);

/// Over `KEPT` thumbnails, those not `drawn` in this frame go: asked again, they come from the cache on disk.
fn trim<T>(thumbs: &mut HashMap<String, T>, drawn: &HashSet<String>) {
    if thumbs.len() > KEPT {
        thumbs.retain(|path, _| drawn.contains(path));
    }
}

/// Thumbnails arrived from the background, to turn into textures.
type Incoming = Arc<Mutex<Vec<(String, Result<ColorImage, String>)>>>;

/// Which files changed since the search, once their folders are read again (`duplicates::changed`), and when that ended.
type Changed = Arc<Mutex<Option<(SystemTime, Result<HashSet<String>, source::Error>)>>>;

/// The copies marked when Delete was pressed, or confirmed, while the folders of their groups are read again.
struct Check {
    marked: HashSet<String>,
    changed: Changed,
    /// What the Yes said to delete, and how; `None` before the question.
    confirmed: Option<Vec<(String, source::Deletion)>>,
}

/// The open search: asked (`progress` and `groups` empty), running, or its result.
pub struct Window {
    dir: String,
    sub: bool,
    progress: Option<Arc<Progress>>,
    groups: Option<Vec<Group>>,
    order: Order,
    /// Copy with the keyboard focus: group, copy.
    row: (usize, usize),
    /// The focused copy moved from the keyboard: scrolled into view.
    scroll: bool,
    /// One per group, by the path of its first copy; `None` while it comes.
    thumbs: HashMap<String, Option<Result<Picture, String>>>,
    /// The groups drawn in this frame, by the same path (`trim`).
    drawn: HashSet<String>,
    incoming: Incoming,
    check: Option<Check>,
    /// The copies the question on the page is about (`dup_confirmed`).
    asked: Vec<String>,
    /// How many groups the last Delete left as they were (`dup_checked`).
    left: usize,
    /// The last frame that drew the page.
    shown: u64,
}

impl Window {
    /// "Also in subfolders" is ticked (tests).
    #[cfg(test)]
    pub(crate) fn sub(&self) -> bool {
        self.sub
    }

    /// The search under way, and it never ends (tests).
    #[cfg(test)]
    pub(crate) fn search_forever(&mut self) {
        self.progress = Some(Arc::default());
    }

    /// The search ended with no copies, the folders `left_out` not searched and the files
    /// `untold` not given (tests).
    #[cfg(test)]
    pub(crate) fn ended_without(&mut self, left_out: &[&str], untold: &[&str]) {
        let p = Progress::default();
        *p.left_out.lock().unwrap() = left_out.iter().map(|d| d.to_string()).collect();
        *p.untold.lock().unwrap() = untold.iter().map(|f| f.to_string()).collect();
        (self.progress, self.groups) = (Some(Arc::new(p)), Some(Vec::new()));
    }

    /// The ticks of every group, the copies to delete (tests).
    #[cfg(test)]
    pub(crate) fn ticks(&self) -> Vec<Vec<bool>> {
        self.groups.iter().flatten().map(|g| g.delete.clone()).collect()
    }

    /// The results page is shown (the window covers the whole interface).
    pub fn page(&self) -> bool {
        self.groups.is_some()
    }

    /// The search under way, if any, stops: the window closes, or stays (the ✕ during it, `quit_jobs`).
    pub fn cancel(&self) {
        if let Some(p) = &self.progress {
            p.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The search was cancelled (tests).
    #[cfg(test)]
    pub(crate) fn cancelled(&self) -> bool {
        self.progress.as_ref().is_some_and(|p| p.cancel.load(Ordering::Relaxed))
    }

    /// Still asking or searching: a modal, answered by Enter and Esc.
    pub fn asking(&self) -> bool {
        self.groups.is_none()
    }

    /// The search under way: started, no result yet.
    pub fn searching(&self) -> bool {
        self.progress.as_ref().is_some_and(|p| p.result.lock().unwrap().is_none()) && self.groups.is_none()
    }
}

impl App {
    /// The results page covers the window, except while one of its images is in the viewer.
    pub(crate) fn dup_page_shown(&self) -> bool {
        self.viewing.is_none() && self.duplicates.as_ref().is_some_and(Window::page)
    }

    /// Find duplicates in a folder (`None` = the one open).
    pub(crate) fn open_duplicates(&mut self, dir: Option<String>) {
        let dir = dir.filter(|d| d.ends_with('/') || d.is_empty()).unwrap_or_else(|| self.dir.clone());
        self.duplicates = Some(Window {
            dir,
            sub: true,
            progress: None,
            groups: None,
            order: Order::default(),
            row: (0, 0),
            scroll: false,
            thumbs: HashMap::new(),
            drawn: HashSet::new(),
            incoming: Arc::default(),
            check: None,
            asked: Vec::new(),
            left: 0,
            shown: 0,
        });
    }

    fn start_duplicates(&self, w: &mut Window, ctx: &egui::Context) {
        let Some(loader) = &self.loader else { return };
        let p = Arc::new(Progress::default());
        w.progress = Some(p.clone());
        let (op, dir, sub, ctx) = (loader.store(), w.dir.clone(), w.sub, ctx.clone());
        log!("duplicates in {dir:?}, subfolders {sub}");
        self.rt.spawn(async move {
            let r = crate::duplicates::find(&op, &dir, sub, &p).await;
            *p.result.lock().unwrap() = Some(r);
            ctx.request_repaint();
        });
    }

    /// Before the results: where to look, then how the search is going. Enter starts, Esc cancels.
    pub(crate) fn duplicates_window(&mut self, ctx: &egui::Context) {
        if !self.duplicates.as_ref().is_some_and(Window::asking) {
            return;
        }
        let Some(mut w) = self.duplicates.take() else { return };
        // The question, or the search under way: the answer goes to the one shown.
        let id = if w.progress.is_some() { "dup-progress" } else { "dup-ask" };
        let answer = crate::confirm::answer(ctx, &mut self.key_answer, id);
        let mut open = true;
        if let Some(p) = w.progress.clone() {
            if let Some(r) = p.result.lock().unwrap().take() {
                match r {
                    Ok(groups) => {
                        log!("duplicates: {} groups", groups.len());
                        w.groups = Some(groups);
                    }
                    Err((id, detail)) => {
                        self.say_failed(&[self.display(&w.dir)], self.i18n.error(id, &detail));
                        open = false;
                    }
                }
            } else {
                open = self.searching(ctx, &p) && answer != Some(false);
                if !open {
                    p.cancel.store(true, Ordering::Relaxed);
                }
            }
        } else {
            match self.where_to_look(ctx, &mut w).or(answer) {
                Some(true) => self.start_duplicates(&mut w, ctx),
                Some(false) => open = false,
                None => {}
            }
        }
        if open {
            self.duplicates = Some(w);
        }
    }

    /// The folder and "Also in subfolders"; `Some(true)` Search, `Some(false)` Cancel.
    fn where_to_look(&self, ctx: &egui::Context, w: &mut Window) -> Option<bool> {
        let t = |id| self.i18n.t(id);
        let mut answer = None;
        let folder = crate::save_dialogs::md(&as_text(&self.display(&w.dir)));
        let text = self.i18n.t_args("dup-ask", &[("folder", &folder)]);
        let phone = self.base.starts_with("mtp://") || source::in_gvfs(&self.base, &w.dir);
        // As the windows that ask (FD): a plain question.
        crate::ask_look::modal(ctx, "dup-ask", |ui| {
            crate::ask_look::top(ui, Some(crate::ask_look::Sign::Question), &t("dup-ask-title"), &text, true, &mut |ui| {
                ui.add_space(6.0);
                // Tab reaches it with the buttons (#311).
                crate::confirm::join("dup-ask", &ui.checkbox(&mut w.sub, t("dup-sub")));
                if phone {
                    ui.add_space(4.0);
                    ui.label(t("dup-phone"));
                }
            });
            // Search highlighted: it only reads, and Cancel stops it (#311).
            if let Some(i) = crate::ask_look::buttons(ui, "dup-ask", &[(t("dup-search"), true), (t("delete-no"), true)], 0, &[]) {
                answer = Some(i == 0);
            }
        });
        answer
    }

    /// The search under way: bar and counts; `false` once cancelled.
    fn searching(&self, ctx: &egui::Context, p: &Progress) -> bool {
        let (found, examined, read) = (p.found.load(Ordering::Relaxed), p.examined.load(Ordering::Relaxed), p.read.load(Ordering::Relaxed));
        let mut open = true;
        let (n, m, size) = (examined.to_string(), found.to_string(), self.human_size(read));
        // As the windows that ask (FD), without a sign: it only shows how far it is.
        crate::ask_look::modal(ctx, "dup-progress", |ui| {
            crate::ask_look::top(ui, None, &self.i18n.t("dup-ask-title"), "", false, &mut |ui| {
                ui.label(self.i18n.t("dup-searching"));
                ui.add_space(6.0);
                ui.add(egui::ProgressBar::new(examined as f32 / found.max(1) as f32).show_percentage());
                ui.label(self.i18n.t_args("dup-progress", &[("n", &n), ("m", &m), ("size", &size)]));
            });
            // Cancel highlighted: Enter and Space press it (#311).
            if crate::ask_look::buttons(ui, "dup-progress", &[(self.i18n.t("delete-no"), true)], 0, &[]).is_some() {
                open = false;
            }
        });
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        open
    }

    /// A copy deleted (from the page or anywhere else): out of its group.
    pub(crate) fn dup_deleted(&mut self, path: &str) {
        let Some(groups) = self.duplicates.as_mut().and_then(|w| w.groups.as_mut()) else { return };
        groups.retain_mut(|g| g.remove(path));
        let w = self.duplicates.as_mut().unwrap();
        w.row = clamp(w.groups.as_deref().unwrap_or_default(), w.row);
    }

    /// An image in the viewer: its folder opens behind the page, which comes back with Esc.
    pub(crate) fn dup_view(&mut self, path: String) {
        self.set_dir(source::parent(&path));
        let there = self.whole_listing().is_some_and(|l| l.files.iter().any(|f| f.path == path));
        self.names.asked = Some(path.clone());
        self.start = Some(path);
        // Otherwise once the folder is read (again: View > Show left it out).
        if there {
            self.start_found();
        }
    }

    /// The results, in place of the whole interface like "Save in another format".
    pub(crate) fn dup_page(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let Some(mut w) = self.duplicates.take() else { return };
        for (path, image) in w.incoming.lock().unwrap().drain(..) {
            let tex = image.map(|i| Picture::now(&ctx, &format!("dup-{path}"), i, mipmap::SMALLEST_THUMB));
            w.thumbs.insert(path, Some(tex));
        }
        let (mut close, mut delete) = (dup_keys(&ctx, &mut w), false);
        egui::Panel::top("dup-head").show(ui, |ui| close |= !self.dup_header(ui, &mut w));
        let foot = egui::Panel::bottom("dup-foot").show(ui, |ui| {
            let (c, d, keys) = self.dup_footer(ui, &w);
            (close, delete) = (close | c, delete | d);
            keys
        });
        // The keys of the page, as in the viewer and the grid (issue #150).
        if foot.inner.clicked() {
            self.keys_open = !self.keys_open;
        }
        if self.keys_open || foot.inner.hovered() {
            self.keys_window(&ctx, crate::keys_list::DUP_LISTS, foot.response.rect.top());
        }
        let mut view = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(ui.style()).fill(theme::canvas(ui.visuals())))
            .show(ui, |ui| view = self.dup_groups(ui, &mut w));
        trim(&mut w.thumbs, &std::mem::take(&mut w.drawn));
        if delete {
            self.dup_check(&mut w, &ctx, None);
        }
        // Back from the viewer, or the window not drawn for a while after the check ended (minimised): it is of files that may
        // have changed since (E.57, E.62). From its end, however long it took. A clock set back: done again too.
        let now = ctx.cumulative_frame_nr();
        let away = now > std::mem::replace(&mut w.shown, now) + 1;
        let ended = w.check.as_ref().and_then(|c| c.changed.lock().unwrap().as_ref().map(|(ended, _)| *ended));
        if (away || ended.is_some_and(|t| t.elapsed().map_or(true, |age| age > FRESH)))
            && let Some(confirmed) = w.check.take_if(|c| c.confirmed.is_some()).and_then(|c| c.confirmed)
        {
            self.dup_check(&mut w, &ctx, Some(confirmed));
        }
        self.dup_checked(&mut w);
        if close {
            self.dup_closed(w);
            self.dup_closed_note(&ctx);
        } else {
            self.duplicates = Some(w);
        }
        if let Some(path) = view {
            self.dup_view(path);
        }
    }

    /// `w` closed, by the user or because another place opens. Nothing is deleted without the check: during that of a Yes,
    /// the status bar says it (R04.2, D596, E.58).
    pub(crate) fn dup_closed(&mut self, w: Window) {
        w.cancel();
        if w.check.is_some_and(|c| c.confirmed.is_some()) {
            log!("duplicates: closed during the check, nothing deleted");
            self.status.status_note = Some(self.i18n.t("dup-closed-checking"));
        }
    }

    /// Whether the bar says so: for a while from now.
    pub(crate) fn dup_closed_note(&mut self, ctx: &egui::Context) -> bool {
        let said = self.status.status_note.as_ref() == Some(&self.i18n.t("dup-closed-checking"));
        if said {
            self.status.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
        }
        said
    }

    /// Before the question, and again at its Yes (`confirmed`): whether the files of the groups with copies marked
    /// are still as the search found them.
    fn dup_check(&self, w: &mut Window, ctx: &egui::Context, confirmed: Option<Vec<(String, source::Deletion)>>) {
        let Some(loader) = &self.loader else { return };
        let groups = || w.groups.iter().flatten().filter(|g| g.delete.contains(&true));
        let files: Vec<source::File> = groups().flat_map(|g| g.files.clone()).collect();
        let marked = groups().flat_map(Group::marked).map(|f| f.path.clone()).collect();
        let (op, changed, ctx) = (loader.store(), Changed::default(), ctx.clone());
        w.check = Some(Check { marked, changed: changed.clone(), confirmed });
        #[cfg(test)]
        let gate = crate::opening::door();
        self.rt.spawn(async move {
            #[cfg(test)]
            if let Some(door) = gate {
                let _ = tokio::task::spawn_blocking(move || crate::opening::wait_at(&door)).await;
            }
            let r = crate::duplicates::changed(&op, &files).await;
            *changed.lock().unwrap() = Some((SystemTime::now(), r));
            ctx.request_repaint();
        });
    }

    /// The deletion of `items` confirmed: `true` when it is the one asked by the page, whose files are looked at
    /// again first (`dup_checked` deletes them): the question can stay open for long.
    pub(crate) fn dup_confirmed(&mut self, ctx: &egui::Context, items: &[(String, source::Deletion)]) -> bool {
        if !self.dup_page_shown() {
            return false;
        }
        let Some(mut w) = self.duplicates.take_if(|w| w.asked.iter().eq(items.iter().map(|(p, _)| p))) else { return false };
        self.dup_check(&mut w, ctx, Some(items.to_vec()));
        self.duplicates = Some(w);
        true
    }

    /// Its answer: the copies marked then, and still, are asked about, or deleted if they were; a group with a file
    /// changed or gone is left as it is, with no copy marked: the one that stays may no longer be the same.
    fn dup_checked(&mut self, w: &mut Window) {
        let Some((_, r)) = w.check.as_ref().and_then(|c| c.changed.lock().unwrap().take()) else { return };
        let Some(Check { marked, confirmed, .. }) = w.check.take() else { return };
        let changed = match r {
            Ok(changed) => changed,
            Err((id, detail)) => return self.say_failed(&[self.display(&w.dir)], self.i18n.error(id, &detail)),
        };
        if confirmed.is_none() {
            w.left = 0;
        }
        for g in w.groups.iter_mut().flatten().filter(|g| g.files.iter().any(|f| changed.contains(&f.path))) {
            g.keep(Keep::All);
            w.left += 1;
        }
        if !changed.is_empty() {
            log!("duplicates: {} groups left as they are, changed since the search: {changed:?}", w.left);
        }
        let files: Vec<&source::File> = w.groups.iter().flatten().flat_map(Group::marked).filter(|f| marked.contains(&f.path)).collect();
        if let Some(mut items) = confirmed {
            let still: HashSet<&str> = files.iter().map(|f| f.path.as_str()).collect();
            items.retain(|(p, _)| still.contains(p.as_str()));
            if !items.is_empty() {
                self.start_delete_each(items);
            }
        } else if !files.is_empty() && self.deleting.left == 0 {
            // With another deletion begun meanwhile nothing is asked: Delete can be pressed again after it.
            let size = files.iter().map(|f| f.size).sum();
            self.ask_delete_paths(files.iter().map(|f| f.path.clone()).collect(), false, Some(size));
            w.asked = self.delete_restore.delete_confirm.as_ref().map(|a| a.paths.clone()).unwrap_or_default();
        }
    }

    /// Title, order and the buttons that mark every group at once; `false` once closed.
    fn dup_header(&self, ui: &mut egui::Ui, w: &mut Window) -> bool {
        let t = |id| self.i18n.t(id);
        let open = !crate::theme::page_title(ui, &self.i18n.t_args("dup-title", &[("folder", &as_text(&self.display(&w.dir)))]));
        // On FTP: the folders not searched (FTPDUP) and the files not given as copies (FTPFC), said
        // also when nothing was found.
        // The first names alone, drawn from the lists themselves: a copy of all was made at every
        // frame (audit 30/12 N04.7). Where nothing is told, they are all the subfolders.
        let lists = w.progress.as_ref().map_or([None, None], |p| [Some(("dup-left-out", &p.left_out)), Some(("dup-untold", &p.untold))]);
        for (id, list) in lists.into_iter().flatten() {
            let (n, names) = {
                let paths = list.lock().unwrap();
                (paths.len(), paths[..paths.len().min(crate::notice_list::LISTED)].join("\n"))
            };
            if n > 0 {
                let text = self.i18n.t_args(id, &[("n", &n.to_string())]);
                ui.colored_label(ui.visuals().warn_fg_color, text).on_hover_text(names);
            }
        }
        if w.left > 0 {
            ui.colored_label(ui.visuals().warn_fg_color, self.i18n.t_args("dup-changed", &[("n", &w.left.to_string())]));
        }
        let Some(groups) = &mut w.groups else { return open };
        if groups.is_empty() {
            return open;
        }
        ui.horizontal(|ui| {
            let label = ui.label(t("dup-order"));
            let before = w.order;
            egui::ComboBox::from_id_salt("dup-order")
                .selected_text(t(order_label(w.order)))
                .show_list(ui, |ui| {
                    for o in [Order::Date, Order::Name, Order::Path] {
                        crate::confirm::choice(ui, &mut w.order, o, t(order_label(o)));
                    }
                })
                .response
                .labelled_by(label.id);
            if w.order != before {
                groups.iter_mut().for_each(|g| g.sort(w.order));
            }
            ui.separator();
            for (keep, id) in [(Keep::First, "dup-keep-first"), (Keep::Last, "dup-keep-last"), (Keep::All, "dup-keep-all")] {
                if ui.button(t(id)).clicked() {
                    groups.iter_mut().for_each(|g| g.keep(keep));
                }
            }
        });
        ui.add_space(2.0);
        open
    }

    /// What deleting will do, Close and Delete: (close, delete) clicked.
    /// Close and Delete asked, and the Keys button.
    fn dup_footer(&self, ui: &mut egui::Ui, w: &Window) -> (bool, bool, egui::Response) {
        let groups = w.groups.as_deref().unwrap_or_default();
        let marked = groups.iter().flat_map(|g| g.files.iter().zip(&g.delete)).filter(|(_, d)| **d);
        let (n, size) = marked.fold((0, 0), |(n, s), (f, _)| (n + 1, s + f.size));
        let (mut close, mut delete) = (false, false);
        ui.add_space(4.0);
        let keys = ui.horizontal(|ui| {
            // A place that is slow to answer left the page as if Delete, or the Yes, had done nothing (R03.4, D596).
            if w.check.is_some() {
                ui.label(self.i18n.t("dup-checking"));
            } else if !groups.is_empty() {
                let args = [("groups", groups.len().to_string()), ("n", n.to_string()), ("size", self.human_size(size))];
                ui.label(self.i18n.t_args("dup-summary", &args.each_ref().map(|(k, v)| (*k, v.as_str()))));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = egui::RichText::new(self.i18n.t("dup-delete")).family(egui::FontFamily::Name(BOLD.into()));
                delete = ui.add_enabled(n > 0 && self.deleting.left == 0 && w.check.is_none(), egui::Button::new(label)).clicked();
                close = ui.button(self.i18n.t("notice-close")).on_hover_text("Esc").clicked();
                ui.button(self.i18n.t("keys-button"))
            })
            .inner
        })
        .inner;
        ui.add_space(2.0);
        (close, delete, keys)
    }

    /// Every group in a frame of its own; the image clicked to open in the viewer.
    fn dup_groups(&self, ui: &mut egui::Ui, w: &mut Window) -> Option<String> {
        let groups = w.groups.take().unwrap_or_default();
        let mut view = None;
        if groups.is_empty() {
            ui.centered_and_justified(|ui| ui.label(self.i18n.t("dup-none")));
        }
        let mut groups = groups;
        // ponytail: every group laid out at every frame; show_rows-style virtualising if thousands make it slow
        egui::ScrollArea::vertical().auto_shrink(false).show_follow(ui, |ui| {
            for (gi, g) in groups.iter_mut().enumerate() {
                if let Some(path) = self.dup_group(ui, w, gi, g) {
                    view = Some(path);
                }
                ui.add_space(8.0);
            }
        });
        w.groups = Some(groups);
        w.scroll = false;
        view
    }

    fn dup_group(&self, ui: &mut egui::Ui, w: &mut Window, gi: usize, g: &mut Group) -> Option<String> {
        let (fill, stroke) = theme::tile(ui.visuals());
        let mut view = None;
        egui::Frame::new().fill(fill).stroke(egui::Stroke::new(1.0, stroke)).corner_radius(6).inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                if self.dup_thumb(ui, w, &g.files[0]) {
                    view = Some(g.files[0].path.clone());
                }
                ui.vertical(|ui| {
                    let (n, size) = (g.files.len().to_string(), self.human_size(g.files[0].size));
                    let title = self.i18n.t_args("dup-group", &[("n", &n), ("size", &size)]);
                    ui.label(egui::RichText::new(title).family(egui::FontFamily::Name(BOLD.into())));
                    ui.add_space(2.0);
                    for i in 0..g.files.len() {
                        self.dup_copy(ui, w, g, (gi, i));
                    }
                });
            });
        });
        view
    }

    /// The group's thumbnail, asked for the first time it is on screen; `true` when clicked.
    fn dup_thumb(&self, ui: &mut egui::Ui, w: &mut Window, file: &source::File) -> bool {
        let (rect, response) = ui.allocate_exact_size(egui::vec2(THUMB, THUMB), egui::Sense::click());
        if ui.is_rect_visible(rect) {
            w.drawn.insert(file.path.clone());
        }
        if ui.is_rect_visible(rect)
            && !w.thumbs.contains_key(&file.path)
            && let Some(loader) = &self.loader
        {
            w.thumbs.insert(file.path.clone(), None);
            let (op, base, file, incoming, ctx) = (loader.store(), self.base.clone(), file.clone(), w.incoming.clone(), ui.ctx().clone());
            self.rt.spawn(async move {
                let image = crate::thumb_queue::thumbnail(&op, &base, file.clone()).await;
                incoming.lock().unwrap().push((file.path, image));
                ctx.request_repaint();
            });
        }
        match w.thumbs.get(&file.path) {
            Some(Some(Ok(tex))) => {
                let fit = egui::Rect::from_center_size(rect.center(), tex.resolution_vec2() * (THUMB / tex.resolution_vec2().max_elem()));
                // Smaller than its pixels: from the halved copy of its size (`mipmap`).
                let id = tex.id_at(fit.width() * ui.ctx().pixels_per_point() / tex.resolution_vec2().x);
                egui::Image::new(egui::load::SizedTexture::new(id, fit.size())).paint_at(ui, fit);
            }
            Some(Some(Err(e))) => {
                ui.painter().rect_stroke(rect, 4.0, egui::Stroke::new(1.0, theme::tile(ui.visuals()).1), egui::StrokeKind::Inside);
                return response.on_hover_text(self.i18n.told(e)).clicked();
            }
            _ => {
                egui::Spinner::new().paint_at(ui, rect.shrink(THUMB / 3.0));
            }
        }
        response.on_hover_text(self.i18n.t("dup-view")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    /// One copy: the box that marks it (the text too), whether it stays, date and path. The copy to delete is
    /// faded and struck through, the one that stays at full strength with "Stays".
    fn dup_copy(&self, ui: &mut egui::Ui, w: &mut Window, g: &mut Group, at: (usize, usize)) {
        let i = at.1;
        let focused = w.row == at;
        let fill = if focused { browser::selection_fill(ui, true) } else { egui::Color32::TRANSPARENT };
        let row = egui::Frame::new().fill(fill).corner_radius(4).inner_margin(egui::Margin::symmetric(4, 1)).show(ui, |ui| {
            ui.horizontal(|ui| {
                let mut marked = g.delete[i];
                let r = ui.add_enabled(g.can_toggle(i), egui::Checkbox::without_text(&mut marked));
                if r.on_hover_text(self.i18n.t("dup-mark")).on_disabled_hover_text(self.i18n.t("dup-last-one")).changed() {
                    g.toggle(i);
                    w.row = at;
                }
                let file = &g.files[i];
                let date = self.file_date(&file.modified).unwrap_or_default();
                // Below the folder searched, which the title shows: the full path on hover. With
                // the separator of the system, as in the title ("\\" on Windows).
                let full = as_text(&self.display(&file.path)).into_owned();
                let text = format!("{date}    {}", full.strip_prefix(&*as_text(&self.display(&w.dir))).unwrap_or(&full));
                let text = if g.delete[i] {
                    ui.add(icons::image(ui.ctx(), icons::Icon::Trash, 16.0));
                    egui::RichText::new(text).weak().strikethrough()
                } else {
                    ui.label(egui::RichText::new(self.i18n.t("dup-stays")).color(theme::accent(ui.visuals())).family(egui::FontFamily::Name(BOLD.into())));
                    egui::RichText::new(text)
                };
                // The text too marks and unmarks, like the box: a small target is easy to miss.
                let label = ui.add(egui::Label::new(text).sense(egui::Sense::click())).on_hover_text(&full);
                if label.clicked() {
                    g.toggle(i);
                    w.row = at;
                }
            });
        });
        if focused && w.scroll {
            row.response.scroll_to_me(None);
        }
    }
}

fn order_label(o: Order) -> &'static str {
    match o {
        Order::Date => "dup-by-date",
        Order::Name => "dup-by-name",
        Order::Path => "dup-by-path",
    }
}

/// The focus on a copy that exists (after deletions).
fn clamp(groups: &[Group], (g, i): (usize, usize)) -> (usize, usize) {
    match groups.get(g) {
        Some(group) => (g, i.min(group.files.len() - 1)),
        None if groups.is_empty() => (0, 0),
        None => (groups.len() - 1, 0),
    }
}

/// Arrows move between the copies of every group, Space marks, Esc closes (`true`). Enter does
/// not delete: in a list it reads as "choose", only the button deletes.
fn dup_keys(ctx: &egui::Context, w: &mut Window) -> bool {
    if ctx.egui_wants_keyboard_input() {
        return false;
    }
    let (up, down, space, esc) = ctx.input(|i| {
        (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Space), i.key_pressed(Key::Escape))
    });
    let Some(groups) = w.groups.as_mut().filter(|g| !g.is_empty()) else { return esc };
    let (g, i) = clamp(groups, w.row);
    w.row = match () {
        _ if down && i + 1 < groups[g].files.len() => (g, i + 1),
        _ if down && g + 1 < groups.len() => (g + 1, 0),
        _ if up && i > 0 => (g, i - 1),
        _ if up && g > 0 => (g - 1, groups[g - 1].files.len() - 1),
        _ => (g, i),
    };
    w.scroll |= up || down;
    if space {
        groups[w.row.0].toggle(w.row.1);
    }
    esc
}

#[cfg(test)]
mod tests {
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// FTPDUP (23/12): the results say how many subfolders were not searched, also when no copies
    /// were found; nothing when all were. So the files not given as copies (FTPFC, 23/12).
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_results_say_what_was_not_searched() {
        if own_folder("dup_page::tests::the_results_say_what_was_not_searched") {
            return;
        }
        let mut h = Harness::new(&folder("dup-left-out", &["a.png"]));
        h.keep_painted = true;
        let two = &["made-up/a", "made-up/b"][..];
        for (left_out, untold) in [(two, &[][..]), (&[], two), (&[], &[])] {
            h.app.open_duplicates(None);
            h.app.duplicates.as_mut().unwrap().ended_without(left_out, untold);
            h.frame(Vec::new());
            h.frame(Vec::new());
            for (id, paths) in [("dup-left-out", left_out), ("dup-untold", untold)] {
                let line = h.app.i18n.t_args(id, &[("n", &paths.len().to_string())]);
                assert_eq!(h.visible(&line), !paths.is_empty(), "{paths:?}: {line:?}");
            }
        }
    }

    /// The results for `a1.png` to `c3.png`, three copies of each of three made-up contents.
    fn three_groups(name: &str) -> (std::path::PathBuf, Harness) {
        let dir = folder(name, &[]);
        for (group, data) in [("a", "one"), ("b", "three"), ("c", "fifteen")] {
            (1..=3).for_each(|n| std::fs::write(dir.join(format!("{group}{n}.png")), data).unwrap());
        }
        let mut h = Harness::new(&dir);
        h.keep_painted = true;
        // Never the trash of the computer.
        h.app.settings.local_permanent = true;
        h.app.open_duplicates(None);
        h.frame(Vec::new());
        h.key(eframe::egui::Key::Enter);
        h.until(|a| a.dup_page_shown(), "the results");
        assert_eq!(h.app.duplicates.as_ref().unwrap().ticks(), vec![vec![false, true, true]; 3]);
        (dir, h)
    }

    /// `file` written again by another program: as long as before, the date another.
    fn written_again(file: &std::path::Path) {
        let len = std::fs::metadata(file).unwrap().len();
        std::fs::write(file, "X".repeat(len as usize)).unwrap();
        crate::source::set_modified(file, std::time::SystemTime::now() + std::time::Duration::from_secs(60)).unwrap();
    }

    /// Delete pressed; the names in the question.
    fn asked(h: &mut Harness) -> Vec<String> {
        h.frame(Vec::new());
        let label = h.app.i18n.t("dup-delete");
        let at = h.painted.iter().find(|(t, _)| *t == label).expect("no Delete").1.center();
        h.click(at);
        h.until(|a| a.delete_restore.delete_confirm.is_some(), "the question of the copies that did not change");
        h.app.delete_restore.delete_confirm.as_ref().unwrap().paths.iter().map(|p| crate::source::name(p).to_string()).collect()
    }

    /// The page says that `n` groups were left as they are.
    #[track_caller]
    fn says_left(h: &mut Harness, n: &str) {
        h.frame(Vec::new());
        let said = h.app.i18n.t_args("dup-changed", &[("n", n)]);
        assert!(h.painted.iter().any(|(t, _)| *t == said), "not said: {:?}", h.painted.iter().map(|(t, _)| t).collect::<Vec<_>>());
    }

    /// Audit 30/12 N58.1: the page is of the moment of the search. A copy that stays written again since, or gone,
    /// was the reason to delete the others: that group is left as it is, with no copy marked, and the others
    /// go on to the question.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_group_changed_since_the_search_is_not_deleted() {
        if own_folder("dup_page::tests::a_group_changed_since_the_search_is_not_deleted") {
            return;
        }
        let (dir, mut h) = three_groups("dup-changed");
        written_again(&dir.join("a1.png"));
        std::fs::remove_file(dir.join("b1.png")).unwrap();
        assert_eq!(asked(&mut h), ["c2.png", "c3.png"]);
        assert_eq!(h.app.duplicates.as_ref().unwrap().ticks(), [[false; 3], [false; 3], [false, true, true]]);
        says_left(&mut h, "2");
    }

    /// N58.1, D554: so while the question is open, which can be for long: at the Yes the group changed meanwhile is left
    /// as it is, and the others are deleted.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_group_changed_while_it_is_asked_is_not_deleted() {
        if own_folder("dup_page::tests::a_group_changed_while_it_is_asked_is_not_deleted") {
            return;
        }
        let (dir, mut h) = three_groups("dup-asked");
        written_again(&dir.join("a1.png"));
        assert_eq!(asked(&mut h), ["b2.png", "b3.png", "c2.png", "c3.png"]);
        written_again(&dir.join("b1.png"));
        // Deleting for good opens on Cancel (#311): Tab to Delete, then Enter.
        h.key(eframe::egui::Key::Tab);
        h.key(eframe::egui::Key::Enter);
        h.until(|a| a.delete_restore.delete_confirm.is_none() && a.duplicates.as_ref().unwrap().ticks().len() < 3 && a.deleting.left == 0, "the group that did not change deleted");
        let left: Vec<_> = ["a2", "a3", "b2", "b3", "c1", "c2", "c3"].into_iter().filter(|n| dir.join(format!("{n}.png")).exists()).collect();
        assert_eq!(left, ["a2", "a3", "b2", "b3", "c1"]);
        assert_eq!(h.app.duplicates.as_ref().unwrap().ticks(), [[false; 3]; 2]);
        says_left(&mut h, "2");
    }

    /// R03.4, R04.2 (D596): while the files are looked at again, before the question and after its Yes, the page says it; it can be
    /// closed all the same, and then nothing is deleted, which the bar says.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_check_is_said_and_closing_during_it_deletes_nothing() {
        use eframe::egui::Key;
        if own_folder("dup_page::tests::the_check_is_said_and_closing_during_it_deletes_nothing") {
            return;
        }
        let (dir, mut h) = three_groups("dup-checking");
        let checking = h.app.i18n.t("dup-checking");
        h.frame(Vec::new());
        assert!(!h.visible(&checking), "said with nothing to check");
        // A place that does not answer.
        let held = crate::opening::hold_openings();
        let label = h.app.i18n.t("dup-delete");
        let at = h.painted.iter().find(|(t, _)| *t == label).expect("no Delete").1.center();
        h.click(at);
        h.frame(Vec::new());
        assert!(h.visible(&checking), "Delete pressed, and nothing said");
        drop(held);
        h.until(|a| a.delete_restore.delete_confirm.is_some(), "the question");
        let held = crate::opening::hold_openings();
        // Deleting for good opens on Cancel (#311): Tab to Delete, then Enter.
        h.key(Key::Tab);
        h.key(Key::Enter);
        h.frame(Vec::new());
        assert!(h.app.delete_restore.delete_confirm.is_none() && h.visible(&checking), "Yes said, and nothing after it");
        let check = h.app.duplicates.as_ref().unwrap().check.as_ref().unwrap().changed.clone();
        h.key(Key::Escape);
        assert!(h.app.duplicates.is_none(), "Esc did not close the page");
        assert_eq!(h.app.status.status_note, Some(h.app.i18n.t("dup-closed-checking")));
        drop(held);
        crate::test_wait::Wait::new().until("the check done", || check.lock().unwrap().is_some());
        h.frame(Vec::new());
        assert_eq!(h.app.deleting.left, 0);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 9, "deleted with the page closed");
    }

    /// The question of `three_groups` said Yes, its check held until what is returned is dropped.
    fn said_yes(h: &mut Harness) -> crate::opening::HeldOpenings {
        asked(h);
        let held = crate::opening::hold_openings();
        // Deleting for good opens on Cancel (#311): Tab to Delete, then Enter.
        h.key(eframe::egui::Key::Tab);
        h.key(eframe::egui::Key::Enter);
        assert!(h.app.duplicates.as_ref().unwrap().check.is_some(), "deleted without looking");
        held
    }

    /// E.57: an image opened from the page during the check, which ends meanwhile. Back on the page the files are looked at once
    /// more: they may have changed while the viewer was open, and that check was of before.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_check_done_behind_the_viewer_is_done_again() {
        if own_folder("dup_page::tests::a_check_done_behind_the_viewer_is_done_again") {
            return;
        }
        let (dir, mut h) = three_groups("dup-viewer");
        let held = said_yes(&mut h);
        let w = h.app.duplicates.as_ref().unwrap();
        let (check, first) = (w.check.as_ref().unwrap().changed.clone(), w.groups.as_ref().unwrap()[0].files[0].path.clone());
        h.app.dup_view(first);
        h.until(|a| a.viewing.is_some(), "the viewer");
        drop(held);
        crate::test_wait::Wait::new().until("the check done", || check.lock().unwrap().is_some());
        h.frame(Vec::new());
        written_again(&dir.join("b1.png"));
        h.key(eframe::egui::Key::Escape);
        h.until(|a| a.duplicates.as_ref().unwrap().ticks().len() < 2 && a.deleting.left == 0, "the groups that did not change deleted");
        let left: Vec<_> = ["a1", "a2", "a3", "b1", "b2", "b3", "c1", "c2", "c3"].into_iter().filter(|n| dir.join(format!("{n}.png")).exists()).collect();
        assert_eq!(left, ["a1", "b1", "b2", "b3", "c1"]);
        says_left(&mut h, "1");
    }

    /// E.62: so when the page was not drawn since the check ended, the window minimised.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_check_ended_long_ago_is_done_again() {
        if own_folder("dup_page::tests::a_check_ended_long_ago_is_done_again") {
            return;
        }
        let (dir, mut h) = three_groups("dup-minimised");
        let held = said_yes(&mut h);
        let check = h.app.duplicates.as_ref().unwrap().check.as_ref().unwrap().changed.clone();
        drop(held);
        crate::test_wait::Wait::new().until("the check done", || check.lock().unwrap().is_some());
        check.lock().unwrap().as_mut().unwrap().0 -= std::time::Duration::from_secs(3600);
        written_again(&dir.join("b1.png"));
        h.until(|a| a.duplicates.as_ref().unwrap().ticks().len() < 2 && a.deleting.left == 0, "the groups that did not change deleted");
        let left: Vec<_> = ["a1", "a2", "a3", "b1", "b2", "b3", "c1", "c2", "c3"].into_iter().filter(|n| dir.join(format!("{n}.png")).exists()).collect();
        assert_eq!(left, ["a1", "b1", "b2", "b3", "c1"]);
        says_left(&mut h, "1");
    }

    /// E.58: another place opened during the check of a Yes closes the page: nothing is deleted, and the bar says it.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn another_place_during_the_check_is_said() {
        if own_folder("dup_page::tests::another_place_during_the_check_is_said") {
            return;
        }
        let (dir, mut h) = three_groups("dup-elsewhere");
        let held = said_yes(&mut h);
        let check = h.app.duplicates.as_ref().unwrap().check.as_ref().unwrap().changed.clone();
        // This folder as another place would have it: only its base is made up.
        let mut other = {
            let _guard = h.app.rt.enter();
            crate::source::open(&format!("{}/", dir.display())).map_err(|e| e.0).unwrap()
        };
        other.base = "Z:\\".into();
        let ctx = h.ctx.clone();
        h.app.opened(&ctx, "Z:\\", false, Ok(other));
        assert!(h.app.duplicates.is_none(), "the page stays over another place");
        assert_eq!(h.app.status.status_note, Some(h.app.i18n.t("dup-closed-checking")));
        assert!(h.app.status.note_until.is_some(), "it stays for ever");
        drop(held);
        crate::test_wait::Wait::new().until("the check done", || check.lock().unwrap().is_some());
        h.frame(Vec::new());
        assert_eq!(h.app.deleting.left, 0);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 9, "deleted from another place");
    }

    /// Audit 30/12 N58.d1: a page of many groups gone through does not keep every thumbnail.
    #[test]
    fn thumbnails_out_of_sight_go() {
        use super::{HashMap, HashSet, KEPT, trim};
        let name = |n: usize| format!("{n}.png");
        let drawn: HashSet<String> = (300..310).map(name).collect();
        for n in [KEPT, 600] {
            let mut thumbs: HashMap<String, ()> = (0..n).map(|n| (name(n), ())).collect();
            trim(&mut thumbs, &drawn);
            assert!(thumbs.len() <= KEPT && drawn.iter().all(|d| thumbs.contains_key(d)), "{} of {n}", thumbs.len());
            assert!(n > KEPT || thumbs.len() == n, "gone before there are too many");
        }
    }
}
