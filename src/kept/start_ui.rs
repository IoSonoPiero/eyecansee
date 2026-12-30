//! The windows of the changed versions an earlier start left on this computer (`start.rs`): one
//! file alone, or a list with boxes; Delete's confirmation; the question on an original that
//! changed; the messages at the end. The first one waits for the grid, after a start with a
//! picture too (D213), and is hidden while something else is in front (a file opened by another
//! start of EyeCanSee).

use eframe::egui;

use super::note::Left;
use super::start::{self, Copied, Found, Question, Rules, Run, Step, Way};
use super::{Kept, forget_in, on_phone, pdf};
use crate::App;
use crate::ask_look::{Ask, Sign};
use crate::i18n::I18n;
use crate::save_dialogs::{Notice, md, plain};
use crate::source::{self, Deletion};

const ID: &str = "kept-start";
/// Room for the four buttons in one row, in both languages.
const WIDTH: f32 = 480.0;

#[derive(Clone, Copy)]
enum Choice {
    Save,
    Elsewhere,
    Delete,
    Later,
}

/// Where `left` was going: "Phone, DCIM/Camera" (without the name of the storage, which holds
/// every folder of the phone), or the server's address, without its password.
fn place(i18n: &I18n, left: &Left) -> String {
    let dir = source::parent(&left.note.path);
    let dir = dir.trim_end_matches('/');
    if !on_phone(&left.note.base) {
        return crate::navigation::as_text(&crate::navigation::shown(&crate::address::without_password(&left.note.base), dir)).into_owned();
    }
    let folder = dir.split_once('/').map_or(dir, |(_, folders)| folders);
    i18n.t_args("kept-start-place-phone", &[("folder", folder)])
}

fn title(left: &Left) -> &'static str {
    if pdf(&left.note.path) { "pdfpages-kept-title" } else { "kept-title" }
}

/// The question on the original of a version: its title, its text (Markdown).
fn asked(i18n: &I18n, q: &Question) -> (String, String) {
    let name = md(q.left.name());
    if q.found == Found::Gone {
        return (i18n.t(title(&q.left)), i18n.t_args("kept-start-gone", &[("name", &name)]));
    }
    let id = if q.found == Found::Unknown { "kept-start-unknown" } else { "kept-start-changed" };
    let goes = if q.how == Deletion::Permanent { "kept-start-goes-permanent" } else { "kept-start-goes-folder" };
    let text = i18n.t_args(id, &[("name", &name), ("copy", &md(source::name(&q.beside)))]);
    (i18n.t("kept-start-changed-title"), format!("{text}\n\n{}", i18n.t(goes)))
}

/// The message of `failed` out of `of` files, each with why; they are not tried again by themselves.
pub(super) fn failures(i18n: &I18n, failed: &[(String, source::Error)], of: usize) -> Notice {
    let said = |why: &dyn Fn(&source::Error) -> String| -> Vec<String> { failed.iter().map(|(name, e)| format!("{}: {}", crate::notice_list::item(name), md(&why(e)))).collect() };
    let whole = |(id, detail): &source::Error| i18n.error(crate::fault::tried_once(id), detail).replace('\n', " ");
    let text = |list: &str| i18n.t_args("kept-start-failed", &[("k", &failed.len().to_string()), ("n", &of.to_string()), ("list", list)]);
    let short = said(&|e| i18n.brief(e.0, &e.1).unwrap_or_else(|| whole(e)));
    let every: Vec<String> = said(&whole).iter().map(|l| format!("- {l}")).collect();
    let copy = Some(plain(&text(&every.join("\n"))));
    Notice { warning: true, ended: true, copy, ..Notice::new(i18n.t("leave-title"), text(&crate::notice_list::shortened(i18n, &short, "list-more"))) }
}

/// The message once every file of `done` (name, on a phone) is in its place.
fn all_saved(i18n: &I18n, done: &[(String, bool)]) -> Notice {
    let text = match done {
        [(name, phone)] => i18n.t_args(if *phone { "kept-start-done-phone" } else { "kept-start-done-server" }, &[("name", &md(name))]),
        _ => i18n.t_args("kept-start-done-many", &[("n", &done.len().to_string())]),
    };
    Notice { ended: true, ..Notice::new(i18n.t("kept-start-done-title"), text) }
}

