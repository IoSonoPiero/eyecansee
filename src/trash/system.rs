//! An item of this computer sent to the system trash (the `trash` crate), and on a FAT disk of Linux
//! what goes there written to the disk before it is said deleted (D460, `source::fat_names`): the crate
//! only renames it, and a stick pulled out within half a minute had an empty file in its trash.
//! There, when the trash is on the same disk, the item is moved by `fat` and not by the crate, whose rename
//! goes over an empty file: for a moment the disk had the item under no name (28/12/2026).
//! And what a refused deletion leaves in the trash taken away (CESVUO): the crate takes the name there with
//! an empty file, which stays when the item cannot be moved over it.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

tokio::task_local! {
    /// Cancel of the deletion this task does.
    static STOP: Arc<AtomicBool>;
}

/// The detail of the error of an item left in its place by Cancel (`fault::cancelled`).
pub(crate) const STOPPED: &str = "EyeCanSee: stopped by Cancel";

/// The error of a trash of a disk that is a link (`fat::real_bin`), as `fault::recognise` knows it.
pub(crate) const BIN_IS_LINK: &str = "EyeCanSee: the trash is a link";

/// `job`, a deletion, with `stop` its Cancel (D463): the file being copied (`copied`) stops too, and stays in its place.
pub(crate) async fn stopped_by<T>(stop: Arc<AtomicBool>, job: impl Future<Output = T>) -> T {
    STOP.scope(stop, job).await
}

/// The Cancel of the deletion this task does; of any other work, one never pressed.
pub(crate) fn stop() -> Arc<AtomicBool> {
    STOP.try_with(Arc::clone).unwrap_or_default()
}

/// Whether a file of the folder `dir` sent to the trash is copied there, which takes a while (`copied`): on a FAT or
/// exFAT disk that is pulled out.
pub(crate) fn by_copy(dir: &Path) -> bool {
    #[cfg(target_os = "linux")]
    return fat::pulled_out(dir) && crate::crypt::late_names(dir);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = dir;
        false
    }
}

/// `item` sent to the system trash. An error can also be of an item that is there, not known to be
/// written to its disk.
pub(crate) fn delete(item: &Path) -> Result<(), ::trash::Error> {
    delete_until(item, &AtomicBool::new(false))
}

/// `delete`, given up if `stop` comes while `item` is copied.
pub(crate) fn delete_until(item: &Path, stop: &AtomicBool) -> Result<(), ::trash::Error> {
    #[cfg(target_os = "linux")]
    return crate::mounts::once(|| linux::delete(item, stop));
    #[cfg(not(target_os = "linux"))]
    {
        let _ = stop;
        ::trash::delete(item)
    }
}

/// `items`, files of a folder that is `by_group`, sent to its trash together (`together`). `None`: that one is to be sent
/// by itself, it is as it was.
pub(crate) fn delete_together(items: &[std::path::PathBuf]) -> Vec<Option<Result<(), ::trash::Error>>> {
    #[cfg(target_os = "linux")]
    return items.iter().zip(together::send(items)).map(|(item, sent)| Some(sent?.map_err(|e| linux::not_sent(item, e)))).collect();
    #[cfg(not(target_os = "linux"))]
    items.iter().map(|_| None).collect()
}

/// Whether the files of the folder `dir` can go to the trash many at a time: those copied there, on a disk all written
/// by one call.
pub(crate) fn by_group(dir: &Path) -> bool {
    #[cfg(target_os = "linux")]
    return by_copy(dir) && crate::crypt::written_whole(dir);
    #[cfg(not(target_os = "linux"))]
    by_copy(dir)
}

#[cfg(target_os = "linux")]
mod copied;
#[cfg(target_os = "linux")]
mod fat;
#[cfg(target_os = "linux")]
pub(super) mod left;
#[cfg(target_os = "linux")]
mod together;

#[cfg(target_os = "linux")]
mod linux {
    use std::ffi::{OsStr, OsString};
    use std::fs::{File, Metadata};
    use std::io::ErrorKind::NotFound;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    use std::path::{Path, PathBuf};

