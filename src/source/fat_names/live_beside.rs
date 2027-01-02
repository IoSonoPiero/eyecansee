//! Move, Rename and Undo on a stick while another program writes to it (SPOFAT, 2/1/2027): as in `live_gap` the disk is read
//! from the file of its image over and over, and the runs in which for a moment the file had no whole name are counted.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::live_ex::ExFat;
use super::live_gap::{Disk, Fat, Look, all_written, gaps, made, told, var};
use super::live_group::{Name, Reader};
use super::steps;
use crate::audit_family_1::own_folder;

/// What else is written to the disk meanwhile.
#[derive(Clone, Copy, PartialEq)]
enum Beside {
    Nothing,
    /// Eight threads that write one small file after the other: as it comes.
    Threads,
    /// A small file written right before each step of ours.
    EachStep,
    /// All the disk waits for written right before each step of ours, as `sync` does.
    SyncEachStep,
}

/// A small file, one of 16 of `who`, written in `dir` to the disk, and closed: on a disk mounted with `flush` that alone
/// starts the writing of all that waits.
fn write_one(dir: &Path, who: usize, n: usize) {
    use std::io::Write;
    let mut f = std::fs::File::create(dir.join(format!("other-{who}-{}.txt", n % 16))).unwrap();
    f.write_all(&made(n, 5_000)).unwrap();
    f.sync_all().unwrap();
}

/// Whether a name of the first two folders, the one the file leaves read first, has all the clusters and the size of `file`:
/// nobody writes those, and to read them too would make a look longer than what it is for. `None`: the names changed while
/// they were read.
fn look(disk: &dyn Reader, file: &Name) -> Option<Look> {
    let names = || [0, 1].map(|folder| disk.names(folder));
    let all = names();
    let there = all.iter().flatten().any(|n| n == file);
    (there || names() == all).then_some((there, false))
}

/// A command on "photo.jpg" of the first folder, and where the file is after it: there, or in the second one.
type Way = (&'static str, fn(&Disk, &Path, &Path) -> PathBuf);

const WAYS: [Way; 3] = [
    ("Move", |disk, from, to| {
        disk.rt.block_on(disk.op.move_into(&Disk::path(&from.join("photo.jpg")), &format!("{}/", Disk::path(to)), "photo.jpg")).unwrap();
        to.join("photo.jpg")
    }),
    ("Rename", |disk, from, _| {
        disk.rt.block_on(disk.op.rename(&Disk::path(&from.join("photo.jpg")), "other.jpg")).unwrap();
        from.join("other.jpg")
    }),
    // And Restore from the trash of the disk, which ends in the same function.
    ("Undo", |_, from, to| {
        assert!(crate::file_undo::back_with(&to.join("photo.jpg"), &from.join("photo.jpg"), &Arc::default(), crate::source::rename_free).is_ok());
        to.join("photo.jpg")
    }),
];

type Open<'a> = &'a dyn Fn([&Path; 4]) -> Box<dyn Reader>;

/// How many runs of 20 had a moment without a whole name, and how many times the disk was looked at.
fn runs(disk: &Disk, open: Open, (what, command): Way, beside: Beside) -> [usize; 2] {
    let others = disk.dir.join("others");
    std::fs::create_dir_all(&others).unwrap();
    let mut sum = [0; 2];
    for n in 0..if beside == Beside::Threads { 200 } else { 20 } {
        let run = disk.dir.join(format!("{what}-{}-{n:02}", beside as usize));
        let [from, to] = ["from", "to"].map(|d| run.join(d));
        // The folder the file leaves is before the other one on the disk in a half of the runs, after it in the others.
        let in_order = if n % 2 == 0 { [&from, &to] } else { [&to, &from] };
        in_order.iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
        let data = made(n + 1, 95_775 + n);
        std::fs::write(from.join("photo.jpg"), &data).unwrap();
        all_written(&disk.top);
        let reader = open([&from, &to, &from, &to]);
        let [file] = reader.names(0)[..] else { panic!("not one file in {from:?}") };
        assert!(reader.data(&file) == data);
        if matches!(beside, Beside::EachStep | Beside::SyncEachStep) {
            let count = Arc::new(AtomicUsize::new(0));
            for step in ["renamed", "swapped", "item", "folder", "removed"] {
                let (others, top, count) = (others.clone(), disk.top.clone(), count.clone());
                steps::then(&run, step, move || match beside {
                    Beside::SyncEachStep => all_written(&top),
                    _ => write_one(&others, 9, count.fetch_add(1, Ordering::Relaxed)),
                });
            }
        }
        let (over, mut there) = (AtomicBool::new(false), PathBuf::new());
        let [moments, _, looks] = std::thread::scope(|s| {
            for who in 0..if beside == Beside::Threads { 8 } else { 0 } {
                let (over, others) = (&over, &others);
                s.spawn(move || (0..).take_while(|_| !over.load(Ordering::Relaxed)).for_each(|n| write_one(others, who, n)));
            }
            // Also when it fails: the threads end.
            let seen = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| gaps(&disk.top, &|| look(&*reader, &file), || there = command(disk, &from, &to))));
            over.store(true, Ordering::Relaxed);
            seen.unwrap_or_else(|e| std::panic::resume_unwind(e))
        });
        assert!(std::fs::read(there).unwrap() == data, "{what}: not whole at the end");
        sum = [sum[0] + usize::from(moments > 0), sum[1] + looks];
        let _ = std::fs::remove_dir_all(&run);
    }
    sum
}

