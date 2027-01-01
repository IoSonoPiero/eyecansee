//! The close asked while the window is not shown: minimized, covered whole by another window, on
//! another workspace. eframe then draws no frame and runs `App::logic` alone
//! (`update_logic_only`); a close that nobody cancels there closes EyeCanSee, and what asks about
//! the ✕ is all in the frame (`before_frame`, the pages): a picture turned and not saved, the
//! editor, a copy under way went without a word (audit of 0.80.0). So when the ✕ would have
//! something to ask, `logic` holds the close back and asks the window to come up; the close is
//! given again to every pass until a frame is drawn, and that frame asks as for any ✕. With
//! nothing to ask EyeCanSee closes, as before.

use eframe::egui;

use crate::App;

/// Part of `App` (`Ending`).
#[derive(Default)]
pub(crate) struct Hidden {
    /// The clock given to this pass (`hidden_close_input`). A frame takes it as egui's own;
    /// `logic` run alone finds egui's still at the last frame (`Context::run_logic`).
    pass_at: Option<f64>,
    /// A close held back, to give again until a frame is drawn.
    held: bool,
    /// A save waited for has failed since the last frame drawn: until one says so, a close is let go.
    failed: bool,
}

impl App {
    /// Before every pass, drawn or not (`raw_input`): its clock noted, and the close held back
    /// in the input again.
    pub(crate) fn hidden_close_input(&mut self, raw: &mut egui::RawInput) {
        let hidden = &mut self.ending.hidden;
        hidden.pass_at = raw.time;
        if hidden.held {
            raw.viewports.entry(raw.viewport_id).or_default().events.push(egui::ViewportEvent::Close);
        }
    }

    /// What `App::logic` does that counts with the window not shown too: an address handed over
    /// by a later start is taken (`single`), and a close is looked at.
    pub(crate) fn also_not_shown(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        self.answer_handed(ctx, frame);
        self.close_while_hidden(ctx, frame);
    }

    /// Every pass (`also_not_shown`). In a frame the ✕ is the frame's, the one held back too. Run
    /// alone, a close is held back when the ✕ would ask (`close_would_ask`), and the window asked
    /// to come up: restored and in front where the system lets a window do it; on Wayland it asks
    /// for attention, as for an address handed over (`window_front`).
    fn close_while_hidden(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let alone = self.ending.hidden.pass_at.is_some_and(|at| at != ctx.input(|i| i.time));
        if !alone {
            (self.ending.hidden.held, self.ending.hidden.failed) = (false, false);
            return;
        }
        // "Close EyeCanSee" answered: it closes as soon as the file is saved, seen or not.
        if let Some(now) = self.ending.hidden.pass_at
            && self.end_the_wait_hidden(ctx, now)
        {
            log!("a save failed while the window is not shown: the window asked to come up");
            self.ending.hidden.failed = true;
            come_up(ctx, frame);
        }
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        // Not given to the frame that says what failed: it would close, with the error seen for that
        // frame alone. The next ✕ is as any other.
        if self.ending.hidden.failed {
            log!("close while the window is not shown: let go, a save that failed is still to be seen");
            self.ending.hidden.held = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            return;
        }
        // One held back too: what it waited for may have ended meanwhile.
        if !self.close_would_ask() {
            log!("close while the window is not shown: nothing to ask, closing");
            self.ending.hidden.held = false;
            return;
        }
        if !self.ending.hidden.held {
            log!("close while the window is not shown: held back, the window asked to come up");
            self.ending.hidden.held = true;
            come_up(ctx, frame);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
    }

    /// The ✕ would ask first, or wait for something: changes not saved, a page that keeps them
    /// (the editor, Save as…, the pages of a PDF), a job under way, a new master password being set.
    /// Wider than the questions: a close held back for nothing only shows the window, which then closes.
    fn close_would_ask(&self) -> bool {
        self.setting_master() || self.holds_outside() || self.turn_unsaved() || self.transfer.is_some() || self.undoing_files() || self.batch.is_some() || self.jobs_would_ask()
    }
}

/// The window asked to come up, not shown.
fn come_up(ctx: &egui::Context, frame: &eframe::Frame) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    #[cfg(target_os = "linux")]
    crate::window_front::bring(ctx, frame, None);
    #[cfg(not(target_os = "linux"))]
    let _ = frame;
}

