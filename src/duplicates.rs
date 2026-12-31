//! Duplicates: images with exactly the same bytes in a folder (and its subfolders if asked), on any
//! source. Only images of the same size are read: first their first 64 KB, then, where those
//! match, the SHA-256 of their whole content, a piece at a time.
//! The page that shows them is `dup_page`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::ftp::FileTold;
use crate::source::{Error, File, Store};

/// How far a search has got, read by the window while it runs; `result` when it ends.
#[derive(Default)]
pub struct Progress {
    /// Images found so far.
    pub found: AtomicU64,
    /// Images done: those with a size of their own count at once, the others once read.
    pub examined: AtomicU64,
    pub read: AtomicU64,
    /// The subfolders not searched: not told from links to folders (FTP, `collect`).
    pub left_out: Mutex<Vec<String>>,
    /// The files not given as copies: they may be links to one of their group (FTP, `FileLinks`).
    pub untold: Mutex<Vec<String>>,
    pub cancel: AtomicBool,
    pub result: Mutex<Option<Result<Vec<Group>, Error>>>,
}

/// Order of the copies inside every group, and so which one is "the first".
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Order {
    /// Oldest first, to the minute as shown; with the same date (or none) the shorter path first.
    /// Copies made together differ by a few seconds: by the second the copy "(2)" made a moment
    /// earlier stayed instead of the original (seen on Windows).
    #[default]
    Date,
    /// Shorter file name first ("photo.jpg" before "photo copy.jpg", "photo (2).jpg"): copies
    /// usually get something added to the name. Then as `Date`.
    Name,
    Path,
}

/// Which copy to keep in every group, the others marked for deletion.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Keep {
    First,
    Last,
    /// Nothing marked.
    All,
}

/// Identical images, and which of them to delete.
#[derive(Clone)]
pub struct Group {
    pub files: Vec<File>,
    pub delete: Vec<bool>,
}

impl Group {
    fn new(files: Vec<File>) -> Self {
        let mut g = Group { delete: vec![false; files.len()], files };
        g.sort(Order::default());
        g.keep(Keep::First);
        g
    }

    /// Sorts the copies, each keeping its mark.
    pub fn sort(&mut self, by: Order) {
        let mut both: Vec<(File, bool)> = self.files.drain(..).zip(self.delete.drain(..)).collect();
        match by {
            Order::Date => both.sort_by_key(|(f, _)| date_key(f)),
            Order::Name => both.sort_by_key(|(f, _)| (crate::source::name(&f.path).chars().count(), date_key(f))),
            Order::Path => both.sort_by(|a, b| crate::source::natural(&a.0.path, &b.0.path)),
        }
        (self.files, self.delete) = both.into_iter().unzip();
    }

    pub fn keep(&mut self, which: Keep) {
        let last = self.files.len() - 1;
        for (i, d) in self.delete.iter_mut().enumerate() {
            *d = match which {
                Keep::First => i != 0,
                Keep::Last => i != last,
                Keep::All => false,
            };
        }
    }

    /// The copies marked for deletion.
    pub fn marked(&self) -> impl Iterator<Item = &File> {
        self.files.iter().zip(&self.delete).filter(|(_, d)| **d).map(|(f, _)| f)
    }

    /// Can copy `i` change its mark? Not when it is the only one left: one copy always stays.
    pub fn can_toggle(&self, i: usize) -> bool {
        self.delete[i] || self.delete.iter().filter(|d| !**d).count() > 1
    }

    pub fn toggle(&mut self, i: usize) {
        if self.can_toggle(i) {
            self.delete[i] = !self.delete[i];
        }
    }

    /// A copy deleted: gone from the group. `false` when the group has no duplicates left.
    pub fn remove(&mut self, path: &str) -> bool {
        if let Some(i) = self.files.iter().position(|f| f.path == path) {
            self.files.remove(i);
            self.delete.remove(i);
        }
        // The copy left on its own is not a duplicate any more; and one must always stay unmarked.
        if self.delete.iter().all(|d| *d) && let Some(d) = self.delete.first_mut() {
            *d = false;
        }
        self.files.len() > 1
    }
}

