//! The window's ✕: what it closes. With "The window's ✕ goes back to the grid" on in the Options,
//! one step at a time (the editor, then the viewer, then EyeCanSee); off, EyeCanSee at once, from
//! any page, asking once about the changes not saved (decided on 2026-11-14). And what is done as
//! EyeCanSee ends (`at_exit`, moved out of `main.rs` on 2026-12-04, audit S3).

use eframe::egui;

use crate::App;

pub(crate) mod hidden;
#[cfg(target_os = "linux")]
pub(crate) mod log_out;
mod session;

/// The ✕ and the closes held back by a copy, a phone, a conversion or the editor: part of `App`
/// (moved out of `main.rs` on 2026-12-15, audit A.3).
#[derive(Default)]
pub(crate) struct Ending {
    /// Window closed during a copy: it closes when the copy has stopped.
    pub(crate) quit_after_transfer: bool,
    /// The ✕ while a phone copies by itself: its question, and its answer.
    pub(crate) quit_phone: crate::quit_phone::Quit,
    /// The ✕ during a conversion of videos or audio files: its question, and its answer (CC).
    pub(crate) quit_convert: crate::quit_convert::Quit,
    /// The ✕ during an export, a Save as…, a deletion, a print being prepared, a search for
    /// duplicates or a download: its question, and its answer (LL3, LL4).
    pub(crate) quit_jobs: crate::quit_jobs::Quit,
    /// "Don't save" before quitting: the turned picture stays as shown until the window goes,
    /// and the ✕ that follows does not ask again (a frame of the picture not turned showed first).
    pub(crate) quit_dropped_turn: bool,
    /// The window's ✕ over the editor with "goes back to the grid" off: EyeCanSee closes once the
    /// editor has (`window_close`); `Some(true)`: the editor asked about its changes.
    pub(crate) quit_after_editor: Option<bool>,
    /// The ✕ while a new master password is being set: EyeCanSee closes once it is (`quit_after_master`).
    pub(crate) quit_after_master: bool,
    /// EyeCanSee closes itself (`App::quit`), from this frame on: the close that egui gives back
    /// closes EyeCanSee from any page, as the ✕ with "goes back to the grid" off; dropped when
    /// the close is held back.
    pub(crate) quitting: Option<u64>,
    /// The update to install, or EyeCanSee to open again, as it closes.
    pub(crate) at_close: crate::update::at_close::AtClose,
    /// A close asked while the window is not shown (`hidden`).
    pub(crate) hidden: hidden::Hidden,
    /// EyeCanSee runs in its window (`app_start::run`) and is not ending yet: the first that ends it
    /// waits for the saves under way (`waits_for_saves`). Never in the tests, but where they set it.
    pub(crate) running: bool,
    /// The end has waited for saves under way, and they have ended (`waits_for_saves`): no frame has
    /// come to take them out of `App::saving`, and their phones are free (`at_exit`).
    pub(crate) saved_at_the_end: bool,
    /// Whether a ✕ is the end of the desktop's session (`session`).
    pub(crate) session: session::Session,
}

/// What is in front when the ✕ is clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Grid,
    Viewer,
    Editor,
}

/// What the ✕ closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Only the editor: the viewer (or the grid) under it stays.
    Editor,
    /// The viewer, back to the grid.
    Viewer,
    /// EyeCanSee.
    Quit,
}

/// The answer to the ✕: what closes, and whether a question about the changes not saved comes
/// first (one only: the editor's, or the viewer's for a turned image).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Close {
    pub step: Step,
    pub ask: bool,
}

/// The ✕ over `page`; `step_back`: the option in the Options; `changes`: changes not saved on that
/// page (the editor's drawing, or the viewer's turned image).
pub(crate) fn on_close(step_back: bool, page: Page, changes: bool) -> Close {
    let step = match (step_back, page) {
        (true, Page::Editor) => Step::Editor,
        (true, Page::Viewer) => Step::Viewer,
        _ => Step::Quit,
    };
    Close { step, ask: changes }
}

/// What Esc does in the viewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Esc {
    /// Leaves full screen, the viewer stays.
    LeaveFullScreen,
    /// Back to the grid.
    Viewer,
    /// EyeCanSee closes, as with the ✕ (which asks about a turned image not saved first).
    Quit,
    /// Nothing: Esc held down after leaving full screen does not close EyeCanSee too.
    Nothing,
}

