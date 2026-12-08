//! A lock between processes (#130: each window is a process of its own): a file held locked by
//! one window at a time, the others waiting for it.

use std::path::Path;

/// `path` made if missing and locked, for this process alone, until the returned file is dropped;
/// waits while another window holds it. `None` when it cannot be made: the caller goes on without
/// it, as before #130.
pub(crate) fn hold(path: &Path) -> Option<std::fs::File> {
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path).ok()?;
    file.lock().ok()?;
    Some(file)
}

/// As `hold`, calling `waiting` first when another window holds it.
pub(crate) fn hold_noting(path: &Path, waiting: impl FnOnce()) -> Option<std::fs::File> {
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path).ok()?;
    match file.try_lock() {
        Ok(()) => return Some(file),
        Err(std::fs::TryLockError::WouldBlock) => waiting(),
        Err(std::fs::TryLockError::Error(_)) => return None,
    }
    file.lock().ok()?;
    Some(file)
}

/// As `hold`, shared with any other holder that takes it shared too; waits only while one holds
/// it for itself alone (`held`, a moment).
pub(crate) fn hold_shared(path: &Path) -> Option<std::fs::File> {
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path).ok()?;
    file.lock_shared().ok()?;
    Some(file)
}

/// Whether a window (this one too) holds `path` now. A file that is not there, or that cannot be
/// opened, is held by nobody.
pub(crate) fn held(path: &Path) -> bool {
    let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) else { return false };
    matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock))
}

#[cfg(test)]
mod tests {
    /// While one window holds the lock another cannot take it; once dropped, it can.
    #[test]
    fn one_holder_at_a_time() {
        let path = std::env::temp_dir().join(format!("eyecansee-proc-lock-{}", std::process::id()));
        let held = super::hold(&path).expect("the lock");
        let other = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        assert!(matches!(other.try_lock(), Err(std::fs::TryLockError::WouldBlock)), "taken while held");
        drop(held);
        assert!(other.try_lock().is_ok(), "free once dropped");
        drop(other);
        let _ = std::fs::remove_file(&path);
    }

    /// Shared holders all hold it at once; `held` tells while any does, and not once all let go.
    #[test]
    fn shared_holders_and_held() {
        let path = std::env::temp_dir().join(format!("eyecansee-proc-lock-shared-{}", std::process::id()));
        assert!(!super::held(&path), "no file, nobody");
        let (one, two) = (super::hold_shared(&path).unwrap(), super::hold_shared(&path).unwrap());
        assert!(super::held(&path));
        drop(one);
        assert!(super::held(&path), "the other still holds it");
        drop(two);
        // Another test may start a process in this moment: until it runs its program, the child has
        // a copy of the file, and with it the lock (flock), so the lock is let go a moment later.
        let wait = crate::test_wait::Wait::new();
        while super::held(&path) {
            wait.check(|| "the lock let go once both dropped it".into());
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = std::fs::remove_file(&path);
    }
}
