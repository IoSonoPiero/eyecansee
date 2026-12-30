//! The originals of a destruction cut short that are still there at a start (`crypt::Remaining`, #19),
//! told in a window at the grid. Those under a hidden name, which the start could not delete: at each
//! start while they are there; Later, the highlighted button, leaves them and their note for the next
//! one. Those whose turn had not come, under their own names: Keep them, highlighted, and nothing is
//! asked again. Delete for good… asks again, in red, and deletes them. Those that may be the only copy
//! left, their encrypted file gone or not whole, have a window of their own that says so. The files are
//! looked at and deleted away from the window: their disk may not answer.

use eframe::egui;

use crate::App;
use crate::ask_look::{Ask, Sign};
use crate::crypt::{Left, Remaining};
use crate::i18n::I18n;
use crate::loader::Msg;
use crate::notice_list::item;
use crate::save_dialogs::md;

const ID: &str = "crypt-start";
const DELETE_ID: &str = "crypt-start-delete";

#[derive(Default)]
pub(crate) struct State {
    /// Found at the start, until the grid is in front with nothing over it.
    waiting: Vec<Remaining>,
    /// One window for each, the first one open: never empty lists.
    windows: Vec<Vec<Remaining>>,
    /// Delete for good… of the first window asks.
    deleting: bool,
}

impl State {
    pub(crate) fn found(&mut self, left: Vec<Remaining>) {
        log!("crypt: {} originals of a destruction cut short to ask about", left.len());
        self.waiting.extend(left);
    }

    /// The windows: first those under a hidden name, then those whose turn had not come; of each,
    /// those that may be the only copy left apart, after the others.
    fn open(&mut self) {
        let mut windows: [Vec<Remaining>; 4] = Default::default();
        for one in std::mem::take(&mut self.waiting) {
            windows[2 * usize::from(one.unreached()) + usize::from(one.alone())].push(one);
        }
        self.windows.extend(windows.into_iter().filter(|w| !w.is_empty()));
    }
}

/// The title of the window of `n` files, and of the message of `n` that are still there.
pub(crate) fn title(i18n: &I18n, n: usize) -> String {
    i18n.t_args("crypt-start-title", &[("n", &n.to_string())])
}

/// Whether the window of `files` is of those whose turn had not come.
fn unreached(files: &[Remaining]) -> bool {
    files.iter().any(Remaining::unreached)
}

/// The text of the window of `files` (Markdown). That they may be the only copies is said before
/// where they are: under a long list, or in a small window, it was out of sight as it opened.
fn said(i18n: &I18n, files: &[Remaining]) -> String {
    let n = files.len().to_string();
    let t = |id| i18n.t_args(id, &[("n", &n)]);
    let paths: Vec<String> = files.iter().map(|f| item(&f.path.to_string_lossy())).collect();
    let paths = if let [one] = paths.as_slice() { one.clone() } else { paths.iter().map(|p| format!("- {p}")).collect::<Vec<_>>().join("\n") };
    let left = t(if unreached(files) { "crypt-start-unreached" } else { "crypt-start-left" });
    let (what, still) = crate::ask_look::lead(&left);
    let alone = if files.iter().any(Remaining::alone) {
        format!("{}\n\n", t("crypt-start-alone"))
    } else if unreached(files) {
        String::new()
    } else {
        // Cut short while it was written over it is no whole file any more (D501); without its encrypted
        // file there is none to trust.
        format!("{}\n\n", t("crypt-start-half"))
    };
    format!("{what}\n\n{alone}{still}\n\n{paths}")
}

/// `human::size`; under 1 KB the bytes, as in the metadata panel: "0 KB" said a file with nothing in it.
fn size(i18n: &I18n, bytes: u64) -> String {
    if bytes < 1024 { format!("{bytes}{}{}", crate::human::NBSP, crate::human::bytes_word(i18n, bytes)) } else { crate::human::size(i18n, bytes) }
}

/// The question before `files` are deleted, the one of every deletion for good; it says again that
/// they may be the only copies.
fn asked(i18n: &I18n, files: &[Remaining]) -> String {
    let size = size(i18n, files.iter().map(|f| f.len).sum());
    let n = files.len().to_string();
    let text = match files {
        [one] => i18n.t_args("delete-confirm-permanent", &[("name", &md(&one.path.file_name().unwrap_or_default().to_string_lossy())), ("size", &size)]),
        _ => i18n.t_args("delete-confirm-many-permanent", &[("n", &n), ("size", &size), ("folders", "")]),
    };
    if files.iter().any(Remaining::alone) { format!("{text}\n\n**{}.**", i18n.t_args("crypt-start-only", &[("n", &n)])) } else { text }
}

