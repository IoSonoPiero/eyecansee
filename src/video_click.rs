//! A click on a video plays or pauses it. When a double click in the viewer goes to full screen
//! (#349), the click waits for the time of a double click before it pauses, and the second click
//! of a double click cancels it, as Jellyfin's `playPauseClickTimeout`: before, the video stopped
//! for a moment on the way to full screen (R24, Piero, 29/11). Without egui, so it can be tested.

/// The click on the video waiting for a possible double click.
#[derive(Debug, Default)]
pub(crate) struct Click {
    /// The time of the click that waits (egui's input time, the clock of its double clicks).
    since: Option<f64>,
}

impl Click {
    /// One frame of the video. `now`: the input time; `clicked`: a click on the video ended now;
    /// `double`: that click is the second of a double click (egui's, as the viewer's double click);
    /// `wait`: the time of a double click when the click must wait for it, `None` when it plays
    /// or pauses at once (a double click goes back to the grid, as up to 0.77.0).
    /// Returns (play or pause now, the seconds after which to look again while a click waits).
    pub(crate) fn step(&mut self, now: f64, clicked: bool, double: bool, wait: Option<f64>) -> (bool, Option<f64>) {
        let Some(wait) = wait else {
            self.since = None;
            return (clicked, None);
        };
        // The click that waited long enough first: a double click can no longer come for it.
        let mut toggle = false;
        if self.since.is_some_and(|since| now - since >= wait) {
            self.since = None;
            toggle = true;
        }
        if clicked && double {
            self.since = None;
        } else if clicked {
            // A second click too far from the first for a double click: the first one counts too.
            toggle |= self.since.is_some();
            self.since = Some(now);
        }
        (toggle, self.since.map(|since| (since + wait - now).max(0.0)))
    }

    /// Space or the button of the bar played or paused: the click waiting no longer counts.
    pub(crate) fn cancel(&mut self) {
        self.since = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui;

    const WAIT: Option<f64> = Some(0.3);

    /// The play or pause of each frame, `(time, clicked, double)`, with `wait`.
    fn toggles(frames: &[(f64, bool, bool)], wait: Option<f64>) -> Vec<f64> {
        let mut click = Click::default();
        frames.iter().filter(|&&(now, clicked, double)| click.step(now, clicked, double, wait).0).map(|f| f.0).collect()
    }

    /// One click: the pause comes once the time of a double click has passed, not before.
    #[test]
    fn a_click_pauses_after_the_time_of_a_double_click() {
        let frames = [(0.0, true, false), (0.1, false, false), (0.29, false, false), (0.3, false, false), (0.5, false, false)];
        assert_eq!(toggles(&frames, WAIT), vec![0.3]);
    }

    /// R24: a double click (to full screen and back) neither pauses nor plays.
    #[test]
    fn a_double_click_never_pauses() {
        let frames = [(0.0, true, false), (0.15, true, true), (0.3, false, false), (1.0, false, false)];
        assert_eq!(toggles(&frames, WAIT), Vec::<f64>::new());
    }

    /// Two clicks further apart than a double click: two pauses, as before.
    #[test]
    fn two_slow_clicks_pause_and_play() {
        let frames = [(0.0, true, false), (0.4, true, false), (0.5, false, false), (0.8, false, false)];
        assert_eq!(toggles(&frames, WAIT), vec![0.4, 0.8]);
        // Two quick ones too far apart on the screen for egui's double click: both count.
        let frames = [(0.0, true, false), (0.1, true, false), (0.4, false, false)];
        assert_eq!(toggles(&frames, WAIT), vec![0.1, 0.4]);
    }

    /// "Goes back to the grid": every click plays or pauses at once, as up to 0.77.0.
    #[test]
    fn back_to_the_grid_clicks_at_once() {
        let frames = [(0.0, true, false), (0.15, true, true), (0.2, false, false), (1.0, true, false)];
        assert_eq!(toggles(&frames, None), vec![0.0, 0.15, 1.0]);
    }

    /// A paused video sends no frames: while a click waits, the time to look again is given.
    #[test]
    fn looked_at_again_while_a_click_waits() {
        let mut click = Click::default();
        assert_eq!(click.step(0.0, true, false, WAIT), (false, Some(0.3)));
        let (toggle, again) = click.step(0.1, false, false, WAIT);
        assert!(!toggle && again.is_some_and(|a| (a - 0.2).abs() < 1e-9), "{again:?}");
        assert_eq!(click.step(0.3, false, false, WAIT), (true, None));
        assert_eq!(click.step(0.4, false, false, WAIT), (false, None));
    }

    /// Space or the bar's button while a click waits: that click no longer pauses.
    #[test]
    fn space_cancels_the_click_waiting() {
        let mut click = Click::default();
        click.step(0.0, true, false, WAIT);
        click.cancel();
        assert_eq!(click.step(0.5, false, false, WAIT), (false, None));
    }

    /// With egui's own clicks: a double click on an area gives two clicks (the cause of R24),
    /// and the click waiting does not play or pause; a single one pauses after the wait.
    #[test]
    fn egui_double_click_on_the_video() {
        let run = |presses: &[f64], wait: Option<f64>| {
            let ctx = egui::Context::default();
            let at = egui::pos2(100.0, 100.0);
            let (mut click, mut clicks, mut toggled) = (Click::default(), 0, 0);
            let mut frame = |time: f64, events: Vec<egui::Event>| {
                let input = egui::RawInput { time: Some(time), events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    let response = ui.allocate_rect(ui.max_rect(), egui::Sense::click());
                    let delay = wait.map(|_| ui.ctx().options(|o| o.input_options.max_double_click_delay));
                    clicks += usize::from(response.clicked());
                    toggled += usize::from(click.step(ui.input(|i| i.time), response.clicked(), response.double_clicked(), delay).0);
                });
                out.textures_delta.clear();
            };
            frame(0.0, vec![egui::Event::PointerMoved(at)]);
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
            for &t in presses {
                frame(t, vec![button(true)]);
                frame(t + 0.05, vec![button(false)]);
            }
            for t in [0.5, 0.7, 1.0, 2.0] {
                frame(t, Vec::new());
            }
            (clicks, toggled)
        };
        assert_eq!(run(&[0.1, 0.25], WAIT), (2, 0), "double click, waiting");
        assert_eq!(run(&[0.1, 0.25], None), (2, 2), "double click, at once");
        assert_eq!(run(&[0.1], WAIT), (1, 1), "single click, waiting");
    }
}
