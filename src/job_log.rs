//! What this window has hidden on a disk or a server, written down in the cache folder, so that what a
//! close by force, a power cut or a server that went away left goes by itself (D16E): the hidden file a
//! new one is written as until it is whole (`trash::paste_name`, `replace::fresh`) stayed for good.
//!
//! One file for each window, `<cache>/left/<window>.log`, held locked for as long as the window runs:
//! one that can be locked is of a window that is no more. A line is written before the hidden file is
//! made, another once it is gone. At the start of a window the lines of the windows that are no more
//! become its own (`adopt`), and each waits until its place is there: a disk of this computer is looked
//! at right then, a server only once the user opens it (`reached`), never by itself.
//!
//! What goes is never looked for: only the very path of a line, and only if
//! - its name is one of ours, with its 8 digits, and it is a plain file, no link and no folder;
//! - it is on the disk it was written on (`crypt::volume`): on another, or one that does not say, it waits;
//! - on a server, or a share of the network, it has stayed as it is for 5 minutes (`trash::settled`),
//!   by the clock of this process: another computer with a copy of this cache may be writing it;
//! - what has its true name, if anything, is not shorter: where a rename takes two steps, or the hidden
//!   file is copied as it cannot be renamed, the hidden one may be the only one whole;
//! - no other name may have its bytes: on Windows never on FAT and exFAT, which do not say (`untold_names`).
//!
//! The date of a line serves to forget it, never to let a file go.
//!
//! The originals a job put aside are in the same log, and nothing here touches them: `aside`.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::proc_lock::Held;
use crate::source::{self, Store};
use crate::trash::QUIET;

mod aside;

use aside::Aside;
pub(crate) use aside::{job, jobs_over, left};

/// A new file from this size on has its line written to the disk before it is made: for each of many
/// small ones the paste would wait for the disk.
const LARGE: u64 = 8 << 20;
/// A line older than this is forgotten, in seconds.
const MAX_AGE: u64 = 30 * 24 * 3600;
/// A log longer than this, and twice what it was then, begins anew with what it still has to tell.
const LONG: u64 = 64 << 10;
/// How long the disk of a folder is taken for the one just asked (`disk_of`). A stick changed meanwhile:
/// its line tells the other one, and nothing goes.
const SAME_DISK: Duration = Duration::from_secs(1);

/// A hidden file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Piece {
    /// Its number in its log.
    n: u64,
    /// The server (`Server::place`); "" on this computer.
    place: String,
    /// The hidden path, whole on this computer, and the one it was to have.
    path: String,
    wanted: String,
    /// The disk of this computer it is on (`crypt::volume`); none on a server and on a share.
    disk: Option<String>,
    /// On a share of the network mounted here.
    share: bool,
    /// When it was written down, in Unix seconds.
    at: u64,
    /// It could not be deleted: not tried again by this window.
    #[serde(skip)]
    refused: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Line {
    Piece(Piece),
    Aside(Aside),
    /// That of this number is over.
    Done(u64),
}

/// The log of this window.
struct Log {
    dir: PathBuf,
    /// Made at its first line.
    file: Option<(Held, PathBuf)>,
    /// It could not be made, or locked, or the disk takes it no more: nothing is written down, nor tidied up.
    refused: bool,
    /// Its name is not on the disk yet; nor are its last lines.
    new: bool,
    unsynced: bool,
    /// It tells of something that is over, which could not be written in it.
    behind: bool,
    len: u64,
    /// As long as it was when it last began anew.
    short: u64,
    next: u64,
    /// Those this window is writing.
    live: Vec<Piece>,
    /// Those left, of this window or of others, that wait for their place.
    waiting: Vec<Piece>,
    /// The jobs of this window on their way.
    jobs: Vec<Aside>,
    /// What jobs that are no more may have left aside, of this window or of others.
    asides: Vec<Aside>,
    /// For `trash::settled`.
    seen: BTreeMap<String, (u64, String, Instant)>,
}

