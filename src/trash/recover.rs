//! What a "Save", a paste or a move cut short left hidden, tidied up at the listing of its folder
//! (`Store::recover`), and how long what may be another computer's is left alone. Split from
//! `trash.rs` on 2026-12-25.

use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::names::{copy_end, copy_name, copy_of, hidden_there, inner, kept_name};
use super::{ASIDE, Deletion, INPLACE, MOVING, NEW, OLD};
use crate::source::{name, parent, Error, File, Store};

/// How long the new file of a save on a server must stay as it is, same size and same date,
/// before it is taken for the rest of a save cut short (audit 2.29 (h)).
pub(crate) const QUIET: Duration = Duration::from_secs(5 * 60);

/// Tests: the folders of this computer are on a share of the network (`Store::quiet`).
#[cfg(test)]
pub(crate) static ON_SHARE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The new files of saves seen on servers (`Store::quiet`): server and path, size and date, and
/// when this process first saw them so.
static SEEN_NEW: Mutex<BTreeMap<String, (u64, String, Instant)>> = Mutex::new(BTreeMap::new());

/// Originals of a move, a save or a paste this process may have left under their hidden name
/// (`Store::left_aside`), by server and path (`Store::aside_key`), each with the key of its
/// folder and its path (a folder's ending in "/"): theirs is no other computer's move on its way,
/// so `Store::quiet` answers at once for them, and the next listing of their folder gives the
/// name back instead of one 5 minutes later (`QUIET`). Each is forgotten as soon as a listing of
/// its folder does not show it and, asked itself, it is not there either (`Store::unlisted_aside`:
/// its name given back, or the rename never made): remembered for ever, the original of another
/// computer's move with that name would have been given its name back at once, halfway through.
static LEFT_ASIDE: Mutex<BTreeMap<String, LeftAside>> = Mutex::new(BTreeMap::new());

struct LeftAside {
    folder: String,
    path: String,
    /// Of a window that is no more (`ask_by_name`): only asked for, and `Store::quiet` waits as for any other.
    by_name: bool,
}

/// What a job of a window that is no more may have left hidden of the item `path` of the FTP server `place`
/// (`ftp::Server::place`), or as `path` itself: to be asked for where the listing of its folder leaves it out
/// (`Store::unlisted_aside`). Not its new file, whose size would tell whether it is still being written.
pub(crate) fn ask_by_name(place: &str, path: &str) {
    let (dir, own) = (parent(path), name(path));
    let asked = if super::leftover(own) { vec![own.to_string()] } else { super::hidden_names(own) };
    let mut left = LEFT_ASIDE.lock().unwrap();
    for own in asked {
        let (path, folder) = (format!("{dir}{own}"), format!("{place} {}", dir.trim_end_matches('/')));
        left.entry(format!("{place} {path}")).or_insert(LeftAside { folder, path, by_name: true });
    }
}

/// Whether `file` (`key`: its server and path) was seen with the same size and date at least
/// `QUIET` before `now`, by this computer's clock; a file seen for the first time, or changed
/// since, is remembered from `now`. Its date is never compared with this computer's clock: it is
/// the server's, which may be off, and LIST gives it in the server's time zone, to the minute.
pub(crate) fn settled(seen: &mut BTreeMap<String, (u64, String, Instant)>, key: &str, file: &File, now: Instant) -> bool {
    let quiet = match seen.get(key) {
        Some((size, modified, since)) if *size == file.size && *modified == file.modified => now.saturating_duration_since(*since) >= QUIET,
        _ => {
            seen.insert(key.to_string(), (file.size, file.modified.clone(), now));
            false
        }
    };
    // What was seen a day ago and not again: a file gone, or a folder not opened since.
    seen.retain(|k, (_, _, since)| k == key || now.saturating_duration_since(*since) < 24 * Duration::from_secs(3600));
    quiet
}

/// Whether `path` is on a share of the network.
pub(crate) fn on_share(path: &std::path::Path) -> bool {
    #[cfg(test)]
    if ON_SHARE.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    crate::devices::on_network(path)
}

