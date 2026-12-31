//! The files of pictures, 3D models and drawings opened from a phone or a server, kept on this
//! computer (#313, #357). A file opened again is read from its copy when its folder's listing
//! gives it the size and the date it had when it was read: nothing is downloaded again (Piero,
//! 26/11/2026: a panorama of 45 MB). The saves of the editor and of the viewer read the copy too
//! (Piero, 23/11/2026: a picture of 213 MB downloaded again at the first save), but only one read
//! or checked in this session, of the size the file has now (audit E.6).
//! Choices (Fable, 23/11/2026, `notes/bozze/issue-editor-riscarica-originale.md`; Piero, 26/11/2026):
//! only phones, servers and gvfs mounts, never this computer's disks; in the cache folder, readable
//! only by the user, under names that say nothing; checked with SHA-256 when read back; dropped
//! when EyeCanSee writes to that file. They stay after EyeCanSee is closed, within the space chosen
//! in Options (`Settings::copies_bytes`), the least recently opened going first; the ones open now
//! and around them stay over it while they are open. Options > Thumbnails empties them.
//! More than one window (#130): each window reads the index again before each change, under a
//! lock, and writes it with its change; each marks in it the copies it has open (`held`), which
//! the others never remove to fit the space.

use std::any::Any;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};

use serde::{Deserialize, Serialize};

use crate::source::{Error, File, Store};

/// The copies most recently opened that stay over the space chosen while EyeCanSee is open: the
/// picture shown and its neighbours (`AROUND` on each side), and one more, which the saves read.
const OPEN: usize = 2 * crate::viewer::AROUND + 2;

/// The list of the copies in their folder, from the least recently opened.
const INDEX: &str = "copies.json";

/// A copy, as written in `INDEX`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Entry {
    /// The phone or server and the path (`key`).
    key: String,
    /// Its file in the folder.
    name: String,
    sha: [u8; 32],
    len: u64,
    /// The size and the date its folder's listing gave when it was read: listed so again, it is the
    /// same file. No date: never opened from the copy again (only the saves of this session read it).
    size: u64,
    modified: String,
    /// The windows that have it among the ones open now (`other_windows::id`, #130).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    held: Vec<String>,
}

struct Copy {
    entry: Entry,
    /// Read from its phone or server, or found the same as listed, in this session: only such a
    /// copy is read by the saves.
    checked: bool,
    /// The phone or server it was checked with, held weakly: once gone, not read by the saves.
    owner: Option<Weak<dyn Any + Send + Sync>>,
}

/// The copies in `dir`, from the least recently opened, and the space they can take.
struct Copies {
    dir: PathBuf,
    list: Vec<Copy>,
    limit: u64,
    /// This window (`other_windows::id`).
    me: String,
}

static COPIES: Mutex<Option<Copies>> = Mutex::new(None);

/// Space for the copies until Options says (`set_limit`): 2 GB.
const LIMIT: u64 = 2 << 30;

/// The lock of the index, beside it: one window at a time reads and writes it (#130).
const LOCK: &str = "copies.lock";

/// `f` on the copies, read from their folder at the first call, then the index read again as the
/// other windows left it, all under its lock (#130); `None` without a cache folder.
fn with<R>(f: impl FnOnce(&mut Copies) -> R) -> Option<R> {
    let mut copies = COPIES.lock().unwrap();
    if copies.is_none() {
        *copies = Some(Copies::open(folder()?, LIMIT));
    }
    let copies = copies.as_mut()?;
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(copies.dir.join(LOCK));
    let _locked = lock.as_ref().ok().filter(|f| f.lock().is_ok());
    copies.sync();
    Some(f(copies))
}

/// Which copy is `path` of `op`: `None` on this computer's disks, where reading again costs
/// nothing. A phone by its serial, a server by its address, user and port: the same after
/// EyeCanSee is opened again.
fn key(op: &Store, path: &str) -> Option<String> {
    let who = match op {
        Store::Dal(dal) if dal.info().scheme() == "fs" && !op.gvfs(path) => return None,
        Store::Dal(dal) => format!("{}:{}{}", dal.info().scheme(), dal.info().name(), dal.info().root()),
        Store::Mtp(phone) => format!("mtp:{}", phone.serial()),
        Store::Sftp(server) => server.place(),
        Store::Ftp(server) => server.place(),
    };
    Some(format!("{who}\0{path}"))
}

/// The phone or server of `op`, held weakly.
fn owner(op: &Store) -> Option<Weak<dyn Any + Send + Sync>> {
    let held: Arc<dyn Any + Send + Sync> = match op {
        Store::Dal(_) => return None,
        Store::Mtp(phone) => phone.clone(),
        Store::Sftp(server) => server.clone(),
        Store::Ftp(server) => server.clone(),
    };
    Some(Arc::downgrade(&held))
}

fn sha256(data: &[u8]) -> [u8; 32] {
    ring::digest::digest(&ring::digest::SHA256, data).as_ref().try_into().expect("32 bytes")
}

/// The folder of the copies, inside the cache folder; only the user can open it.
fn folder() -> Option<PathBuf> {
    let dir = crate::thumbcache::cache_dir()?.join("open");
    std::fs::create_dir_all(&dir).ok()?;
    private(&dir);
    Some(dir)
}

