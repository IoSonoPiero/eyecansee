//! The system's FFmpeg or the downloaded one (`engine.rs`): which one, its version and its
//! decoders, looked for once (`system`), in the background where the window asks (#398).

use std::cell::Cell;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::{PROBE_LIMIT, command, parse_list, probed, wait_or_stop};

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
            let (out, err) = asked(&path, &["-decoders"])?;
            let text = version_text(&String::from_utf8_lossy(&err));
            let list = String::from_utf8_lossy(&out);
            let decoders = list.contains("------").then(|| parse_list(&list, 'V'));
            log!("ffmpeg {path:?}: version {text:?}, without {:?}", decoders.as_deref().map(crate::engine::lacking));
            Some(System { path, version: parse_version(&text), text, decoders })
        })
        .as_ref()
}

/// What `c` writes, on its normal output and on that of errors, once it ends; `None` when it does not
/// start, or when `stop` says so first: it is killed then.
fn output_unless(c: &mut Command, stop: impl Fn() -> bool) -> Option<(Vec<u8>, Vec<u8>)> {
    fn read(mut from: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut all = Vec::new();
            let _ = from.read_to_end(&mut all);
            all
        })
    }
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let (out, err) = (read(child.stdout.take()?), read(child.stderr.take()?));
    let stopped = Cell::new(false);
    let ended = wait_or_stop(&mut child, || {
        stopped.set(stop());
        stopped.get()
    });
    // Stopped, the readers are not waited for: a program started by this one may still hold the pipes.
    ended.ok().filter(|_| !stopped.get())?;
    Some((out.join().ok()?, err.join().ok()?))
}

/// What the FFmpeg `program` writes with `args`, only a question to it: one that does not answer within
/// `PROBE_LIMIT`, nor asked again within `AGAIN_LIMIT`, counts as not there (audit N06.d4), and the window
/// no longer says for ever that it is checking. Longer in the tests, some of which need an answer that
/// does not come.
pub(super) fn asked(program: &Path, args: &[&str]) -> Option<(Vec<u8>, Vec<u8>)> {
    let (start, limit) = (Instant::now(), if cfg!(test) { Duration::from_secs(60) } else { PROBE_LIMIT });
    answered(program, args, [&|| start.elapsed() > limit, &|| start.elapsed() > limit + AGAIN_LIMIT])
}

/// How long the second question may take (R20.1): what is found out holds until EyeCanSee is closed, and
/// a disk that woke up or an antivirus reading a new program may take more than `PROBE_LIMIT` once.
const AGAIN_LIMIT: Duration = Duration::from_secs(60);

/// `asked`, each of the two times until its one of `stops`.
fn answered(program: &Path, args: &[&str], stops: [&dyn Fn() -> bool; 2]) -> Option<(Vec<u8>, Vec<u8>)> {
    let said = stops.into_iter().find_map(|stop| output_unless(command(program).args(args), stop));
    if said.is_none() {
        log!("ffmpeg {program:?} {args:?}: no answer");
    }
    said
}

