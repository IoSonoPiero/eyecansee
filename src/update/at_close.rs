//! What the red button of an update and Restart of the video engine start as EyeCanSee closes: the
//! helper that waits for its end, then installs the update (`update::apply`) or opens it again
//! (`update::restart`). The buttons only ask EyeCanSee to close: the helper starts once the close is
//! certain, in the last frame, after everything that can hold the close back. Started at the click,
//! it stayed there when the close was cancelled (a question about changes not saved, or a job under
//! way): it did its work at the next close, hours later, and a second click started another one
//! (audit P.1).

use eframe::egui;

use super::Ready;
use crate::App;

/// What the close is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Then {
    /// The update installed, and the new version opened.
    Update,
    /// EyeCanSee opened again.
    Restart,
}

/// What to start as EyeCanSee closes.
pub(crate) struct AtClose {
    /// Asked with a button, and the close it asked for still on its way.
    then: Option<Then>,
    /// What starts each helper; the tests count instead.
    update: fn(&Ready) -> Result<(), String>,
    pub(crate) restart: fn() -> Result<(), String>,
}

impl Default for AtClose {
    fn default() -> Self {
        Self { then: None, update: install, restart: super::restart }
    }
}

/// The file checked again, then its helper started.
fn install(ready: &Ready) -> Result<(), String> {
    super::check_file(ready)?;
    super::apply(ready)
}

impl App {
    /// EyeCanSee closes (`quit`), and `then` comes once it has.
    pub(crate) fn close_then(&mut self, ctx: &egui::Context, then: Then) {
        self.ending.at_close.then = Some(then);
        self.quit(ctx);
    }

    /// Every frame, first (`quit_held_back`): a close that was cancelled takes with it what it was
    /// for. EyeCanSee stays open, the button too, and the next close starts nothing by itself.
    pub(crate) fn at_close_held_back(&mut self) {
        if let Some(then) = self.ending.at_close.then
            && !self.close_on_its_way()
        {
            log!("{then:?}: the close was cancelled, nothing started");
            self.ending.at_close.then = None;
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
    pub(crate) fn start_as_it_closes(&mut self, ctx: &egui::Context) {
        let cancel = egui::ViewportCommand::CancelClose;
        if !ctx.input(|i| i.viewport().close_requested()) || ctx.viewport(|v| v.commands.contains(&cancel)) {
            return;
        }
        let Some((then, e)) = self.start_at_close() else { return };
        ctx.send_viewport_cmd(cancel);
        // The turn of the picture shown is asked about again at the next ✕.
        self.ending.quit_dropped_turn = false;
        match then {
            Then::Update => self.update_started(ctx, Err(e)),
            Then::Restart => self.restart_failed(e),
        }
    }

    /// EyeCanSee is closed (`closed`): what is still to start when no last frame was drawn (closed
    /// from the taskbar with the window minimized). Too late to stay open: an error is logged.
    pub(crate) fn start_once_closed(&mut self) {
        if let Some((then, e)) = self.start_at_close() {
            log!("{then:?}: ERROR {e}");
        }
    }

    /// Starts the helper that was asked for, if any, once only: why it did not start.
    fn start_at_close(&mut self) -> Option<(Then, String)> {
        let then = self.ending.at_close.then.take()?;
        let started = match then {
            Then::Update => self.update.as_ref().map_or(Ok(()), self.ending.at_close.update),
            Then::Restart => (self.ending.at_close.restart)(),
        };
        started.err().map(|e| (then, e))
    }
}

/// The helper itself started, in a real window.
#[cfg(all(test, target_os = "linux"))]
mod live;

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use eframe::egui::{Key, ViewportCommand};

    use super::Then;
    use crate::audit_family_1::{Harness, folder, own_folder, turned_middle};

    /// Helpers started (each test in a process of its own, `own_folder`).
    static STARTED: AtomicUsize = AtomicUsize::new(0);

    fn started() -> usize {
        STARTED.load(Ordering::Relaxed)
    }

    /// An update ready in `h`, its file made up; its helper counted, never started.
    fn ready(h: &mut Harness, name: &str) {
        h.app.update = Some(crate::update::tests::refused_ready(&folder(name, &[])));
        h.app.ending.at_close.update = |_| {
            STARTED.fetch_add(1, Ordering::Relaxed);
            Ok(())
        };
    }

    /// The red button, its file having passed the check of the click.
    fn click(h: &mut Harness) {
        let ctx = h.ctx.clone();
        h.app.update_started(&ctx, Ok(true));
        assert!(h.app.ending.at_close.then.is_some(), "the update not kept for the close");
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
            assert!(h.app.ending.at_close.then.is_none(), "still to be installed after Cancel");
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
            assert!(h.app.ending.at_close.then.is_some(), "the update lost with the question open");
            if keep {
                h.key(Key::Escape);
                h.frame(Vec::new());
                assert!(h.app.ending.at_close.then.is_none(), "still to be installed after Keep copying");
            }
        }
        h.key(Key::ArrowLeft);
        h.key(Key::Enter);
        for _ in 0..3 {
            h.frame(Vec::new());
        }
        assert!(h.app.ending.at_close.then.is_some(), "the update lost while the copy ends");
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
        assert!(h.app.ending.at_close.then.is_some(), "the update lost while the file is written");
        h.app.ending.quit_jobs.saved("", "made-up.png");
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
        assert!(h.app.ending.quitting.is_none() && h.app.ending.at_close.then.is_none(), "still closing");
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

    /// Restart of the video engine, the same: a close that was cancelled starts no second EyeCanSee,
    /// now or at the next ✕; one that comes starts it once; one that fails to start is said, and
    /// EyeCanSee stays open.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn p1_restart_only_as_it_closes() {
        if own_folder("update::at_close::tests::p1_restart_only_as_it_closes") {
            return;
        }
        let mut h = turned_middle("restart-cancelled");
        h.app.ending.at_close.restart = || {
            STARTED.fetch_add(1, Ordering::Relaxed);
            Ok(())
        };
        let (ctx, engine) = (h.ctx.clone(), crate::component::VIDEO.expect("an engine to download"));
        let restart = |h: &mut Harness| h.app.engine_click(&ctx, engine, crate::video_engine::Click::Restart);
        restart(&mut h);
        assert_eq!(h.app.ending.at_close.then, Some(Then::Restart));
        assert!(!h.close() && h.app.after_turn.is_some(), "the turned image not asked about");
        h.key(Key::Escape);
        h.frame(Vec::new());
        assert!(h.app.ending.at_close.then.is_none(), "still to be started after Cancel");
        h.app.turn = Default::default();
        h.app.settings.close_to_grid = false;
        assert!(h.close(), "the ✕ did not close");
        assert_eq!(started(), 0, "a second EyeCanSee started by a cancelled close");
        restart(&mut h);
        assert!(h.close(), "Restart did not close");
        assert_eq!(started(), 1, "closed without starting again");
        h.app.ending.at_close.restart = || Err("made up".into());
        restart(&mut h);
        assert!(!h.close(), "closed without starting again");
        assert_eq!(h.app.restart_error.as_deref(), Some("made up"), "the error not said");
    }
}
