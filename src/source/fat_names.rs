//! The names a rename of ours gives on a FAT or exFAT disk, and what is under them (D460, 28/12/2026).
//! An external disk whose file system is not known (through FUSE) is taken for one of them.
//! The FAT of Linux writes the new name with a size of 0 and no place on the disk, and the true ones
//! only when it writes the item itself: more than 35 seconds later, measured on a FAT32 image. A
//! stick pulled out meanwhile had an empty file under the new name, and nothing under the old one.
//! Neither the item written before the rename nor its folder written after it helps: the item written
//! after it does. A folder has the same: without its place on the disk, all it holds is lost.
//!
//! So each rename (`local::rename_free`, `local::rename_patient` and those made with them) ends here:
//! the item, then the folder it is in, then the one it left. Before "done" is said, and before an
//! original goes. On Linux, on those disks alone: on any other one call of the system (`crypt::late_names`).
//! What Windows does there was not looked at: it stays as it was.

use std::path::Path;

/// `from`, just renamed `to` by us, written to the disk under its new name, with the two folders of a
/// move. `alone`: with its folder too when it stays in it; otherwise the caller writes that one, once for all
/// the files that came into it (`transfer::synced`). An error: `to` has the name, but the disk may
/// not have what is in it.
#[cfg(target_os = "linux")]
pub(crate) fn on_disk(from: &Path, to: &Path, alone: bool) -> std::io::Result<()> {
    let (old, new) = (parent(from), parent(to));
    if !late(new) {
        return Ok(());
    }
    #[cfg(test)]
    let _ = steps::note("renamed", to);
    let written = || {
        item(to)?;
        if alone || old != new {
            super::folder_on_disk(new)?;
        }
        if old != new {
            // Gone meanwhile with nothing left in it: what was in it is on the disk already.
            super::folder_on_disk(old).map(drop).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })?;
        }
        Ok(())
    };
    written().inspect_err(|e| log!("rename {from:?} to {to:?}: made, not written to the disk: {e}"))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn on_disk(_: &Path, _: &Path, _: bool) -> std::io::Result<()> {
    Ok(())
}

/// The file or folder `path` of a FAT disk written to it. One that can be neither read nor written by
/// us is left to the system, as before.
#[cfg(target_os = "linux")]
fn item(path: &Path) -> std::io::Result<()> {
    use std::io::ErrorKind::PermissionDenied;
    // Nothing is in a link or a pipe, which would be followed or waited on (NTFS through FUSE has them).
    let kind = path.symlink_metadata()?.file_type();
    if !kind.is_file() && !kind.is_dir() {
        return Ok(());
    }
    let open = std::fs::File::open(path).or_else(|e| if e.kind() == PermissionDenied { std::fs::File::options().write(true).open(path) } else { Err(e) });
    match open {
        Err(e) if e.kind() == PermissionDenied => {
            log!("{path:?} not opened, so not written to the disk: {e}");
            Ok(())
        }
        open => written(&open?, path),
    }
}

/// The file or folder open as `file`, now `path`, written to its disk; one that cannot do it when asked is
/// no error, as for `folder_on_disk`.
#[cfg(target_os = "linux")]
pub(crate) fn written(file: &std::fs::File, path: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    steps::note("item", path)?;
    #[cfg(not(test))]
    let _ = path;
    file.sync_all().or_else(|e| if matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOTSUP | libc::ENOSYS)) { Ok(()) } else { Err(e) })
}

/// Every folder of the item `top`, just copied, and the one that holds it, written to a FAT disk:
/// before what it was copied from goes. Its files are already, each as it was made.
pub(crate) fn tree_on_disk(top: &Path) -> std::io::Result<()> {
    if !late(parent(top)) {
        return Ok(());
    }
    let mut folders = vec![top.to_path_buf()];
    while let Some(dir) = folders.pop() {
        if dir.symlink_metadata()?.is_dir() {
            for below in std::fs::read_dir(&dir)? {
                folders.push(below?.path());
            }
            super::folder_on_disk(&dir)?;
        }
    }
    super::folder_on_disk(parent(top)).map(drop)
}

/// `std::fs::create_dir_all`, the names of the folders it makes written to a FAT disk: something is
/// about to be moved into `dir`, and to leave the place it has.
pub(crate) fn create_dirs(dir: &Path) -> std::io::Result<()> {
    let new: Vec<&Path> = dir.ancestors().take_while(|d| !d.as_os_str().is_empty() && d.symlink_metadata().is_err()).collect();
    std::fs::create_dir_all(dir)?;
    if !new.is_empty() && late(dir) {
        new.iter().rev().try_for_each(|made| super::folder_on_disk(parent(made)).map(drop))?;
    }
    Ok(())
}

/// `crypt::late_names`; "FAT" in this file is any disk it says so of.
fn late(dir: &Path) -> bool {
    #[cfg(target_os = "linux")]
    return crate::crypt::late_names(dir);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = dir;
        false
    }
}

fn parent(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

/// What the tests see written to the disk, in order.
#[cfg(all(test, target_os = "linux"))]
pub(crate) mod steps {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    static WATCHED: Mutex<Vec<(PathBuf, Vec<String>)>> = Mutex::new(Vec::new());
    static REFUSED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

    /// What happens below `dir`, a real path, is noted from now on.
    pub(crate) fn watch(dir: &Path) {
        WATCHED.lock().unwrap().push((dir.to_path_buf(), Vec::new()));
    }

    /// Each item below `dir` is refused from now on, once renamed: EIO, as on a stick pulled out.
    pub(crate) fn refuse(dir: &Path) {
        REFUSED.lock().unwrap().push(dir.to_path_buf());
    }

    pub(crate) fn note(what: &str, path: &Path) -> std::io::Result<()> {
        if let Some((dir, steps)) = WATCHED.lock().unwrap().iter_mut().find(|(dir, _)| path.starts_with(dir)) {
            steps.push(format!("{what} {}", path.strip_prefix(dir).unwrap().display()));
        }
        match what == "item" && REFUSED.lock().unwrap().iter().any(|dir| path.starts_with(dir)) {
            true => Err(std::io::Error::from_raw_os_error(libc::EIO)),
            false => Ok(()),
        }
    }

    /// The steps below `dir` since the last time, a hidden name told as "(hidden)".
    pub(crate) fn taken(dir: &Path) -> Vec<String> {
        let steps = WATCHED.lock().unwrap().iter_mut().find(|(d, _)| d == dir).map(|(_, steps)| std::mem::take(steps)).unwrap_or_default();
        steps.into_iter().map(|s| match s.rsplit_once('/') {
            Some((dir, own)) if own.starts_with('.') && own.contains(".eyecansee-") => format!("{dir}/(hidden)"),
            _ => s,
        }).collect()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod live;
#[cfg(all(test, target_os = "linux"))]
mod tests;
