//! Windows: the box the PDF engine is started in (REC, #396), an AppContainer of its own without a
//! single capability: no network, not even this computer's, and none of the user's files, folders or
//! registry. It can read what Windows lets every app read (its own DLLs, the fonts) and the engine's
//! folder, which EyeCanSee lets it read and run; the PDFs it is given (protocol 2, `given.rs`). The
//! engine's own fence (`pdf-engine/src/fence_windows.rs`: low integrity, its blocks) and its job
//! (`win_job`) stay behind, as second and third wall. Where the box cannot be made, the engine starts
//! as in 0.79.0 (`container.rs`).
//!
//! The box needs its profile (without one `CreateProcessW` fails, seen on Windows 11): made at the first
//! start, it leaves the folder `%LOCALAPPDATA%\Packages\eyecansee.pdfengine` and the key `HKCU\Software\
//! Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Mappings\<its SID>`,
//! both taken away by `DeleteAppContainerProfile("EyeCanSee.PdfEngine")`; and the permission on the
//! engine's folder. `std` cannot start a program in an AppContainer (its
//! attributes are unstable): `CreateProcessW` here, the input and output piped as `std` does and
//! only those two handles inherited.

use std::ffi::OsStr;
use std::fs::File;
use std::io::Error;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE_FLAG_INHERIT, LocalFree, SetHandleInformation, WIN32_ERROR};
use windows_sys::Win32::Security::Authorization::{
    EXPLICIT_ACCESS_W, GRANT_ACCESS, GetNamedSecurityInfoW, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::{CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName};
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, FreeSid, PSID, SECURITY_CAPABILITIES, SUB_CONTAINERS_AND_OBJECTS_INHERIT};
use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_EXECUTE, FILE_GENERIC_READ};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DETACHED_PROCESS, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute,
};

use super::container::Process;

/// The box's name: its SID is derived from it.
pub(super) const NAME: &str = "EyeCanSee.PdfEngine";

/// What each pipe holds before a write waits: a page's pixels go through it.
const PIPE: u32 = 1 << 20;

/// The program of `cmd` in its box, its folder readable and runnable from there. An error: it is not
/// in it, and nothing was started.
pub(super) fn boxed(cmd: &mut Command) -> Result<Process, String> {
    let program = Path::new(cmd.get_program());
    let folder = program.parent().ok_or("a program without a folder")?;
    let sid = Sid::of(NAME)?;
    let_in(folder, &sid)?;
    start(cmd, &sid, folder)
}

/// The SID of a box, freed when dropped.
pub(super) struct Sid(pub(super) PSID);

impl Sid {
    /// The SID of the box `name`, its profile made when it is not there.
    pub(super) fn of(name: &str) -> Result<Self, String> {
        // One at a time: where there is no profile yet, Windows refuses some of those asked for at
        // once (0x8007000a, 0x800703fa, 0x8000ffff), and that engine would start outside its box.
        static MAKING: Mutex<()> = Mutex::new(());
        let _one = MAKING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let name = wide(OsStr::new(name));
        let mut sid = std::ptr::null_mut();
        // SAFETY: NUL-terminated strings, no capabilities, and where Windows writes the SID it
        // allocates.
        let hr = unsafe { CreateAppContainerProfile(name.as_ptr(), name.as_ptr(), name.as_ptr(), std::ptr::null(), 0, &mut sid) };
        if hr == ALREADY_THERE {
            // SAFETY: as above.
            let hr = unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid) };
            if hr < 0 {
                return Err(format!("the box's SID: {hr:#x}"));
            }
        } else if hr < 0 {
            return Err(format!("the box's profile: {hr:#x}"));
        }
        Ok(Sid(sid))
    }
}

/// `HRESULT_FROM_WIN32(ERROR_ALREADY_EXISTS)`: the profile was made at an earlier start.
const ALREADY_THERE: i32 = 0x8007_00B7_u32 as i32;

impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: allocated by `DeriveAppContainerSidFromAppContainerName`, freed once.
        unsafe { FreeSid(self.0) };
    }
}

