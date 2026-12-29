//! As `live_gap`, on a real exFAT, which does not exchange names: a file sent to the trash is copied there
//! (D461). While it goes, another thread reads the two folders from the file of the image, over and over,
//! and counts the times neither has the file with all that is in it. And how long it takes.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;

use super::live_gap::{Disk, all_written, emptied, gaps, made, var};
use super::live_group::Name;
use crate::audit_family_1::own_folder;

/// The image of an exFAT disk, read as it is.
struct Image {
    file: File,
    fat: u64,
    heap: u64,
    cluster: u64,
    root: u32,
}

/// A file or folder, as its entries say.
struct Item {
    start: u32,
    len: u64,
    valid: u64,
    /// Its clusters are one after the other, and the table says nothing of them.
    in_a_row: bool,
}

fn number(b: &[u8]) -> u64 {
    b.iter().rev().fold(0, |n, x| n << 8 | u64::from(*x))
}

impl Image {
    fn open(path: &Path) -> Self {
        let file = File::open(path).unwrap();
        let mut b = [0u8; 512];
        file.read_exact_at(&mut b, 0).unwrap();
        assert_eq!(&b[3..11], b"EXFAT   ");
        let (sector, cluster) = (1u64 << b[108], 1u64 << (b[108] + b[109]));
        Self { file, fat: number(&b[80..84]) * sector, heap: number(&b[88..92]) * sector, cluster, root: number(&b[96..100]) as u32 }
    }

    /// What `item` has in it; shorter when its clusters lead nowhere.
    fn read(&self, item: &Item) -> Vec<u8> {
        let (mut all, mut now) = (Vec::new(), item.start);
        while (all.len() as u64) < item.len && (2..0xFFFF_FFF7).contains(&now) {
            let mut b = vec![0u8; self.cluster.min(item.len - all.len() as u64) as usize];
            if self.file.read_exact_at(&mut b, self.heap + u64::from(now - 2) * self.cluster).is_err() {
                break;
            }
            all.extend(b);
            let mut next = [0u8; 4];
            now = if item.in_a_row { now + 1 } else { self.file.read_exact_at(&mut next, self.fat + u64::from(now) * 4).map_or(0, |()| u32::from_le_bytes(next)) };
        }
        all
    }

    /// The folder `path`, from the top of the disk.
    fn folder(&self, path: &Path) -> Item {
        self.there(path).unwrap_or_else(|| panic!("{path:?} not on the disk"))
    }

    fn there(&self, path: &Path) -> Option<Item> {
        // The top one: as long as the table says.
        let mut folder = Item { start: self.root, len: 1 << 20, valid: 0, in_a_row: false };
        for own in path {
            folder = find(&self.read(&folder), own.to_str().unwrap())?;
        }
        Some(folder)
    }
}

/// The item `own` of a folder that has `entries` in it: its first entry (0x85) says how many follow, the
/// place (0xC0) and the name (0xC1); a set whose sum is wrong is none.
fn find(entries: &[u8], own: &str) -> Option<Item> {
    let sum = |set: &[u8]| set.iter().enumerate().filter(|(i, _)| ![2, 3].contains(i)).fold(0u16, |s, (_, b)| s.rotate_right(1).wrapping_add(u16::from(*b)));
    (0..entries.len()).step_by(32).filter(|at| entries[*at] == 0x85).find_map(|at| {
        let set = entries.get(at..at + 32 * (usize::from(entries[at + 1]) + 1))?;
        let place = set.get(32..64).filter(|e| e[0] == 0xC0)?;
        let units: Vec<u16> = set[64..].as_chunks::<32>().0.iter().filter(|e| e[0] == 0xC1).flat_map(|e| e[2..].as_chunks::<2>().0).map(|u| u16::from_le_bytes(*u)).collect();
        let name = String::from_utf16_lossy(units.get(..usize::from(place[3]))?);
        let item = Item { start: number(&place[20..24]) as u32, len: number(&place[24..32]), valid: number(&place[8..16]), in_a_row: place[1] & 2 != 0 };
        (name == own && u64::from(sum(set)) == number(&set[2..4])).then_some(item)
    })
}

/// Where each file that has something in it starts, in a folder that has `entries` in it.
fn starts(entries: &[u8]) -> Vec<u32> {
    let file = |at: &usize| entries[*at] == 0x85 && entries[at + 4] & 0x10 == 0 && entries.get(at + 32) == Some(&0xC0);
    (0..entries.len()).step_by(32).filter(file).map(|at| number(&entries[at + 52..at + 56]) as u32).filter(|start| *start != 0).collect()
}

