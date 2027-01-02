//! The images on this computer a window is saving over themselves, told to the other windows
//! (#130: each window is a process of its own, and `SAVES` holds only this one's saves):
//! for each, a lock file in the cache folder, held shared while the save runs. `Store::recover` in
//! another window leaves the hidden files of such an image alone, as it does for its own saves:
//! it deleted the new file being written, or gave the original put aside its name back, and the
//! save failed (audit 8/12 F.1). A window closed by force lets go of its locks, and what its save
//! left is tidied up at the next listing, as before. The lock files stay when a save is done:
//! removed, a window starting to save the same image in that moment locked a file of no name, and
//! its save was not told (audit 8/12 R2.2). They are emptied at the start of a window alone (`tidy`).
//! The private test copy may run beside the published app, each with a cache folder of its own: these
//! locks are in that of the published app for both (`dir`, DUECOPIE).
//!
//! On a server, and on a share of the network, the lock is held too, with a mark beside it that a job
//! ended takes away: a mark no window holds the lock of is of a job of this computer cut short, and
//! what it left aside is no other computer's, on its way (`cut_short`, D328). The mark holds the name:
//! it is made everywhere for one too long for its hidden name, which then does not tell it
//! (`left_name`, NOM255).
//!
//! With the Options that delete for good, the mark says too when the new file of a Save has its name:
//! only then is the original it left hidden surely replaced, and goes for good too (`over`,
//! SALEDI). The next job on that file takes this back (`unsure`): two jobs cut short on one file
//! leave no certainty of which file is which (D353).
//!
//! Between the original put away and the new file in its place there is no file of that name for a
//! moment: a folder read then, or a read of the file, tells of it with a `Watch`, and it is not
//! taken for a file deleted (SALVGR: the viewer closed during a Save).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::proc_lock::Held;
use crate::source::{self, Listing, Store};

/// Images being saved (`SAVES`), and the locks held for those on this computer; both let go
/// when dropped.
pub(crate) struct Saving {
    locks: Vec<Held>,
    keys: Vec<Key>,
    marks: Vec<PathBuf>,
    /// The lines of `job_log`, for the start after a close by force.
    lines: Vec<u64>,
}

/// EyeCanSee is closing: a job that ends from now on may be cut short (`closing`).
static CLOSING: AtomicBool = AtomicBool::new(false);

/// The window is closed: what its jobs still on their way have put aside is looked for at the next start,
/// also where they are let go of halfway.
pub(crate) fn closing() {
    CLOSING.store(true, Ordering::Relaxed);
}

/// `key` of `path` for `job_log`; `None` under gvfs, where a rename can lose a file (#45), and in a place
/// of the tests.
pub(crate) fn told(op: &Store, path: &str) -> Option<Key> {
    let here = !matches!(op, Store::Dal(_)) || op.local_file(path).is_some() && !op.gvfs(path);
    here.then(|| key(op, path))
}

/// `paths` of `op` being saved over, until the returned value is dropped.
pub(crate) fn saving(op: &Store, paths: Vec<String>) -> Saving {
    // Before anything is put aside.
    let lines = paths.iter().filter_map(|p| told(op, p)).filter_map(|(place, path)| crate::job_log::job(&place, &path)).collect();
    let keys = paths.iter().map(|p| key(op, p)).collect();
    let locks = paths.iter().filter_map(|p| lock_at(op, p)).filter_map(|l| hold(&l)).collect();
    let marks = paths.iter().filter_map(|p| first_mark(mark_at(op, p)?, p, op.aside_key(p).is_some())).collect();
    let mut saving = start(locks, keys);
    saving.marks = marks;
    saving.lines = lines;
    saving
}

/// Whether the hidden name of `path` does not hold its own whole.
fn long(path: &str) -> bool {
    crate::trash::hidden_cut(source::name(path))
}

/// `at`, the mark of `path`, as a job on it begins: made when it is `needed`, or the name is long;
/// otherwise what an earlier job left there goes.
fn first_mark(at: PathBuf, path: &str, needed: bool) -> Option<PathBuf> {
    if needed || long(path) {
        return mark(at, path);
    }
    let _ = std::fs::remove_file(at);
    None
}

