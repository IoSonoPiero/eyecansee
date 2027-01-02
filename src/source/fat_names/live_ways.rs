//! The other ways a file leaves a stick, or comes to it, besides Delete to its trash and Save (`live_gap`): what the disk
//! would have, pulled out at any moment (29/12/2026). While each runs, another thread reads from the file of the image
//! every name below its folder and in the trash, and counts those on clusters that the disk says free, and the
//! folders under a name whose cluster is not that folder yet.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::live_ex::ExFatTree;
use super::live_gap::{Disk, FatTree, all_written, emptied, gaps, made, told, var};
use crate::audit_family_1::own_folder;
use crate::source::Deletion;
use crate::transfer::{Clip, Progress};

/// A disk read from its image: some of its folders, with all they hold.
pub(super) trait Tree: Sync {
    /// Where the names start that are on free clusters, or on one that is not that folder yet.
    fn wrong(&self) -> Vec<u32>;
}

/// The names are read twice: one is counted only if it was wrong both times.
fn sound(tree: &dyn Tree) -> bool {
    let first = tree.wrong();
    first.is_empty() || {
        let again = tree.wrong();
        !first.iter().any(|start| again.contains(start))
    }
}

struct Run<'a> {
    disk: &'a Disk,
    /// New on the stick.
    dir: PathBuf,
    /// New on another disk.
    pc: PathBuf,
}

impl Run<'_> {
    fn photo(&self, n: usize) -> PathBuf {
        self.dir.join(format!("photo-{n:02}.jpg"))
    }

    fn photos(&self, many: usize) {
        (0..many).for_each(|n| std::fs::write(self.photo(n), made(n, 20_000 + 9_001 * (n % 9))).unwrap());
    }

    /// A folder with one in it and two photos in each, below `dir`.
    fn album(dir: &Path) -> PathBuf {
        let album = dir.join("album");
        std::fs::create_dir_all(album.join("in")).unwrap();
        ["a.jpg", "b.jpg", "in/c.jpg", "in/d.jpg"].iter().enumerate().for_each(|(n, own)| std::fs::write(album.join(own), made(n, 70_001 + n)).unwrap());
        album
    }

    fn for_good(&self, item: &Path) {
        let end = if item.is_dir() { "/" } else { "" };
        self.disk.rt.block_on(self.disk.op.delete(&format!("{}{end}", Disk::path(item)), Deletion::Permanent)).unwrap();
        assert!(item.symlink_metadata().is_err());
    }

    /// `items` moved to the other disk.
    fn moved(&self, items: &[PathBuf]) {
        self.pasted(items, &self.pc, true);
        assert!(items.iter().all(|i| i.symlink_metadata().is_err()));
    }

    fn pasted(&self, items: &[PathBuf], to: &Path, cut: bool) {
        self.pasted_from("another, made up", items, to, cut);
    }

    /// `items` pasted from the source `base`, "made up" being the stick; a folder is merged into one that is there. For Undo.
    fn pasted_from(&self, base: &str, items: &[PathBuf], to: &Path, cut: bool) -> Option<crate::file_undo::Last> {
        let paths = items.iter().map(|i| format!("{}{}", Disk::path(i), if i.is_dir() { "/" } else { "" })).collect();
        let clip = Clip { op: self.disk.op.clone(), base: "made up".into(), paths, cut, text: String::new() };
        let choices = clip.paths.iter().filter(|p| p.ends_with('/')).map(|p| (p.clone(), crate::transfer::Choice::Replace)).collect();
        let p = Progress::default();
        let to = format!("{}/", Disk::path(to));
        let (gone, r) = self.disk.rt.block_on(crate::transfer::run(&clip, &self.disk.op, base, &to, &choices, &p));
        r.unwrap();
        assert_eq!(gone.len(), if cut { items.len() } else { 0 });
        self.disk.rt.block_on(crate::file_undo::seal(&clip, &self.disk.op, base, &p));
        p.undo.get().cloned()
    }

    /// The photo written over, or a new one, from a source that ends badly.
    fn cut_short(&self, item: &Path, existed: bool) {
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        tx.try_send(Ok(made(3, 300_001).into())).unwrap();
        tx.try_send(Err(std::io::Error::other("made up"))).unwrap();
        drop(tx);
        let path = Disk::path(item);
        let wrote = crate::replace::write_replacing(&self.disk.op, &path, 600_000, rx, Some(existed), None, None);
        assert!(self.disk.rt.block_on(wrote).is_err());
    }

    /// What was moved from `from` to `to` back.
    fn undone(from: &Path, to: &Path, done: bool) {
        let r = crate::file_undo::back_with(from, to, &Arc::default(), crate::source::rename_patient);
        assert_eq!((r.is_ok(), from.exists(), to.exists()), (done, done, !done));
    }
}

