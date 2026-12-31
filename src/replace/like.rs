//! Windows (#377, Piero, 30/11): a file a paste replaces goes to the Recycle Bin, so `ReplaceFileW`
//! (`local::put_over`) cannot give the new file what is not content of the old one. Given here as
//! it did: the other streams (`Zone.Identifier`) not already in the new file, the creation time,
//! the attributes, the encryption of Windows (EFS) and the permissions (the ACL). What the disk refuses is skipped, as
//! `ReplaceFileW` did with `REPLACEFILE_IGNORE_ACL_ERRORS` and `REPLACEFILE_IGNORE_MERGE_ERRORS`.

use std::ffi::OsString;
use std::fs::File;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::FromRawHandle;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use windows_sys::Win32::Foundation::{GENERIC_WRITE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, GetFileSecurityW, GetSecurityDescriptorControl, PROTECTED_DACL_SECURITY_INFORMATION, SECURITY_ATTRIBUTES, SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERITED, SE_DACL_PROTECTED, SetFileSecurityW, SetSecurityDescriptorControl, UNPROTECTED_DACL_SECURITY_INFORMATION};
use windows_sys::Win32::Storage::FileSystem::{CREATE_NEW, CreateFileW, EncryptFileW, FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_NOT_CONTENT_INDEXED, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FindClose, FindFirstStreamW, FindNextStreamW, FindStreamInfoStandard, GetFileAttributesW, INVALID_FILE_ATTRIBUTES, SetFileAttributesW, WIN32_FIND_STREAM_DATA};

/// The attributes a file can be given back (the others belong to the disk: compressed, sparse…).
const KEPT: u32 = FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_ARCHIVE | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED;

/// What the old file has that is not content, read before it goes to the Recycle Bin.
pub(super) struct Like {
    attributes: Option<u32>,
    created: Option<SystemTime>,
    /// Its security descriptor, the DACL only, self-relative (`u64`s: aligned as it wants).
    security: Option<Vec<u64>>,
}

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}

/// The new file `to`, empty, made with the permissions of `old`, which it will replace: nobody who cannot read `old` can
/// open it, not even before anything is in it (audit 30/12 E.32). A disk that does not take them so (a share, FAT) makes
/// it as any other file, and `ReplaceFileW` or `give` gives them at the end, as before. So does an `old` this user may
/// read and not write: with its permissions the new file could not be opened again to be written (R05.1).
pub(super) fn new_as(to: &Path, old: &Path) -> std::io::Result<File> {
    // One already there would keep its own permissions, and who has it open would go on reading it.
    if let Err(e) = std::fs::remove_file(to)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(e);
    }
    // Encrypted by Windows (EFS) from its making, as `old`: encrypted at the end (`take`), what was in it had been on the
    // disk in clear (R05.2). Refused, it is made without, and `take` tries again.
    let encrypted = is_encrypted(attributes(old));
    if let Some(mut sd) = security(old) {
        let with = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.as_mut_ptr().cast(), bInheritHandle: 0 };
        let shared = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        // SAFETY: a NUL-terminated wide string, and a self-relative descriptor read by `GetFileSecurityW`, alive for the call.
        let make = |kind| unsafe { CreateFileW(wide(to).as_ptr(), GENERIC_WRITE, shared, &with, CREATE_NEW, kind, std::ptr::null_mut()) };
        let mut handle = if encrypted { make(FILE_ATTRIBUTE_ENCRYPTED) } else { INVALID_HANDLE_VALUE };
        if handle == INVALID_HANDLE_VALUE {
            handle = make(FILE_ATTRIBUTE_NORMAL);
        }
        if handle != INVALID_HANDLE_VALUE {
            // SAFETY: the handle just opened, owned by nothing else.
            let file = unsafe { File::from_raw_handle(handle) };
            // Who writes it opens it by its name.
            match std::fs::OpenOptions::new().write(true).open(to) {
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                    log!("replace {old:?}: the new file cannot be written with its permissions: {e}");
                    drop(file);
                    std::fs::remove_file(to)?;
                }
                _ => return Ok(file),
            }
        } else {
            log!("replace {old:?}: the new file not made with its permissions: {}", std::io::Error::last_os_error());
        }
    }
    let mut new = std::fs::OpenOptions::new();
    new.write(true).create_new(true);
    if encrypted && let Ok(file) = new.clone().attributes(FILE_ATTRIBUTE_ENCRYPTED).open(to) {
        return Ok(file);
    }
    new.open(to)
}

/// The attributes of `file`, if they can be read.
fn attributes(file: &Path) -> Option<u32> {
    // SAFETY: a NUL-terminated wide string alive for the call.
    Some(unsafe { GetFileAttributesW(wide(file).as_ptr()) }).filter(|a| *a != INVALID_FILE_ATTRIBUTES)
}

fn is_encrypted(attributes: Option<u32>) -> bool {
    attributes.is_some_and(|a| a & FILE_ATTRIBUTE_ENCRYPTED != 0)
}

