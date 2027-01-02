//! Undo of the last move or copy of files (#377): Ctrl+Z in the grid, or Edit > Undo. A paste
//! (Ctrl+V, or a drop) tells what it did item by item (`Did`, in `transfer::Progress::did`); at
//! its end `seal` makes of it the undo (`Last`): only between folders of this computer's disks,
//! with what each item is like then (`Stamp`). Undoing a move puts the items back where they came
//! from, under their own names; undoing a copy sends the copies to the trash. A file an item
//! replaced went to the trash (`crate::replaced`) and comes back once that item is undone. An
//! item changed, renamed or removed since then, or whose place is taken, stays as it is and is
//! listed at the end (`Report`). As GNOME Files: only the last operation, no confirmation, no redo.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use crate::replace::rights::Rights;
use crate::replaced::{Away, Trash};
use crate::source::fat_names::{Going, create_dirs};
use crate::source::{Deletion, Store, parent, rename_free};
use crate::transfer::{Clip, Progress, other_disk};

mod in_part;
pub use in_part::Originals;
#[cfg_attr(not(feature = "pdf"), allow(dead_code))]
pub(crate) mod saved;

/// One thing a paste did, by the paths of its two places.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    /// An item that arrived whole at a name of its own: a file (also one that replaced another),
    /// or a folder made by the paste with all it holds.
    Item { from: String, to: String },
    /// A folder made inside a folder merged into one already there: what came into it is told
    /// file by file, and what was there before is never undone (#377).
    Dir { from: String, to: String },
    /// The file at `to` that an item replaced, sent `away` (to the trash): Undo brings it back
    /// once that item is undone (`crate::replaced`).
    Replaced { to: String, away: crate::replaced::Away },
    /// A file or a folder a move copied of the folder of the `Item` before it, that folder first: for when
    /// only a part of its originals goes (`in_part`).
    Part { from: String, to: String },
}

/// A file or folder below an item, by its path from the item: a file with its size and time of
/// change, a folder (`None`) by its path alone.
type Mark = (PathBuf, Option<(u64, Option<SystemTime>)>);

/// What an item is like: each file and folder below it (itself for a file). Any difference at
/// Undo: it was changed since.
#[derive(Clone, Debug, PartialEq)]
pub struct Stamp(Vec<Mark>);

impl Stamp {
    /// What is noted of the item at `rel`, by its path from the item stamped.
    fn mark(&self, rel: &Path) -> Option<&Option<(u64, Option<SystemTime>)>> {
        // Sorted by path (`stamp`).
        self.0.binary_search_by(|m| m.0.as_path().cmp(rel)).ok().map(|i| &self.0[i].1)
    }

    /// Whether `original` holds all of this copy of it, each file of the same size (it can hold
    /// more: what the copy left out). A link, copied as what it leads to, does not count as held.
    fn all_in(&self, original: &Stamp) -> bool {
        let sizes: std::collections::HashMap<&Path, Option<u64>> = original.0.iter().map(|(p, f)| (p.as_path(), f.map(|f| f.0))).collect();
        self.0.iter().all(|(p, f)| sizes.get(p.as_path()) == Some(&f.map(|f| f.0)))
    }
}

/// The stamp of `path`, links not followed; `None` when nothing is there.
pub fn stamp(path: &Path) -> Option<Stamp> {
    let meta = path.symlink_metadata().ok()?;
    let mut found = Vec::new();
    walk(path, Path::new(""), &meta, &mut found);
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Some(Stamp(found))
}

fn walk(path: &Path, rel: &Path, meta: &std::fs::Metadata, found: &mut Vec<Mark>) {
    if !meta.is_dir() {
        found.push((rel.to_path_buf(), Some((meta.len(), meta.modified().ok()))));
        return;
    }
    found.push((rel.to_path_buf(), None));
    let Ok(items) = std::fs::read_dir(path) else { return };
    for item in items.flatten() {
        if let Ok(meta) = item.path().symlink_metadata() {
            walk(&item.path(), &rel.join(item.file_name()), &meta, found);
        }
    }
}

/// An item to undo: where it came from and where it is, on this computer.
#[derive(Clone, Debug)]
pub struct Entry {
    pub from: PathBuf,
    pub to: PathBuf,
    /// Its path in the destination's store, for the trash.
    pub to_path: String,
    /// The paths in the stores, for the folders to read again.
    pub from_path: String,
    /// `None`: a folder made by a merge (`Did::Dir`), or moved in part: removed only if left empty.
    pub stamp: Option<Stamp>,
    /// The file it replaced, in the trash: back at its place once the item is undone.
    pub replaced: Option<crate::replaced::Away>,
    /// A move that left the original in its place (`Originals::stayed`): what it is like.
    pub original: Option<Stamp>,
}

/// The undo of a paste between folders of this computer.
#[derive(Clone)]
pub struct Record {
    pub cut: bool,
    /// A save, not a paste (`saved`): the new version goes to the trash, the original comes back.
    pub saved: bool,
    /// The destination's store (the trash of a copy is chosen by it) and its `base`.
    pub to: Store,
    pub to_base: String,
    pub from_base: String,
    pub entries: Vec<Entry>,
}

impl Record {
    /// The folders the undo changes, as (base, folder) to read again: where the items were put
    /// and where they go back.
    pub fn folders(&self) -> Vec<(String, String)> {
        let both = |e: &Entry| [(self.to_base.clone(), parent(&e.to_path)), (self.from_base.clone(), parent(&e.from_path))];
        let mut seen = std::collections::HashSet::new();
        self.entries.iter().flat_map(both).filter(|d| seen.insert(d.clone())).collect()
    }

    /// The items counted for the window: the whole ones (not the folders of a merge).
    pub fn items(&self) -> usize {
        self.entries.iter().filter(|e| e.stamp.is_some()).count()
    }
}

/// What Undo can do now.
#[derive(Clone, Default)]
pub enum Last {
    /// No move or copy since the start (or it was undone).
    #[default]
    Nothing,
    /// The last one had a phone or a server on one side (or a folder through gvfs): Undo is off,
    /// and its tip says why.
    Remote,
    /// The last thing done is a save that cannot be undone: why (a Fluent id).
    Saved(&'static str),
    Local(Record),
}

/// A path of `op` on this computer's disks: not a phone, a server, or a place through gvfs.
fn on_disk(op: &Store, path: &str) -> Option<PathBuf> {
    op.local_file(path).filter(|_| !op.gvfs(path))
}

/// The undo of what the paste of `clip` into `to` (its `base`: `to_base`) did (`p.did`), set in
/// `p.undo` once it ended, always when it did something (the app waits for it); none when it did
/// nothing. The stamps are taken now, off the async threads: a folder may hold many files.
pub async fn seal(clip: &Clip, to: &Store, to_base: &str, p: &Progress) {
    let did = p.did.lock().unwrap().clone();
    if did.is_empty() {
        return;
    }
    #[cfg(test)]
    held(&did).await;
    let (from_op, to_op, to_base, from_base, cut) = (clip.op.clone(), to.clone(), to_base.to_string(), clip.base.clone(), clip.cut);
    let originals = p.last.originals();
    let made = tokio::task::spawn_blocking(move || record(&from_op, &to_op, &did, &originals).map(|entries| Record { cut, saved: false, to: to_op.clone(), to_base, from_base, entries }));
    let last = match made.await {
        Ok(Some(r)) => Last::Local(r),
        Ok(None) => Last::Remote,
        Err(_) => Last::Nothing,
    };
    let _ = p.undo.set(last);
}

/// Tests: the seal of a paste whose items arrive at a path holding one of these keys waits until
/// its `Notify` is told (30 s at most), as a slow disk would make it (audit 6/12, F.4).
#[cfg(test)]
pub static HOLD: Mutex<Vec<(String, Arc<tokio::sync::Notify>)>> = Mutex::new(Vec::new());

#[cfg(test)]
async fn held(did: &[Did]) {
    let arrived = |k: &str| did.iter().any(|d| matches!(d, Did::Item { to, .. } | Did::Dir { to, .. } if to.contains(k)));
    let gate = HOLD.lock().unwrap().iter().find(|(k, _)| arrived(k)).map(|(_, n)| n.clone());
    if let Some(gate) = gate {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(30), gate.notified()).await;
    }
}

/// The entries of `did`, stamped, each with the file it replaced; `None` when one side is not on
/// this computer's disks. `originals`: of a move.
fn record(from: &Store, to: &Store, did: &[Did], originals: &Originals) -> Option<Vec<Entry>> {
    let mut away: std::collections::HashMap<&str, &crate::replaced::Away> = did.iter().filter_map(|d| if let Did::Replaced { to, away } = d { Some((to.as_str(), away)) } else { None }).collect();
    let mut entry = |(f, t): (&str, &str), whole: bool, stayed: bool| {
        let (from_abs, to_abs) = (on_disk(from, f)?, on_disk(to, t)?);
        let stamp = if whole { Some(stamp(&to_abs).unwrap_or(Stamp(Vec::new()))) } else { None };
        let replaced = away.remove(t).filter(|_| whole).cloned();
        // Never of an item reached through a link as its own copy: it is the only one.
        let apart = || from_abs.canonicalize().ok() != to_abs.canonicalize().ok();
        let own = || self::stamp(&from_abs).filter(|o| stamp.as_ref().is_some_and(|copy| copy.all_in(o)) && apart());
        let original = if stayed { own() } else { None };
        Some(Entry { from: from_abs, to: to_abs, to_path: t.to_string(), from_path: f.to_string(), stamp, replaced, original })
    };
    let mut entries = Vec::new();
    for (i, d) in did.iter().enumerate() {
        match d {
            Did::Item { from, to } if from.ends_with('/') => {
                let parts: Vec<(&str, &str)> = did[i + 1..].iter().map_while(|d| if let Did::Part { from, to } = d { Some((from.as_str(), to.as_str())) } else { None }).collect();
                entries.extend(in_part::entries((from, to), &parts, originals, &mut entry)?);
            }
            Did::Item { from, to } => entries.push(entry((from, to), true, originals.stayed(from))?),
            Did::Dir { from, to } => entries.push(entry((from, to), false, false)?),
            Did::Replaced { .. } | Did::Part { .. } => {}
        }
    }
    // A file replaced by an item the paste did not get to tell (stopped right after): it stays in the trash.
    for (to, a) in away {
        log!("undo: {to:?} replaced, its file left in the trash: {a:?}");
    }
    Some(entries)
}

/// Why an item was not undone.
#[derive(Clone, Debug, PartialEq)]
pub enum Why {
    /// Changed, renamed or removed since the move or copy.
    Changed,
    /// A move: its place of origin has an item with that name now.
    Taken,
    /// An error of the disk, as said by the system.
    Failed(String),
    /// A file replaced by an item left as it was (#377): it stays in the trash.
    InTrash,
    /// A file replaced, no longer in the trash as it went there (removed, or put back).
    Gone,
    /// The undo of a save: neither the original nor the version saved came back to the place, and
    /// both are in the trash.
    BothInTrash,
    /// The same, with only one of the two in the trash.
    OneInTrash,
    /// The same, with neither in the trash.
    NoneInTrash,
    /// The copy's deletion cancelled in Windows' own question (No on a file too big for the
    /// Recycle Bin, #432): the copy stays, nothing said.
    Cancelled,
    /// It came into a folder while that was copied back to another disk (24/12, SPA): it stays.
    Arrived,
}

/// How an undo went: items done, those left as they were (the path shown and why), and, when
/// Cancel stopped it, what was not looked at yet (the undo stays for them).
#[derive(Debug, Default)]
pub struct Report {
    pub done: usize,
    /// Of `done`, the copies of a move whose originals had stayed in their place, sent to the trash.
    pub trashed: usize,
    pub left: Vec<(PathBuf, Why)>,
    pub rest: Vec<Entry>,
    /// The copies kept by a No to Windows' own question (`Why::Cancelled`): nothing is said of them, and they can
    /// still be undone (audit 30/12 N51.2), with the folders of the merge that hold them.
    pub kept: Vec<Entry>,
}

/// `Undoing::half`, shared with what brings a replaced file back from the trash.
pub type Half = Arc<Mutex<Option<PathBuf>>>;

