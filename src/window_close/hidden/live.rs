//! By hand, on Linux: EyeCanSee in a real window that the compositor stops showing (minimized, or
//! covered whole by another window), then asked to close. eframe itself decides whether a frame
//! is drawn or `logic` runs alone, and whether the window closes.

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use eframe::egui;
use egui_winit::winit::platform::wayland::EventLoopBuilderExtWayland;

use crate::App;
use crate::audit_family_1::{Harness, folder, own_folder_phases, phase};

const NAME: &str = "window_close::hidden::live::a_window_not_shown_asks_before_it_closes_live";

/// The last step: the window may close.
const END: usize = 6;

/// EyeCanSee in its window, and who uses it.
struct Played {
    app: App,
    /// Covered by another window, taken away later; otherwise minimized, for good (on Wayland a
    /// window cannot bring itself up).
    covered: bool,
    cover: Option<Child>,
    step: usize,
    since: Instant,
    /// The last frame drawn.
    drawn: Instant,
}

impl Played {
    fn next(&mut self) {
        println!("step {} done", self.step);
        self.step += 1;
        self.since = Instant::now();
    }

    /// The picture forgotten, and the window closed.
    fn end(&mut self, ctx: &egui::Context) {
        self.app.after_turn = None;
        self.app.turn = Default::default();
        self.app.ending.hidden = Default::default();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        self.step = END;
    }

    /// In a frame drawn: one step at a time, each once what it waits for has stayed half a second.
    fn play(&mut self, ctx: &egui::Context) {
        let a = &self.app;
        let there = match self.step {
            0 => !a.files().is_empty(),
            1 => a.zoom_of == Some(0),
            2 => a.turn_unsaved(),
            // Drawn again, the window that covered it gone: the question of the ✕.
            5 => a.after_turn.is_some(),
            _ => false,
        };
        if !there || self.since.elapsed() < Duration::from_millis(500) {
            return;
        }
        match self.step {
            0 => self.app.activate(0),
            1 => self.app.act = Some(crate::actions::Act::Transform(crate::transform::Op::Cw, None)),
            2 if self.covered => self.cover = Some(cover()),
            2 => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
            _ => return self.end(ctx),
        }
        self.next();
    }

    /// At every pass, drawn or not.
    fn tick(&mut self, ctx: &egui::Context) {
        assert!(self.since.elapsed() < Duration::from_secs(30), "step {} never came, error {:?}", self.step, self.app.error);
        match self.step {
            // No frame for a second, `logic` still running: the close, as the compositor gives it
            // (eframe puts both in the next input as the same event).
            3 if self.drawn.elapsed() > Duration::from_secs(1) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                self.next();
            }
            // Still open after some passes, each given the close again; no question without a frame.
            4 if self.since.elapsed() > Duration::from_millis(1500) => {
                assert!(self.app.turn_unsaved() && self.app.after_turn.is_none(), "the question opened with no frame drawn");
                match self.cover.take() {
                    Some(mut cover) => {
                        cover.kill().unwrap();
                        cover.wait().unwrap();
                        self.next();
                    }
                    None => self.end(ctx),
                }
            }
            _ => {}
        }
        if (3..END).contains(&self.step) {
            ctx.request_repaint();
        }
    }
}

impl eframe::App for Played {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.app.raw_input_hook(ctx, raw);
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.logic(ctx, frame);
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.drawn = Instant::now();
        self.app.ui(ui, frame);
        self.play(ui.ctx());
        ui.ctx().request_repaint();
    }

    fn on_exit(&mut self) {
        if let Some(mut cover) = self.cover.take() {
            let _ = cover.kill();
            let _ = cover.wait();
        }
        assert_eq!(self.step, END, "EyeCanSee closed with its window not shown and a picture turned and not saved, without asking");
        self.app.on_exit();
    }
}

fn options(viewport: egui::ViewportBuilder) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport,
        // The tests are not in the main thread.
        event_loop_builder: Some(Box::new(|b| {
            b.with_any_thread(true);
        })),
        ..Default::default()
    }
}

/// Another program's window over the whole screen: this test again, in the phase "cover".
fn cover() -> Child {
    let mut child = Command::new(std::env::current_exe().unwrap());
    child.args(["--exact", NAME, "--include-ignored", "--nocapture", "--test-threads=1"]).env("AUDIT_PHASE", "cover");
    child.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap()
}

/// The window of `cover`, until it is killed.
struct Cover;

impl eframe::App for Cover {
    fn ui(&mut self, _: &mut egui::Ui, _: &mut eframe::Frame) {}
}

fn window(covered: bool) {
    let pictures = folder(&format!("pictures-{}", phase()), &["a.png"]);
    let made = move |cc: &eframe::CreationContext| {
        // The ✕ closes EyeCanSee from the viewer, after its question.
        let app = Harness::app(&cc.egui_ctx, &format!("{}/", pictures.display()), |s| s.close_to_grid = false);
        let now = Instant::now();
        Ok(Box::new(Played { app, covered, cover: None, step: 0, since: now, drawn: now }) as Box<dyn eframe::App>)
    };
    eframe::run_native("EyeCanSee test", options(Default::default()), Box::new(made)).unwrap();
}

/// A picture turned and not saved in the viewer; the window no longer shown; a second later, the
/// close. `minimized`: EyeCanSee is still open a second and a half later, the picture still
/// turned (before, it closed at once). `covered`: the same, then the window over it goes, and the
/// first frame drawn has the question of the ✕.
#[test]
#[ignore = "real windows, on a Wayland screen of its own (mutter --headless)"]
fn a_window_not_shown_asks_before_it_closes_live() {
    if own_folder_phases(NAME, &[], &["minimized", "covered"]) {
        return;
    }
    match phase().as_str() {
        "cover" => eframe::run_native("EyeCanSee test cover", options(egui::ViewportBuilder::default().with_fullscreen(true)), Box::new(|_| Ok(Box::new(Cover) as Box<dyn eframe::App>))).unwrap(),
        phase => window(phase == "covered"),
    }
}