/// Esc in the viewer (#320): `step_back`, the option in the Options, as the ✕; `full`: in full
/// screen, which it leaves first; `repeat`: the key held down.
pub(crate) fn on_esc(step_back: bool, full: bool, repeat: bool) -> Esc {
    match (full, step_back, repeat) {
        (true, ..) => Esc::LeaveFullScreen,
        (false, true, _) => Esc::Viewer,
        (false, false, false) => Esc::Quit,
        (false, false, true) => Esc::Nothing,
    }
}

/// What a double click does in the viewer (#349).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Double {
    /// Back to the grid (at full screen the window stays so, as up to 0.77.0).
    Grid,
    /// To full screen, as F11.
    EnterFullScreen,
    /// Out of full screen, the viewer stays.
    LeaveFullScreen,
    /// Nothing here: the double click is Measure's.
    Nothing,
}

/// A double click in the viewer: `to_full`, "Goes to full screen" chosen in the Options;
/// `full`: at full screen; `measuring`: Measure on, which keeps the double click (it closes an
/// area on a drawing).
pub(crate) fn on_double_click(to_full: bool, full: bool, measuring: bool) -> Double {
    match (measuring, to_full, full) {
        (true, ..) => Double::Nothing,
        (false, false, _) => Double::Grid,
        (false, true, false) => Double::EnterFullScreen,
        (false, true, true) => Double::LeaveFullScreen,
    }
}

impl App {
    /// The key shown beside "Back to the grid": Esc, unless Esc closes EyeCanSee from the viewer
    /// (the ✕ set to close it, #320); then Enter, which goes back in both cases.
    pub(crate) fn back_key(&self) -> String {
        if self.settings.close_to_grid { "Esc".into() } else { self.i18n.t("key-enter") }
    }

    /// What the ✕ does now, over the page in front; `changes`: on that page.
    pub(crate) fn on_close(&self, changes: bool) -> Close {
        let page = if self.editor.is_some() {
            Page::Editor
        } else if self.viewing.is_some() {
            Page::Viewer
        } else {
            Page::Grid
        };
        on_close(self.step_back(), page, changes)
    }

    /// The ✕ goes one step at a time: chosen in the Options, and not while EyeCanSee closes itself.
    pub(crate) fn step_back(&self) -> bool {
        self.settings.close_to_grid && self.ending.quitting.is_none()
    }

    /// The ✕ does not close EyeCanSee now, only the page in front: Save as… and the duplicates always,
    /// the pages of a PDF, the editor and the viewer with "goes back to the grid" on. What is being
    /// saved goes on. Not the second ✕ over a PDF being written, whose page waits for its end: it may
    /// never come.
    pub(crate) fn x_goes_back(&self) -> bool {
        #[cfg(feature = "pdf")]
        if self.pdf_pages_shown() {
            return self.step_back() && !self.pdf_pages_close_after();
        }
        let page = self.show.is_none() && (self.convert.is_some() || self.dup_page_shown());
        self.ending.quitting.is_none() && page || self.on_close(false).step != Step::Quit
    }

