//! The copies left to a phone after Cancel or "Close EyeCanSee" (#354, C1, `mtp::left`): looked
//! at after a listing of the phone, and what EyeCanSee removed, or found cut short, said in the
//! status bar.

use std::sync::mpsc::Sender;

use eframe::egui;

use crate::App;
use crate::i18n::I18n;
use crate::loader::Msg;
use crate::mtp::{Phone, Tidied};
use crate::source;

/// After a listing of `phone`, open at `base`: its copies left looked at (`Phone::tidy_left`).
/// Each one removed leaves the grid as a deletion does, and what was done is said.
pub(crate) async fn tidy(phone: &Phone, base: &str, tx: &Sender<Msg>, ctx: &egui::Context) {
    let said = phone.tidy_left().await;
    if said.is_empty() {
        return;
    }
    for t in &said {
        if let Tidied::Removed(path) = t {
            let _ = tx.send(Msg::At(base.to_string(), Box::new(Msg::Deleted(path.clone(), source::Deletion::Permanent, Ok(())))));
        }
    }
    let _ = tx.send(Msg::PhoneLeft(said));
    ctx.request_repaint();
}

/// The words of the status bar for what was done: the copies removed, then those cut short; the
/// name of one, or how many.
pub(crate) fn note(i18n: &I18n, said: &[Tidied]) -> String {
    let (removed, cut): (Vec<&Tidied>, Vec<&Tidied>) = said.iter().partition(|t| matches!(t, Tidied::Removed(_)));
    let part = |id: &str, these: &[&Tidied]| {
        let name = these.first().map(|t| match t {
            Tidied::Removed(p) | Tidied::CutShort(p) => source::name(p),
        })?;
        Some(crate::save_dialogs::plain(&i18n.t_args(id, &[("n", &these.len().to_string()), ("name", name)])))
    };
    [part("phone-left-removed", &removed), part("phone-left-cut-short", &cut)].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

impl App {
    /// Copies left to the phone, removed or found cut short (`tidy`): said in the status bar.
    pub(crate) fn on_phone_left(&mut self, ctx: &egui::Context, said: &[Tidied]) {
        log!("copies left to the phone: {said:?}");
        self.status_note = Some(note(&self.i18n, said));
        self.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
    }
}
