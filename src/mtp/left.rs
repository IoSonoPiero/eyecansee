//! A copy left to the phone (#354, C1; Piero, 27/11 night, "choice 1"): the phone copies a file
//! inside one storage by itself and cannot be stopped. Cancel waits for it and then removes the
//! copy (`undo`), but when EyeCanSee stops waiting first (the phone no longer answers, it is
//! unplugged, Windows loses the copy) or closes ("Close EyeCanSee"), the phone goes on alone and
//! the copy the user cancelled stays. EyeCanSee writes it down (`Left`, in a file of its data
//! folder) and removes it the next time it opens that phone, only when it is surely that copy:
//! - only a copy that Cancel would have removed: inside one storage, at a name that was free when
//!   it started (`Phone::copy_inside` makes it in the hidden folder otherwise, which is ours and
//!   goes at its folder's next listing, `aside::left_behind`); never a move, never a copy of the
//!   other storage, which stay after Cancel too;
//! - only whole: its name with the size of the original; a smaller one may still be growing
//!   until the longest the phone can take (`across::deadline`), then it was cut short and stays,
//!   said in the box in the corner (`phone_left`); a bigger one is not that copy;
//! - only with the original still there as it was (size and date): otherwise the copy may be the
//!   only one left, and it stays;
//! - by the handle seen in the same look that found it whole: something put at that name later,
//!   in the same session, has another handle;
//! - forgotten when a new copy, move or upload of this program goes to that name, and after
//!   `MAX_AGE`.
//!
//! The empty file a name was asked with (`Phone::takes_name`) is written down too (`Left::asked`),
//! when the phone took it and was not seen to delete it (unplugged in between): it kept the name,
//! and the next copy of the file answered "already exists". Removed the same way, only while a
//! file of no bytes is at that name; nothing is said of it.
//!
//! So is the hidden file (`part`) of a file cancelled once whole and not seen to go (`Phone::unwanted`):
//! otherwise it would have its name at the next listing, as one left whole by a program closed
//! (MTPINTANN). Its hidden name is of no other file: it goes however long after.
//!
//! A place that cannot be read (the phone busy, its memory card out) keeps the record for the
//! next time; only a reading that works without the file forgets it, never for a copy Windows
//! lost (`Left::lost`), which its listings show only once the phone is plugged in again.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use mtp_rs::mtp::{ObjectHandle, Storage};
use serde::{Deserialize, Serialize};

use super::{COPY_DIR, Error, NOT_FOUND, Phone, cache, error, phone_modified, storages, unseen};
use crate::source;

/// The file of the copies left, in the app's data folder.
const FILE_NAME: &str = "phone-copies-left.json";

/// A record older than this is forgotten: what is at that name by then may be anything.
const MAX_AGE: u64 = 7 * 24 * 3600;

/// How long a phone that still answers is left alone before its copies are looked at again,
/// while one may still be growing.
const AGAIN: std::time::Duration = std::time::Duration::from_secs(30);

/// A copy left to the phone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Left {
    /// The phone.
    pub serial: String,
    /// Where the phone puts the copy: "<storage>/<folder>/<name of the original>".
    pub copy: String,
    /// The size of the original, which the copy has once whole.
    pub size: u64,
    /// The original, and its date as the phone's listing gives it (`phone_modified`).
    pub original: String,
    pub date: String,
    /// When the copy started, in Unix seconds.
    pub began: u64,
    /// Windows lost it (`unseen::LOST`, `UNSEEN`): its listings do not show it until the phone is
    /// plugged in again (prova W5), so nothing at its name is no proof it is gone (audit 6/12, T.1).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
}

impl Left {
    pub(super) fn new(serial: &str, copy: String, (original, size, date): (&str, u64, String)) -> Self {
        Left { serial: serial.to_string(), copy, size, original: original.to_string(), date, began: now(), lost: false }
    }

    /// The empty file at `path` a name was asked with, left there: no original, no bytes.
    fn asked(serial: &str, path: &str) -> Self {
        Left::new(serial, path.to_string(), ("", 0, String::new()))
    }

    /// Whether it is the empty file of a name asked (`asked`) or a hidden one (`Phone::unwanted`), not a copy.
    fn is_asked(&self) -> bool {
        self.original.is_empty()
    }
}