/// What becomes of a piece that waits.
#[derive(Debug, PartialEq)]
enum Fate {
    /// Gone, or not to be touched: its line goes, with why.
    Over(&'static str),
    /// Its place is not there.
    Wait,
    /// It may be another computer's: to be looked at again after `QUIET`.
    Later,
    Refused,
}

static LOG: LazyLock<Mutex<Log>> = LazyLock::new(|| Mutex::new(Log::new(folder().unwrap_or_default())));

fn folder() -> Option<PathBuf> {
    Some(crate::thumbcache::cache_dir()?.join("left"))
}

fn lock(log: &Mutex<Log>) -> MutexGuard<'_, Log> {
    log.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Log {
    fn new(dir: PathBuf) -> Self {
        let refused = dir.as_os_str().is_empty();
        Log { dir, file: None, refused, new: true, unsynced: false, behind: false, len: 0, short: 0, next: 0, live: Vec::new(), waiting: Vec::new(), jobs: Vec::new(), asides: Vec::new(), seen: BTreeMap::new() }
    }

    /// The file made and locked, unless it is already; `false` where it cannot be.
    fn open(&mut self) -> bool {
        if self.file.is_some() || self.refused {
            return self.file.is_some();
        }
        let _ = std::fs::create_dir_all(&self.dir);
        for n in 0..64 {
            let path = self.dir.join(format!("{}-{n}.log", crate::other_windows::id()));
            let file = match crate::temp_file::new_private(&path) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                file => file,
            };
            match file.map(crate::proc_lock::take) {
                // Taken for a dead one by a window that starts, in between: that one removes it.
                Ok(Err(())) => {}
                Ok(Ok(Some(held))) if crate::crypt::is_at(&held, &path) => {
                    self.file = Some((held, path));
                    return true;
                }
                Ok(Ok(Some(_))) => {}
                Ok(Ok(None)) => {
                    log!("job log: {path:?} cannot be locked: nothing written down, nor tidied up");
                    let _ = std::fs::remove_file(&path);
                    break;
                }
                Err(e) => {
                    log!("job log: not made in {:?}: {e}", self.dir);
                    break;
                }
            }
        }
        self.refused = true;
        false
    }

    /// `line` written at the end; refused (a full disk), none of it stays.
    fn write(&mut self, line: &Line) -> bool {
        let Some((held, _)) = self.file.as_ref() else { return false };
        let Ok(mut text) = serde_json::to_vec(line) else { return false };
        text.push(b'\n');
        let mut file: &File = held;
        if let Err(e) = file.write_all(&text) {
            log!("job log: not written: {e}");
            let _ = file.set_len(self.len).and_then(|()| file.seek(SeekFrom::Start(self.len)));
            return false;
        }
        self.len += text.len() as u64;
        self.unsynced = true;
        true
    }

    /// The number of the next line; `None` where nothing can be written down.
    fn number(&mut self) -> Option<u64> {
        let n = self.open().then_some(self.next)?;
        self.next += 1;
        Some(n)
    }

    /// `piece` written down, with a number of this log.
    fn add(&mut self, mut piece: Piece) -> Option<Piece> {
        piece.n = self.number()?;
        self.write(&Line::Piece(piece.clone())).then_some(piece)
    }

    /// The line `n` is over.
    fn done(&mut self, n: u64) {
        self.live.retain(|p| p.n != n);
        self.waiting.retain(|p| p.n != n);
        self.jobs.retain(|j| j.n != n);
        self.asides.retain(|a| a.n != n);
        if self.len >= LONG.max(2 * self.short) && self.anew() {
            return;
        }
        self.behind |= !self.write(&Line::Done(n)) && !self.anew();
    }

    /// The log written again from its start, with what it still has to tell alone; `false`: it could not be.
    /// The lines are those of before, in their order, over the old ones, and the rest is cut off only then:
    /// closed by force in between, what was over still is, as no line is left without the one after it that
    /// says so, and what was not is still told.
    fn anew(&mut self) -> bool {
        let pieces = self.live.iter().chain(&self.waiting).map(|p| (p.n, serde_json::to_vec(&Line::Piece(p.clone()))));
        let asides = self.jobs.iter().chain(&self.asides).map(|a| (a.n, serde_json::to_vec(&Line::Aside(a.clone()))));
        let mut lines: Vec<(u64, Vec<u8>)> = pieces.chain(asides).filter_map(|(n, line)| Some((n, line.ok()?))).collect();
        lines.sort_unstable_by_key(|(n, _)| *n);
        let text: Vec<u8> = lines.into_iter().flat_map(|(_, line)| line.into_iter().chain(*b"\n")).collect();
        let Some((held, _)) = &self.file else { return false };
        let (mut file, len): (&File, _) = (held, text.len() as u64);
        let written = file.seek(SeekFrom::Start(0)).and_then(|_| file.write_all(&text)).and_then(|()| file.set_len(len));
        if let Err(e) = written {
            log!("job log: not written anew: {e}");
            let _ = file.seek(SeekFrom::Start(self.len));
            return false;
        }
        (self.len, self.short, self.unsynced, self.behind) = (len, len, true, false);
        true
    }

