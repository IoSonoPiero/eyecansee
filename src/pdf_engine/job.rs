//! Windows: the job object EyeCanSee puts the PDF engine in as soon as it has started it, before it
//! asks it anything. In it the engine is one process only, cannot use the clipboard, the desktops
//! nor the windows of others, and ends with EyeCanSee however EyeCanSee ends: Windows closes the
//! job's only handle, this one. Files are not its business: the engine gives up writing them by
//! itself (`pdf-engine/src/fence_windows.rs`).
//!
//! A job with limits on the screen cannot go inside another job, nor any job inside one that has
//! them (Microsoft, "Nested Jobs"), and EyeCanSee may be in one of somebody else's (the Store's,
//! the program that started it): then a job without those limits, then none.

use std::io::Error;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Child;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_UILIMIT, JOB_OBJECT_UILIMIT_DESKTOP, JOB_OBJECT_UILIMIT_DISPLAYSETTINGS,
    JOB_OBJECT_UILIMIT_EXITWINDOWS, JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_NONE, JOB_OBJECT_UILIMIT_READCLIPBOARD, JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS,
    JOB_OBJECT_UILIMIT_WRITECLIPBOARD, JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows_sys::Win32::System::Threading::{GetProcessMitigationPolicy, ProcessChildProcessPolicy};

/// Nothing of the screen but its own drawing: no clipboard, no desktops, no windows of others, no
/// settings of Windows, no closing of the session.
pub(super) const SCREEN: JOB_OBJECT_UILIMIT = JOB_OBJECT_UILIMIT_HANDLES
    | JOB_OBJECT_UILIMIT_READCLIPBOARD
    | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
    | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
    | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
    | JOB_OBJECT_UILIMIT_GLOBALATOMS
    | JOB_OBJECT_UILIMIT_DESKTOP
    | JOB_OBJECT_UILIMIT_EXITWINDOWS;

/// The job of one engine: what is in it ends when this is dropped.
pub(super) struct Job {
    /// Not inherited by the programs EyeCanSee starts, the engine included: the only one there is.
    pub(super) handle: OwnedHandle,
    pub(super) screen: JOB_OBJECT_UILIMIT,
}

impl Job {
    pub(super) fn new(screen: JOB_OBJECT_UILIMIT) -> Result<Self, Error> {
        // SAFETY: no attributes (a handle not inherited) and no name.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(Error::last_os_error());
        }
        // SAFETY: a new handle, ours alone.
        let job = Job { handle: unsafe { OwnedHandle::from_raw_handle(handle) }, screen };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        // SAFETY: the job is open; `limits` is what this class of information wants, with its size.
        if unsafe { SetInformationJobObject(handle, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32) } == 0 {
            return Err(Error::last_os_error());
        }
        if screen != JOB_OBJECT_UILIMIT_NONE {
            let limits = JOBOBJECT_BASIC_UI_RESTRICTIONS { UIRestrictionsClass: screen };
            // SAFETY: as above.
            if unsafe { SetInformationJobObject(handle, JobObjectBasicUIRestrictions, (&raw const limits).cast(), size_of_val(&limits) as u32) } == 0 {
                return Err(Error::last_os_error());
            }
        }
        Ok(job)
    }

    pub(super) fn hold(&self, process: HANDLE) -> Result<(), Error> {
        // SAFETY: both handles are open, and have every right (the job is ours, the process our child).
        if unsafe { AssignProcessToJobObject(self.handle.as_raw_handle(), process) } == 0 { Err(Error::last_os_error()) } else { Ok(()) }
    }
}

/// `engine`, just started, in a job of its own; `None` when Windows takes it in none.
pub(super) fn hold(engine: &Child) -> Option<Job> {
    for screen in [SCREEN, JOB_OBJECT_UILIMIT_NONE] {
        match Job::new(screen).and_then(|job| job.hold(engine.as_raw_handle()).map(|()| job)) {
            Ok(job) => {
                log!("pdf engine: in a job{}", if job.screen == JOB_OBJECT_UILIMIT_NONE { ", without limits on the screen" } else { "" });
                return Some(job);
            }
            Err(e) => log!("pdf engine: no job (limits on the screen {screen:#x}): {e}"),
        }
    }
    None
}

/// Whether `engine`, past its hello, has the block on starting programs it asked for itself
/// (`BLOCKS` of its fence). Looked at only when no job holds it. One that Windows does not tell is
/// not there: its documentation promises neither the asking nor the telling.
pub(super) fn starts_no_programs(engine: &Child) -> bool {
    let mut policy = 0u32;
    // SAFETY: our child's handle is open; `policy` is the 32 bits of this policy, with their size.
    let read = unsafe { GetProcessMitigationPolicy(engine.as_raw_handle(), ProcessChildProcessPolicy, (&raw mut policy).cast(), size_of::<u32>()) } != 0;
    log!("pdf engine: in no job, its own block on starting programs {}", if read { format!("{policy:#x}") } else { "not told".into() });
    // NoChildProcessCreation.
    read && policy & 1 == 1
}