impl App {
    /// At the end of every frame: the window opens the first time the grid is in front with
    /// nothing over it. After the first-start window, never together.
    pub(crate) fn kept_start_later(&mut self, ctx: &egui::Context) {
        if !self.kept_start.to_come() || self.first_start.is_some() || !self.grid_in_front() || self.over_the_grid(ctx) || ctx.memory(|m| m.top_modal_layer()).is_some() {
            return;
        }
        let (saving, kept) = (&self.saving, &self.kept);
        self.kept_start.open(|l| saving.has(&l.note.base, &l.note.path) || kept.iter().any(|k| k.file == l.file));
        ctx.request_repaint();
    }

    /// The window of the files is on screen: over the grid, with none of the others it opens.
    fn kept_start_shown(&self) -> bool {
        let s = &self.kept_start;
        !s.rows.is_empty() && s.run.is_none() && s.deleting.is_none() && self.notice.is_none() && self.kept.is_empty() && self.grid_in_front()
    }

    /// One of these windows is open (`confirm::answering`).
    pub(crate) fn kept_start_asking(&self) -> bool {
        self.kept_start.question.is_some() || self.kept_start.deleting.is_some() || self.kept_start_shown()
    }

    pub(crate) fn kept_start_windows(&mut self, ctx: &egui::Context) {
        self.kept_start_copied();
        self.kept_start_step(ctx);
        self.kept_start_question(ctx);
        self.kept_start_delete(ctx);
        if self.kept_start_shown() {
            self.kept_start_window(ctx);
        }
    }

    fn kept_start_window(&mut self, ctx: &egui::Context) {
        let ticked = self.kept_start.ticked();
        // Esc is Later; Enter presses the highlighted button (`confirm::buttons`).
        let esc = (crate::confirm::answer(ctx, &mut self.key_answer, ID) == Some(false)).then_some(Choice::Later);
        let one = self.kept_start.rows.len() == 1;
        let (save, elsewhere) = match self.kept_start.rows.as_slice() {
            [row] if row.left.on_phone() => ("kept-start-save-phone", "menu-save-copy"),
            [_] => ("kept-start-save-server", "menu-save-copy"),
            _ => ("save-yes", "kept-start-folder"),
        };
        let free = !ticked.is_empty() && self.kept_start.folder.is_none();
        let t = |id: &str| self.i18n.t(id);
        let buttons = [(t(save), free, Choice::Save), (t(elsewhere), free, Choice::Elsewhere), (t("menu-delete"), free, Choice::Delete), (t("kept-start-later"), true, Choice::Later)];
        let (i18n, rows) = (&self.i18n, &mut self.kept_start.rows);
        let choice = crate::ask_look::modal_at(ctx, ID, WIDTH, |ui| {
            if one { one_file(ui, i18n, &rows[0].left) } else { list(ui, i18n, rows) }
            let labels: Vec<(String, bool)> = buttons.iter().map(|(l, on, _)| (l.clone(), *on)).collect();
            crate::ask_look::buttons(ui, ID, &labels, 0, &[]).map(|i| buttons[i].2)
        });
        match choice.or(esc) {
            Some(Choice::Save) => self.kept_start_send(ctx, ticked),
            Some(Choice::Elsewhere) if one => self.save_kept_as(ctx, ticked[0].file.clone()),
            Some(Choice::Elsewhere) => self.kept_start_folder(ctx, ticked),
            Some(Choice::Delete) => self.kept_start.deleting = Some(ticked),
            Some(Choice::Later) => {
                log!("kept: {} left for the next start", self.kept_start.rows.len());
                self.kept_start.rows.clear();
            }
            None => {}
        }
    }

