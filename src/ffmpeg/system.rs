//! The system's FFmpeg or the downloaded one (`engine.rs`): which one, its version and its
//! decoders, looked for once (`system`), in the background where the window asks (#398).

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};

use super::{command, parse_list, probed};

/// The oldest FFmpeg EyeCanSee works with. `force_divisible_by` of the `scale` filter (`scale`
/// above) arrived in FFmpeg 4.3 (June 2020); `-progress`, `-map_metadata`, `-movflags
/// use_metadata_tags` and the encoders' options are older. Encoders a build lacks are found out
/// by the probe (SVT-AV1 came with 4.4, the graphics card ones depend on the build), not by the
/// version. Oldest one tried: 4.4 of Ubuntu 22.04, in a container (2026-10-27).
pub const MIN_VERSION: (u32, u32) = (4, 3);
pub const MIN_TEXT: &str = "4.3";

/// The system's `ffmpeg`: where, its version (`None` for a git build without a number, taken as
/// recent), the version as its first line prints it and its video decoders (`None` when the list
/// could not be read).
pub(super) struct System {
    pub(super) path: PathBuf,
    version: Option<(u32, u32)>,
    pub(super) text: String,
    pub(super) decoders: Option<Vec<String>>,
}

impl System {
    /// Whether "Automatic" takes it: recent enough and able to read the phones' videos (issue #67:
    /// the ffmpeg-free of Fedora has no H.264 and HEVC decoders, so their conversion fails).
    pub(super) fn fit(&self) -> crate::engine::Fit {
        crate::engine::fit(self.version.is_none_or(|v| v >= MIN_VERSION), self.decoders.as_deref())
    }
}

/// Looked for once: `system_path`, then `ffmpeg -decoders`, which prints the version first (on the
/// error output, as `-version` does on the normal one) and then the decoders: one run, as before.
/// Waits for that run: not for the thread of the window (`WAITED`).
pub(super) fn system() -> Option<&'static System> {
    #[cfg(test)]
    WAITED.with(|w| w.set(w.get() + 1));
    SYSTEM
        .get_or_init(|| {
            let path = system_path()?;
            let out = command(&path).arg("-decoders").output().ok()?;
            let text = version_text(&String::from_utf8_lossy(&out.stderr));
            let list = String::from_utf8_lossy(&out.stdout);
            let decoders = list.contains("------").then(|| parse_list(&list, 'V'));
            log!("ffmpeg {path:?}: version {text:?}, without {:?}", decoders.as_deref().map(crate::engine::lacking));
            Some(System { path, version: parse_version(&text), text, decoders })
        })
        .as_ref()
}

/// "ffmpeg version 8.1.3 Copyright …" → "8.1.3" (BtbN's builds: "n9.0-20261026", git: "N-121000-g…").
pub(super) fn version_text(output: &str) -> String {
    output.lines().next().unwrap_or_default().split_whitespace().nth(2).unwrap_or_default().to_string()
}

/// Major and minor of "8.1.3", "n9.0-20261026", "7.1"; `None` for a git build ("N-121000-g…").
pub fn parse_version(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.trim_start_matches('n').split(|c: char| !c.is_ascii_digit());
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|m| m.parse().ok()).unwrap_or(0);
    Some((major, minor))
}

/// The downloaded component, when it is there.
pub(crate) fn downloaded() -> Option<PathBuf> {
    crate::component::FFMPEG.as_ref().and_then(crate::component::on_disk).map(crate::win_root::for_a_child)
}

static SYSTEM: OnceLock<Option<System>> = OnceLock::new();
static LOOKUP: Lookup = Lookup::new();

/// Whether `system` is known, so `program`, `copier` and `status` answer at once: the window
/// asks this first, and while it is not, `system` runs in the background and `done` is called
/// once it is (#398).
pub(crate) fn system_known(done: impl FnOnce() + Send + 'static) -> bool {
    LOOKUP.known(|| SYSTEM.get().is_some(), || _ = system(), Box::new(done))
}

/// What is called once a lookup is done.
type Done = Box<dyn FnOnce() + Send>;

/// A lookup made once, in the background, and who waits for it: every window that asks while it
/// is under way hears when it ends, not only the one that started it (audit 15/12 C.2).
struct Lookup {
    /// Who waits; `None` until the lookup starts.
    waiting: Mutex<Option<Vec<Done>>>,
}

impl Lookup {
    const fn new() -> Self {
        Lookup { waiting: Mutex::new(None) }
    }

    /// Whether the lookup is done (`is_done`); if not, `look` runs in the background the first
    /// time, and `done` is called once it has. `is_done` is asked under the lock the end takes, so
    /// no `done` comes after the calls.
    fn known(&'static self, is_done: impl Fn() -> bool, look: impl FnOnce() + Send + 'static, done: Done) -> bool {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        if is_done() {
            return true;
        }
        let first = waiting.is_none();
        waiting.get_or_insert_with(Vec::new).push(done);
        drop(waiting);
        if first {
            crate::logging::spawn_named("ffmpeg-system", move || {
                look();
                self.ended();
            });
        }
        false
    }

    /// The lookup has ended: everyone who waits is called, outside the lock.
    fn ended(&self) {
        let waiting = std::mem::take(self.waiting.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_with(Vec::new));
        for done in waiting {
            done();
        }
    }
}

/// `system_known`, without starting the lookup: for `App::ffmpeg_missing`, which has no window to
/// repaint, and its window starts it (`ffmpeg_window`); for the button of Convert, whose rows
/// start it (`batch_page`).
pub(crate) fn system_looked_up() -> bool {
    SYSTEM.get().is_some()
}

