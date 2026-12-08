//! The window that asks the password of a PDF shown in the viewer (PDFPW, #425), as the one of the
//! master password of the saved servers (`vault_page`): the field, Open and Cancel; a wrong
//! password said under the field, to try again. What the password does is `pdf_password`.
//!
//! It opens for the PDF the viewer shows, never for those read ahead around it, nor in the
//! slideshow or a page over the viewer. After Cancel the viewer says as before that the PDF is
//! protected by a password; the window opens again when the PDF is shown again.

use eframe::egui::{self, Key};

use crate::App;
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
    /// The field takes the keyboard at the next frame.
    focus: bool,
}

impl Ask {
    fn new(path: String, wrong: bool) -> Self {
        Ask { path, typed: String::new(), wrong, trying: false, focus: true }
    }
}

/// The window's texts, prepared before it is drawn.
struct Texts {
    title: String,
    text: String,
    open: String,
    cancel: String,
    wrong: Option<String>,
}

/// What the window's buttons and keys said in a frame.
enum Said {
    Open,
    Cancel,
}

impl App {
    /// The window is there (`confirm::answering`: its Enter and Esc in the Keys list).
    pub(crate) fn pdf_password_asking(&self) -> bool {
        self.pdf.password.is_some()
    }

    /// The PDF shown by the viewer, when nothing is over it: the one the window may ask for.
    fn pdf_password_shown(&self) -> Option<(usize, String)> {
        let over = self.show.is_some() || self.editor.is_some() || self.convert.is_some() || self.dup_page_shown();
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
        let file = crate::save_dialogs::md(crate::source::name(path));
        let wrong = self.pdf.password.as_ref().is_some_and(|a| a.wrong);
        Texts {
            title: t("pdf-password-title"),
            text: self.i18n.t_args("pdf-password-text", &[("file", &file)]),
            open: t("pdf-password-open"),
            cancel: t("delete-no"),
            wrong: wrong.then(|| t("pdf-password-wrong")),
        }
    }

    /// The window, over the viewer.
    pub(crate) fn pdf_password_window(&mut self, ctx: &egui::Context) {
        self.pdf_password_follow();
        let Some(path) = self.pdf.password.as_ref().map(|a| a.path.clone()) else { return };
        let texts = self.pdf_password_texts(&path);
        let keys = crate::confirm::answer(ctx, &mut self.key_answer, "pdf-password");
        let Some(ask) = self.pdf.password.as_mut() else { return };
        let said = draw(ctx, ask, &texts, keys);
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

/// Draws the window; what was chosen. `keys`: Enter or Esc for the window on top.
fn draw(ctx: &egui::Context, ask: &mut Ask, texts: &Texts, keys: Option<bool>) -> Option<Said> {
    let mut said = ctx.input(|i| (i.key_pressed(Key::Escape) || keys == Some(false)).then_some(Said::Cancel));
    crate::ask_look::modal_at(ctx, "pdf-password", 420.0, |ui| {
        crate::theme::title(ui, texts.title.clone());
        crate::save_dialogs::notice_text(ui, &texts.text);
        ui.add_space(6.0);
        let field = ui.add_enabled(!ask.trying, egui::TextEdit::singleline(&mut ask.typed).password(true).desired_width(f32::INFINITY));
        // Asked again until the field has it: not in the pass that only measures a new window,
        // where the field is disabled, nor taken by the ← or → that showed the PDF (egui moves the
        // keyboard that way at the end of the frame, to a button of the toolbar under the window).
        if ask.focus && !ui.is_sizing_pass() {
            if field.has_focus() {
                ask.focus = false;
            } else {
                field.request_focus();
            }
        }
        if let Some(wrong) = &texts.wrong {
            crate::error_bar::inline(ui, wrong);
        }
        ui.add_space(8.0);
        let ready = !ask.typed.is_empty() && !ask.trying;
        let enter = keys == Some(true) || ui.input(|i| i.key_pressed(Key::Enter));
        ui.horizontal(|ui| {
            if ui.add_enabled(ready, egui::Button::new(texts.open.as_str())).clicked() || (enter && ready) {
                said = Some(Said::Open);
            }
            if ui.button(texts.cancel.as_str()).clicked() {
                said = Some(Said::Cancel);
            }
        });
    });
    said
}

#[cfg(test)]
#[path = "pdf_password_view_tests.rs"]
mod tests;
