//! A program run under `ptrace`, stopped at each call that changes something in a folder, just
//! before the system does it, and killed there: every state a crash can leave is reached for sure,
//! however fast the computer. The threads of the program and the programs it starts too.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Moment, Ran};

/// `cmd` run to its end, or killed as the `stop`th change (from 0) of something in `dir` is about to
/// be made. `Err`: this system does not let a program be traced (some containers).
pub(super) fn run(cmd: &mut Command, dir: &Path, stop: Option<usize>) -> std::io::Result<Ran> {
    // SAFETY: one system call in the child, before it becomes the program.
    unsafe {
        cmd.pre_exec(|| if libc::ptrace(libc::PTRACE_TRACEME, 0, 0, 0) == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) });
    }
    let main = cmd.spawn()?.id() as i32;
    let mut ran = Ran::default();
    // Those seen stopped once: a new thread or program begins with a stop of its own.
    let mut seen = HashSet::new();
    loop {
        let mut status = 0;
        // SAFETY: waits for what this thread started or traces.
        let tid = unsafe { libc::waitpid(-1, &mut status, libc::__WALL | libc::__WNOTHREAD) };
        if tid < 0 {
            return Ok(ran);
        }
        if !libc::WIFSTOPPED(status) {
            seen.remove(&tid);
            if tid == main {
                ran.ok = libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0;
            }
            continue;
        }
        if ran.killed {
            // A thread or program begun as the others were killed, not among them: left stopped, it was
            // waited for without end (audit 30/12 N27.d1).
            // SAFETY: only what this run started, just stopped: not waited for to its end yet.
            unsafe { libc::kill(tid, libc::SIGKILL) };
            continue;
        }
        let (sig, event) = (libc::WSTOPSIG(status), status >> 16);
        let deliver = if seen.insert(tid) {
            let all = libc::PTRACE_O_TRACESYSGOOD | libc::PTRACE_O_TRACECLONE | libc::PTRACE_O_TRACEFORK | libc::PTRACE_O_TRACEVFORK | libc::PTRACE_O_TRACEEXEC | libc::PTRACE_O_EXITKILL;
            // SAFETY: options of a thread stopped by us; no memory is passed.
            unsafe { libc::ptrace(libc::PTRACE_SETOPTIONS, tid, 0, all) };
            0
        } else if sig == libc::SIGTRAP | 0x80 {
            if let Some(moment) = moment(tid, dir) {
                if stop == Some(ran.moments.len()) {
                    ran.killed = true;
                    // SAFETY: only what this run started, not waited for yet.
                    seen.iter().for_each(|t| unsafe { _ = libc::kill(*t, libc::SIGKILL) });
                    continue;
                }
                ran.moments.push(moment);
            }
            0
        } else if event != 0 {
            0
        } else {
            sig
        };
        // SAFETY: goes on to its next call; no memory is passed.
        unsafe { libc::ptrace(libc::PTRACE_SYSCALL, tid, 0, deliver) };
    }
}

/// The change of something in `dir` that the thread `tid`, stopped at a call, is about to ask for.
fn moment(tid: i32, dir: &Path) -> Option<Moment> {
    // SAFETY: a plain struct, filled by the call with at most its size.
    let info = unsafe {
        let mut info: libc::ptrace_syscall_info = std::mem::zeroed();
        libc::ptrace(libc::PTRACE_GET_SYSCALL_INFO, tid, size_of_val(&info), &mut info);
        if info.op != libc::PTRACE_SYSCALL_INFO_ENTRY {
            return None;
        }
        info.u.entry
    };
    let a = info.args;
    let at = |fd: u64, path: u64| path_at(tid, Some(fd as i32), path);
    let open = |fd: u64| std::fs::read_link(format!("/proc/{tid}/fd/{}", fd as i32)).ok();
    #[cfg(target_arch = "x86_64")]
    let old = |path: u64| path_at(tid, None, path);
    let (what, paths) = match info.nr as i64 {
        libc::SYS_openat if a[2] as i32 & (libc::O_CREAT | libc::O_TRUNC) != 0 => ("open", [at(a[0], a[1]), None]),
        libc::SYS_write | libc::SYS_pwrite64 | libc::SYS_writev | libc::SYS_pwritev => ("write", [open(a[0]), None]),
        libc::SYS_sendfile => ("write", [open(a[0]), None]),
        libc::SYS_copy_file_range => ("write", [open(a[2]), None]),
        libc::SYS_ftruncate | libc::SYS_fallocate => ("length", [open(a[0]), None]),
        libc::SYS_renameat | libc::SYS_renameat2 => ("rename", [at(a[0], a[1]), at(a[2], a[3])]),
        libc::SYS_linkat => ("link", [at(a[0], a[1]), at(a[2], a[3])]),
        libc::SYS_unlinkat => ("remove", [at(a[0], a[1]), None]),
        libc::SYS_mkdirat => ("folder", [at(a[0], a[1]), None]),
        #[cfg(target_arch = "x86_64")]
        libc::SYS_rename => ("rename", [old(a[0]), old(a[1])]),
        #[cfg(target_arch = "x86_64")]
        libc::SYS_link => ("link", [old(a[0]), old(a[1])]),
        #[cfg(target_arch = "x86_64")]
        libc::SYS_unlink | libc::SYS_rmdir => ("remove", [old(a[0]), None]),
        #[cfg(target_arch = "x86_64")]
        libc::SYS_mkdir => ("folder", [old(a[0]), None]),
        _ => return None,
    };
    let paths: Vec<PathBuf> = paths.into_iter().flatten().collect();
    paths.iter().any(|p| p.starts_with(dir)).then(|| {
        let shown: Vec<_> = paths.iter().map(|p| p.strip_prefix(dir).unwrap_or(p).display().to_string()).collect();
        Moment { what, on: shown.join(" -> ") }
    })
}

/// The path at `address` in the memory of `tid`, whole: from the folder open as `fd`, or its own.
fn path_at(tid: i32, fd: Option<i32>, address: u64) -> Option<PathBuf> {
    let mut text = vec![0; libc::PATH_MAX as usize];
    let read = std::fs::File::open(format!("/proc/{tid}/mem")).ok()?.read_at(&mut text, address).ok()?;
    let end = text[..read].iter().position(|b| *b == 0)?;
    let path = Path::new(OsStr::from_bytes(&text[..end]));
    let from = match fd {
        _ if path.is_absolute() => return Some(path.into()),
        Some(fd) if fd != libc::AT_FDCWD => format!("/proc/{tid}/fd/{fd}"),
        _ => format!("/proc/{tid}/cwd"),
    };
    Some(std::fs::read_link(from).ok()?.join(path))
}
