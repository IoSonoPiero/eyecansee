//! What a stick pulled out at any moment of a command would have, on a real FAT32 (28/12/2026): while the
//! command runs, another thread reads the names from the file of the image, over and over, and counts
//! the times nothing whole has one. `live` looks only after each command.

use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, Ordering};

use super::live_group::Name;
use crate::audit_family_1::own_folder;
use crate::source::{Deletion, Store};

/// The image of a FAT32 disk, read as it is.
struct Image {
    file: File,
    fat: u64,
    data: u64,
    cluster: u64,
    root: u32,
}

/// An entry of a folder: where it is, and its 32 bytes.
type Entry = (u64, [u8; 32]);

/// A folder that has just grown may have in its new cluster what was there before (CESTCRE): names that lead past the end
/// of the disk, where nothing is read, and which are said as of a file that is not whole.
impl Image {
    fn open(path: &Path) -> Self {
        let file = File::open(path).unwrap();
        let mut b = [0u8; 512];
        file.read_exact_at(&mut b, 0).unwrap();
        let n = |at: usize, len: usize| b[at..at + len].iter().rev().fold(0u64, |n, x| n << 8 | u64::from(*x));
        let (sector, fat) = (n(11, 2), n(14, 2) * n(11, 2));
        Self { file, fat, data: fat + n(16, 1) * n(36, 4) * sector, cluster: sector * n(13, 1), root: n(44, 4) as u32 }
    }

    /// The clusters from `start` on, `most` at most. Those of a file thrown away lead nowhere: none.
    fn chain(&self, start: u32, most: usize) -> Vec<u32> {
        let (mut all, mut now) = (Vec::new(), start);
        // Mostly one after the other: read together.
        let mut near = vec![0u8; most * 4];
        let _ = self.file.read_at(&mut near, self.fat + u64::from(start) * 4);
        while (2..0x0FFF_FFF8).contains(&now) && all.len() < most {
            all.push(now);
            let at = (now.wrapping_sub(start) as usize).saturating_mul(4);
            let mut next = [0u8; 4];
            match near.get(at..at.saturating_add(4)) {
                Some(b) if now >= start => next.copy_from_slice(b),
                _ => _ = self.file.read_exact_at(&mut next, self.fat + u64::from(now) * 4),
            }
            now = u32::from_le_bytes(next) & 0x0FFF_FFFF;
            if now == 0 {
                return Vec::new();
            }
        }
        all
    }

    /// The first `len` bytes of the clusters `chain`.
    fn read(&self, chain: &[u32], len: usize) -> Vec<u8> {
        let mut all = vec![0u8; chain.len() * self.cluster as usize];
        for (c, b) in chain.iter().zip(all.chunks_mut(self.cluster as usize)) {
            let _ = self.file.read_exact_at(b, self.data + u64::from(c - 2) * self.cluster);
        }
        all.truncate(len);
        all
    }

    fn entry(&self, at: u64) -> [u8; 32] {
        let mut e = [0u8; 32];
        let _ = self.file.read_exact_at(&mut e, at);
        e
    }

    /// The entries in the folder that starts at `start`, those of long names too.
    fn entries(&self, start: u32) -> Vec<Entry> {
        let mut all = Vec::new();
        for c in self.chain(start, 64) {
            let at = self.data + u64::from(c - 2) * self.cluster;
            let mut b = vec![0u8; self.cluster as usize];
            let _ = self.file.read_exact_at(&mut b, at);
            for (i, e) in b.as_chunks::<32>().0.iter().enumerate() {
                if e[0] == 0 {
                    return all;
                }
                all.push((at + i as u64 * 32, *e));
            }
        }
        all
    }

    /// The entry of `path`, from the top of the disk.
    fn find(&self, path: &Path) -> Option<Entry> {
        let (mut folder, mut found) = (self.root, None);
        for own in path {
            let mut long: Vec<u16> = Vec::new();
            found = None;
            for (at, e) in self.entries(folder) {
                if e[0] == 0xE5 {
                    long.clear();
                } else if e[11] == 0x0F {
                    let units: Vec<u8> = [1..11, 14..26, 28..32].into_iter().flat_map(|r| e[r].to_vec()).collect();
                    long.splice(0..0, units.chunks(2).map(|u| u16::from_le_bytes([u[0], u[1]])));
                } else {
                    let part = |r: std::ops::Range<usize>| String::from_utf8_lossy(&e[r]).trim_end().to_string();
                    let short = [part(0..8), part(8..11)].join(".");
                    let end = long.iter().position(|u| *u == 0).unwrap_or(long.len());
                    let name = if long.is_empty() { short.trim_end_matches('.').to_string() } else { String::from_utf16_lossy(&long[..end]) };
                    long.clear();
                    if name.eq_ignore_ascii_case(own.to_str().unwrap()) {
                        found = Some((at, e));
                        break;
                    }
                }
            }
            folder = start(&found?.1);
        }
        found
    }
}