/// `folder` and what is in it readable and runnable from the box `sid`: once each run of EyeCanSee
/// (the permission stays with the folder).
fn let_in(folder: &Path, sid: &Sid) -> Result<(), String> {
    static DONE: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    let mut done = DONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if done.iter().any(|f| f == folder) {
        return Ok(());
    }
    let name = wide(folder.as_os_str());
    let said = |what: &str, e: WIN32_ERROR| format!("{what} of {}: {}", folder.display(), Error::from_raw_os_error(e as i32));
    let access = EXPLICIT_ACCESS_W {
        grfAccessPermissions: FILE_GENERIC_READ | FILE_GENERIC_EXECUTE,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W { pMultipleTrustee: std::ptr::null_mut(), MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE, TrusteeForm: TRUSTEE_IS_SID, TrusteeType: TRUSTEE_IS_UNKNOWN, ptstrName: sid.0.cast() },
    };
    let (mut dacl, mut descriptor, mut new) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: a NUL-terminated name; `dacl` points into `descriptor`, freed after its last use; `new`
    // is Windows' own, freed after it is set.
    unsafe {
        let e = GetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, std::ptr::null_mut(), std::ptr::null_mut(), &mut dacl, std::ptr::null_mut(), &mut descriptor);
        if e != ERROR_SUCCESS {
            return Err(said("the permissions", e));
        }
        let e = SetEntriesInAclW(1, &access, dacl, &mut new);
        LocalFree(descriptor);
        if e != ERROR_SUCCESS {
            return Err(said("new permissions", e));
        }
        let e = SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, std::ptr::null_mut(), std::ptr::null_mut(), new, std::ptr::null());
        LocalFree(new.cast());
        if e != ERROR_SUCCESS {
            return Err(said("the box let into the folder", e));
        }
    }
    done.push(folder.to_path_buf());
    Ok(())
}

/// Starts the program of `cmd`, with its arguments and variables, in the box `sid`, in `folder` unless
/// `cmd` says where; its input and output piped, its errors to nothing.
pub(super) fn start(cmd: &Command, sid: &Sid, folder: &Path) -> Result<Process, String> {
    let (theirs_in, ours_in) = pipe()?;
    let (ours_out, theirs_out) = pipe()?;
    let mut line = Vec::new();
    quote(cmd.get_program(), &mut line, true);
    for arg in cmd.get_args() {
        line.push(u16::from(b' '));
        quote(arg, &mut line, false);
    }
    line.push(0);
    let env = environment(cmd);
    let program = wide(cmd.get_program());
    let dir = wide(cmd.get_current_dir().unwrap_or(folder).as_os_str());
    let capabilities = SECURITY_CAPABILITIES { AppContainerSid: sid.0, Capabilities: std::ptr::null_mut(), CapabilityCount: 0, Reserved: 0 };
    let inherited = [theirs_in.as_raw_handle(), theirs_out.as_raw_handle()];
    let mut list = Attributes::new(2)?;
    // SAFETY: both values live until the process is made, past the list's last use.
    unsafe {
        list.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, (&raw const capabilities).cast(), size_of_val(&capabilities))?;
        list.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, inherited.as_ptr().cast(), size_of_val(&inherited))?;
    }
    let mut info = STARTUPINFOEXW::default();
    info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    info.StartupInfo.hStdInput = inherited[0];
    info.StartupInfo.hStdOutput = inherited[1];
    info.lpAttributeList = list.0.as_mut_ptr().cast();
    let mut made = PROCESS_INFORMATION::default();
    // Inheritable only now, and only these two go to the box (`HANDLE_LIST`). [Inference] A program
    // `std` starts at this moment, with every inheritable handle, could take them too: they are
    // closed here at once, as `std` closes its own.
    for h in inherited {
        // SAFETY: our own open handles.
        unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    }
    let flags = DETACHED_PROCESS | EXTENDED_STARTUPINFO_PRESENT | if env.is_some() { CREATE_UNICODE_ENVIRONMENT } else { 0 };
    // SAFETY: every string NUL-terminated (the variables with two NULs), all living until the call
    // returns; `info` with its size and its list of attributes.
    let ok = unsafe {
        CreateProcessW(
            program.as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            flags,
            env.as_ref().map_or(std::ptr::null(), |e| e.as_ptr().cast()),
            dir.as_ptr(),
            &raw const info.StartupInfo,
            &mut made,
        )
    };
    let error = Error::last_os_error();
    drop((theirs_in, theirs_out, list));
    if ok == 0 {
        return Err(format!("CreateProcessW: {error}"));
    }
    // SAFETY: the two handles Windows gave us: the thread's is not needed.
    let handle = unsafe {
        CloseHandle(made.hThread);
        OwnedHandle::from_raw_handle(made.hProcess)
    };
    Ok(Process { handle, stdin: Some(File::from(ours_in)), stdout: Some(File::from(ours_out)), boxed: true })
}

