//! The CAD engine as a program of its own (#175): Open CASCADE Technology with our small C++
//! program (`tools/occt/`), started for each STEP, IGES or BREP file and stopped when it takes
//! longer than its time (`Use::wait`) or more memory than `MEMORY_CAP`. A file that makes it work
//! for minutes or ask for gigabytes ends the engine, never EyeCanSee.
//!
//! What they say to each other: started as `eyecansee-occt-engine <kind> <path>` (kind 0 STEP,
//! 1 IGES, 2 BREP), the engine says `eyecansee-occt-engine 1` on a line of its own, then either
//! `ok <vertices> <triangles> <colours 0|1>` followed by the raw little-endian numbers (positions
//! f32 × 3 a vertex, indices u32 × 3 a triangle, colours u8 × 3 a triangle when it has them) or
//! `error <text>` (`notes/piani/motore-cad-processo.md`, §2). On Windows the engine reads the file
//! only once told `go` on its standard input: by then it is in its job object (`win_job`), with its
//! memory cap and its end tied to ours; if EyeCanSee ends before, so does the engine.
//!
//! One engine at a time in each lane (`Use::lane`): the viewer's, and the thumbnails' with the
//! conversion of a folder (Piero, 21/12: one file at a time).

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError, TryLockError};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use crate::fault;
use crate::model_limit::{OFFERED, OTHER, too_many};

/// The engine's program, in the component's folder.
pub(crate) const PROGRAM: &str = if cfg!(windows) { "eyecansee-occt-engine.exe" } else { "eyecansee-occt-engine" };
/// The engine's first line: the version of what they say to each other.
const HELLO: &str = "eyecansee-occt-engine 1";
/// The error of a model that took longer than its time, sent as `id\u{1}seconds` (`said`).
pub(crate) const TIMEOUT: &str = "error-model-timeout";
/// The error of a model that needed more memory than `MEMORY_CAP`, sent as `id\u{1}`.
pub(crate) const MEMORY: &str = "error-model-memory";
/// The error of a model, of any format, without a surface to draw, sent as `id\u{1}`.
const NO_SURFACES: &str = "error-model-no-surfaces";
/// The error of a model with parts running to infinity (`occt::endless`), or, in any format, with
/// points too far apart to be drawn (`Builder::finish`), sent as `id\u{1}`.
const ENDLESS: &str = "error-model-endless";
/// The error of a model in a version of its format left out (`model::said`, `cad::not_read`),
/// sent as `id\u{1}`.
const VERSION: &str = "error-model-version";
/// The error of a drawing, DXF, DWG or HP-GL, without anything that can be drawn, sent as `id\u{1}`.
const EMPTY_DRAWING: &str = "error-drawing-empty";
/// The error of a DWG protected by a password (`cad::not_read`), sent as `id\u{1}`.
const PROTECTED_DRAWING: &str = "error-drawing-protected";
/// The engine does not run here: never shown (`occt::read`).
pub(crate) const NOT_STARTED: &str = "the CAD engine does not start";
/// How the engine says its memory ran out.
const OUT_OF_MEMORY: &str = "out of memory";
/// The most memory the engine may take (Piero, 21/12): `RLIMIT_AS` on Linux, the memory its job
/// object lets it commit on Windows.
pub(crate) const MEMORY_CAP: u64 = 4 << 30;
/// The longest line the engine says: its errors are at most 511 bytes.
const MAX_LINE: u64 = 4096;

/// What a model is read for: its time and its lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Use {
    /// The viewer, and the export of the model open there.
    Viewer,
    Thumbnail,
    /// The conversion of a folder.
    Batch,
}

impl Use {
    /// How long the engine may take (Piero, 22/12: 120 s; 21/12: 15 s for the thumbnails).
    pub(crate) fn wait(self) -> Duration {
        match self {
            Use::Thumbnail => Duration::from_secs(15),
            Use::Viewer | Use::Batch => Duration::from_secs(120),
        }
    }

