//! Undo of the last move or copy of files (#377): Ctrl+Z in the grid, or Edit > Undo. A paste
//! (Ctrl+V, or a drop) tells what it did item by item (`Did`, in `transfer::Progress::did`); at
//! its end `seal` makes of it the undo (`Last`): only between folders of this computer's disks,
//! with what each item is like then (`Stamp`). Undoing a move puts the items back where they came
//! from, under their own names; undoing a copy sends the copies to the trash. An item changed,
//! renamed or removed since then, or whose place is taken, stays as it is and is listed at the
//! end (`Report`). As GNOME Files: only the last operation, no confirmation, no redo.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use crate::source::{Deletion, Store, parent};
use crate::transfer::{Clip, Progress};

/// One thing a paste did, by the paths of its two places.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    /// An item that arrived whole at a name of its own: a file (also one that replaced another),
    /// or a folder made by the paste with all it holds.
    Item { from: String, to: String },
    /// A folder made inside a folder merged into one already there: what came into it is told
    /// file by file, and what was there before is never undone (#377).
    Dir { from: String, to: String },
}

/// A file or folder below an item, by its path from the item: a file with its size and time of
/// change, a folder (`None`) by its path alone.
type Mark = (PathBuf, Option<(u64, Option<SystemTime>)>);

/// What an item is like: each file and folder below it (itself for a file). Any difference at
/// Undo: it was changed since.
#[derive(Clone, Debug, PartialEq)]
pub struct Stamp(Vec<Mark>);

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
    /// `None`: a folder made by a merge (`Did::Dir`): removed only if left empty.
    pub stamp: Option<Stamp>,
}

/// The undo of a paste between folders of this computer.
#[derive(Clone)]
pub struct Record {
    pub cut: bool,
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
        let mut dirs: Vec<(String, String)> = Vec::new();
        for e in &self.entries {
            for d in [(self.to_base.clone(), parent(&e.to_path)), (self.from_base.clone(), parent(&e.from_path))] {
                if !dirs.contains(&d) {
                    dirs.push(d);
                }
            }
        }
        dirs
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
    Local(Record),
}

/// A path of `op` on this computer's disks: not a phone, a server, or a place through gvfs.
fn on_disk(op: &Store, path: &str) -> Option<PathBuf> {
    op.local_file(path).filter(|_| !op.gvfs(path))
}

/// The undo of what the paste of `clip` into `to` (its `base`: `to_base`) did (`p.did`), set in
/// `p.undo` once it ended; none when it did nothing. The stamps are taken now, off the async
/// threads: a folder may hold many files.
pub async fn seal(clip: &Clip, to: &Store, to_base: &str, p: &Progress) {
    let did = p.did.lock().unwrap().clone();
    if did.is_empty() {
        return;
    }
    let (from_op, to_op, to_base, from_base, cut) = (clip.op.clone(), to.clone(), to_base.to_string(), clip.base.clone(), clip.cut);
    let made = tokio::task::spawn_blocking(move || record(&from_op, &to_op, &did).map(|entries| Record { cut, to: to_op.clone(), to_base, from_base, entries }));
    let last = match made.await {
        Ok(Some(r)) => Last::Local(r),
        Ok(None) => Last::Remote,
        Err(_) => return,
    };
    let _ = p.undo.set(last);
}

/// The entries of `did`, stamped; `None` when one side is not on this computer's disks.
fn record(from: &Store, to: &Store, did: &[Did]) -> Option<Vec<Entry>> {
    did.iter()
        .map(|d| {
            let (f, t, whole) = match d {
                Did::Item { from, to } => (from, to, true),
                Did::Dir { from, to } => (from, to, false),
            };
            let (from_abs, to_abs) = (on_disk(from, f)?, on_disk(to, t)?);
            let stamp = if whole { Some(stamp(&to_abs).unwrap_or(Stamp(Vec::new()))) } else { None };
            Some(Entry { from: from_abs, to: to_abs, to_path: t.clone(), from_path: f.clone(), stamp })
        })
        .collect()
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
}

/// How an undo went: items done, those left as they were (the path shown and why), and, when
/// Cancel stopped it, what was not looked at yet (the undo stays for them).
#[derive(Debug, Default)]
pub struct Report {
    pub done: usize,
    pub left: Vec<(PathBuf, Why)>,
    pub rest: Vec<Entry>,
}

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
}

