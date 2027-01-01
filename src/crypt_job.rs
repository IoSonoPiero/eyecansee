//! Encrypting and decrypting with a password (#19), the work of the windows (`crypt_page`,
//! `crypt_app`) on a thread of its own. The originals are destroyed only here, in `encrypt`: after
//! an encryption that ended well, whose file was read again and found as they are
//! (`crypt::Checked`), and only if that was chosen. An error, a check that failed or Cancel before
//! that leave them as they are. Then what the thumbnail cache knows of them goes too.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;

use crate::crypt::{self, AGE, Decrypted, Destroyed, Error, Left, Progress, SecretString, Skip, ZIP_AGE};
use crate::sidecar_follow::Along;
use crate::source::File;

/// The sidecars (#24) of the photos to encrypt, as they are read at one moment (D263): those a
/// deletion of the photos takes too (`sidecar_follow::along`); as listed and on the disk.
#[derive(Debug, Default, Clone)]
pub(crate) struct Sides {
    pub(crate) with: Vec<(String, PathBuf)>,
    /// Those that stay, being also of a photo not chosen.
    pub(crate) stay: Vec<String>,
    /// Those that cannot be read, with why.
    pub(crate) unread: Vec<(String, PathBuf, String)>,
}

/// Reads them, away from the window.
pub(crate) type ReadSides = Arc<dyn Fn() -> Sides + Send + Sync>;

impl Sides {
    /// How many the window counts among the items: those that cannot be read too, which the job
    /// tells if it is still so.
    pub(crate) fn count(&self) -> usize {
        self.with.len() + self.unread.len()
    }

    pub(crate) fn counted(&self) -> Vec<(String, PathBuf)> {
        self.with.iter().cloned().chain(self.unread.iter().map(|(p, f, _)| (p.clone(), f.clone()))).collect()
    }

    /// Without the sidecars `chosen` themselves. `file`: where one is on the disk.
    pub(crate) fn of(found: Along, chosen: &[String], file: impl Fn(&str) -> Option<PathBuf>) -> Self {
        let chosen: HashSet<&String> = chosen.iter().collect();
        let other = |p: &String| !chosen.contains(p);
        Sides {
            with: found.with.into_iter().filter(other).filter_map(|p| file(&p).map(|f| (p, f))).collect(),
            stay: found.stay.into_iter().filter(other).collect(),
            unread: found.unread.into_iter().filter(|(p, _)| other(p)).filter_map(|(p, why)| file(&p).map(|f| (p, f, why))).collect(),
        }
    }
}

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
    /// The sidecars left where they were, being of a photo not chosen by the time the job started.
    pub(crate) stay: Vec<String>,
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

/// `encrypt` of the items chosen and of their sidecars `sides`, counted when the window opened: they
/// are read again (`now`), and one that is not of those photos alone any more stays where it is, as
/// one that cannot be read and may not be. A photo left alone is encrypted as it is, not in an archive,
/// and its file named so: "a.CR2.age" for "a.zip.age", which would decrypt into an "a.zip" that is none.
pub(crate) fn encrypt_with(mut job: Encrypt, sides: Vec<(String, PathBuf)>, now: impl FnOnce() -> Sides, p: &Progress) -> Result<Done, Error> {
    if sides.is_empty() {
        return encrypt(job, p);
    }
    let now = now();
    let with: HashSet<String> = now.with.into_iter().map(|(p, _)| p).collect();
    let mut unread: HashMap<String, String> = now.unread.into_iter().map(|(p, _, why)| (p, why)).collect();
    let (mut stay, mut skipped) = (Vec::new(), Vec::new());
    for (side, file) in sides {
        if with.contains(&side) {
            job.items.push(file);
        } else if let Some(why) = file.symlink_metadata().err().map(|e| e.to_string()).or_else(|| unread.remove(&side)) {
            skipped.push((file, Skip::Unreadable(why)));
        } else {
            stay.push(side);
        }
    }
    if !crypt::is_archive(&job.items) {
        let name = job.wanted.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let end = job.items[0].extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        job.wanted.set_file_name(format!("{}{end}{AGE}", crypt::strip(&name, ZIP_AGE).unwrap_or(&name)));
    }
    let mut done = encrypt(job, p)?;
    done.skipped.extend(skipped);
    done.stay = stay;
    Ok(done)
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
    let destroyed = made.checked.filter(|_| job.destroy).map(|c| {
        let seen = c.seen();
        // Asked now: their folders can go with them.
        let earlier = other_versions(&seen);
        (crypt::destroy(c, p), seen, earlier)
    });
    let traces = destroyed.as_ref().is_some_and(|(did, seen, earlier)| !erase_traces(&job.base, did, seen, earlier.as_deref()));
    let destroyed = destroyed.map(|(did, ..)| did);
    let gone = match destroyed {
        Some(_) => job.items.into_iter().filter(|i| i.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)).collect(),
        None => Vec::new(),
    };
    Ok(Done { path: made.path, wanted: job.wanted, files: made.files, skipped: made.skipped, stay: Vec::new(), checked, destroyed, gone, traces })
}

/// The thumbnails, the metadata and the details of the files destroyed, out of the cache all
/// together (`thumbcache::erase` writes it whole again): whether they went. `seen`: `Checked::seen`;
/// `earlier`: `other_versions` of them.
fn erase_traces(base: &str, did: &Destroyed, seen: &HashMap<PathBuf, File>, earlier: Option<&[(PathBuf, File)]>) -> bool {
    let ruined = did.left.iter().filter(|(_, left)| matches!(left, Left::Ruined(_))).map(|(path, _)| path);
    let over: Vec<&PathBuf> = did.gone.iter().map(|(path, _)| path).chain(ruined).collect();
    let Some(paths) = over.iter().map(|path| listed(base, path)).collect::<Option<Vec<_>>>() else { return false };
    if paths.is_empty() {
        return true;
    }
    let other = earlier.unwrap_or_default().iter().filter(|(path, _)| over.contains(&path)).map(|(_, f)| f);
    let seen = over.iter().filter_map(|path| seen.get(*path)).chain(other).cloned().collect();
    let (tx, rx) = channel();
    crate::thumbcache::erase(base, paths, seen, move |ok| _ = tx.send(ok));
    rx.recv().unwrap_or(false) && earlier.is_some()
}

/// What the cache has of the files `seen` as they were before, under another path (`thumbcache::
/// other_versions`). `None`: not known, a disk of the network does not say where its folders lead, and
/// the job goes on without.
fn other_versions(seen: &HashMap<PathBuf, File>) -> Option<Vec<(PathBuf, File)>> {
    let files: Vec<PathBuf> = seen.keys().cloned().collect();
    let (tx, rx) = channel();
    std::thread::spawn(move || _ = tx.send(crate::thumbcache::other_versions(&files)));
    rx.recv_timeout(std::time::Duration::from_secs(10)).inspect_err(|_| log!("crypt: where the folders of the cache lead is not known after 10 s")).ok()
}

/// `path` as the listings of the place `base` write it: from there on, with "/", what is not text
/// in it as they show it. `None`: not in that place. On Windows `path` has "\\?\" before it (it comes
/// from `Store::local_file`) and `base` has not.
fn listed(base: &str, path: &Path) -> Option<String> {
    let path = path.to_string_lossy();
    let path = crate::source::shown_path(&path);
    let parts: Vec<_> = Path::new(&*path).strip_prefix(base).ok()?.components().map(|c| c.as_os_str().to_string_lossy()).collect();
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
