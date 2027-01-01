//! The app without a screen for the tests of the audit, family 1 and after (`Harness`), the folder
//! of each run (`guard`, `own_folder`, `folder`) and the checks shared by the tests of the windows
//! over the grid and the viewer (#311).

use std::path::{Path, PathBuf};

use eframe::egui;

use crate::App;
use crate::settings::Settings;


/// The variables that `run.sh` and `own_folder` point into the folder of a run: settings, cache,
/// data (the system trash), temporary files.
const RUN_VARS: &[(&str, &str)] = &[("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache"), ("XDG_DATA_HOME", "data"), ("TMPDIR", "tmp"), ("APPDATA", "config"), ("LOCALAPPDATA", "cache"), ("TEMP", "tmp"), ("TMP", "tmp")];

/// The folder of this run (`AUDIT_ENV`, made by `run.sh` or `own_folder`): the test stops at once
/// if settings, cache or data could be the user's, or if it could talk to the copy of EyeCanSee open.
pub(crate) fn guard() -> PathBuf {
    let env = |v: &str| std::env::var(v).unwrap_or_default();
    let run = env("AUDIT_ENV");
    assert!(!run.is_empty() && run.contains("famiglia1-tools"), "run through run.sh or own_folder: AUDIT_ENV={run:?}");
    let vars: &[&str] = if cfg!(windows) { &["APPDATA", "LOCALAPPDATA", "TEMP"] } else { &["XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME", "TMPDIR"] };
    for v in vars {
        assert!(env(v).starts_with(&run), "{v} not in the folder of this run: {:?}", env(v));
    }
    assert_eq!(env("EYECANSEE_MULTI"), "1", "the single instance would reach the user's copy");
    // On Windows `canonicalize` gives "\\?\C:\…", which is no address a user types or Windows hands
    // to a program: started on it the app could not list it and opened the home folder (CI red from
    // 113f93b, f5_reads_again_only_the_folder_open). The same path written as everywhere else.
    PathBuf::from(PathBuf::from(run).canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\"))
}

/// For a test fixed and no longer ignored, run by `cargo test` with the others: unless it already
/// runs in a folder of its own (`run.sh`, or this child), the test `name` (its path, as `cargo test`
/// lists it) runs again in a child process of this test binary, with settings, cache, data and
/// temporary files in a new folder deleted at the end, and `EYECANSEE_MULTI=1`. `true` in the
/// parent once the child passed: the test returns. A child that fails fails the test.
pub(crate) fn own_folder(name: &str) -> bool {
    own_folder_with(name, &[])
}

/// `own_folder`, with `vars` set in the child too (such as `EYECANSEE_LOG`, read once per process).
pub(crate) fn own_folder_with(name: &str, vars: &[(&str, &std::ffi::OsStr)]) -> bool {
    own_folder_phases(name, vars, &[""])
}

/// `own_folder_with`, the child started once for each of `phases` (`phase` tells it which), one
/// after the other and all in the same folder: a program closed, then started again on its own
/// settings and data. Every phase runs, also after one that failed (the last ones tidy up).
pub(crate) fn own_folder_phases(name: &str, vars: &[(&str, &std::ffi::OsStr)], phases: &[&str]) -> bool {
    if std::env::var_os("AUDIT_ENV").is_some() {
        return false;
    }
    let run = std::env::temp_dir().join(format!("eyecansee-famiglia1-tools-{}-{}", std::process::id(), name.replace("::", "-")));
    let mut failed = Vec::new();
    for phase in phases {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child.args(["--exact", name, "--include-ignored", "--nocapture", "--test-threads=1"]).env("AUDIT_ENV", &run).env("AUDIT_PHASE", phase).env("EYECANSEE_MULTI", "1");
        child.envs(vars.iter().copied());
        for (var, sub) in RUN_VARS {
            std::fs::create_dir_all(run.join(sub)).unwrap();
            child.env(var, run.join(sub));
        }
        let out = child.output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        if phases.len() > 1 {
            println!("--- {name}, phase {phase:?}:\n{text}");
        }
        // `--exact` with a wrong name runs nothing and passes.
        if !(out.status.success() && text.contains("1 passed")) {
            failed.push(format!("{name} in its own folder, phase {phase:?}, {}:\n{text}", out.status));
        } else {
            // What the child skipped, said to it only: the output of one that fails is shown whole.
            text.lines().filter(|l| l.starts_with("SKIPPED ")).for_each(crate::test_skip::say);
        }
    }
    let _ = std::fs::remove_dir_all(&run);
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    true
}

/// `own_folder`, with an `ffmpeg` first in `PATH` that gives no answer for as long as the child runs:
/// the system's FFmpeg is looked for once per process, so the child is the first to ask (#398).
#[cfg(unix)]
pub(crate) fn own_folder_with_slow_ffmpeg(name: &str) -> bool {
    own_folder_with_ffmpeg(name, "exec cat \"$0.wait\"")
}

/// `own_folder`, with an `ffmpeg` first in `PATH` that is the shell `script`. Beside it `ffmpeg.wait`,
/// a pipe nothing is written to: what reads it waits until the child is over, and is left by none.
#[cfg(unix)]
pub(crate) fn own_folder_with_ffmpeg(name: &str, script: &str) -> bool {
    use std::os::unix::{ffi::OsStrExt, fs::PermissionsExt};
    if std::env::var_os("AUDIT_ENV").is_some() {
        return false;
    }
    let dir = std::env::temp_dir().join(format!("eyecansee-slow-ffmpeg-{}-{}", std::process::id(), name.replace("::", "-")));
    std::fs::create_dir_all(&dir).unwrap();
    let fake = dir.join("ffmpeg");
    std::fs::write(&fake, format!("#!/bin/sh\n{script}\n")).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let pipe = dir.join("ffmpeg.wait");
    let c_path = std::ffi::CString::new(pipe.as_os_str().as_bytes()).unwrap();
    // SAFETY: `c_path` is a valid NUL-terminated path that outlives the call.
    assert_eq!(unsafe { libc::mkfifo(c_path.as_ptr(), 0o600) }, 0, "the pipe");
    let old = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(std::iter::once(dir.clone()).chain(std::env::split_paths(&old))).unwrap();
    // A failure is said at the end: the readers are let go also then.
    let ran = std::panic::catch_unwind(|| own_folder_with(name, &[("PATH", path.as_os_str())]));
    // Open for reading too, it waits for no reader; closed once the folder is gone, so that none comes after.
    let end = std::fs::File::options().read(true).write(true).open(&pipe).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    drop(end);
    ran.unwrap_or_else(|e| std::panic::resume_unwind(e))
}

/// The phase of `own_folder_phases` this child runs ("" for `own_folder`).
pub(crate) fn phase() -> String {
    std::env::var("AUDIT_PHASE").unwrap_or_default()
}

/// A folder of this run with small images in it, `names` (PNG data, whatever the name says).
pub(crate) fn folder(name: &str, names: &[&str]) -> PathBuf {
    let dir = guard().join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(8, 6).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    for n in names {
        std::fs::write(dir.join(n), &png).unwrap();
    }
    dir
}

/// A folder made under `top` whose path is `len` characters long as Windows counts them (UTF-16,
/// without `\\?\`): what works up to its old limit of 260, and what past it (TD12B, D231).
pub(crate) fn folder_of_length(top: &Path, len: usize) -> PathBuf {
    let mut dir = top.to_path_buf();
    loop {
        let room = len.saturating_sub(dir.to_string_lossy().encode_utf16().count());
        match room {
            0 => break,
            1 => panic!("{dir:?} cannot be made {len} characters long"),
            // The separator, then the name; never one character left for the next.
            _ => dir.push("f".repeat(if room > 60 { 40 } else { room - 1 })),
        }
    }
    assert_eq!(dir.to_string_lossy().encode_utf16().count(), len, "the temporary folder is too long for this: {top:?}");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The texts of `shapes`, with the rectangle each one covers.
fn painted<'a>(shapes: impl Iterator<Item = &'a egui::Shape>, out: &mut Vec<(String, egui::Rect)>) {
    for s in shapes {
        match s {
            egui::Shape::Vec(v) => painted(v.iter(), out),
            egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.visual_bounding_rect())),
            _ => {}
        }
    }
}