/// Each of `WAYS` with each `Beside`, told: the runs of 20 with such a moment.
fn each(kind: &str, disk: &Disk, open: Open) -> Vec<(&'static str, [usize; 4])> {
    let all = |way: &Way| {
        let seen = [Beside::Nothing, Beside::Threads, Beside::EachStep, Beside::SyncEachStep].map(|beside| runs(disk, open, *way, beside));
        let [alone, threads, step, sync] = seen.map(|s| s[0]);
        told(&format!("{kind}, {}: runs of 20 with a moment without a whole name: alone {alone}, with 8 threads that write {threads} (of 200), with a file written at each step {step}, with a sync at each step {sync}; looked at {} times", way.0, seen.iter().map(|s| s[1]).sum::<usize>()));
        (way.0, [alone, threads, step, sync])
    };
    WAYS.iter().map(all).collect()
}

/// By itself no command has such a moment, nor with a `sync` of another program. With a file written right between the rename
/// and our writing each run has one, and it is seen: the others are not of something never looked at. With threads that
/// write as it comes, a measure.
#[test]
#[ignore = "needs a FAT32 image mounted with flush: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE"]
fn moves_while_others_write_on_a_real_fat_live() {
    if own_folder("source::fat_names::live_beside::moves_while_others_write_on_a_real_fat_live") {
        return;
    }
    let (disk, image) = (Disk::of("EYECANSEE_FAT_DIR", "eyecansee-beside"), var("EYECANSEE_FAT_IMAGE"));
    let seen = each("FAT32", &disk, &|folders| Box::new(Fat::open(&image, &disk.top, folders)));
    assert!(seen.iter().all(|(_, [alone, _, step, sync])| [*alone, *sync] == [0; 2] && *step > 0), "{seen:?}");
}

/// A measure: any forced write of an exFAT is of the whole disk from its beginning, and the old name may be before the new.
#[test]
#[ignore = "a measure, needs an exFAT image mounted: EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE"]
fn moves_while_others_write_on_a_real_exfat_live() {
    if own_folder("source::fat_names::live_beside::moves_while_others_write_on_a_real_exfat_live") {
        return;
    }
    let (disk, image) = (Disk::of("EYECANSEE_EXFAT_DIR", "eyecansee-beside-ex"), var("EYECANSEE_EXFAT_IMAGE"));
    each("exFAT", &disk, &|folders| Box::new(ExFat::open(&image, &disk.top, folders)));
}