impl Store {
    /// Files left by a "Save" or a paste cut short (the app closed, the phone unplugged): a new
    /// file goes, it may be incomplete; an original whose name is free takes it back. An original
    /// next to its new version goes where a deletion would: the save had worked (`original_left`,
    /// SALKILL). A new file alone, its name free and no original waiting, is
    /// whole: on a phone the original is deleted before the new file is renamed (`replace::
    /// put_in_place`), and only that rename was missing; it takes the name. A new file that was
    /// being copied into its image in place (hard links) is whole, and the image may be cut: the
    /// copy is made again, or the new file takes the name if it is free. A file a paste put aside
    /// (`aside_name`) is an original too, and the one that gets the name back before an older
    /// original a save left; next to its new version it is seen under a free name (`asides_back`,
    /// D328). So is the original a move put aside (`moving_name`, audit F.7 of
    /// 27/11), a file or a folder, which gets its name back when it is free, and otherwise is seen
    /// under a free one; and the original of a save under a cut name whose photo nothing tells
    /// (`kept_name`). Whether it touched anything: only then is the folder worth listing again (audit 2.24).
    /// In `cut_short` the names of the files whose last change is so given up (`new_left`).
    pub(crate) async fn recover(&self, dir: &str, leftovers: &[File], cut_short: &mut Vec<String>) -> bool {
        self.recover_told(dir, leftovers, Instant::now(), cut_short).await
    }

    #[cfg(test)]
    pub(crate) async fn recover_at(&self, dir: &str, leftovers: &[File], now: Instant) -> bool {
        self.recover_told(dir, leftovers, now, &mut Vec::new()).await
    }

    /// `recover`, `now` by this computer's clock. On a server a new file may be another
    /// computer's save on its way (`save_lock::saving_now` tells only this process's): it is touched only once
    /// it has stayed as it is for a while (`settled`), audit 2.29 (h).
    pub(crate) async fn recover_told(&self, dir: &str, leftovers: &[File], now: Instant, cut_short: &mut Vec<String>) -> bool {
        // What a Restore with Replace of this process left aside (D320).
        let settled = crate::restore_over::settle(self, dir).await;
        let Ok(mut names) = self.names(dir).await else { return settled };
        let emptied = self.emptied_left(dir, leftovers, &names).await;
        if emptied {
            let Ok(now_there) = self.names(dir).await else { return true };
            names = now_there;
        }
        let (mut touched, mut asides) = (settled || emptied, Vec::new());
        for file in leftovers {
            let (path, own) = (&file.path, name(&file.path));
            if settled && !names.contains(own) {
                continue;
            }
            if own.ends_with(ASIDE) {
                // Gone since the listing: its job is over. FTP may not list it (`unlisted_aside`).
                if (names.contains(own) || matches!(self, Store::Ftp(_))) && let Some(original) = self.owner(dir, own, &names) {
                    asides.push((original, file));
                }
                continue;
            }
            if copy_end(own).is_some() {
                touched |= self.copy_left(dir, file, &names, now).await;
                continue;
            }
            // An original a move put aside on a server may be another computer's move on its way.
            if (own.ends_with(NEW) || own.ends_with(MOVING)) && !self.quiet(file, now) {
                log!("recover {path:?}: a server's new file or original put aside, still changing or seen for the first time: left");
                continue;
            }
            let Some(original) = self.owner(dir, own, &names) else {
                touched |= self.unknown_left(dir, file, now).await;
                continue;
            };
            let original = original.as_str();
            if crate::save_lock::saving_now(self, &format!("{dir}{original}")) {
                continue;
            }
            // Another window's save (#130, audit 8/12 F.1).
            if crate::save_lock::being_saved_at(self, &format!("{dir}{original}")) {
                log!("recover {path:?}: its image is being saved in another window: left");
                continue;
            }
            // A file a paste put aside is the newer original: it takes the name before a save's.
            let there = |end| hidden_there(&names, original, end).is_some();
            let aside = there(ASIDE);
            // Whichever of them the disk lists first.
            let waiting = aside || there(OLD) || there(MOVING);
            let r = if own.ends_with(INPLACE) && names.contains(original) {
                let Some(r) = self.copy_again(path, &format!("{dir}{original}")).await else { continue };
                r
            } else if own.ends_with(INPLACE) {
                self.rename(path, original).await.map(|_| ())
            } else if own.ends_with(NEW) && !waiting && !names.contains(original) {
                self.rename(path, original).await.map(|_| ())
            } else if own.ends_with(NEW) {
                let Some(r) = Box::pin(self.new_left(dir, path, original, &names, cut_short)).await else { continue };
                r
            } else if !names.contains(original) && !(aside && own.ends_with(OLD)) {
                self.rename(path, original).await.map(|_| ())
            } else if own.ends_with(OLD) && names.contains(original) {
                let Some(r) = Box::pin(self.original_left(dir, original, file, &names, now)).await else { continue };
                r
            } else if own.ends_with(MOVING) {
                self.shown_again(dir, path, original).await
            } else {
                continue;
            };
            log!("recover {path:?}: {r:?}");
            touched = true;
        }
        // Last: a new file or a save's original beside them is told by their hidden names.
        let back = !asides.is_empty() && self.asides_back(dir, asides, &names, now).await;
        touched || back
    }