/// `at`, the mark of `path`, made.
fn mark(at: PathBuf, path: &str) -> Option<PathBuf> {
    std::fs::create_dir_all(at.parent()?).ok()?;
    std::fs::write(&at, source::name(path)).ok()?;
    Some(at)
}

/// `saving` of the item `path` of `phone`.
pub(crate) fn saving_on_phone(phone: &crate::mtp::Phone, path: &str) -> Saving {
    let mut saving = start(Vec::new(), vec![(phone_place(phone), path.to_string())]);
    saving.marks = on_phone(phone, path).and_then(|at| first_mark(at, path, false)).into_iter().collect();
    saving.lines = crate::job_log::job(&phone_place(phone), path).into_iter().collect();
    saving
}

impl Saving {
    /// The new file of `path` of `op` has its name; its original, `old`, is about to be deleted for good.
    pub(crate) async fn over(&mut self, op: &Store, path: &str, old: &str) {
        self.marks.extend(over(op, path, old).await);
    }
}

/// The mark of `path` made, saying that `old` was surely replaced by a whole Save (`is_over`).
pub(crate) async fn over(op: &Store, path: &str, old: &str) -> Option<PathBuf> {
    let (at, text) = (mark_at(op, path)?, over_text(op, path, old).await?);
    std::fs::create_dir_all(at.parent()?).ok()?;
    std::fs::write(&at, text).inspect_err(|e| log!("save {path:?}: not marked as over: {e}")).ok()?;
    Some(at)
}

/// The name, then the size and the date of `old`: a mark left by another save is of another file.
async fn over_text(op: &Store, path: &str, old: &str) -> Option<String> {
    let stamp = op.stamp(old).await.ok()?;
    (!stamp.modified.is_empty()).then_some(format!("{}/{}/{}", source::name(path), stamp.size?, stamp.modified))
}

/// Whether the hidden original `old` of `path` is surely one that a whole Save replaced, and was to
/// be deleted for good. No mark, or one that cannot be read: not sure.
pub(crate) async fn is_over(op: &Store, path: &str, old: &str) -> bool {
    let Some(marked) = mark_at(op, path).and_then(|m| std::fs::read_to_string(m).ok()) else { return false };
    over_text(op, path, old).await == Some(marked)
}

/// Remembers, beside the mark of `path`, that its hidden new file `new` is not to be tidied up
/// (`Store::save_in_doubt`): that file only, as long and as old. `None`: it could not be.
pub(crate) async fn keep_new(op: &Store, path: &str, new: &str) -> Option<()> {
    let (at, text) = (mark_at(op, path)?.with_extension("new"), over_text(op, path, new).await?);
    std::fs::create_dir_all(at.parent()?).ok()?;
    std::fs::write(at, text).ok()
}

/// Whether `new` is what `keep_new` remembers of `path`.
pub(crate) async fn new_kept(op: &Store, path: &str, new: &str) -> bool {
    let Some(kept) = mark_at(op, path).and_then(|m| std::fs::read_to_string(m.with_extension("new")).ok()) else { return false };
    over_text(op, path, new).await == Some(kept)
}

/// What the mark of `path` says of its original (`over`) taken back.
pub(crate) fn unsure(op: &Store, path: &str) {
    if let Some(at) = mark_at(op, path).filter(|m| m.exists())
        && mark(at.clone(), path).is_none()
    {
        let _ = std::fs::remove_file(at);
    }
}

fn start(locks: Vec<Held>, keys: Vec<Key>) -> Saving {
    let mut saves = saves();
    for (_, seen) in &mut saves.watches {
        seen.extend(keys.iter().cloned());
    }
    saves.now.extend(keys.iter().cloned());
    Saving { locks, keys, marks: Vec::new(), lines: Vec::new() }
}

#[cfg(test)]
impl Saving {
    /// The window closed by force here: only its marks stay.
    pub(crate) fn killed(mut self) {
        self.marks.clear();
    }
}