    /// EyeCanSee closes itself: at the end of a copy after "Close EyeCanSee" (CQ), after the
    /// editor or a turned image it waited for. egui gives the close back as a ✕ in the next frame,
    /// and that ✕ went one step back: over the viewer to the grid, EyeCanSee open (CQ2, Piero's
    /// test of 5/12). Marked, it closes EyeCanSee from any page, as the ✕ with the option off,
    /// still asking first about changes not saved.
    pub(crate) fn quit(&mut self, ctx: &egui::Context) {
        self.ending.quitting = Some(ctx.cumulative_frame_nr());
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Every frame, first (`asked`: the ✕ in this frame): the close of `quit` held back (Cancel to
    /// the question about the changes, the editor busy) drops the mark, so the next ✕ goes one
    /// step back again, and the next copy does not close EyeCanSee at its end. Kept in the frame
    /// of `quit` (egui may draw a frame twice, and the close comes in the next one), and while
    /// the close waits for a question, a save or the editor. The pages over the window read it
    /// (`theme::page_title`).
    pub(crate) fn quit_held_back(&mut self, ctx: &egui::Context, asked: bool) {
        if asked {
            self.close_of_the_session(ctx);
        }
        // Asked about a save being written: the question closes EyeCanSee by itself (`quit_jobs`).
        let saving = self.after_save.is_some() && !self.ending.quit_jobs.waits();
        let waiting = self.after_turn.is_some() || saving || self.save_ready.is_some() || self.ending.quit_after_editor.is_some() || self.ending.quit_after_master || self.pdf_pages_wait();
        let later = self.ending.quitting.is_some_and(|at| ctx.cumulative_frame_nr() > at);
        if later && !asked && !waiting {
            self.stays_open();
        }
        self.at_close_held_back();
        crate::theme::set_quitting(ctx, self.ending.quitting.is_some());
    }

    /// The close of `quit` held back: its mark dropped, and with it what would close EyeCanSee at the
    /// end of the next copy or of the next undo.
    pub(crate) fn stays_open(&mut self) {
        log!("close: held back, EyeCanSee stays open");
        self.ending.quitting = None;
        if self.transfer.is_none() {
            self.ending.quit_after_transfer = false;
        }
        self.files_undo.stay_open();
    }

    /// The ✕ over the pages of a PDF, held there; never without the PDFs.
    pub(crate) fn close_over_pdf_pages(&mut self, _ctx: &egui::Context) -> bool {
        #[cfg(feature = "pdf")]
        return self.pdf_pages_on_x(_ctx);
        #[cfg(not(feature = "pdf"))]
        false
    }

    /// The close waits for the pages of a PDF: a question, or a save.
    fn pdf_pages_wait(&self) -> bool {
        #[cfg(feature = "pdf")]
        return self.pdf_pages_quit_waits();
        #[cfg(not(feature = "pdf"))]
        false
    }

    /// The ✕ clicked over the editor with the option off (`quit_after_editor`): EyeCanSee closes
    /// once the editor has, after its question if it had changes; that question also covered the
    /// viewer's turned image (the editor started from it), so it is not asked again. Cancelled, or
    /// a save that failed, and the editor stays open: nothing more.
    pub(crate) fn quit_after_editor(&mut self, ctx: &egui::Context) {
        // Save as… over the editor would let the close of EyeCanSee through over the drawing not saved:
        // it goes, and the editor under it takes that close. Not one a job has held back already.
        let held = ctx.viewport(|v| v.commands.contains(&egui::ViewportCommand::CancelClose));
        if self.ending.quitting.is_some() && self.editor.is_some() && !held && ctx.input(|i| i.viewport().close_requested()) {
            self.convert = None;
        }
        let Some(asked) = self.ending.quit_after_editor else { return };
        match &self.editor {
            None => {
                self.ending.quit_after_editor = None;
                if asked {
                    self.turn = Default::default();
                }
                log!("close: editor closed, now EyeCanSee (asked {asked})");
                self.quit(ctx);
            }
            Some(w) if !w.on_the_way_out() => {
                log!("close: the editor stays open, EyeCanSee too");
                self.ending.quit_after_editor = None;
            }
            Some(_) => {}
        }
    }

    /// A new master password is being set, on its thread.
    fn setting_master(&self) -> bool {
        self.server_manager.as_ref().is_some_and(|f| f.setting.is_some())
    }

    /// The ✕ that would close EyeCanSee while a new master password is being set: held back, and
    /// EyeCanSee closes once it is (`quit_after_master`); whether it was. One not set would be known
    /// to nobody. Not the next ✕: the end waits for it then, as for a save (`save_end`).
    pub(crate) fn close_during_master(&mut self, ctx: &egui::Context) -> bool {
        let held = ctx.viewport(|v| v.commands.contains(&egui::ViewportCommand::CancelClose));
        if held || self.ending.quit_after_master || !self.setting_master() || self.editor.is_some() || self.x_goes_back() || !ctx.input(|i| i.viewport().close_requested()) {
            return false;
        }
        log!("close while the master password is being set: once it is");
        self.ending.quit_after_master = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        true
    }

    /// After the server manager's window is drawn: the master password waited for by the ✕ set,
    /// EyeCanSee closes; not set, the window says why, and EyeCanSee stays.
    pub(crate) fn quit_after_master(&mut self, ctx: &egui::Context) {
        if !self.ending.quit_after_master || self.setting_master() {
            return;
        }
        self.ending.quit_after_master = false;
        if self.server_manager.as_ref().is_none_or(|f| f.error.is_none()) {
            self.quit(ctx);
        }
    }

    /// The first of the end, before any wait for a save, as the system may end the process meanwhile: the
    /// settings of the close saved. No phone nor place a save is using is let go here.
    pub(crate) fn first_at_exit(&mut self) {
        // First: a start from now on must not hand its address to a copy closing (#192).
        self.single = Default::default();
        #[cfg(target_os = "linux")]
        log_out::closing();
        // Always saved, so if "remember" is chosen later there is already a folder.
        self.settings.last_location = self.last_place();
        self.end_configure();
        self.settings.save_at_exit();
    }

    /// EyeCanSee ends (`eframe::App::on_exit`), after `first_at_exit`: the phones let go, the player
    /// closed, the probe of HEIC stopped, the video copies removed, the copies of files opened from a phone or a server fitted
    /// to their space, and what a copy through this computer left removed.
    pub(crate) fn at_exit(&mut self) {
        crate::mtp::Phone::let_go_all();
        // After "Close EyeCanSee": the copies the phone goes on with, to remove later (#354).
        crate::mtp::at_exit();
        // The player first, so that mpv lets its files go before the copies are removed.
        self.video = None;
        crate::mpv::wait_closed(std::time::Duration::from_secs(2));
        // After the player, which may be reading from one. Not with a copy or a save still using its
        // phone; a save left by "Close anyway" is stopped first. One that ended while the end waited
        // for it is still in `saving`, and uses no phone any more.
        #[cfg(not(windows))]
        if self.transfer.is_none() {
            if self.ending.quit_jobs.given_up() {
                crate::mtp::Phone::stop_and_close_all(&self.rt);
            } else if self.saving.is_empty() || self.ending.saved_at_the_end {
                crate::mtp::Phone::close_all(&self.rt);
            }
        }
        // Out of libheif before the process closes it; its FFmpeg is killed within 0.1 s.
        crate::heic_write::stop_probe(std::time::Duration::from_secs(1));
        crate::video_read::forget_copies();
        crate::open_copy::at_exit();
        crate::transfer::remove_left(true);
    }
}

impl crate::App {
    /// The window is closed, or its Wayland connection was cut as the session ended, with no ✕ before
    /// it: the settings first, then the saves under way, what is still to start (`at_close`), `at_exit`,
    /// and the process ends in `END_LIMIT` at most.
    pub(crate) fn closed(&mut self) {
        log!("the window is closed");
        crate::save_lock::closing();
        self.first_at_exit();
        self.waits_for_saves();
        self.start_once_closed();
        self.at_exit();
        crate::process_end::within(END_LIMIT);
    }

    /// Before EyeCanSee ends: the saves under way are waited for (`save_end`), once, when it runs in
    /// its window and "Close anyway" has not given them up. After any other ✕ none is under way: it
    /// has waited for them (`quit_jobs::Job::Write`).
    pub(crate) fn waits_for_saves(&mut self) {
        if std::mem::take(&mut self.ending.running) && !self.ending.quit_jobs.given_up() {
            self.ending.saved_at_the_end = crate::save_end::any() && crate::save_end::wait();
        }
    }
}

/// How long what is dropped after `at_exit` may hold the process: mtp-rs waits there for the call a
/// phone is answering, which on Windows may take minutes (WPD's stall, #437). With a save too:
/// `waits_for_saves` comes before, and one still under way is past its limit or given up.
/// In the tests only a safety net: a busy computer took longer, and the test ended half way.
const END_LIMIT: std::time::Duration = std::time::Duration::from_secs(if cfg!(test) { 600 } else { 5 });

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// The viewer open on a.png, "The window's ✕ goes back to the grid" on, as at first.
    pub(crate) fn viewer(name: &str) -> Harness {
        let mut h = Harness::new(&folder(name, &["a.png"]));
        assert!(h.app.settings.close_to_grid, "the ✕ goes back to the grid, as at first");
        h.app.activate(0);
        h.until(|a| a.zoom_of == Some(0), "a.png shown");
        h
    }

    /// E.61: an address whose folder has not been read is not the last place, neither at the close nor
    /// while EyeCanSee runs: a password read as a port and a folder was written in the settings. Made
    /// up; nothing answers at port 1 of this computer.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn a_place_not_opened_is_not_the_last_one() {
        if own_folder("window_close::tests::a_place_not_opened_is_not_the_last_one") {
            return;
        }
        let mut h = Harness::new(&folder("last-place", &["a.png"]));
        h.until(|a| a.files().len() == 1, "the folder read");
        let ctx = h.ctx.clone();
        h.app.save_when_moved(&ctx);
        let (here, file) = (h.app.display(&h.app.dir), crate::settings::config_path("settings.json").unwrap());
        assert_eq!(h.app.settings.last_location.as_ref(), Some(&here), "a folder read is the last place");
        h.app.open_source(&ctx, "ftp://127.0.0.1:1/made-up-password@nas.invalid/");
        h.until(|a| a.base.starts_with("ftp://"), "the server's place");
        for read in [false, true] {
            if read {
                h.until(|a| matches!(a.listings.get(&a.dir), Some(Err(_))), "its folder not read");
            }
            h.app.save_when_moved(&ctx);
            assert_eq!(h.app.settings.last_location.as_ref(), Some(&here), "while it runs, answered: {read}");
            h.app.first_at_exit();
            let saved = std::fs::read_to_string(&file).unwrap();
            assert!(!saved.contains("made-up-password"), "at the close, answered: {read}: {saved}");
        }
    }