    /// Of `files`, those the folder `dir` shows, the empty ones a deletion cut short left on a FAT disk of Linux
    /// (`system::left`) go; whether one did. And what it left of them in the trash, which the folder does not show.
    pub(crate) async fn deletions_left(&self, dir: &str, files: &[File]) -> bool {
        #[cfg(target_os = "linux")]
        {
            let empty: Vec<_> = files.iter().filter(|f| f.size == 0).filter_map(|f| self.local_file(&f.path)).collect();
            let Some(dir) = self.local_file(dir).filter(|_| !files.is_empty() && !self.gvfs(dir)) else { return false };
            let clear = move || {
                crate::mounts::once(|| super::system::left::clear_copies(&dir));
                super::system::left::clear(&empty)
            };
            tokio::task::spawn_blocking(clear).await.unwrap_or(false)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (dir, files);
            false
        }
    }

    /// `deletions_left` of the files whose new one is among `leftovers`, also of those the folder does not show (a
    /// sidecar): the new one then takes the name, where with the empty one there it went (FATVUOTO).
    async fn emptied_left(&self, dir: &str, leftovers: &[File], names: &HashSet<String>) -> bool {
        #[cfg(target_os = "linux")]
        {
            let owners = leftovers.iter().map(|f| name(&f.path)).filter(|own| own.ends_with(NEW)).filter_map(|own| self.owner(dir, own, names));
            let there: Vec<_> = owners.filter(|own| names.contains(own)).filter_map(|own| self.local_file(&format!("{dir}{own}"))).collect();
            if there.is_empty() || self.gvfs(dir) {
                return false;
            }
            tokio::task::spawn_blocking(move || super::system::left::clear(&there)).await.unwrap_or(false)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (dir, leftovers, names);
            false
        }
    }

    /// The hidden `file` under a cut name whose image is not there: a new file goes, an original is seen
    /// again when its name tells what it is, otherwise it stays hidden. On a phone the new file stays
    /// too: its original is deleted before it has the name. Under gvfs a rename can lose a file (#45); on
    /// a server the original may be of another computer's save on its way. Whether it touched it.
    async fn unknown_left(&self, dir: &str, file: &File, now: Instant) -> bool {
        let (path, own) = (&file.path, name(&file.path));
        if let Some(shown) = kept_name(own)
            && !self.gvfs(path)
            && self.quiet(file, now)
        {
            let r = self.shown_again(dir, path, &shown).await;
            log!("recover {path:?}, its image unknown, seen again: {r:?}");
            r.is_ok()
        } else if own.ends_with(NEW) && inner(own).is_some() && !matches!(self, Store::Mtp(_)) && !self.untold(path) {
            let r = self.delete(path, Deletion::Permanent).await;
            log!("recover {path:?}, its image unknown: {r:?}");
            true
        } else {
            false
        }
    }

    /// `fat_names::shared` of the hidden `path` of `photo`: it stays.
    pub(crate) fn shared(&self, path: &str, photo: &str) -> bool {
        self.local_file(path).zip(self.local_file(photo)).is_some_and(|(file, photo)| crate::source::fat_names::shared(&file, Some(&photo)))
    }

    /// `fat_names::untold` of the hidden `path`: it is not deleted. To be seen again or sent to a trash folder, a
    /// rename, it may go.
    pub(crate) fn untold(&self, path: &str) -> bool {
        let stays = self.local_file(path).is_some_and(|file| crate::source::fat_names::untold(&file));
        if stays {
            log!("{path:?}: on this disk Windows does not say whether another name has its bytes: not deleted");
        }
        stays
    }

