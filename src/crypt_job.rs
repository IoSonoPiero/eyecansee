//! Encrypting and decrypting with a password (#19), the work of the windows (`crypt_page`,
//! `crypt_app`) on a thread of its own. The originals are destroyed only here, in `encrypt`: after
//! an encryption that ended well, whose file was read again and found as they are
//! (`crypt::Checked`), and only if that was chosen. An error, a check that failed or Cancel before
//! that leave them as they are. Then what the thumbnail cache knows of them goes too.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;

use crate::crypt::{self, Decrypted, Destroyed, Error, Left, Progress, SecretString, Skip};

/// Encrypt the `items` into the new file `wanted`. The password is not in its `Debug`.
#[derive(Debug)]
pub(crate) struct Encrypt {
    pub(crate) items: Vec<PathBuf>,
    pub(crate) wanted: PathBuf,
    pub(crate) password: SecretString,
    /// The originals destroyed at the end; the encrypted file is then checked, whatever `check` says.
    pub(crate) destroy: bool,
    pub(crate) check: bool,
    /// Where the items were seen, for the thumbnail cache (`App::base`).
    pub(crate) base: String,
}

/// What `encrypt` did.
#[derive(Debug)]
pub(crate) struct Done {
    pub(crate) path: PathBuf,
    pub(crate) wanted: PathBuf,
    /// How many files are in it.
    pub(crate) files: usize,
    pub(crate) skipped: Vec<(PathBuf, Skip)>,
    pub(crate) checked: bool,
    /// `None`: the originals are kept.
    pub(crate) destroyed: Option<Destroyed>,
    /// The items chosen that are not there any more.
    pub(crate) gone: Vec<PathBuf>,
    /// Something of the files destroyed can still be in the thumbnail cache.
    pub(crate) traces: bool,
}

/// How a job ended, for the window.
pub(crate) enum Ended {
    Encrypted(Result<Done, Error>),
    Decrypted(Result<Decrypted, Error>),
    /// The job broke down (a panic): what it did is not known.
    Broken,
}

/// Encrypts, checks and, when chosen, destroys the originals. It takes as long as the files are large.
pub(crate) fn encrypt(job: Encrypt, p: &Progress) -> Result<Done, Error> {
    // S6: only the disk they were chosen on; asked before anything is written.
    if job.destroy && let Some(there) = crypt::other_disk(&job.items) {
        return Err(Error::OtherDisk(there));
    }
    let made = crypt::encrypt(&job.items, &job.wanted, &job.password, job.check || job.destroy, p)?;
    let checked = made.checked.is_some();
    // Only a file read again and compared can be here; Cancel from here on is seen by `destroy`
    // before each file.
    let destroyed = made.checked.filter(|_| job.destroy).map(|c| crypt::destroy(c, p));
    let traces = destroyed.as_ref().is_some_and(|d| !erase_traces(&job.base, d));
    let gone = match destroyed {
        Some(_) => job.items.into_iter().filter(|i| i.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)).collect(),
        None => Vec::new(),
    };
    Ok(Done { path: made.path, wanted: job.wanted, files: made.files, skipped: made.skipped, checked, destroyed, gone, traces })
}

/// The thumbnails, the metadata and the details of the files destroyed, out of the cache all
/// together (`thumbcache::erase` writes it whole again): whether they went.
fn erase_traces(base: &str, did: &Destroyed) -> bool {
    let ruined = did.left.iter().filter(|(_, left)| matches!(left, Left::Ruined(_))).map(|(path, _)| path);
    let Some(paths) = did.gone.iter().map(|(path, _)| path).chain(ruined).map(|path| listed(base, path)).collect::<Option<Vec<_>>>() else { return false };
    if paths.is_empty() {
        return true;
    }
    let (tx, rx) = channel();
    crate::thumbcache::erase(base, paths, move |ok| _ = tx.send(ok));
    rx.recv().unwrap_or(false)
}

/// `path` as the listings of the place `base` write it: from there on, with "/", what is not text
/// in it as they show it. `None`: not in that place.
fn listed(base: &str, path: &Path) -> Option<String> {
    let parts: Vec<_> = path.strip_prefix(base).ok()?.components().map(|c| c.as_os_str().to_string_lossy()).collect();
    Some(parts.join("/"))
}

/// Runs `job` away from the window and gives `ended` how it went, also when it breaks down.
pub(crate) fn start(p: &Arc<Progress>, job: impl FnOnce(&Progress) -> Ended + Send + 'static, ended: impl FnOnce(Ended) + Send + 'static) {
    let p = p.clone();
    std::thread::spawn(move || {
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&p)));
        ended(done.unwrap_or(Ended::Broken));
    });
}

#[cfg(test)]
#[path = "crypt_job_tests.rs"]
mod tests;