/// "ffmpeg version 8.1.3 Copyright …" →"8.1.3" (BtbN's builds: "n9.0-20261026", git: "N-121000-g…").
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
/// click, and an `ffmpeg.exe` put there would be run (audit 15/12 S.4). A file that cannot be run is
/// passed over, as the shell does (audit N06.d3).
fn find_in(path: &std::ffi::OsStr, name: &str) -> Option<PathBuf> {
    #[cfg(unix)]
    let runs = |p: &PathBuf| p.metadata().is_ok_and(|m| m.is_file() && std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0);
    #[cfg(not(unix))]
    let runs = |p: &PathBuf| p.is_file();
    std::env::split_paths(path).filter(|d| d.is_absolute()).map(|d| d.join(name)).find(runs)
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
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Every window that asks while the lookup is under way hears when it ends, not only the one
    /// that started it: the lookup runs once (audit 15/12 C.2).
    #[test]
    fn every_window_waiting_hears_the_end() {
        use std::sync::atomic::AtomicUsize;
        use std::time::Duration;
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
        let wait = crate::test_wait::Wait::new();
        while HEARD.load(Ordering::SeqCst) < 2 {
            wait.check(|| format!("heard by {} window(s) of 2", HEARD.load(Ordering::SeqCst)));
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
        // Under the folder the tests run in, on its drive: on Windows a relative entry cannot reach
        // another drive (on GitHub the temporary folder is on C: and the sources on D:).
        let here = std::env::current_dir().unwrap();
        let dir = here.join("target").join(format!("eyecansee-ffmpeg-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (near, system) = (dir.join("near"), dir.join("system"));
        for folder in [&near, &system] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(name), b"made up, never run").unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(folder.join(name), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        }
        // `near` as seen from the folder the tests run in.
        let relative = near.strip_prefix(&here).unwrap().to_path_buf();
        assert!(relative.is_relative() && relative.join(name).is_file(), "{relative:?}");
        let path = std::env::join_paths([PathBuf::new(), relative.clone(), system.clone()]).unwrap();
        assert_eq!(find_in(&path, name), Some(system.join(name)));
        let path = std::env::join_paths([PathBuf::new(), relative]).unwrap();
        assert_eq!(find_in(&path, name), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Audit N06.d3: a file of that name that cannot be run is not the program: the shell goes on to
    /// the next folder too.
    #[test]
    #[cfg(unix)]
    fn a_file_that_cannot_be_run_is_passed_over() {
        let (dir, name) = (crate::test_folders::Scratch::new("ffmpeg-not-run"), "made-up-ffmpeg");
        let folders = [("first", 0o644), ("second", 0o755)].map(|(folder, mode)| {
            let folder = dir.join(folder);
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join(name), b"made up, never run").unwrap();
            std::fs::set_permissions(folder.join(name), std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
            folder
        });
        assert_eq!(find_in(&std::env::join_paths(&folders).unwrap(), name), Some(folders[1].join(name)));
    }

    /// Audit N06.d4: a program that never ends is stopped, and does not count. The made-up one ends by
    /// itself in the end, for the test alone; the stop comes once it runs.
    #[test]
    #[cfg(target_os = "linux")]
    fn a_program_that_never_ends_is_stopped() {
        let dir = crate::test_folders::Scratch::new("ffmpeg-never-ends");
        let running = dir.join("running");
        let mut c = command(std::path::Path::new("sh"));
        c.args(["-c", "echo made up; echo $$ > \"$1.new\"; mv \"$1.new\" \"$1\"; exec sleep 20", "sh"]).arg(&running);
        assert!(output_unless(&mut c, || running.exists()).is_none(), "waited for its end");
        let id = std::fs::read_to_string(&running).unwrap();
        assert!(!std::path::Path::new("/proc").join(id.trim()).exists(), "still running");
        // One that ends is read whole, more than a pipe holds.
        let (out, err) = output_unless(command(std::path::Path::new("sh")).args(["-c", "head -c 200000 /dev/zero; echo made up >&2"]), || false).unwrap();
        assert_eq!((out.len(), err.as_slice()), (200_000, &b"made up\n"[..]));
    }

    /// R20.1: a program that once does not answer in time (a disk or an antivirus busy with it) is asked
    /// again: it was "not there", or without sound, until EyeCanSee was closed. The made-up one answers
    /// from its second start on; the first is stopped once it runs.
    #[test]
    #[cfg(target_os = "linux")]
    fn r20_1_a_program_late_once_is_asked_again() {
        let dir = crate::test_folders::Scratch::new("ffmpeg-late-once");
        let started = dir.join("started");
        let started_name = started.to_string_lossy();
        let args = ["-c", "if [ -e \"$1\" ]; then echo made up; else : > \"$1\"; exec sleep 20; fi", "sh", &started_name];
        let start = Instant::now();
        let said = answered(Path::new("sh"), &args, [&|| started.exists(), &|| start.elapsed() > Duration::from_secs(60)]);
        assert_eq!(said.map(|(out, _)| out), Some(b"made up\n".to_vec()));
        // One that never answers is still given up.
        assert!(answered(Path::new("sh"), &["-c", "exec sleep 20"], [&|| true, &|| true]).is_none());
    }
}
