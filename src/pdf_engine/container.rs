//! Where the engine is started: in a box of the system's when there is one, otherwise as a plain
//! child behind the fence it puts up by itself (`pdf-engine/src/fence_*.rs`).
//!
//! The box is Windows' AppContainer (REC, #396, `appcontainer.rs`): no network, none of the user's
//! files; the files are given (protocol 2). When the system will not box the engine (a folder whose
//! permissions cannot be changed, the Store, an antivirus), the engine starts all the same behind
//! its own fence, as in 0.79.0, and the log says so: nobody is kept from the PDF they want to see
//! (Piero's choice of 19/12, 20:09). Without its own fence the engine still does not start
//! (`super::UNSAFE`). Linux has no box: its fence shuts the engine in by itself.

use std::fs::File;
use std::process::{Child, Command, ExitStatus};

/// What `boxed` says: `None` where the system has no box for the engine; `Some(Err(why))` when it
/// has one and could not put the engine in it.
pub(super) type Boxed = Option<Result<Process, String>>;

/// Starts `cmd`, its input and output piped: in the box `boxed` puts it in when it can, otherwise
/// as it is.
pub(super) fn spawn(cmd: &mut Command, boxed: impl FnOnce(&mut Command) -> Boxed) -> std::io::Result<Process> {
    match boxed(cmd) {
        Some(Ok(process)) => Ok(process),
        Some(Err(why)) => {
            log!("pdf engine: not in its box ({why}): started behind its own fence only");
            cmd.spawn().map(Process::from)
        }
        None => cmd.spawn().map(Process::from),
    }
}

/// The box of this system for the engine: Windows' AppContainer.
#[cfg(windows)]
pub(super) fn boxed(cmd: &mut Command) -> Boxed {
    Some(super::appcontainer::boxed(cmd))
}

/// None elsewhere.
#[cfg(not(windows))]
pub(super) fn boxed(_cmd: &mut Command) -> Boxed {
    None
}

/// Why an engine did not start (`Engine::start_in`).
pub(super) enum Start {
    Failed((String, String)),
    /// In its box: it is started again outside it.
    Unboxed(String),
}

impl From<(String, String)> for Start {
    fn from(e: (String, String)) -> Self {
        Start::Failed(e)
    }
}

impl Start {
    pub(super) fn error(self) -> (String, String) {
        match self {
            Start::Failed(e) => e,
            Start::Unboxed(why) => super::failed(why),
        }
    }
}

/// No box: the start of before, for the tests whose pretend engines write beside themselves.
#[cfg(test)]
pub(super) fn unboxed(_cmd: &mut Command) -> Boxed {
    None
}

/// The engine's process, however it was started: what EyeCanSee writes to and reads from, and
/// whether it is in its box. On Windows the box's start is not `std`'s, which has no AppContainer.
pub(super) struct Process {
    #[cfg(windows)]
    pub(super) handle: std::os::windows::io::OwnedHandle,
    #[cfg(not(windows))]
    child: Child,
    pub(super) stdin: Option<File>,
    pub(super) stdout: Option<File>,
    pub(super) boxed: bool,
}

#[cfg(not(windows))]
impl From<Child> for Process {
    fn from(mut child: Child) -> Self {
        let stdin = child.stdin.take().map(|s| File::from(std::os::fd::OwnedFd::from(s)));
        let stdout = child.stdout.take().map(|s| File::from(std::os::fd::OwnedFd::from(s)));
        Process { child, stdin, stdout, boxed: false }
    }
}

#[cfg(not(windows))]
impl Process {
    #[cfg(test)]
    pub(super) fn id(&self) -> u32 {
        self.child.id()
    }

    pub(super) fn kill(&mut self) -> std::io::Result<()> {
        self.child.kill()
    }

    pub(super) fn wait(&mut self) -> std::io::Result<ExitStatus> {
        self.child.wait()
    }

    pub(super) fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }
}

#[cfg(windows)]
impl From<Child> for Process {
    fn from(mut child: Child) -> Self {
        use std::os::windows::io::{FromRawHandle, IntoRawHandle, OwnedHandle};
        let stdin = child.stdin.take().map(|s| File::from(OwnedHandle::from(s)));
        let stdout = child.stdout.take().map(|s| File::from(OwnedHandle::from(s)));
        // SAFETY: the process's handle, which `child` gives up (it closes its thread's).
        let handle = unsafe { OwnedHandle::from_raw_handle(child.into_raw_handle()) };
        Process { handle, stdin, stdout, boxed: false }
    }
}

#[cfg(windows)]
impl std::os::windows::io::AsRawHandle for Process {
    fn as_raw_handle(&self) -> std::os::windows::io::RawHandle {
        self.handle.as_raw_handle()
    }
}

#[cfg(windows)]
impl Process {
    #[cfg(test)]
    pub(super) fn id(&self) -> u32 {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: our own child's handle, open.
        unsafe { windows_sys::Win32::System::Threading::GetProcessId(self.handle.as_raw_handle()) }
    }

    /// Ends it; one that has ended already is fine.
    pub(super) fn kill(&mut self) -> std::io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: our own child's handle, open, with every right.
        if unsafe { windows_sys::Win32::System::Threading::TerminateProcess(self.handle.as_raw_handle(), 1) } != 0 || self.try_wait()?.is_some() {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    pub(super) fn wait(&mut self) -> std::io::Result<ExitStatus> {
        self.wait_for(windows_sys::Win32::System::Threading::INFINITE)?.ok_or_else(|| std::io::Error::other("not ended"))
    }

    pub(super) fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        self.wait_for(0)
    }

    fn wait_for(&self, ms: u32) -> std::io::Result<Option<ExitStatus>> {
        use std::os::windows::io::AsRawHandle;
        use std::os::windows::process::ExitStatusExt;
        use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
        use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
        // SAFETY: the handle is open; `code` lives until the call returns.
        unsafe {
            match WaitForSingleObject(self.handle.as_raw_handle(), ms) {
                WAIT_TIMEOUT => Ok(None),
                WAIT_OBJECT_0 => {
                    let mut code = 0;
                    if GetExitCodeProcess(self.handle.as_raw_handle(), &mut code) == 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(Some(ExitStatus::from_raw(code)))
                }
                _ => Err(std::io::Error::last_os_error()),
            }
        }
    }
}
