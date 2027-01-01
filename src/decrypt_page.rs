//! The window of Decrypt (#19), drawn as the others that ask a password (`password_form`): it waits
//! while the password is tried and says under the field when it is wrong; past it, the box in the
//! corner shows the rest.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use eframe::egui;

use crate::crypt;
use crate::crypt_job::Ended;
use crate::crypt_page::wipe;
use crate::password_form::{Field, Said, Texts};
use crate::save_dialogs::md;
use crate::{App, crypt_said, source};

/// The window. No `Debug`: it holds the password being typed.
pub(crate) struct Window {
    /// The encrypted file: its place (`App::base`), as listed and on the disk.
    base: String,
    file: (String, PathBuf),
    pub(crate) typed: String,
    shown: bool,
    focus: bool,
    wrong: bool,
    /// The job is at the password.
    pub(crate) trying: bool,
}

impl Drop for Window {
    fn drop(&mut self) {
        wipe(&mut self.typed);
    }
}

impl Window {
    /// The password tried did not open the file: asked again.
    pub(crate) fn wrong(mut self) -> Self {
        (self.trying, self.wrong, self.focus) = (false, true, true);
        self
    }
}

impl App {
    /// The one encrypted file to decrypt, the item clicked (`path`) or the one chosen; or why not.
    pub(crate) fn decrypted_item(&self, path: Option<String>) -> Result<(String, PathBuf), String> {
        let mut items = self.crypt_chosen(path)?;
        match items.pop() {
            Some(item) if items.is_empty() && crate::decode::is_encrypted(&item.0) => Ok(item),
            _ => Err(self.i18n.t("crypt-off-choice")),
        }
    }

    /// Decrypt…, on the item clicked or the one chosen; also the double click on it.
    pub(crate) fn open_decrypt(&mut self, path: Option<String>) {
        match self.decrypted_item(path) {
            Ok(file) => self.crypt.decrypt = Some(Window { base: self.base.clone(), file, typed: String::new(), shown: false, focus: true, wrong: false, trying: false }),
            Err(why) => {
                log!("decrypt: not opened, {why}");
                self.error = Some(why);
            }
        }
    }

    pub(crate) fn decrypt_window(&mut self, ctx: &egui::Context) {
        let id = "decrypt";
        let Some(mut w) = self.crypt.decrypt.take() else { return };
        // The password opened the file: the box in the corner from here on.
        let past = self.crypt.job.as_ref().is_none_or(|j| j.progress.done.load(Ordering::Relaxed) > 0);
        if w.trying && past {
            return;
        }
        let t = |id| self.i18n.t(id);
        let texts = Texts {
            title: t("decrypt-title"),
            name: None,
            text: self.i18n.t_args("decrypt-text", &[("name", &md(source::name(&w.file.0)))]),
            note: t("decrypt-note"),
            wrong: w.wrong.then(|| crypt_said::error(&self.i18n, &crypt::Error::WrongPassword)),
            field: t("crypt-password"),
            eye: t("crypt-show"),
            open: t("decrypt-go"),
            cancel: t("delete-no"),
        };
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, id);
        let field = Field { typed: &mut w.typed, shown: &mut w.shown, focus: &mut w.focus, busy: w.trying || self.crypt.job.is_some() };
        match crate::password_form::draw(ctx, id, &texts, field, keys) {
            Some(Said::Open) => {
                let (password, file) = (wipe(&mut w.typed), w.file.clone());
                log!("decrypt: {:?}", file.1);
                (w.trying, w.wrong) = (true, false);
                self.start_crypt(ctx, w.base.clone(), (vec![file.clone()], false), move |p| Ended::Decrypted(crypt::decrypt(&file.1, file.1.parent().unwrap_or(&file.1), &password, p)));
                self.crypt.decrypt = Some(w);
            }
            Some(Said::Cancel) => {
                if let Some(job) = self.crypt.job.as_ref().filter(|_| w.trying) {
                    job.cancel();
                }
            }
            None => self.crypt.decrypt = Some(w),
        }
    }
}

#[cfg(test)]
#[path = "decrypt_page_tests.rs"]
mod tests;