/// What the phone shows at a place.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Seen {
    /// Not read: the phone did not answer, or the storage is not there (a card taken out).
    Unread,
    /// Read, and nothing of that name.
    Absent,
    /// A file: its size and date.
    There(u64, String),
}

/// What becomes of a copy left (`verdict`).
#[derive(Debug, PartialEq)]
pub(super) enum Verdict {
    /// It is that copy, whole, and the original is as it was: removed.
    Remove,
    /// Not known yet: looked at again later.
    Keep,
    /// Not, or no longer, that copy, or the original changed: left as it is, the record goes.
    Forget,
    /// That copy, cut short: left as it is and said, the record goes.
    CutShort,
}

/// What becomes of the copy `l` with `copy` at its place and `original` at the original's, at
/// `now` (Unix seconds). See the module's notes.
pub(super) fn verdict(l: &Left, copy: &Seen, original: &Seen, now: u64) -> Verdict {
    let hidden = l.is_asked() && l.size > 0;
    if now.saturating_sub(l.began) > MAX_AGE && !hidden {
        return Verdict::Forget;
    }
    // Ours only while it is empty, or as big as the hidden one: another file at that name is someone's.
    if l.is_asked() {
        return match copy {
            Seen::Unread => Verdict::Keep,
            Seen::There(size, _) if *size == l.size => Verdict::Remove,
            _ => Verdict::Forget,
        };
    }
    let size = match copy {
        Seen::Unread => return Verdict::Keep,
        Seen::Absent if l.lost => return Verdict::Keep,
        Seen::Absent => return Verdict::Forget,
        Seen::There(size, _) if *size > l.size => return Verdict::Forget,
        Seen::There(size, _) => *size,
    };
    match original {
        Seen::Unread => return Verdict::Keep,
        Seen::There(s, d) if *s == l.size && *d == l.date => {}
        _ => return Verdict::Forget,
    }
    if size == l.size {
        Verdict::Remove
    } else if now < l.began + super::across::deadline(l.size).as_secs() {
        Verdict::Keep
    } else {
        Verdict::CutShort
    }
}

/// Whether a copy that ended with `e` may still be finished by the phone: the wait for it left,
/// over or lost, the copy made but not shown (Windows), the phone gone meanwhile.
pub(super) fn may_finish(e: &Error) -> bool {
    matches!(e.0, super::across::LEFT | "error-phone-timeout" | unseen::LOST | unseen::UNSEEN | "error-phone-disconnected")
}