    /// The new file `path` of `original`, which is there or waits for its name: it goes, and `original` is
    /// added to `cut_short` when it is surely as it was before (`as_it_was`). `None`: left.
    ///
    /// Where it may have the bytes of another name (`untold`) it is never deleted, not even when it is surely not
    /// the photo (`save_left::another_file`): the photo it became may have been renamed since, or be in a trash,
    /// with another one under its name. Then the change is said, and it gets a hidden name that nothing is said
    /// of (`copy_left`), so that it is said once.
    async fn new_left(&self, dir: &str, path: &str, original: &str, names: &HashSet<String>, cut_short: &mut Vec<String>) -> Option<Result<(), Error>> {
        let photo = format!("{dir}{original}");
        let untold = self.untold(path);
        if self.shared(path, &photo) || untold && !self.as_it_was(dir, path, original, names) {
            return None;
        }
        if Box::pin(self.save_in_doubt(dir, original, names)).await {
            log!("recover {path:?}: its original there too, next to a photo that may be another: left");
            return None;
        }
        if untold {
            let (new, photo) = (self.local_file(path)?, self.local_file(&photo)?);
            if !Box::pin(crate::save_left::another_file(&new, &photo)).await {
                return None;
            }
            // The photo it became, renamed since in this folder: the change is there.
            let others: Vec<_> = names.iter().map(|n| photo.with_file_name(n)).collect();
            let renamed = move || crate::source::fat_names::shared_with(&new, others.iter().map(|p| p.as_path()));
            if tokio::task::spawn_blocking(renamed).await.unwrap_or(true) {
                return None;
            }
        }
        // After the reading: the photo may have been written meanwhile.
        let tell = self.as_it_was(dir, path, original, names);
        if untold && !tell {
            return None;
        }
        // Asked again: what is above may take a while, and a save started since has its new file there.
        if crate::save_lock::saving_now(self, &photo) || crate::save_lock::being_saved_at(self, &photo) {
            log!("recover {path:?}: its photo is being saved now: left");
            return None;
        }
        let r = match untold {
            true => self.rename(path, name(&copy_name(&photo))).await.map(drop),
            false => self.delete(path, Deletion::Permanent).await,
        };
        if tell && r.is_ok() && !cut_short.iter().any(|n| n == original) {
            cut_short.push(original.to_string());
        }
        Some(r)
    }

