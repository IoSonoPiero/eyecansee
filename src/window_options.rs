//! The main window as eframe makes it: its id, first and least size and icon, and the graphics
//! card and the drivers wgpu draws with, and how it starts (normal, maximized, as it was). Moved
//! out of `main.rs` on 2026-12-04 (audit S3), how it starts on 2026-12-07 (#130).

use eframe::{egui, wgpu};

use crate::settings::{Graphics, Settings, WindowStart};
use crate::{decode, frame, render_gpu};

#[cfg(target_os = "linux")]
pub(crate) mod x11_class;

/// The id the desktop finds the window's .desktop file by: in Flatpak (`FLATPAK_ID`) the app's.
pub(crate) fn app_id(flatpak_id: Option<String>) -> String {
    flatpak_id.unwrap_or_else(|| crate::test_copy::NAME.into())
}

/// The window's id (`app_id`), sizes and icon.
pub(crate) fn viewport(app_id: String) -> egui::ViewportBuilder {
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([1200.0, 800.0]).with_min_inner_size(frame::LEAST_WINDOW).with_app_id(app_id);
    // Title bar and task bar (without it, eframe puts its own). On Windows the icon of the
    // .exe file is something else: `build.rs` embeds it.
    if let Some(icon) = decode::app_icon(256) {
        viewport = viewport.with_icon(egui::IconData { rgba: icon.into_raw(), width: 256, height: 256 });
    }
    viewport
}

/// How the window starts: normal, maximized, or as it was at exit.
pub(crate) fn started(mut viewport: egui::ViewportBuilder, settings: &Settings) -> egui::ViewportBuilder {
    match settings.window_start {
        WindowStart::Normal => {}
        WindowStart::Maximized => viewport = viewport.with_maximized(true),
        WindowStart::Remember => {
            // Not one no window can have (settings.json changed by hand).
            if let Some([wide, high]) = settings.window_size.filter(|size| size.iter().all(|s| s.is_finite() && *s > 0.0)) {
                viewport = viewport.with_inner_size([wide.max(frame::LEAST_WINDOW[0]), high.max(frame::LEAST_WINDOW[1])]);
            }
            viewport = viewport.with_maximized(settings.window_maximized);
        }
    }
    viewport
}

/// Whether the window is to start maximized.
fn maximized(settings: &Settings) -> bool {
    match settings.window_start {
        WindowStart::Normal => false,
        WindowStart::Maximized => true,
        WindowStart::Remember => settings.window_maximized,
    }
}

/// Not maximized: moved inside the screen's free area once made (#109).
#[cfg(windows)]
pub(crate) fn fits(settings: &Settings) -> bool {
    !maximized(settings)
}

/// How long the window's size is not noted while the desktop maximizes it, in seconds: a window
/// manager that maximizes nothing (a tiling one) must not hold it for ever.
const MAXIMIZING: f64 = 5.0;

/// The window maximized at the start on X11 (#447). eframe makes the window hidden and shows it
/// after its first frame is painted; `with_maximized` is asked of the window manager when the
/// window is made, and X11 window managers ignore it for a hidden window. So it is asked again in
/// the first frame: eframe runs that frame's commands right after it shows the window. Until the
/// window is maximized its size and state are not noted, or "as it was at exit" would forget them.
#[derive(Default, Debug, PartialEq)]
pub(crate) enum StartMaximized {
    /// Nothing to do: not X11, not to start maximized, or done.
    #[default]
    Done,
    ToAsk,
    /// Asked, at this time of egui's clock.
    Asked(f64),
}

/// What a pass does about the window.
#[derive(Debug, PartialEq)]
enum Step {
    /// Ask for the window maximized, and do not note it.
    Ask,
    /// Do not note the window: the desktop has not maximized it yet.
    Wait,
    /// Note the window as it is.
    Note,
}

impl StartMaximized {
    fn new(settings: &Settings, x11: bool) -> Self {
        if x11 && maximized(settings) { StartMaximized::ToAsk } else { StartMaximized::Done }
    }

    fn step(&mut self, maximized: bool, now: f64) -> Step {
        let step = match *self {
            StartMaximized::Done => return Step::Note,
            _ if maximized => Step::Note,
            StartMaximized::ToAsk => Step::Ask,
            StartMaximized::Asked(at) if now - at < MAXIMIZING => return Step::Wait,
            StartMaximized::Asked(_) => Step::Note,
        };
        *self = if step == Step::Ask { StartMaximized::Asked(now) } else { StartMaximized::Done };
        step
    }
}

impl crate::App {
    /// Once, when the window is made (`app_start`).
    pub(crate) fn maximize_at_start(&mut self) {
        self.start_maximized = StartMaximized::new(&self.settings, crate::window_parent::is_x11());
    }

