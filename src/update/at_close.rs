//! The red button of an update, up to the helper that installs it (`update::apply`). The button only
//! asks EyeCanSee to close: the helper starts once the close is certain, in the last frame, after
//! everything that can hold the close back. Started at the click, it stayed there when the close
//! was cancelled (a question about changes not saved, or a job under way): it installed the update
//! at the next close, hours later, and a second click started another one (audit P.1).

use eframe::egui;

use super::Ready;
use crate::App;

/// An update to install as EyeCanSee closes.
pub(crate) struct AtClose {
    /// Asked with the red button, and the close it asked for still on its way.
    wanted: bool,
    /// What starts the helper: `update::apply`; the tests count instead.
    start: fn(&Ready) -> Result<(), String>,
}

impl Default for AtClose {
    fn default() -> Self {
        Self { wanted: false, start: super::apply }
    }
}

impl App {
    /// The red button: EyeCanSee closes (`quit`), and the update is installed once it has.
    pub(crate) fn update_and_quit(&mut self, ctx: &egui::Context) {
        self.ending.update.wanted = true;
        self.quit(ctx);
    }

    /// Every frame, first (`quit_held_back`): a close that was cancelled takes the update with it.
    /// EyeCanSee stays open, the red button too, and the next close installs nothing by itself.
    pub(crate) fn update_held_back(&mut self) {
        if self.ending.update.wanted && !self.close_on_its_way() {
            log!("update: the close was cancelled, nothing installed");
            self.ending.update.wanted = false;
        }
    }

    /// The close of `quit` has still to come: sent, or waiting for a question or for the end of a job.
    fn close_on_its_way(&self) -> bool {
        let e = &self.ending;
        let copy = e.quit_phone.asking.is_some() || e.quit_after_transfer && self.transfer.is_some();
        let convert = e.quit_convert.asking || e.quit_convert.answered;
        e.quitting.is_some() || copy || convert || e.quit_jobs.waits() || self.undo_quit_waits()
    }

    /// Every frame, last, once all that can hold the close back has drawn: with the ✕ in this frame
    /// and no `CancelClose` sent, eframe closes the window after it, so the helper starts now. If it
    /// does not start, the close is held back here: EyeCanSee stays open and says why.
    pub(crate) fn update_as_it_closes(&mut self, ctx: &egui::Context) {
        let cancel = egui::ViewportCommand::CancelClose;
        if !ctx.input(|i| i.viewport().close_requested()) || ctx.viewport(|v| v.commands.contains(&cancel)) {
            return;
        }
        if let Err(e) = self.start_update() {
            ctx.send_viewport_cmd(cancel);
            // The turn of the picture shown is asked about again at the next ✕.
            self.ending.quit_dropped_turn = false;
            self.update_started(ctx, Err(e));
        }
    }

    /// EyeCanSee is closed (`closed`): the update still to be installed when no last frame was drawn
    /// (closed from the taskbar with the window minimized). Too late to stay open: an error is logged.
    pub(crate) fn update_once_closed(&mut self) {
        if let Err(e) = self.start_update() {
            log!("update: ERROR {e}");
        }
    }

    /// Starts the helper, if the update was asked for: once only.
    fn start_update(&mut self) -> Result<(), String> {
        match &self.update {
            Some(ready) if std::mem::take(&mut self.ending.update.wanted) => (self.ending.update.start)(ready),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use eframe::egui::{Key, ViewportCommand};

    use crate::audit_family_1::{Harness, folder, own_folder, turned_middle};

    /// Helpers started (each test in a process of its own, `own_folder`).
    static STARTED: AtomicUsize = AtomicUsize::new(0);

    fn started() -> usize {
        STARTED.load(Ordering::Relaxed)
    }

    /// An update ready in `h`, its file made up; its helper counted, never started.
    fn ready(h: &mut Harness, name: &str) {
        h.app.update = Some(crate::update::tests::refused_ready(&folder(name, &[])));
        h.app.ending.update.start = |_| {
            STARTED.fetch_add(1, Ordering::Relaxed);
            Ok(())
        };
    }

    /// The red button, its file having passed the check of the click.
    fn click(h: &mut Harness) {
        let ctx = h.ctx.clone();
        h.app.update_started(&ctx, Ok(true));
        assert!(h.app.ending.update.wanted, "the update not kept for the close");
    }

    /// Audit P.1: the red button, then Cancel to the question about the changes, twice. The helper
    /// started at each click, and both waited for the next close. None starts until EyeCanSee
    /// closes, a later ✕ alone installs nothing, and the button pressed again starts one.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn p1_a_cancelled_close_leaves_no_helper() {
        if own_folder("update::at_close::tests::p1_a_cancelled_close_leaves_no_helper") {
            return;
        }
        let mut h = turned_middle("update-cancelled");
        ready(&mut h, "update-cancelled-file");
        for _ in 0..2 {
            click(&mut h);
            assert!(!h.close() && h.app.after_turn.is_some(), "the turned image not asked about");
            assert_eq!(started(), 0, "a helper started with the question open");
            h.key(Key::Escape);
            h.frame(Vec::new());
            assert!(!h.app.ending.update.wanted, "still to be installed after Cancel");
            assert!(h.app.update.is_some(), "the red button gone");
        }
        // The changes dropped, the ✕ of the user closes EyeCanSee: no update nobody asked for.
        h.app.turn = Default::default();
        h.app.settings.close_to_grid = false;
        assert!(h.close(), "the ✕ did not close");
        assert_eq!(started(), 0, "the update of a cancelled close installed later");
        click(&mut h);
        assert!(h.close(), "the red button did not close");
        assert_eq!(started(), 1);
        h.app.closed();
        assert_eq!(started(), 1, "a second helper at the end");
    }

    /// The close that waits for a copy keeps the update: "Keep copying" drops it, "Close EyeCanSee"
    /// installs it once the copy has let go, many frames later.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn p1_the_update_waits_for_a_copy() {
        if own_folder("update::at_close::tests::p1_the_update_waits_for_a_copy") {
            return;
        }
        crate::mtp::stay();
        let mut h = Harness::new(&folder("update-copy", &["a.png"]));
        ready(&mut h, "update-copy-file");
        let p = std::sync::Arc::new(crate::transfer::Progress::default());
        h.app.transfer = Some((p, false, h.app.base.clone(), format!("{}dest/", h.app.dir)));
        for keep in [true, false] {
            click(&mut h);
            assert!(!h.close() && h.app.ending.quit_phone.asking.is_some(), "the copy not asked about");
            for _ in 0..3 {
                h.frame(Vec::new());
            }
            assert!(h.app.ending.update.wanted, "the update lost with the question open");
            if keep {
                h.key(Key::Escape);
                h.frame(Vec::new());
                assert!(!h.app.ending.update.wanted, "still to be installed after Keep copying");
            }
        }
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(h.app.ending.update.wanted, "the update lost while the copy ends");
        h.app.tx.send(crate::loader::Msg::Pasted(Vec::new(), Err(("error-cancelled", String::new())))).unwrap();
        h.until(|a| a.transfer.is_none(), "the copy let go");
        assert!(h.commands.contains(&ViewportCommand::Close), "no close at the end of the copy");
        assert_eq!(started(), 0, "a helper started before the close");
        assert!(h.close(), "the close held back");
        assert_eq!(started(), 1, "closed without installing the update");
    }