    /// The log goes, and this window has none any more.
    fn give_up(&mut self) {
        if let Some((held, path)) = self.file.take() {
            let gone = (held.set_len(0), std::fs::remove_file(&path));
            log!("job log: the disk does not take it, so it goes: {gone:?}");
        }
        (self.refused, self.unsynced, self.behind) = (true, false, false);
    }

    fn live(&self, (place, path): &(String, String)) -> Option<Piece> {
        self.live.iter().find(|p| p.place == *place && p.path == *path).cloned()
    }

    /// The live `piece`, left where it is, waits for its place from now on.
    fn left(&mut self, piece: Piece) {
        self.live.retain(|p| p.n != piece.n);
        self.waiting.push(piece);
    }
}

/// What was written so far, on the disk when this returns; `false`: the disk refused it. Not under the lock: a
/// slow disk holds only who asks.
fn sync(log: &Mutex<Log>) -> bool {
    /// One at a time: what another thread is writing to the disk is not there yet.
    static ASKING: Mutex<()> = Mutex::new(());
    let _one = ASKING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut now = lock(log);
    let Some((held, _)) = now.file.as_ref().filter(|_| now.unsynced) else { return true };
    let Ok(file) = held.try_clone() else { return false };
    let new = std::mem::take(&mut now.new);
    let dir = new.then(|| now.dir.clone());
    now.unsynced = false;
    drop(now);
    let done = file.sync_all().and_then(|()| dir.map_or(Ok(true), |dir| source::folder_on_disk(&dir)));
    if let Err(e) = &done {
        log!("job log: not written to the disk: {e}");
        let mut now = lock(log);
        (now.unsynced, now.new) = (true, now.new || new);
    }
    done.is_ok()
}

/// What a line tells the file `path` of `op` by; `None` where no new file is hidden.
fn key(op: &Store, path: &str) -> Option<(String, String)> {
    match op {
        Store::Sftp(server) => Some((server.place(), path.to_string())),
        _ => here(&op.local_file(path)?),
    }
}

fn here(file: &Path) -> Option<(String, String)> {
    Some((String::new(), std::path::absolute(file).ok()?.to_str()?.to_string()))
}

/// The new file `wanted` of `op`, `size` bytes long if that is known, is about to be written as `hidden`.
pub(crate) async fn piece(op: &Store, wanted: &str, hidden: &str, size: Option<u64>) {
    let (Some((place, path)), Some((_, wanted))) = (key(op, hidden), key(op, wanted)) else { return };
    // Off the threads of the runtime: it asks the disk.
    let note = move || write_down(&LOG, place, path, wanted, size);
    let _ = tokio::task::spawn_blocking(note).await;
}

fn write_down(log: &Mutex<Log>, place: String, path: String, wanted: String, size: Option<u64>) {
    let (share, disk) = if place.is_empty() { disk_of(Path::new(&path)) } else { (false, None) };
    // On a disk that nothing tells from another it would never go.
    if place.is_empty() && !share && disk.is_none() {
        return;
    }
    let piece = Piece { n: 0, place, path, wanted, disk, share, at: now(), refused: false };
    let mut now = lock(log);
    let Some(piece) = now.add(piece) else { return };
    now.live.push(piece);
    drop(now);
    if size.is_none_or(|size| size >= LARGE) {
        sync(log);
    }
}

