//! What the disk of a folder can hold (its free space, its largest file), what tells one file on it
//! from another, and whether it writes a file over in place.

use std::fs::File;
use std::path::{Path, PathBuf};

use super::Error;

/// Left free beyond the new file.
const MARGIN: u64 = 16 << 20;
/// FAT keeps the size of a file in 32 bits.
pub(crate) const FAT_MOST: u64 = u32::MAX as u64;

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
    if holds(file_system(dir).as_deref(), size) { Ok(()) } else { Err(Error::TooLargeForDisk) }
}

/// Whether a file system, `kind` as `file_system` gives it, takes a file of `size` bytes: all but
/// FAT do, and one not known is tried.
pub(crate) fn holds(kind: Option<&str>, size: u64) -> bool {
    size <= FAT_MOST || !is_fat(kind)
}

fn is_fat(kind: Option<&str>) -> bool {
    matches!(kind, Some("vfat" | "msdos" | "fat" | "fat32"))
}

/// Whether the disk of the folder `dir` may write the item just renamed long after its new name
/// (`source::fat_names`, which asks at each rename): FAT, exFAT, and an external disk whose file system
/// is not known, as exFAT or NTFS through FUSE. One call of the system on any other. gvfs is not asked:
/// it would ask the phone.
#[cfg(target_os = "linux")]
pub(crate) fn late_names(dir: &Path) -> bool {
    #[cfg(test)]
    if let Some(kind) = pretend::said(dir) {
        return is_fat(Some(kind)) || matches!(kind, "exfat" | "fuseblk");
    }
    said_by_the_system(dir).is_some_and(|fs| late_kind(&fs, || crate::devices::on_external(dir)))
}

/// Whether the disk of `dir` is a FAT or exFAT of the kernel, all written by one `syncfs`: that call says nothing to
/// the program behind a disk through FUSE.
#[cfg(target_os = "linux")]
pub(crate) fn written_whole(dir: &Path) -> bool {
    #[cfg(test)]
    if let Some(kind) = pretend::said(dir) {
        return is_fat(Some(kind)) || kind == "exfat";
    }
    said_by_the_system(dir).is_some_and(|fs| fat_magic(&fs))
}

/// Whether the disk of `path` keeps the permissions of each file: those of Linux and NFS. On any other (FAT, NTFS, a
/// disc, a share, FUSE) they may be one for all, said when it was mounted. One call of the system.
#[cfg(target_os = "linux")]
pub(crate) fn own_rights(path: &Path) -> bool {
    #[cfg(test)]
    if let Some(kind) = pretend::said(path) {
        return matches!(kind, "ext4" | "btrfs" | "xfs" | "tmpfs");
    }
    said_by_the_system(path).is_some_and(|fs| rights_kind(&fs))
}

#[cfg(target_os = "linux")]
fn rights_kind(fs: &libc::statfs) -> bool {
    /// Those `libc` does not name.
    const ZFS: libc::__fsword_t = 0x2fc1_2fc1;
    const BCACHEFS: libc::__fsword_t = 0xca45_1a4e;
    const JFS: libc::__fsword_t = 0x3153_464a;
    matches!(
        fs.f_type,
        libc::EXT4_SUPER_MAGIC | libc::BTRFS_SUPER_MAGIC | libc::XFS_SUPER_MAGIC | libc::F2FS_SUPER_MAGIC | libc::TMPFS_MAGIC | libc::OVERLAYFS_SUPER_MAGIC
            | libc::NFS_SUPER_MAGIC | libc::ECRYPTFS_SUPER_MAGIC | libc::REISERFS_SUPER_MAGIC | libc::NILFS_SUPER_MAGIC | ZFS | BCACHEFS | JFS
    )
}

/// The file system of `dir`; never one of gvfs.
#[cfg(target_os = "linux")]
fn said_by_the_system(dir: &Path) -> Option<libc::statfs> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(folder(dir).as_os_str().as_bytes()).ok()?;
    if crate::source::in_gvfs("", &dir.to_string_lossy()) {
        return None;
    }
    // SAFETY: a path ending in a zero and a plain structure filled by the call, both alive for it.
    unsafe {
        let mut fs: libc::statfs = std::mem::zeroed();
        (libc::statfs(path.as_ptr(), &mut fs) == 0).then_some(fs)
    }
}

