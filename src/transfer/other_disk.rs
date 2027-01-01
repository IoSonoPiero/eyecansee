//! What a move between two disks of Linux, and its Undo, do for folders beyond a copy (PERAND): a folder keeps its date,
//! and one closed to writing lets go of what was moved out of it. Nothing of this on a disk without permissions of its own
//! (FAT, NTFS, most shares), nor on Windows.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Whether `from` and `to`, both there, are on two disks that keep the permissions of each file (`crypt::own_rights`).
#[cfg(target_os = "linux")]
pub(crate) fn two(from: &Path, to: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let disk = |path: &Path| path.metadata().ok().filter(|_| crate::crypt::own_rights(path)).map(|m| m.dev());
    matches!((disk(from), disk(to)), (Some(a), Some(b)) if a != b)
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn two(_: &Path, _: &Path) -> bool {
    false
}

/// The date of the folder `from`, for `new`, made for it on another disk (`two`). Given once nothing more is written in it.
pub(crate) fn date(from: &Path, new: &Path) -> Option<SystemTime> {
    if two(from, new) { from.metadata().and_then(|m| m.modified()).ok() } else { None }
}

/// `date` given to the folder `new`: one the disk refuses is only said in the log.
pub(crate) fn give(new: &Path, date: Option<SystemTime>) {
    if let Some(Err(e)) = date.map(|date| crate::source::set_modified(new, date)) {
        log!("{new:?} keeps the date of its copy: {e}");
    }
}

/// Folders closed to writing by their owner, open while what was moved out of them goes: those that stay are closed again
/// at the end. Each with its permissions.
pub(crate) struct Opened(Vec<(PathBuf, std::fs::Permissions)>);

impl Opened {
    /// Those of `folders`, the deepest first. One that cannot be opened, as another user's, is as it was: what it holds
    /// stays, and is said.
    #[cfg(target_os = "linux")]
    pub(crate) fn new(folders: impl IntoIterator<Item = PathBuf>) -> Self {
        use std::os::unix::fs::PermissionsExt;
        let open = |dir: PathBuf| {
            let was = dir.symlink_metadata().ok().filter(|m| m.is_dir())?.permissions();
            let mode = was.mode() & 0o7777;
            (mode & 0o700 != 0o700 && std::fs::set_permissions(&dir, PermissionsExt::from_mode(mode | 0o700)).is_ok()).then_some((dir, was))
        };
        Opened(folders.into_iter().filter_map(open).collect())
    }

    #[cfg(not(target_os = "linux"))]
    pub(crate) fn new(_: impl IntoIterator<Item = PathBuf>) -> Self {
        Opened(Vec::new())
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        for (dir, was) in self.0.drain(..) {
            if dir.symlink_metadata().is_ok_and(|m| m.is_dir())
                && let Err(e) = std::fs::set_permissions(&dir, was)
            {
                log!("{dir:?}, which stays, not closed to writing again: {e}");
            }
        }
    }
}
