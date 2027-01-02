//! The original of a "Save" left hidden (".name.eyecansee-old") next to its new version: the program
//! closed by force after that one took the name, or a trash that refused. At the first listing of
//! the folder (`Store::recover`) it goes where that save would have sent it, as the Options say now
//! (SALKILL, Piero, 25/12): to the trash of the system, to `.EyeCanSee-trash`, or for good. Up to
//! 0.79.0 it stayed hidden until the next save of the same photo.
//!
//! For good only an original that a Save surely replaced, and that was to go so: the mark of that save
//! says it (`save_lock::over`, SALEDI). With none it goes to a trash, whatever the Options say (`kept`):
//! the editor's Overwrite promises one, another program may have put its file where a save cut short
//! had left no photo, and after a paste cut short too which file is which is not certain (D353).
//!
//! It stays hidden, as before, whenever something is not certain: a save on its way (of this window,
//! of another one, of another computer on a server or a share), a photo empty or that may be cut, a
//! paste's own original still hidden beside it (until it is seen again, `aside_back`: D328), a trash
//! that refuses. A trash that refuses never becomes a
//! deletion for good.

use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::recycle_bin::Check;
use crate::settings::{RemoteDelete, Settings};
use crate::source::{Deletion, Error, File, Store};
use crate::trash::{ASIDE, INPLACE, MOVING, NEW, OLD, hidden_there};

/// Where such an original goes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Goes {
    /// As a deletion does with these Options.
    AsSet { local_permanent: bool, remote: RemoteDelete },
    /// That way: the tests.
    #[cfg(test)]
    Into(Deletion),
}

/// `None` until the app says (`follow`): it stays hidden, so that a test never sends anything to
/// the trash of the user.
static GOES: Mutex<Option<Goes>> = Mutex::new(None);

/// The originals a trash refused, with how they were to go: not tried again at each listing, which
/// a rename in the folder would start anew without end. The next save or the next start does.
static REFUSED: Mutex<BTreeMap<(String, String), Deletion>> = Mutex::new(BTreeMap::new());

pub(crate) fn set(goes: Goes) {
    *GOES.lock().unwrap() = Some(goes);
}

/// The Options as they are now: at the start and at each frame.
pub(crate) fn follow(settings: &Settings) {
    // Only in a folder of its own (`own_folder`) is the trash of the system the test's.
    #[cfg(test)]
    if std::env::var_os("AUDIT_ENV").is_none() {
        return;
    }
    set(Goes::AsSet { local_permanent: settings.local_permanent, remote: settings.remote_delete });
}

/// Where the Options send the original of `photo`.
fn goes(op: &Store, photo: &str) -> Option<Deletion> {
    let goes = *GOES.lock().unwrap();
    Some(match goes? {
        Goes::AsSet { local_permanent, remote } => op.deletion(photo, local_permanent, remote, Check::Keep),
        #[cfg(test)]
        Goes::Into(how) => how,
    })
}

/// Where the original of `photo` goes when it may be the only one: the trash that a deletion there
/// uses, or `.EyeCanSee-trash` (phones, servers), also with the Options that delete for good.
pub(crate) fn kept(op: &Store, photo: &str) -> Deletion {
    match *GOES.lock().unwrap() {
        Some(Goes::AsSet { .. }) => op.deletion(photo, false, RemoteDelete::TrashFolder, Check::Keep),
        // Tests only: never the trash of the user.
        _ => Deletion::TrashFolder,
    }
}