/// The file `hidden` of `op` has its name, or was deleted, or never made.
pub(crate) fn over(op: &Store, hidden: &str) {
    if let Some(key) = key(op, hidden) {
        let mut log = lock(&LOG);
        if let Some(piece) = log.live(&key) {
            log.done(piece.n);
        }
    }
}

/// The work on the file `hidden` of `op` ended, and it may still be there: then it waits. A server is not
/// asked: one that went away would be waited for once more.
pub(crate) async fn ended(op: &Store, hidden: &str) {
    match op.local_file(hidden) {
        Some(file) => _ = tokio::task::spawn_blocking(move || ended_here(&file)).await,
        None => {
            let Some(key) = key(op, hidden) else { return };
            let mut log = lock(&LOG);
            if let Some(piece) = log.live(&key) {
                log.left(piece);
            }
        }
    }
}

/// `ended`, of the file `hidden` of this computer.
pub(crate) fn ended_here(hidden: &Path) {
    let Some(piece) = here(hidden).and_then(|key| lock(&LOG).live(&key)) else { return };
    let gone = on_its_disk(&piece.path, piece.share, piece.disk.as_ref()) && there(hidden).is_ok_and(|file| file.is_none());
    let mut log = lock(&LOG);
    if gone { log.done(piece.n) } else { log.left(piece) }
}

/// Before the originals of a move go: what was written so far is on the disk. The power cut after that, a
/// disk that lost the last renames may have the only copy under its hidden name, and no line of it must be left.
pub(crate) async fn on_disk() {
    let _ = tokio::task::spawn_blocking(|| true_on_disk(&LOG)).await;
}

/// A disk that refuses it is asked once more, for the log written anew: after an error the system may take for
/// written what was not. Refused again the log goes: with none, what is hidden stays hidden. The move goes on
/// in any case: a cache full or read-only keeps nobody from moving files.
fn true_on_disk(log: &Mutex<Log>) {
    if !lock(log).behind && sync(log) {
        return;
    }
    let written = lock(log).anew();
    if !written || !sync(log) {
        lock(log).give_up();
    }
}