    /// One engine at a time in each lane: a folder of STEP files does not start one for each.
    fn lane(self) -> &'static Mutex<()> {
        static VIEWER: Mutex<()> = Mutex::new(());
        static QUEUE: Mutex<()> = Mutex::new(());
        if self == Use::Viewer { &VIEWER } else { &QUEUE }
    }
}

/// A model as the engine gives it.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Raw {
    pub pos: Vec<[f32; 3]>,
    pub tris: Vec<[u32; 3]>,
    /// One for each triangle, when the file has colours.
    pub colors: Option<Vec<[u8; 3]>>,
}

/// What the reader of the engine's output passes on.
enum Said {
    Model(Raw),
    /// `error <text>`.
    Error(String),
    /// A model past the caps, refused before its numbers are read (`model_limit`).
    TooMany(String),
    /// After its hello it ended without an answer, or said something that is not in the protocol.
    Wrong(String),
    /// No hello of ours: it did not get to the model.
    NotOurs(String),
}

/// The engine's process: stopped and waited for when dropped, whatever happened. Also the OCR
/// engine's (`ocr_engine`), as `held`.
pub(crate) struct Running {
    pub(crate) child: Child,
    /// What holds it in: its memory, and its end when EyeCanSee ends.
    #[cfg(windows)]
    pub(crate) job: Option<crate::win_job::Job>,
}