impl App {
    /// The end of the tidying of the start (`crypt::tidy`), if there is one, waited for on a thread.
    pub(crate) fn crypt_left_at_start(&self, ctx: &egui::Context) {
        let Some(tidying) = crate::crypt::tidying() else {
            #[cfg(test)]
            tests::FOLLOWED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            return;
        };
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::logging::spawn_named("crypt-left", move || {
            if let Ok(left) = tidying.join()
                && !left.is_empty()
            {
                let _ = tx.send(Msg::OriginalsLeft(left));
                ctx.request_repaint();
            }
            #[cfg(test)]
            tests::FOLLOWED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
    }

    /// At the end of every frame: the first window opens once the grid is in front with nothing over
    /// it, after the other windows of the start, the versions kept (`kept_start_later`) too, with
    /// those being sent.
    pub(crate) fn crypt_left_later(&mut self, ctx: &egui::Context) {
        if self.crypt.left.waiting.is_empty() || self.first_start.is_some() || self.kept_start.to_come() || !self.saving.is_empty() || !self.grid_in_front() || self.over_the_grid(ctx) || ctx.memory(|m| m.top_modal_layer()).is_some() {
            return;
        }
        self.crypt.left.open();
        ctx.request_repaint();
    }

    /// One of the windows is open (`confirm::answering`): hidden while something else is in front (a
    /// file opened by another start of EyeCanSee).
    pub(crate) fn crypt_left_asking(&self) -> bool {
        !self.crypt.left.windows.is_empty() && self.notice.is_none() && self.grid_in_front()
    }

    pub(crate) fn crypt_left_windows(&mut self, ctx: &egui::Context) {
        if !self.crypt_left_asking() {
            return;
        }
        if self.crypt.left.deleting { self.crypt_left_delete(ctx) } else { self.crypt_left_window(ctx) }
    }

    fn crypt_left_window(&mut self, ctx: &egui::Context) {
        let i18n = &self.i18n;
        let files = &self.crypt.left.windows[0];
        let (title, text) = (title(i18n, files.len()), said(i18n, files));
        let keep = unreached(files);
        // Esc is Later, or Keep them; Enter presses the highlighted button (`confirm::buttons`).
        let esc = (crate::confirm::answer(ctx, &mut self.key_answer, ID) == Some(false)).then_some(1);
        let labels = [(i18n.t("menu-delete-permanent"), true), (if keep { i18n.t_args("crypt-start-keep", &[("n", &files.len().to_string())]) } else { i18n.t("kept-start-later") }, true)];
        let pressed = crate::ask_look::modal(ctx, ID, |ui| {
            crate::ask_look::told(ui, Some(Sign::Warning), &title, &text, 1.0, &mut |ui| crate::ask_look::words(ui, &text, true, true));
            crate::ask_look::buttons(ui, ID, &labels, 1, &[])
        });
        match pressed.or(esc) {
            Some(0) => self.crypt.left.deleting = true,
            Some(_) => {
                let files = self.crypt.left.windows.remove(0);
                if keep {
                    crate::logging::spawn_named("crypt-left", move || crate::crypt::keep(&files));
                } else {
                    log!("crypt: {} originals left for the next start", files.len());
                }
            }
            None => {}
        }
    }

    /// Delete for good…: asked again, on Cancel, which goes back to the window.
    fn crypt_left_delete(&mut self, ctx: &egui::Context) {
        let i18n = &self.i18n;
        let esc = crate::confirm::answer(ctx, &mut self.key_answer, DELETE_ID).and_then(|yes| (!yes).then_some(false));
        let ask = Ask::warning(i18n.t("delete-title-permanent"), asked(i18n, &self.crypt.left.windows[0])).red();
        let Some(yes) = crate::confirm::yes_no(ctx, DELETE_ID, ask, i18n.t("delete-yes"), true, i18n.t("delete-no"), esc, true) else { return };
        self.crypt.left.deleting = false;
        if !yes {
            return;
        }
        let files = self.crypt.left.windows.remove(0);
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        crate::logging::spawn_named("crypt-left", move || {
            let kept: Vec<_> = files.iter().filter_map(|f| f.delete().err().map(|why| (f.path.clone(), why))).collect();
            if !kept.is_empty() {
                let _ = tx.send(Msg::OriginalsKept(kept));
                ctx.request_repaint();
            }
        });
    }

    /// Some of those to delete are still there: told, with their note for the next start.
    pub(crate) fn on_originals_kept(&mut self, kept: &[(std::path::PathBuf, Left)]) {
        // Without their own names, which the note does not have either.
        log!("crypt: originals not deleted: {:?}", kept.iter().map(|(_, why)| why).collect::<Vec<_>>());
        self.tell_notice(crate::crypt_said::still_there(&self.i18n, kept));
    }
}

#[cfg(test)]
#[path = "crypt_left_tests.rs"]
mod tests;
