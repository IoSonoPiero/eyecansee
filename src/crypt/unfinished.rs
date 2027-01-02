//! The originals of a destruction cut short. Each is given a name that says nothing, written over
//! where that helps, and deleted (`originals::file`): a program closed by force or a power cut leaves
//! one under that name, whole or in part in clear, and those whose turn had not come under their own.
//! Before the first of a job is touched they are all written down among the program's own data, on the
//! disk, or none is touched; the note goes with the last one deleted or at Cancel, and what is left of it is followed at
//! the next start, away from the window (`part::tidy`).
//!
//! The next start asks nobody about the one under a hidden name, which can be whole, so it writes it
//! over and deletes it, as the job would have, only when nothing is in doubt: the note is one of ours, and whole; the file is the one written down, by its size and by
//! what tells it from any other on its disk; and the encrypted file is there, and whole. If one of
//! these is missing the file stays as it is, the log says why, and the note waits for another start; the
//! user is told, and asked (`Remaining`, `crypt_left`). Those under their own names are only asked
//! about, until an answer is given, and only if they are as they were encrypted: one changed since,
//! moved or renamed is the user's.
//!
//! Whole, without the password: as long as it was, and with the SHA-256 of the bytes written when it
//! was made. Those are the bytes that `verify` then read again from the disk, decrypted, and found as
//! the originals: if they are all there, so is what they hold.
//!
//! Another disk can be at that path by then, a stick after another: nothing there is looked at, and what
//! is not there is not gone. The note waits for the disk it was written of, known by its own identity
//! (`disk::volume`), or, where that is not known, by the encrypted file; for a year (`AT_MOST`).
//!
//! The note has no password, no content, and neither the name that an original had nor the identity of
//! its disk: only a SHA-256 of each, that finds the file in its folder and tells the disk. The log does
//! not have that name either.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use ring::digest::{Context, SHA256};

use super::list::{self, Original, Stamp};
use super::verify::Checked;
use super::{Left, disk, originals, part};

/// How a note begins and ends: one cut short while it was written has no end.
const START: &str = "EyeCanSee originals 4";
const END: &str = "end";
/// The ending of the name of a note, among those of `part`.
const NOTE: &str = "originals";

/// How many days a note waits for a disk that never comes back.
const AT_MOST: u32 = 365;
/// The days between two starts are counted up to so many: more is a clock put right, or wrong.
const BETWEEN: i64 = 100;

/// SHA-256, in hexadecimal.
pub(super) type Print = String;

/// What goes through to `inner`, and its SHA-256.
pub(super) struct Printed<W> {
    inner: W,
    sum: Context,
}

impl<W> Printed<W> {
    pub(super) fn new(inner: W) -> Self {
        Self { inner, sum: Context::new(&SHA256) }
    }

    pub(super) fn end(self) -> (W, Print) {
        (self.inner, hex(self.sum))
    }
}