/// `shapes` with the groups (`Shape::Vec`) opened, in the order painted.
fn flat<'a>(shapes: impl Iterator<Item = &'a egui::Shape>, out: &mut Vec<egui::Shape>) {
    for s in shapes {
        match s {
            egui::Shape::Vec(v) => flat(v.iter(), out),
            s => out.push(s.clone()),
        }
    }
}

/// The longest wait for the video player (`Harness::until_within`), as any other.
pub(crate) const PLAYER_SECS: u64 = crate::test_wait::SECS;

/// The app without a screen, started on `dir` as from the command line.
pub(crate) struct Harness {
    pub ctx: egui::Context,
    pub app: App,
    frame: eframe::Frame,
    /// Full screen was asked of the window (F11), in some frame since the start.
    pub full_asked: bool,
    /// The last full screen asked of the window: in (`true`) or out (`false`) (#358).
    pub full_wanted: Option<bool>,
    /// The window is at full screen, as the window tells the app in every frame (#358).
    pub full: bool,
    /// The window is maximized, as the window tells the app in every frame (#447).
    pub maximized: bool,
    /// What the app asked of the window in the last frame.
    pub commands: Vec<egui::ViewportCommand>,
    /// The text put on the clipboard in the last frame, if any.
    pub copied: Option<String>,
    /// The window's ✕ is pressed in the next frame (`close`).
    closing: bool,
    /// The frames with one of these keys run in two passes, as egui runs a frame when a pass asks
    /// to be discarded (`request_discard`: a new grid, a bar measured); the second pass gets no
    /// events (#360).
    pub two_passes: Vec<egui::Key>,
    /// The control given the keyboard at the start of the second pass of the next frame in two
    /// passes, as egui's end of the first pass gives it after an arrow (WK).
    pub focus_between: Option<egui::Id>,
    /// The size of the window, in points (1280 × 800 unless a test makes it narrower).
    pub size: egui::Vec2,
    /// When on, the texts painted in the last frame, each with where it was drawn (`painted`).
    pub keep_painted: bool,
    pub painted: Vec<(String, egui::Rect)>,
    /// The rectangle each text of `painted` was clipped to: outside it the text is not seen.
    pub painted_clip: Vec<egui::Rect>,
    /// With `keep_painted`, every shape of the last frame, in the order painted, groups opened.
    pub shapes: Vec<egui::Shape>,
    /// The rectangle each shape of `shapes` was clipped to.
    pub shapes_clip: Vec<egui::Rect>,
    /// What a screen reader is told in the last frame (`nodes`).
    told: Option<egui::accesskit::TreeUpdate>,
    /// The texts a screen reader says by themselves (`Live`): those of the last frame with their
    /// nodes, and every one said until now, a node come or with another text (as AccessKit does).
    live: Vec<(egui::accesskit::NodeId, String)>,
    pub announced: Vec<String>,
    /// The window's clock given to the next frames, in seconds (egui's `RawInput::time`); `None`:
    /// egui's own, a sixtieth of a second more at each frame.
    pub clock: Option<f64>,
    /// The window not focused, another program's in front (egui's `RawInput::focused`).
    pub away: bool,
}