/// What is done before, and the command.
/// A name of many entries: a folder soon grows.
fn long(n: usize) -> String {
    format!("a made up name as long as it takes for a folder to grow {n:02}.jpg")
}

type Way = (&'static str, fn(&Run), fn(&Run));

const WAYS: [Way; 41] = [
    ("a file deleted for good", |r| r.photos(1), |r| r.for_good(&r.photo(0))),
    ("a folder deleted for good", |r| _ = Run::album(&r.dir), |r| r.for_good(&r.dir.join("album"))),
    ("40 files deleted for good", |r| r.photos(40), |r| r.disk.deleted_each(&(0..40).map(|n| r.photo(n)).collect::<Vec<_>>(), Deletion::Permanent)),
    ("5 files moved to another disk", |r| r.photos(5), |r| r.moved(&(0..5).map(|n| r.photo(n)).collect::<Vec<_>>())),
    ("a folder moved to another disk", |r| _ = Run::album(&r.dir), |r| r.moved(&[r.dir.join("album")])),
    ("a file pasted over another", |r| {
        r.photos(1);
        std::fs::write(r.pc.join("photo-00.jpg"), made(5, 120_001)).unwrap();
    }, |r| {
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        tx.try_send(Ok(made(5, 120_001).into())).unwrap();
        drop(tx);
        r.disk.rt.block_on(crate::replace::write_replacing(&r.disk.op, &Disk::path(&r.photo(0)), 120_001, rx, Some(true), None, None)).unwrap();
    }),
    ("a new folder", |_| {}, |r| r.disk.rt.block_on(r.disk.op.create_dir(&format!("{}/", Disk::path(&r.dir.join("new"))))).unwrap()),
    ("an empty folder pasted", |r| std::fs::create_dir(r.pc.join("empty")).unwrap(), |r| r.pasted(&[r.pc.join("empty")], &r.dir, false)),
    ("two new folders, one in the other", |_| {}, |r| super::create_dirs(&r.dir.join("one/two")).unwrap()),
    ("a file replaced put in a new trash folder", |r| r.photos(1), |r| _ = crate::replaced::put_away(&r.photo(0), Deletion::TrashFolder).unwrap()),
    ("a save, the original for good", |r| r.photos(1), |r| {
        r.disk.rt.block_on(crate::replace::replace(&r.disk.op, &Disk::path(&r.photo(0)), made(5, 120_001), Deletion::Permanent)).unwrap();
    }),
    ("a new file", |_| {}, |r| r.disk.rt.block_on(crate::replace::write_new(&r.disk.op, &Disk::path(&r.photo(0)), made(5, 120_001))).unwrap()),
    ("a new file of 20 MB", |_| {}, |r| r.disk.rt.block_on(crate::replace::write_new(&r.disk.op, &Disk::path(&r.photo(0)), made(5, 20_000_001))).unwrap()),
    ("a new file cut short", |_| {}, |r| r.cut_short(&r.photo(0), false)),
    ("a save over a file cut short", |r| r.photos(1), |r| r.cut_short(&r.photo(0), true)),
    ("a kept version saved as a new file", |r| std::fs::write(r.pc.join("kept"), made(5, 120_001)).unwrap(), |r| crate::kept::copy_whole(&r.pc.join("kept"), &r.photo(0)).unwrap()),
    ("a kept version saved over a file", |r| {
        r.photos(1);
        std::fs::write(r.pc.join("kept"), made(5, 120_001)).unwrap();
    }, |r| crate::kept::copy_whole(&r.pc.join("kept"), &r.photo(0)).unwrap()),
    ("the undo of a move to the stick", |r| _ = Run::album(&r.dir), |r| Run::undone(&r.pc.join("back"), &r.dir.join("album"), true)),
    ("the undo of a move from the stick", |r| _ = Run::album(&r.pc), |r| Run::undone(&r.dir.join("back"), &r.pc.join("album"), true)),
    ("the same, that fails", |r| {
        use std::os::unix::fs::PermissionsExt;
        let shut = Run::album(&r.pc).join("shut.jpg");
        std::fs::write(&shut, "made up").unwrap();
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
    }, |r| Run::undone(&r.dir.join("back"), &r.pc.join("album"), false)),
    ("a file encrypted and destroyed", |r| r.photos(1), |r| {
        let (p, password) = (crate::crypt::Progress::default(), "made up for this test".to_string().into());
        let done = crate::crypt::encrypt(&[r.photo(0)], &r.dir.join("photo.age"), &password, true, &p).unwrap();
        assert_eq!(crate::crypt::destroy(done.checked.unwrap(), &p).gone.len(), 1);
    }),
    ("a folder encrypted and destroyed", |r| _ = Run::album(&r.dir), |r| {
        let (p, password) = (crate::crypt::Progress::default(), "made up for this test".to_string().into());
        let done = crate::crypt::encrypt(&[r.dir.join("album")], &r.dir.join("album.zip.age"), &password, true, &p).unwrap();
        assert!(crate::crypt::destroy(done.checked.unwrap(), &p).left.is_empty() && !r.dir.join("album").exists());
    }),
    ("a file decrypted", |r| {
        std::fs::write(r.pc.join("photo.jpg"), made(5, 120_001)).unwrap();
        let (p, password) = (crate::crypt::Progress::default(), "made up for this test".to_string().into());
        crate::crypt::encrypt(&[r.pc.join("photo.jpg")], &r.pc.join("photo.jpg.age"), &password, false, &p).unwrap();
    }, |r| {
        let (p, password) = (crate::crypt::Progress::default(), "made up for this test".to_string().into());
        crate::crypt::decrypt(&r.pc.join("photo.jpg.age"), &r.dir, &password, &p).unwrap();
    }),
    ("a file cut short decrypted", |r| {
        std::fs::write(r.pc.join("photo.jpg"), made(5, 300_001)).unwrap();
        let (p, password) = (crate::crypt::Progress::default(), "made up for this test".to_string().into());
        crate::crypt::encrypt(&[r.pc.join("photo.jpg")], &r.pc.join("photo.jpg.age"), &password, false, &p).unwrap();
        std::fs::File::options().write(true).open(r.pc.join("photo.jpg.age")).unwrap().set_len(200_000).unwrap();
    }, |r| {
        let (p, password) = (crate::crypt::Progress::default(), "made up for this test".to_string().into());
        assert!(crate::crypt::decrypt(&r.pc.join("photo.jpg.age"), &r.dir, &password, &p).is_err());
    }),
    ("the note of a deletion cut short", |r| {
        r.photos(1);
        let (item, note) = (r.photo(0), r.disk.trash.join("info/photo-00.jpg.trashinfo"));
        let place = item.strip_prefix(&r.disk.top).unwrap().display().to_string();
        std::fs::write(&note, format!("[Trash Info]\nPath={place}\nDeletionDate=2001-02-03T04:05:06\n")).unwrap();
        crate::source::set_modified(&note, item.metadata().unwrap().modified().unwrap()).unwrap();
    }, |r| {
        // As when the folder is opened.
        let dir = format!("{}/", Disk::path(&r.dir));
        r.disk.rt.block_on(async { r.disk.op.deletions_left(&dir, &r.disk.op.list(&dir).await.unwrap().files).await });
        assert!(!r.disk.trash.join("info/photo-00.jpg.trashinfo").exists());
    }),
    ("a folder sent to the trash", |r| _ = Run::album(&r.dir), |r| r.disk.deleted(&r.dir.join("album"))),
    ("a file over the size sent to the trash", |r| r.photos(1), |r| {
        let most = crate::trash::system::MOST_HERE.swap(1, std::sync::atomic::Ordering::Relaxed);
        r.disk.deleted(&r.photo(0));
        crate::trash::system::MOST_HERE.store(most, std::sync::atomic::Ordering::Relaxed);
    }),
    ("a file replaced back from the trash of the disk", |r| r.photos(1), |r| {
        let away = crate::replaced::put_away(&r.photo(0), Deletion::SystemTrash).unwrap();
        crate::replaced::back_now(&away).unwrap();
        assert!(r.photo(0).exists());
    }),
    ("a file restored from the trash folder", |r| {
        r.photos(1);
        r.disk.rt.block_on(r.disk.op.delete(&Disk::path(&r.photo(0)), Deletion::TrashFolder)).unwrap();
    }, |r| {
        let held = r.dir.join(crate::source::TRASH_DIR).join("photo-00.jpg");
        r.disk.rt.block_on(r.disk.op.restore(&Disk::path(&held), crate::source::Conflict::Ask)).unwrap();
        assert!(r.photo(0).exists());
    }),
    ("the capitals of a name", |r| r.photos(1), |r| _ = r.disk.rt.block_on(r.disk.op.rename(&Disk::path(&r.photo(0)), "PHOTO-00.jpg")).unwrap()),
    ("a file and a folder renamed, then moved on the disk", |r| {
        r.photos(1);
        Run::album(&r.dir);
        std::fs::create_dir(r.dir.join("there")).unwrap();
    }, |r| {
        r.disk.rt.block_on(r.disk.op.rename(&Disk::path(&r.photo(0)), "other.jpg")).unwrap();
        r.disk.rt.block_on(r.disk.op.rename(&format!("{}/", Disk::path(&r.dir.join("album"))), "other")).unwrap();
        r.pasted_from("made up", &[r.dir.join("other.jpg"), r.dir.join("other")], &r.dir.join("there"), true);
        assert!(r.dir.join("there/other.jpg").exists() && r.dir.join("there/other/in/c.jpg").exists());
    }),
    ("an archive decrypted", |r| {
        let (p, password) = (crate::crypt::Progress::default(), "made up for this test".to_string().into());
        crate::crypt::encrypt(&[Run::album(&r.pc)], &r.pc.join("album.zip.age"), &password, true, &p).unwrap();
    }, |r| {
        let (p, password) = (crate::crypt::Progress::default(), "made up for this test".to_string().into());
        crate::crypt::decrypt(&r.pc.join("album.zip.age"), &r.dir, &password, &p).unwrap();
        assert!(r.dir.join("album/in/c.jpg").exists());
    }),
    ("the undo of a move with folders merged", |r| {
        Run::album(&r.dir);
        std::fs::create_dir_all(r.dir.join("there/album")).unwrap();
        std::fs::write(r.dir.join("there/album/mine.jpg"), made(5, 70_001)).unwrap();
    }, |r| {
        let Some(crate::file_undo::Last::Local(rec)) = r.pasted_from("made up", &[r.dir.join("album")], &r.dir.join("there"), true) else { panic!("no undo of the move") };
        let report = r.disk.rt.block_on(crate::file_undo::undo(rec, None, Arc::default()));
        assert!(report.left.is_empty() && r.dir.join("album/in/c.jpg").exists() && !r.dir.join("there/album/in").exists());
    }),
    // In 20 runs the folders of the trash grow a few times: the new part of each is never there with what was in it before.
    ("40 files of long names moved on the disk", |r| {
        std::fs::create_dir(r.dir.join("to")).unwrap();
        (0..40).for_each(|n| std::fs::write(r.dir.join(long(n)), made(n, 3_001)).unwrap());
    }, |r| _ = r.pasted_from("made up", &(0..40).map(|n| r.dir.join(long(n))).collect::<Vec<_>>(), &r.dir.join("to"), true)),
    ("40 new folders of long names", |_| {}, |r| (0..40).for_each(|n| super::make_dir(&r.dir.join(long(n))).unwrap())),
    ("10 files sent to the trash, one at a time", |r| r.photos(10), |r| (0..10).for_each(|n| r.disk.deleted(&r.photo(n)))),
    ("10 files over the size sent to the trash, one at a time", |r| r.photos(10), |r| {
        let most = crate::trash::system::MOST_HERE.swap(1, std::sync::atomic::Ordering::Relaxed);
        (0..10).for_each(|n| r.disk.deleted(&r.photo(n)));
        crate::trash::system::MOST_HERE.store(most, std::sync::atomic::Ordering::Relaxed);
    }),
    ("40 files sent to the trash together", |r| r.photos(40), |r| r.disk.deleted_each(&(0..40).map(|n| r.photo(n)).collect::<Vec<_>>(), Deletion::SystemTrash)),
    ("a save, the original to the trash", |r| r.photos(1), |r| r.disk.saved_to_the_trash(&r.photo(0), &made(5, 120_001))),
    // The step is refused from here on.
    ("a deletion to the trash that fails", |r| {
        r.photos(1);
        super::steps::never(&r.disk.trash, "named", libc::EIO);
    }, |r| _ = r.disk.rt.block_on(r.disk.op.delete(&Disk::path(&r.photo(0)), Deletion::SystemTrash))),
    ("a plain deletion", |r| r.photos(40), |r| (0..40).for_each(|n| std::fs::remove_file(r.photo(n)).unwrap())),
];

/// Each of `WAYS` 20 times, or those with `EYECANSEE_LIVE_WAY` in their name.
fn each_way(kind: &str, disk: &Disk, open: &dyn Fn(&[&Path]) -> Box<dyn Tree>) {
    std::fs::write(disk.dir.join("first.jpg"), "made up").unwrap();
    disk.deleted(&disk.dir.join("first.jpg"));
    emptied(&disk.dir);
    let only = std::env::var("EYECANSEE_LIVE_WAY").unwrap_or_default();
    let mut wrong = Vec::new();
    for (at, (what, before, command)) in WAYS.iter().enumerate().filter(|(_, w)| w.0.contains(&only)) {
        let (mut with, mut looked) = (0, 0);
        for n in 0..20 {
            let run = Run { disk, dir: disk.dir.join(format!("{at:02}-{n:02}")), pc: crate::audit_family_1::guard().join(format!("{at:02}-{n:02}")) };
            [&run.dir, &run.pc].iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
            before(&run);
            all_written(&disk.top);
            let tree = open(&[&run.dir, &disk.trash]);
            let [moments, _, looks] = gaps(&disk.top, &|| Some((sound(&*tree), false)), || command(&run));
            with += usize::from(moments > 0);
            looked += looks;
            let _ = (std::fs::remove_dir_all(&run.dir), std::fs::remove_dir_all(&run.pc));
        }
        told(&format!("{kind}, {what}: {with} runs of 20 with a name on free clusters, looked at {looked} times"));
        // The last is the system's own, and on a FAT32 has to have such moments: none, and those of the others may not be seen
        // either. On an exFAT they are few, and only told.
        let bad = if at + 1 == WAYS.len() { with == 0 && kind == "FAT32" } else { with > 0 };
        if bad {
            wrong.push((*what, with));
        }
    }
    assert!(wrong.is_empty(), "{kind}: {wrong:?}");
}

#[test]
#[ignore = "needs a FAT32 image mounted with flush: EYECANSEE_FAT_DIR, EYECANSEE_FAT_IMAGE"]
fn no_way_leaves_a_name_on_free_clusters_on_a_real_fat_live() {
    if own_folder("source::fat_names::live_ways::no_way_leaves_a_name_on_free_clusters_on_a_real_fat_live") {
        return;
    }
    let (disk, image) = (Disk::of("EYECANSEE_FAT_DIR", "eyecansee-ways"), var("EYECANSEE_FAT_IMAGE"));
    each_way("FAT32", &disk, &|dirs| Box::new(FatTree::open(&image, &disk.top, dirs)));
}

#[test]
#[ignore = "needs an exFAT image mounted: EYECANSEE_EXFAT_DIR, EYECANSEE_EXFAT_IMAGE"]
fn no_way_leaves_a_name_on_free_clusters_on_a_real_exfat_live() {
    if own_folder("source::fat_names::live_ways::no_way_leaves_a_name_on_free_clusters_on_a_real_exfat_live") {
        return;
    }
    let (disk, image) = (Disk::of("EYECANSEE_EXFAT_DIR", "eyecansee-ways-ex"), var("EYECANSEE_EXFAT_IMAGE"));
    each_way("exFAT", &disk, &|dirs| Box::new(ExFatTree::open(&image, &disk.top, dirs)));
}

/// The disk of a measure. With `EYECANSEE_PRETEND` any folder is said to be on a FAT32 disk: to try the test itself, its
/// times say nothing.
fn measured(own: &str) -> Disk {
    if std::env::var_os("EYECANSEE_PRETEND").is_some() {
        crate::crypt::pretend::mount(&var("EYECANSEE_FAT_DIR"), "vfat");
    }
    Disk::of("EYECANSEE_FAT_DIR", own)
}

/// A measure (R30.1): 200 photos of 200 KB, half of them with a sidecar, moved to another folder of the same disk as Cut
/// and Paste does it, three times: how long, and how many times something is written to the disk.
#[test]
#[ignore = "a measure, on a FAT32 or exFAT stick, or an image mounted: EYECANSEE_FAT_DIR"]
fn times_to_move_on_the_disk_live() {
    if own_folder("source::fat_names::live_ways::times_to_move_on_the_disk_live") {
        return;
    }
    let disk = measured("eyecansee-times-move");
    super::steps::watch(&disk.dir);
    for n in 0..3 {
        let [from, to] = ["from", "to"].map(|d| disk.dir.join(format!("{d}-{n}")));
        [&from, &to].iter().for_each(|d| std::fs::create_dir(d).unwrap());
        let photo = |n: usize| format!("photo-{n:03}.jpg");
        (0..200).for_each(|n| std::fs::write(from.join(photo(n)), made(n, 200_000)).unwrap());
        (0..100).for_each(|n| std::fs::write(from.join(format!("{}.xmp", photo(n))), "made up").unwrap());
        all_written(&disk.top);
        super::steps::taken(&disk.dir);
        let clip = Clip { op: disk.op.clone(), base: "made up".into(), paths: (0..200).map(|n| Disk::path(&from.join(photo(n)))).collect(), cut: true, text: String::new() };
        let start = std::time::Instant::now();
        let to_dir = format!("{}/", Disk::path(&to));
        disk.rt.block_on(crate::transfer::run(&clip, &disk.op, "made up", &to_dir, &Default::default(), &Progress::default())).1.unwrap();
        let took = start.elapsed().as_secs_f64();
        let steps = super::steps::taken(&disk.dir);
        let of = |what: &str| steps.iter().filter(|s| s.starts_with(what)).count();
        told(&format!("200 photos and 100 sidecars moved on the disk: {took:.2} s, {} files and {} folders written", of("item "), of("folder ")));
        assert_eq!([&from, &to].map(|d| std::fs::read_dir(d).unwrap().count()), [0, 300]);
    }
}

/// A measure (K30b.7): Save over a video of 1 GB (`EYECANSEE_SAVE_MB`: another size), as when it is turned, the original to
/// the trash and then for good, and by itself the second name of the original made before, a copy where files have one
/// name. The save tells no bar how far it is, and does not look at Cancel (`replace::replace_with_file`). It needs three
/// times the video free on the disk.
#[test]
#[ignore = "a measure, on a FAT32 or exFAT stick, or an image mounted: EYECANSEE_FAT_DIR"]
fn times_to_save_a_large_video_live() {
    use crate::replace::{replace_with_file, seen::Seen};
    if own_folder("source::fat_names::live_ways::times_to_save_a_large_video_live") {
        return;
    }
    let mb: usize = std::env::var("EYECANSEE_SAVE_MB").map_or(1000, |n| n.parse().unwrap());
    let disk = measured("eyecansee-times-save");
    let (item, new) = (disk.dir.join("made-up.mkv"), crate::audit_family_1::guard().join("turned.mkv"));
    let write = |file: &Path, n: usize| {
        let (mut f, piece) = (std::fs::File::create(file).unwrap(), made(n, 1 << 20));
        (0..mb).for_each(|_| std::io::Write::write_all(&mut f, &piece).unwrap());
    };
    write(&new, 1);
    write(&item, 0);
    all_written(&disk.top);
    let path = Disk::path(&item);
    let timed = |what: &str, job: &dyn Fn()| {
        let start = std::time::Instant::now();
        job();
        told(&format!("a video of {mb} MB, {what}: {:.2} s", start.elapsed().as_secs_f64()));
    };
    let second = disk.dir.join("second.mkv");
    timed("the second name of the original", &|| disk.rt.block_on(disk.op.link_or_copy(&path, &Disk::path(&second))).unwrap());
    std::fs::remove_file(&second).unwrap();
    for (what, how) in [("saved over, the original to the trash", Deletion::SystemTrash), ("saved over, the original for good", Deletion::Permanent)] {
        write(&item, 0);
        all_written(&disk.top);
        timed(what, &|| disk.rt.block_on(replace_with_file(&disk.op, &path, &new, how, &Seen { stamp: None, sha: None })).unwrap());
        assert!(std::fs::read(&item).unwrap() == std::fs::read(&new).unwrap(), "{what}: not whole");
        emptied(&disk.dir);
    }
}

/// A measure: 200 photos of 200 KB and 20 of 5 MB deleted for good, moved to another disk, and copied from it, five times
/// each.
#[test]
#[ignore = "a measure, on a FAT32 or exFAT image mounted: EYECANSEE_FAT_DIR"]
fn times_for_good_live() {
    if own_folder("source::fat_names::live_ways::times_for_good_live") {
        return;
    }
    let disk = Disk::of("EYECANSEE_FAT_DIR", "eyecansee-times-good");
    for (files, size) in [(200, 200_000), (20, 5_000_000)] {
        for how in ["deleted for good", "moved to another disk", "copied from it"] {
            let times: Vec<String> = (0..5).map(|n| {
                let name = format!("{files}-{}-{n}", &how[..2]);
                let run = Run { disk: &disk, dir: disk.dir.join(&name), pc: crate::audit_family_1::guard().join(&name) };
                [&run.dir, &run.pc].iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
                let there = if how == "copied from it" { &run.pc } else { &run.dir };
                let items: Vec<PathBuf> = (0..files).map(|n| there.join(format!("photo-{n:03}.jpg"))).collect();
                items.iter().enumerate().for_each(|(n, item)| std::fs::write(item, made(n, size)).unwrap());
                all_written(&disk.top);
                let start = std::time::Instant::now();
                match how {
                    "deleted for good" => disk.deleted_each(&items, Deletion::Permanent),
                    "copied from it" => run.pasted(&items, &run.dir, false),
                    _ => run.moved(&items),
                }
                let took = start.elapsed().as_secs_f64();
                let _ = (std::fs::remove_dir_all(&run.dir), std::fs::remove_dir_all(&run.pc));
                format!("{took:.2}")
            }).collect();
            told(&format!("{files} photos of {size} bytes {how}: {} s", times.join(" ")));
        }
    }
}