/// An undo running: what the window shows, Cancel, and the report at its end.
#[derive(Default)]
pub struct Undoing {
    pub items: AtomicUsize,
    pub total: usize,
    /// Bytes copied back from another disk, of `size` (0: no copy, the bar goes by items).
    pub bytes: AtomicU64,
    pub size: AtomicU64,
    pub current: Mutex<String>,
    pub cancel: AtomicBool,
    pub report: OnceLock<Report>,
    /// The hidden item a copy back from another disk is making next to its place of origin, until
    /// it is whole and takes its name, or is taken away: what a close that does not wait for the
    /// undo leaves halfway (D16, 16/12; hidden, D16B).
    pub half: Half,
    /// The item copied back has all it had, its folders their dates too: it comes from the trash. One moved to another
    /// disk has the permissions it was moved with, where that disk keeps them (`replace::rights`): not 755 from exFAT.
    pub own: bool,
    /// What stayed where it was of the items copied back from another disk (`still_there`).
    pub stayed: Mutex<Vec<(PathBuf, Why)>>,
    /// What it deletes from a stick, whose names are written off the disk together (audit 30/12 N04.1): by its end.
    pub(crate) going: Mutex<Arc<Going>>,
}

impl Undoing {
    fn going(&self) -> Arc<Going> {
        self.going.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }
}

/// Undoes `rec`: each whole item first, then the folders a merge made, deepest first. `how`:
/// how a copy goes (`None`: as Delete sends a file of that place to the trash; the tests give
/// another, never the real trash).
pub async fn undo(rec: Record, how: Option<Deletion>, u: Arc<Undoing>) -> Report {
    // On the heap: a debug build keeps every future waited for on the stack.
    let report = Box::pin(undo_all(rec, how, &u)).await;
    let going = std::mem::take(&mut *u.going.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    let _ = tokio::task::spawn_blocking(move || drop(going)).await;
    report
}

async fn undo_all(rec: Record, how: Option<Deletion>, u: &Arc<Undoing>) -> Report {
    let mut report = Report::default();
    let (whole, mut dirs): (Vec<Entry>, Vec<Entry>) = rec.entries.into_iter().partition(|e| e.stamp.is_some());
    // The trash as it is before anything of the undo goes there (`replaced::Trash`).
    let away: Vec<crate::replaced::Away> = whole.iter().filter_map(|e| e.replaced.clone()).collect();
    let trash = Arc::new(tokio::task::spawn_blocking(move || crate::replaced::Trash::read(away.iter())).await.unwrap_or_default());
    let mut items = std::collections::VecDeque::from(whole);
    while let Some(e) = items.pop_front() {
        if u.cancel.load(Ordering::Relaxed) {
            report.rest = std::iter::once(e).chain(items).chain(dirs).collect();
            return report;
        }
        *u.current.lock().unwrap() = e.to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if rec.saved {
            match saved::undo(&rec.to, &e, &trash, how).await {
                Ok(()) => report.done += 1,
                Err(why) => report.left.push((e.to.clone(), why)),
            }
            continue;
        }
        // A move whose original stayed, both as they were: the copy goes, as after a copy. The
        // original gone since: the copy is all there is, put back; changed: nothing is touched.
        let stayed = rec.cut && original_there(&e).await;
        if rec.cut && !stayed {
            let folder = e.clone();
            if let Ok(Some((files, folders))) = tokio::task::spawn_blocking(move || in_part::split(&folder)).await {
                files.into_iter().rev().for_each(|f| items.push_front(f));
                dirs.extend(folders);
                continue;
            }
        }
        let back = rec.cut && !stayed;
        let r = if back { put_back(&e, u).await.map(|()| None) } else { trash_copy(&rec.to, &e, how).await };
        report.left.append(&mut u.stayed.lock().unwrap());
        match r {
            Ok(copy) => match old_back(&e, (copy, back), &trash, u).await {
                Err((why, true)) => left(&mut report, &e, why),
                old => {
                    report.done += 1;
                    report.trashed += usize::from(stayed);
                    report.left.extend(old.err().zip(e.replaced.as_ref()).map(|((why, _), a)| (a.place().to_path_buf(), why)));
                }
            },
            Err(Some(why)) => {
                // An error of the way back may be of either disk.
                let from = (back && matches!(why, Why::Failed(_))).then(|| e.from.clone());
                left(&mut report, &e, unplugged(why, std::iter::once(e.to.clone()).chain(from).collect()).await);
            }
            // Cancel in the middle of a file copied back: the item stays where it was put.
            Err(None) => {
                report.rest = std::iter::once(e).chain(items).chain(dirs).collect();
                return report;
            }
        }
        u.items.fetch_add(1, Ordering::Relaxed);
    }
    dirs.sort_by_key(|e| std::cmp::Reverse(e.to.components().count()));
    // The next Undo takes away the folders of what was kept too, else left there empty (audit 30/12 R04.1).
    let held: Vec<Entry> = dirs.iter().filter(|d| report.kept.iter().any(|k| k.to.starts_with(&d.to))).cloned().collect();
    report.kept.extend(held);
    let (cut, going) = (rec.cut, u.going());
    let folders = move || {
        for e in dirs {
            if cut && let Err(err) = create_dirs(&e.from) {
                log!("undo: {:?} not made again: {err}", e.from);
                continue;
            }
            // Only if nothing else came into it: then it goes, as it was not there before.
            let _ = going.delete(&e.to, false).unwrap_or_else(|| std::fs::remove_dir(&e.to));
        }
    };
    let _ = tokio::task::spawn_blocking(folders).await;
    report
}

/// `why` an item was left, said of its disk alone when that of one of `places`, its paths, was unplugged,
/// the error in the log (D459): "changed since", "not in the trash" and the system's own words are for a
/// disk that is there. It is waited for (`stick::out`), but not for an item changed and still in its place.
async fn unplugged(why: Why, places: Vec<PathBuf>) -> Why {
    let raw = match &why {
        Why::Failed(raw) => raw.clone(),
        Why::Changed | Why::Gone => String::new(),
        _ => return why,
    };
    log!("undo: {places:?} left: {why:?}");
    let changed = why == Why::Changed;
    let out = move |file: &PathBuf| if changed && file.symlink_metadata().is_ok() { crate::stick::lost(file, None) } else { crate::stick::out(file, &raw) };
    match tokio::task::spawn_blocking(move || places.iter().any(out)).await {
        Ok(true) => Why::Failed(crate::stick::GONE.to_string()),
        _ => why,
    }
}

/// The item `e` left as it was, and the file it replaced left in the trash, said in the report
/// with `why`; nothing when only cancelled (#432), but it can still be undone.
fn left(report: &mut Report, e: &Entry, why: Why) {
    if why == Why::Cancelled {
        report.kept.push(e.clone());
        return;
    }
    report.left.push((if why == Why::Taken { e.from.clone() } else { e.to.clone() }, why));
    report.left.extend(e.replaced.as_ref().map(|a| (a.place().to_path_buf(), Why::InTrash)));
}

/// Why a copy could not go to the trash: the error of the disk, or only cancelled in Windows'
/// own question (No on a file too big for the Recycle Bin, #432).
fn trash_failed((id, detail): crate::source::Error) -> Why {
    match crate::fault::cancelled(&detail) {
        true => Why::Cancelled,
        false => Why::Failed(if detail.is_empty() { id.to_string() } else { detail }),
    }
}

/// The item as stamped: still there, not changed.
fn unchanged(e: &Entry) -> bool {
    e.stamp.is_some() && stamp(&e.to) == e.stamp
}

/// `unchanged`, off the threads of the runtime: it walks a whole folder.
async fn as_stamped(e: &Entry) -> bool {
    let e = e.clone();
    crate::source::off(move || unchanged(&e)).await.unwrap_or(false)
}

/// Whether the original of `e` stayed in its place (`Originals::stayed`) and is still there as
/// it was at the end of the move.
async fn original_there(e: &Entry) -> bool {
    let (Some(was), from) = (e.original.clone(), e.from.clone()) else { return false };
    tokio::task::spawn_blocking(move || stamp(&from) == Some(was)).await.unwrap_or(false)
}

/// Tests: the copies that the user keeps with a No to Windows' own question (`Why::Cancelled`), which
/// only Windows asks.
#[cfg(test)]
static NO: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The file that `e`, undone, had replaced back at its place. When the system refuses it that, it is still in
/// the trash, and `e` goes again where it had been pasted, or nothing would be there (LUNANN): from where
/// it was moved back to (`moved`), or out of the trash (`copy`, `trash_copy`). The error: why, and
/// whether `e` is there again.
async fn old_back(e: &Entry, (copy, moved): (Option<Away>, bool), trash: &Arc<Trash>, u: &Arc<Undoing>) -> Result<(), (Why, bool)> {
    let Some(old) = &e.replaced else { return Ok(()) };
    let Err(why) = crate::replaced::back_from_trash(old, trash, &u.half).await else { return Ok(()) };
    let mut again = false;
    if matches!(why, Why::Failed(_)) {
        let (from, to, u) = (e.from.clone(), e.to.clone(), u.clone());
        let new = move || match copy {
            Some(copy) => crate::replaced::back_now(&copy).is_ok(),
            None => moved && back(&to, &from, &u).is_ok(),
        };
        again = tokio::task::spawn_blocking(new).await.unwrap_or(false);
        log!("undo: {:?}: the file it replaced does not come back; itself there again: {again}", e.to);
    }
    Err((unplugged(why, vec![old.place().to_path_buf()]).await, again))
}

/// A copy to the trash (`how`, or as Delete does there); where it went, when it replaced a file (`old_back`).
async fn trash_copy(to: &Store, e: &Entry, how: Option<Deletion>) -> Result<Option<Away>, Option<Why>> {
    if !as_stamped(e).await {
        return Err(Some(Why::Changed));
    }
    #[cfg(test)]
    if NO.lock().unwrap().contains(&e.to) {
        return Err(Some(Why::Cancelled));
    }
    let how = how.unwrap_or_else(|| to.deletion(&e.to_path, false, crate::settings::RemoteDelete::default(), crate::recycle_bin::Check::Keep));
    if e.replaced.is_some() && how != Deletion::Permanent {
        let file = e.to.clone();
        let sent = tokio::task::spawn_blocking(move || crate::replaced::put_away(&file, how)).await;
        return sent.map_err(|e| Some(Why::Failed(e.to_string())))?.map(Some).map_err(|e| Some(saved::refused(e)));
    }
    to.delete(&e.to_path, how).await.map(|()| None).map_err(|e| Some(trash_failed(e)))
}

/// A moved item back to its place, under its own name, never over another item: a rename, or on
/// another disk a copy and then the removal of the item moved. `Err(None)`: Cancel during that copy.
async fn put_back(e: &Entry, u: &Arc<Undoing>) -> Result<(), Option<Why>> {
    if !as_stamped(e).await {
        return Err(Some(Why::Changed));
    }
    let (from, to, u) = (e.from.clone(), e.to.clone(), u.clone());
    tokio::task::spawn_blocking(move || back(&from, &to, &u)).await.unwrap_or_else(|e| Err(Some(Why::Failed(e.to_string()))))
}

fn back(from: &Path, to: &Path, u: &Undoing) -> Result<(), Option<Why>> {
    back_with(from, to, u, RENAME)
}

/// The rename of `back`: never over an item that came there since it was seen free (audit 30/12 N51.3).
const RENAME: fn(&Path, &Path) -> std::io::Result<()> = rename_free;

/// `back`, with `rename`: a file from the trash is given one of its own (`replaced`), the tests one that
/// finds another disk.
pub(crate) fn back_with(from: &Path, to: &Path, u: &Undoing, rename: impl Fn(&Path, &Path) -> std::io::Result<()>) -> Result<(), Option<Why>> {
    let failed = |e: std::io::Error| Some(Why::Failed(e.to_string()));
    if from.symlink_metadata().is_ok() {
        return Err(Some(Why::Taken));
    }
    if let Some(dir) = from.parent() {
        create_dirs(dir).map_err(failed)?;
    }
    match rename(to, from) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(Some(Why::Taken)),
        Err(e) if e.kind() != std::io::ErrorKind::CrossesDevices => return Err(failed(e)),
        Err(_) => {}
    }
    // Another disk: copied back whole under a hidden name next to its place, which it takes only
    // then, never over another item, and the item moved removed. A close that does not wait for
    // the undo leaves the half copy hidden, never under the item's name looking whole (D16B, 19/12).
    // Stopped or failed, what the copy made goes (only that: an item another program put there
    // meanwhile stays, audit of 16/12, D15) and the item stays where it was put.
    let was = stamp(to).unwrap_or(Stamp(Vec::new()));
    u.size.fetch_add(was.0.iter().filter_map(|(_, f)| f.map(|f| f.0)).sum(), Ordering::Relaxed);
    // Back on a FAT disk, a file too large for it: refused now, in the system's words, not after 4 GB.
    let most = was.0.iter().filter_map(|(_, f)| f.map(|f| f.0)).max().unwrap_or(0);
    #[cfg(test)]
    let most = most * crate::test_folders::EACH_BYTE.get();
    if from.parent().is_some_and(|dir| !crate::crypt::holds(crate::crypt::file_system(dir).as_deref(), most)) {
        return Err(failed(std::io::Error::from_raw_os_error(if cfg!(windows) { 223 } else { 27 })));
    }
    // One left by a close that did not wait, or another window's copy back on its way, is not touched.
    let hidden = (0..).map(|n| crate::trash::back_name(from, n)).find(|p| p.symlink_metadata().is_err()).unwrap_or_default();
    let mut made = Vec::new();
    *u.half.lock().unwrap() = Some(hidden.clone());
    let copied = copy_all(to, &hidden, u, &mut made);
    let named = matches!(copied, Ok(true)).then(|| {
        use std::io::ErrorKind::{AlreadyExists, NotFound};
        // Not on the disk: back under its hidden name, where `take_back` finds it, or the item would be
        // in both places (RILDUB R01.1). Never what another program has there.
        let back = |_: &std::io::Error| _ = rename_free(from, &hidden);
        let renamed = |e: &std::io::Error| !matches!(e.kind(), AlreadyExists | NotFound) && hidden.symlink_metadata().is_err();
        rename_free(&hidden, from).inspect_err(|e| if renamed(e) { back(e) })?;
        crate::source::fat_names::tree_on_disk(from).inspect_err(back)
    });
    if !matches!(named, Some(Ok(()))) {
        take_back(&made, u);
    }
    *u.half.lock().unwrap() = None;
    match (copied, named) {
        (_, Some(Ok(()))) => {}
        // Its place taken while the copy was made.
        (_, Some(Err(e))) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err(Some(Why::Taken)),
        (_, Some(Err(e))) | (Err(e), None) => return Err(failed(e)),
        (Ok(_), None) => return Err(None),
    }
    dress_folders((to, u.own), from, &hidden, &made);
    #[cfg(test)]
    back_there(to);
    // A folder closed to writing lets go of what is back, as in the move.
    let folders = made.iter().rev().filter_map(|copy| copy.strip_prefix(&hidden).ok()).map(|rel| below(to, rel));
    let _opened = other_disk::two(to, from).then(|| other_disk::Opened::new(folders));
    take_moved(to, (&hidden, &made), &was, u).map_err(failed)?;
    u.stayed.lock().unwrap().extend(still_there(to, &was));
    Ok(())
}