#[cfg(test)]
thread_local! {
    /// The tests: this thread tidies up as on Windows.
    static AS_WINDOWS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a file of this computer in `dir` may share its bytes with another name, and Windows, which does not
/// say, runs here: a disk pulled out within a rename may have both, and with one deleted the other is lost. All
/// but the disks that write a rename whole or not at all; on Linux `fat_names::shared` tells by size and date.
fn untold_names(dir: &Path) -> bool {
    #[cfg(test)]
    let windows = cfg!(windows) || AS_WINDOWS.get();
    #[cfg(not(test))]
    let windows = cfg!(windows);
    windows && !matches!(crate::crypt::file_system(dir).as_deref(), Some("ntfs" | "refs"))
}

/// Whether the file `path` of this computer is on a share of the network, and, if not, its disk.
fn disk_of(path: &Path) -> (bool, Option<String>) {
    type Last = Option<(PathBuf, (bool, Option<String>), Instant)>;
    static LAST: Mutex<Last> = Mutex::new(None);
    let dir = path.parent().unwrap_or(path);
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((_, disk, _)) = last.as_ref().filter(|(at, _, asked)| at == dir && asked.elapsed() < SAME_DISK) {
        return disk.clone();
    }
    let disk = asked_disk(dir);
    *last = Some((dir.to_path_buf(), disk.clone(), Instant::now()));
    disk
}

fn asked_disk(dir: &Path) -> (bool, Option<String>) {
    let share = crate::trash::on_share(dir);
    (share, if share { None } else { crate::crypt::volume(dir) })
}

/// Whether the `disk`, or the `share`, `path` was written on is there now. An automount is not looked
/// into: that would connect it.
fn on_its_disk(path: &str, share: bool, disk: Option<&String>) -> bool {
    let Some(dir) = Path::new(path).parent() else { return false };
    if crate::devices::not_mounted_yet(dir) {
        return false;
    }
    let (now_share, now_disk) = asked_disk(dir);
    share == now_share && (share || disk.is_some() && disk == now_disk.as_ref()) && dir.is_dir()
}

/// What is at `path`, itself and not what it leads to; nothing there is no error.
fn there(path: &Path) -> std::io::Result<Option<std::fs::Metadata>> {
    match path.symlink_metadata() {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Whether `piece` is one this file writes down: whatever else a line says is not touched.
fn ours(piece: &Piece) -> bool {
    let (path, wanted) = (piece.path.as_str(), piece.wanted.as_str());
    let (name, dir) = match piece.place.is_empty() {
        true => {
            let path = Path::new(path);
            (path.file_name().and_then(|n| n.to_str()).unwrap_or_default(), path.is_absolute() && path.parent() == Path::new(wanted).parent())
        }
        false => (source::name(path), !path.ends_with('/') && source::parent(path) == source::parent(wanted)),
    };
    dir && crate::trash::is_paste(name)
}

/// The pieces and the originals aside the log at `path` of a window that is no more tells of, and its
/// lock; `None`: of a window that runs, or not known.
fn dead(path: &Path) -> Option<(Held, Vec<Piece>, Vec<Aside>)> {
    let file = File::options().read(true).write(true).open(path).ok()?;
    let held = crate::proc_lock::take(file).ok().flatten()?;
    let mut text = Vec::new();
    (&*held).read_to_end(&mut text).ok()?;
    let (mut pieces, mut asides) = (BTreeMap::new(), BTreeMap::new());
    // One cut short, or spoiled by a power cut, is none.
    for line in text.split(|b| *b == b'\n').filter_map(|line| serde_json::from_slice(line).ok()) {
        match line {
            Line::Piece(piece) => _ = pieces.insert(piece.n, piece),
            Line::Aside(aside) => _ = asides.insert(aside.n, aside),
            Line::Done(n) => _ = (pieces.remove(&n), asides.remove(&n)),
        }
    }
    let recent = |p: &Piece| now().saturating_sub(p.at) <= MAX_AGE;
    Some((held, pieces.into_values().filter(|p| ours(p) && recent(p)).collect(), asides.into_values().filter(Aside::ours).collect()))
}

/// What the log at `path` of a window that is no more tells of waits in `log` from now on, and that file goes.
fn adopt(log: &Mutex<Log>, path: &Path) {
    let Some((held, pieces, asides)) = dead(path) else { return };
    if !pieces.is_empty() || !asides.is_empty() {
        let mut own = lock(log);
        for aside in asides {
            log!("job log: {:?} {:?}, its original left aside by a window that is no more", aside.place, aside.path);
            if !own.add_aside(aside) {
                return;
            }
        }
        for piece in pieces {
            log!("job log: {:?} {:?}, left by a window that is no more", piece.place, piece.path);
            let Some(piece) = own.add(piece) else { return };
            own.waiting.push(piece);
        }
        drop(own);
        sync(log);
    }
    let _ = std::fs::remove_file(path);
    drop(held);
}

/// The logs in `dir`.
fn logs(dir: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    entries.filter(|p| p.extension().is_some_and(|e| e == "log")).collect()
}

/// At the start of a window: what those that are no more left on the disks of this computer goes, on a
/// thread of its own; the shares come last, as one may not answer. `said` is given the files that are as
/// before their last change, cut short (`Listing::cut_short`). `None`: there was nothing to look at.
pub(crate) fn at_start(said: impl Fn(Vec<String>) + Send + 'static) -> Option<std::thread::JoinHandle<()>> {
    let found = logs(&folder()?);
    (!found.is_empty()).then(|| {
        crate::logging::spawn_named("left-tidy", move || {
            found.iter().for_each(|path| adopt(&LOG, path));
            let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() else { return };
            look_all(&rt, false, &said);
            if look_all(&rt, true, &said) {
                std::thread::sleep(QUIET);
                look_all(&rt, true, &said);
            }
        })
    })
}

/// All that waits on the shares of the network mounted here, or else on the disks, looked at.
fn look_all(rt: &tokio::runtime::Runtime, share: bool, said: &impl Fn(Vec<String>)) -> bool {
    let mut names = Vec::new();
    let pieces = look_here(&LOG, |p| p.share == share, Instant::now());
    let asides = rt.block_on(aside::look(&LOG, None, |a| a.share == share, Instant::now(), &mut names));
    if !names.is_empty() {
        said(names);
    }
    pieces || asides
}

/// The folder `dir` of `op` was read: its server, its phone, its disk or its share is there, and what was
/// left on it is looked at. `said`: as `at_start`.
pub(crate) async fn reached(op: Store, dir: String, said: impl Fn(Vec<String>)) {
    let place = match &op {
        Store::Dal(_) => String::new(),
        _ => crate::save_lock::key(&op, "").0,
    };
    {
        let log = lock(&LOG);
        if !log.waiting.iter().any(|p| p.place == place && !p.refused) && !log.asides.iter().any(|a| a.place == place) {
            return;
        }
    }
    let mut names = Vec::new();
    match op {
        Store::Dal(_) => {
            let Some(dir) = op.local_file(&dir) else { return };
            if reached_here(&dir, &mut names).await {
                tokio::time::sleep(QUIET).await;
                reached_here(&dir, &mut names).await;
            }
        }
        Store::Sftp(server) => {
            // Not kept connected for this, nor connected again.
            let weak = Arc::downgrade(&server);
            let later = reached_there(Store::Sftp(server), &mut names).await;
            if later {
                tokio::time::sleep(QUIET).await;
                if let Some(server) = weak.upgrade().filter(|s| s.is_connected()) {
                    reached_there(Store::Sftp(server), &mut names).await;
                }
            }
        }
        Store::Ftp(server) => {
            let weak = Arc::downgrade(&server);
            let later = reached_there(Store::Ftp(server), &mut names).await;
            if later {
                tokio::time::sleep(QUIET).await;
                // Still the place of a window.
                if let Some(server) = weak.upgrade() {
                    reached_there(Store::Ftp(server), &mut names).await;
                }
            }
        }
        Store::Mtp(_) => _ = reached_there(op, &mut names).await,
    }
    if !names.is_empty() {
        said(names);
    }
}

/// `reached`, of the disk or the share of `dir`: whether it is to be looked at again after `QUIET`.
async fn reached_here(dir: &Path, names: &mut Vec<String>) -> bool {
    let of = dir.to_path_buf();
    let look = move || {
        let (share, disk) = asked_disk(&of);
        let top = top(&of);
        let same = |path: &str, its_share: bool, its: &Option<String>| its_share == share && if share { self::top(Path::new(path)) == top } else { *its == disk };
        let later = look_here(&LOG, |p| same(&p.path, p.share, &p.disk), Instant::now());
        let asides: Vec<u64> = lock(&LOG).asides.iter().filter(|a| a.place.is_empty() && same(&a.path, a.share, &a.disk)).map(|a| a.n).collect();
        (later, asides)
    };
    let (later, asides) = tokio::task::spawn_blocking(look).await.unwrap_or_default();
    aside::look(&LOG, None, |a| asides.contains(&a.n), Instant::now(), names).await || later
}

/// `reached`, of the server or the phone `op`.
async fn reached_there(op: Store, names: &mut Vec<String>) -> bool {
    let place = crate::save_lock::key(&op, "").0;
    let later = match &op {
        Store::Sftp(server) => look_there(&LOG, server, Instant::now()).await,
        _ => false,
    };
    aside::look(&LOG, Some(&op), |a| a.place == place, Instant::now(), names).await || later
}

/// Where the share that holds `path` is mounted, or its drive.
fn top(path: &Path) -> PathBuf {
    let real = crate::devices::real_on_this_computer(path);
    crate::devices::mount_of(&real.to_string_lossy()).map_or_else(|| real.ancestors().last().unwrap_or(&real).to_path_buf(), PathBuf::from)
}

/// The pieces that wait on this computer, `which` of them, looked at; whether one is to be looked at again
/// after `QUIET`.
fn look_here(log: &Mutex<Log>, which: impl Fn(&Piece) -> bool, now: Instant) -> bool {
    let pieces: Vec<Piece> = lock(log).waiting.iter().filter(|p| p.place.is_empty() && !p.refused && which(p)).cloned().collect();
    let fates: Vec<bool> = pieces.iter().map(|p| settle(log, p, fate_here(log, p, now))).collect();
    fates.contains(&true)
}

/// `look_here`, of those on `server`, which is connected.
async fn look_there(log: &Mutex<Log>, server: &crate::sftp::Server, now: Instant) -> bool {
    let place = server.place();
    let pieces: Vec<Piece> = lock(log).waiting.iter().filter(|p| p.place == place && !p.refused).cloned().collect();
    let mut later = false;
    for p in &pieces {
        let fate = fate_there(log, p, server, now).await;
        later |= settle(log, p, fate);
    }
    later
}

/// `fate` of `piece` written down; whether it is to be looked at again.
fn settle(log: &Mutex<Log>, piece: &Piece, fate: Fate) -> bool {
    if fate != Fate::Wait {
        log!("job log: {:?} {:?}: {fate:?}", piece.place, piece.path);
    }
    let mut log = lock(log);
    match fate {
        Fate::Over(_) => log.done(piece.n),
        Fate::Refused => log.waiting.iter_mut().filter(|p| p.n == piece.n).for_each(|p| p.refused = true),
        Fate::Wait | Fate::Later => {}
    }
    fate == Fate::Later
}

const NOTHING: Fate = Fate::Over("nothing there");
const NOT_A_FILE: Fate = Fate::Over("not a file: left");
const MAY_BE_WHOLE: Fate = Fate::Over("its name is on something else, and it may be whole: left");
const MAY_BE_SHARED: Fate = Fate::Over("a disk where another name may have its bytes: left");
const REMOVED: Fate = Fate::Over("removed");

/// `piece`, on this computer, deleted if it may be (see the top).
fn fate_here(log: &Mutex<Log>, piece: &Piece, now: Instant) -> Fate {
    let (path, wanted) = (Path::new(&piece.path), Path::new(&piece.wanted));
    if !on_its_disk(&piece.path, piece.share, piece.disk.as_ref()) {
        return Fate::Wait;
    }
    let (hidden, named) = match (there(path), there(wanted)) {
        (Ok(None), _) => return NOTHING,
        (Ok(Some(hidden)), _) if !hidden.is_file() => return NOT_A_FILE,
        (Ok(Some(hidden)), Ok(named)) => (hidden, named),
        _ => return Fate::Wait,
    };
    if named.is_some_and(|named| !named.is_file() || named.len() < hidden.len() || source::fat_names::shared(path, Some(wanted))) {
        return MAY_BE_WHOLE;
    }
    if !piece.share && untold_names(path.parent().unwrap_or(path)) {
        return MAY_BE_SHARED;
    }
    if piece.share && !settled(log, piece, hidden.len(), format!("{:?}", hidden.modified().ok()), now) {
        return Fate::Later;
    }
    let removed = source::fat_names::remove(path);
    // Looked at again, whatever was answered: Windows can say yes and wait for who has it open.
    match there(path) {
        Ok(None) => REMOVED,
        _ => {
            log!("job log: {path:?} not removed: {removed:?}");
            Fate::Refused
        }
    }
}

/// `fate_here` on `server`. A server's date is only told from itself.
async fn fate_there(log: &Mutex<Log>, piece: &Piece, server: &crate::sftp::Server, now: Instant) -> Fate {
    let (len, date) = match server.item(&piece.path).await {
        Ok(None) => return NOTHING,
        Ok(Some(None)) => return NOT_A_FILE,
        Ok(Some(Some(file))) => file,
        Err(_) => return Fate::Wait,
    };
    match server.item(&piece.wanted).await {
        Ok(None) => {}
        Ok(Some(Some((named, _)))) if named >= len => {}
        Ok(Some(_)) => return MAY_BE_WHOLE,
        Err(_) => return Fate::Wait,
    }
    if !settled(log, piece, len, date, now) {
        return Fate::Later;
    }
    match server.delete(&piece.path).await {
        Ok(()) => REMOVED,
        Err(e) => {
            log!("job log: {:?} not removed: {e:?}", piece.path);
            Fate::Refused
        }
    }
}

/// Whether `piece`, now of `size` bytes and with this `modified`, has stayed so for `QUIET`.
fn settled(log: &Mutex<Log>, piece: &Piece, size: u64, modified: String, now: Instant) -> bool {
    let file = source::File { path: piece.path.clone(), size, modified };
    crate::trash::settled(&mut lock(log).seen, &format!("{} {}", piece.place, piece.path), &file, now)
}

#[cfg(test)]
mod tests;
