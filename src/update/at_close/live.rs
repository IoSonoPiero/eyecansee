//! By hand, on Linux: the helper of an AppImage's update started for real (audit P.1), by EyeCanSee
//! in a real window that eframe closes or not. The "AppImages" are made-up shell scripts in the
//! folder of the test: nothing is downloaded, and no EyeCanSee of the computer is touched.

use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui;
use egui_winit::winit::platform::wayland::EventLoopBuilderExtWayland;

use super::Then;
use crate::App;
use crate::audit_family_1::{Harness, folder, own_folder_phases, phase};
use crate::update::{Kind, Ready};

/// Helpers (`update::appimage_helper`) of this process running now.
fn helpers() -> usize {
    let me = std::process::id().to_string();
    let helper = |pid: PathBuf| {
        let parent = std::fs::read_to_string(pid.join("stat")).ok()?.rsplit(')').next()?.split_whitespace().nth(1)?.to_string();
        let line = std::fs::read(pid.join("cmdline")).ok()?;
        Some(parent == me && String::from_utf8_lossy(&line).contains("kill -0"))
    };
    std::fs::read_dir("/proc").unwrap().flatten().filter(|e| helper(e.path()) == Some(true)).count()
}

/// The files of the phases `which` and `which`-after: the new AppImage, the one it replaces, and
/// where each writes a line as it is started.
fn files(which: &str) -> [PathBuf; 3] {
    let dir = folder(&format!("helper-{which}"), &[]);
    ["EyeCanSee.AppImage.new", "EyeCanSee.AppImage", "started"].map(|n| dir.join(n))
}

fn script(which: &str, started: &std::path::Path) -> String {
    format!("#!/bin/sh\necho {which} >> '{}'\n", started.display())
}

/// An update ready, as `check` leaves it.
fn ready(which: &str) -> Ready {
    let [new, old, started] = files(which);
    for (path, name) in [(&new, "new"), (&old, "old")] {
        std::fs::write(path, script(name, &started)).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let sha = crate::update::sha256_of(&mut std::fs::File::open(&new).unwrap()).unwrap();
    Ready { version: "9.9.9".into(), kind: Kind::AppImage(old), file: new, name: String::new(), minisig: String::new(), sha }
}

/// `update::apply` itself; without the check of `install` (tested elsewhere), as the made-up file is
/// not signed. The helper keeps the output of EyeCanSee open: here that is a pipe that `cargo test`'s
/// process reads to its end before it reaps this one, which the helper would then wait for for ever.
/// So the helper gets `/dev/null`.
fn apply(ready: &Ready) -> Result<(), String> {
    let null = std::fs::File::options().write(true).open("/dev/null").unwrap();
    // SAFETY: descriptors open in this process, of which only 1 and 2 are changed, then put back.
    let output = unsafe { [1, 2].map(|fd| (fd, libc::dup(fd), libc::dup2(null.as_raw_fd(), fd))) };
    let started = crate::update::apply(ready);
    // SAFETY: as above; each copy closed once.
    output.iter().for_each(|&(fd, was, _)| unsafe {
        libc::dup2(was, fd);
        libc::close(was);
    });
    started
}

/// EyeCanSee in its window, and who uses it.
struct Played {
    app: App,
    /// The close comes at the end; otherwise it is always cancelled.
    closes: bool,
    step: usize,
    since: Instant,
    escape: bool,
}

impl Played {
    fn next(&mut self) {
        println!("step {} done, {} helpers", self.step, helpers());
        self.step += 1;
        self.since = Instant::now();
    }

    /// One step at a time, each once what it waits for is there and has stayed for half a second.
    fn play(&mut self, ctx: &egui::Context) {
        let a = &mut self.app;
        assert!(self.since.elapsed() < Duration::from_secs(30), "step {} never came, error {:?}", self.step, a.error);
        let there = match self.step {
            0 => !a.files().is_empty(),
            1 => a.zoom_of == Some(0),
            2 | 4 | 6 => a.after_turn.is_none() && a.turn_unsaved() && a.ending.at_close.then.is_none(),
            3 | 5 | 7 => a.after_turn.is_some(),
            _ => false,
        };
        if !there || self.since.elapsed() < Duration::from_millis(500) {
            return;
        }
        assert_eq!(helpers(), 0, "step {}: a helper with EyeCanSee open", self.step);
        match self.step {
            0 => a.activate(0),
            1 => a.act = Some(crate::actions::Act::Transform(crate::transform::Op::Cw, None)),
            // The red button; the question of the turned picture; Cancel. Twice.
            2 | 4 => a.close_then(ctx, Then::Update),
            3 | 5 => self.escape = true,
            // A third time, and "Don't save"; or the ✕ alone, the picture no longer turned.
            6 if self.closes => a.close_then(ctx, Then::Update),
            7 => {
                a.after_turn = None;
                a.run_after(ctx, crate::save_dialogs::After::Quit);
            }
            _ => {
                a.turn = Default::default();
                a.settings.close_to_grid = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                self.step = 7;
            }
        }
        self.next();
    }
}

impl eframe::App for Played {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if std::mem::take(&mut self.escape) {
            let key = |pressed| egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
            raw.events.extend([key(true), key(false)]);
        }
        self.app.raw_input_hook(ctx, raw);
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.logic(ctx, frame);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        self.play(ui.ctx());
        ui.ctx().request_repaint();
    }

    fn on_exit(&mut self) {
        assert_eq!(self.step, 8, "the window closed too early");
        assert_eq!(helpers(), usize::from(self.closes), "helpers with the window closed");
        self.app.on_exit();
    }
}

