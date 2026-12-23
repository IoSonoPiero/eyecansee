//! What the disk of a folder can hold (its free space, its largest file), and what tells one file on
//! it from another.

use std::fs::File;
use std::path::Path;

use super::Error;

/// Left free beyond the new file.
const MARGIN: u64 = 16 << 20;
/// FAT keeps the size of a file in 32 bits.
const FAT_MOST: u64 = u32::MAX as u64;

/// Whether the disk of `dir` has room for `size` bytes more; not known counts as yes.
pub(super) fn room(dir: &Path, size: u64) -> Result<(), Error> {
    fits(crate::transfer::free_space(folder(dir)), size)
}

fn fits(free: Option<u64>, size: u64) -> Result<(), Error> {
    let needed = size.saturating_add(MARGIN);
    match free {
        Some(free) if free < needed => Err(Error::NoSpace { needed, free }),
        _ => Ok(()),
    }
}

/// Whether the disk of `dir` takes a file of `size` bytes: asked before starting, not found out
/// after 4 GB.
pub(super) fn file_fits(dir: &Path, size: u64) -> Result<(), Error> {
    if size > FAT_MOST && is_fat(file_system(dir).as_deref()) { Err(Error::TooLargeForDisk) } else { Ok(()) }
}

fn is_fat(kind: Option<&str>) -> bool {
    matches!(kind, Some("vfat" | "msdos" | "fat" | "fat32"))
}

/// "" is the current folder.
fn folder(dir: &Path) -> &Path {
    if dir.as_os_str().is_empty() { Path::new(".") } else { dir }
}

/// The file system that holds `dir`, in lower case, as the system names it: "btrfs", "ext4", "ntfs3" on
/// Linux, "ntfs", "fat32" on Windows. `None` when it does not say.
#[cfg(not(windows))]
pub(super) fn file_system(dir: &Path) -> Option<String> {
    let real = folder(dir).canonicalize().ok()?;
    let mounts = std::fs::read_to_string("/proc/self/mounts").ok()?;
    crate::devices::mount_kind(&mounts, &real.to_string_lossy()).map(str::to_ascii_lowercase)
}

#[cfg(windows)]
pub(super) fn file_system(dir: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};
    let wide: Vec<u16> = std::path::absolute(folder(dir)).ok()?.as_os_str().encode_wide().chain([0]).collect();
    let mut root = [0u16; 512];
    let mut name = [0u16; 64];
    // SAFETY: wide strings ending in a zero, alive for the calls; each buffer is written within the
    // length given (in characters); the values not wanted are null.
    let ok = unsafe {
        GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) != 0
            && GetVolumeInformationW(root.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), name.as_mut_ptr(), name.len() as u32) != 0
    };
    let len = name.iter().position(|&c| c == 0)?;
    ok.then(|| String::from_utf16_lossy(&name[..len]).to_ascii_lowercase())
}

/// What tells the file open as `file` from any other, and one written again from itself: disk, number,
/// and when anything of it changed last, which no program can set (Linux; Windows says none).
/// `None` on FAT and exFAT, which keep no such number: the system makes one up, another each time.
pub(super) type Node = (u64, u64, i64, i64);

#[cfg(unix)]
pub(super) fn node(file: &File) -> std::io::Result<Option<Node>> {
    use std::os::unix::fs::MetadataExt;
    #[cfg(target_os = "linux")]
    {
        // SAFETY: a plain structure filled by the call, on a file that stays open meanwhile.
        let (ok, fs) = unsafe {
            let mut fs: libc::statfs = std::mem::zeroed();
            (libc::fstatfs(std::os::fd::AsRawFd::as_raw_fd(file), &mut fs) == 0, fs)
        };
        // MSDOS_SUPER_MAGIC, EXFAT_SUPER_MAGIC.
        if ok && matches!(fs.f_type, 0x4d44 | 0x2011_bab0) {
            return Ok(None);
        }
    }
    let meta = file.metadata()?;
    Ok(Some((meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec())))
}

#[cfg(windows)]
pub(super) fn node(file: &File) -> std::io::Result<Option<Node>> {
    use std::os::windows::io::AsRawHandle;
    use std::ptr::null_mut;
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationByHandleW;
    let mut kind = [0u16; 64];
    // SAFETY: the buffer is written within the length given (in characters); what is not wanted is null.
    let ok = unsafe { GetVolumeInformationByHandleW(file.as_raw_handle(), null_mut(), 0, null_mut(), null_mut(), null_mut(), kind.as_mut_ptr(), kind.len() as u32) != 0 };
    if !ok {
        return Err(std::io::Error::last_os_error());
    }
    if String::from_utf16_lossy(&kind).to_ascii_lowercase().contains("fat") {
        return Ok(None);
    }
    let (disk, number) = place(file)?;
    Ok(Some((disk, number, 0, 0)))
}

/// Disk and number of the file open as `file`: they tell it from the others as long as it is open,
/// on FAT too.
#[cfg(unix)]
fn place(file: &File) -> std::io::Result<(u64, u64)> {
    let meta = file.metadata()?;
    Ok((std::os::unix::fs::MetadataExt::dev(&meta), std::os::unix::fs::MetadataExt::ino(&meta)))
}

#[cfg(windows)]
fn place(file: &File) -> std::io::Result<(u64, u64)> {
    let info = crate::replace::by_handle(file)?;
    Ok((info.dwVolumeSerialNumber.into(), u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow)))
}

/// Whether what is at `path`, itself and not what it leads to, is the file open as `file`.
pub(super) fn is_at(file: &File, path: &Path) -> bool {
    #[cfg(unix)]
    let there = path.symlink_metadata().map(|m| (std::os::unix::fs::MetadataExt::dev(&m), std::os::unix::fs::MetadataExt::ino(&m)));
    // Opened to be looked at only, which goes with any other use of it; a link is opened itself.
    #[cfg(windows)]
    let there = {
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES};
        let mut how = File::options();
        std::os::windows::fs::OpenOptionsExt::access_mode(&mut how, FILE_READ_ATTRIBUTES);
        std::os::windows::fs::OpenOptionsExt::custom_flags(&mut how, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
        how.open(path).and_then(|f| place(&f))
    };
    matches!((place(file), there), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_asked_before_starting() {
        assert!(fits(Some(MARGIN + 10), 10).is_ok());
        assert!(matches!(fits(Some(MARGIN + 9), 10), Err(Error::NoSpace { needed, free }) if needed == MARGIN + 10 && free == MARGIN + 9));
        assert!(fits(None, u64::MAX).is_ok(), "a disk that does not say is tried");
        assert!(fits(Some(u64::MAX - 1), u64::MAX).is_err());
        assert!(room(&std::env::temp_dir(), 1).is_ok());
        assert!(matches!(room(&std::env::temp_dir(), u64::MAX / 2), Err(Error::NoSpace { .. })));
    }

    #[test]
    fn fat_known_by_its_name() {
        assert!(is_fat(Some("vfat")) && is_fat(Some("fat32")) && is_fat(Some("fat")));
        assert!(!is_fat(Some("exfat")) && !is_fat(Some("ntfs")) && !is_fat(None));
        assert!(file_system(&std::env::temp_dir()).is_some_and(|k| !k.is_empty()));
    }
}
