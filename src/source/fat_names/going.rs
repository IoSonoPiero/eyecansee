//! What is deleted for good from a FAT32 or exFAT that is pulled out (NOMROT, 29/12/2026): an item gives its clusters back
//! as it goes, and its name stays on the disk until the folder is written. Pulled out between the two, the disk had a name
//! on free clusters, which cannot be read and sets the disk read-only when it is deleted. So each item is held open as its
//! name is erased, and let go only once that is on the disk (`names_on_disk`): once for many, as each time writes the
//! whole disk.

use std::fs::File;
use std::io::{Error, ErrorKind, Result};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use super::{late, names_on_disk, parent};

/// The most items held at a time: each is a file open.
pub(super) const MOST: usize = 64;

tokio::task_local! {
    /// What the job of this task deletes (`together`).
    static GOING: Arc<Going>;
}

/// The items deleted whose names may still be on the disk, open, each with the folder it was in. Dropped, the names are
/// written off first.
#[derive(Default)]
pub(crate) struct Going(Mutex<Held>);

#[derive(Default)]
struct Held {
    items: Vec<(PathBuf, File)>,
    /// Why the names of some let go before were maybe not written off, for who asks (`Going::flush`).
    failed: Option<Error>,
}

/// `job`, the names of all it deletes for good written off the disk together: every `MOST` items, and at its end.
pub(crate) async fn together<T>(job: impl Future<Output = T>) -> T {
    let going = Arc::new(Going::default());
    // On the heap: a debug build keeps every future waited for on the stack.
    let r = GOING.scope(going.clone(), Box::pin(job)).await;
    let _ = tokio::task::spawn_blocking(move || drop(going)).await;
    r
}

/// Those of the job of this task; of any other, new ones, written off as they are dropped.
pub(crate) fn going() -> Arc<Going> {
    GOING.try_with(Arc::clone).unwrap_or_default()
}

/// A hold on the item `path`, which keeps its clusters: it need not be readable, and closing it waits for nothing.
pub(crate) fn held(path: &Path) -> Result<File> {
    File::options().read(true).custom_flags(libc::O_PATH | libc::O_NOFOLLOW).open(path)
}

impl Going {
    /// The item `path` deleted, a folder with all it holds if `whole`, else only when empty; one that is not there is no
    /// error. `None`: it is not on such a disk, and nothing was done.
    pub(crate) fn delete(&self, path: &Path, whole: bool) -> Option<Result<()>> {
        let dir = parent(path);
        (late(dir) && crate::trash::system::by_group(dir)).then(|| self.remove(path, whole))
    }

    fn remove(&self, path: &Path, whole: bool) -> Result<()> {
        let missing = |e: std::io::Error| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e) };
        let folder = match path.symlink_metadata() {
            Ok(meta) => meta.is_dir(),
            Err(e) => return missing(e),
        };
        if folder && whole {
            // Read to the end before anything of it goes.
            let inside = std::fs::read_dir(path)?.map(|item| Ok(item?.path())).collect::<Result<Vec<_>>>()?;
            inside.iter().try_for_each(|item| self.remove(item, true))?;
        }
        let file = held(path);
        if let Err(e) = if folder { std::fs::remove_dir(path) } else { std::fs::remove_file(path) } {
            return missing(e);
        }
        match file {
            Ok(file) => self.hold(parent(path), file),
            Err(e) => log!("{path:?} deleted without being held: {e}"),
        }
        Ok(())
    }

    fn hold(&self, dir: &Path, file: File) {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        held.items.push((dir.to_path_buf(), file));
        if held.items.len() >= MOST
            && let Err(e) = off(std::mem::take(&mut held.items))
        {
            held.failed = Some(e);
        }
    }

    /// The names of all deleted so far written off their disks. An error: some of them may still be there, also of those
    /// let go since the last time.
    pub(crate) fn flush(&self) -> Result<()> {
        let held = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        let r = off(held.items);
        held.failed.map_or(r, Err)
    }
}

impl Drop for Going {
    fn drop(&mut self) {
        let _ = off(std::mem::take(&mut self.0.get_mut().unwrap_or_else(PoisonError::into_inner).items));
    }
}

/// A folder of a disk that is pulled out, open from before its items are deleted (D458): the system says of them
/// "deleted" when it knows it, the disk has it only later, and once the disk is out only what was open before still
/// speaks of it.
pub(crate) struct Left {
    dir: PathBuf,
    folder: File,
}

impl Left {
    /// The folder `dir`, if its items are not surely deleted on its disk as soon as the system says so. Those that go
    /// to the trash of a FAT, or of a disk through FUSE, are (`trash::system::by_copy`, `on_disk`): `for_good`, those
    /// that do not. Nor is one that we may not read, which is not waited for.
    pub(crate) fn of(dir: &Path, for_good: bool) -> Option<Self> {
        if !(crate::devices::on_external(dir) || crate::stick::on_stick(dir)) || !for_good && late(dir) {
            return None;
        }
        let folder = File::open(dir).inspect_err(|e| log!("{dir:?} not opened, its deletions told at once: {e}")).ok()?;
        Some(Self { dir: dir.to_path_buf(), folder })
    }

    /// What was deleted in it is so on its disk too.
    pub(crate) fn off(&self) -> Result<()> {
        #[cfg(test)]
        super::steps::note("left", &self.dir)?;
        // A folder the tests say is on such a disk is on the disk of the tests: not all of that one.
        #[cfg(test)]
        let all = crate::crypt::pretend::said(&self.dir).is_none();
        #[cfg(not(test))]
        let all = true;
        if all {
            whole_disk(&self.folder)?;
        }
        self.folder.sync_all().or_else(super::cannot).inspect_err(|e| log!("{:?}: what was deleted is maybe still on its disk: {e}", self.dir))
    }
}

/// All that the disk of the open `folder` waits for written to it; one that cannot do it when asked is no error.
pub(super) fn whole_disk(folder: &File) -> Result<()> {
    // SAFETY: a folder open for the call.
    if unsafe { libc::syncfs(std::os::fd::AsRawFd::as_raw_fd(folder)) } == 0 { Ok(()) } else { super::cannot(Error::last_os_error()) }
}

/// The names of the items `held` written off their disks, then the items let go. An error: the disk is out, or fails,
/// and some of the names may still be on it.
fn off(held: Vec<(PathBuf, File)>) -> Result<()> {
    let (mut disks, mut r) = (Vec::new(), Ok(()));
    for (dir, file) in held.iter().rev() {
        let disk = file.metadata().ok().map(|m| m.dev());
        if disks.contains(&disk) {
            continue;
        }
        disks.push(disk);
        // Its folder may have gone after it.
        let dir = dir.ancestors().find(|d| d.is_dir()).unwrap_or(dir);
        // The mount gone with its disk, the folder above is on another one, which would say that all is well.
        let there = dir.metadata().ok().map(|m| m.dev()) == disk;
        if let Err(e) = if there { names_on_disk(dir) } else { Err(Error::from_raw_os_error(libc::ENODEV)) } {
            log!("{} items deleted, their names maybe still on the disk of {dir:?}: {e}", held.len());
            r = Err(e);
        }
    }
    r
}
