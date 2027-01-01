//! The last look at an original of a server or a phone, just before a move deletes it (D330, 24/12):
//! a file another program wrote in since its copy was read would go with what the copy does not
//! have. Its size is asked once more, and its date where a server gives it with
//! that (`Store::size_dated`; D334): when it is another one, the original stays and is named, and
//! the copy that no longer is the file goes (`take_back`); when the answer does not come, it stays.
//! A server is asked for the next original while it deletes the one before, so that a move of many
//! small files does not wait once more for each; a phone does one request at a time. A copy asks
//! nothing here. The originals of this computer: `originals::remove_file`, by their size and by the date
//! they had before they were read (`Last::read_now`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use std::time::SystemTime;

use super::{Clip, Progress, originals, parent};
use crate::fault::{FILE_CHANGED, FILE_GREW, FILE_SHRANK};
use crate::file_undo::{Did, Originals};
use crate::replaced::{Away, Trash};
use crate::source::{Deletion, Error, NO_TRUE_SIZE, NOT_FOUND, Store, name};

/// A file a move copied.
#[derive(Clone)]
struct Sent {
    size: u64,
    /// Its copy; whether that may have taken the place of a file there; its time of change, when
    /// it is on this computer.
    to: String,
    over: bool,
    made: Option<SystemTime>,
}

/// An original already looked at, and what was seen.
type Seen = Option<(String, Look)>;

/// What a move remembers of its files until their originals go.
#[derive(Default)]
pub struct Last {
    sent: Mutex<HashMap<String, Sent>>,
    /// The dates of the files of a server as they were before their copy (`Store::size_dated`).
    dates: Mutex<HashMap<String, i64>>,
    /// The dates of the files of this computer as they were before their copy (`read_now`).
    here: Mutex<HashMap<String, SystemTime>>,
    /// The originals about to go, in their order, and what was seen of the first one.
    going: Mutex<(VecDeque<String>, Seen)>,
    /// The sizes in a folder of a server without SIZE, read once for the originals `going`.
    listed: Mutex<Option<(String, HashMap<String, u64>)>>,
    /// The originals found changed, not handled yet (`changed`).
    changed: Mutex<Vec<(String, Error)>>,
    /// The originals that went, files and folders, for Undo.
    gone: Mutex<HashSet<String>>,
}

/// What an original is like since it was copied.
pub(super) enum Look {
    Same,
    Gone,
    Changed(Error),
    /// Its server says two different things of it.
    Unsure,
}

impl Last {
    /// The file `from` of `size` bytes was copied to `dest` of `to`; `over`: maybe over a file.
    pub(super) fn sent(&self, from: &str, size: u64, (to, dest, over): (&Store, &str, bool)) {
        let made = to.local_file(dest).and_then(|f| f.symlink_metadata().ok()?.modified().ok());
        self.sent.lock().unwrap().insert(from.to_string(), Sent { size, to: dest.to_string(), over, made });
    }

    /// The date of the file `path` of a server, before its copy.
    pub(crate) fn dated(&self, path: &str, date: i64) {
        self.dates.lock().unwrap().insert(path.to_string(), date);
    }

    /// The file `path` of this computer, a move's, is about to be read: its date, for `rewritten`.
    pub(super) async fn read_now(&self, clip: &Clip, path: &str) {
        let Some(file) = clip.op.local_file(path).filter(|_| clip.cut) else { return };
        if let Some(date) = date_of(file).await {
            self.here.lock().unwrap().insert(path.to_string(), date);
        }
    }

    /// Whether the file `path` of this computer has another date than before its copy: written again since, maybe
    /// with as many bytes. One whose date is not known, then or now, is told by its size alone.
    // ponytail: a FAT disk keeps dates to two seconds: written again within them, it is not told
    pub(super) async fn rewritten(&self, from: &Store, path: &str) -> bool {
        let was = self.here.lock().unwrap().get(path).copied();
        let (Some(was), Some(file)) = (was, from.local_file(path)) else { return false };
        date_of(file).await.is_some_and(|now| now != was)
    }

    /// The original `path`, a file or a folder, was deleted by the move.
    pub(super) fn gone(&self, path: &str) {
        self.gone.lock().unwrap().insert(path.to_string());
    }

    /// What Undo is told of the originals.
    pub(crate) fn originals(&self) -> Originals {
        Originals { copied: self.sent.lock().unwrap().keys().cloned().collect(), gone: self.gone.lock().unwrap().clone() }
    }