/// `late_names` of the file system `fs`; `external` is asked only of one not known.
#[cfg(target_os = "linux")]
fn late_kind(fs: &libc::statfs, external: impl FnOnce() -> bool) -> bool {
    /// The NTFS of the kernel, which `libc` does not name.
    const NTFS3: libc::__fsword_t = 0x7366_746e;
    let known = matches!(fs.f_type, libc::EXT4_SUPER_MAGIC | libc::BTRFS_SUPER_MAGIC | libc::XFS_SUPER_MAGIC | NTFS3);
    fat_magic(fs) || (!known && external())
}

/// MSDOS_SUPER_MAGIC, EXFAT_SUPER_MAGIC.
#[cfg(target_os = "linux")]
fn fat_magic(fs: &libc::statfs) -> bool {
    matches!(fs.f_type, 0x4d44 | 0x2011_bab0)
}

/// "" is the current folder.
fn folder(dir: &Path) -> &Path {
    if dir.as_os_str().is_empty() { Path::new(".") } else { dir }
}

/// The file system that holds `dir`, in lower case, as the system names it: "btrfs", "ext4", "ntfs3" on
/// Linux, "ntfs", "fat32" on Windows. `None` when it does not say, and, on Windows, for a place on the
/// network: it says "ntfs" too, whatever the disk of the other computer is (Linux says "cifs", "nfs4").
#[cfg(not(windows))]
pub(crate) fn file_system(dir: &Path) -> Option<String> {
    #[cfg(test)]
    if let Some(kind) = pretend::kind(dir) {
        return Some(kind);
    }
    let real = folder(dir).canonicalize().ok()?;
    let mounts = std::fs::read_to_string("/proc/self/mounts").ok()?;
    crate::devices::mount_kind(&mounts, &real.to_string_lossy()).map(str::to_ascii_lowercase)
}

#[cfg(windows)]
pub(crate) fn file_system(dir: &Path) -> Option<String> {
    #[cfg(test)]
    if let Some(kind) = pretend::kind(dir) {
        return Some(kind);
    }
    volume_says(dir).map(|(kind, _)| kind)
}

/// The file system of the volume that holds `dir`, as `file_system` gives it, and its serial number.
#[cfg(windows)]
fn volume_says(dir: &Path) -> Option<(String, u32)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};
    let whole = std::path::absolute(folder(dir)).ok()?;
    if crate::devices::on_network(&whole) {
        return None;
    }
    let wide: Vec<u16> = whole.as_os_str().encode_wide().chain([0]).collect();
    // Never longer than the path; Windows refuses one shorter, even for "C:\\".
    let mut root = vec![0u16; wide.len().max(512)];
    let (mut name, mut serial) = ([0u16; 64], 0);
    // SAFETY: wide strings ending in a zero, alive for the calls; each buffer is written within the
    // length given (in characters); the values not wanted are null.
    let ok = unsafe {
        GetVolumePathNameW(wide.as_ptr(), root.as_mut_ptr(), root.len() as u32) != 0
            && GetVolumeInformationW(root.as_ptr(), std::ptr::null_mut(), 0, &mut serial, std::ptr::null_mut(), std::ptr::null_mut(), name.as_mut_ptr(), name.len() as u32) != 0
    };
    let len = name.iter().position(|&c| c == 0)?;
    ok.then(|| (String::from_utf16_lossy(&name[..len]).to_ascii_lowercase(), serial))
}

/// What tells the disk that holds `dir` from any other, FAT too, wherever and whenever it is connected:
/// the UUID of its file system, which udev knows; on Windows the serial number of the volume. Not the
/// number that the system gives it, another each time, or that of the disk connected there before.
/// `None`: not known (in memory, ZFS, some disks of other programs).
pub(crate) fn volume(dir: &Path) -> Option<String> {
    #[cfg(test)]
    if let Some(id) = pretend::volume(dir) {
        return id;
    }
    #[cfg(windows)]
    {
        volume_says(dir).filter(|(_, serial)| *serial != 0).map(|(_, serial)| format!("{serial:08x}"))
    }
    #[cfg(not(windows))]
    {
        let real = folder(dir).canonicalize().ok()?;
        let mounts = std::fs::read_to_string("/proc/self/mounts").ok()?;
        let device = Path::new(&crate::devices::unescape_mount(crate::devices::disk_of(&mounts, &real.to_string_lossy())?)).canonicalize().ok()?;
        let known = std::fs::read_dir("/dev/disk/by-uuid").ok()?.flatten().find(|link| link.path().canonicalize().is_ok_and(|to| to == device))?;
        Some(known.file_name().to_string_lossy().into_owned())
    }
}