impl Drop for Saving {
    fn drop(&mut self) {
        for m in &self.marks {
            let _ = std::fs::remove_file(m);
        }
        if !CLOSING.load(Ordering::Relaxed) {
            crate::job_log::jobs_over(&self.lines);
        }
        // Let go (`Held`); the files stay for the next save of the same image, in any window.
        self.locks.clear();
        let mut saves = saves();
        for k in &self.keys {
            if let Some(i) = saves.now.iter().position(|n| n == k) {
                saves.now.swap_remove(i);
            }
        }
    }
}

/// A file saved over: where it is and its path there, which another place may have too (DUETEL: two
/// phones with the same folders). A phone is told by its serial and a server by its address, never by
/// their connection, which is another one once the phone is plugged in again. A file of this computer
/// by its whole path.
type Key = (String, String);

pub(crate) fn key(op: &Store, path: &str) -> Key {
    match (op, op.local_file(path)) {
        (_, Some(file)) => (String::new(), file.to_string_lossy().into_owned()),
        (Store::Mtp(phone), _) => (phone_place(phone), path.to_string()),
        (Store::Sftp(server), _) => (server.place(), path.to_string()),
        (Store::Ftp(server), _) => (server.place(), path.to_string()),
        _ => (op.place(path).unwrap_or_default(), path.to_string()),
    }
}

fn phone_place(phone: &crate::mtp::Phone) -> String {
    format!("phone {}", phone.serial())
}

/// Whether this window is saving `path` of `op` over itself: `Store::recover` leaves its hidden files
/// alone.
pub(crate) fn saving_now(op: &Store, path: &str) -> bool {
    saves().now.contains(&key(op, path))
}

/// Whether this window is saving something of `phone` over itself.
#[cfg(not(windows))]
pub(crate) fn saving_there(phone: &crate::mtp::Phone) -> bool {
    let place = phone_place(phone);
    saves().now.iter().any(|(at, _)| *at == place)
}

/// The names of the items of `dir` of `op` this window is saving.
pub(crate) fn names_in(op: &Store, dir: &str) -> Vec<String> {
    saves().now.iter().filter(|k| is_in(op, dir, k)).map(|k| own_name(k).to_string()).collect()
}

fn own_name(k: &Key) -> &str {
    k.1.rsplit(std::path::is_separator).next().unwrap_or_default()
}

fn is_in(op: &Store, dir: &str, k: &Key) -> bool {
    key(op, &format!("{dir}{}", own_name(k))) == *k
}

/// The saves of this window on their way, and those each `Watch` has seen.
struct Saves {
    now: Vec<Key>,
    watches: Vec<(u64, Vec<Key>)>,
    next: u64,
}

static SAVES: Mutex<Saves> = Mutex::new(Saves { now: Vec::new(), watches: Vec::new(), next: 0 });

fn saves() -> std::sync::MutexGuard<'static, Saves> {
    SAVES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// How long a listing waits for a save of this window, and for one of another window, whose end is
/// only seen by its lock. The file is away for much less; a save that hangs does not hold a folder.
const WAIT: Duration = Duration::from_secs(60);
const WAIT_OTHER: Duration = Duration::from_secs(2);

/// Kept while a folder or a file is read: every save of this window on its way at some moment
/// meanwhile, also one started and ended in between.
pub(crate) struct Watch(u64);

pub(crate) fn watch() -> Watch {
    let mut saves = saves();
    saves.next += 1;
    let (id, seen) = (saves.next, saves.now.clone());
    saves.watches.push((id, seen));
    Watch(id)
}

impl Drop for Watch {
    fn drop(&mut self) {
        saves().watches.retain(|(id, _)| *id != self.0);
    }
}

impl Watch {
    fn seen(&self) -> Vec<Key> {
        saves().watches.iter().find(|(id, _)| *id == self.0).map(|(_, seen)| seen.clone()).unwrap_or_default()
    }

    /// Whether `path` of `op`, not found by a read, was being saved over: by this window meanwhile,
    /// or by another one now.
    pub(crate) fn saw(&self, op: &Store, path: &str) -> bool {
        self.seen().contains(&key(op, path)) || op.local_file(path).is_some_and(|f| being_saved(&f))
    }