impl Drop for Running {
    fn drop(&mut self) {
        // Our own child, by its handle: nothing else is stopped.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// How often a read that may be stopped is asked about (`stopping_when`).
const TICK: Duration = Duration::from_millis(50);
/// The error of a model no longer wanted: never shown, whoever stopped it knows (`loader::cad_stop`).
pub(crate) const STOPPED: &str = "the model is no longer wanted";

thread_local! {
    /// What says the model read on this thread is no longer wanted (`stopping_when`).
    static STOP: std::cell::RefCell<Option<Box<dyn Fn() -> bool>>> = const { std::cell::RefCell::new(None) };
}

/// `f` run with `stop` asked while the engine reads a model on this thread, or waits for its lane, or the
/// parts of one come from a phone or a server (`occt::parts::gather`): once it says yes they are
/// stopped (CADX). Without it, as for a thumbnail, nothing stops them.
pub(crate) fn stopping_when<T>(stop: impl Fn() -> bool + 'static, f: impl FnOnce() -> T) -> T {
    /// Puts back what was there, also when `f` panics: the thread may read another model next.
    struct Back(Option<Box<dyn Fn() -> bool>>);
    impl Drop for Back {
        fn drop(&mut self) {
            STOP.set(self.0.take());
        }
    }
    let _back = Back(STOP.replace(Some(Box::new(stop))));
    f()
}

/// Whether the model read on this thread is no longer wanted (`stopping_when`).
pub(crate) fn stop_asked() -> bool {
    STOP.with_borrow(|s| s.as_ref().is_some_and(|f| f()))
}

/// The lane of `use_`, once it is free; an error for a model no longer wanted meanwhile.
fn lane_of(use_: Use) -> Result<MutexGuard<'static, ()>, String> {
    if STOP.with_borrow(Option::is_none) {
        return Ok(use_.lane().lock().unwrap_or_else(PoisonError::into_inner));
    }
    while !stop_asked() {
        match use_.lane().try_lock() {
            Ok(lane) => return Ok(lane),
            Err(TryLockError::Poisoned(e)) => return Ok(e.into_inner()),
            Err(TryLockError::WouldBlock) => std::thread::sleep(TICK),
        }
    }
    Err(STOPPED.into())
}

/// The model in the file at `path` (`kind` 0 STEP, 1 IGES, 2 BREP), read by the engine
/// `program` within `wait`, in the lane of `use_`.
pub(crate) fn read(program: &Path, path: &Path, kind: u8, use_: Use, wait: Duration) -> Result<Raw, String> {
    read_capped(program, path, kind, use_, wait, MEMORY_CAP)
}

/// `read`, with `cap` bytes of memory at most for the engine.
fn read_capped(program: &Path, path: &Path, kind: u8, use_: Use, wait: Duration, cap: u64) -> Result<Raw, String> {
    let _lane = lane_of(use_)?;
    let mut cmd = Command::new(program);
    cmd.arg(kind.to_string()).arg(path).stdin(if cfg!(windows) { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::null());
    held(&mut cmd, cap);
    let start = Instant::now();
    let mut child = start_held(cmd, cap).map_err(|e| {
        let why = format!("{} did not start: {e}", program.display());
        if for_good(&e) { not_started(&why) } else { not_working(&why) }
    })?;
    let output = child.child.stdout.take().expect("piped");
    let (tx, said) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("occt-engine-reader".into()).spawn(move || tx.send(listen(BufReader::new(output)))).map_err(|e| not_working(&e.to_string()))?;
    #[cfg(test)]
    let start = working(start);
    let answer = loop {
        let left = wait.saturating_sub(start.elapsed());
        match said.recv_timeout(left.min(TICK)) {
            Err(RecvTimeoutError::Timeout) if stop_asked() => {
                log!("occt engine: stopped after {:.1?}, no longer wanted: {}", start.elapsed(), path.display());
                return Err(STOPPED.into());
            }
            Err(RecvTimeoutError::Timeout) if left > TICK => {}
            answer => break answer,
        }
    };
    match answer {
        Ok(Said::Model(raw)) => Ok(raw),
        Ok(Said::Error(text)) => Err(engine_error(&text)),
        Ok(Said::TooMany(e)) => Err(e),
        Ok(Said::Wrong(why)) => Err(if ran_out_of_memory(&mut child, &why, cap) { memory() } else { unreadable() }),
        Ok(Said::NotOurs(why)) => Err(if ran_out_of_memory(&mut child, &why, cap) { memory() } else { not_started("no hello") }),
        Err(RecvTimeoutError::Timeout) => {
            log!("occt engine: stopped after {:.1?}: {}", start.elapsed(), path.display());
            Err(timeout(wait))
        }
        Err(RecvTimeoutError::Disconnected) => Err(not_working("its reader ended")),
    }
}

#[cfg(test)]
thread_local! {
    /// Whether the pretend engine works at the model, for the tests of a time that ends: the time
    /// of a model read from this thread is counted from then, not from a start that a busy
    /// computer makes longer than the whole of it.
    pub(crate) static WORKING: std::cell::RefCell<Option<Box<dyn Fn() -> bool>>> = const { std::cell::RefCell::new(None) };
}

/// From when the time of the engine started at `start` is counted (`WORKING`).
#[cfg(test)]
fn working(start: Instant) -> Instant {
    WORKING.with_borrow(|working| {
        let Some(working) = working else { return start };
        crate::test_wait::Wait::within(60).until("the pretend engine at work", working);
        Instant::now()
    })
}

/// The engine `cmd`, held in from its start (`held`).
#[cfg(not(windows))]
fn start_held(mut cmd: Command, _cap: u64) -> std::io::Result<Running> {
    Ok(Running { child: cmd.spawn()? })
}

/// The engine `cmd`, in its job object before it reads the file: only then it is told to go on.
/// Where Windows takes it in no job (the log says so) it reads the file all the same, stopped by
/// its time alone.
#[cfg(windows)]
fn start_held(mut cmd: Command, cap: u64) -> std::io::Result<Running> {
    let child = cmd.spawn()?;
    let job = crate::win_job::hold("occt engine", &child, Some(cap));
    let mut engine = Running { child, job };
    // One that has already ended: its output says so.
    let _ = std::io::Write::write_all(&mut engine.child.stdin.take().expect("piped"), b"go\n");
    Ok(engine)
}

pub(crate) fn timeout(wait: Duration) -> String {
    format!("{TIMEOUT}\u{1}{}", wait.as_secs())
}

pub(crate) fn memory() -> String {
    format!("{MEMORY}\u{1}")
}

/// The model has nothing to draw.
pub(crate) fn no_surfaces() -> String {
    format!("{NO_SURFACES}\u{1}")
}

/// The model runs to infinity.
pub(crate) fn endless() -> String {
    format!("{ENDLESS}\u{1}")
}

/// The model or the drawing is in a version of its format that is not read (glTF 1.0, a DWG before R13).
pub(crate) fn other_version() -> String {
    format!("{VERSION}\u{1}")
}

/// The drawing has nothing that can be drawn.
pub(crate) fn empty_drawing() -> String {
    format!("{EMPTY_DRAWING}\u{1}")
}

/// The drawing is protected by a password.
pub(crate) fn protected_drawing() -> String {
    format!("{PROTECTED_DRAWING}\u{1}")
}

/// The error for what the engine says after `error` (`tools/occt/`), always in English: that goes to
/// the log, and the user reads why in their language (22/12). Words not known here, as those of
/// Open CASCADE itself or of a newer engine, are a file that cannot be read.
fn engine_error(text: &str) -> String {
    log!("occt engine: error: {text}");
    match text {
        _ if text.starts_with(OUT_OF_MEMORY) => memory(),
        "no surfaces in the file" => no_surfaces(),
        // Past 2^31 of them, more than are drawn.
        "too many triangles" => OTHER.error(),
        // Without a file, or with a kind it does not know: ours, not the file's fault.
        _ if text.starts_with("the CAD engine was started") => not_working("started wrong"),
        // "not a STEP file, or damaged", "nothing could be read from the STEP file", "CAD engine: …".
        _ => unreadable(),
    }
}

/// The error of a model whose copy for the engine could not be written: a disk full or a folder
/// that refuses it said as such, in words every language has; the system's own go to the log.
pub(crate) fn no_copy(e: &std::io::Error) -> String {
    log!("occt engine: no copy of the model: {e}");
    fault::said(fault::io_brief(e).unwrap_or(fault::JOB_FAILED_OTHER), "")
}

/// The error of a model on which the engine ended or answered nonsense: the file is damaged or
/// cannot be read, in words every language has. What happened goes to the log only: the user read
/// "the CAD engine gave no answer", in English (22/12). Also of the other formats (`model::said`)
/// and of the drawings (`cad::not_read`).
pub(crate) fn unreadable() -> String {
    fault::said(fault::JOB_UNREADABLE, "")
}

/// The error of an engine that did not get to the model (`why`, for the log), which is not the file's
/// fault: unexpected, in words every language has.
pub(crate) fn not_working(why: &str) -> String {
    log!("occt engine: not working: {why}");
    fault::said(fault::JOB_FAILED_OTHER, "")
}

/// The error of an engine that does not run here (`why`, for the log): `occt::read` offers its download
/// again (MOTPARTE).
fn not_started(why: &str) -> String {
    log!("occt engine: not started: {why}");
    NOT_STARTED.to_string()
}

/// Whether the engine, not started for `e`, will not start the next time either: its program is not
/// there, is refused, or is not one this system runs; not a system short of memory or of processes.
fn for_good(e: &std::io::Error) -> bool {
    // Windows: not a program, of another processor, found to be a virus, without a library it is built with.
    let system: &[i32] = if cfg!(windows) { &[193, 216, 225, 14001] } else { &[8] }; // ENOEXEC
    matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied) || e.raw_os_error().is_some_and(|code| system.contains(&code))
}

/// Whether an engine that gave no answer (`why`, for the log) ran out of memory: it crashed as it does
/// under its `cap` when a library does not say it (an allocation that fails, then a crash).
fn ran_out_of_memory(child: &mut Running, why: &str, cap: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(1);
    let status = loop {
        match child.child.try_wait() {
            // Its output has ended, it is about to.
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(5)),
            Ok(status) => break status,
            Err(_) => break None,
        }
    };
    log!("occt engine: no answer ({why}), ended with {status:?}");
    status.is_some_and(|s| ran_out(child, s, cap))
}

