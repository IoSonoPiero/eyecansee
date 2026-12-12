//! Esc while a print is being prepared (#385, Piero, 12/12): what is asked to stop, and the key.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use eframe::egui::{self, Key};

use crate::App;

/// One print, stopped from the interface and looked at by the thread that works on it. A read
/// under way goes on to its end (a phone's cannot be cut short), what comes after it does not.
/// Given up or gone on to the system, whichever comes first, never both: a print said to be
/// cancelled does not come out.
#[derive(Clone, Default)]
pub(crate) struct Stop(Arc<AtomicU8>);

const GIVEN_UP: u8 = 1;
const GONE: u8 = 2;

impl Stop {
    /// `false`: too late, the print is the system's.
    pub(crate) fn give_up(&self) -> bool {
        self.first(GIVEN_UP)
    }

    /// Before the print is handed to the system, or its end said; `false`: given up meanwhile.
    pub(crate) fn go(&self) -> bool {
        self.first(GONE)
    }

    pub(crate) fn stopped(&self) -> bool {
        self.0.load(Ordering::Acquire) == GIVEN_UP
    }

    fn first(&self, to: u8) -> bool {
        self.0.compare_exchange(0, to, Ordering::AcqRel, Ordering::Acquire).is_ok() || self.0.load(Ordering::Acquire) == to
    }
}

impl App {
    /// Before the keys of the grid and the viewer: Esc while the sheets are counted ("Preparing to
    /// print…"), or made after the print window ("Preparing 30 pages…"), gives up the print, and
    /// reaches nothing else, not even while it is held down; once the print is the system's, it is
    /// theirs as ever.
    /// `free`: no page nor window over them, whose Esc it is.
    pub(crate) fn print_esc(&mut self, ctx: &egui::Context, free: bool) {
        if self.print.esc_held {
            // Its repeats, until it is let go or pressed again.
            let held = |e: &egui::Event| matches!(e, egui::Event::Key { key: Key::Escape, pressed: true, repeat: true, .. });
            self.print.esc_held = !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Escape, .. }) && !held(e)));
            ctx.input_mut(|i| i.events.retain(|e| !held(e)));
        }
        let Some(stop) = self.print.waiting.as_ref().filter(|_| free && !ctx.egui_wants_keyboard_input()) else { return };
        if !ctx.input(|i| i.key_pressed(Key::Escape) && i.modifiers.is_none()) || !stop.give_up() {
            return;
        }
        log!("print: given up with Esc");
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        (self.print.waiting, self.print.running) = (None, false);
        // Not let go in this same pass.
        self.print.esc_held = !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Escape, pressed: false, .. })));
        self.status_note = Some(self.i18n.t("error-cancelled"));
        self.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
    }
}