    /// Delete…: for good, once confirmed; the window opens on Cancel.
    fn kept_start_delete(&mut self, ctx: &egui::Context) {
        let Some(files) = self.kept_start.deleting.clone() else { return };
        let i18n = &self.i18n;
        let text = match files.as_slice() {
            [one] => i18n.t_args("kept-start-delete", &[("name", &md(one.name()))]),
            _ => i18n.t_args("kept-start-delete-many", &[("n", &files.len().to_string())]),
        };
        let esc = crate::confirm::answer(ctx, &mut self.key_answer, "kept-start-delete").and_then(|yes| (!yes).then_some(false));
        let ask = Ask::warning(i18n.t("delete-title-permanent"), text).red();
        let Some(yes) = crate::confirm::yes_no(ctx, "kept-start-delete", ask, i18n.t("delete-yes"), true, i18n.t("delete-no"), esc, true) else { return };
        self.kept_start.deleting = None;
        if let Some(root) = super::dir().filter(|_| yes) {
            for left in files {
                log!("kept copy {:?}: deleted as asked", left.file);
                forget_in(&root, &left.file);
                self.kept_start.forget(&left.file);
            }
        }
    }

    /// `files` sent to their places, one at a time; the servers' master password first, when some
    /// may need it.
    pub(crate) fn kept_start_send(&mut self, ctx: &egui::Context, files: Vec<Left>) {
        if files.iter().any(|l| crate::vault_page::remote(&l.note.base)) && crate::servers::needs_master() {
            self.kept_start.locked = files;
            self.ask_master(crate::vault_page::Then::Kept);
            return;
        }
        for l in &files {
            self.kept.retain(|k| k.file != l.file);
            self.kept_start.forget(&l.file);
        }
        self.kept_start.run = Some(Run { queue: files.into(), now: None, done: Vec::new(), failed: Vec::new() });
        ctx.request_repaint();
    }

    /// The master password given: what waited for it.
    pub(crate) fn kept_start_unlocked(&mut self, ctx: &egui::Context) {
        let files = std::mem::take(&mut self.kept_start.locked);
        self.kept_start_send(ctx, files);
    }

