//! What a stick pulled out at any moment would have while many files go to its trash together (D467), on a real FAT32
//! and exFAT: another thread reads the names from the file of the image, over and over (`live_gap::gaps`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::live_ex::ExFat;
use super::live_gap::{Disk, Fat, Look, all_written, emptied, gaps, made, told, var};
use crate::audit_family_1::own_folder;

/// A name of a file with something in it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Name {
    pub(super) start: u32,
    pub(super) len: u64,
    /// Its clusters are one after the other (exFAT).
    pub(super) in_a_row: bool,
}

/// A disk read from its image. Its folders: that of the photos, "files" of the trash, the top of the trash where the
/// copies are made, "info". In this order they are read: a photo leaves the first last, and a copy the third first.
pub(super) trait Reader: Sync {
    fn names(&self, folder: usize) -> Vec<Name>;
    /// What is in the file; less when its clusters lead nowhere.
    fn data(&self, name: &Name) -> Vec<u8>;
    /// Whether the disk says its first cluster free.
    fn free(&self, name: &Name) -> bool;
}

/// What was seen during a deletion.
#[derive(Default)]
struct Seen {
    /// The most photos at a time whole under no name that shows them.
    lost: AtomicUsize,
    /// The most names on free clusters.
    broken: AtomicUsize,
    /// Something wrong, but the names had changed meanwhile: not known.
    unknown: AtomicUsize,
}

/// `photos` are each whole in their folder, or in the trash with a note that says its place; no two names have the same
/// bytes; none is on free clusters. With no `photos` the names alone are looked at, which is shorter.
fn look(disk: &dyn Reader, photos: &[(String, Vec<u8>)], seen: &Seen) -> Option<Look> {
    let all = [0, 1, 2, 3].map(|folder| disk.names(folder));
    let is = |names: &[Name], data: &Vec<u8>| names.iter().any(|n| n.len == data.len() as u64 && disk.data(n) == *data);
    let notes: Vec<String> = if photos.is_empty() { Vec::new() } else { all[3].iter().map(|n| String::from_utf8_lossy(&disk.data(n)).into_owned()).collect() };
    let noted = |own: &String| notes.iter().any(|note| note.starts_with("[Trash Info]\n") && note.contains(&format!("/{}\n", own.replace(' ', "%20").replace(',', "%2C"))));
    let lost = photos.iter().filter(|(own, data)| !is(&all[0], data) && !(is(&all[1], data) && noted(own))).count();
    let broken = all.iter().flatten().filter(|n| disk.free(n)).count();
    let mut starts: Vec<u32> = all.iter().flatten().map(|n| n.start).collect();
    let many = starts.len();
    starts.sort_unstable();
    starts.dedup();
    let twice = starts.len() < many;
    if (lost > 0 || broken > 0 || twice) && [0, 1, 2, 3].map(|folder| disk.names(folder)) != all {
        seen.unknown.fetch_add(1, Ordering::Relaxed);
        return None;
    }
    seen.lost.fetch_max(lost, Ordering::Relaxed);
    seen.broken.fetch_max(broken, Ordering::Relaxed);
    Some((lost == 0 && broken == 0, twice))
}

