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
        let now = ctx.input(|i| i.time);
        // The note of the same opening of the phone ("now open in EyeCanSee") stays, after it.
        let showing = self.status_note.take().filter(|_| self.note_until.is_some_and(|until| until > now));
        self.status_note = Some(note(&self.i18n, said) + &showing.map(|n| format!(" {n}")).unwrap_or_default());
        self.note_until = Some(now + crate::watch::NOTE_SECS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// C1: what the status bar says, in both languages: the news first, the name of one copy,
    /// how many for several; the removed ones before those cut short.
    #[test]
    fn c1_what_the_status_bar_says() {
        let removed = |n: &str| Tidied::Removed(format!("Internal storage/DCIM/{n}.mp4"));
        let cut = |n: &str| Tidied::CutShort(format!("Internal storage/DCIM/{n}.mp4"));
        let en = I18n::new("en");
        assert_eq!(note(&en, &[removed("a")]), "Cancelled copy removed from the phone: a.mp4.");
        assert_eq!(note(&en, &[removed("a"), removed("b")]), "2 cancelled copies removed from the phone.");
        assert_eq!(note(&en, &[cut("c"), removed("a")]), "Cancelled copy removed from the phone: a.mp4. Cancelled copy cut short, still on the phone: c.mp4.");
        let it = I18n::new("it");
        assert_eq!(note(&it, &[removed("a")]), "Copia annullata tolta dal telefono: a.mp4.");
        assert_eq!(note(&it, &[cut("c"), cut("d")]), "2 copie annullate rimaste a metà sul telefono.");
    }

    /// C1: a copy left removed from the phone open goes from the grid, and the status bar says so.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn c1_a_copy_removed_goes_from_the_grid() {
        if own_folder("phone_left::tests::c1_a_copy_removed_goes_from_the_grid") {
            return;
        }
        let mut h = Harness::new(&folder("c1-grid", &["a.png", "b.png"]));
        h.app.i18n = I18n::new("en");
        let gone = h.app.files()[0].path.clone();
        let base = h.app.base.clone();
        h.app.tx.send(Msg::At(base, Box::new(Msg::Deleted(gone.clone(), source::Deletion::Permanent, Ok(()))))).unwrap();
        h.app.tx.send(Msg::PhoneLeft(vec![Tidied::Removed(gone.clone())])).unwrap();
        h.frame(Vec::new());
        let files: Vec<_> = h.app.files().iter().map(|f| f.path.clone()).collect();
        assert!(!files.contains(&gone) && files.len() == 1, "{files:?}");
        let said = format!("Cancelled copy removed from the phone: {}.", source::name(&gone));
        assert_eq!(h.app.status_note.as_deref(), Some(said.as_str()));
        // On GNOME the same first listing of the phone says it was taken from the file manager:
        // both notes stay, the copy's first.
        let taken = h.app.i18n.t("status-taken-from-gvfs");
        h.app.status_note = Some(taken.clone());
        h.app.note_until = Some(h.ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
        h.app.tx.send(Msg::PhoneLeft(vec![Tidied::Removed(gone)])).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.status_note, Some(format!("{said} {taken}")));
    }
}
