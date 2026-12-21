//! Windows: what is the PDF engine's alone about its job object (`win_job`).

use std::os::windows::io::AsRawHandle;

use windows_sys::Win32::System::Threading::{GetProcessMitigationPolicy, ProcessChildProcessPolicy};

/// Whether `engine`, past its hello, has the block on starting programs it asked for itself
/// (`BLOCKS` of its fence). Looked at only when no job holds it. One that Windows does not tell is
/// not there: its documentation promises neither the asking nor the telling.
pub(super) fn starts_no_programs(engine: &impl AsRawHandle) -> bool {
    let mut policy = 0u32;
    // SAFETY: our child's handle is open; `policy` is the 32 bits of this policy, with their size.
    let read = unsafe { GetProcessMitigationPolicy(engine.as_raw_handle(), ProcessChildProcessPolicy, (&raw mut policy).cast(), size_of::<u32>()) } != 0;
    log!("pdf engine: in no job, its own block on starting programs {}", if read { format!("{policy:#x}") } else { "not told".into() });
    // NoChildProcessCreation.
    read && policy & 1 == 1
}
