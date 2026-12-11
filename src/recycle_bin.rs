//! Whether the disk of a path has a Recycle Bin, and on Windows whether it takes what is deleted
//! (#432). On Windows only fixed disks have one; and with it switched off for the disk (its
//! properties, "Don't move files to the Recycle Bin": `NukeOnDelete` of the volume) or for every
//! disk by the policy "Do not move deleted files to the Recycle Bin" (`NoRecycleFiles`), Windows
//! deletes for good what is sent to the Recycle Bin, without a word (winvm, 11/12): Delete asks
//! then as for deleting for good. The decisions without Windows, tested on Linux too, on the
//! model of `win_root`; the registry read under `cfg(windows)`, kept for each volume (`forget`
//! reads it again).

use crate::source::Deletion;

/// What the Recycle Bin of a path's disk does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bin {
    /// There, and taking what is deleted.
    On,
    /// There, but switched off: Windows deletes for good what is sent to it.
    Off(Off),
    /// No Recycle Bin: on Windows USB sticks, cards, shares, where "to the Recycle Bin" deletes
    /// for good without a word (NTFS stick, 2026-10-25): our own trash folder there. (A file too
    /// big for a Recycle Bin is another case: Windows asks itself, and its No is only a
    /// cancellation, `fault::cancelled`.)
    #[cfg_attr(not(windows), allow(dead_code))]
    Missing,
}

/// Why a Recycle Bin is switched off: for the disk, or for every disk by a policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    Disk,
    Policy,
}

/// What a deletion looks at: Delete also at a Recycle Bin switched off (#432); Save, the
/// rotations, a paste that replaces and the editor's Overwrite only at whether the disk has one,
/// as before, until it is decided what they do there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// A Recycle Bin switched off is a deletion for good.
    Switch,
    /// Only whether the disk has a Recycle Bin.
    Drive,
}

/// How a file of this computer goes: for good with the Options' `local_permanent`, else by its
/// disk's Recycle Bin (`bin`): there, to it; switched off, for good when `check` looks at it
/// (Windows would delete it for good anyway); none, our trash folder.
pub fn deletion(local_permanent: bool, bin: Bin, check: Check) -> Deletion {
    match bin {
        _ if local_permanent => Deletion::Permanent,
        Bin::Off(_) if check == Check::Switch => Deletion::Permanent,
        Bin::On | Bin::Off(_) => Deletion::SystemTrash,
        Bin::Missing => Deletion::TrashFolder,
    }
}

/// The Recycle Bin of a disk that has one by the policy `NoRecycleFiles` and the volume's
/// `NukeOnDelete` (`None`: not in the registry, as before the Recycle Bin of the disk was first
/// used or set: on). Any value other than 0 switches it off.
#[cfg_attr(not(windows), allow(dead_code))]
fn switched(policy: Option<u32>, nuke: Option<u32>) -> Bin {
    match () {
        _ if policy.is_some_and(|v| v != 0) => Bin::Off(Off::Policy),
        _ if nuke.is_some_and(|v| v != 0) => Bin::Off(Off::Disk),
        _ => Bin::On,
    }
}

/// The `{GUID}` of a volume's name, `\\?\Volume{…}\` (as `GetVolumeNameForVolumeMountPointW`
/// gives it, or the root of a junction to a volume); `None` for anything else.
#[cfg_attr(not(windows), allow(dead_code))]
fn guid_in(volume: &str) -> Option<String> {
    let prefix = r"\\?\Volume{";
    let head = volume.get(..prefix.len()).filter(|h| h.eq_ignore_ascii_case(prefix))?;
    let rest = &volume[head.len()..];
    let end = rest.find('}')?;
    (end > 0 && rest[..end].chars().all(|c| c.is_ascii_hexdigit() || c == '-')).then(|| format!("{{{}}}", &rest[..end]))
}