/// Delete of a file, 20 times: the file with all that is in it is at each moment in its folder or in the trash, and no
/// two names have the same bytes.
/// A plain deletion, last, is seen: the count is not of something never looked at.
#[test]
#[ignore = "needs an exFAT image mounted: EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE"]
fn never_without_a_copy_on_a_real_exfat_live() {
    if own_folder("source::fat_names::live_ex::never_without_a_copy_on_a_real_exfat_live") {
        return;
    }
    let disk = Disk::of("EYECANSEE_EXFAT_DIR", "eyecansee-gap-ex");
    let image = Image::open(&var("EYECANSEE_EXFAT_IMAGE"));
    // It makes the trash, where it is not there.
    std::fs::write(disk.dir.join("first.jpg"), "made up").unwrap();
    disk.deleted(&disk.dir.join("first.jpg"));
    emptied(&disk.dir);
    all_written(&disk.top);
    let on_disk = |p: &Path| image.folder(p.strip_prefix(&disk.top).unwrap());
    let (from, bin, top) = (on_disk(&disk.dir), on_disk(&disk.trash.join("files")), on_disk(&disk.trash));
    let look = |own: &str, data: &[u8]| {
        // Its old place first: it leaves that one last. The top of the trash last: a copy leaves that one first.
        let (here, held, made) = (image.read(&from), image.read(&bin), image.read(&top));
        let whole = |entries: &[u8]| find(entries, own).is_some_and(|i| (i.len, i.valid) == (data.len() as u64, data.len() as u64) && image.read(&i) == data);
        let there = whole(&here) || whole(&held);
        let mut all: Vec<u32> = [&here, &held, &made].into_iter().flat_map(|e| starts(e)).collect();
        let many = all.len();
        all.sort_unstable();
        all.dedup();
        let twice = all.len() < many;
        (there && !twice || (image.read(&from), image.read(&bin), image.read(&top)) == (here, held, made)).then_some((there, twice))
    };
    let (mut with_gaps, mut with_two) = (0, 0);
    for n in 0..21 {
        let (own, data) = (format!("photo-{n:02}.jpg"), made(n, 95_775));
        let item = disk.dir.join(&own);
        std::fs::write(&item, &data).unwrap();
        all_written(&disk.top);
        let [gaps, twice, looks] = gaps(&disk.top, &|| look(&own, &data), || if n < 20 { disk.deleted(&item) } else { std::fs::remove_file(&item).unwrap() });
        if n == 20 {
            assert!(gaps > 0, "a plain deletion not seen, looked at {looks} times");
            break;
        }
        println!("{own}: {gaps} moments without a whole copy, {twice} with two names of the same bytes, looked at {looks} times");
        assert_eq!(std::fs::read(disk.trash.join("files").join(&own)).unwrap(), data);
        with_gaps += usize::from(gaps > 0);
        with_two += usize::from(twice > 0);
        emptied(&disk.dir);
    }
    println!("runs of 20 with a moment without a whole copy: {with_gaps}, with two names of the same bytes: {with_two}");
    super::live_gap::told(&format!("exFAT, runs of 20 with a moment without a whole copy: {with_gaps}, with two names of the same bytes: {with_two}"));
    assert_eq!((with_gaps, with_two), (0, 0));
}

/// Where the map of the clusters taken is.
fn map(image: &Image) -> u64 {
    let top = image.read(&Item { start: image.root, len: 1 << 20, valid: 0, in_a_row: false });
    let at = (0..top.len()).step_by(32).find(|at| top[*at] == 0x81).expect("no map of the clusters");
    image.heap + (number(&top[at + 20..at + 24]) - 2) * image.cluster
}

/// Whether the `map` says the cluster `c` taken; one that is not of the disk is not.
fn taken(image: &Image, map: u64, c: u32) -> bool {
    let mut b = [0u8; 1];
    c >= 2 && image.file.read_exact_at(&mut b, map + u64::from(c - 2) / 8).is_ok() && b[0] & 1 << ((c - 2) % 8) != 0
}

/// The disk of `live_group`: the image, where its folders are, and its map.
pub(super) struct ExFat(Image, [Item; 4], u64);

impl ExFat {
    pub(super) fn open(image: &Path, top: &Path, folders: [&Path; 4]) -> Self {
        let image = Image::open(image);
        let (at, map) = (folders.map(|f| image.folder(f.strip_prefix(top).unwrap())), map(&image));
        Self(image, at, map)
    }
}

impl super::live_group::Reader for ExFat {
    fn names(&self, folder: usize) -> Vec<Name> {
        let entries = self.0.read(&self.1[folder]);
        let end = (0..entries.len()).step_by(32).find(|at| entries[*at] == 0).unwrap_or(entries.len());
        let file = |at: &usize| entries[*at] == 0x85 && entries[at + 4] & 0x10 == 0 && entries.get(at + 32) == Some(&0xC0);
        let name = |at: usize| {
            let place = &entries[at + 32..at + 64];
            // One not written to its end is not whole: of no size.
            let len = if number(&place[8..16]) == number(&place[24..32]) { number(&place[24..32]) } else { 0 };
            Name { start: number(&place[20..24]) as u32, len, in_a_row: place[1] & 2 != 0 }
        };
        (0..end).step_by(32).filter(file).map(name).filter(|n| n.start != 0).collect()
    }