    /// Every pass: the window as it is, for the next start.
    pub(crate) fn note_window(&mut self, ctx: &egui::Context) {
        let (size, viewport, now) = ctx.input(|i| (i.viewport_rect().size(), i.viewport().clone(), i.time));
        match self.start_maximized.step(viewport.maximized == Some(true), now) {
            Step::Ask => {
                log!("window: X11, asked maximized again as it is shown");
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            Step::Wait => {}
            Step::Note => self.settings.note_window(size, &viewport),
        }
    }
}

/// The graphics card chosen in the Options (`render_gpu::adapter_selector`), the device asked for
/// with small blocks of memory (`render_gpu::frugal`), and the drivers chosen before the window
/// (`gpu_start::before_window`; `None`: eframe's own choice).
pub(crate) fn gpu(options: &mut eframe::NativeOptions, graphics: Graphics, backends: Option<wgpu::Backends>) {
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.native_adapter_selector = Some(render_gpu::adapter_selector(graphics));
        setup.device_descriptor = render_gpu::frugal(setup.device_descriptor.clone());
        if let Some(backends) = backends {
            setup.instance_descriptor.backends = backends;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit_family_1::{Harness, folder, own_folder_phases, phase};

    fn starts(window_start: WindowStart, window_maximized: bool) -> Settings {
        Settings { window_start, window_maximized, ..Settings::default() }
    }

    /// Audit 30/12 A30b.d3: a size no window can have, in a settings.json changed by hand, is left out: on Wayland a window of
    /// 0 points closed EyeCanSee at every start.
    #[test]
    fn a_size_no_window_can_have_is_left_out() {
        let size = |size: [f32; 2]| started(viewport("made-up".into()), &Settings { window_size: Some(size), ..starts(WindowStart::Remember, false) }).inner_size.map(|s| [s.x, s.y]);
        let first = Some([1200.0, 800.0]);
        for wrong in [[0.0, 0.0], [-5.0, 100.0], [900.0, 0.0], [f32::NAN, 600.0], [f32::INFINITY, 600.0]] {
            assert_eq!(size(wrong), first, "{wrong:?}");
        }
        assert_eq!(size([900.0, 600.0]), Some([900.0, 600.0]));
        assert_eq!(size([0.2, 0.2]), Some(frame::LEAST_WINDOW), "less than a pixel");
    }

    /// Asked again on X11 only, and only for a window that is to start maximized (#447).
    #[test]
    fn asked_again_on_x11_only() {
        for (start, was, wanted) in [(WindowStart::Normal, true, false), (WindowStart::Maximized, false, true), (WindowStart::Remember, true, true), (WindowStart::Remember, false, false)] {
            let settings = starts(start, was);
            let on_x11 = if wanted { StartMaximized::ToAsk } else { StartMaximized::Done };
            assert_eq!(StartMaximized::new(&settings, true), on_x11, "{start:?}, maximized at exit: {was}");
            assert_eq!(StartMaximized::new(&settings, false), StartMaximized::Done, "Wayland, Windows: {start:?}, {was}");
        }
    }

    /// Asked once; the window noted again once maximized, or when the desktop never does it.
    #[test]
    fn asked_once_then_noted() {
        let mut s = StartMaximized::ToAsk;
        assert_eq!([s.step(false, 1.0), s.step(false, 1.0), s.step(false, 1.5)], [Step::Ask, Step::Wait, Step::Wait]);
        assert_eq!([s.step(true, 1.6), s.step(false, 1.7), s.step(false, 9.0)], [Step::Note, Step::Note, Step::Note], "made normal by the user: left so");
        let mut never = StartMaximized::ToAsk;
        assert_eq!([never.step(false, 1.0), never.step(false, 1.0 + MAXIMIZING), never.step(false, 7.0)], [Step::Ask, Step::Note, Step::Note]);
        assert_eq!(StartMaximized::Done.step(false, 0.0), Step::Note);
    }

    /// The app's own frames, the window made as `app_start` does (#447). Each phase is a process:
    /// the window's X11 id is kept once.
    #[test]
    fn the_first_frames_of_a_maximized_start() {
        let phases: &[&str] = if cfg!(target_os = "linux") { &["x11 maximized", "x11 remember", "x11 normal", "other maximized", "other remember"] } else { &["other maximized", "other remember"] };
        if own_folder_phases("window_options::tests::the_first_frames_of_a_maximized_start", &[], phases) {
            return;
        }
        let phase = phase();
        let (x11, start) = (phase.starts_with("x11"), phase.split(' ').next_back().unwrap());
        #[cfg(target_os = "linux")]
        if x11 {
            crate::window_parent::tests::remember_made_up();
        }
        let start = match start {
            "maximized" => WindowStart::Maximized,
            "remember" => WindowStart::Remember,
            _ => WindowStart::Normal,
        };
        let dir = folder("window", &["a.png"]);
        let mut h = Harness::start_with(&format!("{}/", dir.display()), |s| (s.window_start, s.window_maximized, s.window_size) = (start, true, Some([900.0, 600.0])));
        h.app.maximize_at_start();
        let mut asked = Vec::new();
        let mut frame = |h: &mut Harness, size: [f32; 2], maximized: bool| {
            (h.size, h.maximized) = (size.into(), maximized);
            h.frame(Vec::new());
            asked.push(h.commands.iter().filter(|c| matches!(c, egui::ViewportCommand::Maximized(true))).count());
            (h.app.settings.window_size.unwrap(), h.app.settings.window_maximized)
        };
        let again = x11 && start != WindowStart::Normal;
        // Shown, not maximized yet; then larger, before the desktop says maximized.
        let first = [frame(&mut h, [900.0, 600.0], false), frame(&mut h, [1920.0, 1040.0], false)];
        if again {
            assert_eq!(first, [([900.0, 600.0], true); 2], "kept as at exit until maximized");
        } else {
            assert_eq!(first, [([900.0, 600.0], false), ([1920.0, 1040.0], false)], "noted as it is, as before");
        }
        let normal = first[1].0;
        assert_eq!(frame(&mut h, [1920.0, 1040.0], true), (normal, true), "the maximized size is not the normal one");
        assert_eq!(frame(&mut h, [1000.0, 700.0], false), ([1000.0, 700.0], false), "made normal by the user");
        assert_eq!(frame(&mut h, [1000.0, 700.0], false), ([1000.0, 700.0], false));
        assert_eq!(asked, [usize::from(again), 0, 0, 0, 0], "{phase}");
    }
}