fn start(e: &[u8; 32]) -> u32 {
    u32::from(u16::from_le_bytes([e[20], e[21]])) << 16 | u32::from(u16::from_le_bytes([e[26], e[27]]))
}

/// What must have a name at each moment.
struct Item {
    /// Where its entry is.
    at: u64,
    /// The first cluster of a folder; `None`: any, the file is copied or written anew.
    start: Option<u32>,
    /// What the file may have in it, all of it; a folder has no size.
    data: Vec<Vec<u8>>,
    /// The first cluster of the folder it may go to.
    bin: Option<u32>,
}

impl Item {
    fn whole(&self, image: &Image, e: &[u8; 32]) -> bool {
        let size = u32::from_le_bytes([e[28], e[29], e[30], e[31]]);
        let clusters = u64::from(size).div_ceil(image.cluster).max(1) as usize;
        if [0, 0xE5].contains(&e[0]) || e[11] == 0x0F || self.start.is_some_and(|s| s != start(e) || size != 0) {
            return false;
        }
        let chain = || Some(image.chain(start(e), clusters + 1)).filter(|c| c.len() == clusters);
        match self.start {
            Some(_) => chain().is_some(),
            None => self.data.iter().filter(|d| d.len() == size as usize).any(|d| chain().is_some_and(|c| image.read(&c, d.len()) == *d)),
        }
    }

    /// What the disk has now. `None`: its entry changed while it was read. `top`: the first cluster of the trash, where a
    /// copy is made.
    fn look(&self, image: &Image, top: u32) -> Option<Look> {
        let e = image.entry(self.at);
        // Its old place first: it leaves that one last. The top of the trash last: a copy leaves that one first.
        let held = self.bin.map(|bin| image.entries(bin)).unwrap_or_default();
        let made = image.entries(top);
        let there = self.whole(image, &e) || held.iter().any(|(_, e)| self.whole(image, e));
        // Files with something in them, by where they start.
        let file = |e: &&[u8; 32]| ![0, 0xE5].contains(&e[0]) && e[11] & 0x18 == 0 && start(e) != 0;
        let mut starts: Vec<u32> = std::iter::once(&e).chain(held.iter().chain(&made).map(|(_, e)| e)).filter(file).map(start).collect();
        let all = starts.len();
        starts.sort_unstable();
        starts.dedup();
        ((there && starts.len() == all) || image.entry(self.at) == e).then_some((there, starts.len() < all))
    }
}

/// What a look at the disk found: whether something whole has a name, and whether two names have the same bytes.
pub(super) type Look = (bool, bool);

/// How many times nothing whole had a name, and how many two names had the same bytes (`look`, `None` when not known),
/// during `command` on the disk mounted at `top`, and until all is written; and how many times it was looked at.
pub(super) fn gaps(top: &Path, look: &(dyn Fn() -> Option<Look> + Sync), command: impl FnOnce()) -> [usize; 3] {
    assert_eq!(look(), Some((true, false)), "not on the disk before the command");
    let (over, ready) = (AtomicBool::new(false), Barrier::new(2));
    std::thread::scope(|s| {
        let watch = s.spawn(|| {
            ready.wait();
            let ([mut gaps, mut twice, mut looks], mut was) = ([0; 3], (true, false));
            // The last look is at what is there once all is written.
            let mut last = false;
            while !last {
                last = over.load(Ordering::Relaxed);
                if let Some(now) = look() {
                    gaps += usize::from(was.0 && !now.0);
                    twice += usize::from(!was.1 && now.1);
                    was = now;
                }
                looks += 1;
            }
            [gaps, twice, looks]
        });
        ready.wait();
        // Also when the command fails: the thread ends.
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(command));
        all_written(top);
        over.store(true, Ordering::Relaxed);
        let seen = watch.join().unwrap();
        done.unwrap_or_else(|e| std::panic::resume_unwind(e));
        seen
    })
}

pub(super) fn all_written(top: &Path) {
    let top = File::open(top).unwrap();
    // SAFETY: a folder open for the call.
    assert_eq!(unsafe { libc::syncfs(top.as_raw_fd()) }, 0);
}