/// A real window, not shown, then closed.
#[cfg(all(test, target_os = "linux"))]
mod live;

#[cfg(test)]
pub(crate) mod tests {
    use eframe::egui::{self, ViewportCommand};

    use crate::App;
    use crate::audit_family_1::{Harness, folder, own_folder};

    /// What eframe does with a pass of a window not shown (`EpiIntegration::update_logic_only`):
    /// the hook, then `logic` alone. The commands sent, and whether the window closes: it does when
    /// a close is in the input and nothing answers `CancelClose`.
    pub(crate) fn pass_not_drawn(h: &mut Harness, frame: &mut eframe::Frame, time: f64, close: bool) -> (Vec<ViewportCommand>, bool) {
        let mut raw = egui::RawInput { time: Some(time), focused: false, ..Default::default() };
        let info = raw.viewports.entry(egui::ViewportId::ROOT).or_default();
        info.minimized = Some(true);
        if close {
            info.events.push(egui::ViewportEvent::Close);
        }
        eframe::App::raw_input_hook(&mut h.app, &h.ctx, &mut raw);
        let asked = raw.viewport().close_requested();
        let app = &mut h.app;
        let out = h.ctx.run_logic(&raw, |ctx| eframe::App::logic(app, ctx, frame));
        let commands = out.viewport_commands.get(&egui::ViewportId::ROOT).cloned().unwrap_or_default();
        let closes = asked && !commands.contains(&ViewportCommand::CancelClose);
        (commands, closes)
    }

