//! Whether the disk of a path has a Recycle Bin (`has_recycle_bin`): on Windows only fixed disks.

use std::path::Path;


/// Does the drive of this path have a Recycle Bin? On Windows only fixed disks do: on USB sticks,
/// cards and network drives "to the Recycle Bin" deletes for good, without a word (the `trash`
/// crate asks with `FOF_NO_UI`, which also hides Windows' warning; NTFS stick, 2026-10-25).
/// Through a link or a junction on a disk of this computer, where the path really is
/// (`win_root::real_root_here`): `C:\NAS`, a link to a share, has none (Dischi 2 of 9/12).
#[cfg(windows)]
pub fn has_recycle_bin(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    // "D:\" for D:\Photos\a.jpg, "\\server\share\" for a network path.
    let kind = match crate::win_root::real_root_here(path) {
        // A share never has one: not asked, it may not answer.
        Some((root, _, _)) if crate::devices::unc_root(&root) => return false,
        Some((root, _, kind)) => kind.unwrap_or_else(|| crate::win_root::drive_kind(root.encode_utf16().collect())),
        None => match path.ancestors().last() {
            Some(root) => crate::win_root::drive_kind(root.as_os_str().encode_wide().collect()),
            None => return false,
        },
    };
    kind == crate::win_root::DRIVE_FIXED
}

#[cfg(not(windows))]
pub fn has_recycle_bin(_: &Path) -> bool {
    true
}