    fn data(&self, name: &Name) -> Vec<u8> {
        self.0.read(&Item { start: name.start, len: name.len, valid: name.len, in_a_row: name.in_a_row })
    }

    fn free(&self, name: &Name) -> bool {
        !taken(&self.0, self.2, name.start)
    }
}

/// The disk of `live_ways`: the image, its folders, and its map.
pub(super) struct ExFatTree(Image, Vec<Item>, u64);

impl ExFatTree {
    pub(super) fn open(image: &Path, top: &Path, folders: &[&Path]) -> Self {
        let image = Image::open(image);
        let (at, map) = (folders.iter().map(|f| image.folder(f.strip_prefix(top).unwrap())).collect(), map(&image));
        Self(image, at, map)
    }
}

impl super::live_ways::Tree for ExFatTree {
    fn wrong(&self) -> Vec<u32> {
        let (image, mut wrong) = (&self.0, Vec::new());
        let mut todo: Vec<Vec<u8>> = self.1.iter().map(|f| image.read(f)).collect();
        while let Some(entries) = todo.pop() {
            let end = (0..entries.len()).step_by(32).find(|at| entries[*at] == 0).unwrap_or(entries.len());
            for at in (0..end).step_by(32).filter(|at| entries[*at] == 0x85 && entries.get(at + 32) == Some(&0xC0) && at + 64 <= entries.len()) {
                let place = &entries[at + 32..at + 64];
                let item = Item { start: number(&place[20..24]) as u32, len: number(&place[24..32]), valid: 0, in_a_row: place[1] & 2 != 0 };
                if item.start == 0 {
                    continue;
                }
                if !taken(image, self.2, item.start) {
                    wrong.push(item.start);
                } else if entries[at + 4] & 0x10 != 0 {
                    let inside = image.read(&item);
                    if of_a_folder(&inside) { todo.push(inside) } else { wrong.push(item.start) }
                }
            }
        }
        wrong
    }
}

/// Entries of a folder up to its end, and not what the cluster had before; all zeros is an empty one.
fn of_a_folder(entries: &[u8]) -> bool {
    let kinds = entries.iter().step_by(32).take_while(|kind| **kind != 0);
    !entries.is_empty() && kinds.into_iter().all(|kind| [0x85, 0xC0, 0xC1, 0x05, 0x40, 0x41].contains(kind))
}

/// Whether a name of `folders` is on clusters that the map says free. The names are read before and after the map:
/// one is counted only if it was there both times.
fn broken(image: &Image, map: u64, folders: &[Item]) -> bool {
    // The beginning of each folder: few names are in them, and a look must be shorter than a writing.
    let head = |f: &Item| {
        let mut b = [0u8; 1024];
        image.file.read_exact_at(&mut b, image.heap + u64::from(f.start - 2) * image.cluster).unwrap();
        let end = (0..b.len()).step_by(32).find(|at| b[*at] == 0).unwrap_or(b.len());
        starts(&b[..end])
    };
    let names = || folders.iter().flat_map(head).collect::<Vec<u32>>();
    let free: Vec<u32> = names().into_iter().filter(|c| !taken(image, map, *c)).collect();
    !free.is_empty() && {
        let after = names();
        free.iter().any(|c| after.contains(c))
    }
}