    /// The bytes that arrived of `path`.
    pub(super) fn size(&self, path: &str) -> Option<u64> {
        self.sent.lock().unwrap().get(path).map(|s| s.size)
    }

    /// The originals about to go one after the other.
    pub(super) fn going<'a>(&self, files: impl Iterator<Item = &'a str>) {
        *self.going.lock().unwrap() = (files.map(String::from).collect(), None);
        *self.listed.lock().unwrap() = None;
    }

    /// What was seen of `path` while the original before it went, and the one after it.
    fn turn(&self, path: &str) -> (Option<Look>, Option<String>) {
        let mut going = self.going.lock().unwrap();
        let seen = going.1.take().filter(|(of, _)| of == path).map(|(_, look)| look);
        if let Some(at) = going.0.iter().position(|f| f == path) {
            going.0.drain(..=at);
        }
        (seen, going.0.front().cloned())
    }
}

/// The date of the file `file`, a link followed, as its copy is.
async fn date_of(file: std::path::PathBuf) -> Option<SystemTime> {
    tokio::task::spawn_blocking(move || file.metadata().and_then(|m| m.modified()).ok()).await.ok().flatten()
}

/// The original `path` of a server or a phone deleted, unless it changed (`Last::changed` then) or
/// cannot be told: whether it went. The error is the one that kept it there.
pub(super) async fn delete(from: &Store, path: &str, p: &Progress) -> Result<bool, Error> {
    let (seen, next) = p.last.turn(path);
    let seen = match seen {
        Some(seen) => seen,
        None => look(from, path, p).await?,
    };
    match seen {
        Look::Same => {}
        Look::Gone => return Ok(true),
        Look::Unsure => return Ok(false),
        Look::Changed(e) => {
            log!("move: {path:?} copied, but it stays, changed since: {e:?}");
            p.last.changed.lock().unwrap().push((path.to_string(), e));
            return Ok(false);
        }
    }
    let Some(next) = next.filter(|_| !matches!(from, Store::Mtp(_))) else {
        return from.delete(path, Deletion::Permanent).await.map(|()| true);
    };
    let (gone, seen) = tokio::join!(from.delete(path, Deletion::Permanent), look(from, &next, p));
    let mut going = p.last.going.lock().unwrap();
    match seen {
        Ok(seen) => going.1 = Some((next, seen)),
        // Asked again at its turn, alone, and so those after it: a server may take one connection.
        Err(e) => {
            log!("move: {next:?} not looked at meanwhile: {e:?}");
            going.0.clear();
        }
    }
    gone.map(|()| true)
}

/// The size of the file `path`, about to be copied to `to`, its date noted for the copy
/// (`Progress::dates`) and, in a move, for the last look (`Last::dated`). An FTP server is asked
/// the date of a file to copy only when it listed none, and never for a copy to a server.
pub(super) async fn size(clip: &Clip, path: &str, to: &Store, p: &Progress) -> Result<u64, Error> {
    let (from, looked) = (&clip.op, clip.cut && !no_dates());
    let listed = from.listed_date(path);
    let ask = match from {
        Store::Sftp(_) => looked,
        Store::Ftp(_) => looked || listed.is_none() && !matches!(to, Store::Sftp(_) | Store::Ftp(_)),
        _ => false,
    };
    if !ask {
        let (size, date) = from.size_and_date(path).await?;
        p.dates.saw(path, &listed.map_or(date, |date| date.to_string()));
        return Ok(size);
    }
    let (size, date) = from.size_dated(path).await?;
    if looked {
        date.into_iter().for_each(|date| p.last.dated(path, date));
    }
    date.or(listed).into_iter().for_each(|date| p.dates.saw(path, &date.to_string()));
    Ok(size)
}

/// Before a move copies `lists`: the dates its folders were listed with (`Store::walk`) are
/// forgotten where the server, asked for the first file, says another one. It dates a file in two
/// ways, and every original would be told changed: their sizes are left to tell.
pub(super) async fn dates_agree(clip: &Clip, lists: &[super::List], p: &Progress) {
    if !clip.cut {
        return;
    }
    let first = {
        let dates = p.last.dates.lock().unwrap();
        let mut folders = lists.iter().filter(|l| l.first().is_some_and(|(s, _, _)| s.ends_with('/'))).flatten();
        folders.find_map(|(s, _, size)| Some((s, *size, *dates.get(s)?)))
    };
    let Some((path, size, was)) = first else { return };
    if no_dates() || clip.op.size_dated_now(path, (size, Some(was))).await.is_ok_and(|(_, now)| now.is_some_and(|now| now != was)) {
        log!("move: {path:?} dated {was} when listed, otherwise when asked: by their sizes alone");
        p.last.dates.lock().unwrap().clear();
    }
}