/// What is in the trash from `dir` goes, for good.
pub(super) fn emptied(dir: &Path) {
    ::trash::os_limited::purge_all(crate::test_live::trashed(dir)).unwrap();
}

/// The path a variable has.
pub(crate) fn var(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).unwrap_or_else(|| panic!("{name} not set"))).canonicalize().unwrap()
}

/// The folder of a test, new, on the disk of the variable `folder`. It goes at the end, with what the trash
/// has from it.
pub(crate) struct Disk {
    pub(crate) dir: PathBuf,
    pub(crate) top: PathBuf,
    pub(crate) trash: PathBuf,
    had_trash: bool,
    pub(crate) op: Store,
    pub(crate) rt: tokio::runtime::Runtime,
}

impl Disk {
    pub(crate) fn of(folder: &str, own: &str) -> Self {
        let dir = var(folder).join(own);
        std::fs::create_dir(&dir).expect("a folder left by another run: delete it");
        assert!(crate::crypt::late_names(&dir), "{dir:?} is not on a FAT disk");
        let top = PathBuf::from(crate::devices::mount_of(&dir.to_string_lossy()).unwrap());
        // An image is not on USB.
        crate::stick::pretend::plug(&top);
        // SAFETY: a number of this process, always given.
        let trash = top.join(format!(".Trash-{}", unsafe { libc::getuid() }));
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root("/")).unwrap());
        Self { dir, had_trash: trash.exists(), top, trash, op, rt: tokio::runtime::Runtime::new().unwrap() }
    }

    pub(crate) fn path(item: &Path) -> String {
        item.to_str().unwrap().trim_start_matches('/').to_string()
    }

    pub(crate) fn deleted(&self, item: &Path) {
        let end = if item.is_dir() { "/" } else { "" };
        self.rt.block_on(self.op.delete(&format!("{}{end}", Self::path(item)), Deletion::SystemTrash)).unwrap();
        assert!(item.symlink_metadata().is_err());
    }

    /// `items` deleted as Delete does it, many at a time.
    pub(super) fn deleted_together(&self, items: &[PathBuf]) {
        self.deleted_each(items, Deletion::SystemTrash);
    }

    pub(super) fn deleted_each(&self, items: &[PathBuf], how: Deletion) {
        let (tx, rx) = std::sync::mpsc::channel();
        let loader = crate::loader::Loader::new(self.rt.handle().clone(), self.op.clone(), String::new(), tx, eframe::egui::Context::default());
        loader.delete_each(items.iter().map(|i| (Self::path(i), how)).collect(), Default::default());
        for _ in items {
            // Nothing else is asked of this loader.
            let crate::loader::Msg::At(_, m) = rx.recv().unwrap() else { panic!("not of the deletion") };
            let crate::loader::Msg::Deleted(path, _, r) = *m else { panic!("not of the deletion") };
            r.unwrap_or_else(|e| panic!("{path}: {e:?}"));
        }
        assert!(items.iter().all(|i| i.symlink_metadata().is_err()));
    }

    /// Save over `item`, which goes for good.
    pub(super) fn saved(&self, item: &Path, new: &[u8]) {
        self.rt.block_on(crate::replace::write_file(&self.op, &Self::path(item), new.len() as u64, crate::replace::whole(new.to_vec()), Some(true))).unwrap();
    }

    /// Save over `item`, as the editor does, the original to the trash.
    pub(super) fn saved_to_the_trash(&self, item: &Path, new: &[u8]) {
        self.rt.block_on(crate::replace::replace(&self.op, &Self::path(item), new.to_vec(), Deletion::SystemTrash)).unwrap();
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        // Nothing fails here: the test may have failed already.
        let left = std::panic::catch_unwind(|| crate::test_live::trashed(&self.dir)).unwrap_or_default();
        let _ = (::trash::os_limited::purge_all(left), std::fs::remove_dir_all(&self.dir));
        if !self.had_trash {
            ["files", "info", ""].iter().for_each(|d| _ = std::fs::remove_dir(self.trash.join(d)));
        }
    }
}

/// The names alive in the folders that start at `folders`, of files with something in them: where each is, and its entry.
fn files_in(image: &Image, folders: &[u32]) -> Vec<Entry> {
    let file = |e: &[u8; 32]| ![0, 0xE5].contains(&e[0]) && e[11] != 0x0F && e[11] & 0x18 == 0 && start(e) != 0 && e[28..32] != [0; 4];
    folders.iter().flat_map(|f| image.entries(*f)).filter(|(_, e)| file(e)).collect()
}