#[cfg(test)]
thread_local! {
    /// The times `system` was asked for on this thread (#398).
    pub(crate) static WAITED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// The system's `ffmpeg` in `PATH`, whatever it can do (HEIC needs an encoder, not the phones'
/// decoders): looked for once, without running it, so the window can ask (Save as…, #398).
pub(crate) fn system_path() -> Option<PathBuf> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| {
        let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
        std::env::var_os("PATH").and_then(|p| find_in(&p, name))
    })
    .clone()
}

/// The first `name` in the folders of `path`, written as `PATH` is. Only the folders written
/// whole: an empty entry (a `;;` or a `;` at the end, frequent on Windows) or a relative one
/// would be the folder EyeCanSee was started from, maybe the one of a photo opened with a double
/// click, and an `ffmpeg.exe` put there would be run (audit 15/12 S.4).
fn find_in(path: &std::ffi::OsStr, name: &str) -> Option<PathBuf> {
    std::env::split_paths(path).filter(|d| d.is_absolute()).map(|d| d.join(name)).find(|p| p.is_file())
}

/// The `ffmpeg` to use: the system's or the downloaded component, by the option (`engine.rs`).
pub fn program() -> Option<PathBuf> {
    let fits = system().map(|s| s.fit() == crate::engine::Fit::Yes);
    match crate::engine::pick(crate::engine::choice(), fits, downloaded().is_some())? {
        crate::engine::Source::System => system().map(|s| s.path.clone()),
        crate::engine::Source::Downloaded => downloaded(),
    }
}

/// The version of the system's FFmpeg; `None` without one or without a number (a git build).
pub(crate) fn system_version() -> Option<(u32, u32)> {
    system()?.version
}

/// The `ffmpeg` for the jobs that copy the streams as they are, decoding and encoding nothing
/// ("Same as the original", `audio_job`): `program`, else with "Automatic" the system's that only
/// lacks the phones' decoders (`engine::pick_copy`).
pub fn copier() -> Option<PathBuf> {
    let fit = system().map(System::fit);
    match crate::engine::pick_copy(crate::engine::choice(), fit.as_ref(), downloaded().is_some())? {
        crate::engine::Source::System => system().map(|s| s.path.clone()),
        crate::engine::Source::Downloaded => downloaded(),
    }
}

/// For the conversion page and the Options.
pub fn status() -> crate::engine::Status {
    let version = || crate::component::FFMPEG.map(|c| c.version.to_string()).unwrap_or_default();
    // Kept by "Automatic" after the probe (`start_probe`).
    if probed().is_some_and(|p| Some(&p.program) == downloaded().as_ref()) {
        return crate::engine::Status::Ready(crate::engine::Source::Downloaded, version());
    }
    let found = system().map(|s| (s.fit(), s.text.clone()));
    crate::engine::status(crate::engine::choice(), found, downloaded().is_some(), MIN_TEXT, |src| match src {
        crate::engine::Source::System => system().map(|s| s.text.clone()).unwrap_or_default(),
        crate::engine::Source::Downloaded => version(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Component, Path};
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Every window that asks while the lookup is under way hears when it ends, not only the one
    /// that started it: the lookup runs once (audit 15/12 C.2).
    #[test]
    fn every_window_waiting_hears_the_end() {
        use std::sync::atomic::AtomicUsize;
        use std::time::{Duration, Instant};
        static LOOK: Lookup = Lookup::new();
        static DONE: AtomicBool = AtomicBool::new(false);
        static HEARD: AtomicUsize = AtomicUsize::new(0);
        let is_done = || DONE.load(Ordering::SeqCst);
        let ear = || -> Done { Box::new(|| _ = HEARD.fetch_add(1, Ordering::SeqCst)) };
        let (open, gate) = std::sync::mpsc::channel::<()>();
        let look = move || {
            let _ = gate.recv_timeout(Duration::from_secs(20));
            DONE.store(true, Ordering::SeqCst);
        };
        assert!(!LOOK.known(is_done, look, ear()), "the first window");
        assert!(!LOOK.known(is_done, || panic!("looked for twice"), ear()), "the second window");
        open.send(()).unwrap();
        let since = Instant::now();
        while HEARD.load(Ordering::SeqCst) < 2 {
            assert!(since.elapsed() < Duration::from_secs(10), "heard by {} window(s) of 2", HEARD.load(Ordering::SeqCst));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(LOOK.known(is_done, || panic!("looked for again"), ear()), "known now");
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(HEARD.load(Ordering::SeqCst), 2, "who asks once it is known is not called");
    }

    /// Only folders written whole: an empty entry or a relative one stands for the folder the
    /// program was started from, which on Windows can be the one of a photo opened with a double
    /// click; an `ffmpeg.exe` put there is not the system's (audit 15/12 S.4).
    #[test]
    fn only_whole_folders_of_path() {
        let name = "made-up-ffmpeg";
        let dir = std::env::temp_dir().join(format!("eyecansee-ffmpeg-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (near, system) = (dir.join("near"), dir.join("system"));
        for folder in [&near, &system] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(name), b"made up, never run").unwrap();
        }
        // `near` as seen from the folder the tests run in, without its beginning.
        let normal = |p: &Path| p.components().filter(|c| matches!(c, Component::Normal(_))).count();
        let up: PathBuf = (0..normal(&std::env::current_dir().unwrap())).map(|_| "..").collect();
        let relative = up.join(near.components().filter(|c| matches!(c, Component::Normal(_))).collect::<PathBuf>());
        assert!(relative.is_relative() && relative.join(name).is_file(), "{relative:?}");
        let path = std::env::join_paths([PathBuf::new(), relative.clone(), system.clone()]).unwrap();
        assert_eq!(find_in(&path, name), Some(system.join(name)));
        let path = std::env::join_paths([PathBuf::new(), relative]).unwrap();
        assert_eq!(find_in(&path, name), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