/// What `path` is like now; an error when nobody says it.
async fn look(from: &Store, path: &str, p: &Progress) -> Result<Look, Error> {
    #[cfg(test)]
    if ASKED.load(Ordering::Relaxed) == NEVER {
        return Ok(Look::Same);
    }
    let Some(size) = p.last.size(path).filter(|s| *s != NO_TRUE_SIZE) else { return Ok(Look::Same) };
    let was = p.last.dates.lock().unwrap().get(path).copied();
    let (now, date) = match from.size_dated_now(path, (size, was)).await {
        Ok(now) => now,
        Err(e) if originals::source_gone(&e) => return Err(e),
        // A server without SIZE says it in its listings.
        Err(e) => match listed(from, path, p).await? {
            Some(now) => (now, None),
            None if e.0 == NOT_FOUND && !from.there(path).await => return Ok(Look::Gone),
            None => return Err(e),
        },
    };
    if now == size || now == NO_TRUE_SIZE {
        let dated = was.zip(date).is_some_and(|(was, date)| was != date);
        return Ok(if dated { Look::Changed((FILE_CHANGED, format!("{}\u{1}", name(path)))) } else { Look::Same });
    }
    // A server whose answers do not agree: nobody may have touched the file.
    if !matches!(from, Store::Mtp(_)) && in_listing(from, path).await?.get(path) == Some(&size) {
        log!("move: {path:?} copied, but it stays: {size} bytes copied and listed, {now} when asked");
        return Ok(Look::Unsure);
    }
    Ok(Look::Changed((if now > size { FILE_GREW } else { FILE_SHRANK }, format!("{}\u{1}", name(path)))))
}

/// Why the file `path` of this computer, of `now` bytes, is no longer the one that was copied: another program
/// wrote in it since.
pub(super) async fn written_since(from: &Store, path: &str, now: u64, p: &Progress) -> Option<&'static str> {
    match p.last.size(path) {
        Some(sent) if now > sent => Some(FILE_GREW),
        Some(sent) if now < sent => Some(FILE_SHRANK),
        _ => p.last.rewritten(from, path).await.then_some(FILE_CHANGED),
    }
}

/// The original `path` was found changed (`why`): named, and its copy taken back, by `changed`.
pub(super) fn found_changed(path: &str, why: &'static str, p: &Progress) {
    p.last.changed.lock().unwrap().push((path.to_string(), (why, format!("{}\u{1}", name(path)))));
}

/// Whether the sidecar `side`, copied, is to stay: written in since, or nobody can tell. Asked before its photo
/// goes, which stays with it (R06.1: the `.xmp` was left there alone). The error is the source gone.
pub(super) async fn sidecar_stays(from: &Store, side: &str, p: &Progress) -> Result<bool, Error> {
    let looked = if from.local_file(side).is_some() {
        match from.size_now(side).await {
            Ok(now) => Ok(written_since(from, side, now, p).await.map_or(Look::Same, |why| Look::Changed((why, String::new())))),
            Err((NOT_FOUND, _)) => Ok(Look::Gone),
            Err(e) => Err(e),
        }
    } else {
        look(from, side, p).await
    };
    match looked {
        Ok(Look::Same | Look::Gone) => Ok(false),
        Ok(Look::Changed((why, _))) => {
            log!("move: {side:?} copied, but it stays with its photo, changed since: {why}");
            found_changed(side, why, p);
            Ok(true)
        }
        Err(e) if originals::source_gone(&e) => Err(e),
        Ok(Look::Unsure) | Err(_) => Ok(true),
    }
}

