//! The window of Encrypt with a password (#19): the name of the encrypted file, the password twice
//! with its strength, and what becomes of the originals. Destroy is chosen when it opens (S3), with
//! what the disk can promise said under it first (S5); the check cannot be skipped then (S14).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use eframe::egui::{self, Key};

use crate::confirm::FollowArea;
use crate::crypt::{self, AGE, Promise, SecretString, ZIP_AGE};
use crate::crypt_job::{self, Ended, Encrypt};
use crate::{App, ask_look, icons, servers};

/// The window. No `Debug`: it holds the password being typed.
pub(crate) struct Window {
    /// Where the items are (`App::base`), as listed and on the disk.
    base: String,
    items: Vec<(String, PathBuf)>,
    /// The names of the sidecars of the photos chosen that stay, being also of a photo not chosen.
    pub(crate) stay: Vec<String>,
    /// The folder they are in, where the encrypted file goes.
    dir: PathBuf,
    /// `.age` or `.zip.age`.
    end: &'static str,
    /// The name being typed; its ending is put back if it was taken away.
    pub(crate) name: String,
    pub(crate) first: String,
    pub(crate) again: String,
    shown: bool,
    focus: bool,
    pub(crate) destroy: bool,
    pub(crate) skip_check: bool,
    /// What the disk can promise, asked away from the window: until then nothing is destroyed.
    pub(crate) promise: Arc<OnceLock<Promise>>,
}

impl Drop for Window {
    fn drop(&mut self) {
        wipe(&mut self.first);
        wipe(&mut self.again);
    }
}

/// What was typed, out of the field, wiped when dropped.
pub(crate) fn wipe(typed: &mut String) -> SecretString {
    SecretString::from(std::mem::take(typed))
}

impl Window {
    /// `chosen`: how many of the `items` were chosen, the first ones; after them the sidecars of the
    /// photos among those.
    pub(crate) fn new(base: String, items: Vec<(String, PathBuf)>, chosen: usize) -> Option<Self> {
        let (listed, path) = items.first()?;
        let dir = path.parent()?.to_path_buf();
        let end = if items.len() > 1 || listed.ends_with('/') { ZIP_AGE } else { AGE };
        // Several items take the name of their folder; in the root of a disk, that of the first. A
        // photo with its sidecar the photo's, without its ending: decrypted, it is a folder.
        let after = match items.len() {
            1 => path.file_name()?,
            _ if chosen == 1 => path.file_stem()?,
            _ => dir.file_name().or(path.file_name())?,
        };
        let promise = Arc::new(OnceLock::new());
        let (asked, all) = (promise.clone(), items.iter().map(|(_, p)| p.clone()).collect::<Vec<_>>());
        std::thread::spawn(move || asked.set(crypt::promise_of(&all)));
        let name = format!("{}{end}", after.to_string_lossy());
        Some(Window { base, items, stay: Vec::new(), dir, end, name, first: String::new(), again: String::new(), shown: false, focus: true, destroy: true, skip_check: false, promise })
    }

    /// The new file; `None` when its name is not one.
    pub(crate) fn wanted(&self) -> Option<PathBuf> {
        let typed = self.name.trim();
        let stem = crypt::strip(typed, self.end).unwrap_or(typed);
        let name = format!("{stem}{}", self.end);
        let blank = stem.trim().is_empty() || typed.eq_ignore_ascii_case(self.end);
        (!blank && crate::file_dialogs::name_problem_id(cfg!(windows), true, &name, false).is_none()).then(|| self.dir.join(name))
    }

    /// Everything is there: a name, the same password twice and, to destroy, what is said first.
    pub(crate) fn ready(&self) -> bool {
        !self.first.is_empty() && self.first == self.again && self.wanted().is_some() && (!self.destroy || self.promise.get().is_some())
    }

    /// The job of the choices made, with the password out of the fields.
    pub(crate) fn job(&mut self) -> Option<Encrypt> {
        let wanted = self.ready().then(|| self.wanted())??;
        wipe(&mut self.again);
        let items = self.items.iter().map(|(_, p)| p.clone()).collect();
        Some(Encrypt { items, wanted, password: wipe(&mut self.first), destroy: self.destroy, check: self.destroy || !self.skip_check, base: self.base.clone() })
    }
}

/// `path` for the text of the window.
fn called(path: &Path) -> String {
    crate::save_dialogs::md(&path.file_name().unwrap_or_default().to_string_lossy())
}

/// That the sidecars `stay` are not encrypted, with their names: the first ones of many.
fn staying(i18n: &crate::i18n::I18n, stay: &[String]) -> String {
    const NAMED: usize = 3;
    let mut names: Vec<String> = stay.iter().take(NAMED).map(|p| format!("\"{}\"", crate::save_dialogs::md(crate::source::name(p)))).collect();
    if stay.len() > NAMED {
        names.push("…".into());
    }
    i18n.t_args("crypt-sidecar-stays", &[("n", &stay.len().to_string()), ("names", &names.join(", "))])
}

impl App {
    /// Encrypt with a password…, on the item clicked or on those chosen.
    pub(crate) fn open_encrypt(&mut self, path: Option<String>) {
        match self.encrypted_items(path) {
            Ok(items) => {
                let chosen = items.len();
                let (items, stay) = self.with_sidecars(items);
                self.crypt.encrypt = Window::new(self.base.clone(), items, chosen);
                if let Some(w) = &mut self.crypt.encrypt {
                    w.stay = stay;
                }
            }
            Err(why) => log!("encrypt: not opened, {why}"),
        }
    }