/// The probe of HEIC stopped and waited for, as EyeCanSee does on the way out (`App::at_exit`): a
/// probe still in libheif when the test process ends crashed it after "1 passed" (HP1).
impl Drop for Harness {
    fn drop(&mut self) {
        crate::heic_write::stop_probe(std::time::Duration::from_secs(5));
    }
}

impl Harness {
    pub fn new(dir: &Path) -> Self {
        Self::open(&format!("{}/", dir.display()))
    }

    /// Started on `address`, a folder.
    pub fn open(address: &str) -> Self {
        let mut h = Self::start(address);
        h.until(|app| !app.files().is_empty(), "the folder listed");
        h
    }

    /// Started on `address`, without waiting for anything.
    pub fn start(address: &str) -> Self {
        Self::start_with(address, |_| {})
    }

    /// `start`, with the settings of the tests changed by `change` first.
    pub fn start_with(address: &str, change: impl FnOnce(&mut Settings)) -> Self {
        let ctx = egui::Context::default();
        let app = Self::app(&ctx, address, change);
        Harness { ctx, app, frame: eframe::Frame::_new_kittest(), full_asked: false, full_wanted: None, full: false, maximized: false, commands: Vec::new(), copied: None, closing: false, two_passes: Vec::new(), focus_between: None, size: egui::vec2(1280.0, 800.0), keep_painted: false, painted: Vec::new(), painted_clip: Vec::new(), shapes: Vec::new(), shapes_clip: Vec::new(), told: None, live: Vec::new(), announced: Vec::new(), clock: None, away: false }
    }

    /// The app of `start_with` alone, also for a test with a real window.
    pub fn app(ctx: &egui::Context, address: &str, change: impl FnOnce(&mut Settings)) -> App {
        guard();
        let mut settings = Settings { check_updates: false, tips: false, local_permanent: true, servers_plain_warned: true, ..Settings::default() };
        // The first-start window closed already, or it would come over the grid (PAV).
        settings.welcome_seen = true;
        settings.addons_offered = crate::component::addons().iter().map(|a| a.component.kind.to_string()).collect();
        change(&mut settings);
        let mut app = App::new(ctx, settings, Some(address.to_string()));
        // Never a copy that asks to be counted (#443), wherever the test program runs from: copied
        // out of `target` on Windows it is a zip for `copy_count`, and the first-start
        // window came over the grid and the viewer with that question, taking the clicks (SCW,
        // 23/12). The tests of the question turn it on after the start.
        app.first_start_after.count = false;
        app
    }