    /// `left` on its way, as `way` says when the user was asked.
    fn kept_start_go(&mut self, ctx: &egui::Context, left: Left, way: Option<Way>) {
        let (Some(root), Some(run)) = (super::dir(), &mut self.kept_start.run) else { return };
        let word = self.i18n.t(if pdf(&left.note.path) { "pdfpages-copy-word" } else { "edit-copy-word" });
        let rules = Rules { word, remote: self.settings.remote_delete };
        log!("kept copy {:?}: to {:?} {:?}, {way:?}", left.file, crate::address::without_password(&left.note.base), left.note.path);
        let (tx, come) = std::sync::mpsc::channel();
        run.now = Some((left.clone(), come));
        // The window is not closed under it (`quit_jobs`), and the status bar says it.
        self.saving.begin(&left.note.base, left.note.path.clone());
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let _ = tx.send(start::go(root, left, way, rules).await);
            ctx.request_repaint();
        });
    }

    /// The end of the one on its way, then the next one, or how they went.
    fn kept_start_step(&mut self, ctx: &egui::Context) {
        let Some(run) = &mut self.kept_start.run else { return };
        if let Some((_, come)) = &run.now {
            let step = match come.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                // The work itself broke off: the file is still kept.
                Err(_) => Step::Failed(("error-detail", String::new()), Default::default()),
                Ok(step) => step,
            };
            let Some((left, _)) = run.now.take() else { return };
            match step {
                Step::Ask(q) => {
                    self.kept_start.question = Some(q);
                    self.saving.end(&left.note.base, &left.note.path);
                    // Not sent yet: a close waiting for it is called off, for the question to be read.
                    self.a_save_failed();
                }
                Step::Failed(e, broke) => {
                    log!("kept copy {:?}: not sent: {} {}", left.file, e.0, e.1);
                    self.saving.end(&left.note.base, &left.note.path);
                    run.failed.push((left, e, broke));
                    self.a_save_failed();
                }
                Step::Done(path, phone) => {
                    run.done.push((source::name(&path).to_string(), left.on_phone()));
                    self.kept_start_there(ctx, &left, path, phone);
                }
            }
        }
        if self.kept_start.question.is_some() {
            return;
        }
        // Its file is being saved by something else: after that.
        if self.kept_start.run.as_ref().and_then(|run| run.queue.front()).is_some_and(|l| self.saving.holds(&l.note.base, &l.note.path)) {
            return;
        }
        match self.kept_start.run.as_mut().and_then(|run| run.queue.pop_front()) {
            Some(next) => self.kept_start_go(ctx, next, None),
            None => self.kept_start_ended(),
        }
    }

    /// `left` is in its place, at `path`: the folder open there is read again, with the phone's
    /// session it went through (#40).
    fn kept_start_there(&mut self, ctx: &egui::Context, left: &Left, path: String, phone: Option<source::Store>) {
        log!("kept copy {:?}: in its place, {path:?}", left.file);
        self.saving.end(&left.note.base, &left.note.path);
        if !self.place_open(&left.note.base) {
            return;
        }
        if let Some(phone) = phone {
            self.on_renewed(self.base.clone(), phone);
        }
        self.on_replaced(ctx, &left.note.base, path, Ok(()));
    }

    /// All sent, or not: the message. One file alone that failed has the window of a save that
    /// failed; several, their list. Those stay on this computer for the next start.
    fn kept_start_ended(&mut self) {
        let Some(Run { done, mut failed, .. }) = self.kept_start.run.take() else { return };
        let of = done.len() + failed.len();
        if of == 1
            && let Some((left, error, broke)) = failed.pop()
        {
            let how = left.note.how.unwrap_or(Deletion::TrashFolder);
            let send = left.note.send.unwrap_or(super::Send::Keeping);
            self.kept.push(Kept { store: None, base: left.note.base.clone(), path: left.note.path.clone(), file: left.file.clone(), how, send, error, broke, still: None, seen: None, left: Some(Box::new(left)) });
        } else if !failed.is_empty() {
            let failed: Vec<_> = failed.into_iter().map(|(l, e, _)| (l.name().to_string(), e)).collect();
            self.tell_notice(failures(&self.i18n, &failed, of));
        } else if !done.is_empty() {
            self.tell_notice(all_saved(&self.i18n, &done));
        }
    }

    /// The original changed, or gone: what to do with the version. Cancel: the file goes back to
    /// the window of before.
    fn kept_start_question(&mut self, ctx: &egui::Context) {
        let Some(q) = self.kept_start.question.clone() else { return };
        let (title, text) = asked(&self.i18n, &q);
        let t = |id| self.i18n.t(id);
        let id = "kept-start-original";
        let esc = (crate::confirm::answer(ctx, &mut self.key_answer, id) == Some(false)).then_some(None);
        let answer = if q.found == Found::Gone {
            crate::confirm::choose(ctx, id, Ask::question(title, text), vec![(t("save-yes"), true, Way::New(q.left.note.path.clone()))], t("delete-no"), esc, 0)
        } else {
            let for_good = q.how == Deletion::Permanent;
            let ask = Ask { red: for_good, ..Ask::signed(for_good, title, text) };
            // On Save next to it: nothing is lost with it.
            let choices = vec![(t("restore-replace"), true, Way::Over(q.how)), (t("kept-start-beside"), true, Way::New(q.beside.clone()))];
            crate::confirm::choose(ctx, id, ask, choices, t("delete-no"), esc, 1)
        };
        let Some(answer) = answer else { return };
        self.kept_start.question = None;
        match answer {
            Some(way) => self.kept_start_go(ctx, q.left, Some(way)),
            None => self.kept_start.rows.push(start::Row { left: q.left, on: true }),
        }
    }

    /// Save to a folder…: the system's window, then the files copied there.
    fn kept_start_folder(&mut self, ctx: &egui::Context, files: Vec<Left>) {
        let Some(root) = super::dir() else { return };
        let dialog = crate::window_parent::file_dialog().set_title(self.i18n.t("kept-start-folder"));
        let dialog = match std::env::home_dir() {
            Some(home) => dialog.set_directory(home),
            None => dialog,
        };
        let (tx, come) = std::sync::mpsc::channel();
        self.kept_start.folder = Some(come);
        let ctx = ctx.clone();
        self.rt.spawn(async move {
            let folder = dialog.pick_folder().await.map(|f| f.path().to_path_buf());
            let _ = tx.send(folder.map(|folder| copied_into(&root, folder, files)));
            ctx.request_repaint();
        });
    }

    fn kept_start_copied(&mut self) {
        let Some(come) = &self.kept_start.folder else { return };
        let copied = match come.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            r => r.ok().flatten(),
        };
        self.kept_start.folder = None;
        // `None`: the system's window cancelled.
        let Some((folder, made, failed)) = copied else { return };
        self.kept_start.rows.retain(|r| r.left.file.exists() && !failed.iter().any(|(l, _)| l.file == r.left.file));
        let of = made.len() + failed.len();
        if !failed.is_empty() {
            let failed: Vec<_> = failed.into_iter().map(|(l, e)| (l.name().to_string(), e)).collect();
            self.tell_notice(failures(&self.i18n, &failed, of));
        } else if let [one] = made.as_slice() {
            self.tell_saved_as("kept-saved-title", "kept-saved", &one.display().to_string());
        } else {
            let text = |folder: &str| self.i18n.t_args("kept-start-folder-done", &[("n", &of.to_string()), ("folder", &md(folder))]);
            let whole = folder.display().to_string();
            let short = folder.file_name().map_or_else(|| whole.clone(), |n| n.to_string_lossy().into_owned());
            self.tell_notice(crate::notice_list::told(&self.i18n, self.i18n.t("kept-saved-title"), [&text(&short), &text(&whole)], Vec::new()));
        }
    }
}