/// Oldest first (no date last), then the shorter path, then the path.
fn date_key(f: &File) -> (i64, usize, String) {
    let minute = crate::human::parse_modified(&f.modified).map_or(i64::MAX, |t| t.as_second().div_euclid(60));
    (minute, f.path.chars().count(), f.path.clone())
}

/// Bytes compared first: files of the same size that differ in these are not read further.
const HEAD: u64 = 64 << 10;

/// The images of `dir` (and of its subfolders with `sub`) grouped by identical content, the
/// groups in path order of their first image. Unreadable subfolders and images are left out.
pub async fn find(op: &Store, dir: &str, sub: bool, p: &Progress) -> Result<Vec<Group>, Error> {
    let files = collect(op, dir, sub, p).await?;
    let mut by_size: HashMap<u64, Vec<File>> = HashMap::new();
    for f in files {
        by_size.entry(f.size).or_default().push(f);
    }
    let mut groups = Vec::new();
    // The files without an identity, and what tells them from links on FTP.
    let mut unknown = HashSet::new();
    let mut links = if let Store::Ftp(server) = op { Some(FileLinks { server, told: HashMap::new() }) } else { None };
    for same in by_size.into_values() {
        let same = if same.len() < 2 { same } else { distinct(op, same, &mut unknown, p).await };
        for group in identical(op, same, p).await? {
            groups.extend(match &mut links {
                Some(links) => links.without(group, &unknown, p).await?,
                None => Some(group),
            });
        }
    }
    groups.sort_by(|a, b| crate::source::natural(&a.files[0].path, &b.files[0].path));
    Ok(groups)
}