/// What `real` has, read now; its other streams copied into `temp` (the new file, whole, still
/// under its hidden name), but not one `temp` has already.
pub(super) fn take(real: &Path, temp: &Path) -> Like {
    for stream in streams(real) {
        let (from, to) = (with_stream(real, &stream), with_stream(temp, &stream));
        if to.symlink_metadata().is_ok() {
            continue;
        }
        // Not read whole into the memory: a stream may be as large as the disk (audit 30/12 N59.d1).
        let copied = std::fs::File::open(&from).and_then(|mut from| std::io::copy(&mut from, &mut std::fs::File::create(&to)?));
        if let Err(e) = copied {
            log!("replace {real:?}: stream {stream:?} not kept: {e}");
        }
    }
    let old = attributes(real);
    // SAFETY: a NUL-terminated wide string alive for the call.
    if is_encrypted(old) && !is_encrypted(attributes(temp)) && unsafe { EncryptFileW(wide(temp).as_ptr()) } == 0 {
        log!("replace {real:?}: not encrypted by Windows as the old file: {}", std::io::Error::last_os_error());
    }
    Like {
        attributes: old.map(|a| a & KEPT),
        created: real.metadata().and_then(|m| m.created()).ok(),
        security: security(real),
    }
}

/// `like` given to `file`, the new file under its name now: creation time, then the attributes
/// (read-only last of all), then the ACL, which may take away the right to change the rest.
pub(super) fn give(like: &Like, file: &Path) {
    use std::os::windows::fs::FileTimesExt;
    if let Some(created) = like.created {
        let r = std::fs::OpenOptions::new().write(true).open(file).and_then(|f| f.set_times(std::fs::FileTimes::new().set_created(created)));
        if let Err(e) = r {
            log!("replace {file:?}: creation time not kept: {e}");
        }
    }
    let path = wide(file);
    if let Some(attributes) = like.attributes {
        // To be archived, whatever the old one was: a program of backups would take the new one for already saved.
        let attributes = attributes | FILE_ATTRIBUTE_ARCHIVE;
        // SAFETY: a NUL-terminated wide string alive for the call.
        if unsafe { SetFileAttributesW(path.as_ptr(), attributes) } == 0 {
            log!("replace {file:?}: attributes not kept: {}", std::io::Error::last_os_error());
        }
    }
    if let Some(sd) = &like.security {
        let mut sd = sd.clone();
        let sd = sd.as_mut_ptr() as *mut core::ffi::c_void;
        let (mut control, mut revision) = (0u16, 0u32);
        // SAFETY: a self-relative descriptor read by `GetFileSecurityW`, alive for the calls.
        let read = unsafe { GetSecurityDescriptorControl(sd, &mut control, &mut revision) } != 0;
        let protected = read && control & SE_DACL_PROTECTED != 0;
        // `SetFileSecurityW` drops "auto-inherited" unless asked for it again (seen on Windows 11, 30/11).
        if read && control & SE_DACL_AUTO_INHERITED != 0 {
            // SAFETY: as above; the copy is ours to change.
            unsafe { SetSecurityDescriptorControl(sd, SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERIT_REQ) };
        }
        let info = DACL_SECURITY_INFORMATION | if protected { PROTECTED_DACL_SECURITY_INFORMATION } else { UNPROTECTED_DACL_SECURITY_INFORMATION };
        // SAFETY: as above, with a NUL-terminated wide string.
        if unsafe { SetFileSecurityW(path.as_ptr(), info, sd) } == 0 {
            log!("replace {file:?}: permissions not kept: {}", std::io::Error::last_os_error());
        }
    }
}

/// The DACL of `file`, as a self-relative security descriptor.
pub(super) fn security(file: &Path) -> Option<Vec<u64>> {
    let path = wide(file);
    let mut need = 0u32;
    // SAFETY: asking the size only: no buffer, length 0.
    unsafe { GetFileSecurityW(path.as_ptr(), DACL_SECURITY_INFORMATION, std::ptr::null_mut(), 0, &mut need) };
    if need == 0 {
        return None;
    }
    let mut buf = vec![0u64; (need as usize).div_ceil(8)];
    // SAFETY: a buffer of at least `need` bytes, its length said.
    let ok = unsafe { GetFileSecurityW(path.as_ptr(), DACL_SECURITY_INFORMATION, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut need) } != 0;
    ok.then_some(buf)
}

/// The names of the other streams of `file` (":Zone.Identifier"), the main one left out.
fn streams(file: &Path) -> Vec<OsString> {
    let mut found = Vec::new();
    let mut data = WIN32_FIND_STREAM_DATA::default();
    // SAFETY: a NUL-terminated wide string and a struct of the kind asked, alive for the calls.
    let find = unsafe { FindFirstStreamW(wide(file).as_ptr(), FindStreamInfoStandard, (&mut data as *mut WIN32_FIND_STREAM_DATA).cast(), 0) };
    if find == INVALID_HANDLE_VALUE {
        return found;
    }
    loop {
        let len = data.cStreamName.iter().position(|&c| c == 0).unwrap_or(data.cStreamName.len());
        let name = String::from_utf16_lossy(&data.cStreamName[..len]);
        // "::$DATA" is the content; the others are ":name:$DATA".
        if let Some(own) = name.strip_suffix(":$DATA").filter(|n| !n.is_empty() && *n != ":") {
            found.push(OsString::from(own));
        }
        // SAFETY: the handle given by `FindFirstStreamW`, the same struct.
        if unsafe { FindNextStreamW(find, (&mut data as *mut WIN32_FIND_STREAM_DATA).cast()) } == 0 {
            break;
        }
    }
    // SAFETY: the handle given by `FindFirstStreamW`, closed once.
    unsafe { FindClose(find) };
    found
}

/// `file` with the stream `stream` (":Zone.Identifier") after its name.
fn with_stream(file: &Path, stream: &OsString) -> PathBuf {
    let mut p = file.as_os_str().to_os_string();
    p.push(stream);
    PathBuf::from(p)
}