/// What tells the file open as `file` from any other, and one written again from itself: disk, number,
/// and when anything of it changed last, which no program sets by chance as it does the date (0 on a disk
/// of Windows that does not say).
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
        if ok && fat_magic(&fs) {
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
    use windows_sys::Win32::Storage::FileSystem::{FILE_BASIC_INFO, FileBasicInfo, GetFileInformationByHandleEx, GetVolumeInformationByHandleW};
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
    let mut info = FILE_BASIC_INFO::default();
    // SAFETY: a plain structure, of the size said, filled by the call on a file that stays open meanwhile.
    let ok = unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), FileBasicInfo, (&raw mut info).cast(), size_of::<FILE_BASIC_INFO>() as u32) != 0 };
    Ok(Some((disk, number, if ok { info.ChangeTime } else { 0 }, 0)))
}

/// What tells the file open as `file` from any other after a restart too: its number, and that of its
/// disk as the disk itself has it (ext4, btrfs), where `node` has one that depends on what was
/// connected first. XFS and F2FS give here too the number of the device: if it is another after a
/// restart, the file is not recognised, and is left. `None` when either is not there: FAT and
/// exFAT, some disks of other programs (FUSE).
pub(super) fn lasting(file: &File) -> Option<(u64, u64)> {
    let (disk, number, ..) = node(file).ok()??;
    #[cfg(unix)]
    let disk = {
        let _ = disk;
        // SAFETY: a plain structure filled by the call, on a file that stays open meanwhile.
        let (ok, fs) = unsafe {
            let mut fs: libc::statvfs = std::mem::zeroed();
            (libc::fstatvfs(std::os::fd::AsRawFd::as_raw_fd(file), &mut fs) == 0, fs)
        };
        if ok { fs.f_fsid } else { 0 }
    };
    (disk != 0).then_some((disk, number))
}

/// Disk and number of the file open as `file`: they tell it from the others as long as it is open,
/// on FAT too.
#[cfg(unix)]
fn place(file: &File) -> std::io::Result<(u64, u64)> {
    #[cfg(test)]
    if let Some(number) = *NUMBER.lock().unwrap() {
        return Ok((1, number));
    }
    let meta = file.metadata()?;
    Ok((std::os::unix::fs::MetadataExt::dev(&meta), std::os::unix::fs::MetadataExt::ino(&meta)))
}

#[cfg(windows)]
fn place(file: &File) -> std::io::Result<(u64, u64)> {
    let info = crate::replace::by_handle(file)?;
    Ok((info.dwVolumeSerialNumber.into(), u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow)))
}

