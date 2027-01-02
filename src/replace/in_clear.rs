//! Windows: the files encrypted by the system (EFS) whose new version it refused to encrypt (no key, a rule
//! of the company): the new one is there in clear, and only the log said so (EFSDIR, D603). Written down
//! here as the new file is made, whoever writes it (a save, a paste, the pages of a PDF, the settings), and
//! told once the job is over (`App::tell_in_clear`), from how the file is then.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The files whose new version was made in clear, not told yet.
static LEFT: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// `new` was just made to replace `file`: written down if Windows encrypts only `file`.
#[cfg(windows)]
pub(super) fn made(new: &Path, file: &Path) {
    if encrypted(file) == Some(true) && encrypted(new) == Some(false) {
        log!("replace {file:?}: the new file not made encrypted by Windows as the old one");
        left(file);
    }
}

/// The new version of `file`, which Windows encrypts, was made in clear.
#[cfg(any(windows, test))]
pub(crate) fn left(file: &Path) {
    LEFT.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(file.to_path_buf());
}

/// Whether there is something to tell (`take`): asked at every frame.
pub(crate) fn any() -> bool {
    !LEFT.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_empty()
}

/// Those to tell, each once, and no more after. Not one that is encrypted after all: the save failed and the
/// old file is there, its bytes went into the old file, or Windows did it at the end.
pub(crate) fn take() -> Vec<PathBuf> {
    let left = std::mem::take(&mut *LEFT.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    in_clear(left, encrypted)
}

/// Those of `left` that are there in clear now, by what `encrypted` says of each (`None`: not there).
fn in_clear(mut left: Vec<PathBuf>, encrypted: impl Fn(&Path) -> Option<bool>) -> Vec<PathBuf> {
    left.sort();
    left.dedup();
    left.retain(|file| encrypted(file) == Some(false));
    left
}

/// Whether Windows encrypts `file`, never elsewhere; `None`: it is not there, or cannot be asked.
fn encrypted(file: &Path) -> Option<bool> {
    let _meta = file.symlink_metadata().ok()?;
    #[cfg(windows)]
    let is = std::os::windows::fs::MetadataExt::file_attributes(&_meta) & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_ENCRYPTED != 0;
    #[cfg(not(windows))]
    let is = false;
    Some(is)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the files that are there in clear, each once.
    #[test]
    fn only_those_in_clear_now() {
        let all = ["gone", "clear", "encrypted after all", "clear"].map(PathBuf::from).to_vec();
        let now = |file: &Path| match file.to_str().unwrap() {
            "gone" => None,
            name => Some(name.starts_with("encrypted")),
        };
        assert_eq!(in_clear(all, now), [PathBuf::from("clear")]);
    }
}