/// `rel` below `dir`: joined to nothing it would end in "/", and a file would not be found, a link followed.
fn below(dir: &Path, rel: &Path) -> PathBuf {
    if rel.as_os_str().is_empty() { dir.to_path_buf() } else { dir.join(rel) }
}

/// The folders of the item `to`, copied as `hidden` (`made`) and now back at `from`, given their
/// permissions and date: once nothing more is written in them, or taken away if the copy fails (a
/// read-only folder refuses both). What the disk refuses (FAT, gvfs) is skipped. One moved, not from the trash (`own`),
/// has its permissions already (`copy_all`), and what it needed to be written in goes.
fn dress_folders((to, own): (&Path, bool), from: &Path, hidden: &Path, made: &[PathBuf]) {
    for rel in made.iter().rev().filter_map(|copy| copy.strip_prefix(hidden).ok()) {
        let there = below(to, rel);
        let Some(meta) = there.symlink_metadata().ok().filter(|m| m.is_dir()) else { continue };
        let new = below(from, rel);
        if !own {
            other_disk::give(&new, other_disk::date(&there, &new));
            Rights::of(&there).iter().for_each(|like| like.end(&new));
            continue;
        }
        let _ = meta.modified().and_then(|t| crate::source::set_modified(&new, t));
        let _ = std::fs::set_permissions(&new, meta.permissions());
    }
}