/// Whether an engine that ended with `status` ran out of memory: any crash. Nothing tells here how
/// much it had.
#[cfg(unix)]
fn ran_out(_engine: &Running, status: ExitStatus, _cap: u64) -> bool {
    std::os::unix::process::ExitStatusExt::signal(&status).is_some_and(|s| [libc::SIGSEGV, libc::SIGABRT, libc::SIGBUS, libc::SIGKILL].contains(&s))
}

/// Whether an engine that ended with `status` ran out of memory (`crash_of_memory`), by the most its
/// job says it had.
#[cfg(windows)]
fn ran_out(engine: &Running, status: ExitStatus, cap: u64) -> bool {
    let peak = engine.job.as_ref().and_then(crate::win_job::Job::peak_memory);
    log!("occt engine: the most memory it had: {peak:?} bytes of {cap}");
    crash_of_memory(status, peak, cap)
}

/// Whether `status` is the crash of an engine out of memory: an exception Windows ended it for (its
/// code is an error of Windows, 0xC0000005 for a wrong access) or `abort` (3; by itself it ends with
/// 0, 1 or 2), after it had had at least half of its `cap` (`peak`). What it could not get is at
/// most as much again: its lists grow by doubling. Open CASCADE also crashes on some damaged files,
/// with some tens of MB (`stepcode_ATS4-out.stp` of test-files, 21/12): that is not memory.
#[cfg(windows)]
fn crash_of_memory(status: ExitStatus, peak: Option<u64>, cap: u64) -> bool {
    let crashed = status.code().is_some_and(|code| code == 3 || code as u32 >= 0xC000_0000);
    crashed && peak.is_some_and(|peak| peak >= cap / 2)
}

