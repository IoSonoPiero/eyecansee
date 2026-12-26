//! The close Plasma asks every window for as the session ends (log out, shut down, restart): it
//! comes as the window's ✕ does. With "goes back to the grid" on it closed only the page in front,
//! and the session waited two minutes for EyeCanSee, still open (USCSES). So a ✕ that would only go
//! a step back first asks Plasma's session manager, ksmserver, whether the session is ending: it
//! says so about 0.1 s before the close comes, and no more once the log out is cancelled (measured
//! on Plasma 6). If it is, the close is as File > Quit from any page: what is not saved is asked
//! about, a file being saved is waited for. No answer, or no ksmserver (GNOME, Windows, a Flatpak
//! not allowed to talk to it): a ✕ as any other.

use eframe::egui;

use crate::App;

/// Part of `App` (`Ending`).
pub(crate) struct Session {
    /// Whether the session is ending; `None`: no answer. The tests answer instead, and by
    /// themselves never ask the desktop they run on.
    pub(crate) ends: fn() -> Option<bool>,
}

impl Default for Session {
    fn default() -> Self {
        Self { ends: if cfg!(test) { || None } else { ends } }
    }
}

impl App {
    /// The ✕ in this frame (`quit_held_back`): marked as the close of `quit` when the session is
    /// ending. The mark goes as that one does, so a ✕ after a log out cancelled goes a step back
    /// again. No second close comes: what is typed or dragged in the editor does not take this one.
    pub(super) fn close_of_the_session(&mut self, ctx: &egui::Context) {
        if !self.x_goes_back() || (self.ending.session.ends)() != Some(true) {
            return;
        }
        log!("close: the session is ending, EyeCanSee closes from any page");
        self.ending.quitting = Some(ctx.cumulative_frame_nr());
        if let Some(w) = &mut self.editor {
            w.escape();
            ctx.memory_mut(|m| m.stop_text_input());
        }
    }
}

/// The longest the window waits for the answer, the connection to the bus too: it comes in less than
/// 10 ms.
#[cfg(target_os = "linux")]
const LIMIT: std::time::Duration = std::time::Duration::from_millis(200);

fn ends() -> Option<bool> {
    #[cfg(target_os = "linux")]
    if on_plasma(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()) {
        return within(LIMIT, || {
            let answer = tokio::runtime::Builder::new_current_thread().build().map_err(|e| e.to_string()).and_then(|rt| rt.block_on(shutting_down()).map_err(|e| e.to_string()));
            log!("close: is the session ending, says ksmserver: {answer:?}");
            answer.ok()
        });
    }
    None
}

/// Whether `desktop` (`XDG_CURRENT_DESKTOP`) is Plasma: on any other the ✕ asks nothing, so waits for
/// nothing.
#[cfg(target_os = "linux")]
fn on_plasma(desktop: &str) -> bool {
    desktop.split(':').any(|d| d == "KDE")
}

/// The answer to `question`, asked on a thread of its own: a bus that does not answer holds that
/// thread, not the window.
#[cfg(target_os = "linux")]
fn within(limit: std::time::Duration, question: impl FnOnce() -> Option<bool> + Send + 'static) -> Option<bool> {
    let (tx, rx) = std::sync::mpsc::channel();
    crate::logging::spawn_named("session-ending", move || {
        let _ = tx.send(question());
    });
    rx.recv_timeout(limit).ok().flatten()
}

