//! The CAD engine as a program of its own (#175): Open CASCADE Technology with our small C++
//! program (`tools/occt/`), started for each STEP, IGES or BREP file and stopped when it takes
//! longer than its time (`Use::wait`) or more memory than `MEMORY_CAP`. A file that makes it work
//! for minutes or ask for gigabytes ends the engine, never EyeCanSee.
//!
//! What they say to each other: started as `eyecansee-occt-engine <kind> <path>` (kind 0 STEP,
//! 1 IGES, 2 BREP), the engine says `eyecansee-occt-engine 1` on a line of its own, then either
//! `ok <vertices> <triangles> <colours 0|1>` followed by the raw little-endian numbers (positions
//! f32 × 3 a vertex, indices u32 × 3 a triangle, colours u8 × 3 a triangle when it has them) or
//! `error <text>` (`notes/piani/motore-cad-processo.md`, §2).
//!
//! One engine at a time in each lane (`Use::lane`): the viewer's, and the thumbnails' with the
//! conversion of a folder (Piero, 21/12: one file at a time).

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use crate::model_limit::{OFFERED, OTHER, too_many};

/// The engine's program, in the component's folder.
pub(crate) const PROGRAM: &str = if cfg!(windows) { "eyecansee-occt-engine.exe" } else { "eyecansee-occt-engine" };
/// The engine's first line: the version of what they say to each other.
const HELLO: &str = "eyecansee-occt-engine 1";
/// The error of a model that took longer than its time, sent as `id\u{1}seconds` (`said`).
pub(crate) const TIMEOUT: &str = "error-model-timeout";
/// The error of a model that needed more memory than `MEMORY_CAP`, sent as `id\u{1}`.
pub(crate) const MEMORY: &str = "error-model-memory";
/// How the engine says its memory ran out.
const OUT_OF_MEMORY: &str = "out of memory";
/// The most memory the engine may take (Piero, 21/12): `RLIMIT_AS` on Linux.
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
    /// How long the engine may take (Piero, 21/12: 60 s, 15 s for the thumbnails).
    pub(crate) fn wait(self) -> Duration {
        match self {
            Use::Thumbnail => Duration::from_secs(15),
            Use::Viewer | Use::Batch => Duration::from_secs(60),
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
    /// It ended without an answer, or said something that is not in the protocol.
    Wrong(String),
}

/// The engine's process: stopped and waited for when dropped, whatever happened.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        // Our own child, by its handle: nothing else is stopped.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The model in the file at `path` (`kind` 0 STEP, 1 IGES, 2 BREP), read by the engine
/// `program` within `wait`, in the lane of `use_`.
pub(crate) fn read(program: &Path, path: &Path, kind: u8, use_: Use, wait: Duration) -> Result<Raw, String> {
    let _lane = use_.lane().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut cmd = Command::new(program);
    cmd.arg(kind.to_string()).arg(path).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    held(&mut cmd);
    let start = Instant::now();
    let mut child = Running(cmd.spawn().map_err(|e| format!("the CAD engine did not start: {}: {e}", program.display()))?);
    let output = child.0.stdout.take().expect("piped");
    let (tx, said) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("occt-engine-reader".into()).spawn(move || tx.send(listen(BufReader::new(output)))).map_err(|e| e.to_string())?;
    let answer = said.recv_timeout(wait.saturating_sub(start.elapsed()));
    match answer {
        Ok(Said::Model(raw)) => Ok(raw),
        Ok(Said::Error(text)) if text.starts_with(OUT_OF_MEMORY) => Err(memory()),
        Ok(Said::Error(text)) => Err(text),
        Ok(Said::TooMany(e)) => Err(e),
        Ok(Said::Wrong(why)) => Err(ended(&mut child, why)),
        Err(RecvTimeoutError::Timeout) => {
            log!("occt engine: stopped after {:.1?}: {}", start.elapsed(), path.display());
            Err(timeout(wait))
        }
        Err(RecvTimeoutError::Disconnected) => Err("the CAD engine's reader ended".into()),
    }
}

pub(crate) fn timeout(wait: Duration) -> String {
    format!("{TIMEOUT}\u{1}{}", wait.as_secs())
}

pub(crate) fn memory() -> String {
    format!("{MEMORY}\u{1}")
}

/// An engine that gave no answer (`why`): out of memory if a signal ended it, as `RLIMIT_AS`
/// does when a library does not say it (an allocation that fails, then a crash); otherwise said
/// as it is.
fn ended(child: &mut Running, why: String) -> String {
    let end = Instant::now() + Duration::from_secs(1);
    let status = loop {
        match child.0.try_wait() {
            // Its output has ended, it is about to.
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(5)),
            Ok(status) => break status,
            Err(_) => break None,
        }
    };
    log!("occt engine: no answer ({why}), ended with {status:?}");
    #[cfg(unix)]
    if let Some(signal) = status.and_then(|s| std::os::unix::process::ExitStatusExt::signal(&s))
        && [libc::SIGSEGV, libc::SIGABRT, libc::SIGBUS, libc::SIGKILL].contains(&signal)
    {
        return memory();
    }
    format!("the CAD engine gave no answer: {why}")
}

/// The engine held in: on Linux it dies with the thread that started it (which waits for it,
/// `read`), may take at most `MEMORY_CAP`, leaves no core dump and gets none of our files open. On Windows, no window;
/// its memory cap is a job object (the Windows round of #175).
fn held(cmd: &mut Command) {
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
                let cap = libc::rlimit { rlim_cur: MEMORY_CAP, rlim_max: MEMORY_CAP };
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
        Ok(other) => return Said::Wrong(format!("not the CAD engine this EyeCanSee knows: {other:?}")),
        Err(e) => return Said::Wrong(e),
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
    let f32s = pos.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect::<Vec<_>>();
    let u32s = tris.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect::<Vec<_>>();
    Said::Model(Raw { pos: f32s.as_chunks::<3>().0.to_vec(), tris: u32s.as_chunks::<3>().0.to_vec(), colors: colors.map(|c| c.as_chunks::<3>().0.to_vec()) })
}

/// The sentence of `TIMEOUT` or `MEMORY` with its `detail`, or its few words for the lists
/// (`brief`); `None` for another error (`fault`).
pub(crate) fn said(i18n: &crate::i18n::I18n, id: &str, detail: &str, brief: bool) -> Option<String> {
    let key = |id: &str| if brief { format!("{id}-brief") } else { id.to_string() };
    match id {
        TIMEOUT => Some(i18n.t_args(&key(id), &[("seconds", detail)])),
        MEMORY => Some(i18n.t(&key(id))),
        _ => None,
    }
}

/// Whether `id` is one of the errors `said` says.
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
mod live_tests;
