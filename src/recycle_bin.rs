//! Whether the disk of a path has a Recycle Bin, and on Windows whether it takes what is deleted
//! (#432). On Windows only fixed disks have one; and with it switched off for the disk (its
//! properties, "Don't move files to the Recycle Bin": `NukeOnDelete` of the volume) or for every
//! disk by the policy "Do not move deleted files to the Recycle Bin" (`NoRecycleFiles`), Windows
//! deletes for good what is sent to the Recycle Bin, without a word (Windows 11, 11/12): Delete asks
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

/// Who deletes, for what a Recycle Bin switched off does (#432, Piero 11/12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// Delete: a deletion for good, asked as such (the red confirmation).
    Delete,
    /// The original of Save, the rotations, the editor's Overwrite, a file replaced by a paste,
    /// a paste undone: into the `.EyeCanSee-trash` of its folder, as on a USB stick.
    Keep,
}

/// How a file of this computer goes: for good with the Options' `local_permanent`, else by its
/// disk's Recycle Bin (`bin`): there, to it; none, our trash folder; switched off (Windows would
/// delete it for good), for good for Delete, our trash folder for the others (`check`).
pub fn deletion(local_permanent: bool, bin: Bin, check: Check) -> Deletion {
    match bin {
        _ if local_permanent => Deletion::Permanent,
        Bin::On => Deletion::SystemTrash,
        Bin::Off(_) if check == Check::Delete => Deletion::Permanent,
        Bin::Off(_) | Bin::Missing => Deletion::TrashFolder,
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

/// What the Recycle Bins of the volumes said, by their root (`win_root::root_key`), and when.
#[cfg_attr(not(windows), allow(dead_code))]
static KEPT: std::sync::Mutex<std::collections::BTreeMap<String, (std::time::Instant, Bin)>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// How long what a volume said holds: the windows of Save and of the editor ask at each frame.
#[cfg_attr(not(windows), allow(dead_code))]
const FRESH: std::time::Duration = std::time::Duration::from_secs(5);

/// The Recycle Bin of the volume `key` as said less than `FRESH` before `now`, or `read` now
/// and kept.
#[cfg_attr(not(windows), allow(dead_code))]
fn kept(key: &str, now: std::time::Instant, read: impl FnOnce() -> Bin) -> Bin {
    let mut kept = KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match kept.get(key) {
        Some((at, bin)) if now.saturating_duration_since(*at) < FRESH => *bin,
        _ => {
            let bin = read();
            kept.insert(key.to_string(), (now, bin));
            bin
        }
    }
}

/// The Recycle Bins read again at the next question: each new confirmation of a deletion, so
/// that a setting changed in Windows meanwhile counts.
pub fn forget() {
    KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
}

/// The Recycle Bin of the disk of `path`. Only a fixed disk of this
/// computer has one; a share is never asked, it may not answer. Through a link or a junction on
/// a disk of this computer, where the path really is (`win_root::real_root_here`): `C:\NAS`, a
/// link to a share, has none (Dischi 2 of 9/12). The registry only for a fixed disk.
#[cfg(windows)]
pub fn of(path: &std::path::Path) -> Bin {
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
    match kind == crate::win_root::DRIVE_FIXED {
        true => kept(&crate::win_root::root_key(&root), std::time::Instant::now(), || registry::read(&root)),
        false => Bin::Missing,
    }
}

/// Off Windows a disk's trash is always there (the trash of freedesktop, or the error of the
/// `trash` crate); the tests set what Windows would say (`test_bin`).
#[cfg(not(windows))]
pub fn of(path: &std::path::Path) -> Bin {
    #[cfg(test)]
    if let Some(bin) = TEST_BINS.with(|bins| bins.borrow().iter().find(|(under, _)| path.starts_with(under)).map(|(_, bin)| *bin)) {
        return bin;
    }
    let _ = path;
    Bin::On
}

#[cfg(all(test, not(windows)))]
thread_local! {
    /// What `of` says in this test's thread (the app's window is drawn there), for the paths
    /// under each folder, the first that holds the path.
    static TEST_BINS: std::cell::RefCell<Vec<(std::path::PathBuf, Bin)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// In this test's thread, every disk's Recycle Bin is `bin` (`None`: as off Windows).
#[cfg(all(test, not(windows)))]
pub fn test_bin(bin: Option<Bin>) {
    test_bins(bin.map(|bin| (std::path::PathBuf::new(), bin)).into_iter().collect());
}

/// In this test's thread, the Recycle Bin of the paths under each folder (the first that holds
/// the path); any other path as off Windows.
#[cfg(all(test, not(windows)))]
pub fn test_bins(bins: Vec<(std::path::PathBuf, Bin)>) {
    TEST_BINS.with(|b| *b.borrow_mut() = bins);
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
    /// for Delete, our trash folder for Save and the others; the Options' "for good" first; no
    /// Recycle Bin, our trash folder.
    #[test]
    fn deletion_by_the_recycle_bin() {
        for off in [Off::Disk, Off::Policy] {
            assert_eq!(deletion(false, Bin::Off(off), Check::Delete), Deletion::Permanent, "{off:?}");
            assert_eq!(deletion(false, Bin::Off(off), Check::Keep), Deletion::TrashFolder, "{off:?}");
        }
        for check in [Check::Delete, Check::Keep] {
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
    /// the red confirmation for good, not "Move to trash"; Save's original into the folder's
    /// `.EyeCanSee-trash`. Off Windows only, where the tests set the Recycle Bin.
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
            let how = h.app.delete_restore.delete_confirm.as_ref().map(|c| c.how());
            assert_eq!(how, Some(Deletion::Permanent), "{off:?}: Move to trash, and Windows deletes for good");
            // The reason said in the window (#432 d); not when deleting for good is chosen.
            assert_eq!(h.app.delete_restore.delete_confirm.as_ref().and_then(|c| c.off), Some(off));
            h.app.ask_delete_paths(vec![a.clone()], true, None);
            assert_eq!(h.app.delete_restore.delete_confirm.as_ref().map(|c| (c.how(), c.off)), Some((Deletion::Permanent, None)), "Shift + Del");
            h.app.delete_restore.delete_confirm = None;
            let loader = h.app.loader.as_ref().unwrap();
            assert_eq!(loader.deletion(&a, false, crate::settings::RemoteDelete::default(), Check::Keep), Deletion::TrashFolder, "Save's original");
        }
        test_bin(Some(Bin::On));
        h.app.ask_delete_paths(vec![a.clone()], false, None);
        assert_eq!(h.app.delete_restore.delete_confirm.as_ref().map(|c| c.how()), Some(Deletion::SystemTrash));
        h.app.delete_restore.delete_confirm = None;
        test_bin(None);
    }

    /// #432 (c), Piero 11/12: items on different disks, each deleted its own way: a.png on a
    /// disk with the Recycle Bin switched off for good (so the red confirmation), sub/c.png on a
    /// USB stick into its folder's `.EyeCanSee-trash`, not for good with the first.
    #[test]
    #[cfg(not(windows))]
    fn items_on_different_disks_each_their_way() {
        use crate::audit_family_1::{Harness, enter, folder, own_folder};
        if own_folder("recycle_bin::tests::items_on_different_disks_each_their_way") {
            return;
        }
        let dir = folder("bin-mixed", &["a.png", "b.png"]);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::copy(dir.join("b.png"), dir.join("sub/c.png")).unwrap();
        let mut h = Harness::new(&dir);
        h.until(|app| app.files().len() == 2, "the folder listed");
        h.app.settings.local_permanent = false;
        let (a, c) = (format!("{}a.png", h.app.dir), format!("{}sub/c.png", h.app.dir));
        test_bins(vec![(dir.join("sub"), Bin::Missing), (std::path::PathBuf::new(), Bin::Off(Off::Disk))]);
        h.app.ask_delete_paths(vec![a, c], false, None);
        h.frame(Vec::new());
        // For good: the window opens on Cancel (#311): Tab to Delete, then Enter.
        h.key(egui::Key::Tab);
        h.key(enter());
        h.until(|app| app.delete_restore.delete_confirm.is_none() && app.deleting.left == 0, "the deletion done");
        test_bin(None);
        assert!(!dir.join("a.png").exists(), "a.png not deleted");
        assert!(dir.join("sub").join(crate::source::TRASH_DIR).join("c.png").exists(), "c.png not in its folder's trash");
        // To the Recycle Bin and to a stick's folder: each said, no reason line.
        test_bins(vec![(dir.join("sub"), Bin::Missing), (std::path::PathBuf::new(), Bin::On)]);
        h.app.ask_delete_paths(vec![format!("{}b.png", h.app.dir), format!("{}sub/", h.app.dir)], false, None);
        let ask = h.app.delete_restore.delete_confirm.take().unwrap();
        test_bin(None);
        assert_eq!((ask.hows.as_slice(), ask.off), ([Deletion::SystemTrash, Deletion::TrashFolder].as_slice(), None));
        assert_eq!(crate::delete_plan::many_id(&ask.hows).0, "delete-confirm-many-mixed");
    }

    /// #432 (Piero, 11/12): where Save, the editor's Overwrite and the rotations send the
    /// original with the Recycle Bin turned off (as on a USB stick), the question names the
    /// hidden folder.
    #[test]
    fn originals_kept_say_the_hidden_folder() {
        for lang in ["en", "it"] {
            let i18n = crate::i18n::I18n::new(lang);
            for id in ["save-confirm-folder", "edit-overwrite-folder", "batch-originals-folder"] {
                let text = i18n.t_args(id, &[("name", "a.jpg")]);
                assert!(text.contains("(") && text.contains(".EyeCanSee-trash)"), "{lang} {id}: {text}");
            }
        }
    }

    /// What a volume said is kept, not read at each frame; read again after `FRESH`, or
    /// after `forget`.
    #[test]
    fn kept_until_forgotten() {
        let key = "recycle_bin::tests::kept_until_forgotten";
        let reads = std::cell::Cell::new(0);
        let read = |bin| {
            reads.set(reads.get() + 1);
            bin
        };
        let now = std::time::Instant::now();
        assert_eq!(kept(key, now, || read(Bin::On)), Bin::On);
        assert_eq!(kept(key, now + FRESH / 2, || read(Bin::Off(Off::Disk))), Bin::On, "read again");
        assert_eq!(reads.get(), 1);
        assert_eq!(kept(key, now + FRESH, || read(Bin::Off(Off::Disk))), Bin::Off(Off::Disk), "kept too long");
        assert_eq!(reads.get(), 2);
        forget();
        assert_eq!(kept(key, now + FRESH, || read(Bin::On)), Bin::On);
        assert_eq!(reads.get(), 3);
    }
}