/// Delete of a file, and Save over a file, 20 times each, in a folder made since the disk was mounted: at no
/// moment has the disk a name, of the file, of its copy or of its note, on clusters that the map says free. Plain
/// deletions, last, are seen.
#[test]
#[ignore = "needs an exFAT image mounted: EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE"]
fn never_a_name_on_free_clusters_on_a_real_exfat_live() {
    if own_folder("source::fat_names::live_ex::never_a_name_on_free_clusters_on_a_real_exfat_live") {
        return;
    }
    let disk = Disk::of("EYECANSEE_EXFAT_DIR", "eyecansee-broken-ex");
    let image = Image::open(&var("EYECANSEE_EXFAT_IMAGE"));
    std::fs::write(disk.dir.join("first.jpg"), "made up").unwrap();
    disk.deleted(&disk.dir.join("first.jpg"));
    emptied(&disk.dir);
    all_written(&disk.top);
    let on_disk = |p: &Path| image.folder(p.strip_prefix(&disk.top).unwrap());
    let map = map(&image);
    let mut with = [0; 3];
    let start_at = std::time::Instant::now();
    for (kind, name) in ["photo", "save", "plain"].iter().enumerate() {
        for n in 0..20 {
            let dir = disk.dir.join(format!("{name}-{n:02}"));
            std::fs::create_dir(&dir).unwrap();
            let (item, new) = (dir.join("x.jpg"), made(n + 1, 120_001));
            std::fs::write(&item, made(n, 95_775)).unwrap();
            all_written(&disk.top);
            let folders = [on_disk(&dir), on_disk(&disk.trash), on_disk(&disk.trash.join("files")), on_disk(&disk.trash.join("info"))];
            let [gaps, _, looks] = gaps(&disk.top, &|| Some((!broken(&image, map, &folders), false)), || match kind {
                0 => disk.deleted(&item),
                1 => disk.saved(&item, &new),
                _ => std::fs::remove_file(&item).unwrap(),
            });
            assert!(kind != 1 || std::fs::read(&item).unwrap() == new);
            println!("{name} {n}: {gaps} moments with a name on free clusters, looked at {looks} times");
            with[kind] += usize::from(gaps > 0);
            emptied(&disk.dir);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
    let said = format!("exFAT, runs of 20 with a name on free clusters: a file deleted {}, a save over a file {}, a plain deletion {}; {:.1} s", with[0], with[1], with[2], start_at.elapsed().as_secs_f64());
    println!("{said}");
    super::live_gap::told(&said);
    assert!(with[2] > 0, "a plain deletion not seen");
    assert_eq!(with[..2], [0, 0]);
}

/// The trash is made by the first deletion. A measure of the moments with a folder of it under a name and its cluster not
/// written, or free by the map: any forced write of an exFAT is of the whole disk from its beginning, names first, so
/// they are there, and short. What must be: a trash whole once all is written, with what is in it.
#[test]
#[ignore = "needs an exFAT image mounted, with no trash: EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE"]
fn a_new_trash_is_whole_on_a_real_exfat_live() {
    if own_folder("source::fat_names::live_ex::a_new_trash_is_whole_on_a_real_exfat_live") {
        return;
    }
    let disk = Disk::of("EYECANSEE_EXFAT_DIR", "eyecansee-new-trash-ex");
    let image = Image::open(&var("EYECANSEE_EXFAT_IMAGE"));
    let (bin, map) = (disk.trash.strip_prefix(&disk.top).unwrap(), map(&image));
    let names = || ["", "files", "info"].map(|d| image.there(&bin.join(d)));
    let whole = |folder: &Item| taken(&image, map, folder.start) && of_a_folder(&image.read(folder));
    let starts = |names: &[Option<Item>; 3]| names.each_ref().map(|n| n.as_ref().map(|n| n.start));
    let look = || {
        let seen = names();
        let good = seen.iter().flatten().all(whole);
        (good || starts(&names()) == starts(&seen)).then_some((good, false))
    };
    super::live_gap::new_trash("exFAT", &disk, &look);
}

/// A measure: 20 photos of 5 MB, 200 of 200 KB and a video of 200 MB sent to the trash, many at a time as Delete does
/// it, one by one, and the same as the `trash` crate alone does it, which copies nothing. And Save over a photo of 5 MB, 20 times.
#[test]
#[ignore = "a measure, on a FAT32 or exFAT image mounted: EYECANSEE_FAT_DIR"]
fn times_to_the_trash_live() {
    if own_folder("source::fat_names::live_ex::times_to_the_trash_live") {
        return;
    }
    let disk = Disk::of("EYECANSEE_FAT_DIR", "eyecansee-times");
    for (what, files, size) in [("20 photos of 5 MB", 20, 5_000_000), ("200 photos of 200 KB", 200, 200_000), ("a video of 200 MB", 1, 200_000_000)] {
        for way in ["together", "one by one", "the crate alone"] {
            let items: Vec<_> = (0..files).map(|n| disk.dir.join(format!("made-up-{n:03}.jpg"))).collect();
            items.iter().enumerate().for_each(|(n, item)| std::fs::write(item, made(n, size)).unwrap());
            all_written(&disk.top);
            let start = std::time::Instant::now();
            match way {
                "together" => disk.deleted_together(&items),
                "one by one" => items.iter().for_each(|item| disk.deleted(item)),
                _ => items.iter().for_each(|item| ::trash::delete(item).unwrap()),
            }
            let said = format!("{what}, {way}: {:.2} s", start.elapsed().as_secs_f64());
            println!("{said}");
            super::live_gap::told(&said);
            emptied(&disk.dir);
        }
    }
    let (item, new) = (disk.dir.join("made-up.jpg"), made(1, 5_000_000));
    std::fs::write(&item, made(0, 5_000_000)).unwrap();
    all_written(&disk.top);
    let start = std::time::Instant::now();
    (0..20).for_each(|_| disk.saved(&item, &new));
    println!("20 saves over a photo of 5 MB: {:.2} s", start.elapsed().as_secs_f64());
}
