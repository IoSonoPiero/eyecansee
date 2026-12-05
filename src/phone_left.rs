//! The copies left to a phone after Cancel or "Close EyeCanSee" (#354, C1, `mtp::left`): looked
//! at after a listing of the phone, and what EyeCanSee removed, or found cut short, said in a
//! box in the bottom right corner, where the copy's was, for `BOX_SECS` or until closed (C1V,
//! proposal B: the status bar alone went unnoticed, Piero 5/12), and in the status bar.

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

/// Seconds the box stays, from the last copy it tells of; longer while the pointer is over it.
pub(crate) const BOX_SECS: f64 = 20.0;
/// Seconds it stays after the pointer leaves it.
const HOVER_SECS: f64 = 3.0;

/// The box in the corner: what it tells of, and until when.
pub(crate) struct LeftBox {
    pub(crate) said: Vec<Tidied>,
    pub(crate) until: f64,
}

impl LeftBox {
    /// `said` at `now`: joined to the box up, if any, which then stays `BOX_SECS` more.
    pub(crate) fn joined(up: Option<LeftBox>, said: &[Tidied], now: f64) -> LeftBox {
        let mut all = up.map(|b| b.said).unwrap_or_default();
        all.extend(said.iter().filter(|t| !all.contains(t)).cloned().collect::<Vec<_>>());
        LeftBox { said: all, until: now + BOX_SECS }
    }

    /// The pointer over the box at `now`: it stays at least `HOVER_SECS` more, to be read.
    pub(crate) fn hovered(&mut self, now: f64) {
        self.until = self.until.max(now + HOVER_SECS);
    }
}

/// What was done, in Markdown (the names in bold): the copies removed, then those cut short; the
/// name of one, or how many. One sentence a line.
pub(crate) fn sentences(i18n: &I18n, said: &[Tidied]) -> Vec<String> {
    let (removed, cut): (Vec<&Tidied>, Vec<&Tidied>) = said.iter().partition(|t| matches!(t, Tidied::Removed(_)));
    let part = |id: &str, these: &[&Tidied]| {
        let name = these.first().map(|t| match t {
            Tidied::Removed(p) | Tidied::CutShort(p) => source::name(p),
        })?;
        Some(i18n.t_args(id, &[("n", &these.len().to_string()), ("name", &crate::save_dialogs::md(name))]))
    };
    [part("phone-left-removed", &removed), part("phone-left-cut-short", &cut)].into_iter().flatten().collect()
}

/// The words of the status bar for what was done (`sentences`), on one line.
pub(crate) fn note(i18n: &I18n, said: &[Tidied]) -> String {
    sentences(i18n, said).iter().map(|s| crate::save_dialogs::plain(s)).collect::<Vec<_>>().join(" ")
}

impl App {
    /// Copies left to the phone, removed or found cut short (`tidy`): said in the box in the
    /// corner, with those it already tells of, and in the status bar.
    pub(crate) fn on_phone_left(&mut self, ctx: &egui::Context, said: &[Tidied]) {
        log!("copies left to the phone: {said:?}");
        let now = ctx.input(|i| i.time);
        // The note of the same opening of the phone ("now open in EyeCanSee") stays, after it.
        let showing = self.status_note.take().filter(|_| self.note_until.is_some_and(|until| until > now));
        self.status_note = Some(note(&self.i18n, said) + &showing.map(|n| format!(" {n}")).unwrap_or_default());
        self.note_until = Some(now + crate::watch::NOTE_SECS);
        self.phone_left_box = Some(LeftBox::joined(self.phone_left_box.take(), said, now));
    }