impl Store {
    /// The original `file` of the photo `own` of `dir`, whose names are `names`: `None`, it stays;
    /// otherwise how it went.
    pub(crate) async fn original_left(&self, dir: &str, own: &str, file: &File, names: &HashSet<String>, now: Instant) -> Option<Result<(), Error>> {
        let (old, photo) = (file.path.as_str(), format!("{dir}{own}"));
        let there = |end| hidden_there(names, own, end).is_some();
        // Under gvfs a rename can lose a file (#45); a copy in place may have cut the photo.
        if self.gvfs(old) || there(INPLACE) || self.shared(old, &photo) {
            return None;
        }
        // No save leaves a link: of others, and never read (audit of 30/12, S30b.2).
        if self.local_file(old).is_some_and(|f| !f.symlink_metadata().is_ok_and(|m| m.is_file())) {
            return None;
        }
        if !self.quiet(file, now) {
            log!("save left {old:?}: may be another computer's save, on its way: left");
            return None;
        }
        let saving = || crate::save_lock::saving_now(self, &photo) || crate::save_lock::being_saved_at(self, &photo);
        // The save was stopped before the original went: the photo is the original, and this another
        // name or a copy of it. Asked again whether one is on its way: reading them may take a while.
        if self.same_as(old, &photo).await {
            if saving() || self.untold(old) {
                return None;
            }
            return Some(self.delete(old, Deletion::Permanent).await.inspect(|()| crate::save_lock::settled(self, &photo)));
        }
        let how = match goes(self, &photo)? {
            Deletion::Permanent if !crate::save_lock::is_over(self, &photo, old).await => kept(self, &photo),
            how => how,
        };
        // Its new file is there too, and the photo may be of another program: the original is seen again,
        // that file stays hidden (`save_in_doubt`), once it is sure to be known at the next listing.
        if !there(ASIDE) && !there(MOVING) && self.save_in_doubt(dir, own, names).await {
            let new = format!("{dir}{}", hidden_there(names, own, NEW)?);
            crate::save_lock::keep_new(self, &photo, &new).await?;
            return Some(self.shown_again(dir, old, own).await);
        }
        let key = crate::save_lock::key(self, old);
        if there(NEW) || there(ASIDE) || there(MOVING) || REFUSED.lock().unwrap().get(&key) == Some(&how) || !self.has_content(&photo).await {
            return None;
        }
        let in_trash = how == Deletion::SystemTrash && self.in_system_trash(old, &photo).await;
        // Asked again: what is above may have taken a while.
        if saving() || (in_trash || how == Deletion::Permanent) && self.untold(old) {
            return None;
        }
        let r = match in_trash {
            true => self.delete(old, Deletion::Permanent).await,
            false => crate::replace::put_away_leftover(self, old, own, how, true).await,
        };
        if let Err(e) = r {
            log!("save left {old:?}: {how:?} refused, left hidden: {e:?}");
            REFUSED.lock().unwrap().insert(key, how);
            return None;
        }
        crate::save_lock::settled(self, &photo);
        Some(r)
    }

    /// Whether the new file of a save of `own`, an original and a photo that is not that original are
    /// all there, and originals are deleted for good: the photo may be of another program, put there
    /// after a save cut short, and those two the only ones of their own. The new file stays, also once
    /// the original is seen again as "name (2)" (`save_lock::keep_new`).
    pub(crate) async fn save_in_doubt(&self, dir: &str, own: &str, names: &HashSet<String>) -> bool {
        let (Some(new), true) = (hidden_there(names, own, NEW), names.contains(own)) else { return false };
        let photo = format!("{dir}{own}");
        if goes(self, &photo) != Some(Deletion::Permanent) {
            return false;
        }
        // An original gone since the names were read is none: `original_left` takes away one that is another name of the
        // photo, and a folder may give it before the new file, which then stayed hidden until the next listing.
        let gone = |old: &str| self.local_file(old).is_some_and(|f| f.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound));
        match hidden_there(names, own, OLD).map(|old| format!("{dir}{old}")) {
            Some(old) if !gone(&old) => !self.same_as(&old, &photo).await,
            _ => crate::save_lock::new_kept(self, &photo, &format!("{dir}{new}")).await,
        }
    }

    /// Whether the hidden `old` is another name of the file `photo` itself (a hard link) or, on a disk
    /// without them (FAT), a whole copy of it. On this computer only: elsewhere a save makes neither.
    async fn same_as(&self, old: &str, photo: &str) -> bool {
        let (Some(old), Some(photo)) = (self.local_file(old), self.local_file(photo)) else { return false };
        same_file(&old, &photo).await || same_bytes(&old, &photo).await
    }

    /// Whether `photo` is a file, and not an empty one.
    pub(crate) async fn has_content(&self, photo: &str) -> bool {
        !self.is_dir(&format!("{photo}/")).await && self.stamp(photo).await.is_ok_and(|s| s.size != Some(0))
    }

    /// Whether the trash of the system has the original `old` of `photo` already, `old` being only a
    /// second name or a whole copy of it (`replace::leave`).
    async fn in_system_trash(&self, old: &str, photo: &str) -> bool {
        let (Some(old), Some(photo)) = (self.local_file(old), self.local_file(photo)) else { return false };
        for held in tokio::task::spawn_blocking(move || crate::replaced::trashed_from(&photo)).await.unwrap_or_default() {
            if same_file(&old, &held).await || same_bytes(&old, &held).await {
                return true;
            }
        }
        false
    }
}