    /// Whether `original` is surely the file from before the change that left its new file `path`, on a disk
    /// of this computer or a USB stick (D431): a file in its place, not written since that new file was, with
    /// nothing else hidden that may have written into it or taken its name. Never with an original of a save
    /// beside it: whether the photo is that original must be read, and the names are those of before
    /// (`original_left` may have taken it away since: told or not by which of the two came first). The new
    /// file still there: a save that ended since the folder was read left none, and deleting one that is not
    /// there is no error. What cannot be read is a no.
    fn as_it_was(&self, dir: &str, path: &str, original: &str, names: &HashSet<String>) -> bool {
        if !names.contains(original) || [OLD, ASIDE, INPLACE, MOVING].into_iter().any(|end| hidden_there(names, original, end).is_some()) {
            return false;
        }
        let (Some(new), Some(photo)) = (self.local_file(path), self.local_file(&format!("{dir}{original}"))) else { return false };
        if self.gvfs(path) || on_share(&new) {
            return false;
        }
        let written = |file: &std::path::Path| file.symlink_metadata().ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok());
        matches!((written(&photo), written(&new)), (Some(photo), Some(new)) if photo <= new)
    }

    /// The copy `file` of an original that a save cut short was making (`copy_name`), perhaps half of it: it
    /// never takes a name, and goes only with the original in its place, which that save had not touched
    /// yet: the one item there, a file with something in it, that such a name is of. Whether it went. It
    /// stays while that photo may be being saved, and when it is not one of ours: a link, a folder, or on
    /// a phone, a server or gvfs, where none is made.
    async fn copy_left(&self, dir: &str, file: &File, names: &HashSet<String>, now: Instant) -> bool {
        let mut of = names.iter().filter(|n| copy_of(name(&file.path), n));
        let (Some(own), None) = (of.next(), of.next()) else { return false };
        let photo = format!("{dir}{own}");
        let made_here = self.local_file(&file.path).is_some_and(|f| f.symlink_metadata().is_ok_and(|m| m.is_file()));
        if !made_here || self.gvfs(&file.path) || !self.quiet(file, now) || self.shared(&file.path, &photo) || !self.has_content(&photo).await {
            return false;
        }
        if self.untold(&file.path) || crate::save_lock::saving_now(self, &photo) || crate::save_lock::being_saved_at(self, &photo) {
            return false;
        }
        let r = self.delete(&file.path, Deletion::Permanent).await;
        log!("recover {:?}, the copy of an original cut short: {r:?}", file.path);
        r.is_ok()
    }

    /// The hidden original `old` of `dir`, whose name `own` another item has, seen again as "name (2)".
    pub(crate) async fn shown_again(&self, dir: &str, old: &str, own: &str) -> Result<(), Error> {
        let free = self.free_name(&self.names(dir).await?, own);
        self.rename(old, &free).await.map(|_| ())
    }

    /// The original of a move this process put aside at `path` (`moving_name`), or of a save or a
    /// paste (`save_names`, `aside_name`; #459), that may not have its name back: remembered for
    /// `quiet` and `unlisted_aside` (`LEFT_ASIDE`), and written down for the next start.
    pub(crate) fn left_aside(&self, path: &str) {
        if let (Some(key), Some(folder)) = (self.aside_key(path), self.aside_key(&parent(path))) {
            log!("aside: {path:?} may be left hidden, its name given back at the next listing");
            LEFT_ASIDE.lock().unwrap().insert(key, LeftAside { folder, path: path.to_string(), by_name: false });
        }
        if let Some((place, path)) = crate::save_lock::told(self, path) {
            crate::job_log::left(&place, &path);
        }
    }

    /// Whether the original at `path` is remembered as `left_aside` (for the tests).
    #[cfg(test)]
    pub(crate) fn left_aside_remembered(&self, path: &str) -> bool {
        self.aside_key(path).is_some_and(|k| LEFT_ASIDE.lock().unwrap().contains_key(&k))
    }

    /// A listing of `dir` read, with its hidden files `leftovers`: the originals `left_aside` in
    /// it that it does not show are not hidden there (any longer), and are forgotten. The caller
    /// adds those still there first (`unlisted_aside`).
    pub(crate) fn seen_aside(&self, dir: &str, leftovers: &[File]) {
        if LEFT_ASIDE.lock().unwrap().is_empty() {
            return;
        }
        let Some(folder) = self.aside_key(dir) else { return };
        let shown: HashSet<String> = leftovers.iter().filter_map(|f| self.aside_key(&f.path)).collect();
        LEFT_ASIDE.lock().unwrap().retain(|key, left| left.folder != folder || shown.contains(key));
    }

    /// The originals `left_aside` in `dir` that its listing (`leftovers`, its hidden files) does
    /// not show, still there under their hidden name, each asked itself (`Store::there`): an FTP
    /// server may leave the hidden names out of its listings (vsftpd, `force_dot_files` off by
    /// default: D14 of 16/12), and such an original was forgotten and stayed hidden for good. For
    /// `recover`, which gives them their name back. Nothing to ask while none is remembered.
    pub(crate) async fn unlisted_aside(&self, dir: &str, leftovers: &[File]) -> Vec<File> {
        let Some(folder) = self.aside_key(dir).filter(|_| !LEFT_ASIDE.lock().unwrap().is_empty()) else { return Vec::new() };
        let shown: HashSet<String> = leftovers.iter().filter_map(|f| self.aside_key(&f.path)).collect();
        let asked: Vec<(String, bool)> = LEFT_ASIDE.lock().unwrap().iter().filter(|(key, left)| left.folder == folder && !shown.contains(*key)).map(|(_, left)| (left.path.clone(), left.by_name)).collect();
        let mut there = Vec::new();
        for (mut path, by_name) in asked {
            // A line does not say whether it was a folder. One is not asked for as a file too: a server may
            // answer for its size and date as well, and it was told twice.
            let folder = by_name && self.there(&format!("{path}/")).await;
            if folder {
                path.push('/');
            }
            // As a listing would tell it, for `quiet`.
            if by_name && !folder && let Ok(stamp) = self.stamp(&path).await {
                log!("aside: {path:?} of a window that is no more, not listed but there");
                there.push(File { path, size: stamp.size.unwrap_or(0), modified: stamp.modified });
            } else if folder || self.there(&path).await {
                log!("move: {path:?} left aside, not listed but there");
                there.push(File { path, size: 0, modified: String::new() });
            }
        }
        there
    }

    /// What `LEFT_ASIDE` remembers the item at `path` by: its `shared_key`, a folder's without its
    /// last "/".
    pub(crate) fn aside_key(&self, path: &str) -> Option<String> {
        let file = File { path: path.trim_end_matches('/').to_string(), size: 0, modified: String::new() };
        self.shared_key(&file, crate::devices::on_network)
    }

    /// Whether a save's new file `file` may be touched: at once where only this computer writes
    /// (a disk, a phone), on a server or a share of the network once it has stayed as it is
    /// (`settled`), or at once for an original this process left aside (`LEFT_ASIDE`).
    pub(crate) fn quiet(&self, file: &File, now: Instant) -> bool {
        let Some(key) = self.shared_key(file, on_share) else { return true };
        if self.aside_key(&file.path).is_some_and(|k| LEFT_ASIDE.lock().unwrap().get(&k).is_some_and(|left| !left.by_name)) {
            return true;
        }
        let mut seen = SEEN_NEW.lock().unwrap();
        let quiet = settled(&mut seen, &key, file, now);
        if quiet {
            seen.remove(&key);
        }
        quiet
    }

    /// What a save's new file `file` is remembered by (`quiet`) where other computers may write
    /// too: its server and its path, or its path on a share of the network mounted as a folder or
    /// a drive (`network`, audit F.10 of 27/11). `None` where only this computer writes (a disk,
    /// a phone).
    pub(super) fn shared_key(&self, file: &File, network: impl Fn(&std::path::Path) -> bool) -> Option<String> {
        // The server by its address, not by its connection: one dropped when the folder is left
        // and made anew when it is opened again is the same server.
        let server = match self {
            Store::Ftp(s) => s.place(),
            Store::Sftp(s) => s.place(),
            Store::Dal(_) => {
                let local = self.local_file(&file.path)?;
                return network(&local).then(|| format!("file {}", local.display()));
            }
            Store::Mtp(_) => return None,
        };
        Some(format!("{server} {}", file.path))
    }

    /// The whole new file `from`, left by a copy in place cut short, copied into `to` again. Only
    /// a local file is copied in place, if it may surely be so (`replace::in_place_there`): `None`, any other is left
    /// as it is. A folder of others may have those two names, and a link under one of them led the copy to a
    /// file of the user elsewhere (audit of 30/12, S30b.1).
    async fn copy_again(&self, from: &str, to: &str) -> Option<Result<(), Error>> {
        let (temp, real) = (self.local_file(from)?, self.local_file(to)?);
        let there = tokio::task::spawn_blocking(move || crate::replace::in_place_there(&temp, &real).then_some((temp, real))).await.ok()?;
        let Some((temp, real)) = there else {
            log!("recover {from:?}: not of a copy in place: left");
            return None;
        };
        let detail = |e: &dyn std::fmt::Display| ("error-detail", e.to_string());
        Some(tokio::task::spawn_blocking(move || crate::replace::copy_in_place(&temp, &real)).await.map_err(|e| detail(&e)).and_then(|r| r.map_err(|e| detail(&e))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit_family_1::{guard, own_folder};
    use crate::save_left::Goes;

    /// NLRACE: another save of the photo that starts while what the earlier one left is being read, its
    /// new file under the same hidden name: that file stays. In a process of its own, as where the
    /// originals go is told to the whole program.
    #[test]
    fn a_new_file_stays_when_a_save_starts_meanwhile() {
        if own_folder("trash::recover::tests::a_new_file_stays_when_a_save_starts_meanwhile") {
            return;
        }
        let root = guard().join("work");
        let (new, old) = (".a.jpg.eyecansee-new", ".a.jpg.eyecansee-old");
        std::fs::create_dir_all(root.join("p")).unwrap();
        // Made up: the photo is still its original, so nothing is in doubt.
        for (name, content) in [("a.jpg", "a"), (old, "a"), (new, "writing")] {
            std::fs::write(root.join("p").join(name), content).unwrap();
        }
        crate::save_left::set(Goes::Into(Deletion::Permanent));
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&root.to_string_lossy())).unwrap());
        let names = HashSet::from(["a.jpg", old, new].map(String::from));
        // One thread for the work on the files, kept busy until the other save has started.
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().max_blocking_threads(1).build().unwrap();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        rt.spawn_blocking(move || wait.recv());
        let gone = rt.block_on(async {
            let (path, mut cut_short) = (format!("p/{new}"), Vec::new());
            let mut left = Box::pin(op.new_left("p/", &path, "a.jpg", &names, &mut cut_short));
            assert!(futures_util::poll!(left.as_mut()).is_pending(), "nothing read before it goes");
            let save = crate::save_lock::saving(&op, vec!["p/a.jpg".into()]);
            drop(go);
            let gone = left.await;
            drop(save);
            gone
        });
        assert!(root.join("p").join(new).exists(), "the new file of the other save taken away: {gone:?}");
        assert_eq!(gone, None);
        // That save over, or closed by force: it goes, as before.
        assert_eq!(rt.block_on(op.new_left("p/", &format!("p/{new}"), "a.jpg", &names, &mut Vec::new())), Some(Ok(())));
        assert!(!root.join("p").join(new).exists());
    }
}
