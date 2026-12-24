//! Debug builds only: a screenshot of the window, to check the interface from a script.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui;

use crate::App;

/// The screenshot is saved: EyeCanSee leaves at the next frame.
static TAKEN: AtomicBool = AtomicBool::new(false);
/// Tests only: `leave_after_shot` ran (the process is not ended under the tests).
#[cfg(test)]
static LEFT: AtomicBool = AtomicBool::new(false);

impl App {
    /// Debug only: `EYECANSEE_SCREENSHOT=file.png` saves the window after 3 seconds
    /// (`EYECANSEE_SCREENSHOT_DELAY=<seconds>` to change them) and exits.
    /// Used to check the interface without capturing the screen from outside (blocked on Wayland).
    pub(crate) fn debug_screenshot(&mut self, ctx: &egui::Context) {
        static REQUESTED: AtomicBool = AtomicBool::new(false);
        if TAKEN.load(Ordering::Relaxed) {
            self.leave_after_shot();
            return;
        }
        let Ok(path) = std::env::var("EYECANSEE_SCREENSHOT") else { return };
        let delay = std::env::var("EYECANSEE_SCREENSHOT_DELAY").ok().and_then(|s| s.parse().ok()).unwrap_or(3.0);
        if ctx.input(|i| i.time) > delay && !REQUESTED.swap(true, Ordering::Relaxed) {
            let ctx2 = ctx.clone();
            ctx.request_screenshot(move |img| {
                let rgba: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                let [w, h] = img.resolution();
                image::save_buffer(&path, &rgba, w as u32, h as u32, image::ColorType::Rgba8).expect("screenshot");
                TAKEN.store(true, Ordering::Relaxed);
                ctx2.request_repaint();
            });
        }
        ctx.request_repaint();
    }

    /// Leaves EyeCanSee after the screenshot, from any page. It sent the window's Close, which is
    /// the ✕: with a file open in the viewer the ✕ goes back to the grid (an option, on at first),
    /// and the program stayed open until stopped by hand (seen on 30/11 with a video).
    fn leave_after_shot(&mut self) {
        log!("debug screenshot saved: closing");
        eframe::App::on_exit(self);
        #[cfg(not(test))]
        crate::process_end::now(0);
        #[cfg(test)]
        LEFT.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With a picture in the viewer the window's ✕ goes back to the grid (that is why Close could
    /// not end the program); once the screenshot is saved, EyeCanSee leaves all the same.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn leaves_after_the_shot_from_the_viewer() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("debug_shot::tests::leaves_after_the_shot_from_the_viewer") {
            return;
        }
        let mut h = Harness::new(&folder("debug-shot", &["a.png"]));
        h.app.activate(0);
        h.until(|a| a.viewing.is_some(), "the picture in the viewer");
        assert!(!h.close(), "the ✕ closed EyeCanSee from the viewer");
        h.app.activate(0);
        h.until(|a| a.viewing.is_some(), "the picture in the viewer again");
        TAKEN.store(true, Ordering::Relaxed);
        h.frame(Vec::new());
        assert!(LEFT.load(Ordering::Relaxed), "EyeCanSee did not leave after the screenshot");
    }
}