    /// The folder `dir`, read meanwhile as `listing`, is to be read again: a file saved over
    /// is not in it, and that save has ended now (waited for here). `false`: the listing is right,
    /// or the save took too long.
    pub(crate) async fn read_too_soon(&self, op: &Store, dir: &str, listing: &Listing) -> bool {
        if listing.missing {
            return false;
        }
        let away = |path: &str| !has(listing, source::name(path));
        let ours: Vec<Key> = self.seen().into_iter().filter(|k| is_in(op, dir, k) && away(own_name(k))).collect();
        if !ours.is_empty() {
            log!("listing {dir:?}: read while {ours:?} was being saved, to be read again");
            return ended(dir, WAIT, || !ours.iter().any(|k| saves().now.contains(k))).await;
        }
        // Another window's, by the hidden files it has there.
        let others: Vec<PathBuf> = listing.leftovers.iter().filter_map(|f| crate::trash::image_of(op, dir, f)).filter(|p| away(p)).filter_map(|p| op.local_file(&p)).collect();
        others.iter().any(|f| being_saved(f) || f.exists()) && ended(dir, WAIT_OTHER, || !others.iter().any(|f| being_saved(f))).await
    }
}

/// Whether `listing` has an item called `name`, shown or not.
fn has(listing: &Listing, name: &str) -> bool {
    let files = listing.files.iter().chain(&listing.trashed).map(|f| &f.path);
    files.chain(&listing.dirs).map(|p| source::name(p)).chain(listing.unseen.iter().map(String::as_str)).any(|n| source::same_name(n, name))
}