    /// One frame, with `events` (keys) as the window would give them.
    pub fn frame(&mut self, events: Vec<egui::Event>) {
        let twice = events.iter().any(|e| matches!(e, egui::Event::Key { key, .. } if self.two_passes.contains(key)));
        let mut raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.size)), events, max_texture_side: Some(16384), time: self.clock, focused: !self.away, ..Default::default() };
        if self.full {
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().fullscreen = Some(true);
        }
        if self.maximized {
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().maximized = Some(true);
        }
        if std::mem::take(&mut self.closing) {
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        }
        eframe::App::raw_input_hook(&mut self.app, &self.ctx, &mut raw);
        let (app, frame) = (&mut self.app, &mut self.frame);
        let between = if twice { self.focus_between.take() } else { None };
        let mut out = self.ctx.run_ui(raw, |ui| {
            if twice && ui.ctx().current_pass_index() == 0 {
                ui.ctx().request_discard("the test harness: a frame in two passes (#360)");
            }
            if let Some(id) = between.filter(|_| ui.ctx().current_pass_index() == 1) {
                ui.ctx().memory_mut(|m| m.request_focus(id));
            }
            eframe::App::ui(app, ui, frame)
        });
        assert!(!twice || out.platform_output.num_completed_passes == 2, "egui ran the frame in {} passes, not two", out.platform_output.num_completed_passes);
        let full = |c: &egui::ViewportCommand| matches!(c, egui::ViewportCommand::Fullscreen(_));
        self.full_asked |= out.viewport_output.values().any(|v| v.commands.iter().any(full));
        let wanted = out.viewport_output.values().flat_map(|v| &v.commands).filter_map(|c| if let egui::ViewportCommand::Fullscreen(f) = c { Some(*f) } else { None }).next_back();
        self.full_wanted = wanted.or(self.full_wanted);
        self.commands = out.viewport_output.values().flat_map(|v| v.commands.iter().cloned()).collect();
        self.copied = out.platform_output.commands.iter().filter_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }).next_back();
        self.told = out.platform_output.accesskit_update.take();
        let spoken = |n: &egui::accesskit::Node| n.live().is_some_and(|l| l != egui::accesskit::Live::Off);
        let live: Vec<_> = self.told.iter().flat_map(|t| &t.nodes).filter(|(_, n)| spoken(n)).map(|(id, n)| (*id, n.label().unwrap_or_default().to_string())).collect();
        self.announced.extend(live.iter().filter(|l| !self.live.contains(l)).map(|l| l.1.clone()));
        self.live = live;
        // No painter: the textures are dropped as handled.
        out.textures_delta.clear();
        if self.keep_painted {
            self.painted.clear();
            self.painted_clip.clear();
            self.shapes.clear();
            self.shapes_clip.clear();
            for c in &out.shapes {
                painted(std::iter::once(&c.shape), &mut self.painted);
                self.painted_clip.resize(self.painted.len(), c.clip_rect);
                flat(std::iter::once(&c.shape), &mut self.shapes);
                self.shapes_clip.resize(self.shapes.len(), c.clip_rect);
            }
        }
    }

    /// One frame: its controls and texts as a screen reader is told them (`Context::enable_accesskit`
    /// first).
    pub fn nodes(&mut self) -> Vec<egui::accesskit::Node> {
        self.frame(Vec::new());
        self.told.take().expect("no accessibility tree").nodes.into_iter().map(|(_, n)| n).collect()
    }

    /// `text` was painted in the last frame inside the rectangle it was clipped to: seen on screen,
    /// not only drawn (#380: the grey drawn past the field's clip was never seen, AC of 5/12).
    pub fn visible(&self, text: &str) -> bool {
        self.painted.iter().zip(&self.painted_clip).any(|((t, r), clip)| t == text && clip.expand(0.5).contains_rect(*r))
    }

    /// The pictures drawn larger than an icon in the last frame (`keep_painted`): for each textured
    /// quad, its texture, whether it is wider than tall, and the corner of the texture at its top
    /// left, 0 or 1 on each side ((0, 0): drawn as it is; otherwise flipped or turned).
    pub fn large_pictures(&self) -> Vec<(egui::TextureId, bool, [u8; 2])> {
        self.shapes
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() && m.vertices.len() == 4 => {
                    let r = egui::Rect::from_points(&m.vertices.iter().map(|v| v.pos).collect::<Vec<_>>());
                    let uv = egui::Rect::from_points(&m.vertices.iter().map(|v| v.uv).collect::<Vec<_>>());
                    let top_left = m.vertices.iter().min_by(|a, b| (a.pos.x + a.pos.y).total_cmp(&(b.pos.x + b.pos.y)))?;
                    let corner = |at: f32, min: f32, max: f32| u8::from(at - min > max - at);
                    let at = [corner(top_left.uv.x, uv.min.x, uv.max.x), corner(top_left.uv.y, uv.min.y, uv.max.y)];
                    (r.width() > 100.0 || r.height() > 100.0).then_some((m.texture_id, r.width() > r.height(), at))
                }
                _ => None,
            })
            .collect()
    }

    /// One frame in which the window's ✕ is pressed: whether the app lets the window close (it
    /// does when it does not answer `CancelClose`).
    pub fn close(&mut self) -> bool {
        self.closing = true;
        self.frame(Vec::new());
        !self.commands.contains(&egui::ViewportCommand::CancelClose)
    }

    /// Frames until `done`, `test_wait::SECS` at most.
    #[track_caller]
    pub fn until(&mut self, done: impl Fn(&App) -> bool, what: &str) {
        self.until_within(crate::test_wait::SECS, done, what);
    }

    /// Frames until `done`, `secs` at most (`PLAYER_SECS` for what waits on the video player).
    #[track_caller]
    pub fn until_within(&mut self, secs: u64, done: impl Fn(&App) -> bool, what: &str) {
        let wait = crate::test_wait::Wait::within(secs);
        while !done(&self.app) {
            let a = &self.app;
            wait.check(|| format!("{what} (base {:?}, folder {:?}, error {:?}, address form {})", a.base, a.dir, a.error, a.open_address.is_some()));
            self.frame(Vec::new());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    pub fn key(&mut self, key: egui::Key) {
        self.key_with(key, egui::Modifiers::NONE);
    }

    pub fn key_with(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        let ev = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![ev(true), ev(false)]);
    }

    /// Shift pressed (`down`) or let go, alone in its frame, as the window gives it (`Order`).
    pub fn shift(&mut self, down: bool, order: Order) {
        self.frame(modifier_events(egui::Key::ShiftLeft, egui::Modifiers::SHIFT, down, order));
    }

    /// Tab pressed and let go in frames of their own, Shift down meanwhile or not (`shift` before it).
    pub fn tab(&mut self, shift: bool) {
        let [press, release] = tab_events(shift);
        self.frame(vec![press]);
        self.frame(vec![release]);
        self.frame(Vec::new());
    }

    /// The controls on screen by id, as a screen reader names them (`Context::enable_accesskit`
    /// first): what each is called, or its kind.
    pub fn names(&mut self) -> std::collections::HashMap<egui::accesskit::NodeId, String> {
        self.frame(Vec::new());
        let nodes = self.told.take().expect("no accessibility tree").nodes;
        let own = |n: &egui::accesskit::Node| n.label().or(n.value()).map(str::to_string);
        let by: std::collections::HashMap<_, _> = nodes.iter().map(|(id, n)| (*id, own(n))).collect();
        nodes.iter().map(|(id, n)| (*id, own(n).or_else(|| by.get(n.labelled_by().first()?)?.clone()).unwrap_or_else(|| format!("{:?}", n.role())))).collect()
    }

    /// What a screen reader says has the keyboard in the last frame (`Context::enable_accesskit`
    /// first): the control of egui that has it, or the item the window says has it
    /// (`App::reader_on`), which must be told too; `None`: the window alone.
    pub fn heard(&self) -> Option<String> {
        self.heard_node().map(|n| n.label().unwrap_or_default().to_string())
    }

    /// The name of the window a screen reader is told in the last frame.
    pub fn window_named(&self) -> Option<&str> {
        let told = self.told.as_ref().expect("no accessibility tree");
        told.nodes.iter().find(|(id, _)| *id == egui::accesskit_root_id().accesskit_id()).and_then(|(_, n)| n.label())
    }

    /// Whether the item of `heard` is said open or closed; `None`: neither.
    pub fn heard_open(&self) -> Option<bool> {
        self.heard_node()?.is_expanded()
    }

    /// The node of `heard`, of an item the window says has the keyboard.
    pub fn heard_id(&self) -> Option<egui::accesskit::NodeId> {
        let told = self.told.as_ref()?;
        told.nodes.iter().find(|(id, _)| *id == told.focus)?.1.active_descendant()
    }

    fn heard_node(&self) -> Option<&egui::accesskit::Node> {
        let told = self.told.as_ref().expect("no accessibility tree");
        let node = |id| told.nodes.iter().find(|(n, _)| *n == id).map(|(_, n)| n);
        let focus = node(told.focus).expect("the control with the keyboard not told");
        match focus.active_descendant() {
            Some(id) => Some(node(id).expect("the item with the keyboard not told")),
            None => Some(focus).filter(|n| n.role() != egui::accesskit::Role::Window),
        }
    }

    /// Those of the controls `ids` a screen reader has no name for (`Context::enable_accesskit`
    /// first), each with its kind, its place, what it holds and its hint, which are no names: a
    /// field would be called by what is typed in it, a slider by its number.
    pub fn nameless(&mut self, ids: &[egui::Id]) -> Vec<String> {
        self.frame(Vec::new());
        let nodes: std::collections::HashMap<_, _> = self.told.take().expect("no accessibility tree").nodes.into_iter().collect();
        let own = |n: &egui::accesskit::Node| {
            let name = if n.role() == egui::accesskit::Role::Label { n.value() } else { n.label() };
            name.is_some_and(|l| !l.trim().is_empty())
        };
        let named = |n: &egui::accesskit::Node| own(n) || n.labelled_by().iter().any(|by| nodes.get(by).is_some_and(own));
        let said = |id: &egui::Id| match nodes.get(&id.accesskit_id()) {
            Some(n) if named(n) => None,
            Some(n) => Some(format!("{:?} {id:?} at {:?}, value {:?}, hint {:?}", n.role(), self.ctx.read_response(*id).map(|r| r.rect), n.value(), n.placeholder())),
            None => Some(format!("not told {id:?}")),
        };
        ids.iter().filter_map(said).collect()
    }

    /// Nothing has the keyboard, as after a click on the body of a window.
    pub fn blur(&mut self) {
        self.ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    /// A widget has the keyboard, as the button that opened a question inside a form.
    pub fn focus_somewhere(&mut self) {
        self.ctx.memory_mut(|m| m.request_focus(egui::Id::unique("the button that opened it")));
    }

    /// A click of the left button at `at`, the pointer left there.
    pub fn click(&mut self, at: egui::Pos2) {
        self.click_with(at, egui::PointerButton::Primary);
    }

    /// A click of `button` at `at`, the pointer left there.
    pub fn click_with(&mut self, at: egui::Pos2, button: egui::PointerButton) {
        let button = |pressed| egui::Event::PointerButton { pos: at, button, pressed, modifiers: egui::Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
        self.frame(Vec::new());
    }
}

/// How winit gives a modifier: on Linux the key itself, then the modifiers held; on Windows the
/// modifiers first, so the key comes with itself among them.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Order {
    Linux,
    Windows,
}

/// The modifier `key` alone, `held` once it is down, pressed (`down`) or let go.
pub(crate) fn modifier_events(key: egui::Key, held: egui::Modifiers, down: bool, order: Order) -> Vec<egui::Event> {
    let after = if down { held } else { egui::Modifiers::NONE };
    let before = if down { egui::Modifiers::NONE } else { held };
    let event = |modifiers| egui::Event::Key { key, physical_key: Some(key), pressed: down, repeat: false, modifiers };
    match order {
        Order::Linux => vec![event(before), egui::Event::ModifiersChanged(after)],
        Order::Windows => vec![egui::Event::ModifiersChanged(after), event(after)],
    }
}

/// Tab pressed, then let go, with Shift down or not.
pub(crate) fn tab_events(shift: bool) -> [egui::Event; 2] {
    let modifiers = if shift { egui::Modifiers::SHIFT } else { egui::Modifiers::NONE };
    [true, false].map(|pressed| egui::Event::Key { key: egui::Key::Tab, physical_key: Some(egui::Key::Tab), pressed, repeat: false, modifiers })
}

/// #311: a window with fields open over the grid (`open`), nothing focused (a click on its
/// body): the keys of the grid and the shortcuts reach nothing under it, the window stays alone.
pub(crate) fn keys_stay_in_window(h: &mut Harness, open: impl Fn(&App) -> bool) {
    use egui::{Key, Modifiers};
    let ctrl = Modifiers::COMMAND;
    (h.app.cursor, h.app.selected, h.app.focus) = (true, 0, crate::Focus::Grid);
    let keys = [(Key::ArrowRight, Modifiers::NONE), (Key::ArrowDown, Modifiers::NONE), (Key::End, Modifiers::NONE), (Key::Delete, Modifiers::NONE), (Key::F2, Modifiers::NONE), (Key::E, ctrl), (Key::N, ctrl), (Key::N, ctrl | Modifiers::SHIFT), (Key::B, ctrl), (Key::D, ctrl)];
    for (key, modifiers) in keys {
        h.blur();
        h.key_with(key, modifiers);
        h.frame(Vec::new());
        let a = &h.app;
        let forms = [a.rename.is_some(), a.new_folder.is_some(), a.new_image.is_some(), a.options].iter().filter(|o| **o).count();
        assert!(open(a) && forms == 1, "{key:?} {modifiers:?}: the window closed, or another came");
        assert!((a.cursor, a.selected) == (true, 0) && a.marked.is_empty(), "{key:?}: the grid moved under the window");
        assert!(a.delete_restore.delete_confirm.is_none() && a.editor.is_none() && a.batch.is_none() && a.duplicates.is_none() && a.viewing.is_none(), "{key:?} {modifiers:?}: reached the app under the window");
    }
}

/// The viewer open on b.png, the middle one of three (the arrows, Home and End would move it),
/// turned and not saved, for a window over it (#311).
pub(crate) fn turned_middle(name: &str) -> Harness {
    let mut h = Harness::new(&folder(name, &["a.png", "b.png", "c.png"]));
    h.app.activate(1);
    h.until(|app| app.zoom_of == Some(1), "b.png shown");
    h.app.act = Some(crate::actions::Act::Transform(crate::transform::Op::Cw, None));
    h.frame(Vec::new());
    assert!(h.app.turn_unsaved(), "b.png turned, not saved");
    h
}

/// A picture as `Harness::large_pictures` sees it drawn: texture, wider than tall, top left corner.
pub(crate) type Drawn = (egui::TextureId, bool, [u8; 2]);

/// The viewer open on the photo `file`, 400 × 300 (wide as it is on disk) in the format its name
/// says, alone in a folder `name` of this run, then turned or flipped by `op` and not saved; in
/// English, what is drawn kept. With how the photo was drawn before `op` and after it (RF).
pub(crate) fn turned_photo(name: &str, file: &str, op: crate::transform::Op) -> (Harness, Drawn, Drawn) {
    let dir = folder(name, &[]);
    image::DynamicImage::new_rgb8(400, 300).save(dir.join(file)).unwrap();
    let mut h = Harness::new(&dir);
    h.app.i18n = crate::i18n::I18n::new("en");
    h.app.activate(0);
    h.until(|app| app.zoom_of == Some(0) && app.full.contains_key(&0), "the photo shown");
    h.keep_painted = true;
    h.frame(Vec::new());
    let before = h.large_pictures();
    assert!(before.len() == 1 && before[0].1 && before[0].2 == [0, 0], "{file} not drawn as it is: {before:?}");
    h.app.act = Some(crate::actions::Act::Transform(op, None));
    h.frame(Vec::new());
    h.frame(Vec::new());
    let turned = h.large_pictures();
    assert!(turned.len() == 1 && turned != before, "{op:?}: {file} not drawn turned: {turned:?}");
    assert!(h.app.turn_unsaved() && h.visible(" Changed, not saved "), "{op:?}: {file} not changed");
    (h, before[0], turned[0])
}

/// Frames until `done` (10 s at most), then ten more, after a save of the photo of
/// `turned_photo`: in none is it drawn as before its turn (`before`), and its own texture, when
/// drawn, is drawn turned (`turned`). The frames without a picture (a page over it, the new file
/// being read) are counted.
pub(crate) fn never_undone(h: &mut Harness, (before, turned): (Drawn, Drawn), done: impl Fn(&App, &[Drawn]) -> bool, what: &str) -> usize {
    let (wait, mut empty, mut after) = (crate::test_wait::Wait::new(), 0, None);
    while after.is_none_or(|n| n < 10) {
        h.frame(Vec::new());
        let drawn = h.large_pictures();
        assert!(!drawn.contains(&before), "{what}: the photo drawn as before its turn: {drawn:?}");
        assert!(drawn.iter().all(|d| d.0 != before.0 || *d == turned), "{what}: the photo not drawn as turned: {drawn:?}");
        empty += usize::from(drawn.is_empty());
        if after.is_none() && done(&h.app, &drawn) {
            after = Some(0);
        }
        after = after.map(|n| n + 1);
        wait.check(|| format!("{what}: done"));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    empty
}

/// #311: a window with fields open over the viewer (`open`), the keyboard on `focus` (`None`:
/// nothing, as after a click on its body; a text field; a button): the keys of the viewer and the
/// shortcuts reach nothing under it. The picture shown, its zoom, its turn not saved, full screen
/// stay as they were; no other window comes. Space and Enter press a button, Esc closes: not here.
pub(crate) fn keys_stay_over_viewer(h: &mut Harness, open: impl Fn(&App) -> bool, focus: Option<egui::Id>) {
    use egui::{Key, Modifiers};
    let (none, ctrl) = (Modifiers::NONE, Modifiers::COMMAND);
    let viewer = |a: &App| format!("{:?}", (a.viewing, a.zoom, a.zoom_of, a.pan, a.turn, a.turn_unsaved(), a.show.is_some()));
    let before = viewer(&h.app);
    assert!(h.app.viewing.is_some(), "the viewer is not open");
    let mut keys: Vec<(Key, Modifiers)> = [Key::ArrowRight, Key::ArrowLeft, Key::ArrowUp, Key::ArrowDown, Key::PageDown, Key::PageUp, Key::Home, Key::End, Key::Backspace, Key::Plus, Key::Minus, Key::Num0, Key::Num1, Key::Period, Key::Comma, Key::M, Key::S, Key::J, Key::L, Key::T, Key::V, Key::F11, Key::F5, Key::Delete, Key::F2].map(|k| (k, none)).to_vec();
    keys.extend([Key::R, Key::Z, Key::Y, Key::E, Key::S, Key::B, Key::D].map(|k| (k, ctrl)));
    keys.extend([(Key::PageUp, ctrl), (Key::PageDown, ctrl)]);
    keys.extend([(Key::R, ctrl | Modifiers::SHIFT), (Key::S, ctrl | Modifiers::SHIFT), (Key::Delete, Modifiers::SHIFT), (Key::Tab, none), (Key::Tab, Modifiers::SHIFT)]);
    for (key, modifiers) in keys {
        h.blur();
        if let Some(id) = focus {
            h.ctx.memory_mut(|m| m.request_focus(id));
        }
        h.key_with(key, modifiers);
        h.frame(Vec::new());
        let a = &h.app;
        assert!(open(a), "{key:?} {modifiers:?}: the window closed");
        assert_eq!(viewer(a), before, "{key:?} {modifiers:?}: the viewer under the window changed");
        assert!(!h.full_asked, "{key:?} {modifiers:?}: full screen asked under the window");
        assert!(a.delete_restore.delete_confirm.is_none() && a.editor.is_none() && a.batch.is_none() && a.duplicates.is_none() && a.save_ready.is_none() && a.convert.is_none(), "{key:?} {modifiers:?}: reached the app under the window");
        assert!(a.after_turn.is_none() && a.notice.is_none(), "{key:?} {modifiers:?}: a question came over the window");
    }
}

/// #311: a window that is not modal open over the grid (New image, Options): Tab, Shift+Tab and
/// the arrows, pressed many times, never take the keyboard out of it to the menus, the toolbar or
/// the grid under it (Enter then pressed what they had reached there).
pub(crate) fn focus_stays_in_window(h: &mut Harness) {
    use egui::{Key, Modifiers};
    let order = |h: &Harness| h.ctx.memory(|m| m.focused()).and_then(|id| h.ctx.read_response(id)).map(|r| r.layer_id.order);
    for _ in 0..3 {
        h.frame(Vec::new());
    }
    // Options opens with nothing focused: a click on its first control.
    if h.ctx.memory(|m| m.focused()).is_none() {
        let window = h.ctx.top_layer_id().expect("no window");
        let first = h.ctx.viewport(|v| v.prev_pass.widgets.get_layer(window).find(|w| w.enabled && w.sense.is_focusable()).map(|w| w.id));
        h.ctx.memory_mut(|m| m.request_focus(first.unwrap()));
        h.frame(Vec::new());
    }
    let none = Modifiers::NONE;
    for (key, modifiers) in [(Key::Tab, none), (Key::Tab, Modifiers::SHIFT), (Key::ArrowDown, none), (Key::ArrowRight, none), (Key::ArrowUp, none), (Key::ArrowLeft, none)] {
        let mut seen = std::collections::HashSet::new();
        // Tab: more presses than controls, to go past the last one (fewer seen than pressed).
        let times = if key == Key::Tab { 40 } else { 12 };
        for i in 1..=times {
            h.key_with(key, modifiers);
            h.frame(Vec::new());
            assert_eq!(order(h), Some(egui::Order::Middle), "{key:?} {modifiers:?} pressed {i} times: the keyboard left the window");
            seen.extend(h.ctx.memory(|m| m.focused()));
        }
        // Round all of them, not stuck on one.
        assert!(key != Key::Tab || (4..times).contains(&seen.len()), "{key:?} {modifiers:?} went through {} controls", seen.len());
    }
}

pub(crate) fn enter() -> egui::Key {
    egui::Key::Enter
}
