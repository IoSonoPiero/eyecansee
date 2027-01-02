//! While an encryption that destroys the originals is under way (#19), from its start to its end, no
//! other job on files starts: one that read an original being written over would copy a ruined file,
//! and one that wrote on it could be destroyed with it. The entries and the buttons are greyed out as
//! during any other job (`tb-off-busy`), the keys say it in the status bar. An encryption that keeps
//! the originals, and a decryption, hold nothing back.

use eframe::egui;

use crate::App;
use crate::actions::Act;
use crate::browser::MenuItem;

/// Seconds the status bar keeps why.
const NOTE_SECS: f64 = 6.0;

impl Act {
    /// It reads or changes files, or opens the window or the page of a job that does. Not what only
    /// shows them, nor Cut and Copy, which only remember them until Paste.
    fn on_files(&self) -> bool {
        #[cfg(feature = "print")]
        if matches!(self, Act::Print) {
            return true;
        }
        #[cfg(feature = "pdf")]
        if matches!(self, Act::PdfPages(_) | Act::Ocr(_)) {
            return true;
        }
        matches!(
            self,
            Act::Paste(_)
                | Act::PasteNow(_)
                | Act::UndoFiles
                | Act::Delete(..)
                | Act::Restore(_)
                | Act::Rename(_)
                | Act::Batch(_)
                | Act::Resize(..)
                | Act::ResizeCustom(_)
                | Act::CopyMeta(_)
                | Act::Audio(..)
                | Act::ExportDrawings(_)
                | Act::ExportModel(_)
                | Act::Pages(..)
                | Act::Convert(_)
                | Act::Save
                | Act::Transform(..)
                | Act::RotateCrop(_)
                | Act::Edit(_)
                | Act::Duplicates(_)
                | Act::CopyText(..)
                | Act::CopyTextOther(_)
        )
    }
}

impl App {
    /// An encryption that destroys the originals is under way.
    pub(crate) fn originals_in_use(&self) -> bool {
        self.crypt.job.as_ref().is_some_and(|j| j.destroy)
    }

    /// Why `act` waits for that encryption; `None` when it can start.
    pub(crate) fn waits(&self, act: &Act) -> Option<String> {
        (self.originals_in_use() && act.on_files()).then(|| self.i18n.t("tb-off-busy"))
    }

    /// `act` waits: said in the status bar, and `true`.
    pub(crate) fn told_waits(&mut self, ctx: &egui::Context, act: &Act) -> bool {
        let Some(why) = self.waits(act) else { return false };
        log!("{act:?}: not while the originals are being destroyed");
        self.status.status_note = Some(why);
        self.status.note_until = Some(ctx.input(|i| i.time) + NOTE_SECS);
        true
    }

    /// The entries of a right-click menu, those that wait greyed out; a submenu with nothing left on too.
    pub(crate) fn waiting_items(&self, items: Vec<MenuItem>) -> Vec<MenuItem> {
        if !self.originals_in_use() {
            return items;
        }
        let one = |act: Act| match act {
            Act::Submenu(sub) => {
                let sub = self.waiting_items(sub);
                crate::browser::all_off(&sub).map_or(Act::Submenu(sub), Act::Off)
            }
            act => self.waits(&act).map_or(act, Act::Off),
        };
        items.into_iter().map(|item| item.map(|(label, keys, act)| (label, keys, one(act)))).collect()
    }
}

#[cfg(test)]
#[path = "crypt_wait_tests.rs"]
mod tests;