/// Undoes `rec`: each whole item first, then the folders a merge made, deepest first. `how`:
/// how a copy goes (`None`: as Delete sends a file of that place to the trash; the tests give
/// another, never the real trash).
pub async fn undo(rec: Record, how: Option<Deletion>, u: Arc<Undoing>) -> Report {
    let mut report = Report::default();
    let (whole, mut dirs): (Vec<Entry>, Vec<Entry>) = rec.entries.into_iter().partition(|e| e.stamp.is_some());
    let mut items = whole.into_iter();
    while let Some(e) = items.next() {
        if u.cancel.load(Ordering::Relaxed) {
            report.rest = std::iter::once(e).chain(items).chain(dirs).collect();
            return report;
        }
        *u.current.lock().unwrap() = e.to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let r = if rec.cut { put_back(&e, &u).await } else { trash_copy(&rec.to, &e, how).await };
        match r {
            Ok(()) => report.done += 1,
            Err(Some(why)) => report.left.push((if why == Why::Taken { e.from.clone() } else { e.to.clone() }, why)),
            // Cancel in the middle of a file copied back: the item stays where it was put.
            Err(None) => {
                report.rest = std::iter::once(e).chain(items).chain(dirs).collect();
                return report;
            }
        }
        u.items.fetch_add(1, Ordering::Relaxed);
    }
    dirs.sort_by_key(|e| std::cmp::Reverse(e.to.components().count()));
    for e in dirs {
        if rec.cut {
            let _ = std::fs::create_dir_all(&e.from);
        }
        // Only if nothing else came into it: then it goes, as it was not there before.
        let _ = std::fs::remove_dir(&e.to);
    }
    report
}

/// The item as stamped: still there, not changed.
fn unchanged(e: &Entry) -> bool {
    e.stamp.is_some() && stamp(&e.to) == e.stamp
}

/// A copy to the trash (`how`, or as Delete does there).
async fn trash_copy(to: &Store, e: &Entry, how: Option<Deletion>) -> Result<(), Option<Why>> {
    if !unchanged(e) {
        return Err(Some(Why::Changed));
    }
    let how = how.unwrap_or_else(|| to.deletion(&e.to_path, false, crate::settings::RemoteDelete::default()));
    to.delete(&e.to_path, how).await.map_err(|(id, detail)| Some(Why::Failed(if detail.is_empty() { id.to_string() } else { detail })))
}

/// A moved item back to its place, under its own name, never over another item: a rename, or on
/// another disk a copy and then the removal of the item moved. `Err(None)`: Cancel during that copy.
async fn put_back(e: &Entry, u: &Arc<Undoing>) -> Result<(), Option<Why>> {
    if !unchanged(e) {
        return Err(Some(Why::Changed));
    }
    let (from, to, u) = (e.from.clone(), e.to.clone(), u.clone());
    tokio::task::spawn_blocking(move || back(&from, &to, &u)).await.unwrap_or_else(|e| Err(Some(Why::Failed(e.to_string()))))
}

fn back(from: &Path, to: &Path, u: &Undoing) -> Result<(), Option<Why>> {
    back_with(from, to, u, |a, b| std::fs::rename(a, b))
}

/// `back`, with `rename` (the tests give one that finds another disk).
fn back_with(from: &Path, to: &Path, u: &Undoing, rename: impl Fn(&Path, &Path) -> std::io::Result<()>) -> Result<(), Option<Why>> {
    let failed = |e: std::io::Error| Some(Why::Failed(e.to_string()));
    if from.symlink_metadata().is_ok() {
        return Err(Some(Why::Taken));
    }
    if let Some(dir) = from.parent() {
        std::fs::create_dir_all(dir).map_err(failed)?;
    }
    match rename(to, from) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() != std::io::ErrorKind::CrossesDevices => return Err(failed(e)),
        Err(_) => {}
    }
    // Another disk: copied back whole, then removed; stopped or failed, the copy goes and the
    // item stays where it was put.
    u.size.fetch_add(stamp(to).map_or(0, |s| s.0.iter().filter_map(|(_, f)| f.map(|f| f.0)).sum()), Ordering::Relaxed);
    match copy_all(to, from, u) {
        Ok(true) => {}
        stopped => {
            let _ = if from.is_dir() { std::fs::remove_dir_all(from) } else { std::fs::remove_file(from) };
            return match stopped {
                Ok(_) => Err(None),
                Err(e) => Err(failed(e)),
            };
        }
    }
    if to.is_dir() { std::fs::remove_dir_all(to) } else { std::fs::remove_file(to) }.map_err(failed)
}

