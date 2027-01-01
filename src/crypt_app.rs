//! Encrypting and decrypting with a password (#19): which items, the one job under way with its box
//! in the corner, and its end. The windows that ask are `crypt_page` and `decrypt_page`, the work
//! is `crypt_job`, what is said `crypt_said`.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use eframe::egui;

use crate::actions::Act;
use crate::browser::MenuItem;
use crate::crypt::{Error, Phase, Progress};
use crate::crypt_job::{self, Ended};
use crate::loader::Msg;
use crate::save_dialogs::Notice;
use crate::{App, crypt_said, source};

#[derive(Default)]
pub(crate) struct State {
    pub(crate) encrypt: Option<crate::crypt_page::Window>,
    pub(crate) decrypt: Option<crate::decrypt_page::Window>,
    pub(crate) job: Option<Job>,
    /// The originals of a destruction cut short, asked about after the start.
    pub(crate) left: crate::crypt_left::State,
}

impl State {
    /// One of the two windows is open.
    pub(crate) fn asking(&self) -> bool {
        self.encrypt.is_some() || self.decrypt.is_some()
    }
}

/// The job under way, one at a time.
pub(crate) struct Job {
    pub(crate) progress: Arc<Progress>,
    /// Where it was started: the place, the folder of the new file, and the items as listed and on
    /// the disk.
    base: String,
    dir: String,
    items: Vec<(String, PathBuf)>,
    /// The originals are destroyed once encrypted: no other job on files meanwhile (`crypt_wait`).
    pub(crate) destroy: bool,
}

impl Job {
    pub(crate) fn phase(&self) -> Phase {
        *self.progress.phase.lock().unwrap()
    }

    pub(crate) fn cancel(&self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }

    fn cancelled(&self) -> bool {
        self.progress.cancel.load(Ordering::Relaxed)
    }
}

impl App {
    /// What to encrypt: the item clicked (`path`) or those chosen (`crypt_chosen`); or why not. Not
    /// while another job has files in use: an original written over under a copy or a conversion
    /// that reads it would come out ruined there. A file already encrypted is not encrypted again: it
    /// would ask for both passwords.
    pub(crate) fn encrypted_items(&self, path: Option<String>) -> Result<Vec<(String, PathBuf)>, String> {
        let items = self.crypt_chosen(path)?;
        if items.iter().any(|(p, _)| crate::decode::is_encrypted(p)) {
            return Err(self.i18n.t(if items.len() == 1 { "crypt-off-sealed" } else { "crypt-off-sealed-some" }));
        }
        if self.files_in_use() { Err(self.i18n.t("tb-off-busy")) } else { Ok(items) }
    }

    /// A job that reads or writes files is under way: a copy or a move (also one about to start), its
    /// undo, a conversion, a turn being saved or about to be asked about, and those the ✕ asks about,
    /// not the downloads nor the search of duplicates.
    pub(crate) fn files_in_use(&self) -> bool {
        use crate::quit_jobs::Job::{Download, Duplicates, Update};
        let turning = !self.saving.is_empty() || self.turn_look.is_some() || self.batch_turn.is_some() || self.ffmpeg_ask.is_some();
        turning || self.transfer.is_some() || self.paste_ask.is_some() || self.undoing_files() || self.batch.is_some() || self.quit_jobs().iter().any(|j| !matches!(j, Download | Duplicates | Update))
    }

