//! The images on this computer a window is saving over themselves, told to the other windows
//! (#130: each window is a process of its own, and `trash::SAVING` holds only this one's saves):
//! for each, a lock file in the cache folder, held shared while the save runs. `Store::recover` in
//! another window leaves the hidden files of such an image alone, as it does for its own saves:
//! it deleted the new file being written, or gave the original put aside its name back, and the
//! save failed (audit 8/12 F.1). A window closed by force lets go of its locks, and what its save
//! left is tidied up at the next listing, as before. The lock files stay when a save is done:
//! removed, a window starting to save the same image in that moment locked a file of no name, and
//! its save was not told (audit 8/12 R2.2). They are emptied at the start of a window alone (`tidy`).

use std::path::{Path, PathBuf};

use crate::proc_lock::Held;
use crate::source::{Store, SAVING};

/// Images being saved (`SAVING`), and the locks held for those on this computer; both let go
/// when dropped.
pub(crate) struct Saving {
    paths: Vec<String>,
    locks: Vec<Held>,
}

/// `paths` of `op` being saved over, until the returned value is dropped.
pub(crate) fn saving(op: &Store, paths: Vec<String>) -> Saving {
    SAVING.lock().unwrap().extend(paths.iter().cloned());
    let locks = paths.iter().filter_map(|p| op.local_file(p)).filter_map(|f| take(&f)).collect();
    Saving { paths, locks }
}

impl Drop for Saving {
    fn drop(&mut self) {
        let mut s = SAVING.lock().unwrap();
        for p in &self.paths {
            s.remove(p);
        }
        drop(s);
        // Let go (`Held`); the files stay for the next save of the same image, in any window.
        self.locks.clear();
    }
}

/// At the start of a window alone (`temp_file::remove_old_copies`): the lock files of the saves
/// made so far. The folder stays: a window starting meanwhile would make it again.
pub(crate) fn tidy() {
    if let Some(dir) = crate::thumbcache::cache_dir() {
        tidy_in(&dir.join("saving"));
    }
}

fn tidy_in(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let _ = std::fs::remove_file(entry.path());
    }
}

/// Whether a window is saving `file`, an image of this computer (`saving`, this window's too).
pub(crate) fn being_saved(file: &Path) -> bool {
    lock_path(file).is_some_and(|p| crate::proc_lock::held(&p))
}

/// Tests: whether a save of `file` took its lock (its lock file made; they stay, R2.2).
#[cfg(test)]
pub(crate) fn taken_once(file: &Path) -> bool {
    lock_path(file).is_some_and(|p| p.exists())
}

/// The lock of `file`, held shared (two windows may save the same image).
fn take(file: &Path) -> Option<Held> {
    let path = lock_path(file)?;
    std::fs::create_dir_all(path.parent()?).ok()?;
    crate::proc_lock::hold_shared(&path)
}

/// `saving/<digest of the path>` in the cache folder, the same for every window.
fn lock_path(file: &Path) -> Option<PathBuf> {
    let digest = ring::digest::digest(&ring::digest::SHA256, file.to_string_lossy().as_bytes());
    let name: String = digest.as_ref()[..16].iter().map(|b| format!("{b:02x}")).collect();
    Some(crate::thumbcache::cache_dir()?.join("saving").join(name))
}

#[cfg(test)]
mod tests {
    use opendal::{services, Operator};

    use super::*;

    /// Audit 8/12 F.1: another window saving `a.jpg` (its new file being written) and `b.jpg` (its
    /// original put aside, the new file about to take its name), with nothing of them in this
    /// window's `SAVING`: a listing here leaves their hidden files alone. Once that window is done
    /// (or closed by force), what it left is tidied up as before.
    #[test]
    fn audit_8_12_f1_a_save_in_another_window_left_alone() {
        let root = std::env::temp_dir().join(format!("eyecansee-f1-other-window-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("f1-other-window");
        std::fs::create_dir_all(&dir).unwrap();
        let w = |n: &str, b: &[u8]| std::fs::write(dir.join(n), b).unwrap();
        w("a.jpg", b"a");
        w(".a.jpg.eyecansee-new", b"writing");
        w(".b.jpg.eyecansee-old", b"b");
        w(".b.jpg.eyecansee-new", b"b turned");
        let op = Store::Dal(Operator::new(services::Fs::default().root(&root.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let names = || {
            let mut n: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            n.sort();
            n
        };
        // The other window: its locks, not this window's `SAVING`.
        let other: Vec<_> = ["a.jpg", "b.jpg"].iter().map(|n| take(&op.local_file(&format!("f1-other-window/{n}")).unwrap()).unwrap()).collect();
        rt.block_on(op.list("f1-other-window/")).unwrap();
        assert_eq!(names(), [".a.jpg.eyecansee-new", ".b.jpg.eyecansee-new", ".b.jpg.eyecansee-old", "a.jpg"], "touched while the other window saves");
        // Copies of its lock files still open, as a process it has just started has them (R2.1).
        let copies: Vec<_> = other.iter().map(|f| f.try_clone().unwrap()).collect();
        drop(other);
        rt.block_on(op.list("f1-other-window/")).unwrap();
        assert_eq!(names(), ["a.jpg", "b.jpg"], "tidied up once it is done");
        drop(copies);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Audit 8/12 R2.2: a window starts saving an image (its lock file opened, not yet locked) just
    /// as another one saving the same image is done. The lock file stays, and the save that starts
    /// is told to the other windows; removed, it was locked under no name, and a listing in any
    /// window took its hidden files for leftovers.
    #[test]
    fn audit_8_12_r2_2_a_save_starting_as_another_ends_is_told() {
        let root = std::env::temp_dir().join(format!("eyecansee-r2-2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("r2-2")).unwrap();
        std::fs::write(root.join("r2-2/a.jpg"), b"a").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&root.to_string_lossy())).unwrap());
        let file = op.local_file("r2-2/a.jpg").unwrap();
        let first = saving(&op, vec!["r2-2/a.jpg".into()]);
        // The second window, halfway through `take`.
        let path = lock_path(&file).unwrap();
        let second = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).unwrap();
        drop(first);
        second.lock_shared().unwrap();
        let told = being_saved(&file);
        second.unlock().unwrap();
        drop(second);
        let after = being_saved(&file);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(told, "the second save not told to the other windows");
        assert!(!after, "still told once done");
    }

    /// Audit 8/12 R2.2: at the start of a window alone the lock files of the saves go, the folder
    /// stays.
    #[test]
    fn audit_8_12_r2_2_lock_files_emptied() {
        let dir = std::env::temp_dir().join(format!("eyecansee-r2-2-tidy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("0123"), b"").unwrap();
        std::fs::write(dir.join("4567"), b"").unwrap();
        tidy_in(&dir);
        let left = std::fs::read_dir(&dir).unwrap().count();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(left, 0);
    }
}