/// The engine held in: on Linux it dies with the thread that started it (which waits for it,
/// `read`), may take at most `cap`, leaves no core dump and gets none of our files open. On Windows, no
/// console; the rest is its job object's (`start_held`).
#[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
pub(crate) fn held(cmd: &mut Command, cap: u64) {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        let parent = std::process::id() as libc::pid_t;
        // SAFETY: only system calls that are safe after fork, on the new process's own state.
        unsafe {
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // EyeCanSee ended before the line above: nobody would stop it.
                if libc::getppid() != parent {
                    libc::_exit(1);
                }
                let cap = libc::rlimit { rlim_cur: cap, rlim_max: cap };
                if libc::setrlimit(libc::RLIMIT_AS, &cap) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // No core dump: memory that runs out often ends in a crash, which would leave
                // hundreds of MB on the disk each time (systemd-coredump keeps none at 0).
                let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
                if libc::setrlimit(libc::RLIMIT_CORE, &none) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // The AppImage's mount (fd 1023, `new_window::open`) and our files stay ours.
                libc::close_range(3, u32::MAX, libc::CLOSE_RANGE_CLOEXEC as i32);
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(windows_sys::Win32::System::Threading::DETACHED_PROCESS);
    }
}

/// A line the engine says, at most `MAX_LINE` bytes, without its end.
fn line(output: &mut impl BufRead) -> Result<String, String> {
    let mut line = Vec::new();
    let n = Read::take(&mut *output, MAX_LINE).read_until(b'\n', &mut line).map_err(|e| e.to_string())?;
    match line.pop() {
        Some(b'\n') => Ok(String::from_utf8_lossy(&line).into_owned()),
        _ if n == 0 => Err("it ended".into()),
        _ => Err(format!("a line cut short: {:?}", String::from_utf8_lossy(&line))),
    }
}

/// Reads what the engine says: its hello, then its answer.
fn listen(mut output: impl BufRead) -> Said {
    match line(&mut output) {
        Ok(hello) if hello == HELLO => {}
        Ok(other) => return Said::NotOurs(format!("not the CAD engine this EyeCanSee knows: {other:?}")),
        Err(e) => return Said::NotOurs(e),
    }
    let answer = match line(&mut output) {
        Ok(answer) => answer,
        Err(e) => return Said::Wrong(e),
    };
    let (word, rest) = answer.split_once(' ').unwrap_or((&answer, ""));
    match word {
        "ok" => model(&mut output, rest),
        "error" => Said::Error(rest.to_string()),
        _ => Said::Wrong(format!("bad answer {answer:?}")),
    }
}