    /// CQ2: File > Quit from the viewer went back to the grid, EyeCanSee open: the close it sends
    /// came back as a ✕, which there goes one step back. It closes EyeCanSee.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn cq2_quit_from_the_menu_closes_eyecansee_over_the_viewer() {
        if own_folder("window_close::tests::cq2_quit_from_the_menu_closes_eyecansee_over_the_viewer") {
            return;
        }
        let mut h = viewer("quit-menu-viewer");
        h.app.act = Some(crate::actions::Act::Quit);
        h.frame(Vec::new());
        assert!(h.commands.contains(&egui::ViewportCommand::Close), "File > Quit sent no close");
        assert!(h.close(), "the close of File > Quit held back over the viewer");
        assert!(h.app.viewing.is_some(), "File > Quit closed the viewer");
    }

    /// CQ2: the red button of the update over the viewer: the update is installed once EyeCanSee has
    /// closed (`update::at_close`), and the close went back to the grid, so it waited. It closes.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn cq2_the_update_closes_eyecansee_over_the_viewer() {
        if own_folder("window_close::tests::cq2_the_update_closes_eyecansee_over_the_viewer") {
            return;
        }
        let mut h = viewer("quit-update-viewer");
        let ctx = h.ctx.clone();
        h.app.update_started(&ctx, Ok(true));
        assert!(h.close(), "the close for the update held back over the viewer");
        assert!(h.app.viewing.is_some(), "the close for the update closed the viewer");
    }

    /// Every page with the option on and off, with and without changes not saved.
    #[test]
    fn the_cross_closes_a_step_or_all() {
        for changes in [false, true] {
            let close = |step_back, page| on_close(step_back, page, changes);
            // On: one step at a time.
            assert_eq!(close(true, Page::Editor), Close { step: Step::Editor, ask: changes });
            assert_eq!(close(true, Page::Viewer), Close { step: Step::Viewer, ask: changes });
            assert_eq!(close(true, Page::Grid), Close { step: Step::Quit, ask: changes });
            // Off: EyeCanSee from every page, asking once when something is not saved.
            assert_eq!(close(false, Page::Editor), Close { step: Step::Quit, ask: changes });
            assert_eq!(close(false, Page::Viewer), Close { step: Step::Quit, ask: changes });
            assert_eq!(close(false, Page::Grid), Close { step: Step::Quit, ask: changes });
        }
    }

    /// Esc in the viewer: full screen first, then as the ✕; held down it never closes EyeCanSee.
    #[test]
    fn esc_in_the_viewer_follows_the_cross() {
        for step_back in [true, false] {
            for repeat in [false, true] {
                assert_eq!(on_esc(step_back, true, repeat), Esc::LeaveFullScreen);
            }
        }
        assert_eq!(on_esc(true, false, false), Esc::Viewer);
        assert_eq!(on_esc(true, false, true), Esc::Viewer);
        assert_eq!(on_esc(false, false, false), Esc::Quit);
        assert_eq!(on_esc(false, false, true), Esc::Nothing);
    }

    /// A double click in the viewer, all 8 cases: each choice, at full screen and not, measuring
    /// and not.
    #[test]
    fn double_click_in_the_viewer_for_each_choice() {
        use Double::*;
        // (to_full, full, measuring) → what it does.
        let cases = [
            ((false, false, false), Grid),
            ((false, true, false), Grid),
            ((true, false, false), EnterFullScreen),
            ((true, true, false), LeaveFullScreen),
            ((false, false, true), Nothing),
            ((false, true, true), Nothing),
            ((true, false, true), Nothing),
            ((true, true, true), Nothing),
        ];
        for ((to_full, full, measuring), want) in cases {
            assert_eq!(
                on_double_click(to_full, full, measuring),
                want,
                "to_full {to_full}, full {full}, measuring {measuring}"
            );
        }
    }

    /// Piero's two decisions: "Goes back to the grid" ignores full screen; "Goes to full screen"
    /// goes in and out with the same gesture.
    #[test]
    fn double_click_grid_or_in_and_out() {
        let grid = |full| on_double_click(false, full, false);
        assert_eq!((grid(false), grid(true)), (Double::Grid, Double::Grid));
        let full = |full| on_double_click(true, full, false);
        assert_eq!((full(false), full(true)), (Double::EnterFullScreen, Double::LeaveFullScreen));
    }
}