impl<W: Write> Write for Printed<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.sum.update(&buf[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn hex(sum: Context) -> Print {
    sum.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// The SHA-256 of the name of an original in the encrypted file of `print`, or of what tells its disk.
fn name_print(print: &str, name: &OsStr) -> Print {
    let mut sum = Context::new(&SHA256);
    sum.update(print.as_bytes());
    sum.update(name.as_encoded_bytes());
    hex(sum)
}

/// The disk of the folder `dir` now, as a note with the encrypted file of `print` has it (one of `part`,
/// with the path of its file).
pub(super) fn disk_print(print: &str, dir: &Path) -> Option<Print> {
    disk::volume(dir).map(|id| name_print(print, id.as_ref()))
}

/// A date as a note has it.
fn date(modified: Option<SystemTime>) -> String {
    modified.map_or_else(String::new, |at| match at.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(after) => after.as_nanos().to_string(),
        Err(before) => format!("-{}", before.duration().as_nanos()),
    })
}

/// An original about to be given the hidden name `path`.
struct One {
    path: PathBuf,
    len: u64,
    /// `disk::lasting`; `None`: its disk has nothing that tells it, and it is never deleted here.
    id: Option<(u64, u64)>,
    /// `date` of its last change, as it was encrypted.
    modified: String,
    /// `name_print` of its own name.
    name: Print,
    /// `disk_print` of its folder; `None`: not known.
    disk: Option<Print>,
}

/// An original that a start did not delete, still there: for the user to decide.
#[derive(Clone, Debug)]
pub(crate) struct Remaining {
    pub(crate) path: PathBuf,
    pub(crate) len: u64,
    note: PathBuf,
    /// The hidden name that the note has for it: `path`, unless its turn had not come.
    hidden: PathBuf,
    /// As it was found.
    stamp: Stamp,
    /// The disk it was found on (`disk::volume`); `None`: not known.
    disk: Option<String>,
    /// The encrypted file, as it was found whole. `None`: it was not, and this may be the only copy.
    sealed: Option<(PathBuf, Stamp)>,
}

struct Note {
    /// The encrypted file, how long it is, and its SHA-256.
    sealed: PathBuf,
    len: u64,
    print: Print,
    files: Vec<One>,
    /// The day (`today`) of the last start that followed it, and for how many its disk was not there.
    seen: i64,
    waited: u32,
}

/// The days since 1970, by the clock of the computer.
fn today() -> i64 {
    const DAY: u64 = 24 * 60 * 60;
    match SystemTime::now().duration_since(SystemTime::UNIX_EPOCH) {
        Ok(after) => (after.as_secs() / DAY) as i64,
        Err(before) => -((before.duration().as_secs() / DAY) as i64),
    }
}

/// Where the notes are: with the program's data, not in the cache, which anyone can empty.
pub(crate) fn folder() -> Option<PathBuf> {
    Some(crate::component::dir()?.parent()?.join("originals"))
}

/// An original about to be deleted, the hidden name it is to have, or why it stays, and how it goes.
pub(super) type Turn<'a, W> = (&'a Original, Result<PathBuf, Left>, W);

/// Writes down that `files`, each with the hidden name it is to have, are about to be deleted, being
/// in the encrypted file of `checked`: the note, on the disk when this returns. One that cannot be in it
/// stays as it is, `Left::Refused` from here on, and so do all of them without it (a full disk): cut short,
/// it would be there for good, in clear under a name nobody knows (audit 30/12 X30.1, D500).
pub(super) fn write<W>(checked: &Checked, files: &mut [Turn<W>]) -> Option<PathBuf> {
    written(checked, files).unwrap_or_else(|e| {
        log!("crypt: the originals about to be deleted not written down, and so left: {e}");
        for (_, hidden, _) in files.iter_mut().filter(|(_, hidden, _)| hidden.is_ok()) {
            *hidden = Err(Left::Refused(e.to_string()));
        }
        None
    })
}

/// The work of `write`; an error: there is no note.
fn written<W>(checked: &Checked, files: &mut [Turn<W>]) -> std::io::Result<Option<PathBuf>> {
    let (sealed, len, print) = checked.whole().ok_or(std::io::ErrorKind::InvalidInput)?;
    let sealed = as_text(sealed)?;
    let mut disks: HashMap<&Path, Option<Print>> = HashMap::new();
    let mut noted = Vec::with_capacity(files.len());
    for (one, hidden, _) in files.iter_mut() {
        let one: &Original = one;
        let Ok(name) = &*hidden else { continue };
        match as_text(name) {
            Ok(path) => noted.push(One {
                path,
                len: one.stamp.len,
                id: list::open(&one.path).ok().and_then(|(file, _)| disk::lasting(&file)),
                modified: date(one.stamp.modified),
                name: name_print(print, one.path.file_name().unwrap_or_default()),
                disk: disks.entry(one.path.parent().unwrap_or(Path::new(""))).or_insert_with_key(|dir| disk_print(print, dir)).clone(),
            }),
            Err(e) => {
                log!("crypt: {:?} cannot be written down, and so left: {e}", one.path);
                *hidden = Err(Left::Refused(e.to_string()));
            }
        }
    }
    if noted.is_empty() {
        return Ok(None);
    }
    let text = Note { sealed, len, print: print.into(), files: noted, seen: today(), waited: 0 }.text().ok_or_else(not_text)?;
    let dir = folder().ok_or(std::io::ErrorKind::NotFound)?;
    part::new_note(&dir, NOTE, &text, true).map(Some)
}

/// `path`, whole, as a note can have it: an error if it is not text.
fn as_text(path: &Path) -> std::io::Result<PathBuf> {
    std::path::absolute(path).and_then(|path| if path.to_str().is_some() { Ok(path) } else { Err(not_text()) })
}

/// The system's words for a name that is not text: EILSEQ, ERROR_NO_UNICODE_TRANSLATION.
fn not_text() -> std::io::Error {
    std::io::Error::from_raw_os_error(if cfg!(windows) { 1113 } else { 84 })
}

/// Whether `note` is one of these, by its name.
pub(super) fn is_note(note: &Path) -> bool {
    note.extension().is_some_and(|e| e == NOTE)
}

impl Note {
    /// `None`: a path is not text (`as_text`): never a note without one of its files.
    fn text(&self) -> Option<String> {
        let line = |one: &One| {
            let id = one.id.map(|(disk, number)| format!("{disk}-{number}")).unwrap_or_default();
            Some(format!("{}\0{}\0{id}\0{}\0{}\0{}\0", one.path.to_str()?, one.len, one.modified, one.name, one.disk.as_deref().unwrap_or_default()))
        };
        let files = self.files.iter().map(line).collect::<Option<Vec<_>>>()?;
        Some(format!("{START}\0{}\0{}\0{}\0{}\0{}{}\0{}\0{END}", self.sealed.to_str()?, self.len, self.print, files.len(), files.concat(), self.seen, self.waited))
    }

    /// `None`: not a whole note of ours.
    fn read(text: &str) -> Option<Self> {
        let mut parts = text.split('\0');
        let mut next = || parts.next();
        if next()? != START {
            return None;
        }
        let (sealed, len, print) = (PathBuf::from(next()?), next()?.parse().ok()?, next()?.to_string());
        let count: usize = next()?.parse().ok()?;
        let mut files = Vec::new();
        for _ in 0..count {
            let (path, len) = (PathBuf::from(next()?), next()?.parse().ok()?);
            let id = match next()? {
                "" => None,
                id => id.split_once('-').and_then(|(disk, number)| Some((disk.parse().ok()?, number.parse().ok()?))),
            };
            let (modified, name, disk) = (next()?.to_string(), next()?.to_string(), Some(next()?.to_string()).filter(|d| !d.is_empty()));
            // Only a name that `originals` gives.
            if !path.is_absolute() || !originals::is_hidden(path.file_name()?.to_str()?) {
                return None;
            }
            files.push(One { path, len, id, modified, name, disk });
        }
        let (seen, waited) = (next()?.parse().ok()?, next()?.parse().ok()?);
        (next()? == END && next().is_none() && sealed.is_absolute()).then_some(Self { sealed, len, print, files, seen, waited })
    }

    /// For how many days its disk was not there, up to `today`. The clock can be wrong at any start: a
    /// leap of it, back or ahead, counts for a day, so that it neither makes a year of a few days nor
    /// keeps the note until a day far ahead.
    fn waited_by(&self, today: i64) -> u32 {
        self.waited.saturating_add(match today.saturating_sub(self.seen) {
            0 => 0,
            days @ 1..=BETWEEN => days as u32,
            _ => 1,
        })
    }

    /// The encrypted file, as it is on the disk now, if it is whole.
    fn sealed_now(&self) -> Result<Stamp, String> {
        whole_now(&self.sealed, (self.len, &self.print), || false)
    }
}

/// The encrypted file at `path`, as it is on the disk now, if it is whole: `len` bytes, with the SHA-256
/// `print`, not touched while they are read. `stop`: asked at every piece.
pub(super) fn whole_now(path: &Path, (len, print): (u64, &str), stop: impl Fn() -> bool) -> Result<Stamp, String> {
    let failed = |e| format!("the encrypted file {path:?} cannot be read: {e}");
    let (mut file, stamp) = list::open(path).map_err(failed)?;
    let changed = || format!("the encrypted file {path:?} is not as it was");
    if stamp.len != len {
        return Err(changed());
    }
    let mut sum = Context::new(&SHA256);
    let mut buf = vec![0; 1 << 20];
    loop {
        if stop() {
            return Err(format!("the encrypted file {path:?} not read to its end: stopped"));
        }
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => sum.update(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(failed(e)),
        }
    }
    if hex(sum) == print && Stamp::of(&file).is_ok_and(|now| now == stamp) { Ok(stamp) } else { Err(changed()) }
}

/// `sealed` (`whole_now`), when it tells whether the encrypted file is whole. An error: another program has it
/// open now (`windows`: on Windows, ERROR_SHARING_VIOLATION or ERROR_LOCK_VIOLATION): it is there, and it can
/// be read at another start (R15.2: the user was told that the original may be the only copy).
pub(super) fn known<T>(windows: bool, sealed: Result<T, String>) -> std::io::Result<Result<T, String>> {
    let code = sealed.as_ref().err().and_then(|why| crate::fault::os_code(why));
    match code {
        Some(code @ (32 | 33)) if windows => Err(std::io::Error::from_raw_os_error(code)),
        _ => Ok(sealed),
    }
}

/// What a folder holds, by the `name_print` of each name; `None`: it cannot be read.
type Names = Option<HashMap<Print, PathBuf>>;

fn names(dir: &Path, print: &str) -> Names {
    let entries = std::fs::read_dir(dir).ok()?.collect::<Result<Vec<_>, _>>().ok()?;
    Some(entries.iter().map(|e| (name_print(print, &e.file_name()), e.path())).collect())
}

/// At a start, away from the window: the originals of `note` still under their hidden names deleted,
/// and those to ask about added to `left`. The note stays with those that wait for an answer or for
/// another start; with none it goes, and so does one that is not of ours.
pub(super) fn finish(note: &Path, left: &mut Vec<Remaining>) {
    finish_on(today(), note, left);
}

/// `finish`, on the day `today`.
pub(super) fn finish_on(today: i64, note: &Path, left: &mut Vec<Remaining>) {
    let Ok(text) = std::fs::read_to_string(note) else { return };
    let Some(said) = Note::read(&text) else {
        // Cut short while it was written: no original was touched yet.
        log!("crypt: {note:?} is not a whole note of originals: nothing deleted");
        return part::forget(Some(note));
    };
    // Read whole only when there is something to delete or to ask, and once.
    let mut read = None;
    let mut sealed = || read.get_or_insert_with(|| said.sealed_now()).clone().map(|stamp| (said.sealed.clone(), stamp));
    let mut folders: HashMap<&Path, Names> = HashMap::new();
    let mut disks: HashMap<&Path, Option<Print>> = HashMap::new();
    // Those of a disk that is not there, too.
    let (mut waiting, mut away) = (HashSet::new(), HashSet::new());
    let mut ask = |found: std::io::Result<Option<Remaining>>| match found {
        Ok(one) => one.map(|one| left.push(one)).is_some(),
        // Not known how it is: at another start.
        Err(_) => true,
    };
    for one in &said.files {
        let dir = one.path.parent().unwrap_or(Path::new(""));
        // Whether the disk there is its own; `None`: not known.
        let its_disk = if part::folder_there(&one.path) { one.on(disks.entry(dir).or_insert_with(|| disk_print(&said.print, dir)).as_deref()) } else { Some(false) };
        let waits = if its_disk == Some(false) {
            // Not connected now, or another one in its place: at another start.
            away.insert(&one.path);
            true
        } else if part::gone(&one.path) {
            // Deleted, or its turn had not come. With neither there, on a disk not known, only the
            // encrypted file tells that this is its folder.
            let names = folders.entry(dir).or_insert_with(|| names(dir, &said.print));
            let own = names.as_ref().and_then(|n| n.get(&one.name));
            let asked = own.is_some_and(|own| ask(one.remaining(note, own, &mut sealed)));
            let elsewhere = !asked && names.is_some() && its_disk.is_none() && sealed().is_err();
            if elsewhere {
                away.insert(&one.path);
            }
            asked || names.is_none() || elsewhere
        } else if let Err(why) = one.delete(&mut sealed) {
            log!("crypt: {:?}, an original whose deletion was cut short, left as it is: {why}", one.path);
            ask(one.remaining(note, &one.path, &mut sealed));
            true
        } else {
            log!("crypt: {:?}, an original whose deletion was cut short, deleted", one.path);
            false
        };
        if waits {
            waiting.insert(&one.path);
        }
    }
    let waited = if away.is_empty() { 0 } else { said.waited_by(today) };
    let too_long = waited >= AT_MOST;
    if too_long {
        log!("crypt: {} originals of a destruction cut short forgotten, their disk not there for {waited} days", away.len());
    }
    settle(note, Some((today, waited)), |one| waiting.contains(&one.path) && !(too_long && away.contains(&one.path)));
}

/// Takes out of `note` the files that do not `wait` any more; with the last one it goes. `followed`: its
/// `seen` and `waited` from now on.
fn settle(note: &Path, followed: Option<(i64, u32)>, wait: impl Fn(&One) -> bool) {
    // Two windows can be answered one right after the other, each on a thread.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(mut said) = std::fs::read_to_string(note).ok().and_then(|text| Note::read(&text)) else { return };
    let (wait, over): (Vec<_>, Vec<_>) = said.files.into_iter().partition(wait);
    said.files = wait;
    let dated = followed.filter(|now| *now != (said.seen, said.waited));
    (said.seen, said.waited) = dated.unwrap_or((said.seen, said.waited));
    erase_traces(&said.print, &over);
    if said.files.is_empty() {
        part::forget(Some(note));
    } else if (!over.is_empty() || dated.is_some())
        && let Some(text) = said.text()
    {
        part::note_again(note, &text);
    }
}

/// The thumbnails and the data of those of `over` that are gone, out of the cache: the job that was to
/// do it at its end (`crypt_job`) was cut short. By the names the cache has: the note has none, and on
/// Windows its folders have the "\\?\" that those of the cache have not. In their folder, or in another that
/// led there, with the size and the date they had; or in a share of the network, whose folders lead nowhere
/// else (CACRET), with any: no file is there any more.
fn erase_traces(print: &str, over: &[One]) {
    if over.is_empty() {
        return;
    }
    let names: HashSet<&Print> = over.iter().map(|one| &one.name).collect();
    let folders: HashSet<PathBuf> = over.iter().filter_map(|one| one.path.parent()).map(|dir| PathBuf::from(&*crate::source::shown_path(&dir.to_string_lossy()))).collect();
    let as_they_were: HashSet<(&Print, u64, &str)> = over.iter().map(|one| (&one.name, one.len, one.modified.as_str())).collect();
    // One changed since it was seen through a link has neither (R15.4): its folder, asked to the disk
    // only for those of these names.
    let real: HashSet<PathBuf> = over.iter().filter_map(|one| one.path.parent()?.canonicalize().ok()).collect();
    let ours = |f: &crate::source::File| {
        let path = Path::new(&f.path);
        let Some(name) = path.file_name().map(|name| name_print(print, name)) else { return false };
        let date = || f.modified.parse::<jiff::Timestamp>().map(|at| at.as_nanosecond().to_string()).unwrap_or_default();
        let there = |dir: &Path| folders.contains(dir) || dir.canonicalize().is_ok_and(|dir| real.contains(&dir));
        names.contains(&name) && (path.parent().is_some_and(|dir| there(dir) || shared(dir)) || as_they_were.contains(&(&name, f.size, &date()))) && part::gone(path)
    };
    let paths: Vec<String> = crate::thumbcache::kept().into_iter().filter(ours).map(|f| f.path).collect();
    if !paths.is_empty() {
        let n = paths.len();
        crate::thumbcache::erase("", paths, Vec::new(), move |ok| log!("crypt: the thumbnails and data of {n} originals of a destruction cut short erased: {ok}"));
    }
}

/// Whether the folder `dir` is of a share of the network.
fn shared(dir: &Path) -> bool {
    #[cfg(test)]
    if crate::watch::AS_NETWORK.get() {
        return true;
    }
    crate::devices::on_network(dir)
}

/// The user keeps `files`: they are not asked about any more.
pub(crate) fn keep(files: &[Remaining]) {
    let notes: HashSet<&Path> = files.iter().map(|f| f.note.as_path()).collect();
    let kept: HashSet<&Path> = files.iter().map(|f| f.hidden.as_path()).collect();
    for note in notes {
        settle(note, None, |one| !kept.contains(one.path.as_path()));
    }
    log!("crypt: {} originals kept, not asked about any more", files.len());
}

impl One {
    /// Whether it was on the disk `now` (`disk_print`). `None`: one of the two is not known.
    fn on(&self, now: Option<&str>) -> Option<bool> {
        Some(self.disk.as_deref()? == now?)
    }

    /// Destroyed, if it is the file written down and the encrypted one, `sealed`, is whole.
    fn delete(&self, sealed: impl FnOnce() -> Result<(PathBuf, Stamp), String>) -> Result<(), String> {
        let (file, stamp) = list::open(&self.path).map_err(|e| e.to_string())?;
        if stamp.len != self.len {
            return Err("its size is another".into());
        }
        if self.id.is_none() || disk::lasting(&file) != self.id {
            return Err("not known to be the same file".into());
        }
        let (path, whole) = sealed()?;
        // Looked at again for each: it can go while the others are deleted.
        if !list::open(&path).is_ok_and(|(_, now)| now == whole) {
            return Err(format!("the encrypted file {path:?} is not as it was"));
        }
        // Windows: opened again to be written over, which nobody else may have it open for.
        drop(file);
        originals::left_over(&self.path, &stamp, &self.path).map_err(|left| format!("{left:?}"))
    }

    /// What to ask about it, not deleted and at `path`, its hidden name or its own; `None`, and the log
    /// says why: it is not the file written down. An error: how it is cannot be known now, and without
    /// that nobody could tell later whether it is still so.
    fn remaining(&self, note: &Path, path: &Path, sealed: impl FnOnce() -> Result<(PathBuf, Stamp), String>) -> std::io::Result<Option<Remaining>> {
        let no = |why: &str| {
            log!("crypt: the original of {:?} not asked about: {why}", self.path);
            Ok(None)
        };
        // Itself, not what a link leads to.
        let Some(meta) = path.symlink_metadata().ok().filter(|meta| meta.is_file() && meta.len() == self.len) else {
            return no("another item, or another size");
        };
        // Under the hidden name it can be written over in part, by us.
        if path != self.path && date(meta.modified().ok()) != self.modified {
            return no("changed since");
        }
        // It may be open in another program now.
        let (file, stamp) = list::peek(path).inspect_err(|e| log!("crypt: the original of {:?} not asked about now: {e}", self.path))?;
        // The number of a disk can change (`disk::lasting`), not that of a file on it.
        if let (Some((disk, number)), Some((now, n))) = (self.id, disk::lasting(&file))
            && disk == now
            && number != n
        {
            return no("another file");
        }
        let sealed = known(cfg!(windows), sealed()).inspect_err(|why| log!("crypt: the original of {:?} not asked about now: {why}", self.path))?;
        if let Err(why) = &sealed {
            log!("crypt: the original of {:?} may be the only copy: {why}", self.path);
        }
        let disk = disk::volume(path.parent().unwrap_or(Path::new("")));
        Ok(Some(Remaining { path: path.into(), len: self.len, note: note.into(), hidden: self.path.clone(), stamp, disk, sealed: sealed.ok() }))
    }
}

impl Remaining {
    /// Its encrypted file was not found, or not whole: this may be the only copy.
    pub(crate) fn alone(&self) -> bool {
        self.sealed.is_none()
    }

    /// Its turn had not come: whole, under its own name.
    pub(crate) fn unreached(&self) -> bool {
        self.path != self.hidden
    }

    /// Its encrypted file is there, as it was found whole.
    fn sealed_there(&self) -> bool {
        self.sealed.as_ref().is_some_and(|(path, whole)| list::open(path).is_ok_and(|(_, now)| now == *whole))
    }

    /// Whether the disk at its path is still the one it was found on, and not another put there since.
    /// Not known, a file there is looked at by itself; of one `gone` the encrypted file tells, as `finish`.
    fn its_disk(&self, gone: bool) -> bool {
        match (&self.disk, disk::volume(self.path.parent().unwrap_or(Path::new("")))) {
            (Some(found), Some(now)) => *found == now,
            _ => !gone || self.sealed_there(),
        }
    }

    /// Destroyed, as the user asked, if it is still the file asked about, and its encrypted file, when
    /// there was one, is as it was; then its note, if nothing else of it is left. Cut short too, it has
    /// the hidden name of the note, where the next start finds it.
    pub(crate) fn delete(&self) -> Result<(), Left> {
        let gone = part::gone(&self.path);
        if !self.its_disk(gone) {
            // Not found, on both systems.
            return Err(Left::Refused(std::io::Error::from_raw_os_error(2).to_string()));
        }
        if !gone {
            let (file, stamp) = list::open(&self.path).map_err(|e| Left::Refused(e.to_string()))?;
            if stamp != self.stamp {
                return Err(Left::Changed);
            }
            if let Some((sealed, whole)) = &self.sealed {
                super::verify::there(sealed, whole)?;
            }
            drop(file);
            originals::left_over(&self.path, &stamp, &self.hidden)?;
            log!("crypt: the original of {:?}, of a destruction cut short, deleted as asked", self.hidden);
        }
        settle(&self.note, None, |one| one.path != self.hidden);
        Ok(())
    }
}