/// Whether what is at `path`, itself and not what it leads to, is the file open as `file`.
pub(crate) fn is_at(file: &File, path: &Path) -> bool {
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

/// Tests: the number a disk gives to every file.
#[cfg(all(test, unix))]
pub(crate) static NUMBER: std::sync::Mutex<Option<u64>> = std::sync::Mutex::new(None);

/// Whether the files open as `a` and `b` are surely one, by two of its names, so that one name may go
/// and nothing with it. Not by the number of the file alone, which some drives of the network give
/// the same to every file: each must have two names at least, and the same length and date.
pub(crate) fn two_names(a: &File, b: &File) -> bool {
    let seen = |f: &File| -> std::io::Result<_> {
        let meta = f.metadata()?;
        Ok((place(f)?, names(f)?, meta.len(), meta.modified()?))
    };
    matches!((seen(a), seen(b)), (Ok(a), Ok(b)) if a == b && a.0.1 != 0 && a.1 >= 2)
}

/// How many names the file open as `file` has.
pub(super) fn names(file: &File) -> std::io::Result<u64> {
    #[cfg(unix)]
    let names = std::os::unix::fs::MetadataExt::nlink(&file.metadata()?);
    #[cfg(windows)]
    let names = crate::replace::by_handle(file)?.nNumberOfLinks.into();
    Ok(names)
}

/// Whether the disk writes the file open as `file` elsewhere when it is written over: one that NTFS
/// keeps compressed, encrypted or with holes, on Linux too; one with holes of any disk, which would
/// also be filled.
pub(super) fn elsewhere(file: &File) -> bool {
    /// FILE_ATTRIBUTE_SPARSE_FILE, _COMPRESSED, _ENCRYPTED.
    const NTFS: u32 = 0x200 | 0x800 | 0x4000;
    let Ok(meta) = file.metadata() else { return true };
    #[cfg(windows)]
    {
        std::os::windows::fs::MetadataExt::file_attributes(&meta) & NTFS != 0
    }
    #[cfg(unix)]
    {
        // What NTFS says of it, on the drivers of Linux (ntfs3, ntfs-3g); no other disk has it.
        #[cfg(target_os = "linux")]
        {
            let mut said = [0u8; 4];
            // SAFETY: a name ending in a zero, a buffer of the length said, a file open for the call.
            let n = unsafe { libc::fgetxattr(std::os::fd::AsRawFd::as_raw_fd(file), c"system.ntfs_attrib".as_ptr(), said.as_mut_ptr().cast(), said.len()) };
            if n == 4 {
                return u32::from_le_bytes(said) & NTFS != 0;
            }
        }
        // A small file can sit in the tables of the disk, with no blocks of its own.
        std::os::unix::fs::MetadataExt::blocks(&meta) * 512 + 4096 <= meta.len()
    }
}

/// Whether the disk of `dir` has platters, for sure: not one on USB, which says so of sticks too,
/// nor one of a virtual machine.
// ponytail: Windows never says yes, and the words for a memory disk hold for one with platters too;
// IOCTL_STORAGE_QUERY_PROPERTY tells them apart.
#[cfg(not(target_os = "linux"))]
pub(super) fn has_platters(_: &Path) -> bool {
    false
}

#[cfg(target_os = "linux")]
pub(super) fn has_platters(dir: &Path) -> bool {
    // Read once: asked for each folder, and the system makes it anew at each reading, a part for each core.
    static VIRTUAL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *VIRTUAL.get_or_init(|| virtual_machine(&std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default())) {
        return false;
    }
    let Ok(meta) = std::fs::metadata(folder(dir)) else { return false };
    let dev = std::os::unix::fs::MetadataExt::dev(&meta);
    Path::new(&format!("/sys/dev/block/{}:{}", libc::major(dev), libc::minor(dev))).canonicalize().is_ok_and(|d| platters(&d))
}

/// Whether the processor, as `/proc/cpuinfo` tells it, is one of a virtual machine, whose disks say
/// what they like: a file on an SSD says it has platters.
#[cfg(target_os = "linux")]
fn virtual_machine(cpuinfo: &str) -> bool {
    cpuinfo.lines().filter_map(|l| l.split_once(':')).any(|(name, value)| name.trim() == "flags" && value.split_whitespace().any(|f| f == "hypervisor"))
}

/// `has_platters` of the disk, or the part of one, that the system shows as the folder `disk`.
#[cfg(target_os = "linux")]
fn platters(disk: &Path) -> bool {
    // An encrypted disk, or one made of several: all of those below it.
    let mut below = std::fs::read_dir(disk.join("slaves")).into_iter().flatten().flatten().filter_map(|d| d.path().canonicalize().ok()).peekable();
    if below.peek().is_some() {
        return below.all(|d| platters(&d));
    }
    let shown = disk.to_string_lossy();
    if ["/usb", "/virtio", "/virtual/"].iter().any(|k| shown.contains(k)) {
        return false;
    }
    let says = |d: &Path| std::fs::read_to_string(d.join("queue/rotational")).ok();
    // A part has it in its disk.
    says(disk).or_else(|| says(disk.parent()?)).is_some_and(|s| s.trim() == "1")
}

/// The mount table of now.
#[cfg(not(windows))]
fn mount_table() -> String {
    #[cfg(test)]
    TABLES_READ.set(TABLES_READ.get() + 1);
    #[cfg(test)]
    if let Some(made_up) = MOUNTS.with_borrow(Clone::clone) {
        return made_up;
    }
    std::fs::read_to_string("/proc/self/mounts").unwrap_or_default()
}

#[cfg(all(test, not(windows)))]
thread_local! {
    /// A mount table made by a test, in place of the system's, for `mounted_in`.
    pub(crate) static MOUNTS: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// How many times the table was read.
    static TABLES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The disks and the shares mounted at one of `paths` of this computer, or below one: where, and
/// whether each is of the network (a phone through gvfs too). Only the mount table and the links
/// above each path are read, never what is mounted; no link at or below a path is followed.
#[cfg(not(windows))]
pub(crate) fn mounted_in<'a>(paths: impl Iterator<Item = &'a Path>) -> Vec<(PathBuf, bool)> {
    // With no path the table is not read: with the menu open this is asked at every frame (audit
    // 30/12 N05.4).
    let mut paths = paths.peekable();
    if paths.peek().is_none() {
        return Vec::new();
    }
    let table = mount_table();
    let mounts: Vec<(PathBuf, bool)> = table
        .lines()
        .filter_map(|l| {
            let mut f = l.split(' ').skip(1);
            let (at, kind) = (crate::devices::unescape_mount(f.next()?), f.next()?);
            Some((at.into(), crate::devices::network_kind(kind) || kind == "autofs"))
        })
        .collect();
    let mut folders = std::collections::HashMap::new();
    let mut found = Vec::new();
    for path in paths {
        let path: PathBuf = path.components().collect();
        let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else { continue };
        let dir = folders.entry(dir.to_path_buf()).or_insert_with(|| crate::devices::lead(&table, dir, |p| std::fs::read_link(p).ok()));
        let real = dir.join(name);
        found.extend(mounts.iter().filter(|(at, _)| at.starts_with(&real)).cloned());
    }
    found
}

/// Windows mounts a disk in a folder through a junction, a link as the others, never followed.
#[cfg(windows)]
pub(crate) fn mounted_in<'a>(_: impl Iterator<Item = &'a Path>) -> Vec<(PathBuf, bool)> {
    Vec::new()
}