/// Files of the same size grouped by content: first by their first `HEAD` bytes (all of a small
/// file), then, where those match, by the SHA-256 of the whole file read a piece at a time.
async fn identical(op: &Store, same: Vec<File>, p: &Progress) -> Result<Vec<Group>, Error> {
    if same.len() < 2 {
        p.examined.fetch_add(same.len() as u64, Ordering::Relaxed);
        return Ok(Vec::new());
    }
    // ponytail: one file at a time; in parallel (local disks only, phones serve one) if it is too slow
    let mut by_head: HashMap<Vec<u8>, Vec<File>> = HashMap::new();
    for f in same {
        cancelled(p)?;
        match head_hash(op, &f, p).await {
            Ok(hash) => by_head.entry(hash).or_default().push(f),
            Err(e) => {
                log!("duplicates: {:?} not read: {e:?}", f.path);
                p.examined.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    let mut groups = Vec::new();
    for files in by_head.into_values() {
        // Alone with its first bytes, or those were the whole file: nothing more to read.
        if files.len() < 2 || files[0].size <= HEAD {
            p.examined.fetch_add(files.len() as u64, Ordering::Relaxed);
            groups.extend((files.len() > 1).then(|| Group::new(files)));
            continue;
        }
        let mut by_hash: HashMap<Vec<u8>, Vec<File>> = HashMap::new();
        for f in files {
            cancelled(p)?;
            match whole_hash(op, &f, p).await {
                Ok(hash) => by_hash.entry(hash).or_default().push(f),
                Err(e) if e.0 == "error-cancelled" => return Err(e),
                Err(e) => log!("duplicates: {:?} not read: {e:?}", f.path),
            }
            p.examined.fetch_add(1, Ordering::Relaxed);
        }
        groups.extend(by_hash.into_values().filter(|g| g.len() > 1).map(Group::new));
    }
    Ok(groups)
}

/// Which of `files`, given by a search, are not there any more as it found them (size and date), by their
/// folders read again: another program changed them since (audit 30/12 N58.1). A folder gone is an answer,
/// one that cannot be read an error.
pub async fn changed(op: &Store, files: &[File]) -> Result<HashSet<String>, Error> {
    let mut by_folder: HashMap<String, Vec<&File>> = HashMap::new();
    for f in files {
        by_folder.entry(crate::source::parent(&f.path)).or_default().push(f);
    }
    let mut changed = HashSet::new();
    for (dir, files) in by_folder {
        let now = match op.list(&dir).await {
            Ok(l) => l.files,
            Err(e) if e.0 == crate::source::NOT_FOUND => Vec::new(),
            Err(e) => return Err(e),
        };
        let now: HashMap<_, _> = now.iter().map(|f| (f.path.as_str(), (f.size, f.modified.as_str()))).collect();
        changed.extend(files.iter().filter(|f| now.get(f.path.as_str()) != Some(&(f.size, f.modified.as_str()))).map(|f| f.path.clone()));
    }
    Ok(changed)
}

fn cancelled(p: &Progress) -> Result<(), Error> {
    if p.cancel.load(Ordering::Relaxed) { Err(("error-cancelled", String::new())) } else { Ok(()) }
}

/// SHA-256 of the first `HEAD` bytes of a file.
async fn head_hash(op: &Store, f: &File, p: &Progress) -> Result<Vec<u8>, Error> {
    let len = f.size.min(HEAD);
    let bytes = if len == 0 { Vec::new() } else { op.read_range(&f.path, 0, len).await? };
    if bytes.len() as u64 != len {
        log!("duplicates: {} bytes read of {len} from {:?}", bytes.len(), f.path);
        return Err((crate::fault::FILE_SHRANK, format!("{}\u{1}", crate::source::name(&f.path))));
    }
    p.read.fetch_add(len, Ordering::Relaxed);
    Ok(ring::digest::digest(&ring::digest::SHA256, &bytes).as_ref().to_vec())
}

/// SHA-256 of a whole file, streamed by `send_chunks` (a few chunks in memory at a time, the
/// bytes added to `read`, stopped by `cancel`) to a thread outside the runtime that hashes them.
async fn whole_hash(op: &Store, f: &File, p: &Progress) -> Result<Vec<u8>, Error> {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<std::io::Result<bytes::Bytes>>(4);
    let hashing = tokio::task::spawn_blocking(move || {
        let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
        while let Some(chunk) = rx.blocking_recv() {
            hash.update(&chunk.ok()?);
        }
        Some(hash.finish().as_ref().to_vec())
    });
    let sent = op.send_chunks(&f.path, f.size, tx, &p.read, &p.cancel).await;
    let hash = hashing.await.map_err(|e| ("error-detail", e.to_string()))?;
    sent?;
    hash.ok_or_else(|| (crate::fault::FILE_SHRANK, format!("{}\u{1}", crate::source::name(&f.path))))
}

/// Every image of `dir`, and below it with `sub` (trash folders and hidden folders stay out,
/// as in the listings). Only an error on `dir` itself stops the search.
/// A folder reached again through a link (to a folder above or beside) is searched once; where
/// links cannot be resolved (FTP), the search goes no deeper than `source::MAX_DEPTH` (issue #87).
/// On FTP a subfolder without an identity (no `unique`) is searched only once told from a link as
/// a deletion tells it (`ftp::Teller`): through a link the same file came twice, and deleting the
/// "copy" deleted the only one (FTPDUP, 23/12). One not told is left out (`Progress::left_out`).
async fn collect(op: &Store, dir: &str, sub: bool, p: &Progress) -> Result<Vec<File>, Error> {
    let (mut dirs, mut files, mut seen) = (vec![dir.to_string()], Vec::new(), HashSet::new());
    let mut teller = if let Store::Ftp(server) = op { Some(server.teller()) } else { None };
    while let Some(d) = dirs.pop() {
        if p.cancel.load(Ordering::Relaxed) {
            return Err(("error-cancelled", String::new()));
        }
        let real = op.identity(&d).await;
        let known = real.is_some();
        if real.is_some_and(|real| !seen.insert(real)) {
            continue;
        }
        if d[dir.len()..].matches('/').count() > crate::source::MAX_DEPTH {
            log!("duplicates: {d:?} too deep, not searched");
            continue;
        }
        if !known
            && d != dir
            && let Some(teller) = &mut teller
        {
            match teller.is_link(&d).await {
                Ok(false) => {}
                Ok(true) => continue,
                Err(e) => {
                    log!("duplicates: {d:?} not searched: {e:?}");
                    p.left_out.lock().unwrap().push(d);
                    continue;
                }
            }
        }
        let listing = match op.list(&d).await {
            Ok(l) => l,
            Err(e) if d == dir => return Err(e),
            Err(e) => {
                log!("duplicates: {d:?} not listed: {e:?}");
                continue;
            }
        };
        // A link to a file that a listing showed on FTP is no copy of it (FTPDUP).
        let found = listing.files.into_iter().filter(|f| !op.is_known_link(&f.path));
        let before = files.len();
        files.extend(found);
        p.found.fetch_add((files.len() - before) as u64, Ordering::Relaxed);
        if sub {
            // Popped in listing order, so a real folder usually comes before a link to it.
            // Not the links a listing showed on FTP, where they lead is not known (16/12, FTL).
            dirs.extend(listing.dirs.into_iter().filter(|d| !op.is_known_link(d)).rev());
        }
    }
    Ok(files)
}

/// The same file reached by two paths (a link to it, or to a folder of it) is one file, not two
/// copies: deleting the "copy" would delete it. The path that goes through no link stays, or else
/// the first found; the others count as examined. So two names of one file (hard links, audit 30/12
/// N50.5): the first stays; and one file seen where its disk is mounted twice, or where a folder of it is shown again
/// (`OnDisk`, R03.1). The paths of those not told go in `unknown`.
async fn distinct(op: &Store, files: Vec<File>, unknown: &mut HashSet<String>, p: &Progress) -> Vec<File> {
    let (mut seen, mut names, mut places, mut out) = (HashMap::new(), HashMap::new(), HashMap::new(), Vec::new());
    let mounts = OnDisk::now();
    for f in files {
        let Some(real) = op.identity(&f.path).await else {
            unknown.insert(f.path.clone());
            out.push(f);
            continue;
        };
        if let Some(&i) = seen.get(&real) {
            p.examined.fetch_add(1, Ordering::Relaxed);
            if f.path == real {
                out[i] = f;
            }
        } else if let Some(file) = more_names(op, &f.path).await
            && *names.entry(file).or_insert(out.len()) != out.len()
        {
            p.examined.fetch_add(1, Ordering::Relaxed);
        } else if let Some(place) = op.local_file(&real).and_then(|f| mounts.place(&f))
            && *places.entry(place).or_insert(out.len()) != out.len()
        {
            p.examined.fetch_add(1, Ordering::Relaxed);
        } else {
            seen.insert(real, out.len());
            out.push(f);
        }
    }
    out
}

/// The mounts of this computer: the place of each, its disk and the folder of the disk it shows. None but on Linux.
struct OnDisk(Vec<(PathBuf, String, PathBuf)>);

impl OnDisk {
    fn now() -> OnDisk {
        // "36 35 8:17 /folder /media/made\040up rw,…": the disk, the folder of it, the place.
        let mount = |line: &str| {
            let mut fields = line.split(' ').skip(2);
            let (disk, shown, place) = (fields.next()?, fields.next()?, fields.next()?);
            Some((unescape(place), disk.to_string(), unescape(shown)))
        };
        OnDisk(crate::mounts::info().lines().filter_map(mount).collect())
    }

    /// The disk the real path `file` is on and its path there: the same wherever the disk is mounted. Not the number of the
    /// file, which FAT and exFAT make up when they read it, and another time may be another. Of two mounts at one place the
    /// last, which covers the other.
    fn place(&self, file: &Path) -> Option<(&str, PathBuf)> {
        let (at, disk, shown) = self.0.iter().filter(|(at, ..)| file.starts_with(at)).max_by_key(|(at, ..)| at.components().count())?;
        Some((disk, shown.join(file.strip_prefix(at).ok()?)))
    }
}

fn unescape(path: &str) -> PathBuf {
    crate::devices::unescape_mount(path).into()
}

/// What tells the file `path` of this computer from any other, when it has more than one name.
#[cfg(unix)]
async fn more_names(op: &Store, path: &str) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let file = op.local_file(path)?;
    let meta = tokio::task::spawn_blocking(move || file.metadata()).await.ok()?.ok()?;
    (meta.nlink() > 1).then(|| (meta.dev(), meta.ino()))
}

// ponytail: on Windows the names of a file are not told (NTFS has them): GetFileInformationByHandle, if it matters
#[cfg(not(unix))]
async fn more_names(_: &Store, _: &str) -> Option<(u64, u64)> {
    None
}

/// Tells the files of a group from links to files on FTP, where they have no identity (FTPFC,
/// 23/12): the Apache FtpServer shows a link to a file as the file, with its size and its date,
/// and with the file deleted as a "copy" of it only a link to nothing was left. Asked only for the
/// folders of the files of a group, each once a search.
struct FileLinks<'a> {
    server: &'a crate::ftp::Server,
    /// What LIST told of the files of each folder.
    told: HashMap<String, HashMap<String, FileTold>>,
}

impl FileLinks<'_> {
    /// `group` without its links, and without the files that may be links to one that stays
    /// (`Progress::untold`); `None`: no copies left. A link shown as the file it leads to has its
    /// date: of the files not told, one stays for each date, and none with the date of a file told.
    /// One without a date never stays.
    async fn without(&mut self, mut group: Group, unknown: &HashSet<String>, p: &Progress) -> Result<Option<Group>, Error> {
        let (mut keep, mut unsure) = (HashSet::new(), Vec::new());
        // The dates of the files that stay; `blind`: one of them has none.
        let (mut dates, mut blind) = (HashSet::new(), false);
        for f in &group.files {
            cancelled(p)?;
            let (dir, name) = (crate::source::parent(&f.path), crate::source::name(&f.path));
            if !self.told.contains_key(&dir) && group.files.iter().any(|f| unknown.contains(&f.path)) {
                let told = self.server.files_told(&dir).await.unwrap_or_else(|e| {
                    log!("duplicates: the links to files of {dir:?} not told: {e:?}");
                    HashMap::new()
                });
                self.told.insert(dir.clone(), told);
            }
            let told = self.told.get(&dir).and_then(|t| t.get(name)).copied().unwrap_or_default();
            if !unknown.contains(&f.path) || told.file {
                keep.insert(f.path.clone());
                dates.extend(told.modified);
                blind |= told.modified.is_none();
            } else if !told.link {
                unsure.push((f.path.clone(), told.modified));
            }
        }
        for (path, date) in unsure {
            if !blind && date.is_some_and(|d| dates.insert(d)) {
                keep.insert(path);
            } else {
                log!("duplicates: {path:?} may be a link to another file of its group: not given");
                p.untold.lock().unwrap().push(path);
            }
        }
        group.files.retain(|f| keep.contains(&f.path));
        Ok((group.files.len() > 1).then(|| Group::new(group.files)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, modified: &str) -> File {
        File { path: path.into(), size: 1, modified: modified.into() }
    }

    #[test]
    fn group_marks() {
        let mut g = Group::new(vec![file("b/new.jpg", "2026-02-01T00:00:00Z"), file("a/longer/old.jpg", "2026-01-01T00:00:00Z"), file("old.jpg", "2026-01-01T00:00:00Z")]);
        // Oldest first, the shorter path first at the same date; all but the first marked.
        let paths: Vec<_> = g.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["old.jpg", "a/longer/old.jpg", "b/new.jpg"]);
        assert_eq!(g.delete, [false, true, true]);
        // The only copy kept cannot be marked.
        assert!(!g.can_toggle(0));
        g.toggle(0);
        assert_eq!(g.delete, [false, true, true]);
        g.toggle(1);
        assert!(g.can_toggle(0));
        g.sort(Order::Name);
        assert_eq!(g.files[0].path, "old.jpg");
        assert_eq!(g.files[1].path, "a/longer/old.jpg");
        g.sort(Order::Path);
        assert_eq!(g.files[0].path, "a/longer/old.jpg");
        assert_eq!(g.delete, [false, true, false]);
        g.keep(Keep::Last);
        assert_eq!(g.delete, [true, true, false]);
        // Copied together: "(2)" a few seconds older, the original still stays.
        let together = Group::new(vec![file("p (2).jpg", "2026-01-01T10:00:01Z"), file("p.jpg", "2026-01-01T10:00:03Z")]);
        assert_eq!(together.files[0].path, "p.jpg");
        g.keep(Keep::All);
        assert_eq!(g.delete, [false, false, false]);
        // Deleting the copy kept leaves an unmarked one; one copy alone is no group.
        g.keep(Keep::First);
        assert!(g.remove("a/longer/old.jpg"));
        assert_eq!(g.delete, [false, true]);
        assert!(!g.remove("b/new.jpg"));
    }

    #[test]
    fn find_identical() {
        let dir = std::env::temp_dir().join(format!("eyecansee-dup-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let write = |name: &str, data: &[u8]| std::fs::write(dir.join(name), data).unwrap();
        write("a.jpg", b"same");
        write("b.png", b"same");
        write("c.jpg", b"diff"); // same size, other bytes
        write("d.jpg", b"other size");
        write("sub/e.jpg", b"same");
        write("notes.txt", b"same"); // not an image
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _guard = rt.enter();
        let s = crate::source::open(&dir.to_string_lossy()).unwrap();
        let groups = |sub| {
            let p = Progress::default();
            let g = rt.block_on(find(&s.op, &s.dir, sub, &p)).unwrap();
            let names: Vec<Vec<&str>> = g.iter().map(|g| g.files.iter().map(|f| crate::source::name(&f.path)).collect()).collect();
            (names.iter().map(|n| n.join(" ")).collect::<Vec<_>>(), p.found.into_inner(), p.examined.into_inner())
        };
        assert_eq!(groups(false), (vec!["a.jpg b.png".to_string()], 4, 4));
        let (g, found, _) = groups(true);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].split(' ').count(), 3);
        assert_eq!(found, 5);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Files of the same size, two equal and two that differ only at the end or only at the start:
    /// the equal ones found, and no file held whole in memory (a video of 8 GB wanted 8 GB); the
    /// one that differs at the start is read no further than its first bytes (audit 1.12).
    #[test]
    fn find_in_pieces() {
        const SIZE: usize = 6 << 20;
        let dir = std::env::temp_dir().join(format!("eyecansee-dup-pieces-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data: Vec<u8> = (0..SIZE).map(|i| (i % 251) as u8).collect();
        let write = |name: &str, change: Option<usize>| {
            let mut d = data.clone();
            if let Some(at) = change {
                d[at] ^= 1;
            }
            std::fs::write(dir.join(name), d).unwrap();
        };
        write("a.jpg", None);
        write("b.jpg", None);
        write("end.jpg", Some(SIZE - 1));
        write("start.jpg", Some(0));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let s = rt.block_on(async { crate::source::open(&dir.to_string_lossy()) }).unwrap();
        let p = Progress::default();
        crate::source::LARGEST_READ.with(|n| n.set(0));
        let groups = rt.block_on(find(&s.op, &s.dir, false, &p));
        let largest = crate::source::LARGEST_READ.with(std::cell::Cell::get);
        std::fs::remove_dir_all(&dir).unwrap();
        let names: Vec<Vec<&str>> = groups.as_ref().unwrap().iter().map(|g| g.files.iter().map(|f| crate::source::name(&f.path)).collect()).collect();
        assert_eq!(names, [["a.jpg", "b.jpg"]]);
        assert!(largest > 0 && largest <= 2 << 20, "the largest piece held: {largest} bytes");
        assert_eq!(p.read.into_inner(), 4 * (64 << 10) + 3 * SIZE as u64, "the first 64 KB of all four, then three whole");
        assert_eq!(p.examined.into_inner(), 4);
    }

    /// Links to a folder beside, to a folder above and to a file: the same file reached by several
    /// paths is never a copy of itself (deleting the "copy" would delete it), and the search ends
    /// (issue #87). Only a real copy makes a group.
    #[cfg(unix)]
    #[test]
    fn links_not_copies() {
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!("eyecansee-dup-links-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("A")).unwrap();
        std::fs::write(dir.join("A/x.jpg"), b"same").unwrap();
        std::fs::write(dir.join("c.jpg"), b"same").unwrap(); // the only real copy
        symlink("A", dir.join("B")).unwrap();
        symlink("..", dir.join("A/up")).unwrap();
        symlink("A/x.jpg", dir.join("l.jpg")).unwrap();
        let path = dir.to_string_lossy().into_owned();
        // On a separate thread, so a search that does not end fails instead of hanging.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            let _guard = rt.enter();
            let s = crate::source::open(&path).unwrap();
            let groups = rt.block_on(find(&s.op, &s.dir, true, &Progress::default())).unwrap();
            let below = |f: File| f.path.strip_prefix(&s.dir).unwrap_or(&f.path).to_string();
            let _ = tx.send(groups.into_iter().map(|g| g.files.into_iter().map(below).collect::<Vec<_>>()).collect::<Vec<_>>());
        });
        let groups = rx.recv_timeout(crate::test_wait::limit(60));
        std::fs::remove_dir_all(&dir).unwrap();
        let groups = groups.expect("the search ends");
        // x.jpg reached as A/x.jpg, B/x.jpg, l.jpg, A/up/A/x.jpg… is one file, shown by the path
        // that goes through no link (deleting it frees the space); c.jpg is the only copy.
        assert_eq!(groups, [["c.jpg", "A/x.jpg"]]);
    }

    /// Audit 30/12 N50.5: two names of one file (hard links) are no copies: deleting one frees nothing. A
    /// real copy beside them still is.
    #[cfg(unix)]
    #[test]
    fn two_names_of_a_file_are_not_copies() {
        let dir = std::env::temp_dir().join(format!("eyecansee-dup-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.png"), b"made up").unwrap();
        std::fs::hard_link(dir.join("a.png"), dir.join("b.png")).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let groups = || {
            let p = Progress::default();
            let groups = rt.block_on(find(&op, "", true, &p)).unwrap();
            assert_eq!(p.found.into_inner(), p.examined.into_inner(), "the bar does not come to its end");
            groups.into_iter().map(|g| g.files.into_iter().map(|f| f.path).collect::<Vec<_>>()).collect::<Vec<_>>()
        };
        let one = groups();
        std::fs::write(dir.join("c.png"), b"made up").unwrap();
        let copy = groups();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((one, copy), (vec![], vec![vec!["a.png".to_string(), "c.png".to_string()]]));
    }

    /// R03.1: a disk mounted at two places, or a folder of it shown in another, gives each of its files twice: one file, not a
    /// copy to delete. Told by the mounts, not by the numbers of the files, which FAT makes up anew. The mounts are made up: here
    /// "a" and "b" are two folders with the same file in each, as the two places of one disk would show them.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_disk_mounted_twice_has_no_copies_of_itself() {
        let dir = std::env::temp_dir().join(format!("eyecansee dup-mounts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["a/in", "b/in"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
            std::fs::write(dir.join(sub).join("x.png"), b"made up").unwrap();
        }
        let dir = dir.canonicalize().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let at = dir.to_str().unwrap().replace(' ', "\\040");
        let groups = |mounts: [(&str, &str, &str); 2]| {
            let lines = mounts.map(|(disk, shown, place)| format!("60 1 {disk} {shown} {at}/{place} rw,relatime shared:1 - vfat /dev/made-up rw\n"));
            crate::mounts::INFO.set(Some(format!("1 0 0:1 / / rw - btrfs /dev/made-up rw\n{}", lines.concat())));
            let p = Progress::default();
            let groups = rt.block_on(find(&op, "", true, &p)).unwrap();
            assert_eq!(p.found.into_inner(), p.examined.into_inner(), "the bar does not come to its end");
            groups.into_iter().map(|g| g.files.into_iter().map(|f| f.path).collect::<Vec<_>>()).collect::<Vec<_>>()
        };
        let twice = groups([("8:17", "/", "a"), ("8:17", "/", "b")]);
        let folder_of_it = groups([("8:17", "/", "a"), ("8:17", "/in", "b/in")]);
        let other_disk = groups([("8:17", "/", "a"), ("8:33", "/", "b")]);
        let other_folder = groups([("8:17", "/one", "a"), ("8:17", "/two", "b")]);
        crate::mounts::INFO.set(None);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((twice, folder_of_it), (Vec::<Vec<String>>::new(), Vec::new()));
        let copies = vec![vec!["a/in/x.png".to_string(), "b/in/x.png".to_string()]];
        assert_eq!((other_disk, other_folder), (copies.clone(), copies));
    }
}
