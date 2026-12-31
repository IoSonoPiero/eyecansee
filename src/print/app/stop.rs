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

    /// Neither given up nor gone: Esc still stops it.
    fn open(&self) -> bool {
        self.0.load(Ordering::Acquire) == 0
    }

    pub(crate) fn stopped(&self) -> bool {
        self.0.load(Ordering::Acquire) == GIVEN_UP
    }

    fn first(&self, to: u8) -> bool {
        self.0.compare_exchange(0, to, Ordering::AcqRel, Ordering::Acquire).is_ok() || self.0.load(Ordering::Acquire) == to
    }
}

impl App {
    /// A print being prepared ("Preparing to print…", "Preparing 30 pages…"), not given up nor the
    /// system's yet: the ✕ asks first (`quit_jobs`, LL4).
    pub(crate) fn print_being_prepared(&self) -> bool {
        self.print.waiting.as_ref().is_some_and(Stop::open)
    }

    /// A print whose sheets go to the printer one by one (Windows, `print_pages_made`): the ✕ asks
    /// first, though nothing can stop it any more (Piero, 19/12 evening).
    pub(crate) fn print_sending(&self) -> bool {
        self.print.running && self.print.sending
    }

    /// "Close EyeCanSee" while a print is prepared: given up as by Esc, so that its sheets, still
    /// being made while EyeCanSee ends, do not reach the printer.
    pub(crate) fn give_up_print_for_close(&mut self) {
        if self.print.waiting.take().is_some_and(|stop| stop.give_up()) {
            log!("print: given up by Close EyeCanSee");
            self.print.running = false;
        }
    }

    /// The print that Esc gives up now, if any: one being prepared, with no page nor window over
    /// the grid or the viewer, no menu open, no field typed in and no drag (`drag_end`), whose Esc
    /// it is. The Keys list has its row then (`now_keys`).
    pub(crate) fn print_to_give_up(&self, ctx: &egui::Context) -> Option<&Stop> {
        let other = !self.keys_free() || self.drag.now.is_some() || ctx.egui_wants_keyboard_input() || egui::Popup::is_any_open(ctx);
        self.print.waiting.as_ref().filter(|stop| stop.open() && !other)
    }

    /// Before the keys of the grid and the viewer: Esc while the sheets are counted ("Preparing to
    /// print…"), or made after the print window ("Preparing 30 pages…"), gives up the print, and
    /// reaches nothing else, not even while it is held down; once the print is the system's, it is
    /// theirs as ever.
    pub(crate) fn print_esc(&mut self, ctx: &egui::Context) {
        if self.print.esc_held {
            // Its repeats, until it is let go or pressed again.
            let held = |e: &egui::Event| matches!(e, egui::Event::Key { key: Key::Escape, pressed: true, repeat: true, .. });
            self.print.esc_held = !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Escape, .. }) && !held(e)));
            ctx.input_mut(|i| i.events.retain(|e| !held(e)));
        }
        let Some(stop) = self.print_to_give_up(ctx) else { return };
        if !ctx.input(|i| crate::viewer::presses(i, Key::Escape).any(|m| m.is_none())) || !stop.give_up() {
            return;
        }
        log!("print: given up with Esc");
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
        (self.print.waiting, self.print.running) = (None, false);
        // Not let go in this same pass.
        self.print.esc_held = !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Escape, pressed: false, .. })));
        self.status.status_note = Some(self.i18n.t("error-cancelled"));
        self.status.note_until = Some(ctx.input(|i| i.time) + crate::watch::NOTE_SECS);
    }
}