/// Whether a name of `folders` is on clusters that the table says free. The names are read before and after the
/// table: one is counted only if it was there both times, the same.
fn broken(image: &Image, folders: &[u32]) -> bool {
    let before = files_in(image, folders);
    let free: Vec<&Entry> = before.iter().filter(|(_, e)| image.chain(start(e), 1).is_empty()).collect();
    !free.is_empty() && {
        let after = files_in(image, folders);
        free.iter().any(|e| after.contains(e))
    }
}

/// The disk of `live_group`: the image, and where its folders start.
pub(super) struct Fat(Image, [u32; 4]);

impl Fat {
    pub(super) fn open(image: &Path, top: &Path, folders: [&Path; 4]) -> Self {
        let image = Image::open(image);
        let at = folders.map(|f| start(&image.find(f.strip_prefix(top).unwrap()).unwrap_or_else(|| panic!("{f:?} not on the disk")).1));
        Self(image, at)
    }
}

impl super::live_group::Reader for Fat {
    fn names(&self, folder: usize) -> Vec<Name> {
        let name = |(_, e): Entry| Name { start: start(&e), len: u32::from_le_bytes([e[28], e[29], e[30], e[31]]).into(), in_a_row: false };
        files_in(&self.0, &[self.1[folder]]).into_iter().map(name).collect()
    }

    fn data(&self, name: &Name) -> Vec<u8> {
        let clusters = name.len.div_ceil(self.0.cluster) as usize;
        let chain = self.0.chain(name.start, clusters + 1);
        if chain.len() == clusters { self.0.read(&chain, name.len as usize) } else { Vec::new() }
    }

    fn free(&self, name: &Name) -> bool {
        self.0.chain(name.start, 1).is_empty()
    }
}

/// The disk of `live_ways`: the image, and where its folders start.
pub(super) struct FatTree(Image, Vec<u32>);

impl FatTree {
    pub(super) fn open(image: &Path, top: &Path, folders: &[&Path]) -> Self {
        let image = Image::open(image);
        let at = folders.iter().map(|f| start(&image.find(f.strip_prefix(top).unwrap()).unwrap_or_else(|| panic!("{f:?} not on the disk")).1)).collect();
        Self(image, at)
    }
}

impl super::live_ways::Tree for FatTree {
    fn wrong(&self) -> Vec<u32> {
        let (image, mut wrong, mut todo) = (&self.0, Vec::new(), self.1.clone());
        while let Some(dir) = todo.pop() {
            for (_, e) in image.entries(dir) {
                let (at, folder) = (start(&e), e[11] & 0x10 != 0);
                // Not one erased, "." and "..", a long name or the name of the disk, nor an empty file.
                if [0xE5, b'.'].contains(&e[0]) || e[11] & 0x08 != 0 || !folder && (at == 0 || e[28..32] == [0; 4]) {
                    continue;
                }
                if image.chain(at, 1).is_empty() || folder && !itself(image, at) {
                    wrong.push(at);
                } else if folder {
                    todo.push(at);
                }
            }
        }
        wrong
    }
}

/// Whether the folder that starts at `at` begins with itself.
fn itself(image: &Image, at: u32) -> bool {
    let first = image.entry(image.data + u64::from(at.max(2) - 2) * image.cluster);
    first[..11] == *b".          " && start(&first) == at
}

/// The first deletion on a disk with no trash, 20 times of one file and 20 of three together: how many of each had a moment
/// with a folder of the trash named and not whole on the disk (`look`), which is told. Once all is written the trash is
/// whole, and what is in it.
pub(super) fn new_trash(kind: &str, disk: &Disk, look: &(dyn Fn() -> Option<Look> + Sync)) -> [usize; 2] {
    assert!(!disk.had_trash, "a trash on the disk already: delete it");
    let (mut with, mut looked) = ([0; 2], 0);
    for n in 0..40 {
        let photos: Vec<(PathBuf, Vec<u8>)> = (0..1 + n % 2 * 2).map(|i| (disk.dir.join(format!("photo-{n:02}-{i}.jpg")), made(n + i, 95_775))).collect();
        photos.iter().for_each(|(item, data)| std::fs::write(item, data).unwrap());
        all_written(&disk.top);
        let items: Vec<PathBuf> = photos.iter().map(|(item, _)| item.clone()).collect();
        let [gaps, _, looks] = gaps(&disk.top, look, || if n % 2 == 0 { disk.deleted(&items[0]) } else { disk.deleted_together(&items) });
        assert_eq!(look(), Some((true, false)), "{kind}: the trash is not whole once all is written");
        photos.iter().for_each(|(item, data)| assert_eq!(std::fs::read(disk.trash.join("files").join(item.file_name().unwrap())).unwrap(), *data));
        with[n % 2] += usize::from(gaps > 0);
        looked += looks;
        emptied(&disk.dir);
        ["files", "info", ""].iter().for_each(|d| std::fs::remove_dir(disk.trash.join(d)).unwrap());
    }
    told(&format!("{kind}, a new trash, runs of 20 with a moment with a folder of it named and not whole: one file {}, three together {}; looked at {looked} times", with[0], with[1]));
    with
}