fn window(closes: bool) {
    let which = phase();
    let pictures = folder(&format!("pictures-{which}"), &["a.png"]);
    let options = eframe::NativeOptions {
        // The tests are not in the main thread.
        event_loop_builder: Some(Box::new(|b| {
            b.with_any_thread(true);
        })),
        ..Default::default()
    };
    let made = move |cc: &eframe::CreationContext| {
        let mut app = Harness::app(&cc.egui_ctx, &format!("{}/", pictures.display()), |_| {});
        app.update = Some(ready(&which));
        app.ending.at_close.update = apply;
        Ok(Box::new(Played { app, closes, step: 0, since: Instant::now(), escape: false }) as Box<dyn eframe::App>)
    };
    eframe::run_native("EyeCanSee test", options, Box::new(made)).unwrap();
}

/// Audit P.1 with the real helper. `cancelled`: the red button and Cancel twice, no helper at any
/// time; the window then closed with the ✕: the old AppImage stays, and nothing is started. `closed`:
/// the same, then the button once more and "Don't save": one helper, which puts the new AppImage in
/// place of the old one once the process has ended, and starts it once. What each left is looked
/// at by a process after it.
#[test]
#[ignore = "a real window, on a Wayland screen of its own (mutter --headless)"]
fn p1_the_helper_starts_only_as_it_closes_live() {
    let name = "update::at_close::live::p1_the_helper_starts_only_as_it_closes_live";
    if own_folder_phases(name, &[], &["cancelled", "cancelled-after", "closed", "closed-after"]) {
        return;
    }
    let phase = phase();
    let Some(which) = phase.strip_suffix("-after") else { return window(phase == "closed") };
    std::thread::sleep(Duration::from_secs(2));
    let [new, old, started] = files(which);
    let log = std::fs::read_to_string(&started).unwrap_or_default();
    let in_place = std::fs::read_to_string(&old).unwrap();
    println!("{which}: started {log:?}, the new file still beside the old one: {}", new.exists());
    if which == "closed" {
        assert_eq!((log.as_str(), new.exists()), ("new\n", false), "the new AppImage not started once");
        assert_eq!(in_place, script("new", &started), "the new AppImage not in place of the old one");
    } else {
        assert_eq!((log.as_str(), new.exists()), ("", true), "something started by a cancelled close");
        assert_eq!(in_place, script("old", &started), "the old AppImage replaced");
    }
}