    use crate::source::{fat_names, folder_on_disk};

    pub(super) fn delete(item: &Path, stop: &std::sync::atomic::AtomicBool) -> Result<(), ::trash::Error> {
        let dir = item.parent().unwrap_or(item);
        super::fat::bin_refused(item).map_err(|e| not_sent(item, e))?;
        let late = if crate::crypt::late_names(dir) { opened(item).map(|file| (file, bins(item).into_iter().filter(|bin| !whole(bin)).collect::<Vec<_>>())) } else { None };
        if let Some((file, _)) = &late
            && let Some(sent) = super::fat::send(item, file, stop)
        {
            return sent.map_err(|e| not_sent(item, e));
        }
        let seats = Seats::before(item);
        ::trash::delete(item).inspect_err(|_| seats.iter().for_each(Seats::clear))?;
        #[cfg(test)]
        let _ = fat_names::steps::note("trashed", item);
        let Some((file, new)) = late else { return Ok(()) };
        written(&file, item, dir, &new).map_err(|source| {
            log!("{item:?} in the trash, not written to the disk: {source}");
            ::trash::Error::FileSystem { path: item.into(), source }
        })
    }

    /// `item` opened before it goes: wherever it is after, this is the item. One that cannot be read goes as
    /// it always did; a link is not followed, a pipe not waited on.
    pub(super) fn opened(item: &Path) -> Option<File> {
        File::options().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(item).inspect_err(|e| log!("{item:?} not opened, so not written to the disk: {e}")).ok()
    }

    pub(super) fn not_sent(item: &Path, source: std::io::Error) -> ::trash::Error {
        log!("{item:?} not sent to the trash of its disk: {source}");
        ::trash::Error::FileSystem { path: item.into(), source }
    }