    /// The items clicked or chosen for Encrypt and Decrypt, as listed and on the disk; or why not.
    /// Only on the disks of this computer (S6), all of them, and never in a trash.
    pub(crate) fn crypt_chosen(&self, path: Option<String>) -> Result<Vec<(String, PathBuf)>, String> {
        let no = |id| Err(self.i18n.t(id));
        if self.viewing.is_some() {
            return no("tb-off-viewer");
        }
        if self.crypt.job.is_some() {
            return no("tb-off-busy");
        }
        let items = self.chosen(path);
        let Some(first) = items.first() else { return no("tb-off-nothing") };
        if items.iter().any(|p| source::is_trash(p) || source::in_trash(p)) {
            return no("tb-off-trash");
        }
        // All in one folder, that of the grid.
        let dir = source::parent(first);
        let here = self.on_this_computer(&dir) && !self.on_network_share(&dir);
        let local = || items.iter().map(|p| Some((p.clone(), self.loader.as_ref()?.store().local_file(p)?))).collect::<Option<Vec<_>>>();
        let Some(items) = here.then(local).flatten() else { return no("crypt-off-place") };
        // A folder that is a share, or holds one.
        let inside = crate::crypt::mounted_in(items.iter().filter(|(p, _)| p.ends_with('/')).map(|(_, p)| p.as_path()));
        if inside.iter().any(|(_, network)| *network) { no("crypt-off-place") } else { Ok(items) }
    }

    /// Encrypt… and Decrypt… for the Tools menu: label, why it is off, and what it does.
    pub(crate) fn crypt_items(&self, path: Option<String>) -> [(String, Option<String>, Act); 2] {
        [
            (self.i18n.t("menu-encrypt"), self.encrypted_items(path.clone()).err(), Act::Encrypt(path.clone())),
            (self.i18n.t("menu-decrypt"), self.decrypted_item(path.clone()).err(), Act::Decrypt(path)),
        ]
    }

    /// The same in the right-click menu of an item: on an encrypted file Decrypt…, on the others Encrypt….
    pub(crate) fn crypt_entries(&self, path: Option<String>) -> Vec<MenuItem> {
        let sealed = path.as_deref().is_some_and(crate::decode::is_encrypted);
        let items = self.crypt_items(path).into_iter().skip(usize::from(sealed)).take(1);
        items.map(|(label, off, act)| Some((label, String::new(), off.map_or(act, Act::Off)))).collect()
    }

    /// `job` on a thread of its own, its end told by `Msg::Crypt`. `base`: the place of the items;
    /// `destroy`: they are destroyed at its end.
    pub(crate) fn start_crypt(&mut self, ctx: &egui::Context, base: String, (items, destroy): (Vec<(String, PathBuf)>, bool), job: impl FnOnce(&Progress) -> Ended + Send + 'static) {
        let progress = Arc::new(Progress::default());
        let dir = items.first().map(|(p, _)| source::parent(p)).unwrap_or_default();
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crypt_job::start(&progress, job, move |ended| {
            let _ = tx.send(Msg::Crypt(Box::new(ended)));
            ctx.request_repaint();
        });
        self.crypt.job = Some(Job { progress, base, dir, items, destroy });
    }

    /// The end of the job, also in another place than where it was started.
    pub(crate) fn on_crypt(&mut self, ended: Ended) {
        let Some(job) = self.crypt.job.take() else { return };
        let asking = self.crypt.decrypt.take_if(|w| w.trying);
        let i18n = &self.i18n;
        let (gone, said) = match ended {
            Ended::Encrypted(Ok(done)) => {
                let (n, left) = done.destroyed.as_ref().map_or((0, 0), |d| (d.gone.len(), d.left.len()));
                log!("encrypt: {:?}, {} files, {} left out, checked {}, {n} originals destroyed, {left} left", done.path, done.files, done.skipped.len(), done.checked);
                let said = crypt_said::encrypted(i18n, &done);
                (done.gone, Some(said))
            }
            Ended::Decrypted(Ok(done)) => {
                log!("decrypt: {:?}", done.path);
                (Vec::new(), Some(crypt_said::decrypted(i18n, &done)))
            }
            // Nothing was made: after Cancel there is nothing to say. Any other error came before Cancel was
            // seen, and what it says can be there.
            Ended::Encrypted(Err(e @ Error::Stopped)) | Ended::Decrypted(Err(e @ (Error::Stopped | Error::WrongPassword))) if job.cancelled() => {
                log!("encrypt or decrypt: cancelled, {e:?}");
                self.quiet_dropped();
                return;
            }
            Ended::Encrypted(Err(e)) => {
                log!("encrypt: ERROR {e:?}");
                (Vec::new(), Some(crypt_said::not_encrypted(i18n, &e)))
            }
            // Asked again, in the window that waited for it.
            Ended::Decrypted(Err(Error::WrongPassword)) if asking.is_some() => {
                log!("decrypt: not the password");
                self.crypt.decrypt = asking.map(crate::decrypt_page::Window::wrong);
                // No report here either: what the others kept for it was told by nobody, or with a later job
                // (audit 30/12 R16.2).
                self.quiet_dropped();
                return;
            }
            Ended::Decrypted(Err(e)) => {
                log!("decrypt: ERROR {e:?}");
                (Vec::new(), Some(crypt_said::not_decrypted(i18n, &e)))
            }
            Ended::Broken => {
                log!("encrypt or decrypt: ERROR broke down in {:?}", job.phase());
                (Vec::new(), Some(crypt_said::broken(i18n, job.phase())))
            }
        };
        if job.base == self.base {
            let gone: Vec<(String, bool)> = job.items.iter().filter(|(_, p)| gone.contains(p)).map(|(p, _)| (p.clone(), false)).collect();
            self.remove_items(&gone);
            if self.listings.contains_key(&job.dir) {
                self.relist(job.dir);
            }
        }
        if let Some(said) = said {
            self.crypt_said(said);
        }
    }