/// A root as `GetVolumeNameForVolumeMountPointW` takes it: `\\?\C:\` as `C:\`, with the final `\`.
#[cfg_attr(not(windows), allow(dead_code))]
fn mount_point(root: &str) -> String {
    let root = root.strip_prefix(r"\\?\").filter(|r| r.as_bytes().get(1) == Some(&b':')).unwrap_or(root);
    if root.ends_with('\\') { root.to_string() } else { format!("{root}\\") }
}

/// What the Recycle Bins of the volumes said, by their root (`win_root::root_key`).
#[cfg_attr(not(windows), allow(dead_code))]
static KEPT: std::sync::Mutex<std::collections::BTreeMap<String, Bin>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// The Recycle Bin of the volume `key` as said before, or `read` now and kept.
#[cfg_attr(not(windows), allow(dead_code))]
fn kept(key: &str, read: impl FnOnce() -> Bin) -> Bin {
    let mut kept = KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    *kept.entry(key.to_string()).or_insert_with(read)
}

/// The Recycle Bins read again at the next question: each new confirmation of a deletion, so
/// that a setting changed in Windows meanwhile counts.
pub fn forget() {
    KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
}

/// The Recycle Bin of the disk of `path`, as `check` looks at it. Only a fixed disk of this
/// computer has one; a share is never asked, it may not answer. Through a link or a junction on
/// a disk of this computer, where the path really is (`win_root::real_root_here`): `C:\NAS`, a
/// link to a share, has none (Dischi 2 of 9/12). The registry only for a fixed disk.
#[cfg(windows)]
pub fn of(path: &std::path::Path, check: Check) -> Bin {
    use std::os::windows::ffi::OsStrExt;
    // "D:\" for D:\Photos\a.jpg, "\\server\share\" for a network path.
    let (root, kind) = match crate::win_root::real_root_here(path) {
        Some((root, _, _)) if crate::devices::unc_root(&root) => return Bin::Missing,
        Some((root, _, kind)) => {
            let kind = kind.unwrap_or_else(|| crate::win_root::drive_kind(root.encode_utf16().collect()));
            (root, kind)
        }
        None => match path.ancestors().last() {
            Some(root) => (root.to_string_lossy().into_owned(), crate::win_root::drive_kind(root.as_os_str().encode_wide().collect())),
            None => return Bin::Missing,
        },
    };
    match () {
        _ if kind != crate::win_root::DRIVE_FIXED => Bin::Missing,
        _ if check == Check::Drive => Bin::On,
        _ => kept(&crate::win_root::root_key(&root), || registry::read(&root)),
    }
}

/// Off Windows a disk's trash is always there (the trash of freedesktop, or the error of the
/// `trash` crate); the tests set what Windows would say (`test_bin`).
#[cfg(not(windows))]
pub fn of(_: &std::path::Path, check: Check) -> Bin {
    #[cfg(test)]
    if let Some(bin) = TEST_BIN.with(std::cell::Cell::get) {
        return if check == Check::Drive && matches!(bin, Bin::Off(_)) { Bin::On } else { bin };
    }
    let _ = check;
    Bin::On
}

#[cfg(all(test, not(windows)))]
thread_local! {
    /// What `of` says in this test's thread (the app's window is drawn there).
    static TEST_BIN: std::cell::Cell<Option<Bin>> = const { std::cell::Cell::new(None) };
}

/// In this test's thread, every disk's Recycle Bin is `bin` (`None`: as off Windows).
#[cfg(all(test, not(windows)))]
pub fn test_bin(bin: Option<Bin>) {
    TEST_BIN.with(|b| b.set(bin));
}

#[cfg(windows)]
mod registry {
    use super::{Bin, guid_in, mount_point, switched};
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::Storage::FileSystem::GetVolumeNameForVolumeMountPointW;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_DWORD, RegGetValueW};

    /// The policy "Do not move deleted files to the Recycle Bin" (user's only, by Microsoft's
    /// documentation of ADMX_WindowsExplorer).
    const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    /// The Recycle Bin's settings of each volume, by its `{GUID}`.
    const VOLUMES: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume";

    /// The Recycle Bin of the fixed disk with the root `root`, from the registry.
    pub(super) fn read(root: &str) -> Bin {
        let policy = dword(POLICY, "NoRecycleFiles");
        let guid = volume_guid(root);
        let nuke = guid.as_deref().and_then(|g| dword(&format!(r"{VOLUMES}\{g}"), "NukeOnDelete"));
        let bin = switched(policy, nuke);
        log!("recycle bin of {root:?} (volume {guid:?}): policy {policy:?}, NukeOnDelete {nuke:?}: {bin:?}");
        bin
    }

    /// The `{GUID}` of the volume at `root`.
    fn volume_guid(root: &str) -> Option<String> {
        if let Some(guid) = guid_in(root) {
            return Some(guid);
        }
        let wide: Vec<u16> = mount_point(root).encode_utf16().chain([0]).collect();
        // "\\?\Volume{" + 36 + "}\" and its NUL: 50; more for room.
        let mut name = [0u16; 64];
        // SAFETY: a NUL-terminated wide string, and a buffer of the length given, both alive.
        let ok = unsafe { GetVolumeNameForVolumeMountPointW(wide.as_ptr(), name.as_mut_ptr(), name.len() as u32) };
        if ok == 0 {
            return None;
        }
        let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        guid_in(&String::from_utf16_lossy(&name[..len]))
    }

    /// The DWORD `value` of the key `key` of the user; `None` when the key or the value is not there.
    fn dword(key: &str, value: &str) -> Option<u32> {
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (key, value) = (wide(key), wide(value));
        let (mut data, mut size) = (0u32, std::mem::size_of::<u32>() as u32);
        // SAFETY: both strings end with a NUL; the data goes into a u32, whose size is given.
        let read = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_DWORD, std::ptr::null_mut(), (&raw mut data).cast(), &mut size)
        };
        (read == ERROR_SUCCESS).then_some(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #432: a Recycle Bin switched off (for the disk, or by the policy) is a deletion for good
    /// for Delete; Save and the others still as before; the Options' "for good" first; no
    /// Recycle Bin, our trash folder.
    #[test]
    fn deletion_by_the_recycle_bin() {
        for off in [Off::Disk, Off::Policy] {
            assert_eq!(deletion(false, Bin::Off(off), Check::Switch), Deletion::Permanent, "{off:?}");
            assert_eq!(deletion(false, Bin::Off(off), Check::Drive), Deletion::SystemTrash, "{off:?}");
        }
        for check in [Check::Switch, Check::Drive] {
            assert_eq!(deletion(false, Bin::On, check), Deletion::SystemTrash);
            assert_eq!(deletion(false, Bin::Missing, check), Deletion::TrashFolder);
            for bin in [Bin::On, Bin::Off(Off::Disk), Bin::Missing] {
                assert_eq!(deletion(true, bin, check), Deletion::Permanent, "{bin:?}");
            }
        }
    }

    /// #432: the registry's values. Not there: on (a Recycle Bin never set); 0: on; else off,
    /// the policy before the disk.
    #[test]
    fn switched_by_the_registry() {
        assert_eq!(switched(None, None), Bin::On);
        assert_eq!(switched(Some(0), Some(0)), Bin::On);
        assert_eq!(switched(None, Some(1)), Bin::Off(Off::Disk));
        assert_eq!(switched(Some(0), Some(1)), Bin::Off(Off::Disk));
        assert_eq!(switched(Some(1), None), Bin::Off(Off::Policy));
        assert_eq!(switched(Some(1), Some(1)), Bin::Off(Off::Policy));
    }

    #[test]
    fn volume_names() {
        let guid = "{0a1b2c3d-1111-2222-3333-444455556666}";
        assert_eq!(guid_in(&format!(r"\\?\Volume{guid}\")), Some(guid.to_string()));
        assert_eq!(guid_in(&format!(r"\\?\volume{guid}\")), Some(guid.to_string()));
        for other in [r"C:\", r"\\?\C:\", r"\\server\share\", r"\\?\Volume{}\", r"\\?\Volume{x y}\", r"\\?\Volume{abc"] {
            assert_eq!(guid_in(other), None, "{other}");
        }
        assert_eq!(mount_point(r"\\?\C:\"), r"C:\");
        assert_eq!(mount_point(r"D:\"), r"D:\");
        assert_eq!(mount_point("D:"), r"D:\");
    }

    /// #432: Delete with the Recycle Bin of the disk switched off (as Windows would say it):
    /// the red confirmation for good, not "Move to trash"; Save still as before (Piero to
    /// decide). Off Windows only, where the tests set the Recycle Bin.
    #[test]
    #[cfg(not(windows))]
    fn delete_asks_for_good_with_the_recycle_bin_off() {
        use crate::audit_family_1::{Harness, folder, own_folder};
        if own_folder("recycle_bin::tests::delete_asks_for_good_with_the_recycle_bin_off") {
            return;
        }
        let dir = folder("bin-off", &["a.png", "b.png"]);
        let mut h = Harness::new(&dir);
        h.until(|app| app.files().len() == 2, "the folder listed");
        let a = format!("{}a.png", h.app.dir);
        // The harness deletes for good, the real trash kept out; nothing is confirmed here.
        h.app.settings.local_permanent = false;
        for off in [Off::Disk, Off::Policy] {
            test_bin(Some(Bin::Off(off)));
            h.app.ask_delete_paths(vec![a.clone()], false, None);
            let how = h.app.delete_confirm.as_ref().map(|c| c.2);
            assert_eq!(how, Some(Deletion::Permanent), "{off:?}: Move to trash, and Windows deletes for good");
            h.app.delete_confirm = None;
            let loader = h.app.loader.as_ref().unwrap();
            assert_eq!(loader.deletion(&a, false, crate::settings::RemoteDelete::default(), Check::Drive), Deletion::SystemTrash, "Save changed");
        }
        test_bin(Some(Bin::On));
        h.app.ask_delete_paths(vec![a.clone()], false, None);
        assert_eq!(h.app.delete_confirm.as_ref().map(|c| c.2), Some(Deletion::SystemTrash));
        h.app.delete_confirm = None;
        test_bin(None);
    }

    /// What a volume said is kept, not read at each frame; `forget` has it read again.
    #[test]
    fn kept_until_forgotten() {
        let key = "recycle_bin::tests::kept_until_forgotten";
        let reads = std::cell::Cell::new(0);
        let read = |bin| {
            reads.set(reads.get() + 1);
            bin
        };
        assert_eq!(kept(key, || read(Bin::On)), Bin::On);
        assert_eq!(kept(key, || read(Bin::Off(Off::Disk))), Bin::On, "read again");
        assert_eq!(reads.get(), 1);
        forget();
        assert_eq!(kept(key, || read(Bin::Off(Off::Disk))), Bin::Off(Off::Disk));
        assert_eq!(reads.get(), 2);
    }
}
