//! More than one window (#130): each window is a process of its own, and holds a shared lock on
//! `windows.lock` in the cache folder while it runs. A window that can take the lock for itself
//! alone is the only one open: only then are the files that a window closed by force left
//! removed at the start (copies of videos, of a copy through this computer, a download stopped
//! halfway, the lock files of the saves; another window may be using them), and only then is an update installed (it replaces
//! the files the other windows run from). Without the interface.

use std::fs::File;
use std::path::Path;
use std::sync::Mutex;

/// This window's handle on the lock, held shared while it runs.
static HELD: Mutex<Option<File>> = Mutex::new(None);

/// At the start of every window: the lock taken, shared with the other windows. Not made (no
/// cache folder, a disk that refuses locks): this window counts as alone, as before #130.
pub(crate) fn hold() {
    let Some(dir) = crate::thumbcache::cache_dir() else { return };
    let _ = std::fs::create_dir_all(dir);
    match shared(&dir.join("windows.lock")) {
        Ok(file) => *HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(file),
        Err(e) => log!("windows: lock not taken ({e})"),
    }
}

fn shared(path: &Path) -> std::io::Result<File> {
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
    file.lock_shared()?;
    Ok(file)
}

/// Whether this is the only EyeCanSee window open (of this copy: the test copy has its own cache
/// folder). For a moment the lock is this window's alone, then shared again.
pub(crate) fn alone() -> bool {
    let held = HELD.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    held.as_ref().is_none_or(alone_with)
}

fn alone_with(file: &File) -> bool {
    let _ = file.unlock();
    let alone = file.try_lock().is_ok();
    let _ = file.unlock();
    if let Err(e) = file.lock_shared() {
        log!("windows: lock not taken again ({e})");
    }
    log!("windows: {}", if alone { "this window alone" } else { "other windows open" });
    alone
}

/// This window's name among the others, new at each start: a pid is not one (every Flatpak
/// sandbox has its own numbers), and a window closed by force leaves its name in files.
pub(crate) fn id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        use std::hash::{BuildHasher, Hasher};
        // Keys seeded from the system's random source, new for each `RandomState`.
        format!("{:016x}", std::hash::RandomState::new().build_hasher().finish())
    })
}

#[cfg(test)]
mod tests {
    /// Two windows: neither is alone while the other holds the lock; once it is gone, the one
    /// left is, and still holds the lock shared.
    #[test]
    fn alone_only_when_the_others_have_gone() {
        let dir = std::env::temp_dir().join(format!("eyecansee-windows-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("windows.lock");
        let this = super::shared(&path).unwrap();
        let other = super::shared(&path).unwrap();
        assert!(!super::alone_with(&this), "alone with another window open");
        assert!(!super::alone_with(&other));
        // Unlocked, not only closed: a process another test starts may have a copy of the file
        // for a moment, and with it the lock (audit 8/12 R2.1); a window that closes takes its
        // copies with it.
        other.unlock().unwrap();
        drop(other);
        assert!(super::alone_with(&this), "not alone once the other closed");
        let third = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        assert!(third.try_lock().is_err(), "the lock no longer held shared");
        assert!(third.try_lock_shared().is_ok());
        drop((this, third));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
