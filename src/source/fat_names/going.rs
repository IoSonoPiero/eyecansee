//! What is deleted for good from a FAT32 or exFAT that is pulled out (NOMROT, 29/12/2026): an item gives its clusters back
//! as it goes, and its name stays on the disk until the folder is written. Pulled out between the two, the disk had a name
//! on free clusters, which cannot be read and sets the disk read-only when it is deleted. So each item is held open as its
//! name is erased, and let go only once that is on the disk (`names_on_disk`): once for many, as each time writes the
//! whole disk.

use std::fs::File;
use std::io::{ErrorKind, Result};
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
pub(crate) struct Going(Mutex<Vec<(PathBuf, File)>>);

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
        held.push((dir.to_path_buf(), file));
        if held.len() >= MOST {
            off(std::mem::take(&mut *held));
        }
    }
}

impl Drop for Going {
    fn drop(&mut self) {
        off(std::mem::take(self.0.get_mut().unwrap_or_else(PoisonError::into_inner)));
    }
}

/// The names of the items `held` written off their disks, then the items let go.
fn off(held: Vec<(PathBuf, File)>) {
    let mut disks = Vec::new();
    for (dir, file) in held.iter().rev() {
        let disk = file.metadata().ok().map(|m| m.dev());
        if disks.contains(&disk) {
            continue;
        }
        disks.push(disk);
        // Its folder may have gone after it.
        let dir = dir.ancestors().find(|d| d.is_dir()).unwrap_or(dir);
        // They are deleted all the same, as far as can be told: the disk is out, or fails.
        if let Err(e) = names_on_disk(dir) {
            log!("{} items deleted, their names maybe still on the disk of {dir:?}: {e}", held.len());
        }
    }
}