/// Folders the tests give a file system of their own.
#[cfg(test)]
pub(crate) mod pretend {
    use super::*;
    use std::sync::Mutex;

    /// Each folder, its file system, and how many times it was asked.
    static DISKS: Mutex<Vec<(PathBuf, &'static str, usize)>> = Mutex::new(Vec::new());

    /// `dir`, a real path, is on a disk of `kind` from now on.
    pub(crate) fn mount(dir: &Path, kind: &'static str) {
        DISKS.lock().unwrap().push((dir.to_path_buf(), kind, 0));
    }

    /// What `volume` is to answer, the last said.
    static VOLUMES: Mutex<Vec<(PathBuf, Option<String>)>> = Mutex::new(Vec::new());

    /// `dir`, a real path, is on the disk `id` from now on; `None`: on one not known.
    pub(crate) fn connect(dir: &Path, id: Option<&str>) {
        VOLUMES.lock().unwrap().push((dir.to_path_buf(), id.map(str::to_string)));
    }

    pub(super) fn volume(dir: &Path) -> Option<Option<String>> {
        VOLUMES.lock().unwrap().iter().rev().find(|(at, _)| dir.starts_with(at)).map(|(_, id)| id.clone())
    }

    pub(super) fn kind(dir: &Path) -> Option<String> {
        let mut disks = DISKS.lock().unwrap();
        let disk = disks.iter_mut().find(|d| dir.starts_with(&d.0))?;
        disk.2 += 1;
        Some(disk.1.to_string())
    }

    /// `kind`, not counted as asked.
    #[cfg(target_os = "linux")]
    pub(crate) fn said(dir: &Path) -> Option<&'static str> {
        DISKS.lock().unwrap().iter().find(|d| dir.starts_with(&d.0)).map(|d| d.1)
    }

