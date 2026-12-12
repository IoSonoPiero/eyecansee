//! The fence on Windows: the engine gives up by itself, for good, the right to write where Windows
//! gives files an integrity level. It puts it up with PDFium loaded and before it reads a PDF:
//! whoever takes the engine over with a PDF made for it finds a program that cannot write, delete or
//! rename the user's files on an NTFS disk, nor change the user's registry.
//!
//! - Low integrity, for the whole process: what has no level of its own is medium, and is not written
//!   from below. Without it the engine does not start;
//! - the blocks a process puts on itself (`BLOCKS`): more walls behind the first, so one that Windows
//!   refuses does not stop the engine.
//!
//! What it does not do: it can still read what the user can, and use the network. Disks without
//! permissions (FAT32 and exFAT: most USB sticks and cards) have no levels: files there can be
//! written; a shared folder is on another computer, which decides by itself. win32k stays open:
//! PDFium takes the system's fonts through GDI. Started by EyeCanSee, the engine is also in a job
//! object (`src/pdf_engine/job.rs` there): one process only.

use std::io::Error;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Security::{
    CreateWellKnownSid, GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, SECURITY_MAX_SID_SIZE, SID_AND_ATTRIBUTES, SetTokenInformation, TOKEN_ACCESS_MASK, TOKEN_ADJUST_DEFAULT,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel, WinLowLabelSid,
};
use windows_sys::Win32::System::SystemServices::{SE_GROUP_INTEGRITY, SECURITY_MANDATORY_LOW_RID};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcessToken, PROCESS_MITIGATION_POLICY, ProcessChildProcessPolicy, ProcessDynamicCodePolicy, ProcessExtensionPointDisablePolicy, ProcessImageLoadPolicy, SetProcessMitigationPolicy,
};

/// Low integrity, as a number: medium is 8192, untrusted 0.
pub const LOW: u32 = SECURITY_MANDATORY_LOW_RID as u32;

/// The blocks and the bits of each (`PROCESS_MITIGATION_…_POLICY` in winnt.h, all one 32-bit number):
/// - no code made while running, nor changed (ProhibitDynamicCode): neither PDFium, built without
///   JavaScript, nor hayro makes any;
/// - no DLL of others put in through the old doors, as AppInit and global hooks
///   (DisableExtensionPoints);
/// - no DLL from a shared folder, nor one written at low integrity, as the engine itself could
///   (NoRemoteImages, NoLowMandatoryLabelImages);
/// - no other program started (NoChildProcessCreation, Windows 10 1709): documented for a process at
///   its birth, not for one already running, so nobody counts on it without looking. EyeCanSee looks
///   at it from outside when it could not put the engine in a job.
pub const BLOCKS: [(PROCESS_MITIGATION_POLICY, u32); 4] =
    [(ProcessDynamicCodePolicy, 1), (ProcessExtensionPointDisablePolicy, 1), (ProcessImageLoadPolicy, 0b11), (ProcessChildProcessPolicy, 1)];

/// Puts the fence up, for every thread there is and will be. An error: low integrity is not there.
pub fn raise() -> Result<(), String> {
    low_integrity()?;
    for (policy, bits) in BLOCKS {
        // SAFETY: `bits` lives until the call returns, with its size.
        unsafe { SetProcessMitigationPolicy(policy, (&raw const bits).cast(), size_of::<u32>()) };
    }
    Ok(())
}

/// A token, closed when dropped.
struct Token(HANDLE);

impl Token {
    fn of(process: HANDLE, access: TOKEN_ACCESS_MASK) -> Result<Self, String> {
        let mut token = std::ptr::null_mut();
        // SAFETY: `process` is open (the callers'), `token` lives until the call returns.
        if unsafe { OpenProcessToken(process, access, &mut token) } == 0 { Err(failed("OpenProcessToken")) } else { Ok(Token(token)) }
    }

    /// Its integrity: the last number of the SID of its label.
    fn integrity(&self) -> Result<u32, String> {
        // A label and its SID, aligned as the pointer in it wants.
        let mut label = [0u64; 16];
        let mut len = 0;
        // SAFETY: the buffer lives until the last use of what Windows wrote in it, the SID of the
        // label included, and its size is said; a SID has at least one number (checked).
        unsafe {
            if GetTokenInformation(self.0, TokenIntegrityLevel, label.as_mut_ptr().cast(), size_of_val(&label) as u32, &mut len) == 0 {
                return Err(failed("GetTokenInformation"));
            }
            let sid = (*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
            match *GetSidSubAuthorityCount(sid) {
                0 => Err("a label without a level".into()),
                n => Ok(*GetSidSubAuthority(sid, u32::from(n) - 1)),
            }
        }
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

fn failed(what: &str) -> String {
    format!("{what}: {}", Error::last_os_error())
}

/// The integrity of `process`, a handle open to ask about it: for the tests, here and from outside.
#[allow(dead_code, reason = "the engine looks at its own with the token it has")]
pub fn integrity(process: HANDLE) -> Result<u32, String> {
    Token::of(process, TOKEN_QUERY)?.integrity()
}

/// This process at low integrity; one that is there already, or lower, stays as it is (Windows does
/// not let it go up).
fn low_integrity() -> Result<(), String> {
    // The same handle for all: asked again from below it could be refused.
    // SAFETY: a number that stands for this process, never closed.
    let token = Token::of(unsafe { GetCurrentProcess() }, TOKEN_QUERY | TOKEN_ADJUST_DEFAULT)?;
    if token.integrity()? <= LOW {
        return Ok(());
    }
    /// The label with its SID behind it, as the length given to `SetTokenInformation` counts them.
    #[repr(C)]
    struct Label {
        label: TOKEN_MANDATORY_LABEL,
        sid: [u32; SECURITY_MAX_SID_SIZE as usize / 4],
    }
    let mut low = Label { label: TOKEN_MANDATORY_LABEL::default(), sid: [0; SECURITY_MAX_SID_SIZE as usize / 4] };
    let sid = (&raw mut low.sid).cast();
    let mut len = SECURITY_MAX_SID_SIZE;
    // SAFETY: `low` stays where it is until the last call returns, with the sizes said.
    unsafe {
        if CreateWellKnownSid(WinLowLabelSid, std::ptr::null_mut(), sid, &mut len) == 0 {
            return Err(failed("CreateWellKnownSid"));
        }
        low.label.Label = SID_AND_ATTRIBUTES { Sid: sid, Attributes: SE_GROUP_INTEGRITY as u32 };
        if SetTokenInformation(token.0, TokenIntegrityLevel, (&raw const low).cast(), size_of::<TOKEN_MANDATORY_LABEL>() as u32 + len) == 0 {
            return Err(failed("SetTokenInformation"));
        }
    }
    match token.integrity()? {
        LOW => Ok(()),
        n => Err(format!("integrity {n} after it was lowered")),
    }
}
