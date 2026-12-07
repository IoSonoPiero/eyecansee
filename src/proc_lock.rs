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
}