/// Asked to ksmserver, never started for it.
#[cfg(target_os = "linux")]
async fn shutting_down() -> zbus::Result<bool> {
    let conn = zbus::Connection::session().await?;
    let server = zbus::Proxy::new(&conn, "org.kde.ksmserver", "/KSMServer", "org.kde.KSMServerInterface").await?;
    let answer: Option<bool> = server.call_with_flags("isShuttingDown", zbus::proxy::MethodFlags::NO_AUTO_START, &()).await?;
    Ok(answer == Some(true))
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Key, ViewportCommand};

    use crate::audit_family_1::{Harness, own_folder, turned_middle};
    use crate::save_dialogs::After;
    use crate::window_close::tests::viewer;

    /// Frames with no ✕: EyeCanSee stays open, the mark of the close gone.
    #[track_caller]
    fn open(h: &mut Harness) {
        for _ in 0..3 {
            h.frame(Vec::new());
            assert!(!h.commands.contains(&ViewportCommand::Close), "closing");
        }
        assert!(h.app.ending.quitting.is_none(), "the mark stayed");
    }

    /// Nothing to ask about: closed from the viewer, and from Save as… over it, at once.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_session_ends_over_the_viewer() {
        if own_folder("window_close::session::tests::the_session_ends_over_the_viewer") {
            return;
        }
        for save_as in [false, true] {
            let mut h = viewer(&format!("session-viewer-{save_as}"));
            if save_as {
                h.app.act = Some(crate::actions::Act::Convert(None));
                h.frame(Vec::new());
                assert!(h.app.convert.is_some(), "Save as… not open");
            }
            h.app.ending.session.ends = || Some(true);
            assert!(h.close() && h.app.viewing.is_some(), "Save as… {save_as}: only the page closed, the session waits");
        }
    }

    /// The session not ending, no answer, and the tests' own default: the ✕ goes back to the grid.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_real_x_goes_back_to_the_grid() {
        if own_folder("window_close::session::tests::a_real_x_goes_back_to_the_grid") {
            return;
        }
        type Ends = fn() -> Option<bool>;
        let answers: [Option<Ends>; 3] = [Some(|| Some(false)), Some(|| None), None];
        for (n, answer) in answers.into_iter().enumerate() {
            let mut h = viewer(&format!("session-real-{n}"));
            if let Some(answer) = answer {
                h.app.ending.session.ends = answer;
            }
            assert!(!h.close() && h.app.viewing.is_none(), "{n}: not back to the grid");
            open(&mut h);
        }
    }

    /// Where the ✕ closes EyeCanSee anyway nothing is asked: from the grid, and with the option off.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn asked_only_for_a_step_back() {
        if own_folder("window_close::session::tests::asked_only_for_a_step_back") {
            return;
        }
        for grid in [false, true] {
            let mut h = viewer(&format!("session-unasked-{grid}"));
            h.app.ending.session.ends = || panic!("asked");
            if grid {
                h.key(Key::Escape);
                assert!(h.app.viewing.is_none(), "Esc did not leave the viewer");
            } else {
                h.app.settings.close_to_grid = false;
            }
            assert!(h.close(), "grid {grid}: held back");
        }
    }

    /// A Save being written: asked as over the grid, and closed by itself once the file is there (D399).
    /// "Keep saving" and the log out cancelled: a real ✕ goes back to the grid, the save going on.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_session_ends_during_a_save() {
        if own_folder("window_close::session::tests::the_session_ends_during_a_save") {
            return;
        }
        for cancelled in [false, true] {
            let mut h = turned_middle(&format!("session-save-{cancelled}"));
            let write = crate::save_dialogs::closing_tests::save_shown(&mut h);
            h.app.ending.session.ends = || Some(true);
            assert!(!h.close() && h.app.ending.quit_jobs.asking && h.app.viewing.is_some(), "closed over the save, or back to the grid");
            open(&mut h);
            assert!(h.app.ending.quit_jobs.asking, "the question gone");
            if cancelled {
                h.key(Key::Escape);
                h.app.ending.session.ends = || Some(false);
                assert!(!h.close() && !h.app.ending.quit_jobs.asking && h.app.viewing.is_none(), "a real ✕ not back to the grid");
                open(&mut h);
                write.go();
                h.until(|a| a.saving.is_empty(), "the save ended");
                open(&mut h);
                continue;
            }
            write.go();
            h.until(|a| a.ending.quitting.is_some(), "the close at the end of the save");
            assert!(h.app.saving.is_empty() && h.app.error.is_none(), "closing with {:?} still saved, error {:?}", h.app.saving, h.app.error);
            assert!(h.close(), "the close held back");
        }
    }

    /// A turned photo not saved: asked about, then EyeCanSee closes. Cancel and the log out
    /// cancelled: the next ✕ goes back to the grid, as always.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn the_session_ends_over_a_turned_photo() {
        if own_folder("window_close::session::tests::the_session_ends_over_a_turned_photo") {
            return;
        }
        let mut h = turned_middle("session-turned");
        h.app.ending.session.ends = || Some(true);
        assert!(!h.close() && matches!(h.app.after_turn, Some(After::Quit)), "not asked before closing: {:?}", h.app.after_turn);
        h.key(Key::Escape);
        open(&mut h);
        h.app.ending.session.ends = || Some(false);
        assert!(!h.close() && matches!(h.app.after_turn, Some(After::Close)), "a real ✕ after the log out cancelled: {:?}", h.app.after_turn);
        h.key(Key::Escape);
        open(&mut h);
        // Once more, and "Don't save", as its button does.
        h.app.ending.session.ends = || Some(true);
        assert!(!h.close());
        let after = h.app.after_turn.take().expect("not asked again");
        h.app.run_after(&h.ctx.clone(), after);
        assert!(h.close(), "the close after the answer held back");
    }

    /// Off Plasma nothing is asked, so nothing is waited for.
    #[test]
    #[cfg(target_os = "linux")]
    fn asked_on_plasma_only() {
        for (desktop, asked) in [("KDE", true), ("ubuntu:GNOME", false), ("XFCE", false), ("", false)] {
            assert_eq!(super::on_plasma(desktop), asked, "{desktop:?}");
        }
    }

    /// The answer, one that says nothing, and one that never comes: that one is not waited for.
    #[test]
    #[cfg(target_os = "linux")]
    fn no_answer_is_not_waited_for() {
        use super::within;
        use std::time::Duration;
        let long = Duration::from_secs(crate::test_wait::SECS);
        assert_eq!(within(long, || Some(true)), Some(true));
        assert_eq!(within(long, || None), None);
        let (go, never) = std::sync::mpsc::channel::<()>();
        assert_eq!(within(Duration::ZERO, move || never.recv().ok().map(|()| true)), None);
        drop(go);
    }
}