/// The folder `dir` for the user only, and writable: made read-only meanwhile, no copy could be
/// kept nor removed.
pub(crate) fn private(dir: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// Whether `name` is one `write` gives: the index is a file anyone can change, and a name of another
/// kind could lead out of the folder, to a file that would be removed (audit N46.4).
fn ours(name: &str) -> bool {
    name.len() == 16 && name.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Copies {
    /// The copies listed in `dir`'s index whose file is there, whole.
    fn open(dir: PathBuf, limit: u64) -> Self {
        let entries: Vec<Entry> = std::fs::read(dir.join(INDEX)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let whole = |e: &Entry| std::fs::metadata(dir.join(&e.name)).is_ok_and(|m| m.len() == e.len);
        let list = entries.into_iter().filter(|e| ours(&e.name) && whole(e)).map(|entry| Copy { entry, checked: false, owner: None }).collect();
        Copies { dir, list, limit, me: crate::other_windows::id().to_string() }
    }

    /// The list as the index has it now: another window may have changed it (#130). What this
    /// window knows of each copy (checked, its phone or server) stays; a copy no longer in the
    /// index was removed by the other window, and one whose file is gone (removed by hand, audit
    /// N46.5) is none. An index that cannot be read leaves the list as it is.
    fn sync(&mut self) {
        let entries: Vec<Entry> = match std::fs::read(self.dir.join(INDEX)) {
            Ok(b) => match serde_json::from_slice(&b) {
                Ok(entries) => entries,
                Err(_) => return,
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(_) => return,
        };
        let mut known = std::mem::take(&mut self.list);
        let gone = |e: &Entry| self.dir.join(&e.name).symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
        self.list = entries
            .into_iter()
            .filter(|e| ours(&e.name) && !gone(e))
            .map(|entry| match known.iter().position(|c| c.entry.key == entry.key && c.entry.name == entry.name) {
                Some(at) => {
                    let c = known.swap_remove(at);
                    Copy { entry, checked: c.checked, owner: c.owner }
                }
                None => Copy { entry, checked: false, owner: None },
            })
            .collect();
    }

    /// This window holds the `OPEN` copies it opened most recently, and no others (#130).
    fn hold_recent(&mut self) {
        let mut n = 0;
        for c in self.list.iter_mut().rev() {
            let held = c.entry.held.contains(&self.me);
            if c.checked && n < OPEN {
                n += 1;
                if !held {
                    c.entry.held.push(self.me.clone());
                }
            } else if held {
                c.entry.held.retain(|h| *h != self.me);
            }
        }
    }

    /// Held by a window, this one or another: not removed to fit the space.
    fn held(&self, at: usize) -> bool {
        !self.list[at].entry.held.is_empty()
    }

    /// The index written aside, then renamed. Where the folder takes no new file, in place: an
    /// index left as it was lists again, with their dates, the copies emptied (COPRO, 23/12).
    fn save(&self) {
        let entries: Vec<&Entry> = self.list.iter().map(|c| &c.entry).collect();
        let (index, new) = (self.dir.join(INDEX), self.dir.join(format!("{INDEX}.new")));
        let _ = std::fs::remove_file(&new);
        let json = serde_json::to_vec(&entries).unwrap_or_default();
        let written = crate::temp_file::new_private(&new)
            .and_then(|mut f| std::io::Write::write_all(&mut f, &json))
            .and_then(|()| std::fs::rename(&new, &index))
            .or_else(|e| if e.kind() == std::io::ErrorKind::PermissionDenied { std::fs::write(&index, &json) } else { Err(e) });
        if let Err(e) = written {
            log!("open copies: index not written: {e}");
        }
    }

    fn remove(&mut self, at: usize) {
        let c = self.list.remove(at);
        let _ = std::fs::remove_file(self.dir.join(&c.entry.name));
    }

    /// The least recently opened go until the copies fit the space, except the `open` most
    /// recent ones; first any larger than the space.
    /// Those a window holds stay (#130): its `OPEN` most recent, over the space while it is open.
    fn trim(&mut self, open: usize) {
        // One larger than the whole space would take every other along: it goes alone.
        for at in (0..self.list.len().saturating_sub(open)).rev() {
            if self.list[at].entry.len > self.limit && !self.held(at) {
                self.remove(at);
            }
        }
        let mut total: u64 = self.list.iter().map(|c| c.entry.len).sum();
        let mut at = 0;
        while total > self.limit && at < self.list.len().saturating_sub(open) {
            if self.held(at) {
                at += 1;
                continue;
            }
            total -= self.list[at].entry.len;
            self.remove(at);
        }
    }

    fn forget(&mut self, key: &str) {
        // A folder takes what is in it along.
        let gone = |c: &Copy| c.entry.key == key || (key.ends_with('/') && c.entry.key.starts_with(key));
        while let Some(at) = self.list.iter().position(gone) {
            self.remove(at);
        }
    }

    /// `bytes`, read now from the phone or server, kept as the copy of `key` (`write`, then `add`).
    #[cfg(test)]
    fn keep(&mut self, key: String, bytes: &[u8], listed: Option<&File>, owner: Option<Weak<dyn Any + Send + Sync>>) {
        if let Some(name) = write(&self.dir, bytes) {
            self.add(key, (name, sha256(bytes), bytes.len() as u64), listed, owner);
        }
    }

    /// The file `name` (with its SHA-256 and length), just written, as the copy of `key`, in place
    /// of an older one, with the size and date `listed` gave if they are the file's.
    fn add(&mut self, key: String, (name, sha, len): (String, [u8; 32], u64), listed: Option<&File>, owner: Option<Weak<dyn Any + Send + Sync>>) {
        self.forget(&key);
        // Listed with another size, the file changed between the listing and the read.
        let modified = listed.filter(|f| f.size == len).map(|f| f.modified.clone()).unwrap_or_default();
        let entry = Entry { key, name, sha, len, size: len, modified, held: Vec::new() };
        self.list.push(Copy { entry, checked: true, owner });
        self.hold_recent();
        self.trim(OPEN);
        self.save();
    }

    /// The copy of `key` when `listed` is the file it was read from: its file and SHA-256; else
    /// that copy is dropped (it is not that file any more).
    fn same(&mut self, key: &str, listed: &File) -> Option<(PathBuf, [u8; 32])> {
        let at = self.list.iter().position(|c| c.entry.key == key)?;
        let e = &self.list[at].entry;
        if e.modified.is_empty() || e.modified != listed.modified || e.size != listed.size {
            self.remove(at);
            self.save();
            return None;
        }
        Some((self.dir.join(&e.name), e.sha))
    }

    /// The copy of `key` opened now: checked with `owner`, the most recent. By its key: between
    /// `same` and this the list may have moved (the viewer reads two files at once).
    fn opened(&mut self, key: &str, owner: Option<Weak<dyn Any + Send + Sync>>) {
        let Some(at) = self.list.iter().position(|c| c.entry.key == key) else { return };
        let mut c = self.list.remove(at);
        (c.checked, c.owner) = (true, owner);
        self.list.push(c);
        self.hold_recent();
        self.save();
    }

    /// At start: the copies without a date, and the files of the folder not in the list (left by a
    /// copy of EyeCanSee closed by force, or by a version before 0.79), removed. Not fitted to the
    /// space yet: Options are read after (`set_limit`); the next copy and the exit fit them.
    /// Run only with no other window open (`other_windows::alone`): what windows closed by force
    /// held is let go.
    fn tidy(&mut self) {
        for c in &mut self.list {
            c.entry.held.clear();
        }
        self.drop_undated();
        let names: std::collections::HashSet<&str> = self.list.iter().map(|c| c.entry.name.as_str()).collect();
        if let Ok(read) = std::fs::read_dir(&self.dir) {
            for e in read.flatten() {
                let name = e.file_name();
                let name = name.to_string_lossy();
                if name != INDEX && name != LOCK && !names.contains(name.as_ref()) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        self.save();
    }

    /// At exit: the copies that can never be opened again removed, and the ones open now fit the
    /// space too; those another window holds stay, and this one lets its own go (#130).
    fn close(&mut self) {
        for c in &mut self.list {
            c.entry.held.retain(|h| *h != self.me);
        }
        self.drop_undated();
        self.trim(0);
        self.save();
    }

    /// The copies without a date: never opened again. One that cannot be removed stays listed, so
    /// that it is still counted (COPRO, 23/12: after a restart the question said 0).
    fn drop_undated(&mut self) {
        let mut at = 0;
        while at < self.list.len() {
            // One another window holds is still read by its saves (#130; at exit this window has
            // let its own go).
            let e = &self.list[at].entry;
            let gone = || {
                let file = self.dir.join(&e.name);
                std::fs::remove_file(&file).is_ok() || file.symlink_metadata().is_err()
            };
            if e.modified.is_empty() && !self.held(at) && gone() {
                self.list.remove(at);
            } else {
                at += 1;
            }
        }
    }

    /// All removed; the line for the log (`temp_file::remove_in`), `None` when there were none.
    /// One that could not be removed stays listed, so that the next question counts it (CDZ: it
    /// said 0 copies), but as never to open again: of no file (its file opened again gets a copy of
    /// its own), undated, unchecked, held by none (`drop_undated` at the exit and at the start tries
    /// it again).
    fn empty(&mut self) -> Option<String> {
        private(&self.dir);
        let names: std::collections::HashSet<String> = self.list.iter().map(|c| c.entry.name.clone()).collect();
        let line = crate::temp_file::remove_in(&self.dir, "options: copies of files from phones and servers", |name| names.contains(name));
        self.list.retain(|c| self.dir.join(&c.entry.name).symlink_metadata().is_ok());
        for c in &mut self.list {
            c.entry.key.clear();
            (c.entry.modified, c.entry.held, c.checked, c.owner) = (String::new(), Vec::new(), false, None);
        }
        self.save();
        line
    }

    fn stats(&self) -> (u64, u64) {
        (self.list.len() as u64, self.list.iter().map(|c| c.entry.len).sum())
    }
}

/// `bytes` in a new file of `dir`, under a name that says nothing; `None` when it cannot be
/// written (a full disk): nothing is said, the file is read from its source again.
fn write(dir: &std::path::Path, bytes: &[u8]) -> Option<String> {
    let n = std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), bytes.len());
    let name = format!("{n:016x}");
    let file = dir.join(&name);
    // ponytail: written before the picture is decoded (about 0.2 s for 200 MB on a disk of today).
    match crate::temp_file::new_private(&file).and_then(|mut f| std::io::Write::write_all(&mut f, bytes)) {
        Ok(()) => Some(name),
        Err(e) => {
            let _ = std::fs::remove_file(&file);
            log!("open copy not kept: {e}");
            None
        }
    }
}

/// The viewer read `bytes` of `path` whole (`listed`: as its folder's listing gives it): kept, in
/// place of an older copy of it. Written and summed outside the lock: the Options window asks
/// for `stats` meanwhile.
pub(crate) fn keep(op: &Store, path: &str, bytes: &[u8], listed: Option<&File>) {
    let (Some(key), Some(dir)) = (key(op, path), folder()) else { return };
    let Some(name) = write(&dir, bytes) else { return };
    let file = (name, sha256(bytes), bytes.len() as u64);
    with(|c| c.add(key, file, listed.filter(|f| f.path == path), owner(op)));
}

/// The bytes of the file `listed` from the copy on this computer, when it is the file it was
/// read from (the same size and date in the listing) and the copy is whole; nothing is asked
/// of the phone or the server.
pub(crate) fn reuse(op: &Store, listed: &File) -> Option<Vec<u8>> {
    let key = key(op, &listed.path)?;
    let (file, sha) = with(|c| c.same(&key, listed)).flatten()?;
    match std::fs::read(&file) {
        Ok(bytes) if sha256(&bytes) == sha => {
            log!("{:?} opened from its copy on this computer", listed.path);
            with(|c| c.opened(&key, owner(op)));
            Some(bytes)
        }
        _ => {
            log!("open copy of {:?} not used: not whole", listed.path);
            forget(op, &listed.path);
            None
        }
    }
}

/// The bytes of `path`: from the copy kept on this computer when it is there and whole, else from
/// its source.
pub(crate) async fn read(op: &Store, path: &str) -> Result<Vec<u8>, Error> {
    if let Some(bytes) = kept(op, path).await {
        return Ok(bytes);
    }
    op.read(path).await
}

/// For the saves: the copy of `path`, if read or checked in this session, still what was written,
/// and of the size the file has now on its phone or server, which is asked (else dropped); nor one
/// whose file has another date than it was listed with (`Store::redated`: only where that is sure).
/// One not used is read from there again: a date taken for another costs that, never a question.
pub(crate) async fn kept(op: &Store, path: &str) -> Option<Vec<u8>> {
    let key = key(op, path)?;
    let (file, sha, len, modified, gone) = with(|copies| {
        let c = copies.list.iter().find(|c| c.entry.key == key && c.checked)?;
        Some((copies.dir.join(&c.entry.name), c.entry.sha, c.entry.len, c.entry.modified.clone(), c.owner.as_ref().is_some_and(|o| o.strong_count() == 0)))
    })
    .flatten()?;
    let now = if gone {
        None
    } else {
        // Not known for now (a server without the command, the connection down): not used, kept.
        match op.size(path).await {
            Ok(now) => Some(now),
            Err(e) => {
                log!("open copy of {path:?} not used: its size not asked ({e:?})");
                return None;
            }
        }
    };
    let redated = now == Some(len) && op.redated(path, &modified).await;
    match std::fs::read(&file) {
        Ok(bytes) if now == Some(len) && !redated && sha256(&bytes) == sha => {
            log!("{path:?} read from its open copy on this computer");
            Some(bytes)
        }
        _ => {
            log!("open copy of {path:?} not used: the file is not the one read (size {now:?}, was {len}; another date: {redated})");
            with(|c| c.forget(&key));
            None
        }
    }
}

/// EyeCanSee writes to `path` (a save, a turn, a rename, a move, a delete; a folder ends in "/"):
/// its copy is no longer the file.
pub(crate) fn forget(op: &Store, path: &str) {
    if let Some(key) = key(op, path) {
        with(|c| {
            c.forget(&key);
            c.save();
        });
    }
}

/// The space chosen in Options, in bytes: the copies are fitted to it at the next one kept and
/// when EyeCanSee closes, not while the number is being changed.
pub(crate) fn set_limit(bytes: u64) {
    with(|c| c.limit = bytes);
}

/// At start (after `single::start`, not with `EYECANSEE_MULTI`): what a copy of EyeCanSee closed by
/// force left in the folder removed.
pub(crate) fn tidy() {
    with(Copies::tidy);
}

/// At exit: the copies open now fit the space too (`Copies::close`).
pub(crate) fn at_exit() {
    with(Copies::close);
}

/// Options > Thumbnails, Empty the copies: all removed, and the line for the log.
pub(crate) fn empty() -> Option<String> {
    with(Copies::empty).flatten()
}

/// How many copies there are, and their bytes.
pub(crate) fn stats() -> (u64, u64) {
    with(|c| c.stats()).unwrap_or((0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::File;
    use crate::view_memory::{Use, read as view};

    fn jpeg(w: u32, h: u32) -> Vec<u8> {
        let mut b = Vec::new();
        image::DynamicImage::new_rgb8(w, h).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Jpeg).unwrap();
        b
    }

    /// A store that is not this computer's disk (as a phone or a server), with `bytes` at `path`.
    fn remote(path: &str, bytes: &[u8]) -> (opendal::Operator, Store, tokio::runtime::Runtime) {
        let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(dal.write(path, bytes.to_vec())).unwrap();
        (dal.clone(), Store::Dal(dal), rt)
    }

    fn listed(path: &str, size: usize, modified: &str) -> File {
        File { path: path.into(), size: size as u64, modified: modified.into() }
    }

    /// A file opened again, listed with the size and date it had, is read from its copy on this
    /// computer: nothing is read from the phone or the server, not even when the file is gone
    /// from there meanwhile (#357, Piero: a panorama of 45 MB downloaded again).
    #[test]
    fn an_unchanged_file_opens_from_the_copy() {
        let (path, bytes) = ("dcim/again-357.jpg", jpeg(64, 48));
        let (dal, op, rt) = remote(path, &bytes);
        let f = listed(path, bytes.len(), "2026-11-30T10:00:00Z");
        rt.block_on(view(&op, path, Some(&f), Use::View, false)).unwrap();
        rt.block_on(dal.delete(path)).unwrap();
        crate::source::BYTES_READ.with(|n| n.set(0));
        let again = rt.block_on(view(&op, path, Some(&f), Use::View, false)).expect("not read from the copy");
        assert_eq!(again, bytes);
        assert_eq!(crate::source::BYTES_READ.with(std::cell::Cell::get), 0, "read again from the phone or the server");
    }

    /// Listed with another size or another date, the file is read again from its source, and the
    /// copy follows it.
    #[test]
    fn a_changed_file_is_read_again() {
        let path = "dcim/changed-357.jpg";
        let (old, new) = (jpeg(64, 48), jpeg(32, 16));
        let (dal, op, rt) = remote(path, &old);
        rt.block_on(view(&op, path, Some(&listed(path, old.len(), "2026-11-30T10:00:00Z")), Use::View, false)).unwrap();
        rt.block_on(dal.write(path, new.clone())).unwrap();
        let f = listed(path, new.len(), "2026-11-30T10:05:00Z");
        assert_eq!(rt.block_on(view(&op, path, Some(&f), Use::View, false)).unwrap(), new, "the copy of before");
        // Same size, another date: read again too.
        let same_size = jpeg(64, 48);
        rt.block_on(dal.write(path, same_size.clone())).unwrap();
        crate::source::BYTES_READ.with(|n| n.set(0));
        rt.block_on(view(&op, path, Some(&listed(path, new.len(), "2026-11-30T10:09:00Z")), Use::View, false)).unwrap();
        assert!(crate::source::BYTES_READ.with(std::cell::Cell::get) > 0, "a file with another date not read again");
    }

    /// Audit 24/12, D286: the file of a phone changed by another program while it is open, its size
    /// the same: its date tells, and a save is not made over it. One only touched is read again,
    /// and is the same; one whose date was not known when it was opened goes by its size, as before.
    /// On mtp-rs's virtual phone.
    #[test]
    fn a_phone_file_of_another_date_is_not_its_copy() {
        use crate::save_back::pages::still;
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (before, other) = (jpeg(64, 48), jpeg(64, 48).into_iter().rev().collect::<Vec<_>>());
        let root = std::env::temp_dir().join(format!("eyecansee-copies-dated-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("DCIM")).unwrap();
        let put = |bytes: &[u8], secs: u64| {
            std::fs::write(root.join("DCIM/a.jpg"), bytes).unwrap();
            let file = std::fs::File::options().write(true).open(root.join("DCIM/a.jpg")).unwrap();
            file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_767_225_601 + secs)).unwrap();
        };
        put(&before, 0);
        let serial = format!("eyecansee-test-dated-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let op = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
        let path = "Internal storage/DCIM/a.jpg";
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let open = |dated: bool| {
            forget(&op, path);
            let f = rt.block_on(op.list("Internal storage/DCIM/")).unwrap().files.into_iter().find(|f| f.path == path).unwrap();
            rt.block_on(view(&op, path, dated.then_some(&f), Use::View, true)).unwrap_or_else(|_| panic!("not opened"));
            rt.block_on(kept(&op, path)).is_some()
        };
        let same = || rt.block_on(still(&op, path, sha256(&before))).unwrap();
        let mut got = Vec::new();
        for dated in [true, false] {
            for (bytes, name) in [(&other, "changed"), (&before, "touched")] {
                put(&before, 0);
                let copied = open(dated);
                put(bytes, 100);
                got.push((name, dated, copied, same()));
            }
        }
        forget(&op, path);
        drop((op, rt));
        unregister_virtual_device(device.location_id);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(got, [("changed", true, true, false), ("touched", true, true, true), ("changed", false, true, true), ("touched", false, true, true)], "(what, dated, its copy read, said to be the same)");
    }

    /// The same on an FTP server, whose listing (MLSD) and MLST write one date in two ways: the
    /// copy of a file not touched is read; not with another date; one to the minute, as LIST gives
    /// it, says nothing. Server: `ftp::tests::fake`, `/dup-big/`.
    #[test]
    fn an_ftp_date_is_compared_when_it_can_be() {
        let (target, _) = crate::ftp::tests::fake::start();
        let (op, path) = (Store::Ftp(crate::ftp::Server::shared(target)), "dup-big/photo.jpg");
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let f = rt.block_on(op.list("dup-big/")).unwrap().files.into_iter().find(|f| f.path == path).unwrap();
        let date: i64 = f.modified.parse().unwrap();
        for (modified, read) in [(date, true), (date + 1, false), (date - date % 60, true)] {
            let f = listed(path, f.size as usize, &modified.to_string());
            rt.block_on(view(&op, path, Some(&f), Use::View, true)).unwrap_or_else(|_| panic!("not opened"));
            assert_eq!(rt.block_on(kept(&op, path)).is_some(), read, "listed as {modified}, {date} now");
        }
        forget(&op, path);
    }

    /// Copies in a folder of their own (the common one is the other tests'), up to `limit` bytes.
    fn copies(name: &str, limit: u64) -> Copies {
        let dir = std::env::temp_dir().join(format!("eyecansee-copies-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Copies::open(dir, limit)
    }

    fn file(n: u8) -> (String, File) {
        let path = format!("dcim/{n}.jpg");
        (format!("phone\0{path}"), listed(&path, 10, "2026-11-30T10:00:00Z"))
    }

    fn keys(c: &Copies) -> Vec<String> {
        c.list.iter().map(|c| c.entry.key.clone()).collect()
    }

    /// Past the space chosen, the copies least recently opened go first; one opened again is
    /// among the most recent. The `OPEN` most recent (the picture shown and its neighbours) stay
    /// over it while EyeCanSee is open, as one larger than the space: the saves read them.
    #[test]
    fn the_limit_removes_the_least_recently_opened() {
        let mut c = copies("limit", 25);
        let n = OPEN as u8 + 1;
        for n in 1..=n {
            let (key, f) = file(n);
            c.keep(key, &[n; 10], Some(&f), None);
        }
        assert_eq!(keys(&c), (2..=n).map(|n| file(n).0).collect::<Vec<_>>(), "not the least recently opened removed");
        let (key2, f2) = file(2);
        c.same(&key2, &f2).unwrap();
        c.opened(&key2, None);
        let (key, f) = file(n + 1);
        c.keep(key, &[0; 30], Some(&listed(&f.path, 30, "2026-11-30T10:00:00Z")), None);
        let now = keys(&c);
        assert!(now.contains(&key2) && !now.contains(&file(3).0), "the copy opened again removed before an older one");
        assert_eq!(std::fs::read_dir(&c.dir).unwrap().count(), OPEN + 1, "the files of the copies removed left there");
        // When EyeCanSee closes the space holds for all: the newest, larger than it, goes, and
        // the most recent that fit stay.
        c.close();
        assert_eq!(keys(&c), [file(n).0, key2], "not within the space after closing");
        let _ = std::fs::remove_dir_all(&c.dir);
    }

    /// EyeCanSee opened again finds the copies, and opens one listed the same from it. The saves
    /// do not read it until it is opened again (they need it checked in this session); a copy
    /// without a date never stays; files no copy lists are removed.
    #[test]
    fn copies_found_again_after_a_restart() {
        let mut c = copies("restart", 1 << 20);
        let (key1, f1) = file(1);
        c.keep(key1.clone(), &[1; 10], Some(&f1), None);
        let (key2, _) = file(2);
        c.keep(key2, &[2; 10], None, None);
        std::fs::write(c.dir.join("1234-00000000000000ff"), b"left by a copy closed by force").unwrap();
        c.close();
        let dir = c.dir.clone();
        drop(c);
        let mut c = Copies::open(dir.clone(), 1 << 20);
        c.tidy();
        assert_eq!(keys(&c), std::slice::from_ref(&key1), "not found again, or the copy without a date kept");
        assert!(!c.list[0].checked, "a copy of before read by the saves without a check");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "the file left over not removed");
        let (file, sha) = c.same(&key1, &f1).expect("not opened from the copy");
        assert_eq!(sha256(&std::fs::read(file).unwrap()), sha);
        c.opened(&key1, None);
        assert!(c.list[0].checked);
        // Listed with another date: the copy goes.
        assert!(c.same(&key1, &listed(&f1.path, 10, "2026-11-30T11:00:00Z")).is_none());
        assert!(c.list.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two copies opened at once (the picture shown and a neighbour), each checked against its
    /// listing before either is marked opened: both are checked, for the saves, and the most
    /// recent, whatever the list did in between.
    #[test]
    fn two_copies_opened_at_once_are_both_checked() {
        let mut c = copies("two", 1 << 20);
        for n in 1..=3 {
            let (key, f) = file(n);
            c.keep(key, &[n; 10], Some(&f), None);
        }
        let dir = c.dir.clone();
        let mut c = Copies::open(dir.clone(), 1 << 20);
        let ((key1, f1), (key2, f2)) = (file(1), file(2));
        assert!(c.same(&key1, &f1).is_some() && c.same(&key2, &f2).is_some());
        c.opened(&key1, None);
        c.opened(&key2, None);
        assert_eq!(keys(&c), [file(3).0, key1, key2], "not the most recent");
        assert!(c.list[1].checked && c.list[2].checked, "a copy opened not checked: its save downloads it again");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #130: two windows on the same copies. Each reads the index again before a change, so
    /// neither undoes the other's; the copies one has open stay while the other fits the space,
    /// and go once it has closed.
    #[test]
    fn two_windows_share_the_copies() {
        let mut a = copies("two-windows", 25);
        let dir = a.dir.clone();
        let mut b = Copies::open(dir.clone(), 25);
        b.me = "other window".into();
        let (key1, f1) = file(1);
        a.keep(key1.clone(), &[1; 10], Some(&f1), None);
        b.sync();
        for n in 2..=OPEN as u8 + 3 {
            let (key, f) = file(n);
            b.keep(key, &[n; 10], Some(&f), None);
        }
        a.sync();
        assert!(keys(&a).contains(&key1), "the copy open in the other window removed to fit the space");
        assert_eq!(keys(&a).len(), OPEN + 1, "{:?}", keys(&a));
        // Over the space while both are open: each keeps what it has open.
        let (key9, f9) = file(90);
        a.keep(key9.clone(), &[9; 10], Some(&f9), None);
        b.sync();
        assert!(keys(&b).contains(&key9), "a copy kept by the other window lost from the index");
        a.close();
        b.sync();
        b.close();
        let mut again = Copies::open(dir.clone(), 25);
        again.sync();
        assert_eq!(keys(&again).len(), 2, "not within the space once both closed: {:?}", keys(&again));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Empty removes every copy and its file; a folder written to takes its copies along.
    /// The log says how many went and how many did not, with why: "emptied" was written before
    /// trying. A folder is not removed as a file, on any system.
    #[test]
    fn the_log_tells_what_stayed_after_emptying() {
        let mut c = copies("empty-said", 1 << 20);
        let nothing = c.empty();
        for n in 1..=2 {
            let (key, f) = file(n);
            c.keep(key, &[n; 10], Some(&f), None);
        }
        let name = c.list[0].entry.name.clone();
        let stays = c.dir.join(&name);
        std::fs::remove_file(&stays).unwrap();
        std::fs::create_dir(&stays).unwrap();
        let why = std::fs::remove_file(&stays).unwrap_err();
        let said = c.empty();
        let _ = std::fs::remove_dir_all(&c.dir);
        assert_eq!(nothing, None);
        assert_eq!(said, Some(format!("options: copies of files from phones and servers: 1 removed, 1 not removed; {why}: {name}")));
    }

    /// CDZ (14/12): a copy that could not be removed stays in the list, so the next question of
    /// Options > "Delete the copies…" counts it (it said 0 copies) and a second Empty tries it
    /// again; but without its date and unchecked, as one never to open again: neither the viewer
    /// (`same`) nor the saves (`kept`) read it, and the exit (as the start) tries to remove it again.
    #[test]
    fn a_copy_that_stayed_is_still_counted() {
        let mut c = copies("empty-stayed", 1 << 20);
        for n in 1..=2 {
            let (key, f) = file(n);
            c.keep(key, &[n; 10], Some(&f), None);
        }
        let stuck = c.list[0].entry.name.clone();
        // A folder with the copy's name: no system removes it as a file.
        let path = c.dir.join(&stuck);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        c.empty();
        // As `stats` does it: the index read again first.
        c.sync();
        let after = c.stats();
        let left: Vec<_> = c.list.iter().map(|c| (c.entry.name.clone(), c.entry.modified.is_empty(), c.checked, c.entry.held.is_empty())).collect();
        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, [1; 10]).unwrap();
        c.close();
        let (closed, there) = (c.stats(), path.exists());
        let _ = std::fs::remove_dir_all(&c.dir);
        assert_eq!(after, (1, 10), "the copy left on the disk not counted");
        assert_eq!(left, [(stuck, true, false, true)], "(name, undated, checked, held by none)");
        assert_eq!((closed, there), ((0, 0), false), "at exit the copy left not removed");
    }

    /// COPRO (23/12): the folder of the copies made read-only while EyeCanSee is open: Empty makes
    /// it writable again, as each copy kept does, and removes them. Neither the copies nor the
    /// index could be changed, and the copies "deleted" were opened again.
    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_is_emptied() {
        use std::os::unix::fs::PermissionsExt;
        crate::test_skip::as_a_user();
        let mut c = copies("empty-read-only", 1 << 20);
        for n in 1..=2 {
            let (key, f) = file(n);
            c.keep(key, &[n; 10], Some(&f), None);
        }
        std::fs::set_permissions(&c.dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        c.empty();
        c.sync();
        let (after, files) = (c.stats(), std::fs::read_dir(&c.dir).unwrap().count());
        std::fs::set_permissions(&c.dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let _ = std::fs::remove_dir_all(&c.dir);
        assert_eq!((after, files), ((0, 0), 1), "(copies counted, their bytes), files with the index");
    }

    /// COPRO (23/12): where the folder takes no new file (its permissions not the user's to change),
    /// the index is written in place: what Empty says of the copies that stayed is not lost.
    #[cfg(unix)]
    #[test]
    fn the_index_is_written_in_a_folder_that_takes_no_new_file() {
        use std::os::unix::fs::PermissionsExt;
        crate::test_skip::as_a_user();
        let mut c = copies("index-in-place", 1 << 20);
        let (key, f) = file(1);
        c.keep(key.clone(), &[1; 10], Some(&f), None);
        std::fs::set_permissions(&c.dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        c.list[0].entry.modified.clear();
        c.save();
        let mut again = Copies::open(c.dir.clone(), 1 << 20);
        let (counted, opened) = (again.stats(), again.same(&key, &f).is_some());
        std::fs::set_permissions(&c.dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let _ = std::fs::remove_dir_all(&c.dir);
        assert_eq!((counted, opened), ((1, 10), false), "the copy without a date opened again");
    }

    /// COPRO (23/12): a copy that cannot be removed is counted as long as it is on the disk: also
    /// once its file is opened again from its phone or server, and after a restart (it said 0).
    #[test]
    fn a_copy_that_stays_is_counted_until_it_goes() {
        let mut c = copies("stays-counted", 1 << 20);
        let (key, f) = file(1);
        c.keep(key.clone(), &[1; 10], Some(&f), None);
        // A folder with the copy's name: no system removes it as a file.
        let path = c.dir.join(&c.list[0].entry.name);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        c.empty();
        c.sync();
        let opened = c.same(&key, &f).is_some();
        c.keep(key.clone(), &[2; 5], Some(&listed(&f.path, 5, &f.modified)), None);
        c.sync();
        let reopened = c.stats();
        c.close();
        // The start: the list as the index has it (`with`).
        let mut c = Copies { dir: c.dir.clone(), list: Vec::new(), limit: 1 << 20, me: c.me.clone() };
        c.sync();
        c.tidy();
        c.sync();
        let restarted = c.stats();
        std::fs::remove_dir(&path).unwrap();
        c.close();
        let gone = c.stats();
        let _ = std::fs::remove_dir_all(&c.dir);
        assert!(!opened, "a copy deleted opened again");
        assert_eq!((reopened, restarted, gone), ((2, 15), (2, 15), (1, 5)), "opened again from the server, after a restart, once it can go");
    }

    /// Audit N46.4: the index is a file anyone can change: an entry whose name is not one the program
    /// gives (16 hexadecimal digits) leads nowhere, and what it names is not removed.
    #[test]
    fn a_name_of_another_kind_in_the_index_is_not_followed() {
        let mut c = copies("names", 1 << 20);
        let outside = c.dir.with_extension("outside");
        std::fs::write(&outside, b"made up").unwrap();
        let (key, f) = file(1);
        c.keep(key.clone(), &[1; 7], Some(&f), None);
        let entry = c.list[0].entry.clone();
        let name = |name: String| Entry { key: format!("{key}{name}"), name, modified: String::new(), ..entry.clone() };
        let beside = outside.file_name().unwrap().to_string_lossy().into_owned();
        let bad = [format!("../{beside}"), outside.to_string_lossy().into_owned(), INDEX.into(), String::new()];
        let entries: Vec<Entry> = bad.into_iter().map(name).chain([entry.clone()]).collect();
        let index = serde_json::to_vec(&entries).unwrap();
        std::fs::write(c.dir.join(INDEX), &index).unwrap();
        c.sync();
        let synced = keys(&c);
        std::fs::write(c.dir.join(INDEX), &index).unwrap();
        let mut c = Copies::open(c.dir.clone(), 1 << 20);
        let opened = keys(&c);
        c.tidy();
        c.close();
        let there = outside.exists();
        let _ = (std::fs::remove_file(&outside), std::fs::remove_dir_all(&c.dir));
        assert_eq!((synced, opened, there), (vec![key.clone()], vec![key], true));
    }

    /// Audit N46.5: the copies removed by hand (or by a program that cleans caches) are no longer
    /// counted: the question said so many copies that were not there.
    #[test]
    fn copies_removed_by_hand_are_not_counted() {
        let mut c = copies("by-hand", 1 << 20);
        for n in 1..=2 {
            let (key, f) = file(n);
            c.keep(key, &[n; 10], Some(&f), None);
        }
        for c2 in &c.list {
            std::fs::remove_file(c.dir.join(&c2.entry.name)).unwrap();
        }
        c.sync();
        let open = c.stats();
        let mut again = Copies::open(c.dir.clone(), 1 << 20);
        again.sync();
        let after = again.stats();
        let _ = std::fs::remove_dir_all(&c.dir);
        assert_eq!((open, after), ((0, 0), (0, 0)));
    }

    #[test]
    fn emptying_removes_them_all() {
        let mut c = copies("empty", 1 << 20);
        for n in 1..=3 {
            let (key, f) = file(n);
            c.keep(key, &[n; 10], Some(&f), None);
        }
        assert_eq!(c.stats(), (3, 30));
        c.forget("phone\0dcim/");
        assert_eq!(c.stats(), (0, 0), "a folder renamed kept the copies of its files");
        let (key, f) = file(1);
        c.keep(key, &[1; 10], Some(&f), None);
        c.empty();
        assert_eq!(c.stats(), (0, 0));
        assert_eq!(std::fs::read_dir(&c.dir).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>(), [INDEX], "files left");
        let _ = std::fs::remove_dir_all(&c.dir);
    }

    /// NV (doubts of 16/12, other 7; 16/12 OC2): `keep` and `reuse` write, read and sum a file whole,
    /// and the viewer's read called them on the program's runtime, which has one worker for each
    /// processor (`Runtime::new`). On a PC with two processors, two files of 200 MB (the picture
    /// and a neighbour, from a phone or a server) held both workers: a task that ticks every
    /// millisecond on the same runtime was 100-230 ms late on a desktop PC with `taskset -c 0,1`
    /// (`notes/rapporti/giorno-2026-12-16/provelinux.md`). Here the runtime has two workers, as
    /// such a PC, and the files are read as the viewer does, kept the first time and from their
    /// copy the second: the ticker is at most 50 ms late. Ignored: 1 GB of memory and timing.
    /// `TMPDIR=<a folder on disk> cargo test --release open_copy_leaves_the_runtime_free -- --ignored --nocapture`
    #[test]
    #[ignore = "1 GB of memory and timing: run by hand (16/12 OC2)"]
    fn open_copy_leaves_the_runtime_free() {
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let mut worst = 0;
        let size = 200 << 20;
        let dal = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
        let files: Vec<File> = (0..2u8)
            .map(|n| {
                let path = format!("dcim/big-oc2-{n}.jpg");
                rt.block_on(dal.write(&path, vec![n; size])).unwrap();
                listed(&path, size, "2026-11-30T10:00:00Z")
            })
            .collect();
        let op = Store::Dal(dal);
        for round in ["first, kept", "again, from the copy"] {
            for together in [1, 2] {
                let (stop, late) = (std::sync::Arc::new(AtomicBool::new(false)), std::sync::Arc::new(AtomicU64::new(0)));
                let ticker = {
                    let (stop, late) = (stop.clone(), late.clone());
                    rt.spawn(async move {
                        while !stop.load(Ordering::Relaxed) {
                            let t = std::time::Instant::now();
                            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
                            late.fetch_max(t.elapsed().as_micros() as u64, Ordering::Relaxed);
                        }
                    })
                };
                std::thread::sleep(std::time::Duration::from_millis(50));
                late.store(0, Ordering::Relaxed);
                let t = std::time::Instant::now();
                let jobs: Vec<_> = files[..together]
                    .iter()
                    .map(|f| {
                        let (op, f) = (op.clone(), f.clone());
                        rt.spawn(async move { view(&op, &f.path, Some(&f), Use::View, true).await.map(|b| b.len()).ok() })
                    })
                    .collect();
                for j in jobs {
                    assert_eq!(rt.block_on(j).unwrap(), Some(size), "{round}: not read");
                }
                let all = t.elapsed();
                stop.store(true, Ordering::Relaxed);
                rt.block_on(ticker).unwrap();
                let late = late.load(Ordering::Relaxed) / 1000;
                println!("{round} x{together}: {all:.2?}; the 1 ms ticker at most {late} ms late");
                worst = worst.max(late);
            }
        }
        assert!(worst <= 50, "a task of the runtime waited {worst} ms while files were kept or reused");
    }
}
