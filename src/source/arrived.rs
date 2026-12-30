//! A file written under gvfs is there whole (24/12, SPV). A server that refuses the end of a file
//! (no space left) says so once it is closed, and gvfs tells nobody: a move deleted the original of
//! half a copy.

use std::path::Path;

use opendal::Operator;

use super::{Error, NOT_FOUND, Store, local, name};

/// The copy of a file, written to its end and closed, is not all there: sent with its name.
pub(crate) const NOT_WHOLE: &str = "error-copy-not-whole";

/// The file `path`, written with `wrote` bytes and closed: an error when it is not there with all
/// of them, or cannot be asked. Under gvfs only, one question per file.
pub(super) async fn whole(op: &Operator, path: &str, wrote: u64) -> Result<(), Error> {
    if !local::fs_gvfs(op, path) {
        return Ok(());
    }
    let file = local::local_path(op, path);
    #[cfg(test)]
    late(&file);
    let now = tokio::task::spawn_blocking(move || size_there(&file)).await.unwrap_or_else(|e| Err(std::io::Error::other(e)));
    if now.as_ref().is_ok_and(|now| *now == wrote) {
        return Ok(());
    }
    log!("write {path:?}: {wrote} bytes written and closed, there: {now:?}");
    Err((NOT_WHOLE, name(path).to_string()))
}

impl Store {
    /// `size`, under gvfs asked of the server too: before a move deletes the original.
    pub(crate) async fn size_now(&self, path: &str) -> Result<u64, Error> {
        let Some(file) = self.local_file(path).filter(|_| self.gvfs(path)) else { return self.size(path).await };
        match tokio::task::spawn_blocking(move || size_there(&file)).await.unwrap_or_else(|e| Err(std::io::Error::other(e))) {
            Ok(size) => Ok(size),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err((NOT_FOUND, path.to_string())),
            Err(e) => Err(("error-detail", format!("{path}: {e}"))),
        }
    }
}

/// The size of `file` asked of the server: the system answers with what was written, remembered,
/// for a second after; gvfs asked anew waits for the server to end the file (seen with gvfs 1.62
/// and an FTP server that refused it 2 s later).
#[cfg(target_os = "linux")]
fn size_there(file: &Path) -> std::io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(file.as_os_str().as_bytes())?;
    let mut found = std::mem::MaybeUninit::<libc::statx>::zeroed();
    // SAFETY: a path that ends in NUL and room for the answer, both alive during the call; all
    // zeros is a valid `statx`.
    let (r, found) = unsafe {
        let r = libc::statx(libc::AT_FDCWD, path.as_ptr(), libc::AT_STATX_FORCE_SYNC, libc::STATX_SIZE, found.as_mut_ptr());
        (r, found.assume_init())
    };
    if r == 0 { Ok(found.stx_size) } else { Err(std::io::Error::last_os_error()) }
}

/// gvfs is Linux's.
#[cfg(not(target_os = "linux"))]
fn size_there(file: &Path) -> std::io::Result<u64> {
    file.metadata().map(|m| m.len())
}

#[cfg(test)]
type Late = (std::path::PathBuf, Box<dyn FnOnce() + Send>);

/// Tests: what a server does to these files once gvfs, or a phone, closed them; to `<file>/opening`,
/// just before `file` is opened to be written; to `<file>/naming` and `<file>/named`, just before and
/// after a new file of this computer gets its name (`replace::fresh`); to `<file>/arrived`, once a paste
/// has told it whole, before the next one; to `<item>/refused`, at a rename of `item` that Windows
/// refuses for a moment (`local::patient`); to `<file>/away`, once `replaced::put_away` sent it to the trash; to
/// `<file>/back`, just before it has its name back from the trash folder.
#[cfg(test)]
pub(crate) static LATE: std::sync::Mutex<Vec<Late>> = std::sync::Mutex::new(Vec::new());

/// What a test wants done to `file`, closed now (`LATE`).
#[cfg(test)]
pub(crate) fn late(file: &Path) {
    let done = {
        let mut all = LATE.lock().unwrap();
        all.iter().position(|(late, _)| late == file).map(|i| all.swap_remove(i).1)
    };
    if let Some(done) = done {
        done();
    }
}
