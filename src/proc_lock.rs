//! A lock between processes (#130: each window is a process of its own): a file held locked by
//! one window at a time, the others waiting for it.

use std::fs::File;
use std::path::Path;

/// A lock held, let go when dropped. Let go by unlocking, not only by closing the file (audit 8/12
/// R2.1): a process this one starts (a video engine, FFmpeg) has a copy of the file until it runs
/// its program, and on Linux the lock goes with the file (flock), so closing it let the lock go
/// only a moment later, when the copy was closed too.
pub(crate) struct Held(File);

impl std::ops::Deref for Held {
    type Target = File;

    fn deref(&self) -> &File {
        &self.0
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// `path` made if missing and locked, for this process alone, until the returned lock is dropped;
/// waits while another window holds it. `None` when it cannot be made: the caller goes on without
/// it, as before #130.
pub(crate) fn hold(path: &Path) -> Option<Held> {
    #[cfg(test)]
    return hold_noting(path, || WAITED.lock().unwrap().push(path.to_path_buf()));
    #[cfg(not(test))]
    {
        let file = open(path)?;
        file.lock().ok()?;
        Some(Held(file))
    }
}

/// Tests: the locks `hold` found held, and waited for.
#[cfg(test)]
static WAITED: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Tests: whether `hold` waited, or is waiting, for `path` (its last names are enough) since last
/// asked.
#[cfg(test)]
pub(crate) fn waited_for(path: &Path) -> bool {
    let mut waited = WAITED.lock().unwrap();
    let before = waited.len();
    waited.retain(|p| !p.ends_with(path));
    waited.len() < before
}

/// As `hold`, calling `waiting` first when another window holds it.
pub(crate) fn hold_noting(path: &Path, waiting: impl FnOnce()) -> Option<Held> {
    let file = open(path)?;
    match file.try_lock() {
        Ok(()) => return Some(Held(file)),
        Err(std::fs::TryLockError::WouldBlock) => waiting(),
        Err(std::fs::TryLockError::Error(_)) => return None,
    }
    file.lock().ok()?;
    Some(Held(file))
}

/// As `hold`, without waiting: `None` also while another window holds it.
pub(crate) fn hold_now(path: &Path) -> Option<Held> {
    hold_alone(path).ok().flatten()
}

/// As `hold_now`, telling the two apart: an error while another holder has it, `None` when it cannot
/// be made.
pub(crate) fn hold_alone(path: &Path) -> Result<Option<Held>, ()> {
    open(path).map_or(Ok(None), take)
}

/// `hold_alone` of a file open already, to be read or written by who holds it: on Windows nobody else can,
/// not even this process with the file open again.
pub(crate) fn take(file: File) -> Result<Option<Held>, ()> {
    match file.try_lock() {
        Ok(()) => Ok(Some(Held(file))),
        Err(std::fs::TryLockError::WouldBlock) => Err(()),
        Err(std::fs::TryLockError::Error(_)) => Ok(None),
    }
}

/// As `hold`, shared with any other holder that takes it shared too; waits only while one holds
/// it for itself alone (`held`, a moment).
pub(crate) fn hold_shared(path: &Path) -> Option<Held> {
    let file = open(path)?;
    file.lock_shared().ok()?;
    Some(Held(file))
}

fn open(path: &Path) -> Option<File> {
    std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path).ok()
}

/// Whether a window (this one too) holds `path` now. A file that is not there, or that cannot be
/// opened, is held by nobody. Taken to tell, it is let go at once (`Held`).
pub(crate) fn held(path: &Path) -> bool {
    let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) else { return false };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(e) => matches!(e, std::fs::TryLockError::WouldBlock),
    }
}

#[cfg(test)]
mod tests {
    /// While one window holds the lock another cannot take it; once dropped, it can, also while a
    /// copy of its file is still open somewhere (audit 8/12 R2.1): a process another thread starts
    /// has one until it runs its program, and with it the lock (flock), as `a9a2d1cc` saw.
    #[test]
    fn one_holder_at_a_time() {
        let path = std::env::temp_dir().join(format!("eyecansee-proc-lock-{}", std::process::id()));
        let held = super::hold(&path).expect("the lock");
        let copy = held.try_clone().unwrap();
        let other = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        assert!(matches!(other.try_lock(), Err(std::fs::TryLockError::WouldBlock)), "taken while held");
        assert!(super::hold_now(&path).is_none(), "not waited for");
        drop(held);
        assert!(other.try_lock().is_ok(), "free once dropped");
        drop((other, copy));
        let _ = std::fs::remove_file(&path);
    }

    /// Shared holders all hold it at once; `held` tells while any does, and not once all let go.
    #[test]
    fn shared_holders_and_held() {
        let path = std::env::temp_dir().join(format!("eyecansee-proc-lock-shared-{}", std::process::id()));
        assert!(!super::held(&path), "no file, nobody");
        let (one, two) = (super::hold_shared(&path).unwrap(), super::hold_shared(&path).unwrap());
        assert!(super::held(&path));
        let copy = two.try_clone().unwrap();
        drop(one);
        assert!(super::held(&path), "the other still holds it");
        drop(two);
        // A copy of the file still open (a process just started has one) does not keep the lock.
        assert!(!super::held(&path), "let go once both dropped it");
        drop(copy);
        let _ = std::fs::remove_file(&path);
    }
}