/// The model after `ok <rest>`: its counts checked against the caps before a byte is read.
fn model(output: &mut impl BufRead, rest: &str) -> Said {
    let words: Vec<u64> = rest.split(' ').map_while(|w| w.parse().ok()).collect();
    let &[vertices, triangles, colors @ 0..=1] = words.as_slice() else { return Said::Wrong(format!("bad answer \"ok {rest}\"")) };
    if triangles > OTHER.max as u64 {
        return Said::TooMany(OTHER.error());
    }
    if vertices > OTHER.offered() as u64 {
        return Said::TooMany(too_many(OFFERED, OTHER.offered()));
    }
    let read = |output: &mut dyn Read, n: u64| -> Result<Vec<u8>, String> {
        // Not `n` at once: a count that lies ends with the output, not with the memory.
        let mut bytes = Vec::new();
        output.take(n).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() as u64 == n { Ok(bytes) } else { Err(format!("the model cut short: {} bytes of {n}", bytes.len())) }
    };
    let parts = (|| {
        let pos = read(output, vertices * 12)?;
        let tris = read(output, triangles * 12)?;
        let colors = if colors == 1 { Some(read(output, triangles * 3)?) } else { None };
        Ok::<_, String>((pos, tris, colors))
    })();
    let (pos, tris, colors) = match parts {
        Ok(p) => p,
        Err(e) => return Said::Wrong(e),
    };
    // The bytes of each let go once read: up to 240 MB of points.
    fn threes<T: Copy>(bytes: Vec<u8>, number: fn([u8; 4]) -> T) -> Vec<[T; 3]> {
        bytes.as_chunks::<12>().0.iter().map(|b| std::array::from_fn(|i| number(std::array::from_fn(|k| b[i * 4 + k])))).collect()
    }
    let pos = threes(pos, f32::from_le_bytes);
    Said::Model(Raw { pos, tris: threes(tris, u32::from_le_bytes), colors: colors.map(|c| c.as_chunks::<3>().0.to_vec()) })
}

/// The sentence of `TIMEOUT`, `MEMORY`, `NO_SURFACES`, `ENDLESS`, `VERSION` or of a drawing with
/// its `detail`, or its few words for the lists (`brief`); the words of `unreadable`, `not_working` and
/// `no_copy`, the same in both; `None` for another error (`fault`).
pub(crate) fn said(i18n: &crate::i18n::I18n, id: &str, detail: &str, brief: bool) -> Option<String> {
    let key = |id: &str| if brief { format!("{id}-brief") } else { id.to_string() };
    match id {
        TIMEOUT => Some(i18n.t_args(&key(id), &[("seconds", detail)])),
        MEMORY | NO_SURFACES | ENDLESS | VERSION | EMPTY_DRAWING | PROTECTED_DRAWING => Some(i18n.t(&key(id))),
        fault::JOB_UNREADABLE | fault::JOB_FAILED_OTHER | "fault-denied-brief" | "fault-read-only-brief" | "fault-no-space-brief" => Some(i18n.t(id)),
        _ => None,
    }
}

/// Whether `id` is the engine's time or memory.
pub(crate) fn is_said(id: &str) -> bool {
    id == TIMEOUT || id == MEMORY
}

/// Whether the error `e` (as the loader gives it) is the engine's time or memory: the
/// thumbnail says "too large for a thumbnail" (`grid::too_large_sign`).
pub(crate) fn is_too_large(e: &str) -> bool {
    e.split_once('\u{1}').is_some_and(|(id, _)| is_said(id))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod said_tests;

#[cfg(all(test, windows))]
mod win_tests;

#[cfg(all(test, any(target_os = "linux", windows)))]
mod live_tests;

#[cfg(all(test, any(target_os = "linux", windows)))]
mod parts_live_tests;
