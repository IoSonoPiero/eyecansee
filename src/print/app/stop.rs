//! Esc while a print is being prepared (#385, Piero, 12/12): what is asked to stop, and the key.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Key};

use crate::App;

/// One print, stopped from the interface and looked at by the thread that works on it. A read
/// under way goes on to its end (a phone's cannot be cut short), what comes after it does not.
#[derive(Clone, Default)]
pub(crate) struct Stop(Arc<AtomicBool>);

impl Stop {
    pub(super) fn give_up(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub(crate) fn stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

impl App {
    /// Before the keys of the grid and the viewer: Esc while the sheets are counted ("Preparing to
    /// print…") gives up the print, and reaches nothing else, not even while it is held down.
    /// `free`: no page nor window over them, whose Esc it is.
    pub(crate) fn print_esc(&mut self, ctx: &egui::Context, free: bool) {
        if self.print.esc_held {
            // Its repeats, until it is let go or pressed again.
            let held = |e: &egui::Event| matches!(e, egui::Event::Key { key: Key::Escape, pressed: true, repeat: true, .. });
            self.print.esc_held = !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Escape, .. }) && !held(e)));
            ctx.input_mut(|i| i.events.retain(|e| !held(e)));
        }
        let Some(stop) = self.print.waiting.as_ref().filter(|_| free && !ctx.egui_wants_keyboard_input()) else { return };
        if !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            return;
        }
        log!("print: given up with Esc");
        stop.give_up();
        (self.print.waiting, self.print.running) = (None, false);
        // Not let go in this same pass.
        self.print.esc_held = !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Escape, pressed: false, .. })));
        self.status_note = Some(self.i18n.t("error-cancelled"));
        self.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
    }
}