    /// A frame as eframe draws it (`EpiIntegration::update`): the hook, then `logic` and `ui` in
    /// the same pass; `close`: the ✕ in it. The same two answers.
    pub(crate) fn pass_drawn(h: &mut Harness, frame: &mut eframe::Frame, time: f64, close: bool) -> (Vec<ViewportCommand>, bool) {
        let mut raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, h.size)), max_texture_side: Some(16384), time: Some(time), ..Default::default() };
        if close {
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        }
        eframe::App::raw_input_hook(&mut h.app, &h.ctx, &mut raw);
        let asked = raw.viewport().close_requested();
        let app = &mut h.app;
        let mut out = h.ctx.run_ui(raw, |ui| {
            eframe::App::logic(app, ui.ctx(), frame);
            eframe::App::ui(app, ui, frame);
        });
        out.textures_delta.clear();
        let commands: Vec<_> = out.viewport_output.values().flat_map(|v| v.commands.iter().cloned()).collect();
        let closes = asked && !commands.contains(&ViewportCommand::CancelClose);
        (commands, closes)
    }

    /// The viewer on a.png, turned and not saved; the ✕ closes EyeCanSee from there.
    fn turned(name: &str) -> Harness {
        let dir = folder(name, &["a.png"]);
        let mut h = Harness::start_with(&format!("{}/", dir.display()), |s| s.close_to_grid = false);
        h.until(|app| !app.files().is_empty(), "the folder listed");
        h.app.activate(0);
        h.until(|app| app.zoom_of == Some(0), "a.png shown");
        h.app.act = Some(crate::actions::Act::Transform(crate::transform::Op::Cw, None));
        h.frame(Vec::new());
        assert!(h.app.turn_unsaved(), "a.png turned, not saved");
        h
    }

    fn question(app: &App) -> bool {
        app.after_turn.is_some()
    }

    /// The window minimized with a picture turned and not saved, then closed (the task bar's
    /// "Close window"): EyeCanSee stays open and asks its window back, at every pass until a frame
    /// is drawn; that frame asks about the picture, once.
    #[test]
    fn a_close_not_shown_waits_for_the_question() {
        if own_folder("window_close::hidden::tests::a_close_not_shown_waits_for_the_question") {
            return;
        }
        let mut h = turned("hidden-turned");
        let mut frame = eframe::Frame::_new_kittest();
        // Made-up times, later than any frame of the harness.
        let (commands, closes) = pass_not_drawn(&mut h, &mut frame, 1000.0, false);
        assert!(!closes && commands.is_empty(), "a pass with no close: {commands:?}");
        let (commands, closes) = pass_not_drawn(&mut h, &mut frame, 1001.0, true);
        assert!(!closes, "EyeCanSee closed with a picture turned and not saved, its window not shown: {commands:?}");
        assert!(commands.contains(&ViewportCommand::Minimized(false)) && commands.contains(&ViewportCommand::Focus), "the window not asked to come up: {commands:?}");
        assert!(!question(&h.app), "the question opened with no frame to show it");
        // Still not shown (Wayland: a window cannot bring itself up): held, and not asked up again.
        let (commands, closes) = pass_not_drawn(&mut h, &mut frame, 1002.0, false);
        assert_eq!((commands.as_slice(), closes), ([ViewportCommand::CancelClose].as_slice(), false), "the close held back was let go");
        // Shown again: the ✕ of this frame, with its question.
        let (commands, closes) = pass_drawn(&mut h, &mut frame, 1003.0, false);
        assert!(!closes && question(&h.app), "the first frame drawn did not ask about the picture: {commands:?}");
        // Once: the next frame has no ✕.
        pass_drawn(&mut h, &mut frame, 1004.0, false);
        assert!(!h.ctx.input(|i| i.viewport().close_requested()), "the close held back given to a second frame");
        // Cancel, the window minimized again and closed again: held again.
        h.app.after_turn = None;
        pass_drawn(&mut h, &mut frame, 1005.0, false);
        let (commands, closes) = pass_not_drawn(&mut h, &mut frame, 1006.0, true);
        assert!(!closes && commands.contains(&ViewportCommand::Focus), "the second close not shown: {commands:?}");
    }

    /// Nothing the ✕ would ask about: the window not shown closes at once, as it did.
    #[test]
    fn a_close_not_shown_with_nothing_to_ask_closes() {
        if own_folder("window_close::hidden::tests::a_close_not_shown_with_nothing_to_ask_closes") {
            return;
        }
        let dir = folder("hidden-plain", &["a.png"]);
        let mut h = Harness::new(&dir);
        let mut frame = eframe::Frame::_new_kittest();
        let (commands, closes) = pass_not_drawn(&mut h, &mut frame, 1000.0, true);
        assert!(closes && commands.is_empty(), "the grid, nothing under way: {commands:?}");
        // In the viewer too, whatever the ✕ does there when shown.
        h.app.activate(0);
        h.until(|app| app.zoom_of == Some(0), "a.png shown");
        let (commands, closes) = pass_not_drawn(&mut h, &mut frame, 1001.0, true);
        assert!(closes && commands.is_empty(), "the viewer, nothing changed: {commands:?}");
    }

    /// A frame drawn: `logic` leaves the ✕ to it, which asks as it did, the window not touched.
    #[test]
    fn a_close_in_a_frame_is_the_frames() {
        if own_folder("window_close::hidden::tests::a_close_in_a_frame_is_the_frames") {
            return;
        }
        let mut h = turned("hidden-drawn");
        let mut frame = eframe::Frame::_new_kittest();
        pass_drawn(&mut h, &mut frame, 1000.0, false);
        let (commands, closes) = pass_drawn(&mut h, &mut frame, 1001.0, true);
        assert!(!closes && question(&h.app), "the ✕ of a frame drawn did not ask about the picture: {commands:?}");
        assert!(!commands.contains(&ViewportCommand::Focus) && !commands.contains(&ViewportCommand::Minimized(false)), "`logic` took the ✕ of a frame drawn: {commands:?}");
        // The next frame has no ✕ of its own making.
        pass_drawn(&mut h, &mut frame, 1002.0, false);
        assert!(!h.ctx.input(|i| i.viewport().close_requested()), "a close given again after a frame drawn");
    }
}