/// `from` copied to `to` (which is free), folders with all they hold, counting the bytes in `u`;
/// `Ok(false)`: Cancel. Links are copied as links.
fn copy_all(from: &Path, to: &Path, u: &Undoing) -> std::io::Result<bool> {
    let meta = from.symlink_metadata()?;
    if meta.is_symlink() {
        return link(&std::fs::read_link(from)?, to).map(|()| true);
    }
    if !meta.is_dir() {
        return copy_file(from, to, u);
    }
    std::fs::create_dir(to)?;
    for item in std::fs::read_dir(from)? {
        let item = item?;
        if !copy_all(&item.path(), &to.join(item.file_name()), u)? {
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

fn copy_file(from: &Path, to: &Path, u: &Undoing) -> std::io::Result<bool> {
    let mut src = std::fs::File::open(from)?;
    let mut dst = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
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
        u.bytes.fetch_add(n as u64, Ordering::Relaxed);
    }
    dst.sync_all()?;
    if let Ok(t) = from.metadata().and_then(|m| m.modified()) {
        let _ = dst.set_modified(t);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn store(dir: &Path) -> Store {
        Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap())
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
        let clip = Clip { op: op.clone(), base: "/".into(), paths: paths.iter().map(|s| s.to_string()).collect(), cut, text: String::new() };
        let p = Progress::default();
        rt.block_on(async {
            let (_, r) = crate::transfer::run(&clip, op, "/", "b/", &choices, &p).await;
            r.unwrap();
            seal(&clip, op, "/", &p).await;
        });
        p.undo.get().cloned().unwrap_or_default()
    }

    fn run(rt: &tokio::runtime::Runtime, last: Last) -> Report {
        let Last::Local(rec) = last else { panic!("no undo of a local paste") };
        rt.block_on(undo(rec, Some(Deletion::Permanent), Arc::new(Undoing::default())))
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
        assert!(copy_all(&dir.join("b/sub2"), &dir.join("a/sub2"), &u).unwrap());
        assert_eq!(std::fs::read(dir.join("a/sub2/in/z.bin")).unwrap(), vec![3u8; 3 << 20]);
        assert_eq!(u.bytes.load(Ordering::Relaxed), 3 << 20);
        u.cancel.store(true, Ordering::Relaxed);
        assert!(!copy_all(&dir.join("b/sub2"), &dir.join("a/sub3"), &u).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `back` where a rename cannot go (another disk): copied, then the item moved goes; an error
    /// in the copy or Cancel leaves the item where it was put, whole, and nothing at its place.
    #[test]
    fn put_back_from_another_disk() {
        let dir = folder("back");
        let other = |_: &Path, _: &Path| Err(std::io::Error::from(std::io::ErrorKind::CrossesDevices));
        std::fs::create_dir_all(dir.join("b/sub")).unwrap();
        std::fs::write(dir.join("b/sub/z.bin"), vec![5u8; 2 << 20]).unwrap();
        // Cancel: nothing at its place, the item whole where it was put.
        let u = Undoing::default();
        u.cancel.store(true, Ordering::Relaxed);
        assert_eq!(back_with(&dir.join("c/sub"), &dir.join("b/sub"), &u, other), Err(None));
        assert!(!dir.join("c/sub").exists() && std::fs::read(dir.join("b/sub/z.bin")).unwrap().len() == 2 << 20);
        // An error in the copy: the same, said. Only where a file without permissions cannot be
        // read: root reads it all the same (the CI runs the tests as root in a container, and the
        // item went back whole there, so the file was not where the test looked for it).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.join("b/sub/z.bin"), std::fs::Permissions::from_mode(0o000)).unwrap();
            if std::fs::File::open(dir.join("b/sub/z.bin")).is_err() {
                let r = back_with(&dir.join("c/sub"), &dir.join("b/sub"), &Undoing::default(), other);
                assert!(matches!(r, Err(Some(Why::Failed(_)))), "{r:?}");
                assert!(!dir.join("c/sub").exists() && dir.join("b/sub/z.bin").exists());
            }
            std::fs::set_permissions(dir.join("b/sub/z.bin"), std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        // Done: at its place whole, gone from where it was put.
        let u = Undoing::default();
        assert_eq!(back_with(&dir.join("c/sub"), &dir.join("b/sub"), &u, other), Ok(()));
        assert_eq!(std::fs::read(dir.join("c/sub/z.bin")).unwrap(), vec![5u8; 2 << 20]);
        assert!(!dir.join("b/sub").exists());
        assert_eq!((u.bytes.load(Ordering::Relaxed), u.size.load(Ordering::Relaxed)), (2 << 20, 2 << 20));
        // Its place taken meanwhile: left, said.
        std::fs::create_dir_all(dir.join("b/sub")).unwrap();
        assert_eq!(back_with(&dir.join("c/sub"), &dir.join("b/sub"), &Undoing::default(), other), Err(Some(Why::Taken)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Undoing what a phone, a server or gvfs took part in: none (Undo off, its tip says why).
    #[test]
    fn only_on_this_computer() {
        let dir = folder("remote");
        let op = store(&dir);
        let did = [Did::Item { from: "a/x.jpg".into(), to: "b/x.jpg".into() }];
        assert!(record(&op, &op, &did).is_some());
        let ftp = Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        assert!(record(&op, &ftp, &did).is_none() && record(&ftp, &op, &did).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