    pub(crate) fn encrypt_window(&mut self, ctx: &egui::Context) {
        let id = "encrypt";
        let Some(mut w) = self.crypt.encrypt.take() else { return };
        let on_top = crate::confirm::on_top(ctx, id);
        // Read before the fields are drawn: Enter takes the keyboard from the one it is typed in.
        let typing = ctx.text_edit_focused();
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, id);
        let pressed = |key| on_top && ctx.input(|i| i.key_pressed(key));
        let enter = keys == Some(true) || (typing && pressed(Key::Enter));
        let mut cancel = keys == Some(false) || pressed(Key::Escape);
        let mut go = false;
        ask_look::modal(ctx, id, |ui| {
            ui.horizontal(|ui| {
                ui.add(icons::image(ui.ctx(), icons::Icon::Lock, 20.0));
                ask_look::heading(ui, &self.i18n.t("crypt-title"));
            });
            ui.add_space(8.0);
            // The buttons stay in sight in a low window.
            let most = ui.ctx().content_rect().height() - 150.0;
            egui::ScrollArea::vertical().max_height(most).auto_shrink([false, true]).show_follow(ui, |ui| self.encrypt_choices(ui, &mut w));
            // A job that was about to start when this window opened may have started under it.
            let busy = w.destroy && self.files_in_use();
            let ready = w.ready() && self.crypt.job.is_none() && !busy;
            let label = self.i18n.t(if w.destroy { "crypt-go-destroy" } else { "crypt-go" });
            let rows = ask_look::right(ui, |ui| {
                let button = if w.destroy { ask_look::red_button(ui, label) } else { ask_look::full_button(ui, label) };
                let mut go = ui.add_enabled(ready, button);
                if busy {
                    go = go.on_disabled_hover_text(self.i18n.t("tb-off-busy"));
                }
                [ui.add(ask_look::plain_button(self.i18n.t("delete-no"))), go]
            });
            ask_look::ring(ui, &rows);
            cancel |= rows[0].clicked();
            // Enter from a field encrypts, but never destroys: that is its own button.
            go = rows[1].clicked() || (enter && ready && !w.destroy);
        });
        if go && let Some(job) = w.job() {
            log!("encrypt: {} items into {:?}, destroy {}, check {}", job.items.len(), job.wanted, job.destroy, job.check);
            self.start_crypt(ctx, w.base.clone(), (w.items.clone(), job.destroy), move |p| Ended::Encrypted(crypt_job::encrypt(job, p)));
        } else if !cancel {
            self.crypt.encrypt = Some(w);
        }
    }

    /// The fields and the choices, over the buttons.
    fn encrypt_choices(&self, ui: &mut egui::Ui, w: &mut Window) {
        let t = |id: &str| self.i18n.t(id);
        let one = w.end == AGE;
        let what = match w.items.first().filter(|_| one) {
            Some((_, path)) => self.i18n.t_args("crypt-one", &[("name", &called(path))]),
            None => self.i18n.t_args("crypt-items", &[("n", &w.items.len().to_string())]),
        };
        let said = |ui: &mut egui::Ui, text: &str| ask_look::words(ui, text, false, false);
        said(ui, &what);
        if !w.stay.is_empty() {
            ui.add_space(6.0);
            said(ui, &staying(&self.i18n, &w.stay));
        }
        ui.add_space(10.0);
        let label = ui.label(t("crypt-name"));
        ui.add(egui::TextEdit::singleline(&mut w.name).desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0))).labelled_by(label.id);
        if w.wanted().is_none() {
            crate::error_bar::hint(ui, &t("rename-bad"));
        } else if one {
            ui.add(egui::Label::new(egui::RichText::new(t("crypt-name-seen")).size(12.0).weak()).wrap());
        }
        ui.add_space(8.0);
        ui.label(t("crypt-password"));
        crate::password_form::password_row(ui, &mut w.first, &mut w.shown, &mut w.focus, false, Some(&t("crypt-show")));
        if !w.first.is_empty() {
            let score = servers::vault::strength(&w.first);
            // The word beside the bar: on its colour it could not be read in the light theme.
            ui.horizontal(|ui| {
                let word = ui.label(t(&format!("vault-strength-{score}")));
                let bar = egui::ProgressBar::new((f32::from(score) + 1.0) / 5.0).fill(crate::vault_page::strength_color(score));
                ui.add(bar.desired_height(8.0)).labelled_by(word.id);
            });
            if score < crate::vault_page::STRONG {
                crate::error_bar::hint(ui, &t("crypt-weak"));
            }
        }
        let label = ui.label(t("vault-again"));
        let edit = egui::TextEdit::singleline(&mut w.again).password(!w.shown).desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0));
        crate::password_form::secret_field(ui, true, edit).labelled_by(label.id);
        if !w.again.is_empty() && w.first != w.again {
            crate::error_bar::hint(ui, &t("vault-different"));
        }
        ui.add_space(8.0);
        said(ui, &t("crypt-lost"));
        ui.add_space(8.0);
        ui.radio_value(&mut w.destroy, true, t("crypt-destroy"));
        if w.destroy {
            ui.indent("crypt-will", |ui| {
                if let Some(p) = w.promise.get() {
                    said(ui, &format!("{} {}", crate::crypt_said::will(&self.i18n, *p), t("crypt-no-undo")));
                } else {
                    ui.spinner();
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                }
            });
        }
        ui.radio_value(&mut w.destroy, false, t("crypt-keep"));
        ui.add_space(4.0);
        // Never skipped before the originals go: shown off then.
        let mut skip = w.skip_check && !w.destroy;
        let r = ui.add_enabled(!w.destroy, egui::Checkbox::new(&mut skip, t("crypt-skip-check"))).on_disabled_hover_text(t("crypt-skip-check-off"));
        if r.changed() {
            w.skip_check = skip;
        }
    }
}

#[cfg(test)]
#[path = "crypt_page_tests.rs"]
mod tests;
