//! Ctrl+Z and Ctrl+Y in the viewer (issue #157): the turns and flips of the picture shown, not
//! saved yet, taken back and done again. Each step is kept as the turn before and after it; a
//! step whose "after" is not the turn shown any more (the picture saved, another picture, the
//! turn reset) is forgotten, so nothing has to be told when that happens.

use eframe::egui::{self, Key, Modifiers};

use crate::App;
use crate::transform::Turn;

/// The steps of one picture.
#[derive(Default)]
pub struct Steps {
    path: String,
    back: Vec<(Turn, Turn)>,
    ahead: Vec<(Turn, Turn)>,
}

impl Steps {
    /// A turn made on `path`: from `before` to `after`.
    pub fn done(&mut self, path: &str, before: Turn, after: Turn) {
        if path != self.path || self.back.last().is_some_and(|s| s.1 != before) {
            *self = Steps { path: path.to_string(), ..Default::default() };
        }
        self.back.push((before, after));
        self.ahead.clear();
    }

    /// `old` renamed `new`: its steps follow it.
    pub fn renamed(&mut self, old: &str, new: &str) {
        if self.path == old {
            self.path = new.to_string();
        }
    }

    /// The turn to show after Ctrl+Z on `path`, now turned `now`.
    pub fn undo(&mut self, path: &str, now: Turn) -> Option<Turn> {
        let step = self.back.last().copied().filter(|s| path == self.path && s.1 == now);
        let Some(step) = step else {
            // One undo too many leaves what can be done again (D563).
            if !(self.back.is_empty() && self.can_redo(path, now)) {
                *self = Steps::default();
            }
            return None;
        };
        self.back.pop();
        self.ahead.push(step);
        Some(step.0)
    }

    /// Ctrl+Y on `path`, now turned `now`, has a step to do again.
    fn can_redo(&self, path: &str, now: Turn) -> bool {
        path == self.path && self.ahead.last().is_some_and(|s| s.0 == now)
    }

    /// The turn to show after Ctrl+Y on `path`, now turned `now`.
    pub fn redo(&mut self, path: &str, now: Turn) -> Option<Turn> {
        let step = if self.can_redo(path, now) { self.ahead.pop()? } else { return None };
        self.back.push(step);
        Some(step.1)
    }
}

impl App {
    /// Every frame: a turn made while a video opened goes once it is known to have sound only
    /// (#446): nothing is seen turned, and Save would fail. What waited for the question about it
    /// (the next file, closing) is done, as with nothing changed.
    pub(crate) fn drop_turn_of_sound(&mut self, ctx: &egui::Context) {
        if !self.video_without_picture() {
            return;
        }
        // Nor done again with Ctrl+Y.
        self.turn_steps = Steps::default();
        if self.turn.is_none() {
            return;
        }
        log!("viewer: the turn of a video with sound only dropped");
        self.turn = Turn::default();
        self.save_ready = None;
        self.ffmpeg_not_for_save();
        let after = (self.after_turn.take(), self.after_save.take().and_then(|l| l.after));
        if let Some(after) = after.0.or(after.1) {
            self.run_after(ctx, after);
        }
    }

    /// Every frame, and before a turn: the turn not saved and the question about it are of one file.
    /// Once the viewer shows another, however it got there (a folder read again without the file,
    /// a picture left while it is written), both go: Save wrote the turn of a file gone over the
    /// one beside it. The grid or the slideshow in front, or a folder being read, is no other file.
    /// Save chosen already is done all the same, over its own file, also with the viewer closed.
    pub(crate) fn turn_keeps_to_its_file(&mut self) {
        if self.viewing.is_none() {
            self.leave_the_save();
        }
        let Some(now) = self.viewing.and_then(|i| self.files().get(i)).map(|f| &f.path).filter(|p| self.turn_of.as_ref() != Some(p)).cloned() else { return };
        // The first file shown since the start: nothing is of another.
        let Some(was) = self.turn_of.replace(now) else { return };
        self.after_turn = None;
        self.leave_the_save();
        if !self.turn.is_none() {
            log!("viewer: the turn of {was:?} dropped, another file shown");
            self.turn = Turn::default();
        }
    }

    /// The turn is of the file in the viewer now (`turn_keeps_to_its_file`).
    pub(crate) fn turn_of_viewed(&self) -> bool {
        self.turn_of.as_ref().is_none_or(|p| self.viewed(p))
    }

    /// Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z on the picture shown.
    pub(crate) fn turn_undo_keys(&mut self, ctx: &egui::Context, current: usize) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (redo, undo) = ctx.input_mut(|i| {
            let redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y);
            (redo, i.consume_key(Modifiers::COMMAND, Key::Z))
        });
        let Some(path) = self.files().get(current).map(|f| f.path.clone()) else { return };
        let changes = if redo { self.turn_steps.can_redo(&path, self.turn) } else { undo && !self.turn.is_none() };
        if changes && self.told_being_saved(&path) {
            return;
        }
        let turned = if redo {
            self.turn_steps.redo(&path, self.turn)
        } else if undo {
            self.turn_steps.undo(&path, self.turn)
        } else {
            None
        };
        if let Some(t) = turned {
            log!("viewer: turn {} to {t:?}", if redo { "redone" } else { "undone" });
            self.turn = t;
        } else if undo {
            self.undo_save_in_view(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transform::Op;

    #[test]
    fn back_and_again() {
        let mut s = Steps::default();
        let (a, b) = (Turn::default().then(Op::Cw), Turn::default().then(Op::Cw).then(Op::FlipH));
        s.done("p", Turn::default(), a);
        s.done("p", a, b);
        assert_eq!(s.undo("p", b), Some(a));
        assert_eq!(s.undo("p", a), Some(Turn::default()));
        assert_eq!(s.undo("p", Turn::default()), None, "nothing more");
        // An undo too many forgets nothing (audit 30/12 N30.d2).
        assert_eq!(s.redo("p", Turn::default()), Some(a), "still to be done again after the undo that found nothing");
        assert_eq!(s.redo("p", a), Some(b));
        // A new turn after an undo: what was ahead is gone.
        assert_eq!(s.undo("p", b), Some(a));
        s.done("p", a, Turn::default());
        assert_eq!(s.redo("p", Turn::default()), None);
    }

    /// Saved (the turn back to none) or another picture: the steps are not used.
    #[test]
    fn forgotten_when_the_turn_changed_elsewhere() {
        let mut s = Steps::default();
        let a = Turn::default().then(Op::Cw);
        s.done("p", Turn::default(), a);
        assert_eq!(s.undo("p", Turn::default()), None, "saved: shown as none");
        s.done("p", Turn::default(), a);
        assert_eq!(s.undo("q", a), None, "another picture");
        // A turn on another picture starts its own steps.
        s.done("p", Turn::default(), a);
        s.done("q", Turn::default(), a);
        assert_eq!(s.undo("q", a), Some(Turn::default()));
        assert_eq!(s.undo("p", a), None);
    }
}