    /// The same for a Save as… under way and the changes of the editor: the update goes through
    /// the wait of each, and is installed with the close.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn p1_the_update_waits_for_a_save_and_the_editor() {
        if own_folder("update::at_close::tests::p1_the_update_waits_for_a_save_and_the_editor") {
            return;
        }
        let mut h = Harness::new(&folder("update-save", &["a.png"]));
        ready(&mut h, "update-save-file");
        let save = crate::quit_jobs::SaveAs { path: "made-up.png".into(), ..Default::default() };
        h.app.ending.quit_jobs.saves.push(save);
        click(&mut h);
        assert!(!h.close() && h.app.ending.quit_jobs.asking, "the Save as… not asked about");
        h.frame(Vec::new());
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(h.app.ending.update.wanted, "the update lost while the file is written");
        h.app.ending.quit_jobs.saved("made-up.png");
        h.frame(Vec::new());
        assert!(h.commands.contains(&ViewportCommand::Close), "no close once the file was written");
        assert!(h.close(), "the close held back");
        assert_eq!(started(), 1, "closed without installing the update");

        let mut h = Harness::new(&folder("update-editor", &["a.png"]));
        ready(&mut h, "update-editor-file");
        let a = h.app.files()[0].path.clone();
        h.app.open_editor(Some(a), crate::edit_page::Tool::Select);
        h.until(|a| a.editor.as_ref().is_some_and(crate::edit_page::Window::read), "the editor's picture read");
        h.frame(Vec::new());
        click(&mut h);
        assert!(!h.close() && h.app.editor.is_none(), "the editor did not close first");
        h.until(|a| a.ending.quit_after_editor.is_none(), "the editor closed");
        assert_eq!(started(), 1, "a helper started before the close");
        assert!(h.close(), "the close after the editor held back");
        assert_eq!(started(), 2, "closed without installing the update");
    }

    /// The helper does not start: EyeCanSee stays open and says it, as when it started at the click.
    /// `update::apply` itself, on a file changed while the question was open: refused, its button gone.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn p1_no_helper_and_eyecansee_stays_open() {
        if own_folder("update::at_close::tests::p1_no_helper_and_eyecansee_stays_open") {
            return;
        }
        let mut h = Harness::new(&folder("update-refused", &["a.png"]));
        h.app.update = Some(crate::update::tests::refused_ready(&folder("update-refused-file", &[])));
        // Its one look again already made: the test asks nothing to the network.
        crate::update::again_after_refusal();
        click(&mut h);
        assert!(!h.close(), "closed without installing the update");
        assert!(h.app.error.is_some() && h.app.update.is_none(), "the refusal not said");
        h.frame(Vec::new());
        assert!(h.app.ending.quitting.is_none() && !h.app.ending.update.wanted, "still closing");
        assert!(h.close(), "the next ✕ held back");
    }

    /// The window closed with no last frame drawn (minimized): the update is still installed.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn p1_closed_without_a_last_frame() {
        if own_folder("update::at_close::tests::p1_closed_without_a_last_frame") {
            return;
        }
        let mut h = Harness::new(&folder("update-minimized", &["a.png"]));
        ready(&mut h, "update-minimized-file");
        click(&mut h);
        h.app.closed();
        assert_eq!(started(), 1, "closed without installing the update");
    }
}