/// From 5 to 32 photos of a folder made since the disk was mounted deleted together, 20 times with what is in each read,
/// 20 with the names alone, and as many by a plain deletion, which is seen: the count is not of something never looked at.
fn never_lost(kind: &str, disk: &Disk, open: &dyn Fn([&Path; 4]) -> Box<dyn Reader>) {
    let (files, info) = (disk.trash.join("files"), disk.trash.join("info"));
    let mut wrong = Vec::new();
    for (whole, plain) in [(true, false), (false, false), (true, true), (false, true)] {
        // Runs with a photo lost, with a name on free clusters, with two names of the same bytes; photos lost; looks.
        let (mut runs, mut photos_lost, mut looked, mut unknown, mut files_in_all) = ([0; 3], 0, 0, 0, 0);
        for n in 0..20 {
            let dir = disk.dir.join(format!("{kind}-{whole}-{plain}-{n:02}"));
            std::fs::create_dir(&dir).unwrap();
            // A trash just made, of one cluster: with these names its folders grow, on clusters that had photos.
            [&files, &info, &disk.trash].iter().for_each(|d| _ = std::fs::remove_dir(d));
            assert!(!disk.trash.exists(), "something else in the trash of the disk");
            std::fs::write(dir.join("first.jpg"), "made up").unwrap();
            disk.deleted(&dir.join("first.jpg"));
            emptied(&disk.dir);
            // Each its own content, and its own size.
            let photos: Vec<(String, Vec<u8>)> = (0..5 + n * 7 % 28).map(|i| (format!("a photo of a long name, all of it made up for this test, {i:02}.jpg"), made(n * 32 + i, 20_000 + 1_009 * i))).collect();
            photos.iter().for_each(|(own, data)| std::fs::write(dir.join(own), data).unwrap());
            all_written(&disk.top);
            let items: Vec<PathBuf> = photos.iter().map(|(own, _)| dir.join(own)).collect();
            let (reader, seen) = (open([&dir, &files, &disk.trash, &info]), Seen::default());
            let read = if whole { &photos[..] } else { &[] };
            let [_, twice, looks] = gaps(&disk.top, &|| look(&*reader, read, &seen), || match plain {
                true => items.iter().for_each(|i| std::fs::remove_file(i).unwrap()),
                false => disk.deleted_together(&items),
            });
            if !plain {
                photos.iter().for_each(|(own, data)| assert_eq!(std::fs::read(files.join(own)).unwrap(), *data, "{own}"));
            }
            let (lost, broken) = (seen.lost.into_inner(), seen.broken.into_inner());
            for (run, bad) in runs.iter_mut().zip([lost > 0, broken > 0, twice > 0]) {
                *run += usize::from(bad);
            }
            photos_lost += lost;
            looked += looks;
            unknown += seen.unknown.into_inner();
            files_in_all += items.len();
            emptied(&disk.dir);
            let _ = std::fs::remove_dir_all(&dir);
        }
        let what = if whole { "what is in them read" } else { "the names alone" };
        let how = if plain { "a plain deletion" } else { "together" };
        told(&format!("{kind}, {how}, {what}: 20 runs, {files_in_all} files, looked at {looked} times ({unknown} not known): runs with a photo lost {}, with a name on free clusters {}, with two names of the same bytes {}; photos lost {photos_lost}", runs[0], runs[1], runs[2]));
        if if plain { whole && runs[0] == 0 || !whole && runs[1] == 0 } else { runs != [0; 3] } {
            wrong.push((how, what, runs));
        }
    }
    assert!(wrong.is_empty(), "{kind}: {wrong:?}");
}

#[test]
#[ignore = "needs a FAT32 image mounted with flush: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE"]
fn a_group_never_loses_a_photo_on_a_real_fat_live() {
    if own_folder("source::fat_names::live_group::a_group_never_loses_a_photo_on_a_real_fat_live") {
        return;
    }
    let (disk, image) = (Disk::of("EYECANSEE_FAT_DIR", "eyecansee-group"), var("EYECANSEE_FAT_IMAGE"));
    never_lost("FAT32", &disk, &|folders| Box::new(Fat::open(&image, &disk.top, folders)));
}

#[test]
#[ignore = "needs an exFAT image mounted: EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE"]
fn a_group_never_loses_a_photo_on_a_real_exfat_live() {
    if own_folder("source::fat_names::live_group::a_group_never_loses_a_photo_on_a_real_exfat_live") {
        return;
    }
    let (disk, image) = (Disk::of("EYECANSEE_EXFAT_DIR", "eyecansee-group-ex"), var("EYECANSEE_EXFAT_IMAGE"));
    never_lost("exFAT", &disk, &|folders| Box::new(ExFat::open(&image, &disk.top, folders)));
}