    /// `file`, which was `item` of the folder `dir`, written to the disk where it is now, with what the
    /// trash needs to show it: its note and their folders, those of a trash just made (`new`) too.
    pub(super) fn written(file: &File, item: &Path, dir: &Path, new: &[PathBuf]) -> std::io::Result<()> {
        // Gone from there: the trash is on another disk, and it was copied.
        let now = std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok().filter(|p| p.symlink_metadata().is_ok());
        fat_names::written(file, now.as_deref().unwrap_or(item))?;
        let bin = now.as_deref().and_then(|p| Some((p.file_name()?, p.parent()?.parent()?)));
        if let Some((own, bin)) = bin {
            let note = note(bin, own);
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

    /// The names that the crate may take for a file in the trashes, all free before it does.
    pub(super) struct Seats {
        /// The file or folder, and how it was.
        file: PathBuf,
        was: Metadata,
        /// Each trash, and the first name free there.
        free: Vec<(PathBuf, OsString)>,
    }

    impl Seats {
        pub(super) fn before(item: &Path) -> Option<Self> {
            let was = item.symlink_metadata().ok()?;
            let own = item.file_name()?;
            // The names in the order of the crate. One that cannot be asked of: that trash is left alone.
            let free = |bin: PathBuf| {
                for n in 1.. {
                    let mut name = own.to_os_string();
                    if n > 1 {
                        name.push(format!(".{n}"));
                    }
                    let there = |p: PathBuf| match p.symlink_metadata() {
                        Ok(_) => Some(true),
                        Err(e) => (e.kind() == NotFound).then_some(false),
                    };
                    if !there(note(&bin, &name))? && !there(bin.join("files").join(&name))? {
                        return Some((bin, name));
                    }
                }
                None
            };
            Some(Seats { file: item.into(), was, free: bins(item).into_iter().filter_map(free).collect() })
        }

        /// After an error: the empty file under each of those names goes, if the item is still in its
        /// place. And what the crate copied to the trash of the home folder, on another disk, whose note it took back: it goes
        /// if all of it is still in its place, otherwise it gets its note again, and the trash shows it. The name is held meanwhile as the trash asks, by a new note: one that is there is of
        /// another program, or of what the crate could not take back, and then nothing is touched.
        pub(super) fn clear(&self) {
            let same = |m: Metadata| (m.dev(), m.ino(), m.len(), m.mtime(), m.mtime_nsec()) == (self.was.dev(), self.was.ino(), self.was.len(), self.was.mtime(), self.was.mtime_nsec());
            for (bin, name) in &self.free {
                let (held, note) = (bin.join("files").join(name), note(bin, name));
                let ours = || !self.was.is_dir() && held.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() == 0) && self.file.symlink_metadata().is_ok_and(same);
                let copied = bin.file_name() == Some(OsStr::new("Trash")) && held.symlink_metadata().is_ok_and(|m| self.elsewhere(&m));
                if !ours() && !copied {
                    continue;
                }
                let Ok(mut paper) = File::options().write(true).create_new(true).open(&note) else { continue };
                let gone = if ours() {
                    std::fs::remove_file(&held)
                } else if !copied {
                    Ok(())
                } else if !within(&held, &self.file) {
                    let told = std::io::Write::write_all(&mut paper, super::fat::text(&self.place()).as_bytes());
                    log!("{:?} not deleted, and not whole in its place: {held:?} has its note again: {told:?}", self.file);
                    if told.is_ok() {
                        continue;
                    }
                    told
                } else if held.is_dir() {
                    std::fs::remove_dir_all(&held)
                } else {
                    std::fs::remove_file(&held)
                };
                log!("{:?} not deleted, what was left of it in the trash {held:?} removed: {gone:?}", self.file);
                let _ = std::fs::remove_file(&note);
            }
        }

        /// Whether what is `held` in a trash is on another disk than the item.
        fn elsewhere(&self, held: &Metadata) -> bool {
            #[cfg(test)]
            if crate::replaced::OTHER_DISK.load(std::sync::atomic::Ordering::Relaxed) {
                return true;
            }
            held.dev() != self.was.dev()
        }

        /// The item as the note of the trash of the home folder says it.
        fn place(&self) -> PathBuf {
            let real = self.file.parent().and_then(|dir| Some(dir.canonicalize().ok()?.join(self.file.file_name()?)));
            real.unwrap_or_else(|| self.file.clone())
        }
    }

    /// Whether all that is in `copy` is in `item` too: each file the beginning of the one there, no link followed.
    fn within(copy: &Path, item: &Path) -> bool {
        let (Ok(a), Ok(b)) = (copy.symlink_metadata(), item.symlink_metadata()) else { return false };
        if a.is_dir() {
            let each = |e: std::io::Result<std::fs::DirEntry>| e.is_ok_and(|e| within(&e.path(), &item.join(e.file_name())));
            return b.is_dir() && std::fs::read_dir(copy).is_ok_and(|mut all| all.all(each));
        }
        if a.is_symlink() {
            return matches!((copy.read_link(), item.read_link()), (Ok(a), Ok(b)) if a == b);
        }
        a.is_file() && b.is_file() && crate::replace::begins(copy, item).unwrap_or(false)
    }

    /// The note of `name` in the trash `bin`.
    pub(super) fn note(bin: &Path, name: &OsStr) -> PathBuf {
        let mut own = name.to_os_string();
        own.push(".trashinfo");
        bin.join("info").join(own)
    }

    /// The trashes the crate may send `item` to, there or not, as real paths: the user's, and the two
    /// of the top folder of its disk.
    pub(super) fn bins(item: &Path) -> Vec<PathBuf> {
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
    pub(super) fn whole(bin: &Path) -> bool {
        bin.join("files").is_dir() && bin.join("info").is_dir()
    }
}

#[cfg(all(test, target_os = "linux"))]
pub(crate) use copied::MOST_HERE;
#[cfg(all(test, target_os = "linux"))]
mod copied_tests;
#[cfg(all(test, target_os = "linux"))]
mod left_tests;
#[cfg(all(test, target_os = "linux"))]
mod live;
#[cfg(all(test, target_os = "linux"))]
mod tests;
#[cfg(all(test, target_os = "linux"))]
mod together_tests;