    /// The end of a job in a corner box: with those of the others (`jobs_report`).
    fn crypt_said(&mut self, n: Notice) {
        self.job_ended(crate::jobs_report::Part::of_notice(&n), None, crate::jobs_report::Waiting::Notice(n));
    }

    /// The box of the job under way, in the corner above the others: what it does, the file on its
    /// way, the bar and Cancel. Not while the window of Decrypt still tries the password.
    pub(crate) fn crypt_window(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.crypt.job else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        if self.crypt.decrypt.as_ref().is_some_and(|w| w.trying) {
            return;
        }
        let (p, phase) = (&job.progress, job.phase());
        let (title, doing) = match phase {
            Phase::Encrypting => ("crypt-title", "crypt-at-encrypting"),
            Phase::Checking => ("crypt-title", "crypt-at-checking"),
            Phase::Destroying => ("crypt-title", "crypt-at-destroying"),
            Phase::Decrypting => ("decrypt-title", "crypt-at-decrypting"),
        };
        let name = p.name.lock().unwrap().clone();
        let doing = self.i18n.t_plain(doing, &[("name", &name)]);
        let fraction = p.done.load(Ordering::Relaxed) as f32 / p.total.load(Ordering::Relaxed).max(1) as f32;
        let stopping = job.cancelled();
        let shown = egui::Window::new(self.i18n.t(title))
            .id(egui::Id::unique("crypt-box"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, crate::box_keys::offset(ctx, "crypt"))
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.add(egui::Label::new(egui::RichText::new(&doing).strong()).truncate()).on_hover_text(&doing);
                ui.scope(|ui| {
                    ui.visuals_mut().extreme_bg_color = ui.visuals().widgets.inactive.bg_fill;
                    let fill = crate::theme::accent(ui.visuals());
                    ui.add(egui::ProgressBar::new(fraction.min(1.0)).fill(fill).desired_height(16.0).show_percentage());
                });
                if stopping {
                    ui.label(self.i18n.t("batch-stopping"));
                    return;
                }
                let mut cancel = ui.button(self.i18n.t("delete-no"));
                if phase == Phase::Destroying {
                    cancel = cancel.on_hover_text(self.i18n.t("crypt-cancel-destroying"));
                }
                crate::box_keys::mark(&cancel);
                if cancel.clicked() {
                    log!("encrypt or decrypt: Cancel pressed in {phase:?}");
                    job.cancel();
                }
            });
        if let Some(r) = shown {
            crate::box_keys::drawn(ctx, "crypt", r.response.rect.height());
        }
    }
}

#[cfg(test)]
#[path = "crypt_app_tests.rs"]
pub(crate) mod tests;
