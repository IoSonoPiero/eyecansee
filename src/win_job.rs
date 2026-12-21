//! Windows: the job object EyeCanSee puts an engine of its own in (the PDF engine, `pdf_engine`; the
//! CAD engine, `occt_engine`) as soon as it has started it, before it asks it anything. In it the
//! engine is one process only, cannot use the clipboard, the desktops nor the windows of others,
//! takes no more memory than it is let (the CAD engine), and ends with EyeCanSee however EyeCanSee
//! ends: Windows closes the job's only handle, this one. Files are not its business: the PDF engine
//! gives up writing them by itself (`pdf-engine/src/fence_windows.rs`).
//!
//! A job with limits on the screen cannot go inside another job, nor any job inside one that has
//! them (Microsoft, "Nested Jobs"), and EyeCanSee may be in one of somebody else's (the Store's,
//! the program that started it): then a job without those limits, then none.

use std::io::Error;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOB_OBJECT_UILIMIT, JOB_OBJECT_UILIMIT_DESKTOP, JOB_OBJECT_UILIMIT_DISPLAYSETTINGS,
    JOB_OBJECT_UILIMIT_EXITWINDOWS, JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_NONE, JOB_OBJECT_UILIMIT_READCLIPBOARD, JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS,
    JOB_OBJECT_UILIMIT_WRITECLIPBOARD, JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
};

/// Nothing of the screen but its own drawing: no clipboard, no desktops, no windows of others, no
/// settings of Windows, no closing of the session.
pub(crate) const SCREEN: JOB_OBJECT_UILIMIT = JOB_OBJECT_UILIMIT_HANDLES
    | JOB_OBJECT_UILIMIT_READCLIPBOARD
    | JOB_OBJECT_UILIMIT_WRITECLIPBOARD
    | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS
    | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS
    | JOB_OBJECT_UILIMIT_GLOBALATOMS
    | JOB_OBJECT_UILIMIT_DESKTOP
    | JOB_OBJECT_UILIMIT_EXITWINDOWS;

/// The job of one engine: what is in it ends when this is dropped.
pub(crate) struct Job {
    /// Not inherited by the programs EyeCanSee starts, the engine included: the only one there is.
    pub(crate) handle: OwnedHandle,
    pub(crate) screen: JOB_OBJECT_UILIMIT,
}

impl Job {
    /// `memory`: the most bytes the process in it may have (committed); past them it is given none.
    pub(crate) fn new(screen: JOB_OBJECT_UILIMIT, memory: Option<u64>) -> Result<Self, Error> {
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
        if let Some(memory) = memory {
            limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_PROCESS_MEMORY;
            limits.ProcessMemoryLimit = memory as usize;
        }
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

    pub(crate) fn hold(&self, process: HANDLE) -> Result<(), Error> {
        // SAFETY: both handles are open, and have every right (the job is ours, the process our child).
        if unsafe { AssignProcessToJobObject(self.handle.as_raw_handle(), process) } == 0 { Err(Error::last_os_error()) } else { Ok(()) }
    }

    /// The most memory the process in it has had (committed), also once it has ended; `None` when
    /// Windows does not tell.
    pub(crate) fn peak_memory(&self) -> Option<u64> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // SAFETY: the job is open; `limits` is what this class of information fills, with its size.
        let told = unsafe { QueryInformationJobObject(self.handle.as_raw_handle(), JobObjectExtendedLimitInformation, (&raw mut limits).cast(), size_of_val(&limits) as u32, std::ptr::null_mut()) } != 0;
        told.then_some(limits.PeakProcessMemoryUsed as u64)
    }
}

/// `engine`, just started, in a job of its own; `None` when Windows takes it in none. `who` it is,
/// for the log; `memory`, the most it may have (`Job::new`).
pub(crate) fn hold(who: &str, engine: &impl AsRawHandle, memory: Option<u64>) -> Option<Job> {
    for screen in [SCREEN, JOB_OBJECT_UILIMIT_NONE] {
        match Job::new(screen, memory).and_then(|job| job.hold(engine.as_raw_handle()).map(|()| job)) {
            Ok(job) => {
                log!("{who}: in a job{}", if job.screen == JOB_OBJECT_UILIMIT_NONE { ", without limits on the screen" } else { "" });
                return Some(job);
            }
            Err(e) => log!("{who}: no job (limits on the screen {screen:#x}): {e}"),
        }
    }
    None
}

/// For the tests: a job no other goes inside, as one with limits on the screen (the least of them:
/// no closing of the session), and with as many programs as it likes.
#[cfg(test)]
pub(crate) fn closed() -> Job {
    let job = Job::new(JOB_OBJECT_UILIMIT_EXITWINDOWS, None).unwrap();
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: the job is open; `limits` is what this class of information wants, with its size.
    assert_ne!(unsafe { SetInformationJobObject(job.handle.as_raw_handle(), JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32) }, 0);
    job
}