    /// How many times the file system of `dir` was asked.
    pub(crate) fn asked(dir: &Path) -> usize {
        DISKS.lock().unwrap().iter().find(|d| d.0 == dir).map_or(0, |d| d.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audit 30/12 N05.4: with no folder among the items the mount table is not read.
    #[cfg(not(windows))]
    #[test]
    fn no_folder_no_mount_table() {
        TABLES_READ.set(0);
        assert!(mounted_in(std::iter::empty()).is_empty());
        assert_eq!(TABLES_READ.get(), 0);
        MOUNTS.set(Some("made-up /made-up/a ext4 rw 0 0\n".into()));
        assert_eq!(mounted_in([Path::new("/made-up")].into_iter()).len(), 1);
        MOUNTS.set(None);
        assert_eq!(TABLES_READ.get(), 1);
    }

    /// D460: FAT and exFAT always, the disks of a computer never, and never asked where they are; one
    /// not known (FUSE here) if it is external.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_disks_whose_names_come_late() {
        let fs = |kind| {
            // SAFETY: a plain structure, valid with every byte zero.
            let mut fs: libc::statfs = unsafe { std::mem::zeroed() };
            fs.f_type = kind;
            fs
        };
        for (kind, late) in [(0x4d44, true), (0x2011_bab0, true), (0xef53, false), (0x9123_683e, false), (0x5846_5342, false), (0x7366_746e, false)] {
            assert_eq!(late_kind(&fs(kind), || panic!("{kind:x}: asked where it is")), late, "{kind:x}");
        }
        for external in [true, false] {
            assert_eq!(late_kind(&fs(0x6573_5546), || external), external);
        }
        // E.51: whether the permissions a file shows are its own: FAT, exFAT, NTFS, FUSE, a disc, a share; ext4, btrfs, XFS, NFS.
        for (kind, own) in [(0x4d44, false), (0x2011_bab0, false), (0x7366_746e, false), (0x6573_5546, false), (0x9660, false), (0xff53_4d42, false), (0xef53, true), (0x9123_683e, true), (0x5846_5342, true), (0x6969, true)] {
            assert_eq!(rights_kind(&fs(kind)), own, "{kind:x}");
        }
    }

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

    /// The same for all that is on a disk; nothing for a folder that is on none.
    #[test]
    fn a_disk_known_by_its_own_identity() {
        let dir = std::env::temp_dir().canonicalize().unwrap();
        let id = volume(&dir);
        assert!(!cfg!(windows) || id.is_some());
        assert_eq!(id, volume(&dir));
        assert_eq!((volume(Path::new("/proc")).filter(|_| cfg!(target_os = "linux")), volume(&dir.join("made up, not there")).filter(|_| cfg!(unix))), (None, None));
    }

    /// 4 GiB less a byte is the largest file of FAT; the others, and a disk not known, take any.
    #[test]
    fn four_gib_not_on_fat() {
        let gib4 = 4u64 << 30;
        for fat in ["vfat", "msdos", "fat", "fat32"] {
            assert!(holds(Some(fat), gib4 - 1) && !holds(Some(fat), gib4), "{fat}");
        }
        assert!([Some("exfat"), Some("ntfs"), Some("fuseblk"), None].into_iter().all(|kind| holds(kind, gib4)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_virtual_machine_known_by_its_processor() {
        // Shortened, and not of a real computer.
        let cpu = |flags: &str| format!("processor\t: 0\nmodel name\t: Made up CPU\nflags\t\t: {flags}\nbugs\t\t:\n\n");
        assert!(virtual_machine(&cpu("fpu sse2 hypervisor lahf_lm")));
        assert!(virtual_machine(&format!("{}{}", cpu("fpu"), cpu("hypervisor"))));
        assert!(!virtual_machine(&cpu("fpu sse2 vmx")) && !virtual_machine(""));
        assert!(!virtual_machine("model name\t: hypervisor\n") && !virtual_machine(&cpu("nohypervisor")));
    }

    /// As the system shows them in /sys: a disk, a part of it, one on USB, one encrypted above others.
    #[cfg(target_os = "linux")]
    #[test]
    fn platters_only_when_sure() {
        let root = std::env::temp_dir().join(format!("eyecansee-crypt-sys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let disk = |name: &str, rotational: &str| {
            let dir = root.join(name);
            std::fs::create_dir_all(dir.join("queue")).unwrap();
            std::fs::create_dir_all(dir.join("part1")).unwrap();
            std::fs::write(dir.join("queue/rotational"), rotational).unwrap();
            dir
        };
        let (hdd, ssd, stick) = (disk("pci/sda", "1\n"), disk("pci/nvme0", "0\n"), disk("usb1/sdb", "1\n"));
        assert!(platters(&hdd) && platters(&hdd.join("part1")));
        assert!(!platters(&ssd) && !platters(&ssd.join("part1")) && !platters(&stick) && !platters(&stick.join("part1")));
        assert!(!platters(&disk("virtio3/vda", "1\n")) && !platters(&disk("virtual/loop0", "1\n")) && !platters(&root.join("none")));
        let above = |name: &str, below: &[&Path]| {
            let dir = disk(&format!("virtual/{name}"), "1\n");
            std::fs::create_dir(dir.join("slaves")).unwrap();
            below.iter().enumerate().for_each(|(n, b)| std::os::unix::fs::symlink(b, dir.join("slaves").join(n.to_string())).unwrap());
            dir
        };
        assert!(platters(&above("dm-0", &[&hdd.join("part1")])));
        assert!(!platters(&above("dm-1", &[&stick])) && !platters(&above("dm-2", &[&hdd, &ssd])));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