/// Waits until `done`, `limit` at most, to read `dir` again: whether it is.
async fn ended(_dir: &str, limit: Duration, done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        #[cfg(test)]
        WAITED.lock().unwrap().insert(_dir.to_string());
        if start.elapsed() > limit {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    true
}

/// Tests: the folders whose listing waited for a save.
#[cfg(test)]
static WAITED: Mutex<std::collections::BTreeSet<String>> = Mutex::new(std::collections::BTreeSet::new());

#[cfg(test)]
pub(crate) fn waited_for(dir: &str) -> bool {
    WAITED.lock().unwrap().contains(dir)
}

/// At the start of a window alone (`temp_file::remove_old_copies`): the lock files of the saves
/// made so far. The folder stays: a window starting meanwhile would make it again. Not one held: the other
/// copy of the app may be saving (`dir`).
pub(crate) fn tidy() {
    if let Some(dir) = dir() {
        tidy_in(&dir);
    }
}

fn tidy_in(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    // The marks stay (`cut_short`): a folder is listed after this.
    for entry in entries.flatten().filter(|e| e.path().extension().is_none_or(|e| e == ALONE)) {
        // ponytail: one that the other copy has opened and not locked yet, a matter of microseconds, is removed all the same
        // (R2.2): `proc_lock` would have to ask, once it has the lock, whether the file still has its name.
        let held = crate::proc_lock::hold_alone(&entry.path());
        if held.is_ok() {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The folder of the locks and of the marks, the same for the published app and for the test copy.
fn dir() -> Option<PathBuf> {
    Some(crate::thumbcache::common_dir()?.join("saving"))
}

/// Whether a window is saving `file`, an image of this computer (`saving`, this window's too).
pub(crate) fn being_saved(file: &Path) -> bool {
    file_lock(file).is_some_and(|p| crate::proc_lock::held(&p))
}

/// `being_saved` for `path` of `op`, on a server too. Not on a phone, which one window has at a time.
pub(crate) fn being_saved_at(op: &Store, path: &str) -> bool {
    lock_at(op, path).is_some_and(|p| crate::proc_lock::held(&p))
}

/// Whether a window of this computer was closed while it was replacing `path` of `op`, on a server
/// or a share of the network: its mark is there, and none holds the lock.
pub(crate) fn cut_short(op: &Store, path: &str) -> bool {
    mark_at(op, path).is_some_and(|m| m.exists()) && !being_saved_at(op, path)
}

/// What that window left of `path` is in order again (`cut_short`).
pub(crate) fn settled(op: &Store, path: &str) {
    if let Some(m) = mark_at(op, path) {
        let _ = std::fs::remove_file(m);
    }
}

/// Tests: whether a save of `file` took its lock (its lock file made; they stay, R2.2).
#[cfg(test)]
pub(crate) fn taken_once(file: &Path) -> bool {
    file_lock(file).is_some_and(|p| p.exists())
}

/// The lock of `file`, held shared (two windows may save the same image).
#[cfg(test)]
pub(crate) fn take(file: &Path) -> Option<Held> {
    hold(&file_lock(file)?)
}

fn hold(lock: &Path) -> Option<Held> {
    std::fs::create_dir_all(lock.parent()?).ok()?;
    crate::proc_lock::hold_shared(lock)
}

/// A file being saved already, by this window or another: "name\u{1}" (`fault::with_name`).
pub(crate) const BUSY: &str = "edit-overwrite-busy";

/// `path` of `op` for this save alone, until the returned lock is dropped: two saves of one file at
/// the same moment would write the same hidden file (`source::save_names`), and one would take the
/// other's half-written. `BUSY` while another save has it; `None` where no lock can be made (a phone,
/// which one window has at a time). Beside the lock of `saving`, which more jobs may share.
pub(crate) fn alone(op: &Store, path: &str) -> Result<Option<Held>, source::Error> {
    let Some(lock) = lock_at(op, path).map(|l| l.with_extension(ALONE)) else { return Ok(None) };
    if let Some(dir) = lock.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    crate::proc_lock::hold_alone(&lock).map_err(|()| {
        log!("save {path:?}: another save of it is under way");
        (BUSY, format!("{}\u{1}", source::name(path)))
    })
}

const ALONE: &str = "one";

/// The lock of `file`, a file of this computer, the same by every path to its folder: a window may have
/// opened it through a link, and wrote the same hidden file beside it (audit 30/12 E.39). It asks the
/// disk: not from the window's thread. Still two locks for one file: a disk or a share mounted in two
/// places, a name of a FAT disk in other capitals on Linux, a server reached by two names.
fn file_lock(file: &Path) -> Option<PathBuf> {
    lock_path(&source::same_form(file))
}

/// The lock of `path` of `op`: of its local file, or of its server and path.
fn lock_at(op: &Store, path: &str) -> Option<PathBuf> {
    match op.local_file(path) {
        Some(file) => file_lock(&file),
        None => lock_path(Path::new(&op.aside_key(path)?)),
    }
}

/// The mark of `path` of `op`, beside its lock.
fn mark_at(op: &Store, path: &str) -> Option<PathBuf> {
    match op {
        Store::Mtp(phone) => on_phone(phone, path),
        _ => Some(lock_at(op, path)?.with_extension("aside")),
    }
}

/// The mark of `path` of `phone`, which has no lock.
fn on_phone(phone: &crate::mtp::Phone, path: &str) -> Option<PathBuf> {
    Some(lock_path(Path::new(&format!("phone {} {path}", phone.serial())))?.with_extension("aside"))
}

/// The name of an item of `dir` of `op` that a job of this computer cut short left under a hidden
/// name: the one, among those the marks hold, that `is` it.
pub(crate) fn left_name(op: &Store, dir: &str, is: impl Fn(&str) -> bool) -> Option<String> {
    let marks = std::fs::read_dir(self::dir()?).ok()?;
    marks.flatten().map(|e| e.path()).filter(|m| m.extension().is_some_and(|e| e == "aside")).find_map(|m| {
        // No name has a "/": after it, what `over` says.
        let own = std::fs::read_to_string(&m).ok()?.split('/').next()?.to_string();
        (is(&own) && mark_at(op, &format!("{dir}{own}")).as_ref() == Some(&m)).then_some(own)
    })
}

/// `saving/<digest of the path>` in the cache folder (`dir`), the same for every window.
fn lock_path(file: &Path) -> Option<PathBuf> {
    let digest = ring::digest::digest(&ring::digest::SHA256, file.to_string_lossy().as_bytes());
    let name: String = digest.as_ref()[..16].iter().map(|b| format!("{b:02x}")).collect();
    Some(dir()?.join(name))
}

#[cfg(test)]
mod tests {
    use opendal::{services, Operator};

    use super::*;

    /// D328: a window starting alone empties the locks, not the marks of the jobs cut short, which
    /// the first listing after it looks for.
    #[test]
    fn a_window_starting_keeps_the_marks() {
        let dir = crate::test_folders::Scratch::new("eyecansee-save-marks");
        for n in ["0123abcd", "0123abcd.aside"] {
            std::fs::write(dir.join(n), b"").unwrap();
        }
        tidy_in(&dir);
        assert_eq!([dir.join("0123abcd").exists(), dir.join("0123abcd.aside").exists()], [false, true]);
    }

    /// The store of the folder `name` made for this run, with the folder `in_it` in it.
    fn disk(name: &str, in_it: &str) -> (PathBuf, Store) {
        let root = std::env::temp_dir().join(format!("eyecansee-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(in_it)).unwrap();
        (root.clone(), Store::Dal(Operator::new(services::Fs::default().root(&root.to_string_lossy())).unwrap()))
    }

    /// E.39: a file being saved is told so also by its path through a folder that is a link to its own.
    #[cfg(unix)]
    #[test]
    fn a_file_being_saved_told_through_a_linked_folder() {
        let (root, op) = disk("save-linked", "real");
        std::os::unix::fs::symlink("real", root.join("link")).unwrap();
        let save = saving(&op, vec!["real/a.jpg".into()]);
        assert_eq!(["real/a.jpg", "link/a.jpg", "link/b.jpg"].map(|p| being_saved_at(&op, p)), [true, true, false]);
        drop(save);
        assert!(!being_saved_at(&op, "link/a.jpg"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// `dir` of `op` listed; `then` runs once the listing waits for a save, or has come without.
    fn listed_during(op: &Store, dir: &str, then: impl FnOnce()) -> Vec<String> {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let come = std::cell::Cell::new(false);
            let list = async {
                let l = op.list(dir).await.unwrap();
                come.set(true);
                l.files.iter().map(|f| source::name(&f.path).to_string()).collect()
            };
            let end = async {
                let wait = crate::test_wait::Wait::new();
                while !come.get() && !waited_for(dir) {
                    wait.check(|| "the listing neither came nor waited".into());
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
                then();
            };
            tokio::join!(list, end).0
        })
    }

    /// SALVGR: a folder read while the original of a save is put away and the new file not yet in
    /// its place has the file all the same; one really gone, its save failed, is not there.
    #[test]
    fn a_folder_read_in_the_middle_of_a_save_has_the_file() {
        let (root, op) = disk("salvgr-list", "salvgr-there");
        std::fs::create_dir_all(root.join("salvgr-gone")).unwrap();
        for (dir, back) in [("salvgr-there/", true), ("salvgr-gone/", false)] {
            let at = |n: &str| root.join(dir).join(n);
            std::fs::write(at("b.jpg"), b"b").unwrap();
            // What `replace::swap` has there at that moment, but for the original in the trash.
            std::fs::write(at(".a.jpg.eyecansee-new"), b"a turned").unwrap();
            let save = saving(&op, vec![format!("{dir}a.jpg")]);
            let files = listed_during(&op, dir, || {
                if back {
                    std::fs::rename(at(".a.jpg.eyecansee-new"), at("a.jpg")).unwrap();
                } else {
                    std::fs::remove_file(at(".a.jpg.eyecansee-new")).unwrap();
                }
                drop(save);
            });
            assert_eq!(files, if back { vec!["a.jpg", "b.jpg"] } else { vec!["b.jpg"] }, "{dir}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// SALVGR, the save in another window: told by its lock alone.
    #[test]
    fn a_folder_read_in_the_middle_of_a_save_of_another_window_has_the_file() {
        let (root, op) = disk("salvgr-other", "salvgr-other");
        let at = |n: &str| root.join("salvgr-other").join(n);
        std::fs::write(at(".a.jpg.eyecansee-new"), b"a turned").unwrap();
        std::fs::write(at(".a.jpg.eyecansee-old"), b"a").unwrap();
        let other = take(&op.local_file("salvgr-other/a.jpg").unwrap()).unwrap();
        let files = listed_during(&op, "salvgr-other/", || {
            std::fs::rename(at(".a.jpg.eyecansee-new"), at("a.jpg")).unwrap();
            drop(other);
        });
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(files, ["a.jpg"]);
    }

    /// SALVGR: a watch sees the saves on their way, also one started and ended while it is kept, of
    /// its place only (disk, phone, server); a save ends whatever its end, a failure too.
    #[test]
    fn a_watch_sees_the_saves_of_its_place() {
        let (root, op) = disk("salvgr-watch", "salvgr-watch");
        let (elsewhere, other) = disk("salvgr-watch-2", "salvgr-watch");
        let phone = std::sync::Arc::new(crate::mtp::Phone::new("eyecansee-test-made-up"));
        let on_phone = Store::Mtp(phone.clone());
        let ftp = Store::Ftp(crate::ftp::Server::shared(crate::ftp::tests::fake::start().0));
        let path = "salvgr-watch/a.jpg";
        let during = |save: &dyn Fn() -> Saving| {
            let w = watch();
            drop(save());
            let seen = [&op, &other, &on_phone, &ftp].map(|s| w.saw(s, path));
            assert_eq!([&op, &other, &on_phone, &ftp].map(|s| watch().saw(s, path)), [false; 4], "never let go");
            seen
        };
        assert_eq!(during(&|| saving(&op, vec![path.into()])), [true, false, false, false]);
        assert_eq!(during(&|| saving(&on_phone, vec![path.into()])), [false, false, true, false]);
        assert_eq!(during(&|| saving_on_phone(&phone, path)), [false, false, true, false]);
        assert_eq!(during(&|| saving(&ftp, vec![path.into()])), [false, false, false, true]);
        // A save that fails: a folder is in the place of the new file.
        std::fs::write(root.join(path), b"a").unwrap();
        std::fs::create_dir_all(root.join("salvgr-watch/.a.jpg.eyecansee-new/x")).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let w = watch();
        rt.block_on(crate::replace::replace(&op, path, b"new".to_vec(), source::Deletion::Permanent)).unwrap_err();
        assert!(w.saw(&op, path) && !watch().saw(&op, path), "a failed save still on its way");
        std::fs::remove_dir_all(&root).unwrap();
        std::fs::remove_dir_all(&elsewhere).unwrap();
    }

    /// SALEDI: a Save that was over says it of that original only, and only until another job begins on
    /// the photo, or what a paste left beside it is seen again.
    #[test]
    fn a_later_job_takes_back_that_a_save_was_over() {
        let (root, op) = disk("saledi-over", "p");
        let (photo, old) = ("p/a.jpg", "p/.a.jpg.eyecansee-old");
        std::fs::write(root.join(photo), b"saved").unwrap();
        std::fs::write(root.join(old), b"original").unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let sure = || rt.block_on(is_over(&op, photo, old));
        let end = || rt.block_on(over(&op, photo, old)).unwrap();
        assert!(!sure(), "no mark");
        end();
        assert!(sure());
        saving(&op, vec![photo.into()]).killed();
        assert!(!sure(), "another job begun after it");
        end();
        unsure(&op, photo);
        assert!(!sure(), "taken back");
        let mark = end();
        std::fs::write(&mark, b"a.jpg/8").unwrap();
        assert!(!sure(), "a mark cut short");
        end();
        std::fs::write(root.join(old), b"another original").unwrap();
        assert!(!sure(), "of another original");
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Audit 8/12 F.1: another window saving `a.jpg` (its new file being written) and `b.jpg` (its
    /// original put aside, the new file about to take its name), with nothing of them in this
    /// window's `SAVES`: a listing here leaves their hidden files alone. Once that window is done
    /// (or closed by force), what it left is tidied up as before.
    #[test]
    fn audit_8_12_f1_a_save_in_another_window_left_alone() {
        let root = std::env::temp_dir().join(format!("eyecansee-f1-other-window-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("f1-other-window");
        std::fs::create_dir_all(&dir).unwrap();
        let w = |n: &str, b: &[u8]| std::fs::write(dir.join(n), b).unwrap();
        w("a.jpg", b"a");
        w(".a.jpg.eyecansee-new", b"writing");
        w(".b.jpg.eyecansee-old", b"b");
        w(".b.jpg.eyecansee-new", b"b turned");
        let op = Store::Dal(Operator::new(services::Fs::default().root(&root.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let names = || {
            let mut n: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            n.sort();
            n
        };
        // The other window: its locks, not this window's `SAVES`.
        let other: Vec<_> = ["a.jpg", "b.jpg"].iter().map(|n| take(&op.local_file(&format!("f1-other-window/{n}")).unwrap()).unwrap()).collect();
        rt.block_on(op.list("f1-other-window/")).unwrap();
        assert_eq!(names(), [".a.jpg.eyecansee-new", ".b.jpg.eyecansee-new", ".b.jpg.eyecansee-old", "a.jpg"], "touched while the other window saves");
        // Copies of its lock files still open, as a process it has just started has them (R2.1).
        let copies: Vec<_> = other.iter().map(|f| f.try_clone().unwrap()).collect();
        drop(other);
        rt.block_on(op.list("f1-other-window/")).unwrap();
        assert_eq!(names(), ["a.jpg", "b.jpg"], "tidied up once it is done");
        drop(copies);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// DUECOPIE: the published app saves a photo while the test copy, which has a cache folder of its own, starts
    /// and opens its folder: the new file being written stays. It goes once that save is no more.
    #[test]
    fn a_save_of_the_other_copy_left_alone() {
        if let Some(root) = std::env::var_os(crate::thumbcache::TEST_OTHER_COPY) {
            let op = Store::Dal(Operator::new(services::Fs::default().root(&root.to_string_lossy())).unwrap());
            tidy();
            tokio::runtime::Runtime::new().unwrap().block_on(op.list("p/")).unwrap();
            return;
        }
        let (root, op) = disk("two-copies", "p");
        let new = root.join("p/.a.jpg.eyecansee-new");
        std::fs::write(root.join("p/a.jpg"), b"a").unwrap();
        std::fs::write(&new, b"made up, half of it").unwrap();
        let save = saving(&op, vec!["p/a.jpg".into()]);
        let one = alone(&op, "p/a.jpg").unwrap();
        let other_opened = || {
            let mut copy = std::process::Command::new(std::env::current_exe().unwrap());
            copy.args(["--exact", "save_lock::tests::a_save_of_the_other_copy_left_alone", "--test-threads=1"]);
            copy.env(crate::thumbcache::TEST_CACHE, crate::thumbcache::cache_dir().unwrap().parent().unwrap());
            let ran = copy.env(crate::thumbcache::TEST_OTHER_COPY, &root).output().unwrap();
            assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stdout));
        };
        other_opened();
        let left = new.exists();
        // The second time its locks are not taken away by the start of the other one.
        other_opened();
        let again = new.exists();
        drop((save, one));
        other_opened();
        let after = new.exists();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!((left, again, after), (true, true, false));
    }

    /// Audit 8/12 R2.2: a window starts saving an image (its lock file opened, not yet locked) just
    /// as another one saving the same image is done. The lock file stays, and the save that starts
    /// is told to the other windows; removed, it was locked under no name, and a listing in any
    /// window took its hidden files for leftovers.
    #[test]
    fn audit_8_12_r2_2_a_save_starting_as_another_ends_is_told() {
        let root = std::env::temp_dir().join(format!("eyecansee-r2-2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("r2-2")).unwrap();
        std::fs::write(root.join("r2-2/a.jpg"), b"a").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&root.to_string_lossy())).unwrap());
        let file = op.local_file("r2-2/a.jpg").unwrap();
        let first = saving(&op, vec!["r2-2/a.jpg".into()]);
        // The second window, halfway through `take`.
        let path = file_lock(&file).unwrap();
        let second = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).unwrap();
        drop(first);
        second.lock_shared().unwrap();
        let told = being_saved(&file);
        second.unlock().unwrap();
        drop(second);
        let after = being_saved(&file);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(told, "the second save not told to the other windows");
        assert!(!after, "still told once done");
    }

    /// Audit 8/12 R2.2: at the start of a window alone the lock files of the saves go, the folder
    /// stays.
    #[test]
    fn audit_8_12_r2_2_lock_files_emptied() {
        let dir = std::env::temp_dir().join(format!("eyecansee-r2-2-tidy-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("0123"), b"").unwrap();
        std::fs::write(dir.join("4567"), b"").unwrap();
        tidy_in(&dir);
        let left = std::fs::read_dir(&dir).unwrap().count();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(left, 0);
    }
}