/// `files` of `root` copied into `folder`.
fn copied_into(root: &std::path::Path, folder: std::path::PathBuf, files: Vec<Left>) -> Copied {
    let (mut made, mut failed) = (Vec::new(), Vec::new());
    for left in files {
        let r = start::into_folder(root, &left.file, &folder);
        log!("kept copy {:?} into {folder:?}: {r:?}", left.file);
        match r {
            Ok(to) => made.push(to),
            Err(e) => failed.push((left, ("error-detail", e.to_string()))),
        }
    }
    (folder, made, failed)
}

/// The window of one file: its name and what happened, where it was going in small, then the rest.
fn one_file(ui: &mut egui::Ui, i18n: &I18n, left: &Left) {
    let text = i18n.t_args(if left.on_phone() { "kept-start-phone" } else { "kept-start-server" }, &[("name", &md(left.name()))]);
    let (first, rest) = crate::ask_look::lead(&text);
    crate::ask_look::told(ui, Some(Sign::Warning), &i18n.t(title(left)), &text, 1.0, &mut |ui| {
        // The bold of a first paragraph with more after it (`ask_look::words`).
        crate::ask_look::words(ui, &format!("{first}\n\n"), true, false);
        ui.add(egui::Label::new(egui::RichText::new(place(i18n, left)).small().weak()).wrap());
        ui.add_space(crate::save_dialogs::empty_line(ui) / 2.0);
        crate::ask_look::words(ui, rest, false, true);
    });
}

/// The window of several files: each with its box, its name in bold and where it was going.
fn list(ui: &mut egui::Ui, i18n: &I18n, rows: &mut [start::Row]) {
    let text = i18n.t_args("kept-start-many", &[("n", &rows.len().to_string())]);
    crate::ask_look::told(ui, Some(Sign::Warning), &i18n.t("leave-title"), &text, 1.0, &mut |ui| {
        crate::ask_look::words(ui, &text, true, true);
        ui.add_space(crate::save_dialogs::empty_line(ui) / 2.0);
        for row in rows.iter_mut() {
            let label = row_text(ui, row.left.name(), &place(i18n, &row.left));
            crate::confirm::join(ID, &ui.checkbox(&mut row.on, label));
        }
        ui.add_space(crate::save_dialogs::empty_line(ui) / 2.0);
        crate::ask_look::words(ui, &i18n.t("kept-start-later-text"), false, true);
    });
}

fn row_text(ui: &egui::Ui, name: &str, place: &str) -> egui::text::LayoutJob {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let bold = egui::FontId::new(font.size, egui::FontFamily::Name(crate::BOLD.into()));
    let mut job = egui::text::LayoutJob::default();
    job.append(name, 0.0, egui::TextFormat::simple(bold, ui.visuals().strong_text_color()));
    job.append(&format!(" · {place}"), 0.0, egui::TextFormat::simple(font, ui.visuals().text_color()));
    job
}
