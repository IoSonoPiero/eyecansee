//! The window that asks the password of a PDF shown in the viewer (PDFPW, #425), drawn as the one
//! of the master password of the saved servers (`password_form`): the file's name, the field, Open
//! and Cancel; a wrong password said under the field, to try again. What the password does is
//! `pdf_password`.
//!
//! It opens for the PDF the viewer shows, never for those read ahead around it, nor in the
//! slideshow or a page over the viewer. After Cancel the viewer says as before that the PDF is
//! protected by a password; the window opens again when the PDF is shown again.

use eframe::egui;

use crate::App;
use crate::password_form::{Field, Said, Texts};
use crate::pdf_engine::Password;
use crate::pdf_password::{WRONG, asks};

/// The window, for the PDF at `path`.
pub(crate) struct Ask {
    path: String,
    typed: String,
    /// The last password tried did not open it.
    wrong: bool,
    /// Tried, the PDF being read again with it: the window stays, its buttons wait.
    trying: bool,
    /// The field takes the keyboard (`password_form`).
    focus: bool,
    /// The eye: the password typed shown.
    shown: bool,
}

impl Ask {
    fn new(path: String, wrong: bool) -> Self {
        Ask { path, typed: String::new(), wrong, trying: false, focus: true, shown: false }
    }
}

impl App {
    /// The window is there (`confirm::answering`: its Enter and Esc in the Keys list).
    pub(crate) fn pdf_password_asking(&self) -> bool {
        self.pdf.password.is_some()
    }

    /// The PDF shown by the viewer, when nothing is over it: the one the window may ask for.
    fn pdf_password_shown(&self) -> Option<(usize, String)> {
        let over = self.show.is_some() || self.editor.is_some() || self.convert.is_some() || self.page_over();
        let i = self.viewing.filter(|_| !over)?;
        Some((i, self.files().get(i)?.path.clone()))
    }

    /// Opens, follows and closes the window with what the viewer shows: opened on a PDF whose
    /// loader said to ask (`pdf_password::asks`) and not cancelled while shown; the PDF read again
    /// with the password, closed when it opens, a wrong password said; closed when the viewer
    /// shows something else.
    fn pdf_password_follow(&mut self) {
        let shown = self.pdf_password_shown();
        let path = shown.as_ref().map(|(_, p)| p.as_str());
        if self.pdf.password_declined.as_deref() != path {
            self.pdf.password_declined = None;
        }
        let said = shown.as_ref().and_then(|(i, _)| self.full.get(i)).map(|r| r.as_ref().err().cloned());
        match (&mut self.pdf.password, said) {
            (Some(a), _) if Some(a.path.as_str()) != path => self.pdf.password = None,
            // Still being read.
            (Some(_), None) => {}
            (Some(a), Some(Some(e))) if asks(&e) => {
                if a.trying {
                    (a.trying, a.wrong, a.focus) = (false, e == WRONG, true);
                }
            }
            (Some(_), Some(_)) => self.pdf.password = None,
            (None, Some(Some(e))) if asks(&e) && self.pdf.password_declined.is_none() => {
                self.pdf.password = path.map(|p| Ask::new(p.to_string(), e == WRONG));
            }
            (None, _) => {}
        }
    }

    fn pdf_password_texts(&self, path: &str) -> Texts {
        let t = |id| self.i18n.t(id);
        let wrong = self.pdf.password.as_ref().is_some_and(|a| a.wrong);
        Texts {
            title: t("pdf-password-title"),
            name: Some(crate::source::name(path).to_string()),
            text: t("pdf-password-text"),
            note: t("password-note"),
            wrong: wrong.then(|| t("pdf-password-wrong")),
            field: t("crypt-password"),
            eye: t("crypt-show"),
            open: t("pdf-password-open"),
            cancel: t("delete-no"),
        }
    }

    /// The window, over the viewer.
    pub(crate) fn pdf_password_window(&mut self, ctx: &egui::Context) {
        self.pdf_password_follow();
        let Some(path) = self.pdf.password.as_ref().map(|a| a.path.clone()) else { return };
        let texts = self.pdf_password_texts(&path);
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, "pdf-password");
        let Some(ask) = self.pdf.password.as_mut() else { return };
        let field = Field { typed: &mut ask.typed, shown: &mut ask.shown, focus: &mut ask.focus, busy: ask.trying };
        let said = crate::password_form::draw(ctx, "pdf-password", &texts, field, keys);
        match said {
            Some(Said::Open) => self.pdf_password_try(),
            Some(Said::Cancel) => {
                self.pdf.password = None;
                self.pdf.password_declined = Some(path);
            }
            None => {}
        }
    }

    /// The password typed, given for the PDF shown, which is read again with it.
    fn pdf_password_try(&mut self) {
        let Some((index, path)) = self.pdf_password_shown() else { return };
        let Some(ask) = self.pdf.password.as_mut() else { return };
        let typed = Password::new(&std::mem::take(&mut ask.typed));
        ask.trying = true;
        crate::pdf_password::give((self.base.clone(), path.clone()), typed);
        log!("pdf: password given for {path}");
        self.full.remove(&index);
        if let Some(loader) = &self.loader {
            self.pending.insert(index);
            loader.load_full(self.generation, index, path.clone(), self.listed(&path), crate::view_memory::Wanted::of(true));
        }
    }
}

#[cfg(test)]
#[path = "pdf_password_view_tests.rs"]
mod tests;