/// What EyeCanSee did with the copies left, said in the box in the corner (`phone_left`).
#[derive(Clone, Debug, PartialEq)]
pub enum Tidied {
    /// The copy at this path removed.
    Removed(String),
    /// The copy at this path cut short: left on the phone.
    CutShort(String),
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The file of the copies left. In the tests none, unless one sets `TEST_FILE` (the test with a
/// real phone); the others give theirs (`*_in`).
fn file() -> Option<PathBuf> {
    #[cfg(test)]
    return TEST_FILE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
    #[cfg(not(test))]
    data_file()
}

/// The file of the copies left in the app's data folder.
fn data_file() -> Option<PathBuf> {
    Some(crate::component::dir()?.parent()?.join(FILE_NAME))
}

#[cfg(test)]
static TEST_FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// For the tests: while raised, a copy given to the phone waits before its call, as a phone that
/// copies a big file by itself (the virtual phone copies at once).
#[cfg(test)]
static HOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `call` (a copy given to the phone), held while `HOLD` is raised in the tests.
pub(super) async fn held<T>(call: impl std::future::Future<Output = T>) -> T {
    #[cfg(test)]
    while HOLD.load(Ordering::Relaxed) {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    call.await
}

/// One reading or writing of the file at a time.
static FILE: Mutex<()> = Mutex::new(());

fn read(file: &Path) -> Vec<Left> {
    std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// `all` written in `file`, for the user only, whole or not at all (a new file renamed over the old one); none
/// left: the file goes.
fn write(file: &Path, all: &[Left]) {
    if all.is_empty() {
        let _ = std::fs::remove_file(file);
        return;
    }
    let (Some(dir), Ok(text)) = (file.parent(), serde_json::to_string_pretty(all)) else { return };
    // This window's name, not its pid: in Flatpak two windows can have the same (audit 8/12 T8.3).
    let tmp = file.with_extension(format!("json.{}.tmp", crate::other_windows::id()));
    let written = std::fs::create_dir_all(dir).and_then(|()| {
        let _ = std::fs::remove_file(&tmp);
        let mut f = crate::temp_file::new_private(&tmp)?;
        std::io::Write::write_all(&mut f, text.as_bytes())?;
        f.sync_all()
    });
    match written.and_then(|()| std::fs::rename(&tmp, file)) {
        Ok(()) => {}
        Err(e) => {
            log!("copies left to the phone: {file:?} not written: {e}");
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

/// The records of `file` changed by `change`, written only if they changed.
fn change_in(file: &Path, change: impl FnOnce(&mut Vec<Left>)) {
    let _one = FILE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut all = read(file);
    let before = all.clone();
    change(&mut all);
    if all != before {
        write(file, &all);
    }
}

fn remember_in(file: &Path, l: Left) {
    log!("phone {}: copy {} left to the phone, written down to be removed later", l.serial, l.copy);
    change_in(file, |all| {
        if !all.contains(&l) {
            all.push(l);
        }
    });
}

/// A copy, move or upload of this program goes to `path` of the phone `serial`: what is there
/// from now on is no copy left.
pub(super) fn taken(serial: &str, path: &str) {
    if let Some(file) = file() {
        taken_in(&file, serial, path);
    }
}

fn taken_in(file: &Path, serial: &str, path: &str) {
    if file.exists() {
        change_in(file, |all| all.retain(|l| !(l.serial == serial && l.copy == path)));
    }
}

/// Whether the hidden file `path` of the phone `serial` is written down to be deleted (`Phone::unwanted`).
pub(super) fn is_unwanted(serial: &str, path: &str) -> bool {
    file().is_some_and(|file| {
        let _one = FILE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        read(&file).iter().any(|l| l.serial == serial && l.copy == path)
    })
}

/// The copies under way that would be left if the program closed now, by number.
static FLYING: Mutex<Vec<(u64, Left)>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(0);

/// A copy the phone is making inside one storage, among `FLYING` while it lives. Dropped (or
/// `land`ed) as soon as the call and the wait for it end, before the copy takes its name or place:
/// a copy placed is never written down.
pub(super) struct Flight(u64);

impl Flight {
    pub(super) fn start(l: Left) -> Flight {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        FLYING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((id, l));
        Flight(id)
    }

    /// Out of `FLYING`: its record, unless the program wrote it down at its close meanwhile.
    fn land(self) -> Option<Left> {
        let mut flying = FLYING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let at = flying.iter().position(|(id, _)| *id == self.0)?;
        Some(flying.remove(at).1)
    }
}

impl Drop for Flight {
    fn drop(&mut self) {
        FLYING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|(id, _)| *id != self.0);
    }
}

/// The end of a copy under way (`flight`): one that failed in a way the phone may still finish
/// (`may_finish`) after Cancel is written down. Its result as it was.
pub(super) fn landed<T>(r: Result<T, Error>, flight: Option<Flight>, cancelled: bool) -> Result<T, Error> {
    landed_in(file().as_deref(), r, flight, cancelled)
}

fn landed_in<T>(file: Option<&Path>, r: Result<T, Error>, flight: Option<Flight>, cancelled: bool) -> Result<T, Error> {
    if let (Err(e), Some(flight), Some(file)) = (&r, flight, file)
        && cancelled
        && may_finish(e)
        && let Some(l) = flight.land()
    {
        remember_in(file, Left { lost: [unseen::LOST, unseen::UNSEEN].contains(&e.0), ..l });
    }
    r
}

/// At the close of the program: after "Close EyeCanSee" (`leaving`, which cancels the copy too)
/// the copies under way are written down, the phone goes on with them alone.
pub fn at_exit() {
    if let Some(file) = file() {
        at_exit_in(&file, super::leaving());
    }
}

fn at_exit_in(file: &Path, leaving: bool) {
    if !leaving {
        return;
    }
    let flying: Vec<Left> = FLYING.lock().unwrap_or_else(std::sync::PoisonError::into_inner).drain(..).map(|(_, l)| l).collect();
    for l in flying {
        remember_in(file, l);
    }
}

impl Phone {
    /// The size of `handle` (on `from`) and its date, asked to the phone: what a copy of it left
    /// is checked against (`Left`).
    pub(super) async fn size_and_date(&self, path: &str, (from, handle): (&Storage, ObjectHandle)) -> Result<(u64, String), Error> {
        let info = self.queued("info", path, from.get_object_info(handle)).await.map_err(error)?;
        Ok((info.size, info.modified.map(phone_modified).unwrap_or_default()))
    }

    /// The size and the date of the file `path`, as `size_and_date` gives them.
    pub(crate) async fn size_and_date_of(&self, path: &str) -> Result<(u64, String), Error> {
        let (storage, handle) = self.locate(path).await?;
        let handle = handle.ok_or((NOT_FOUND, path.to_string()))?;
        let info = match self.queued_on("size", path, handle, storage.get_object_info(handle)).await {
            // Another object has its name by now: looked for again once, as when a file is read
            // (`read_with`), or it would pass for gone.
            Err(e) if e.is_stale_handle() => {
                if !self.dead(path, handle) {
                    self.forget_all();
                }
                let (storage, handle) = self.locate(path).await?;
                let handle = handle.ok_or((NOT_FOUND, path.to_string()))?;
                self.queued_on("size", path, handle, storage.get_object_info(handle)).await
            }
            info => info,
        };
        let info = info.map_err(error)?;
        Ok((info.size, info.modified.map(phone_modified).unwrap_or_default()))
    }

    /// `landed` for a copy of this phone: one written down is looked for again at the phone's
    /// next listings in this session too, once it answers again.
    pub(super) fn landed<T>(&self, r: Result<T, Error>, flight: Option<Flight>, cancelled: bool) -> Result<T, Error> {
        if cancelled && flight.is_some() && r.as_ref().err().is_some_and(may_finish) {
            *self.tidy_at.lock().unwrap() = Some(std::time::Instant::now() + AGAIN);
        }
        landed(r, flight, cancelled)
    }

    /// The empty file `path`, made to ask its name (`takes_name`) and not seen to go: written
    /// down, and looked for at the phone's next listings, in this session too. The name of a folder
    /// (`create_dir`) without its "/": what is there is a file, and one written there since is
    /// known by that path (`taken`).
    pub(super) fn asked_left(&self, path: &str) {
        if let Some(file) = file() {
            remember_in(&file, Left::asked(&self.serial, path.trim_end_matches('/')));
            *self.tidy_at.lock().unwrap() = Some(std::time::Instant::now() + AGAIN);
        }
    }

    /// The hidden file `path`, as big as the whole file of `size` bytes it was for, which was cancelled,
    /// deleted by its handle `h`. Not seen to go, it is written down as `asked_left` does, and given back.
    pub(super) async fn unwanted(&self, storage: &Storage, h: Option<ObjectHandle>, path: &str, size: u64) -> Option<ObjectHandle> {
        if let Some(h) = h
            && self.queued("delete", path, storage.delete(h)).await.is_ok()
        {
            return None;
        }
        if let Some(file) = file() {
            remember_in(&file, Left { size, ..Left::asked(&self.serial, path) });
            *self.tidy_at.lock().unwrap() = Some(std::time::Instant::now() + AGAIN);
        }
        h
    }

    /// After a listing of this phone: its copies left looked at, when it is time (`tidy_at`), and
    /// those it is sure of removed (`tidy_in`). What was done, to be said (`phone_left`).
    pub async fn tidy_left(&self) -> Vec<Tidied> {
        let Some(file) = file() else { return Vec::new() };
        if !self.tidy_due() {
            return Vec::new();
        }
        let (said, kept) = self.tidy_in(&file, now()).await;
        *self.tidy_at.lock().unwrap() = kept.then(|| std::time::Instant::now() + AGAIN);
        said
    }

    /// Whether the copies left are to be looked at now: once at the first listing of a session,
    /// and again while one is kept. Taken: none other starts meanwhile.
    fn tidy_due(&self) -> bool {
        let mut at = self.tidy_at.lock().unwrap();
        let now = std::time::Instant::now();
        if at.is_none_or(|t| t > now) {
            return false;
        }
        *at = Some(now + std::time::Duration::from_secs(3600));
        true
    }

    /// The copies left on this phone written in `file`, each looked at and decided (`verdict`):
    /// what was done, and whether one is kept for later.
    pub(super) async fn tidy_in(&self, file: &Path, now: u64) -> (Vec<Tidied>, bool) {
        let mine: Vec<Left> = {
            let _one = FILE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            read(file).into_iter().filter(|l| l.serial == self.serial).collect()
        };
        let (mut said, mut done) = (Vec::new(), Vec::new());
        for l in mine {
            if let Some(news) = self.tidy_one(&l, now).await {
                said.extend(news);
                done.push(l);
            }
        }
        let kept = {
            let _one = FILE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            read(file).iter().any(|l| l.serial == self.serial && !done.contains(l))
        };
        change_in(file, |all| all.retain(|l| !done.contains(l)));
        (said, kept)
    }

    /// The copy left `l` looked at: `None`, kept for later; otherwise its record goes, with what
    /// to say.
    async fn tidy_one(&self, l: &Left, now: u64) -> Option<Option<Tidied>> {
        let dir = source::parent(&l.copy);
        // In the hidden folder: ours, it goes with it at the listing of its folder.
        if source::name(&dir) == COPY_DIR {
            let r = self.list(&source::parent(&dir)).await;
            log!("phone {}: copy left {} in the hidden folder, its folder listed: {:?}", self.serial, l.copy, r.as_ref().map(|_| ()));
            return r.ok().map(|_| None);
        }
        let (copy, handle) = self.seen(&l.copy).await;
        let (original, _) = self.seen(&l.original).await;
        let verdict = verdict(l, &copy, &original, now);
        log!("phone {}: copy left {} ({} bytes): {copy:?}, original {} {original:?}: {verdict:?}", self.serial, l.copy, l.size, l.original);
        match (verdict, handle) {
            (Verdict::Keep, _) => None,
            (Verdict::Forget, _) => Some(None),
            (Verdict::CutShort, _) => Some(Some(Tidied::CutShort(l.copy.clone()))),
            (Verdict::Remove, Some(h)) => match self.remove_left(&l.copy, h).await {
                Ok(()) => Some((!l.is_asked()).then(|| Tidied::Removed(l.copy.clone()))),
                Err(e) => {
                    log!("phone {}: copy left {} not removed: {e:?}", self.serial, l.copy);
                    None
                }
            },
            (Verdict::Remove, None) => None,
        }
    }

    /// What is at `path` now, read from the phone (not from what it told before), with its handle.
    async fn seen(&self, path: &str) -> (Seen, Option<ObjectHandle>) {
        let Ok(storages) = self.storages().await else { return (Seen::Unread, None) };
        if storages::find(storages, path).is_none() {
            return (Seen::Unread, None);
        }
        let dir = source::parent(path);
        let (storage, folder) = match self.locate(&dir).await {
            Ok(found) => found,
            Err((id, _)) if id == NOT_FOUND => return (Seen::Absent, None),
            Err(_) => return (Seen::Unread, None),
        };
        let Ok(objects) = self.queued("list", &dir, storage.list_objects(folder)).await else { return (Seen::Unread, None) };
        let Some(found) = objects.into_iter().find(|o| o.filename == source::name(path) && !o.is_folder()) else { return (Seen::Absent, None) };
        // Size and date as when the copy was written down (`size_and_date`): a listing may give
        // the date another way.
        match self.size_and_date(path, (&storage, found.handle)).await {
            Ok((size, date)) => (Seen::There(size, date), Some(found.handle)),
            Err(_) => (Seen::Unread, None),
        }
    }

    /// The copy left at `path`, as the handle `h` seen whole, deleted.
    async fn remove_left(&self, path: &str, h: ObjectHandle) -> Result<(), Error> {
        let storage = self.storage_of(path).await?;
        self.delete_object(&storage, path, h).await?;
        cache::unread(&mut self.complete.lock().unwrap(), path);
        log!("phone {}: copy left {path} removed (handle {})", self.serial, h.0);
        Ok(())
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod closing;
