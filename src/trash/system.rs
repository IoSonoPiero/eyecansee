//! An item of this computer sent to the system trash (the `trash` crate), and on a FAT disk of Linux
//! what goes there written to the disk before it is said deleted (D460, `source::fat_names`): the crate
//! only renames it, and a stick pulled out within half a minute had an empty file in its trash.

use std::path::Path;

/// `item` sent to the system trash. An error can also be of an item that is there, not known to be
/// written to its disk.
pub(crate) fn delete(item: &Path) -> Result<(), ::trash::Error> {
    #[cfg(target_os = "linux")]
    return linux::delete(item);
    #[cfg(not(target_os = "linux"))]
    ::trash::delete(item)
}

#[cfg(target_os = "linux")]
mod linux {
    use std::fs::File;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::{Path, PathBuf};

    use crate::source::{fat_names, folder_on_disk};

    pub(super) fn delete(item: &Path) -> Result<(), ::trash::Error> {
        let dir = item.parent().unwrap_or(item);
        // Opened before it goes: wherever it is after, this is the item. One that cannot be read goes as
        // it always did; a link is not followed, a pipe not waited on.
        let open = || File::options().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(item).inspect_err(|e| log!("{item:?} not opened, so not written to the disk: {e}"));
        let late = if crate::crypt::late_names(dir) { open().ok().map(|file| (file, bins(item).into_iter().filter(|bin| !whole(bin)).collect::<Vec<_>>())) } else { None };
        ::trash::delete(item)?;
        #[cfg(test)]
        let _ = fat_names::steps::note("trashed", item);
        let Some((file, new)) = late else { return Ok(()) };
        written(&file, item, dir, &new).map_err(|source| {
            log!("{item:?} in the trash, not written to the disk: {source}");
            ::trash::Error::FileSystem { path: item.into(), source }
        })
    }

    /// `file`, which was `item` of the folder `dir`, written to the disk where it is now, with what the
    /// trash needs to show it: its note and their folders, those of a trash just made (`new`) too.
    fn written(file: &File, item: &Path, dir: &Path, new: &[PathBuf]) -> std::io::Result<()> {
        // Gone from there: the trash is on another disk, and it was copied.
        let now = std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok().filter(|p| p.symlink_metadata().is_ok());
        fat_names::written(file, now.as_deref().unwrap_or(item))?;
        let bin = now.as_deref().and_then(|p| Some((p.file_name()?, p.parent()?.parent()?)));
        if let Some((own, bin)) = bin {
            let mut note = own.to_os_string();
            note.push(".trashinfo");
            let note = bin.join("info").join(note);
            fat_names::written(&File::open(&note)?, &note)?;
            folder_on_disk(&bin.join("files"))?;
            folder_on_disk(&bin.join("info"))?;
            if new.iter().any(|n| n == bin) {
                folder_on_disk(bin)?;
                folder_on_disk(bin.parent().unwrap_or(bin))?;
            }
        }
        folder_on_disk(dir).map(drop)
    }

    /// The trashes the crate may send `item` to, there or not, as real paths: the user's, and the two
    /// of the top folder of its disk.
    fn bins(item: &Path) -> Vec<PathBuf> {
        let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = var("XDG_DATA_HOME").or_else(|| Some(var("HOME")?.join(".local/share")));
        let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        let mut bins: Vec<PathBuf> = home.iter().map(|h| real(h).join("Trash")).collect();
        let dir = real(item.parent().unwrap_or(item));
        if let Some(top) = crate::devices::mount_of(&dir.to_string_lossy()).map(PathBuf::from) {
            // SAFETY: a number of this process, always given.
            let uid = unsafe { libc::getuid() };
            bins.extend([top.join(".Trash").join(uid.to_string()), top.join(format!(".Trash-{uid}"))]);
        }
        bins
    }

    /// Whether the trash `bin` is there with its two folders.
    fn whole(bin: &Path) -> bool {
        bin.join("files").is_dir() && bin.join("info").is_dir()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