/// The trash is made by the first deletion: at no moment has the disk it, "files" or "info" under a name whose cluster is
/// not that folder yet, or is free by the table (29/12/2026).
#[test]
#[ignore = "needs a FAT32 image mounted with flush, with no trash: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE"]
fn never_half_a_trash_on_a_real_fat_live() {
    if own_folder("source::fat_names::live_gap::never_half_a_trash_on_a_real_fat_live") {
        return;
    }
    let disk = Disk::of("EYECANSEE_FAT_DIR", "eyecansee-new-trash");
    let image = Image::open(&var("EYECANSEE_FAT_IMAGE"));
    let bin = disk.trash.strip_prefix(&disk.top).unwrap();
    let names = || ["", "files", "info"].map(|d| image.find(&bin.join(d)));
    let whole = |(_, e): &Entry| itself(&image, start(e)) && !image.chain(start(e), 1).is_empty();
    let look = || {
        let seen = names();
        let good = seen.iter().flatten().all(whole);
        (good || names() == seen).then_some((good, false))
    };
    assert_eq!(new_trash("FAT32", &disk, &look), [0, 0]);
}

/// Delete of a file by a copy, and Save over a file, 20 times each, the file in a folder made since the disk was
/// mounted whose folder above nobody writes (as one copied to a stick, then opened): at no moment has the disk a
/// name, of the file, of its copy or of its note, on clusters that the table says free. Plain deletions, last, are
/// seen: the count is not of something never looked at.
#[test]
#[ignore = "needs a FAT32 image mounted with flush: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE"]
fn never_a_name_on_free_clusters_on_a_real_fat_live() {
    if own_folder("source::fat_names::live_gap::never_a_name_on_free_clusters_on_a_real_fat_live") {
        return;
    }
    let disk = Disk::of("EYECANSEE_FAT_DIR", "eyecansee-broken");
    let image = Image::open(&var("EYECANSEE_FAT_IMAGE"));
    let find = |p: &Path| start(&image.find(p.strip_prefix(&disk.top).unwrap()).unwrap_or_else(|| panic!("{p:?} not on the disk")).1);
    // It makes the trash, where it is not there.
    std::fs::write(disk.dir.join("first.jpg"), "made up").unwrap();
    disk.deleted(&disk.dir.join("first.jpg"));
    emptied(&disk.dir);
    all_written(&disk.top);
    let bin = [find(&disk.trash), find(&disk.trash.join("files")), find(&disk.trash.join("info"))];
    let mut with = [0; 4];
    let start_at = std::time::Instant::now();
    for (kind, name) in ["photo", "save", "saved-trash", "plain"].iter().enumerate() {
        for n in 0..20 {
            let dir = disk.dir.join(format!("{name}-{n:02}"));
            std::fs::create_dir(&dir).unwrap();
            let (item, new) = (dir.join("x.jpg"), made(n + 1, 120_001));
            std::fs::write(&item, made(n, 95_775)).unwrap();
            all_written(&disk.top);
            let folders = [find(&dir), bin[0], bin[1], bin[2]];
            let [gaps, _, looks] = gaps(&disk.top, &|| Some((!broken(&image, &folders), false)), || match kind {
                0 => disk.deleted(&item),
                1 => disk.saved(&item, &new),
                2 => disk.saved_to_the_trash(&item, &new),
                _ => std::fs::remove_file(&item).unwrap(),
            });
            assert!(![1, 2].contains(&kind) || std::fs::read(&item).unwrap() == new);
            println!("{name} {n}: {gaps} moments with a name on free clusters, looked at {looks} times");
            with[kind] += usize::from(gaps > 0);
            emptied(&disk.dir);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
    let said = format!("FAT32, runs of 20 with a name on free clusters: a file deleted {}, a save over a file {}, the same with the original to the trash {}, a plain deletion {}; {:.1} s", with[0], with[1], with[2], with[3], start_at.elapsed().as_secs_f64());
    println!("{said}");
    told(&said);
    assert!(with[3] > 0, "a plain deletion not seen");
    assert_eq!(with[..3], [0; 3]);
}

/// A line for who runs the test: one that passes in a folder of its own shows nothing.
pub(super) fn told(line: &str) {
    use std::io::Write;
    if let Some(out) = std::env::var_os("EYECANSEE_LIVE_OUT") {
        let _ = std::fs::File::options().append(true).create(true).open(out).and_then(|mut f| writeln!(f, "{line}"));
    }
}

pub(super) fn made(n: usize, len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8 ^ n as u8).collect()
}

/// Delete of a file and of a folder, and Save over a file, 20 times each. The variables are those of
/// `names_on_a_real_fat_live`.
#[test]
#[ignore = "needs a FAT32 image mounted: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE"]
fn never_without_a_name_on_a_real_fat_live() {
    if own_folder("source::fat_names::live_gap::never_without_a_name_on_a_real_fat_live") {
        return;
    }
    let disk = Disk::of("EYECANSEE_FAT_DIR", "eyecansee-gap");
    let image = Image::open(&var("EYECANSEE_FAT_IMAGE"));
    let find = |p: &Path| image.find(p.strip_prefix(&disk.top).unwrap()).unwrap_or_else(|| panic!("{p:?} not on the disk"));
    // It makes the trash, where it is not there.
    std::fs::write(disk.dir.join("first.jpg"), "made up").unwrap();
    disk.deleted(&disk.dir.join("first.jpg"));
    emptied(&disk.dir);
    all_written(&disk.top);
    let (top, bin) = (start(&find(&disk.trash).1), start(&find(&disk.trash.join("files")).1));

    let (mut with_gaps, mut with_two) = ([0; 4], [0; 4]);
    for n in 0..20 {
        for (kind, name) in ["photo", "album", "save", "saved-trash"].iter().enumerate() {
            let (item, data) = (disk.dir.join(format!("{name}-{n:02}{}", if kind == 1 { "" } else { ".jpg" })), made(n, 95_775));
            if kind == 1 {
                std::fs::create_dir(&item).unwrap();
                (0..3).for_each(|i| std::fs::write(item.join(format!("in-{i}.jpg")), &data).unwrap());
            } else {
                std::fs::write(&item, &data).unwrap();
            }
            all_written(&disk.top);
            let (at, e) = find(&item);
            let new = made(n + 1, 120_001);
            let watched = match kind {
                0 => Item { at, start: None, data: vec![data.clone()], bin: Some(bin) },
                1 => Item { at, start: Some(start(&e)), data: Vec::new(), bin: Some(bin) },
                2 => Item { at, start: None, data: vec![data.clone(), new.clone()], bin: None },
                // For a moment the original is in the trash alone.
                _ => Item { at, start: None, data: vec![data.clone(), new.clone()], bin: Some(bin) },
            };
            let [gaps, twice, looks] = gaps(&disk.top, &|| watched.look(&image, top), || match kind {
                2 => disk.saved(&item, &new),
                3 => disk.saved_to_the_trash(&item, &new),
                _ => disk.deleted(&item),
            });
            assert!(kind < 2 || std::fs::read(&item).unwrap() == new);
            println!("{name} {n}: {gaps} moments without a whole name, {twice} with two of the same bytes, looked at {looks} times");
            with_gaps[kind] += usize::from(gaps > 0);
            with_two[kind] += usize::from(twice > 0);
            emptied(&disk.dir);
        }
    }
    println!("runs of 20 with a moment without a whole name: a file {}, a folder {}, a save over a file {}, with the original to the trash {}", with_gaps[0], with_gaps[1], with_gaps[2], with_gaps[3]);
    println!("with a moment with two names of the same bytes: a file {}, a save over a file {}", with_two[0], with_two[2]);
    told(&format!("FAT32, runs of 20 with a moment without a whole name: a file {}, a folder {}, a save over a file {}, with the original to the trash {}; with two names of the same bytes: a file {}, a save over a file {}", with_gaps[0], with_gaps[1], with_gaps[2], with_gaps[3], with_two[0], with_two[2]));
    // A file is copied. A save exchanges two names, and says so (D462).
    assert_eq!((with_gaps, with_two[0]), ([0; 4], 0));
}