/// Whether `a` and `b` are surely two names of one file (`crypt::two_names`). Not said of links, whose file is another.
async fn same_file(a: &Path, b: &Path) -> bool {
    let (a, b) = (a.to_path_buf(), b.to_path_buf());
    let same = move || {
        let file = |p: &Path| p.symlink_metadata().is_ok_and(|m| m.is_file());
        file(&a) && file(&b) && matches!((std::fs::File::open(&a), std::fs::File::open(&b)), (Ok(a), Ok(b)) if crate::crypt::two_names(&a, &b))
    };
    tokio::task::spawn_blocking(same).await.unwrap_or(false)
}

/// Whether the files `a` and `b`, read now, are the same to the last byte, so that one may go: never by
/// their beginning, as a new version may begin with all of the original (a PDF with changes added at its
/// end). What is read is told to the watch of the place: a large file of a share may take long.
async fn same_bytes(a: &Path, b: &Path) -> bool {
    both_read(a, b, compared).await
}

/// Whether the new file `new` of a save, read now, is surely not the file `photo` under another name: it has
/// another byte in the same place, or none at all, as no save ends with. Not said of one that goes on from
/// where the other ends. It tells nothing of any other file, which may have the bytes of `new`.
pub(crate) async fn another_file(new: &Path, photo: &Path) -> bool {
    both_read(new, photo, unlike).await
}

/// What `by` says of `a` and `b`, which it reads, counting what it has read; what cannot be read is a no.
async fn both_read(a: &Path, b: &Path, by: fn(&Path, &Path, &Arc<AtomicU64>) -> std::io::Result<bool>) -> bool {
    let (a, b, read) = (a.to_path_buf(), b.to_path_buf(), Arc::new(AtomicU64::new(0)));
    let told = read.clone();
    let mut work = tokio::task::spawn_blocking(move || by(&a, &b, &told));
    loop {
        tokio::select! {
            same = &mut work => return matches!(same, Ok(Ok(true))),
            () = tokio::time::sleep(Duration::from_millis(500)) => crate::place_watch::arrived(read.swap(0, Ordering::Relaxed)),
        }
    }
}

/// `another_file`. Not said of links, nor of an empty photo.
fn unlike(new: &Path, photo: &Path, read: &Arc<AtomicU64>) -> std::io::Result<bool> {
    let (n, p) = (new.symlink_metadata()?, photo.symlink_metadata()?);
    if !n.is_file() || !p.is_file() || p.len() == 0 {
        return Ok(false);
    }
    Ok(n.len() == 0 || alike(new, photo, n.len().min(p.len()), read)? == Some(false))
}

/// `same_bytes`, `read` counting them. Not said of links, of empty files, nor of files that changed meanwhile.
fn compared(a: &Path, b: &Path, read: &Arc<AtomicU64>) -> std::io::Result<bool> {
    let stamps = || -> std::io::Result<_> {
        let (a, b) = (a.symlink_metadata()?, b.symlink_metadata()?);
        Ok((a.is_file() && b.is_file() && a.len() == b.len()).then_some((a.len(), a.modified()?, b.modified()?)))
    };
    let Some(before) = stamps()?.filter(|s| s.0 > 0) else { return Ok(false) };
    Ok(alike(a, b, before.0, read)? == Some(true) && stamps()? == Some(before))
}

/// Whether the first `left` bytes of `a` and `b` are the same, a piece at a time up to the first that is not,
/// `read` counting them. `None`: stopped, as nobody waits for the answer any more (the folder left).
fn alike(a: &Path, b: &Path, mut left: u64, read: &Arc<AtomicU64>) -> std::io::Result<Option<bool>> {
    let mut files = [std::fs::File::open(a)?, std::fs::File::open(b)?];
    let mut pieces = [vec![0; 1 << 20], vec![0; 1 << 20]];
    while left > 0 {
        let n = left.min(1 << 20) as usize;
        for (file, piece) in files.iter_mut().zip(&mut pieces) {
            file.read_exact(&mut piece[..n])?;
        }
        if pieces[0][..n] != pieces[1][..n] {
            return Ok(Some(false));
        }
        if Arc::strong_count(read) == 1 {
            return Ok(None);
        }
        left -= n as u64;
        read.fetch_add(2 * n as u64, Ordering::Relaxed);
    }
    Ok(Some(true))
}

#[cfg(test)]
mod tests;