    /// The box of the copies left, in the bottom right corner with the boxes of a work under way
    /// (above them, `box_keys`): the yellow triangle, the title, the sentences with the names in
    /// bold, and Close, which Tab reaches as Cancel of a copy. It goes by itself after `BOX_SECS`.
    pub(crate) fn phone_left_window(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let Some(b) = self.phone_left_box.as_ref() else { return };
        if now >= b.until {
            log!("copies left to the phone: the box gone by itself");
            self.phone_left_box = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((b.until - now).max(0.05)));
        let title = self.i18n.t_args("phone-left-title", &[("n", &b.said.len().to_string())]);
        let text = sentences(&self.i18n, &b.said).join("\n\n");
        let close_label = self.i18n.t("notice-close");
        let mut close = false;
        let shown = egui::Window::new(title)
            .id(egui::Id::unique("phone-left-window"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, crate::box_keys::offset(ctx, "phone-left"))
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.horizontal_top(|ui| {
                    crate::theme::warning_icon(ui, 28.0);
                    ui.vertical(|ui| crate::save_dialogs::notice_text(ui, &text));
                });
                // On a row of its own, at the right: the layout alone would take the whole height.
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let r = ui.button(close_label);
                        crate::box_keys::mark(&r);
                        close = r.clicked();
                    });
                });
            });
        if let Some(r) = shown {
            crate::box_keys::drawn(ctx, "phone-left", r.response.rect.height());
            if r.response.contains_pointer()
                && let Some(b) = self.phone_left_box.as_mut()
            {
                b.hovered(now);
            }
        }
        if close {
            log!("copies left to the phone: the box closed");
            self.phone_left_box = None;
        }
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

    /// C1V (proposal B): the sentences of the box, in both languages, with the names in bold
    /// (Markdown, a name's own `*` or `_` kept as they are); the status bar says the same without.
    #[test]
    fn c1v_what_the_box_says() {
        let removed = |n: &str| Tidied::Removed(format!("Internal storage/DCIM/{n}.mp4"));
        let cut = |n: &str| Tidied::CutShort(format!("Internal storage/DCIM/{n}.mp4"));
        let it = I18n::new("it");
        assert_eq!(sentences(&it, &[removed("VID_1")]), ["Copia annullata tolta dal telefono: **VID\\_1\\.mp4**."]);
        assert_eq!(sentences(&it, &[cut("c"), removed("a"), removed("b")]), ["**2** copie annullate tolte dal telefono.", "Copia annullata rimasta a metà sul telefono: **c\\.mp4**."]);
        assert_eq!(note(&it, &[cut("c"), removed("a"), removed("b")]), "2 copie annullate tolte dal telefono. Copia annullata rimasta a metà sul telefono: c.mp4.");
        assert_eq!(sentences(&I18n::new("en"), &[removed("a")]), ["Cancelled copy removed from the phone: **a\\.mp4**."]);
        assert_eq!(it.t_args("phone-left-title", &[("n", "1")]), "Copia annullata sul telefono");
        assert_eq!(it.t_args("phone-left-title", &[("n", "3")]), "Copie annullate sul telefono");
    }

    /// C1V (proposal B): the box stays `BOX_SECS` from the last copy it tells of; a copy said
    /// while it is up joins it (once), and the pointer over it keeps it to be read.
    #[test]
    fn c1v_the_box_joins_and_goes() {
        let a = Tidied::Removed("S/DCIM/a.mp4".into());
        let b = Tidied::CutShort("S/DCIM/b.mp4".into());
        let first = LeftBox::joined(None, std::slice::from_ref(&a), 10.0);
        assert_eq!((first.said.clone(), first.until), (vec![a.clone()], 10.0 + BOX_SECS));
        let mut both = LeftBox::joined(Some(first), &[a.clone(), b.clone()], 15.0);
        assert_eq!((both.said.clone(), both.until), (vec![a, b], 15.0 + BOX_SECS));
        both.hovered(16.0);
        assert_eq!(both.until, 15.0 + BOX_SECS, "a pointer early does not shorten it");
        both.hovered(15.0 + BOX_SECS - 1.0);
        assert_eq!(both.until, 15.0 + BOX_SECS - 1.0 + HOVER_SECS, "the pointer over it at the end keeps it");
    }

    /// C1: a copy left removed from the phone open goes from the grid, and the status bar says so.
    /// C1V (proposal B): the box in the corner says it too, a second time joined, and goes by
    /// itself.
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
        let told = |h: &Harness| h.app.phone_left_box.as_ref().map(|b| b.said.clone());
        assert_eq!(told(&h), Some(vec![Tidied::Removed(gone.clone())]), "the box of the copy removed");
        h.frame(Vec::new());
        assert!(h.app.phone_left_box.is_some(), "the box stays");
        // On GNOME the same first listing of the phone says it was taken from the file manager:
        // both notes stay, the copy's first.
        let taken = h.app.i18n.t("status-taken-from-gvfs");
        h.app.status_note = Some(taken.clone());
        h.app.note_until = Some(h.ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
        h.app.tx.send(Msg::PhoneLeft(vec![Tidied::Removed(gone.clone())])).unwrap();
        h.frame(Vec::new());
        assert_eq!(h.app.status_note, Some(format!("{said} {taken}")));
        assert_eq!(told(&h), Some(vec![Tidied::Removed(gone)]), "the same copy said once");
        h.app.phone_left_box.as_mut().unwrap().until = h.ctx.input(|i| i.time) - 1.0;
        h.frame(Vec::new());
        assert!(h.app.phone_left_box.is_none(), "the box gone by itself");
    }
}