/// The size of `path` in the listing of its folder on an FTP server, read once for the originals
/// that go together. ponytail: in a long folder the last ones are told by a listing that old.
async fn listed(from: &Store, path: &str, p: &Progress) -> Result<Option<u64>, Error> {
    if !matches!(from, Store::Ftp(_)) {
        return Ok(None);
    }
    let dir = parent(path);
    if let Some((_, sizes)) = p.last.listed.lock().unwrap().as_ref().filter(|(d, _)| *d == dir) {
        return Ok(sizes.get(path).copied());
    }
    let sizes = in_listing(from, path).await?;
    let size = sizes.get(path).copied();
    *p.last.listed.lock().unwrap() = Some((dir, sizes));
    Ok(size)
}

/// The sizes of the files in the folder of `path`, as listed now.
async fn in_listing(from: &Store, path: &str) -> Result<HashMap<String, u64>, Error> {
    Ok(from.list(&parent(path)).await?.files.into_iter().map(|f| (f.path, f.size)).collect())
}

/// The originals found changed since the last time: their copies go (`take_back`), and they are
/// named as files not copied. One whose copy has to stay is only copied, not moved
/// (`Progress::kept`, counted already). Whether any copy went.
pub(super) async fn changed(to: &Store, p: &Progress) -> bool {
    let found = std::mem::take(&mut *p.last.changed.lock().unwrap());
    let mut went = false;
    for (path, e) in found {
        if take_back(to, &path, p).await {
            p.files.fetch_sub(1, Ordering::Relaxed);
            p.kept.fetch_sub(1, Ordering::Relaxed);
            p.failed.lock().unwrap().push((path, e));
            went = true;
        }
    }
    went
}

/// The copy of `path` this move made taken away from `to`, and the file it had replaced back in its
/// place: whether it went. It stays when that file cannot come back (deleted for good, on a phone
/// or a server), or when what is there is no longer the copy as it was made.
pub(super) async fn take_back(to: &Store, path: &str, p: &Progress) -> bool {
    let Some(sent) = p.last.sent.lock().unwrap().get(path).cloned() else { return false };
    let dest = sent.to.as_str();
    let away = p.did.lock().unwrap().iter().find_map(|d| match d {
        Did::Replaced { to, away } if to == dest => Some(away.clone()),
        _ => None,
    });
    if (sent.over && away.is_none()) || !ours(to, &sent).await || !can_return(away.clone()).await {
        log!("move: the copy {dest:?} of {path:?}, changed since, stays");
        return false;
    }
    match to.delete(dest, Deletion::Permanent).await {
        Ok(()) | Err((NOT_FOUND, _)) => {}
        Err(e) => {
            log!("move: the copy {dest:?} of {path:?}, changed since, not removed: {e:?}");
            return false;
        }
    }
    let back = match away {
        Some(away) => tokio::task::spawn_blocking(move || crate::replaced::back_now(&away)).await.is_ok_and(|r| r.is_ok()),
        None => true,
    };
    p.did.lock().unwrap().retain(|d| match d {
        Did::Item { from, to } | Did::Part { from, to } => from != path || to != dest,
        // Still in the trash: Undo brings it back.
        Did::Replaced { to, .. } => !back || to != dest,
        _ => true,
    });
    p.made.lock().unwrap().retain(|made| made != dest);
    p.touched.lock().unwrap().push(parent(dest));
    p.came_into(parent(dest));
    true
}

/// Whether what is at the place of the copy `sent` is still that copy, as far as it can be told.
async fn ours(to: &Store, sent: &Sent) -> bool {
    let made = to.local_file(&sent.to).and_then(|f| f.symlink_metadata().ok()?.modified().ok());
    made == sent.made && to.size(&sent.to).await == Ok(sent.size)
}

/// Whether the replaced file, if there was one, is still in the trash.
async fn can_return(away: Option<Away>) -> bool {
    let Some(away) = away else { return true };
    tokio::task::spawn_blocking(move || crate::replaced::there(&away, &Trash::read(std::iter::once(&away)))).await.unwrap_or(false)
}

/// Measures only (`spb_move_speed_live`): as the app does, for the sizes alone, or not at all.
#[cfg(test)]
pub(super) const AHEAD: usize = 0;
#[cfg(test)]
pub(super) const SIZES: usize = 1;
#[cfg(test)]
pub(super) const NEVER: usize = 2;
#[cfg(test)]
pub(super) static ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(AHEAD);

/// Whether a measure leaves the dates out (`ASKED`).
#[cfg(test)]
fn no_dates() -> bool {
    ASKED.load(Ordering::Relaxed) != AHEAD
}
#[cfg(not(test))]
const fn no_dates() -> bool {
    false
}