/// The item `to`, copied back whole as `hidden` (`made`), taken away from where it had been moved:
/// only what was copied, each file only if it is as it was before the copy (`was`), each folder
/// only if left empty. What another program put or changed there meanwhile stays, as in the move
/// itself (#194): there is no other copy of it (24/12, SPA).
fn take_moved(to: &Path, (hidden, made): (&Path, &[PathBuf]), was: &Stamp, u: &Undoing) -> std::io::Result<()> {
    let going = u.going();
    for copy in made.iter().rev() {
        let Ok(rel) = copy.strip_prefix(hidden) else { continue };
        let at = below(to, rel);
        let Ok(meta) = at.symlink_metadata() else { continue };
        let r = match meta.is_dir() {
            // Not a pipe or a socket: it holds nothing to lose, and its date changes as it is read.
            false if (meta.is_file() || meta.is_symlink()) && was.mark(rel) != Some(&Some((meta.len(), meta.modified().ok()))) => continue,
            dir => going.delete(&at, false).unwrap_or_else(|| match dir {
                true => std::fs::remove_dir(&at),
                // On Windows a link to a folder goes as a folder.
                false => std::fs::remove_file(&at).or_else(|e| if meta.is_symlink() { std::fs::remove_dir(&at) } else { Err(e) }),
            }),
        };
        match r {
            Err(e) if e.kind() != std::io::ErrorKind::DirectoryNotEmpty && e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// What `take_moved` left at `to`, for the message: the files changed, and what arrived, a new
/// folder named once, not with all it holds.
fn still_there(to: &Path, was: &Stamp) -> Vec<(PathBuf, Why)> {
    let left = stamp(to).map(|s| s.0).unwrap_or_default();
    let arrived = |rel: &Path| was.mark(rel).is_none();
    left.iter()
        .filter(|(rel, file)| if arrived(rel) { !rel.parent().is_some_and(arrived) } else { file.is_some() })
        .map(|(rel, _)| (below(to, rel), if arrived(rel) { Why::Arrived } else { Why::Changed }))
        .collect()
}

#[cfg(test)]
type Arrives = (PathBuf, Box<dyn FnOnce() + Send>);

/// Tests: what is done once the item at a path is back in its place, copied from another disk,
/// before it goes from there (24/12, SPA): something that arrives in it meanwhile.
#[cfg(test)]
pub static BACK: Mutex<Vec<Arrives>> = Mutex::new(Vec::new());

#[cfg(test)]
fn back_there(to: &Path) {
    let mut all = BACK.lock().unwrap();
    let arrive = all.iter().position(|(p, _)| p == to).map(|i| all.remove(i).1);
    drop(all);
    if let Some(arrive) = arrive {
        arrive();
    }
}

/// `from` copied to `to` (which is free), folders with all they hold, counting the bytes in `u`;
/// `Ok(false)`: Cancel. Links are copied as links. Each file, link and folder it makes is added to
/// `made`, parents first (`take_back`).
fn copy_all(from: &Path, to: &Path, u: &Undoing, made: &mut Vec<PathBuf>) -> std::io::Result<bool> {
    let meta = from.symlink_metadata()?;
    if meta.is_symlink() {
        link(&std::fs::read_link(from)?, to)?;
        made.push(to.to_path_buf());
        return Ok(true);
    }
    if !meta.is_dir() {
        return copy_file(from, to, u, made);
    }
    crate::source::fat_names::make_dir(to)?;
    // Until `dress_folders`.
    if u.own {
        crate::open_copy::private(to);
    } else if let Some(like) = Rights::of(from) {
        let _ = std::fs::File::open(to).map(|new| like.begin(&new));
    }
    made.push(to.to_path_buf());
    for item in std::fs::read_dir(from)? {
        let item = item?;
        if !copy_all(&item.path(), &to.join(item.file_name()), u, made)? {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(unix)]
fn link(target: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(windows)]
fn link(target: &Path, at: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(target, at)
}

/// What a copy back stopped halfway made (`copy_all`), taken away: its files and links, then its
/// folders deepest first, each only if empty. What another program put there meanwhile stays,
/// with the folders that hold it.
fn take_back(made: &[PathBuf], u: &Undoing) {
    let going = u.going();
    for p in made.iter().rev() {
        let dir = p.symlink_metadata().is_ok_and(|m| m.is_dir());
        if let Err(e) = going.delete(p, false).unwrap_or_else(|| if dir { std::fs::remove_dir(p) } else { std::fs::remove_file(p) }) {
            log!("undo: {p:?} of a copy back stopped, left: {e}");
        }
    }
}

fn copy_file(from: &Path, to: &Path, u: &Undoing, made: &mut Vec<PathBuf>) -> std::io::Result<bool> {
    let mut src = std::fs::File::open(from)?;
    // With permissions of its own, open to nobody else until it has them (audit 30/12 E.52).
    let like = if u.own { None } else { Rights::of(from) };
    let mut dst = if u.own { crate::temp_file::new_private(to)? } else { crate::replace::rights::file(to, like.as_ref())? };
    made.push(to.to_path_buf());
    let mut steps = crate::stick::Steps::new(to.to_path_buf());
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if u.cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n])?;
        steps.wrote(&dst, n)?;
        u.bytes.fetch_add(n as u64, Ordering::Relaxed);
    }
    crate::source::fat_names::new_on_disk(&dst, to)?;
    if let Ok(meta) = from.metadata() {
        // What the disk refuses (FAT, gvfs) is skipped.
        if u.own {
            #[cfg(target_os = "linux")]
            crate::replace::keep(&dst, from, &meta);
            #[cfg(not(target_os = "linux"))]
            let _ = dst.set_permissions(meta.permissions());
        }
        let _ = meta.modified().and_then(|t| dst.set_modified(t));
    }
    like.iter().for_each(|like| like.end(to));
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replaced::Replaced;
    use crate::source::TRASH_DIR;
    use std::collections::HashMap;

    #[cfg(unix)]
    mod in_part;
    mod long_paths;

    /// #432: undoing a copy whose deletion Windows asked about (a file too big for the Recycle
    /// Bin) and the user said No: only cancelled, the copy stays, nothing in the report (it said
    /// the raw error of the `trash` crate); another error as before.
    #[test]
    fn copy_kept_by_a_no_in_windows_unsaid() {
        let raw = r#"Error during a `trash` operation: Os { code: -2144927744, description: "windows error: C:\\b\\x.jpg: the operation was cancelled (0x80270000)" }"#;
        let e = Entry { from: "/a/x.jpg".into(), to: "/b/x.jpg".into(), to_path: "b/x.jpg".into(), from_path: "a/x.jpg".into(), stamp: None, replaced: None, original: None };
        let mut report = Report::default();
        left(&mut report, &e, trash_failed(("error-detail", raw.to_string())));
        assert!(report.left.is_empty(), "{:?}", report.left);
        assert_eq!(report.kept.iter().map(|e| e.to_path.as_str()).collect::<Vec<_>>(), ["b/x.jpg"], "it can no longer be undone");
        left(&mut report, &e, trash_failed(("error-detail", "Permission denied".to_string())));
        assert_eq!(report.left, [(PathBuf::from("/b/x.jpg"), Why::Failed("Permission denied".into()))]);
    }

    /// Audit 30/12 N04.9: each folder once, in the order the items name them: where they were put,
    /// then where they go back. Made-up paths.
    #[test]
    fn folders_read_again_once_in_order() {
        let entry = |from: &str, to: &str| Entry { from: from.into(), to: to.into(), to_path: to.into(), from_path: from.into(), stamp: None, replaced: None, original: None };
        let entries = vec![entry("z/1.jpg", "b/1.jpg"), entry("z/2.jpg", "b/2.jpg"), entry("a/3.jpg", "b/3.jpg"), entry("z/4.jpg", "a/4.jpg")];
        let rec = Record { cut: true, saved: false, to: store(&std::env::temp_dir()), to_base: "/to".into(), from_base: "/from".into(), entries };
        let folders = rec.folders();
        let folders: Vec<_> = folders.iter().map(|(b, d)| (b.as_str(), d.as_str())).collect();
        assert_eq!(folders, [("/to", "b/"), ("/from", "z/"), ("/from", "a/"), ("/to", "a/")]);
    }

    fn store(dir: &Path) -> Store {
        Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap())
    }

    /// "folder/file" from the end of a path: on Windows the temporary folder can come back with
    /// another spelling (8.3 short name, `\\?\` prefix), so the test does not compare prefixes.
    fn last_two(p: &Path) -> String {
        let name = |p: &Path| p.file_name().unwrap().to_string_lossy().into_owned();
        format!("{}/{}", name(p.parent().unwrap()), name(p))
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-undo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a/sub")).unwrap();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        std::fs::write(dir.join("a/x.jpg"), b"photo").unwrap();
        std::fs::write(dir.join("a/x.jpg.xmp"), b"sidecar").unwrap();
        std::fs::write(dir.join("a/sub/y.mp4"), b"video").unwrap();
        dir
    }

    /// A paste of `paths` from "a/" into "b/" of `op`, as the app makes it: its undo.
    fn paste(rt: &tokio::runtime::Runtime, op: &Store, paths: &[&str], cut: bool, choices: HashMap<String, crate::transfer::Choice>) -> Last {
        paste_as(rt, op, (paths, cut, choices), Replaced::Deleted).unwrap()
    }

    /// `paste`, the files it replaces going as `replaced` says; its undo, or why it stopped.
    fn paste_as(rt: &tokio::runtime::Runtime, op: &Store, (paths, cut, choices): (&[&str], bool, HashMap<String, crate::transfer::Choice>), replaced: Replaced) -> Result<Last, crate::source::Error> {
        let clip = Clip { op: op.clone(), base: "/".into(), paths: paths.iter().map(|s| s.to_string()).collect(), cut, text: String::new() };
        let p = Progress { replaced, ..Default::default() };
        rt.block_on(async {
            let (_, r) = crate::transfer::run(&clip, op, "/", "b/", &choices, &p).await;
            r?;
            seal(&clip, op, "/", &p).await;
            Ok(p.undo.get().cloned().unwrap_or_default())
        })
    }

    /// Into the `.EyeCanSee-trash` of their folders: never the system trash in a test.
    const TO_TRASH: Replaced = Replaced::Into(Deletion::TrashFolder);

    fn replace(paths: &[&str]) -> HashMap<String, crate::transfer::Choice> {
        paths.iter().map(|p| (p.to_string(), crate::transfer::Choice::Replace)).collect()
    }

    fn read(dir: &Path, path: &str) -> String {
        std::fs::read_to_string(dir.join(path)).unwrap_or_else(|e| format!("{path}: {e}"))
    }

    /// #377 (Piero, 30/11): the files a paste replaced (Replace) go to the trash, here the
    /// `.EyeCanSee-trash` of their folders, instead of being deleted for good: a photo with its
    /// sidecar (on one disk a move renames over them), and a file of a folder merged. Undo puts
    /// back what came and then the files replaced, at their places; the trash folders go.
    #[test]
    fn replaced_files_come_back() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        for cut in [false, true] {
            let dir = folder(if cut { "replaced-move" } else { "replaced-copy" });
            std::fs::create_dir_all(dir.join("b/sub")).unwrap();
            for (path, text) in [("b/x.jpg", "old photo"), ("b/x.jpg.xmp", "old sidecar"), ("b/sub/y.mp4", "old video")] {
                std::fs::write(dir.join(path), text).unwrap();
            }
            let op = store(&dir);
            let last = paste_as(&rt, &op, (&["a/x.jpg", "a/sub/"], cut, replace(&["a/x.jpg", "a/sub/"])), TO_TRASH).unwrap();
            assert_eq!((read(&dir, "b/x.jpg"), read(&dir, "b/x.jpg.xmp"), read(&dir, "b/sub/y.mp4")), ("photo".into(), "sidecar".into(), "video".into()));
            let held = |path: &str| read(&dir, &format!("{}{TRASH_DIR}/{}", crate::source::parent(path), crate::source::name(path)));
            assert_eq!((held("b/x.jpg"), held("b/x.jpg.xmp"), held("b/sub/y.mp4")), ("old photo".into(), "old sidecar".into(), "old video".into()), "cut {cut}");
            let report = run(&rt, last);
            assert_eq!((report.done, report.left.len()), (3, 0), "{report:?}");
            assert_eq!((read(&dir, "b/x.jpg"), read(&dir, "b/x.jpg.xmp"), read(&dir, "b/sub/y.mp4")), ("old photo".into(), "old sidecar".into(), "old video".into()), "cut {cut}");
            assert!(!dir.join("b").join(TRASH_DIR).exists() && !dir.join("b/sub").join(TRASH_DIR).exists(), "the trash folders left");
            assert_eq!((read(&dir, "a/x.jpg"), read(&dir, "a/x.jpg.xmp"), read(&dir, "a/sub/y.mp4")), ("photo".into(), "sidecar".into(), "video".into()));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A file replaced stays in the trash, listed, when the item that replaced it is left as it
    /// was (changed since); one no longer in the trash is listed too. The rest is undone.
    #[test]
    fn replaced_files_left_are_listed() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = folder("replaced-left");
        std::fs::write(dir.join("a/w.jpg"), b"w").unwrap();
        std::fs::write(dir.join("b/x.jpg"), b"old x").unwrap();
        std::fs::write(dir.join("b/w.jpg"), b"old w").unwrap();
        let op = store(&dir);
        let last = paste_as(&rt, &op, (&["a/x.jpg", "a/w.jpg"], false, replace(&["a/x.jpg", "a/w.jpg"])), TO_TRASH).unwrap();
        std::fs::write(dir.join("b/x.jpg"), b"photo, edited").unwrap();
        std::fs::remove_file(dir.join("b").join(TRASH_DIR).join("w.jpg")).unwrap();
        let report = run(&rt, last);
        assert_eq!(report.done, 2, "w.jpg and the sidecar: {report:?}");
        let mut left: Vec<(String, Why)> = report.left.iter().map(|(p, w)| (last_two(p), w.clone())).collect();
        left.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(left, [("b/w.jpg".into(), Why::Gone), ("b/x.jpg".into(), Why::Changed), ("b/x.jpg".into(), Why::InTrash)]);
        assert_eq!((read(&dir, "b/x.jpg"), read(&dir, &format!("b/{TRASH_DIR}/x.jpg"))), ("photo, edited".into(), "old x".into()));
        assert!(!dir.join("b/w.jpg").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// LUNANN: a file replaced that does not come back from the trash (Windows, a path past 260 characters):
    /// what replaced it is put back in its place, not left away with nothing there; both are said, and the
    /// rest is undone. A copy, and a move, whose file is not where it came from either.
    #[test]
    fn a_new_file_stays_when_the_old_one_does_not_come_back() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        for cut in [false, true] {
            let dir = folder(if cut { "stuck-move" } else { "stuck-copy" });
            std::fs::write(dir.join("b/x.jpg"), b"old").unwrap();
            let last = paste_as(&rt, &store(&dir), (&["a/x.jpg"], cut, replace(&["a/x.jpg"])), TO_TRASH).unwrap();
            let Last::Local(mut rec) = last else { panic!("no undo of a local paste") };
            // The place of the old file is in a folder that is not there: the rename back fails.
            for e in &mut rec.entries {
                if let Some(crate::replaced::Away::Folder { place, .. }) = &mut e.replaced {
                    *place = dir.join("not-there/x.jpg");
                }
            }
            let report = run_how(&rt, Last::Local(rec), Deletion::TrashFolder);
            let left: Vec<(String, bool)> = report.left.iter().map(|(p, why)| (last_two(p), *why == Why::InTrash)).collect();
            let now = [read(&dir, "b/x.jpg"), read(&dir, &format!("b/{TRASH_DIR}/x.jpg"))];
            let moved_back = dir.join("a/x.jpg").exists();
            std::fs::remove_dir_all(&dir).unwrap();
            assert_eq!(now, ["photo", "old"], "cut {cut}: {left:?}");
            assert_eq!((left, report.done, moved_back), (vec![("b/x.jpg".into(), false), ("not-there/x.jpg".into(), true)], 1, !cut), "cut {cut}: the sidecar alone undone");
        }
    }

    /// A trash that refuses the file to replace (its trash folder cannot be made): that file is not
    /// replaced, the rest is pasted (Piero, 30/11), and the paste tells which and why for its
    /// message: the file there as it was, the one pasted where it was (also its sidecar), no
    /// hidden file left. A copy (written, then put in place) and a move on one disk (a rename).
    #[test]
    fn a_trash_that_refuses_replaces_nothing() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        for cut in [false, true] {
            let dir = folder(if cut { "refused-move" } else { "refused-copy" });
            std::fs::write(dir.join("a/w.jpg"), b"w").unwrap();
            std::fs::write(dir.join("b/x.jpg"), b"old").unwrap();
            std::fs::write(dir.join("b").join(TRASH_DIR), b"a file where the trash folder goes").unwrap();
            let op = store(&dir);
            let clip = Clip { op: op.clone(), base: "/".into(), paths: vec!["a/x.jpg".into(), "a/w.jpg".into()], cut, text: String::new() };
            let p = Progress { replaced: TO_TRASH, ..Default::default() };
            let (_, r) = rt.block_on(crate::transfer::run(&clip, &op, "/", "b/", &replace(&["a/x.jpg"]), &p));
            assert_eq!(r, Ok(()), "cut {cut}: the rest pasted");
            let kept = p.not_replaced.lock().unwrap().clone();
            assert_eq!(kept.iter().map(|(src, dest, e)| (src.as_str(), dest.as_str(), e.0)).collect::<Vec<_>>(), [("a/x.jpg", "b/x.jpg", crate::fault::REPLACED_TRASH)]);
            assert!(kept[0].2.1.starts_with("x.jpg\u{1}"), "{kept:?}");
            assert_eq!((read(&dir, "b/x.jpg"), read(&dir, "a/x.jpg"), read(&dir, "a/x.jpg.xmp")), ("old".into(), "photo".into(), "sidecar".into()), "cut {cut}");
            assert_eq!((read(&dir, "b/w.jpg"), dir.join("a/w.jpg").exists()), ("w".into(), !cut));
            let mut names: Vec<String> = std::fs::read_dir(dir.join("b")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            assert_eq!(names, [TRASH_DIR, "w.jpg", "x.jpg"]);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Only files of this computer's disks go to the trash, and only when the paste says so (the
    /// app's): the tests' pastes, phones and servers delete them as before.
    #[test]
    fn replaced_only_on_this_computer() {
        let dir = folder("replaced-where");
        let op = store(&dir);
        let memory = Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        assert_eq!(Replaced::Trash.how(&memory, "b/x.jpg"), None);
        assert_eq!(Replaced::Deleted.how(&op, "b/x.jpg"), None);
        assert_eq!(Replaced::Into(Deletion::Permanent).how(&op, "b/x.jpg"), None);
        assert_eq!(TO_TRASH.how(&op, "b/x.jpg"), Some(Deletion::TrashFolder));
        assert!(matches!(Replaced::Trash.how(&op, "b/x.jpg"), Some(Deletion::SystemTrash | Deletion::TrashFolder)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn run(rt: &tokio::runtime::Runtime, last: Last) -> Report {
        run_how(rt, last, Deletion::Permanent)
    }

    /// `run`, the copies going as `how` says.
    fn run_how(rt: &tokio::runtime::Runtime, last: Last, how: Deletion) -> Report {
        let Last::Local(rec) = last else { panic!("no undo of a local paste") };
        rt.block_on(undo(rec, Some(how), Arc::new(Undoing::default())))
    }

    /// D459: the undo of a copy and of a move with the stick pulled out, the one they went to or, of a move,
    /// the one they came from: said of the disk, not "changed since" nor in the system's words. With the
    /// disk there, as before: the item gone is "changed", the place that cannot be made is an error.
    #[test]
    fn an_undo_on_a_stick_pulled_out_says_the_disk() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        for (cut, out) in [(false, "b"), (true, "b"), (true, "a")] {
            for pulled in [true, false] {
                let dir = folder(&format!("stick-{cut}-{out}-{pulled}"));
                let op = store(&dir);
                let last = paste(&rt, &op, &["a/x.jpg", "a/sub/"], cut, HashMap::new());
                if pulled {
                    crate::stick::pretend::pull(&op.local_file(out).unwrap());
                } else {
                    std::fs::remove_dir_all(dir.join(out)).unwrap();
                    std::fs::write(dir.join(out), "").unwrap();
                }
                let report = run(&rt, last);
                let _ = std::fs::remove_dir_all(&dir);
                assert_eq!((report.done, report.left.len(), report.rest.len()), (0, 3, 0), "{cut} {out} {pulled}: {report:?}");
                for (path, why) in &report.left {
                    let gone = *why == Why::Failed(crate::stick::GONE.into());
                    assert_eq!(gone, pulled, "{cut} {out}: {path:?} {why:?}");
                    assert!(pulled || if out == "b" { *why == Why::Changed } else { matches!(why, Why::Failed(_)) }, "{path:?} {why:?}");
                }
            }
        }
    }

    /// D459: the disk goes a moment after the error, the files still seen: the trash that refuses a copy,
    /// and a file replaced not found in the trash. One that stays: the error as it came, and "not in the
    /// trash".
    #[test]
    #[cfg(target_os = "linux")]
    fn an_undo_whose_disk_goes_a_moment_later_says_the_disk() {
        use crate::stick::pretend;
        let rt = tokio::runtime::Runtime::new().unwrap();
        for goes in [true, false] {
            let dir = folder(&format!("stick-soon-{goes}")).canonicalize().unwrap();
            std::fs::write(dir.join("b/x.jpg"), b"old").unwrap();
            std::fs::write(dir.join("a/w.jpg"), b"w").unwrap();
            let op = store(&dir);
            let last = paste_as(&rt, &op, (&["a/x.jpg"], false, replace(&["a/x.jpg"])), TO_TRASH).unwrap();
            std::fs::remove_dir_all(dir.join("b").join(TRASH_DIR)).unwrap();
            pretend::on_disk(&dir.join("b"), move |sys| {
                if goes && sys.join("dev/block/8:17").exists() {
                    pretend::gone_from(sys);
                }
            });
            let gone = Why::Failed(crate::stick::GONE.into());
            let report = run(&rt, last);
            let left: Vec<_> = report.left.iter().map(|(p, w)| (last_two(p), w.clone())).collect();
            assert_eq!(left, [("b/x.jpg".into(), if goes { gone.clone() } else { Why::Gone })], "goes: {goes}");
            let last = paste(&rt, &op, &["a/w.jpg"], false, HashMap::new());
            std::fs::write(dir.join("b").join(TRASH_DIR), b"a file where the trash folder goes").unwrap();
            let report = run_how(&rt, last, Deletion::TrashFolder);
            assert_eq!(read(&dir, "b/w.jpg"), "w");
            let _ = std::fs::remove_dir_all(&dir);
            assert!(matches!(&report.left[..], [(_, Why::Failed(e))] if (Why::Failed(e.clone()) == gone) == goes), "goes: {goes}: {report:?}");
        }
    }

    /// D245: the folder `a/sub/` moved into `b/`, merged into the one there (`b/sub/y.mp4`
    /// replaced, to the trash folder next to it), cancelled once all of it was copied: every
    /// original stays. Its undo. All contents made up; `name`: of one test only.
    #[cfg(unix)]
    fn moved_in_part(rt: &tokio::runtime::Runtime, name: &str) -> (PathBuf, Last) {
        let dir = folder(name);
        std::fs::create_dir_all(dir.join("a/sub/deep")).unwrap();
        std::fs::create_dir_all(dir.join("b/sub")).unwrap();
        for (path, text) in [("a/sub/added.mp4", "added"), ("a/sub/deep/z.png", "deep"), ("b/sub/y.mp4", "old video")] {
            std::fs::write(dir.join(path), text).unwrap();
        }
        let last = cancelled_once_copied(rt, &dir, name);
        assert_eq!((read(&dir, "b/sub/y.mp4"), read(&dir, "b/sub/added.mp4"), read(&dir, "b/sub/deep/z.png")), ("video".into(), "added".into(), "deep".into()));
        originals_whole(&dir);
        (dir, last)
    }

    /// The folder "a/sub/" moved into "b/" as from another disk (another `base`: copied, then deleted), with a
    /// last file named after `name` at whose arrival Cancel is pressed: no original goes. Its undo.
    #[cfg(unix)]
    fn cancelled_once_copied(rt: &tokio::runtime::Runtime, dir: &Path, name: &str) -> Last {
        let (op, last) = (store(dir), format!("sub/z-{name}.mp4"));
        std::fs::write(dir.join("a").join(&last), b"last").unwrap();
        let clip = Clip { op: op.clone(), base: "other".into(), paths: vec!["a/sub/".into()], cut: true, text: String::new() };
        let p = Progress { replaced: TO_TRASH, ..Default::default() };
        let cancel = p.cancel.clone();
        crate::source::arrived::LATE.lock().unwrap().push((Path::new("b").join(last).join("arrived"), Box::new(move || cancel.store(true, Ordering::Relaxed))));
        rt.block_on(async {
            assert_eq!(crate::transfer::run(&clip, &op, "/", "b/", &replace(&["a/sub/"]), &p).await.1.unwrap_err().0, "error-cancelled");
            seal(&clip, &op, "/", &p).await;
        });
        p.undo.get().cloned().unwrap()
    }

    #[cfg(unix)]
    fn originals_whole(dir: &Path) {
        let found = ["a/sub/y.mp4", "a/sub/added.mp4", "a/sub/deep/z.png"].map(|p| read(dir, p));
        assert_eq!((found, std::fs::read_dir(dir.join("a/sub")).unwrap().count()), (["video", "added", "deep"].map(String::from), 4));
    }

    /// What was left, by the last two names of its path.
    #[cfg(unix)]
    fn left_of(report: &Report) -> Vec<(String, Why)> {
        report.left.iter().map(|(p, w)| (last_two(p), w.clone())).collect()
    }

    /// D245: the undo of a move whose originals stayed on purpose found them in their place and
    /// left everything as it was: the copies there, the file replaced in the trash, an item "not
    /// put back" that had never moved. Now the copies go to the trash, the file replaced comes
    /// back, a folder the move made goes, and the originals are not touched.
    #[cfg(unix)]
    #[test]
    fn d245_copies_of_originals_that_stayed_go() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        for how in [Deletion::TrashFolder, Deletion::Permanent] {
            let (dir, last) = moved_in_part(&rt, "stayed");
            let report = run_how(&rt, last, how);
            assert_eq!((left_of(&report), report.done, report.trashed), (vec![], 4, 4), "{how:?}");
            assert_eq!(read(&dir, "b/sub/y.mp4"), "old video");
            assert!(!dir.join("b/sub/added.mp4").exists() && !dir.join("b/sub/deep/z.png").exists());
            originals_whole(&dir);
            if how == Deletion::TrashFolder {
                let held = |p: &str| read(&dir, &format!("b/sub/{TRASH_DIR}/{p}"));
                assert_eq!(held("added.mp4"), "added", "a copy not in the trash");
                assert_eq!(read(&dir, &format!("b/sub/deep/{TRASH_DIR}/z.png")), "deep", "a copy not in the trash");
            } else {
                assert!(!dir.join("b/sub/deep").exists(), "the folder made by the move left, empty");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// D245, a folder with no folder of its name there, copied whole from another place: one item. SPANN: each
    /// original is looked at when the undo is asked. One gone since, its copy goes back to its place, and
    /// only the others' go to the trash; all gone, the folder goes back whole; one changed, nothing of it is
    /// touched and it is named.
    #[cfg(unix)]
    #[test]
    fn d245_a_whole_folder_whose_originals_stayed() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        for since in ["as it was", "a file gone", "all gone", "a file changed"] {
            let dir = folder("stayed-whole");
            std::fs::create_dir_all(dir.join("a/sub/deep")).unwrap();
            std::fs::write(dir.join("a/sub/deep/z.png"), b"deep").unwrap();
            let last = cancelled_once_copied(&rt, &dir, "stayed-whole");
            assert_eq!([read(&dir, "b/sub/y.mp4"), read(&dir, "b/sub/deep/z.png")], ["video", "deep"]);
            match since {
                "a file gone" => std::fs::remove_dir_all(dir.join("a/sub/deep")).unwrap(),
                "all gone" => std::fs::remove_dir_all(dir.join("a/sub")).unwrap(),
                "a file changed" => std::fs::write(dir.join("a/sub/deep/z.png"), b"edited since").unwrap(),
                _ => {}
            }
            let report = run_how(&rt, last, Deletion::TrashFolder);
            let (left, done, trashed) = match since {
                "as it was" => (vec![], 1, 1),
                "a file gone" => (vec![], 3, 2),
                "all gone" => (vec![], 1, 0),
                _ => (vec![("deep/z.png".to_string(), Why::Taken)], 2, 2),
            };
            assert_eq!((left_of(&report), report.done, report.trashed), (left, done, trashed), "{since}");
            let edited = since == "a file changed";
            let originals = ["a/sub/y.mp4", "a/sub/deep/z.png", "a/sub/z-stayed-whole.mp4"].map(|f| read(&dir, f));
            assert_eq!(originals, ["video", if edited { "edited since" } else { "deep" }, "last"], "{since}");
            assert_eq!(dir.join("b/sub/deep/z.png").exists(), edited, "{since}");
            let trash = match since {
                "as it was" => format!("b/{TRASH_DIR}/sub/y.mp4"),
                _ => format!("b/sub/{TRASH_DIR}/y.mp4"),
            };
            assert_eq!(dir.join(trash).exists(), trashed > 0, "{since}: the copy of an original that is there");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// D245: an original gone since the move: the copy is put back, as after any move, and the
    /// file it replaced comes back too.
    #[cfg(unix)]
    #[test]
    fn d245_an_original_gone_gets_its_copy_back() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (dir, last) = moved_in_part(&rt, "stayed-gone");
        std::fs::remove_file(dir.join("a/sub/y.mp4")).unwrap();
        let report = run_how(&rt, last, Deletion::TrashFolder);
        assert_eq!((left_of(&report), report.done, report.trashed), (vec![], 4, 3));
        assert_eq!(read(&dir, "b/sub/y.mp4"), "old video");
        originals_whole(&dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// D245: an original, or a copy, changed since the move: neither is touched, the file replaced
    /// stays in the trash, and the undo says so as before.
    #[cfg(unix)]
    #[test]
    fn d245_changed_since_both_stay() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        for (edited, why) in [("a/sub/y.mp4", ("sub/y.mp4".to_string(), Why::Taken)), ("b/sub/y.mp4", ("sub/y.mp4".to_string(), Why::Changed))] {
            let (dir, last) = moved_in_part(&rt, "stayed-changed");
            std::fs::write(dir.join(edited), b"edited since").unwrap();
            let report = run_how(&rt, last, Deletion::TrashFolder);
            assert_eq!(left_of(&report), [why, ("sub/y.mp4".into(), Why::InTrash)], "{edited}");
            let other = if edited.starts_with('a') { "b/sub/y.mp4" } else { "a/sub/y.mp4" };
            assert_eq!((read(&dir, edited), read(&dir, other)), ("edited since".into(), "video".into()));
            assert_eq!(read(&dir, &format!("b/sub/{TRASH_DIR}/y.mp4")), "old video");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// SPANN: a move stopped halfway (here by a file where one of its folders goes), its originals all
    /// there: the copies go to the trash, and the files they replaced come back. Up to 0.80.0 nothing was
    /// touched, and they were listed as not put back.
    #[cfg(unix)]
    #[test]
    fn spann_a_move_stopped_halfway_gives_back_what_it_replaced() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = folder("stayed-stopped");
        for d in ["a/sub/zz", "b/sub"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        for (path, text) in [("b/sub/y.mp4", "old video"), ("b/sub/zz", "a file")] {
            std::fs::write(dir.join(path), text).unwrap();
        }
        let op = store(&dir);
        let clip = Clip { op: op.clone(), base: "/".into(), paths: vec!["a/sub/".into()], cut: true, text: String::new() };
        let p = Progress { replaced: TO_TRASH, ..Default::default() };
        rt.block_on(async {
            assert!(crate::transfer::run(&clip, &op, "/", "b/", &replace(&["a/sub/"]), &p).await.1.is_err());
            seal(&clip, &op, "/", &p).await;
        });
        assert_eq!(read(&dir, "b/sub/y.mp4"), "video", "stopped before the file");
        let report = run_how(&rt, p.undo.get().cloned().unwrap(), Deletion::TrashFolder);
        assert_eq!((left_of(&report), report.done, report.trashed), (vec![], 1, 1));
        let held = std::fs::read_dir(dir.join("b/sub").join(TRASH_DIR)).unwrap().map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap()).collect::<Vec<_>>();
        assert_eq!((read(&dir, "a/sub/y.mp4"), read(&dir, "b/sub/y.mp4"), held), ("video".into(), "old video".into(), vec!["video".to_string()]));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// D245: an original that went in part, or changed size, before the stamps were taken: the copy
    /// is the only whole one, and never counts as one of an original in its place.
    #[test]
    fn d245_a_copy_more_whole_than_its_original() {
        let dir = folder("stayed-less");
        std::fs::create_dir_all(dir.join("b/sub")).unwrap();
        std::fs::write(dir.join("b/sub/y.mp4"), b"video").unwrap();
        let op = store(&dir);
        let places = ("a/sub/y.mp4".to_string(), "b/sub/y.mp4".to_string());
        let (from, to) = ("a/sub/".to_string(), "b/sub/".to_string());
        let did = [Did::Item { from: from.clone(), to: to.clone() }, Did::Part { from, to }, Did::Part { from: places.0.clone(), to: places.1 }];
        let copied = Originals { copied: [places.0.clone()].into(), ..Default::default() };
        let original = || record(&op, &op, &did, &copied).unwrap().iter().any(|e| e.original.is_some());
        assert!(original());
        // Deleted by the move: a file there now is another one.
        let gone = Originals { gone: copied.copied.clone(), ..copied.clone() };
        assert!(record(&op, &op, &did, &gone).unwrap().iter().all(|e| e.original.is_none()));
        std::fs::write(dir.join("a/sub/y.mp4"), b"cut").unwrap();
        assert!(!original(), "another size");
        std::fs::remove_file(dir.join("a/sub/y.mp4")).unwrap();
        assert!(!original(), "gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// D245: the folder of arrival a link to the one moved: the "copy" is the original itself, the
    /// only one, and never goes to the trash.
    #[cfg(unix)]
    #[test]
    fn d245_an_original_through_a_link_is_no_copy() {
        let dir = folder("stayed-link");
        std::os::unix::fs::symlink(dir.join("a/sub"), dir.join("b/sub")).unwrap();
        let op = store(&dir);
        let did = [Did::Item { from: "a/sub/y.mp4".into(), to: "b/sub/y.mp4".into() }];
        let originals = Originals { copied: ["a/sub/y.mp4".to_string()].into(), ..Default::default() };
        assert_eq!(record(&op, &op, &did, &originals).unwrap()[0].original, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A move on one disk, a photo with its sidecar and a folder: Undo puts them back where they
    /// were, under their names, and the folder of arrival is as before.
    #[test]
    fn a_move_goes_back() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = folder("move");
        let op = store(&dir);
        let last = paste(&rt, &op, &["a/x.jpg", "a/sub/"], true, HashMap::new());
        assert!(dir.join("b/x.jpg").exists() && dir.join("b/x.jpg.xmp").exists() && dir.join("b/sub/y.mp4").exists() && !dir.join("a/x.jpg").exists());
        let report = run(&rt, last);
        assert_eq!((report.done, report.left.len()), (3, 0), "{report:?}");
        assert_eq!(std::fs::read(dir.join("a/x.jpg")).unwrap(), b"photo");
        assert_eq!(std::fs::read(dir.join("a/x.jpg.xmp")).unwrap(), b"sidecar");
        assert_eq!(std::fs::read(dir.join("a/sub/y.mp4")).unwrap(), b"video");
        assert_eq!(std::fs::read_dir(dir.join("b")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A copy kept both as "x (2).jpg": Undo takes away the copies only, never the originals nor
    /// what was in the folder before.
    #[test]
    fn a_copy_goes() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = folder("copy");
        std::fs::write(dir.join("b/x.jpg"), b"there before").unwrap();
        let op = store(&dir);
        let keep = HashMap::from([("a/x.jpg".to_string(), crate::transfer::Choice::KeepBoth)]);
        let last = paste(&rt, &op, &["a/x.jpg", "a/sub/"], false, keep);
        assert!(dir.join("b/x (2).jpg").exists() && dir.join("b/sub/y.mp4").exists());
        let report = run(&rt, last);
        assert_eq!((report.done, report.left.len()), (3, 0), "{report:?}");
        let mut names: Vec<String> = std::fs::read_dir(dir.join("b")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["x.jpg"]);
        assert_eq!(std::fs::read(dir.join("b/x.jpg")).unwrap(), b"there before");
        assert!(dir.join("a/x.jpg").exists() && dir.join("a/x.jpg.xmp").exists() && dir.join("a/sub/y.mp4").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A folder merged into one already there: Undo takes back only what came into it, a folder
    /// the merge made too, and leaves what was there before, also in a move.
    #[test]
    fn a_merge_keeps_what_was_there() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        for cut in [false, true] {
            let dir = folder(if cut { "merge-move" } else { "merge-copy" });
            std::fs::create_dir_all(dir.join("a/sub/deep")).unwrap();
            std::fs::write(dir.join("a/sub/deep/z.png"), b"deep").unwrap();
            std::fs::create_dir_all(dir.join("b/sub")).unwrap();
            std::fs::write(dir.join("b/sub/mine.txt"), b"mine").unwrap();
            let op = store(&dir);
            let merge = HashMap::from([("a/sub/".to_string(), crate::transfer::Choice::Replace)]);
            let last = paste(&rt, &op, &["a/sub/"], cut, merge);
            assert!(dir.join("b/sub/deep/z.png").exists() && dir.join("b/sub/y.mp4").exists());
            let report = run(&rt, last);
            assert_eq!((report.done, report.left.len()), (2, 0), "{report:?}");
            assert_eq!(std::fs::read(dir.join("b/sub/mine.txt")).unwrap(), b"mine");
            assert!(!dir.join("b/sub/y.mp4").exists() && !dir.join("b/sub/deep").exists(), "the merge's own items go");
            assert!(dir.join("a/sub/deep/z.png").exists(), "cut {cut}");
            assert!(dir.join("a/sub/y.mp4").exists());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Audit 30/12 R04.1: a file kept by a No to Windows' own question in a folder that a merge made: the folders
    /// that hold it can still be undone with it, and the next Undo takes them away too; not what was there
    /// before, and not one that holds nothing kept, gone at once.
    #[test]
    fn the_folders_of_a_copy_kept_by_a_no_go_with_it() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = folder("merge-no");
        for d in ["a/sub/new/deep", "a/sub/other", "b/sub"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        for (path, text) in [("a/sub/new/deep/z.png", "made up z"), ("a/sub/other/w.png", "made up w"), ("b/sub/mine.txt", "mine")] {
            std::fs::write(dir.join(path), text).unwrap();
        }
        let last = paste(&rt, &store(&dir), &["a/sub/"], false, replace(&["a/sub/"]));
        let Last::Local(rec) = last else { panic!("no undo of a local paste") };
        let big = rec.entries.iter().find(|e| e.to.ends_with("z.png")).unwrap().to.clone();
        NO.lock().unwrap().push(big.clone());
        let report = run(&rt, Last::Local(rec.clone()));
        NO.lock().unwrap().retain(|p| *p != big);
        assert_eq!((report.done, report.left.len(), report.rest.len()), (2, 0, 0), "{report:?}");
        assert!(read(&dir, "b/sub/new/deep/z.png") == "made up z" && !dir.join("b/sub/other").exists());
        // As `App::undo_files_ended` puts them back in Undo.
        let again = Record { entries: report.kept.into_iter().chain(report.rest).collect(), ..rec };
        assert_eq!(again.items(), 1);
        let report = run(&rt, Last::Local(again));
        assert_eq!((report.done, report.left.len(), report.kept.len()), (1, 0, 0), "{report:?}");
        assert!(!dir.join("b/sub/new").exists(), "the folders that the paste made are still there, empty");
        assert_eq!(read(&dir, "b/sub/mine.txt"), "mine");
        assert_eq!(read(&dir, "a/sub/new/deep/z.png"), "made up z");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Changed, renamed, removed since, or a move whose place is taken: left as it is, listed;
    /// the rest is undone.
    #[test]
    fn changed_items_stay() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = folder("changed");
        std::fs::write(dir.join("a/w.jpg"), b"w").unwrap();
        std::fs::write(dir.join("a/v.jpg"), b"v").unwrap();
        let op = store(&dir);
        let last = paste(&rt, &op, &["a/x.jpg", "a/sub/", "a/w.jpg", "a/v.jpg"], true, HashMap::new());
        std::fs::write(dir.join("b/x.jpg"), b"photo, edited").unwrap();
        std::fs::write(dir.join("b/sub/new.txt"), b"new").unwrap();
        std::fs::rename(dir.join("b/w.jpg"), dir.join("b/w2.jpg")).unwrap();
        std::fs::write(dir.join("a/v.jpg"), b"another v").unwrap();
        let report = run(&rt, last);
        assert_eq!(report.done, 1, "only the sidecar: {report:?}");
        let why = |p: &str| report.left.iter().find(|(l, _)| l.ends_with(p)).map(|(_, w)| w.clone());
        assert_eq!(why("b/x.jpg"), Some(Why::Changed));
        assert_eq!(why("b/sub"), Some(Why::Changed));
        assert_eq!(why("b/w.jpg"), Some(Why::Changed));
        assert_eq!(why("a/v.jpg"), Some(Why::Taken));
        assert_eq!(std::fs::read(dir.join("a/v.jpg")).unwrap(), b"another v");
        assert_eq!(std::fs::read(dir.join("b/v.jpg")).unwrap(), b"v");
        assert!(dir.join("a/x.jpg.xmp").exists() && dir.join("b/x.jpg").exists() && dir.join("b/sub/new.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Back from another disk (where a rename cannot go): copied whole, then removed. Cancel in
    /// the middle leaves the item where it was put, with no half copy, and the undo for later.
    #[test]
    fn back_from_another_disk() {
        let dir = folder("disk");
        let u = Undoing::default();
        std::fs::create_dir_all(dir.join("b/sub2/in")).unwrap();
        std::fs::write(dir.join("b/sub2/in/z.bin"), vec![3u8; 3 << 20]).unwrap();
        assert!(copy_all(&dir.join("b/sub2"), &dir.join("a/sub2"), &u, &mut Vec::new()).unwrap());
        assert_eq!(std::fs::read(dir.join("a/sub2/in/z.bin")).unwrap(), vec![3u8; 3 << 20]);
        assert_eq!(u.bytes.load(Ordering::Relaxed), 3 << 20);
        u.cancel.store(true, Ordering::Relaxed);
        assert!(!copy_all(&dir.join("b/sub2"), &dir.join("a/sub3"), &u, &mut Vec::new()).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// USBW: a big file put back on a USB stick reaches it in steps (`stick::Steps`), as a paste
    /// there; on another disk only at its end. 20 MB, made up; the stick is a folder called so.
    #[test]
    fn put_back_on_a_stick_in_steps() {
        let dir = folder("back-stick");
        std::fs::create_dir_all(dir.join("stick")).unwrap();
        crate::stick::pretend::plug(&dir.join("stick"));
        let other = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices));
        let waits = |to: &str| {
            std::fs::write(dir.join("moved.mp4"), vec![5u8; 20 << 20]).unwrap();
            assert_eq!(back_with(&dir.join(to), &dir.join("moved.mp4"), &Undoing::default(), other), Ok(()));
            crate::stick::pretend::waits(&dir).len()
        };
        let (stick, elsewhere) = (waits("stick/a.mp4"), waits("a.mp4"));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((stick, elsewhere), (2, 0));
    }

    /// `back` where a rename cannot go (another disk): copied, then the item moved goes; an error
    /// in the copy or Cancel leaves the item where it was put, whole, and nothing at its place.
    #[test]
    fn put_back_from_another_disk() {
        #[cfg(unix)]
        crate::test_skip::as_a_user();
        let dir = folder("back");
        let other = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices));
        std::fs::create_dir_all(dir.join("b/sub")).unwrap();
        std::fs::write(dir.join("b/sub/z.bin"), vec![5u8; 2 << 20]).unwrap();
        // Cancel: nothing at its place, the item whole where it was put.
        let u = Undoing::default();
        u.cancel.store(true, Ordering::Relaxed);
        assert_eq!(back_with(&dir.join("c/sub"), &dir.join("b/sub"), &u, other), Err(None));
        // Under its hidden name either.
        let back = || std::fs::read_dir(dir.join("c")).map_or(Vec::new(), |d| d.map(|f| f.unwrap().file_name()).collect());
        assert_eq!(back(), Vec::<std::ffi::OsString>::new());
        assert_eq!(std::fs::read(dir.join("b/sub/z.bin")).unwrap().len(), 2 << 20);
        // An error in the copy: the same, said.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.join("b/sub/z.bin"), std::fs::Permissions::from_mode(0o000)).unwrap();
            let r = back_with(&dir.join("c/sub"), &dir.join("b/sub"), &Undoing::default(), other);
            assert!(matches!(r, Err(Some(Why::Failed(_)))), "{r:?}");
            assert_eq!(back(), Vec::<std::ffi::OsString>::new());
            assert!(dir.join("b/sub/z.bin").exists());
            std::fs::set_permissions(dir.join("b/sub/z.bin"), std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        // Done: at its place whole, with its modification date, gone from where it was put.
        let then = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(981_173_106);
        std::fs::File::options().write(true).open(dir.join("b/sub/z.bin")).unwrap().set_modified(then).unwrap();
        let u = Undoing::default();
        assert_eq!(back_with(&dir.join("c/sub"), &dir.join("b/sub"), &u, other), Ok(()));
        assert_eq!(std::fs::read(dir.join("c/sub/z.bin")).unwrap(), vec![5u8; 2 << 20]);
        assert_eq!(std::fs::metadata(dir.join("c/sub/z.bin")).unwrap().modified().unwrap(), then);
        assert!(!dir.join("b/sub").exists());
        assert_eq!((u.bytes.load(Ordering::Relaxed), u.size.load(Ordering::Relaxed)), (2 << 20, 2 << 20));
        // Its place taken meanwhile: left, said.
        std::fs::create_dir_all(dir.join("b/sub")).unwrap();
        assert_eq!(back_with(&dir.join("c/sub"), &dir.join("b/sub"), &Undoing::default(), other), Err(Some(Why::Taken)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// RILDUB R01.1: the disk fails once the copy back has the item's name: the copy goes, and the item stays
    /// only where it was put. It stayed in both places, and a second undo found the place taken.
    #[cfg(target_os = "linux")]
    #[test]
    fn back_under_its_name_and_not_on_the_disk() {
        let dir = folder("back-not-written");
        let other = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices));
        std::fs::create_dir_all(dir.join("b/sub")).unwrap();
        for file in ["b/sub/z.bin", "b/one.bin"] {
            std::fs::write(dir.join(file), b"made up").unwrap();
        }
        // Its folder, or on a stick the item itself as it takes its name, not written.
        for step in ["folder", "item"] {
            let c = dir.join(step);
            std::fs::create_dir(&c).unwrap();
            if step == "item" {
                crate::crypt::pretend::mount(&c.canonicalize().unwrap(), "vfat");
            }
            for (item, file) in [("sub", "b/sub/z.bin"), ("one.bin", "b/one.bin")] {
                crate::source::fat_names::steps::never(&if step == "item" { c.join(item) } else { c.clone() }, step, libc::EIO);
                let r = back_with(&c.join(item), &dir.join("b").join(item), &Undoing::default(), other);
                assert!(matches!(r, Err(Some(Why::Failed(_)))), "{step}, {item}: {r:?}");
                let back: Vec<_> = std::fs::read_dir(&c).unwrap().map(|f| f.unwrap().file_name()).collect();
                assert!(back.is_empty(), "{step}, {item}: in both places: {back:?}");
                assert_eq!(std::fs::read(dir.join(file)).unwrap(), b"made up");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Audit 30/12 N51.3: an item of another program that takes the place once it was seen free, just before
    /// the rename: it stays, and the item moved stays where it was put.
    #[test]
    fn never_over_an_item_that_came_meanwhile() {
        let dir = folder("back-meanwhile");
        std::fs::create_dir_all(dir.join("c")).unwrap();
        std::fs::write(dir.join("one.jpg"), b"moved, made up").unwrap();
        let late = |from: &Path, to: &Path| {
            std::fs::write(to, b"another, made up").unwrap();
            RENAME(from, to)
        };
        let r = back_with(&dir.join("c/one.jpg"), &dir.join("one.jpg"), &Undoing::default(), late);
        let now = (std::fs::read(dir.join("c/one.jpg")).ok(), std::fs::read(dir.join("one.jpg")).ok());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(r, Err(Some(Why::Taken)));
        assert_eq!(now, (Some(b"another, made up".to_vec()), Some(b"moved, made up".to_vec())));
    }

    /// A file and a folder, with permissions and dates of their own, copied back from another disk, as from
    /// the trash (`own`) or as moved there, that disk one of `kind` (`None`: the one of the test): the permissions and
    /// dates where they were, once back, and the permissions of new ones. Made-up contents.
    fn back_dressed(own: bool, kind: Option<&'static str>) -> [Vec<(&'static str, std::fs::Permissions, SystemTime)>; 3] {
        let dir = folder(&format!("back-{own}-{}", kind.unwrap_or("same")));
        let other = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices));
        for file in ["there/one.jpg", "there/sub/in/two.jpg", "new/one.jpg", "new/sub/in/two.jpg"] {
            std::fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
            std::fs::write(dir.join(file), b"made up").unwrap();
        }
        // The deepest first: what is made in a folder changes its date.
        let items = [("one.jpg", 0o755), ("sub/in/two.jpg", 0o440), ("sub/in", 0o700), ("sub", 0o750)];
        for (n, (item, mode)) in items.iter().enumerate() {
            let at = dir.join("there").join(item);
            crate::source::set_modified(&at, std::time::UNIX_EPOCH + std::time::Duration::from_secs(981_173_106 + n as u64)).unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(&at, std::os::unix::fs::PermissionsExt::from_mode(*mode)).unwrap();
            #[cfg(windows)]
            let _ = mode;
        }
        let look = |under: &str| {
            let one = |(item, _)| dir.join(under).join(item).metadata().map(|m| (item, m.permissions(), m.modified().unwrap())).unwrap();
            items.into_iter().map(one).collect::<Vec<_>>()
        };
        let before = look("there");
        if let Some(kind) = kind {
            crate::crypt::pretend::mount(&dir.join("there"), kind);
        }
        for item in ["one.jpg", "sub"] {
            let u = Undoing { own, ..Default::default() };
            assert_eq!(back_with(&dir.join("back").join(item), &dir.join("there").join(item), &u, other), Ok(()), "{item}");
        }
        let seen = [before, look("back"), look("new")];
        let _ = std::fs::remove_dir_all(&dir);
        seen
    }

    /// PERANN (25/12): a replaced file, or a folder, back from a trash on another disk came back with the
    /// permissions of a new one, and a folder with its date: it has those it had in the trash.
    #[test]
    fn back_from_the_trash_with_its_permissions_and_dates() {
        let [before, back, _] = back_dressed(true, None);
        assert_eq!(back, before);
    }

    /// An item moved to a disk without permissions has there those the disk shows for all (755 on exFAT), not its own:
    /// put back, it has those of a new one. On any other the move took them there (E.51), and they come back; not on
    /// Windows, where a new file has those of its folder. A file has its date.
    #[test]
    fn put_back_with_the_permissions_it_was_moved_with() {
        for (kind, kept) in [(None, cfg!(target_os = "linux")), (Some("exfat"), false)] {
            let [before, back, new] = back_dressed(false, kind);
            for ((back, before), new) in back.iter().zip(&before).zip(&new) {
                // On a disk without permissions one closed to others stays so.
                let private = kind.is_some() && cfg!(target_os = "linux") && back.0 == "sub/in";
                let expected = if kept || private { before } else { new };
                assert_eq!((back.0, &back.1), (expected.0, &expected.1), "{kind:?}");
                assert!(!back.0.ends_with(".jpg") || back.2 == before.2, "{}: its date", back.0);
            }
        }
    }

    /// 24/12, SPA: a folder moved to another disk and put back by Undo: what another program puts in
    /// it once it was copied back (a photo, a folder, also in a folder below), and a file it adds
    /// to, were deleted with it for good. They stay, with the folders that hold them, and are said;
    /// all the rest goes back. A file alone added to meanwhile stays too. Made-up names and contents.
    #[test]
    fn spa_what_arrives_during_the_way_back_stays() {
        let dir = folder("spa");
        let other = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices));
        for (path, data) in [("sub/a.jpg", "moved"), ("sub/in/b.jpg", "moved too"), ("sub/gone/c.jpg", "moved as well"), ("sub/log.txt", "one"), ("one.txt", "one")] {
            std::fs::create_dir_all(dir.join("b").join(path).parent().unwrap()).unwrap();
            std::fs::write(dir.join("b").join(path), data).unwrap();
        }
        let put = |path: &str, data: &str| {
            let at = dir.join("b").join(path);
            (at, data.to_string())
        };
        let theirs = vec![put("sub/new.jpg", "theirs"), put("sub/in/new.jpg", "theirs, below"), put("sub/log.txt", "one, two")];
        let write = |all: Vec<(PathBuf, String)>| Box::new(move || all.into_iter().for_each(|(at, data)| std::fs::write(at, data).unwrap()));
        BACK.lock().unwrap().push((dir.join("b/sub"), write(theirs)));
        BACK.lock().unwrap().push((dir.join("b/one.txt"), write(vec![put("one.txt", "one, two")])));
        let u = Undoing::default();
        for item in ["sub", "one.txt"] {
            assert_eq!(back_with(&dir.join("c").join(item), &dir.join("b").join(item), &u, other), Ok(()), "{item}");
        }
        let text = |path: &str| std::fs::read_to_string(dir.join(path)).ok();
        for (path, data) in [("b/sub/new.jpg", "theirs"), ("b/sub/in/new.jpg", "theirs, below"), ("b/sub/log.txt", "one, two"), ("b/one.txt", "one, two"), ("c/sub/a.jpg", "moved"), ("c/sub/in/b.jpg", "moved too"), ("c/sub/gone/c.jpg", "moved as well"), ("c/sub/log.txt", "one"), ("c/one.txt", "one")] {
            assert_eq!(text(path).as_deref(), Some(data), "{path}");
        }
        let mut said: Vec<_> = u.stayed.lock().unwrap().iter().map(|(p, why)| (p.strip_prefix(&dir).unwrap().to_path_buf(), why.clone())).collect();
        said.sort_by(|a, b| a.0.cmp(&b.0));
        let all = [("b/one.txt", Why::Changed), ("b/sub/in/new.jpg", Why::Arrived), ("b/sub/log.txt", Why::Changed), ("b/sub/new.jpg", Why::Arrived)];
        assert_eq!(said, all.map(|(p, why)| (PathBuf::from(p), why)));
        for path in ["b/sub/a.jpg", "b/sub/in/b.jpg", "b/sub/gone"] {
            assert!(!dir.join(path).exists(), "{path} went back, and is still here");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same between two real disks, from the move to its undo as the app does them:
    /// `EYECANSEE_OTHER_DISK=<a folder of another disk>`, TMPDIR on the first one. A new folder in
    /// each, removed. `cargo test spa_two_disks_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a folder on another disk than TMPDIR: EYECANSEE_OTHER_DISK"]
    fn spa_two_disks_live() {
        let dir = folder("spa-live").canonicalize().unwrap();
        let far = PathBuf::from(std::env::var("EYECANSEE_OTHER_DISK").expect("EYECANSEE_OTHER_DISK")).join(format!("eyecansee-spa-{}", std::process::id()));
        std::fs::create_dir_all(&far).unwrap();
        std::fs::write(dir.join("a/sub/photo.jpg"), "moved, made up").unwrap();
        let whole = |p: &Path| p.to_str().unwrap().trim_start_matches('/').to_string() + "/";
        let op = store(Path::new("/"));
        let clip = Clip { op: op.clone(), base: "/".into(), paths: vec![whole(&dir.join("a/sub"))], cut: true, text: String::new() };
        let p = Progress::default();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let report = rt.block_on(async {
            crate::transfer::run(&clip, &op, "/", &whole(&far), &HashMap::new(), &p).await.1.unwrap();
            assert!(far.join("sub/photo.jpg").exists() && !dir.join("a/sub").exists(), "not moved");
            seal(&clip, &op, "/", &p).await;
            let Some(Last::Local(rec)) = p.undo.get() else { panic!("no undo") };
            let new = far.join("sub/new.jpg");
            BACK.lock().unwrap().push((far.join("sub"), Box::new(move || std::fs::write(new, "theirs, made up").unwrap())));
            undo(rec.clone(), None, Arc::new(Undoing::default())).await
        });
        let text = |p: PathBuf| std::fs::read_to_string(p).ok();
        let (back, new) = (text(dir.join("a/sub/photo.jpg")), text(far.join("sub/new.jpg")));
        println!("{report:?}; photo.jpg back: {back:?}; new.jpg, arrived meanwhile: {new:?}; photo.jpg still there: {}", far.join("sub/photo.jpg").exists());
        let _ = (std::fs::remove_dir_all(&dir), std::fs::remove_dir_all(&far));
        assert_eq!((back.as_deref(), new.as_deref()), (Some("moved, made up"), Some("theirs, made up")));
    }

    /// A moved file of 4 GiB (a small one that stands for it) going back to a disk that is FAT now:
    /// refused before a byte is written, nothing made there, the file stays where it was put. One a
    /// little shorter goes back. The limit to the byte: `four_gib_is_a_byte_too_many`. Made-up names.
    #[test]
    fn too_large_for_fat_refused_before_the_copy_back() {
        let dir = folder("fat").canonicalize().unwrap();
        let (from, to) = (dir.join("fat/big.mp4"), dir.join("b/big.mp4"));
        crate::test_folders::EACH_BYTE.set(1 << 20);
        std::fs::write(&to, [7; 4 << 10]).unwrap();
        crate::crypt::pretend::mount(&dir.join("fat"), "vfat");
        let u = Undoing::default();
        let other_disk = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices));
        let r = back_with(&from, &to, &u, other_disk);
        let (there, left, written) = (to.exists(), std::fs::read_dir(dir.join("fat")).unwrap().count(), u.bytes.load(Ordering::Relaxed));
        std::fs::write(&to, [7; (4 << 10) - 1]).unwrap();
        let shorter = back_with(&from, &to, &Undoing::default(), other_disk);
        let back = (from.metadata().map_or(0, |m| m.len()), to.exists());
        let _ = std::fs::remove_dir_all(&dir);
        let Err(Some(Why::Failed(why))) = r else { panic!("{r:?}") };
        assert!(matches!(crate::fault::recognise(&why), Some((crate::fault::Kind::TooLarge, _))), "{why}");
        assert_eq!((there, left, written), (true, 0, 0));
        assert!(shorter.is_ok(), "{shorter:?}");
        assert_eq!(back, ((4 << 10) - 1, false));
    }

    /// D15 (audit of 16/12): another program makes an item with the item's name at its place
    /// after the look that found it free, before the copy back from another disk makes its own.
    /// The copy back stopped there, and what it took away was the other program's item, for good:
    /// a file, or a folder with all it held. It stays now, the undo says the place is taken, and
    /// the item stays where it was put. The names and contents are made up for the test.
    #[test]
    fn d15_a_place_taken_meanwhile_is_not_emptied() {
        let dir = folder("d15-taken");
        std::fs::create_dir_all(dir.join("b/sub")).unwrap();
        std::fs::write(dir.join("b/sub/z.bin"), b"moved, made up").unwrap();
        std::fs::write(dir.join("b/one.txt"), b"moved file, made up").unwrap();
        for (item, theirs) in [("sub", "sub/theirs.txt"), ("one.txt", "one.txt")] {
            let (from, to) = (dir.join("c").join(item), dir.join("b").join(item));
            // The rename finds another disk; meanwhile another program makes the item.
            let other = |_: &Path, _: &Path| {
                let theirs = dir.join("c").join(theirs);
                std::fs::create_dir_all(theirs.parent().unwrap()).unwrap();
                std::fs::write(&theirs, b"another program's, made up").unwrap();
                Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices))
            };
            let r = back_with(&from, &to, &Undoing::default(), other);
            assert_eq!(r, Err(Some(Why::Taken)), "{item}");
            assert_eq!(std::fs::read(dir.join("c").join(theirs)).ok().as_deref(), Some(&b"another program's, made up"[..]), "{item}: the other program's item taken away");
            assert!(to.exists(), "{item}: the item moved is gone");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// D15 (audit of 16/12): the copy back from another disk stopped (Cancel) after another
    /// program put a file into the folder it was making: that file went with the half copy. Only
    /// what the copy back made goes now (that folder has a hidden name since D16B). A FIFO in the item holds the copy at a known point (its
    /// reading waits for a writer), as a slow disk would. Made-up names and contents.
    #[cfg(unix)]
    #[test]
    fn d15_a_file_put_into_the_half_copy_stays() {
        let dir = folder("d15-half");
        std::fs::create_dir_all(dir.join("b/sub")).unwrap();
        let fifo = dir.join("b/sub/gate");
        let made = std::process::Command::new("mkfifo").arg(&fifo).status().unwrap();
        assert!(made.success());
        let other = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices));
        let u = Arc::new(Undoing::default());
        let (from, to, task_u) = (dir.join("c/sub"), dir.join("b/sub"), u.clone());
        let undo = std::thread::spawn(move || back_with(&from, &to, &task_u, other));
        // Open for writing: back once the copy back opened it for reading, its folder made.
        let mut gate = gate_of(&fifo);
        // D16: the copy under way is known, for the log of a close that does not wait for it.
        let hidden = crate::trash::back_name(&dir.join("c/sub"), 0);
        assert_eq!(u.half.lock().unwrap().as_deref(), Some(hidden.as_path()));
        std::fs::write(hidden.join("theirs.txt"), b"another program's, made up").unwrap();
        u.cancel.store(true, Ordering::Relaxed);
        gate.write_all(b"x").unwrap();
        drop(gate);
        assert_eq!(undo.join().unwrap(), Err(None));
        assert_eq!(*u.half.lock().unwrap(), None, "the half copy taken away, still said");
        assert_eq!(std::fs::read(hidden.join("theirs.txt")).ok().as_deref(), Some(&b"another program's, made up"[..]), "the other program's file taken away");
        assert!(!hidden.join("gate").exists() && !dir.join("c/sub").exists(), "the half copy left");
        assert!(dir.join("b/sub/gate").exists(), "the item moved is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The writing end of `fifo`, once something reads it: asked without waiting, or a copy that never reads it would
    /// hold the test for good.
    #[cfg(unix)]
    fn gate_of(fifo: &Path) -> std::fs::File {
        use std::os::unix::fs::OpenOptionsExt;
        let wait = crate::test_wait::Wait::new();
        loop {
            match std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(fifo) {
                Ok(gate) => return gate,
                Err(e) if e.raw_os_error() == Some(libc::ENXIO) => wait.check(|| "the copy back never read the FIFO".into()),
                Err(e) => panic!("{e}"),
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }

    /// A copy back from another disk held by a FIFO in `item` (of "b/", the place it was put),
    /// back to "c/": started on a thread, and back once it has written the first byte read from
    /// the FIFO (its folder and the file under way made). The writing end of the FIFO, the undo's
    /// state and its thread.
    #[cfg(unix)]
    type Held = (std::fs::File, Arc<Undoing>, std::thread::JoinHandle<Result<(), Option<Why>>>);

    #[cfg(unix)]
    fn held_copy(dir: &Path, item: &str, fifo: &Path, own: bool) -> Held {
        assert!(std::process::Command::new("mkfifo").args(["-m", "600"]).arg(fifo).status().unwrap().success());
        let other = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices));
        let u = Arc::new(Undoing { own, ..Default::default() });
        let (from, to, task_u) = (dir.join("c").join(item), dir.join("b").join(item), u.clone());
        let undo = std::thread::spawn(move || back_with(&from, &to, &task_u, other));
        let mut gate = gate_of(fifo);
        gate.write_all(b"x").unwrap();
        crate::test_wait::Wait::new().until("the copy back never wrote", || u.bytes.load(Ordering::Relaxed) > 0);
        (gate, u, undo)
    }

    /// D16B (audit of 16/12): a copy back from another disk was made at the item's place under its
    /// own name, growing there: a close that does not wait for the undo (D16) left at the place
    /// of origin a folder or a file with the right name and half of what it holds, which looked
    /// whole. It is made under a hidden name next to it now (never shown in the grid), and takes
    /// the item's name only once whole. A folder, and a file alone. Made-up names and contents.
    #[cfg(unix)]
    #[test]
    fn d16b_no_half_item_under_its_name() {
        let dir = folder("d16b-half");
        std::fs::create_dir_all(dir.join("b/sub")).unwrap();
        std::fs::write(dir.join("b/sub/a.bin"), b"moved, made up").unwrap();
        for (item, fifo) in [("sub", "sub/gate"), ("one", "one")] {
            let (from, fifo) = (dir.join("c").join(item), dir.join("b").join(fifo));
            let (gate, u, undo) = held_copy(&dir, item, &fifo, false);
            assert!(from.symlink_metadata().is_err(), "{item}: half made under its own name");
            let half = u.half.lock().unwrap().clone().expect("the copy under way said");
            assert!(half.symlink_metadata().is_ok(), "{item}: {half:?} not there");
            assert_eq!(half.parent(), from.parent(), "{item}: next to its place, on its disk");
            assert!(half.file_name().unwrap().to_string_lossy().starts_with('.'), "{item}: {half:?} not hidden");
            drop(gate);
            assert_eq!(undo.join().unwrap(), Ok(()), "{item}");
            assert!(half.symlink_metadata().is_err(), "{item}: the hidden name left");
            assert!(from.symlink_metadata().is_ok() && dir.join("b").join(item).symlink_metadata().is_err(), "{item}");
        }
        assert_eq!(std::fs::read(dir.join("c/sub/a.bin")).unwrap(), b"moved, made up");
        assert_eq!((std::fs::read(dir.join("c/sub/gate")).unwrap(), std::fs::read(dir.join("c/one")).unwrap()), (b"x".to_vec(), b"x".to_vec()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// E.52: a private folder back from a trash on another disk was open to others while it was copied, with the file
    /// under way, and a file came back without its attributes; E.51: one moved there too. Made-up names and contents.
    #[cfg(target_os = "linux")]
    #[test]
    fn back_from_another_disk_is_private_meanwhile_and_keeps_its_attributes() {
        use crate::replace::private_tests::linux::{attribute, mode, private};
        for from_the_trash in [true, false] {
            let dir = folder("e52-back");
            std::fs::create_dir_all(dir.join("b/sub")).unwrap();
            std::fs::set_permissions(dir.join("b/sub"), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
            let own = private(&dir.join("b/sub/a.bin"));
            let (gate, u, undo) = held_copy(&dir, "sub", &dir.join("b/sub/gate"), from_the_trash);
            let half = u.half.lock().unwrap().clone().unwrap();
            // The other file may have been copied first.
            crate::test_wait::Wait::new().until("the file under way never written", || half.join("gate").metadata().is_ok_and(|m| m.len() > 0));
            let meanwhile = [&half, &half.join("gate")].map(|p| format!("{:o}", mode(p)));
            drop(gate);
            assert_eq!(undo.join().unwrap(), Ok(()));
            let back = dir.join("c/sub/a.bin");
            let now = (mode(&back), attribute(&back));
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!((meanwhile, now), (["700".into(), "600".into()], own), "from the trash: {from_the_trash}");
        }
    }

    /// D16B: the item's place taken by another program while the copy back is made under its
    /// hidden name: the copy, whole, never takes it (an empty folder too, which a plain rename
    /// replaces on Linux). The place is said taken, the hidden copy goes, the item stays where it
    /// was put, whole. Made-up names and contents.
    #[cfg(unix)]
    #[test]
    fn d16b_a_place_taken_during_the_copy_is_left_alone() {
        let dir = folder("d16b-taken");
        std::fs::create_dir_all(dir.join("b/sub")).unwrap();
        for (item, fifo, folder) in [("sub", "sub/gate", true), ("one", "one", false)] {
            let (from, fifo) = (dir.join("c").join(item), dir.join("b").join(fifo));
            let (gate, u, undo) = held_copy(&dir, item, &fifo, false);
            let half = u.half.lock().unwrap().clone().unwrap();
            match folder {
                true => std::fs::create_dir(&from).unwrap(),
                false => std::fs::write(&from, b"another program's, made up").unwrap(),
            }
            drop(gate);
            assert_eq!(undo.join().unwrap(), Err(Some(Why::Taken)), "{item}");
            match folder {
                true => assert_eq!(std::fs::read_dir(&from).map(|d| d.count()).ok(), Some(0), "the other program's folder replaced"),
                false => assert_eq!(std::fs::read(&from).unwrap(), b"another program's, made up", "the other program's file replaced"),
            }
            assert!(half.symlink_metadata().is_err(), "{item}: the hidden copy left");
            assert!(fifo.symlink_metadata().is_ok(), "{item}: the item moved is gone");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// D16B: a hidden copy back left by a close that did not wait (or one of another window's
    /// undo under way) is never used nor touched: the copy back takes another hidden name.
    #[test]
    fn d16b_a_hidden_copy_left_is_not_touched() {
        let dir = folder("d16b-left");
        let other = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices));
        std::fs::write(dir.join("b/one.bin"), b"moved, made up").unwrap();
        std::fs::create_dir_all(dir.join("c")).unwrap();
        let left = |n: usize| crate::trash::back_name(&dir.join("c/one.bin"), n);
        std::fs::write(left(0), b"left halfway, made up").unwrap();
        assert_eq!(back_with(&dir.join("c/one.bin"), &dir.join("b/one.bin"), &Undoing::default(), other), Ok(()));
        assert_eq!(std::fs::read(dir.join("c/one.bin")).unwrap(), b"moved, made up");
        assert_eq!(std::fs::read(left(0)).unwrap(), b"left halfway, made up");
        assert!(left(1).symlink_metadata().is_err() && left(0) != left(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Undoing what a phone, a server or gvfs took part in: none (Undo off, its tip says why).
    #[test]
    fn only_on_this_computer() {
        let dir = folder("remote");
        let op = store(&dir);
        let did = [Did::Item { from: "a/x.jpg".into(), to: "b/x.jpg".into() }];
        let recorded = |from: &Store, to: &Store| record(from, to, &did, &Originals::default()).is_some();
        assert!(recorded(&op, &op));
        let ftp = Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        assert!(!recorded(&op, &ftp) && !recorded(&ftp, &op));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