/// A pipe, neither end inheritable: (the end it is read from, the end it is written to).
fn pipe() -> Result<(OwnedHandle, OwnedHandle), String> {
    let (mut read, mut write) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: no attributes (not inheritable); the handles are ours once made.
    unsafe {
        if CreatePipe(&mut read, &mut write, std::ptr::null(), PIPE) == 0 {
            return Err(format!("CreatePipe: {}", Error::last_os_error()));
        }
        Ok((OwnedHandle::from_raw_handle(read), OwnedHandle::from_raw_handle(write)))
    }
}

/// A list of attributes of a process, deleted when dropped.
struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> Result<Self, String> {
        let mut size = 0;
        // SAFETY: asked its size first (an error that says it), then made in a buffer of that size,
        // aligned as a pointer.
        unsafe {
            InitializeProcThreadAttributeList(std::ptr::null_mut(), count, 0, &mut size);
            let mut list = Attributes(vec![0; size.div_ceil(size_of::<usize>())]);
            if InitializeProcThreadAttributeList(list.0.as_mut_ptr().cast(), count, 0, &mut size) == 0 {
                list.0.clear();
                return Err(format!("InitializeProcThreadAttributeList: {}", Error::last_os_error()));
            }
            Ok(list)
        }
    }

    /// # Safety
    /// `value` lives, unmoved, until the process is made.
    unsafe fn set(&mut self, attribute: u32, value: *const std::ffi::c_void, size: usize) -> Result<(), String> {
        let list: LPPROC_THREAD_ATTRIBUTE_LIST = self.0.as_mut_ptr().cast();
        // SAFETY: the list is made; the value as the caller promises.
        if unsafe { UpdateProcThreadAttribute(list, 0, attribute as usize, value, size, std::ptr::null_mut(), std::ptr::null()) } == 0 {
            return Err(format!("UpdateProcThreadAttribute {attribute:#x}: {}", Error::last_os_error()));
        }
        Ok(())
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            // SAFETY: made by `InitializeProcThreadAttributeList`, deleted once.
            unsafe { DeleteProcThreadAttributeList(self.0.as_mut_ptr().cast()) };
        }
    }
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}

/// `arg` added to a command line as the C runtime and `CommandLineToArgvW` read it back; the program
/// always in quotes (it is never quoted itself), as `std` does.
fn quote(arg: &OsStr, line: &mut Vec<u16>, program: bool) {
    let arg: Vec<u16> = arg.encode_wide().collect();
    let (quote, slash) = (u16::from(b'"'), u16::from(b'\\'));
    if !program && !arg.is_empty() && !arg.iter().any(|&c| c == u16::from(b' ') || c == u16::from(b'\t') || c == quote) {
        line.extend(arg);
        return;
    }
    line.push(quote);
    let mut slashes = 0;
    for c in arg {
        if c == slash {
            slashes += 1;
        } else {
            // Backslashes before a quote are doubled, and the quote escaped.
            if c == quote {
                line.extend(std::iter::repeat_n(slash, slashes + 1));
            }
            slashes = 0;
        }
        line.push(c);
    }
    line.extend(std::iter::repeat_n(slash, slashes));
    line.push(quote);
}

/// The variables of `cmd`: `None` when it sets none (EyeCanSee's are inherited), otherwise
/// EyeCanSee's with its own on top, as Windows wants them (sorted, one NUL each, one more at the end).
fn environment(cmd: &Command) -> Option<Vec<u16>> {
    cmd.get_envs().next()?;
    let key = |k: &OsStr| k.to_string_lossy().to_uppercase();
    let mut all: std::collections::BTreeMap<String, (std::ffi::OsString, std::ffi::OsString)> = std::env::vars_os().map(|(k, v)| (key(&k), (k, v))).collect();
    for (k, v) in cmd.get_envs() {
        match v {
            Some(v) => all.insert(key(k), (k.to_owned(), v.to_owned())),
            None => all.remove(&key(k)),
        };
    }
    let mut block = Vec::new();
    for (k, v) in all.into_values() {
        block.extend(k.encode_wide().chain([u16::from(b'=')]).chain(v.encode_wide()).chain([0]));
    }
    block.push(0);
    Some(block)
}

#[cfg(test)]
pub(super) fn quoted(args: &[&str]) -> String {
    let mut line = Vec::new();
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            line.push(u16::from(b' '));
        }
        quote(OsStr::new(a), &mut line, i == 0);
    }
    String::from_utf16(&line).unwrap()
}
