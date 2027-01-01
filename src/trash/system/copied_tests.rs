//! A file copied to the trash of a FAT or exFAT disk (`copied`): the order of what is written, an error at each step,
//! and what one cut short leaves (`left::clear_copies`). In a trash of their own (`own_folder`), on a folder said to
//! be such a disk. Made-up names and contents.

use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::fat::item_mark;
use super::tests::{held, sent, work};
use crate::audit_family_1::own_folder;
use crate::source::{Deletion, Error, Store, fat_names::steps};

/// What is written to a disk before something goes to a trash that is there: all that another program may have just made.
pub(super) const THERE: [&str; 2] = ["disk data", "folder data"];

/// What is written as a trash is made for the item `own` of "work/": that first, so that the table can be written
/// alone; then one folder at a time, its cluster taken before the folder above is written, which has its name.
pub(super) fn trash_made(own: &str) -> Vec<String> {
    let mut all = vec![format!("item work/{own}")];
    for (dir, above) in [("data/Trash", "data"), ("data/Trash/files", "data/Trash"), ("data/Trash/info", "data/Trash")] {
        all.extend([format!("folder made {dir}"), format!("table {dir}"), format!("folder {above}")]);
    }
    all
}

/// What is written to a disk as the file `own` of "work/" goes to its trash, which is there (`THERE`): the copy
/// under a hidden name, the table before its name; only then its note, the same; then its name, the hidden one
/// first off the disk; only then the file goes, and the names of the whole disk are written before it is closed.
pub(super) fn copied(own: &str) -> Vec<String> {
    let (hidden, held, bin, files) = ("data/Trash/(hidden)", format!("data/Trash/files/{own}"), "folder data/Trash", "folder data/Trash/files");
    [
        THERE[0],
        THERE[1],
        &format!("made {hidden}"),
        &format!("copied {hidden}"),
        files,
        &format!("item {hidden}"),
        bin,
        files,
        &format!("item data/Trash/info/{own}.trashinfo"),
        "folder data/Trash/info",
        &format!("named {held}"),
        bin,
        &format!("item {held}"),
        files,
        &format!("removed work/{own}"),
        "disk work",
        "folder work",
    ]
    .map(String::from)
    .to_vec()
}

const PHOTO: &[u8] = b"made up";

/// Long before the test: the date of a photo is not that of its deletion.
fn date() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

/// `file` with `data` and the date `date`.
fn put(file: &Path, data: &[u8], date: SystemTime) {
    std::fs::write(file, data).unwrap();
    File::options().write(true).open(file).unwrap().set_modified(date).unwrap();
}

/// "work/x.jpg", or the folder "work/album", and an empty trash that is there.
struct Disk {
    run: PathBuf,
    op: Store,
    rt: tokio::runtime::Runtime,
    data: Vec<u8>,
}

impl Disk {
    fn of(kind: &'static str, data: &[u8]) -> Self {
        let (run, op) = work(&[]);
        crate::crypt::pretend::mount(&run, kind);
        if kind == "exfat" {
            steps::no_swap(&run);
        }
        steps::watch(&run);
        let disk = Self { run, op, rt: tokio::runtime::Runtime::new().unwrap(), data: data.to_vec() };
        disk.anew("x.jpg");
        disk
    }

    fn anew(&self, path: &str) {
        let _ = (std::fs::remove_dir_all(self.run.join("work")), std::fs::remove_dir_all(self.run.join("data/Trash")));
        for d in ["work", "data/Trash/files", "data/Trash/info"] {
            std::fs::create_dir_all(self.run.join(d)).unwrap();
        }
        if let Some(folder) = path.strip_suffix('/') {
            std::fs::create_dir(self.run.join("work").join(folder)).unwrap();
        }
        put(&self.inside(&self.run.join("work"), path), &self.data, date());
        steps::taken(&self.run);
    }

    /// The file with the bytes: `path` of `dir`, or the one in it.
    fn inside(&self, dir: &Path, path: &str) -> PathBuf {
        dir.join(path).join(if path.ends_with('/') { "in.jpg" } else { "" }).components().collect()
    }

    fn delete(&self, path: &str) -> Result<(), Error> {
        self.rt.block_on(self.op.delete(path, Deletion::SystemTrash))
    }

    /// Whether `path` is whole in "work/", and in the trash under `own` with its note.
    fn whole(&self, path: &str, own: &str) -> (bool, bool) {
        let is = |file: PathBuf| std::fs::read(file).is_ok_and(|b| b == self.data);
        let (dir, end) = (self.run.join("data/Trash"), if path.ends_with('/') { "/" } else { "" });
        (is(self.inside(&self.run.join("work"), path)), is(self.inside(&dir.join("files"), &format!("{own}{end}"))) && dir.join(format!("info/{own}.trashinfo")).exists())
    }

    /// "x.jpg" deleted with a limit to what is written in a file, less than its size.
    fn delete_limited(&self, fails: Option<(usize, bool)>) -> Result<(), Error> {
        self.anew("x.jpg");
        if let Some((n, on)) = fails {
            steps::fail(&self.run, n, on);
        }
        crate::test_skip::limit(100_000);
        let r = self.delete("x.jpg");
        crate::test_skip::limit(u64::MAX);
        steps::fail(&self.run, usize::MAX, false);
        r
    }

    fn opened(&self) -> usize {
        self.rt.block_on(self.op.list("")).unwrap().files.len()
    }

    /// The hidden names in the trash.
    fn hidden(&self) -> Vec<String> {
        let names = std::fs::read_dir(self.run.join("data/Trash")).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap());
        names.filter(|n| !["files", "info"].contains(&n.as_str())).collect()
    }

    /// The steps of the deletion of `path` when all goes well.
    fn all(&self, path: &str) -> Vec<String> {
        self.anew(path);
        self.delete(path).unwrap();
        steps::taken(&self.run)
    }

    /// The deletion of `path` with an error at each step of `all`, once and from there on. `check` gets the number of the
    /// step, whether all those after it fail too, the result, and what to say of it.
    fn each(&self, path: &str, all: &[String], check: impl Fn(usize, bool, Result<(), Error>, String)) {
        for (n, on) in (0..all.len()).flat_map(|n| [(n, false), (n, true)]) {
            self.anew(path);
            steps::fail(&self.run, n, on);
            let r = self.delete(path);
            steps::fail(&self.run, usize::MAX, false);
            let did = steps::taken(&self.run);
            assert_eq!(did[..=n], all[..=n], "the steps up to the error");
            check(n, on, r, format!("{:?} fails, those after it too: {on}: {did:?}, {:?}", all[n], held(&self.run)));
        }
    }

    /// What the trash shows is whole, each file with its note.
    fn nothing_by_half(&self, what: &str) {
        for own in &held(&self.run)[0] {
            assert!(self.whole("x.jpg", own).1, "{what}: {own} by half");
        }
    }
}

fn at(all: &[String], step: &str) -> usize {
    all.iter().position(|s| s == step).unwrap_or_else(|| panic!("no {step:?} in {all:?}"))
}

/// The disk fails at each step in turn, once or from there on, as when it is pulled out: never "deleted"; the file is
/// whole in its place until it goes, last but one, and nothing shows in the trash by half. Failing once, nothing of
/// ours is left; failing on, what is left goes when the folder is opened, but a copy that is whole there.
#[test]
fn an_error_at_each_step_of_a_copy_loses_nothing() {
    if own_folder("trash::system::copied_tests::an_error_at_each_step_of_a_copy_loses_nothing") {
        return;
    }
    let disk = Disk::of("vfat", PHOTO);
    for kind in ["vfat", "exfat"] {
        if kind == "exfat" {
            steps::no_swap(&disk.run);
        }
        let all = disk.all("x.jpg");
        assert_eq!(all, copied("x.jpg"), "{kind}");
        // Gone from there on: what fails is the writing of its name erased.
        let last = at(&all, "disk work");
        disk.each("x.jpg", &all, |n, on, r, what| {
            let what = format!("{kind}: {what}");
            assert!(r.as_ref().is_err_and(|e| crate::fault::os_code(&e.1) == Some(5)), "{what}: {r:?}");
            assert_eq!(disk.whole("x.jpg", "x.jpg").0, n < last, "{what}");
            disk.nothing_by_half(&what);
            if n >= last {
                assert_eq!(held(&disk.run)[0], ["x.jpg"], "{what}");
            } else if !on {
                assert_eq!((held(&disk.run), disk.hidden()), (Default::default(), Vec::new()), "{what}");
            }
            // The folder opened again.
            assert_eq!(disk.opened(), usize::from(n < last), "{what}");
            let [files, info] = held(&disk.run);
            assert_eq!((disk.hidden().len(), files.len()), (0, info.len()), "{what}: then {info:?}");
            assert_eq!(disk.whole("x.jpg", "x.jpg").0, n < last, "{what}: opened");
        });
    }
}

/// The same where the two names are exchanged: a folder, and a file with no room for a copy.
#[test]
fn an_error_at_each_step_of_an_exchange_loses_nothing() {
    if own_folder("trash::system::copied_tests::an_error_at_each_step_of_an_exchange_loses_nothing") {
        return;
    }
    let disk = Disk::of("vfat", PHOTO);
    steps::never(&disk.run, "copied", libc::ENOSPC);
    for path in ["x.jpg", "album/"] {
        let own = path.trim_end_matches('/');
        let all = disk.all(path);
        assert!(all.ends_with(&sent(own)), "{all:?}");
        let (swapped, last) = (at(&all, &format!("swapped data/Trash/files/{own}")), at(&all, "disk work"));
        disk.each(path, &all, |n, on, r, what| {
            assert!(r.is_err(), "{what}");
            let (here, there) = disk.whole(path, own);
            assert!(here || there, "{what}: lost");
            assert!(here || n > swapped, "{what}: not in its place");
            if n < last && !on {
                assert!(here && held(&disk.run) == <[Vec<String>; 2]>::default(), "{what}");
            }
        });
    }
}

/// The same for a folder where the names cannot be exchanged (exFAT): renamed to a name made free, it is in its place until
/// then, and in the trash with its note whatever fails after.
#[test]
fn an_error_at_each_step_of_a_folder_renamed_loses_nothing() {
    if own_folder("trash::system::copied_tests::an_error_at_each_step_of_a_folder_renamed_loses_nothing") {
        return;
    }
    let disk = Disk::of("exfat", PHOTO);
    let all = disk.all("album/");
    let renamed = at(&all, "trashed work/album");
    disk.each("album/", &all, |n, on, r, what| {
        // That step only tells the tests of the rename.
        assert_eq!(r.is_ok(), n == renamed && !on, "{what}: {r:?}");
        assert_eq!(disk.whole("album/", "album"), (n < renamed, n >= renamed), "{what}");
        assert!(n >= renamed || on || held(&disk.run) == <[Vec<String>; 2]>::default(), "{what}");
    });
}

/// Save over a photo of a stick, its original to the trash of the stick (K30b.1), with an error at each step, once or from
/// there on. The folder opened again: a whole photo under its name, the one before or the new one, and then the one
/// before is whole in the trash with its note.
#[test]
fn an_error_at_each_step_of_a_save_to_the_trash_loses_nothing() {
    if own_folder("trash::system::copied_tests::an_error_at_each_step_of_a_save_to_the_trash_loses_nothing") {
        return;
    }
    // As FAT and exFAT.
    crate::source::NO_LINKS.store(true, std::sync::atomic::Ordering::Relaxed);
    let disk = Disk::of("vfat", PHOTO);
    for kind in ["vfat", "exfat"] {
        if kind == "exfat" {
            steps::no_swap(&disk.run);
        }
        let save = || disk.rt.block_on(crate::replace::replace(&disk.op, "x.jpg", b"saved".to_vec(), Deletion::SystemTrash));
        let photo = || std::fs::read(disk.run.join("work/x.jpg")).unwrap_or_default();
        disk.anew("x.jpg");
        save().unwrap();
        let all = steps::taken(&disk.run);
        assert_eq!((photo(), disk.whole("x.jpg", "x.jpg").1), (b"saved".to_vec(), true), "{kind}");
        // The new file, then the second name of the original, a copy: of each the clusters before the name (K30.3).
        assert_eq!(all[..at(&all, "renamed work/(hidden)")], ["folder work"; 2], "{kind}: {all:?}");
        for (n, on) in (0..all.len()).flat_map(|n| [(n, false), (n, true)]) {
            disk.anew("x.jpg");
            steps::fail(&disk.run, n, on);
            let r = save();
            steps::fail(&disk.run, usize::MAX, false);
            let what = format!("{kind}: {:?} fails, those after it too: {on}: {r:?}, {:?}", all[n], steps::taken(&disk.run));
            // With the disk failing on, the one before may be seen again as "x (2).jpg": whole.
            for seen in disk.rt.block_on(disk.op.list("")).unwrap().files {
                let data = std::fs::read(disk.run.join("work").join(&seen.path)).unwrap();
                assert!(data == PHOTO || data == b"saved", "{what}: {:?} is {data:?}", seen.path);
            }
            let now = photo();
            assert!(now == PHOTO || now == b"saved" && disk.whole("x.jpg", "x.jpg").1, "{what}: {:?}, {:?}", String::from_utf8_lossy(&now), held(&disk.run));
            assert!(r.is_err() || now == b"saved", "{what}");
        }
    }
}

/// A copy refused half way (a limit of the process) on exFAT, then the rename, an error at each step: the file is in its
/// place until it is renamed, then in the trash whatever fails; half a copy never shows.
#[test]
fn an_error_at_each_step_after_a_copy_refused_loses_nothing() {
    if own_folder("trash::system::copied_tests::an_error_at_each_step_after_a_copy_refused_loses_nothing") {
        return;
    }
    let photo: Vec<u8> = (0..300_000).map(|i| (i % 251) as u8).collect();
    let disk = Disk::of("exfat", &photo);
    disk.delete_limited(None).unwrap();
    let all = steps::taken(&disk.run);
    let (made, cleared, renamed) = (at(&all, "made data/Trash/(hidden)"), at(&all, "cleared data/Trash/(hidden)"), at(&all, "trashed work/x.jpg"));
    // The name of the copy given up written off the disk: an error there ends it, the file in its place.
    let off = at(&all, "folder data/Trash");
    assert!(cleared < off && off < renamed);
    // The name taken in the trash for the rename: nothing of it is there before. Its first step is the table (K30.3).
    let taken = at(&all, "item data/Trash/info/x.jpg.trashinfo") - 1;
    assert_eq!(all[taken], "folder data/Trash");
    for (n, on) in (0..all.len()).flat_map(|n| [(n, false), (n, true)]) {
        let r = disk.delete_limited(Some((n, on)));
        let what = format!("{:?} fails, those after it too: {on}: {:?}", all[n], steps::taken(&disk.run));
        // That step only tells the tests of the rename.
        assert_eq!(r.is_ok(), n == renamed && !on, "{what}: {r:?}");
        assert_eq!(disk.whole("x.jpg", "x.jpg"), (n < renamed, n >= renamed), "{what}");
        if on && n >= taken && n < renamed {
            // The empty one that could not go keeps its note.
            let empty = disk.run.join("data/Trash/files/x.jpg").metadata().unwrap().len();
            assert_eq!((held(&disk.run), empty), ([vec!["x.jpg".to_string()], vec!["x.jpg.trashinfo".to_string()]], 0), "{what}");
        } else {
            disk.nothing_by_half(&what);
            assert!(n >= renamed || held(&disk.run) == <[Vec<String>; 2]>::default(), "{what}");
        }
        assert_eq!(disk.hidden().len(), usize::from(n == cleared || on && n < cleared && n > made), "{what}");
        assert_eq!((disk.opened(), disk.hidden().len()), (usize::from(n < renamed), 0), "{what}");
    }
}

/// The file is open until its name is off the disk: its clusters are given back as it is closed. And before that the
/// whole disk is asked for its names, not the folder alone (`fat_names::names_on_disk`).
#[test]
fn the_file_is_held_until_its_name_is_off_the_disk() {
    if own_folder("trash::system::copied_tests::the_file_is_held_until_its_name_is_off_the_disk") {
        return;
    }
    use std::sync::{Arc, Mutex};
    let disk = Disk::of("vfat", PHOTO);
    let work = disk.run.join("work").canonicalize().unwrap();
    // Whether this process has the file gone open, at each step after it went.
    let held_at: Arc<Mutex<Vec<(&str, bool)>>> = Default::default();
    for step in ["disk", "folder"] {
        let (seen, gone) = (held_at.clone(), format!("{} (deleted)", work.join("x.jpg").display()));
        steps::then(&disk.run.join("work"), step, move || {
            let open = std::fs::read_dir("/proc/self/fd").unwrap().flatten().any(|fd| std::fs::read_link(fd.path()).is_ok_and(|to| to.to_string_lossy() == gone));
            seen.lock().unwrap().push((step, open));
        });
    }
    disk.delete("x.jpg").unwrap();
    let all = steps::taken(&disk.run);
    assert_eq!(all[at(&all, "removed work/x.jpg")..], ["removed work/x.jpg", "disk work", "folder work"], "{all:?}");
    assert_eq!(*held_at.lock().unwrap(), [("disk", true), ("folder", true)]);
}

/// Each folder of a new trash is whole on the disk before its name (`fat::make`). What the disk has not yet written is, at
/// each deletion: another program may have made the trash since the disk was mounted, or in this moment.
#[test]
fn a_new_trash_is_written_to_the_disk() {
    if own_folder("trash::system::copied_tests::a_new_trash_is_written_to_the_disk") {
        return;
    }
    let disk = Disk::of("vfat", PHOTO);
    let trash = disk.run.join("data/Trash");
    std::fs::remove_dir_all(&trash).unwrap();
    disk.delete("x.jpg").unwrap();
    assert_eq!(steps::taken(&disk.run), [trash_made("x.jpg"), copied("x.jpg")[2..].to_vec()].concat());
    put(&disk.run.join("work/y.jpg"), PHOTO, date());
    disk.delete("y.jpg").unwrap();
    assert_eq!(steps::taken(&disk.run), copied("y.jpg"));
    // One of its folders missing, as after a stick pulled out while they were made.
    disk.anew("x.jpg");
    std::fs::remove_dir(trash.join("info")).unwrap();
    disk.delete("x.jpg").unwrap();
    let info = &trash_made("x.jpg")[7..];
    assert_eq!(steps::taken(&disk.run), [&THERE.map(String::from), info, &copied("x.jpg")[2..]].concat());
    // Made by another program as we make it.
    disk.anew("x.jpg");
    std::fs::remove_dir_all(&trash).unwrap();
    steps::then(&trash.clone(), "folder made", move || _ = std::fs::create_dir(&trash));
    disk.delete("x.jpg").unwrap();
    let ours = trash_made("x.jpg");
    assert_eq!(steps::taken(&disk.run), [&ours[..2], &THERE.map(String::from), &ours[4..], &copied("x.jpg")[2..]].concat());
}

/// The disk fails at each step as the trash is made, for a file that is copied and for a folder, which is not: it is whole in
/// its place, what is there of the trash is empty, and the next deletion makes the rest.
#[test]
fn an_error_as_the_trash_is_made_loses_nothing() {
    if own_folder("trash::system::copied_tests::an_error_as_the_trash_is_made_loses_nothing") {
        return;
    }
    let disk = Disk::of("vfat", PHOTO);
    for path in ["x.jpg", "album/"] {
        let own = path.trim_end_matches('/');
        let all = trash_made(own);
        for (n, on) in (0..all.len()).flat_map(|n| [(n, false), (n, true)]) {
            disk.anew(path);
            std::fs::remove_dir_all(disk.run.join("data/Trash")).unwrap();
            steps::fail(&disk.run, n, on);
            let r = disk.delete(path);
            steps::fail(&disk.run, usize::MAX, false);
            let what = format!("{path}: {:?} fails, those after it too: {on}: {r:?}", all[n]);
            assert_eq!(steps::taken(&disk.run), all[..=n], "{what}");
            assert!(r.is_err_and(|e| crate::fault::os_code(&e.1) == Some(5)), "{what}");
            assert_eq!((disk.whole(path, own), held(&disk.run)), ((true, false), Default::default()), "{what}");
            disk.delete(path).unwrap();
            assert_eq!((disk.whole(path, own), disk.hidden()), ((false, true), Vec::new()), "{what}");
        }
    }
}

/// The file no longer seen once its copy is whole, by an error that is not "not found": the copy stays, with its note.
#[test]
fn a_whole_copy_stays_when_the_file_cannot_be_seen() {
    if own_folder("trash::system::copied_tests::a_whole_copy_stays_when_the_file_cannot_be_seen") {
        return;
    }
    let disk = Disk::of("vfat", PHOTO);
    let work = disk.run.join("work");
    let folder = work.clone();
    // A file in place of the folder: ENOTDIR, for root too.
    steps::then(&work, "removed", move || {
        std::fs::rename(&folder, folder.with_extension("away")).unwrap();
        std::fs::write(&folder, "").unwrap();
    });
    disk.delete("x.jpg").unwrap_err();
    assert_ne!(work.join("x.jpg").symlink_metadata().unwrap_err().kind(), std::io::ErrorKind::NotFound);
    assert_eq!((disk.whole("x.jpg", "x.jpg"), disk.hidden()), ((false, true), Vec::new()));
}

/// With no room for the copy, or half of one (a limit of the process), the file goes whole by the other way, and nothing
/// hidden is left. Up to 256 MB a file is copied, a larger one and a folder never.
#[test]
fn a_copy_without_room_goes_the_other_way() {
    if own_folder("trash::system::copied_tests::a_copy_without_room_goes_the_other_way") {
        return;
    }
    let photo: Vec<u8> = (0..300_000).map(|i| (i % 251) as u8).collect();
    let disk = Disk::of("vfat", &photo);
    let size = |len| {
        let file = File::create(disk.run.join("work/size")).unwrap();
        file.set_len(len).unwrap();
        super::copied::copies(&file.metadata().unwrap())
    };
    assert_eq!([size(0), size(256 << 20), size((256 << 20) + 1)], [true, true, false]);
    assert!(!super::copied::copies(&disk.run.join("work").metadata().unwrap()));
    for way in ["swapped data/Trash/files/x.jpg", "trashed work/x.jpg"] {
        if way.starts_with("trashed") {
            steps::no_swap(&disk.run);
        }
        disk.delete_limited(None).unwrap();
        let steps = steps::taken(&disk.run);
        assert!(at(&steps, "copied data/Trash/(hidden)") < at(&steps, "cleared data/Trash/(hidden)") && at(&steps, "cleared data/Trash/(hidden)") < at(&steps, way), "{steps:?}");
        assert_eq!((disk.whole("x.jpg", "x.jpg"), held(&disk.run)[0].len(), disk.hidden()), ((false, true), 1, Vec::new()), "{way}");
    }
}

/// Cancel (D463) before the copy, while it is made or written: the file stays, nothing of ours is left, and it does not go
/// by the other way. Later it goes. The .xmp of a photo gone follows it.
#[test]
fn cancel_leaves_no_file_by_half() {
    if own_folder("trash::system::copied_tests::cancel_leaves_no_file_by_half") {
        return;
    }
    use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
    for kind in ["vfat", "exfat"] {
        let disk = Disk::of(kind, PHOTO);
        let bin = disk.run.join("data/Trash");
        let all = disk.all("x.jpg");
        for (step, at, stays) in [("made", &bin, true), ("copied", &bin, true), ("item", &bin, true), ("named", &bin.join("files"), false), ("removed", &disk.run.join("work"), false)] {
            assert!(all.iter().any(|s| s.starts_with(step)), "{step}: {all:?}");
            let what = format!("{kind}, Cancel at {step:?}");
            disk.anew("x.jpg");
            let xmp = disk.run.join("work/x.jpg.xmp");
            std::fs::write(&xmp, "made up").unwrap();
            let stop = Arc::new(AtomicBool::new(false));
            let pressed = stop.clone();
            steps::then(at, step, move || pressed.store(true, Ordering::Relaxed));
            let mut folders = crate::sidecar_follow::Folders::new();
            let job = crate::sidecar_follow::delete(&disk.op, "x.jpg", Deletion::SystemTrash, &mut folders);
            let r = disk.rt.block_on(super::stopped_by(stop.clone(), job));
            assert!(stop.load(Ordering::Relaxed), "{what}");
            assert_eq!(r.as_ref().is_err_and(|e| crate::fault::cancelled(&e.1)), stays, "{what}: {r:?}");
            assert_eq!((r.is_err(), disk.whole("x.jpg", "x.jpg"), xmp.exists()), (stays, (stays, !stays), stays), "{what}");
            assert_eq!((held(&disk.run)[0].len(), held(&disk.run)[1].len(), disk.hidden()), (if stays { 0 } else { 2 }, if stays { 0 } else { 2 }, Vec::new()), "{what}: {:?}", steps::taken(&disk.run));
        }
    }
}

/// A name taken in the trash is never written over, also one that comes as the copy takes it, nor where the disk cannot
/// be asked not to (FUSE), with hard links and without: the next name, and the note made again for it.
#[test]
fn a_name_taken_in_the_trash_is_never_written_over() {
    if own_folder("trash::system::copied_tests::a_name_taken_in_the_trash_is_never_written_over") {
        return;
    }
    let disk = Disk::of("exfat", PHOTO);
    let (files, info) = (disk.run.join("data/Trash/files"), disk.run.join("data/Trash/info"));
    let want = |own: &str, others: &[&str], notes: &[&str], what: &str| {
        assert_eq!(disk.whole("x.jpg", own), (false, true), "{what}");
        let set = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<BTreeSet<_>>();
        let [there, noted] = held(&disk.run).map(|n| n.into_iter().collect::<BTreeSet<_>>());
        assert_eq!((there, noted, disk.hidden()), (set(others), set(notes), Vec::new()), "{what}");
    };
    // It comes between the look and the rename.
    steps::never(&files.join("x.jpg"), "named", libc::EEXIST);
    disk.anew("x.jpg");
    disk.delete("x.jpg").unwrap();
    let steps = steps::taken(&disk.run);
    assert!(at(&steps, "named data/Trash/files/x.jpg") < at(&steps, "item data/Trash/info/x.jpg.2.trashinfo"), "{steps:?}");
    want("x.jpg.2", &["x.jpg.2"], &["x.jpg.2.trashinfo"], "a moment before");
    // The note given up is held until its name is off the disk (K30.3).
    assert_eq!(steps[at(&steps, "named data/Trash/files/x.jpg")..][1..3], ["disk data/Trash/info", "folder data/Trash/info"], "{steps:?}");
    for links in [true, false] {
        crate::source::NO_LINKS.store(!links, std::sync::atomic::Ordering::Relaxed);
        for (n, own) in ["", ".2", ".3"].iter().enumerate() {
            let what = format!("links {links}, {n} there");
            steps::never(&disk.run, "named", libc::EINVAL);
            disk.anew("y.jpg");
            let there: Vec<String> = ["y.jpg", "y.jpg.2"][..n].iter().map(|n| n.to_string()).collect();
            // One with its note, one that has none.
            there.iter().for_each(|own| std::fs::write(files.join(own), "theirs").unwrap());
            if n > 0 {
                std::fs::write(info.join("y.jpg.trashinfo"), "theirs").unwrap();
            }
            disk.delete("y.jpg").unwrap();
            let own = format!("y.jpg{own}");
            assert_eq!(disk.whole("y.jpg", &own), (false, true), "{what}");
            assert!(there.iter().all(|own| std::fs::read(files.join(own)).unwrap() == b"theirs"), "{what}");
            assert_eq!((held(&disk.run)[0].len(), disk.hidden()), (n + 1, Vec::new()), "{what}");
        }
    }
}

/// A deletion cut short, the folder opened: the copy and the note with no file go, only if surely ours and of a file
/// still whole there, with its size and date. In any doubt they stay.
#[test]
fn what_a_copy_cut_short_leaves_goes_only_when_surely_ours() {
    if own_folder("trash::system::copied_tests::what_a_copy_cut_short_leaves_goes_only_when_surely_ours") {
        return;
    }
    let disk = Disk::of("vfat", PHOTO);
    let (item, bin) = (disk.run.join("work/x.jpg"), disk.run.join("data/Trash"));
    let mark = item_mark(&item, &item.metadata().unwrap()).unwrap();
    let ours = format!(".eyecansee-trash-{mark}-1");
    let text = |place: &Path| format!("[Trash Info]\nPath={}\nDeletionDate=2023-11-20T00:00:00\n", place.display());
    let note = |own: &str, place: &Path, date| put(&bin.join("info").join(own), text(place).as_bytes(), date);
    let copy = |name: &str, data: &[u8]| put(&bin.join(name), data, date());
    // Whether it goes with the folder opened, what makes it, and what it was.
    type Case<'a> = (&'a str, bool, &'a dyn Fn());
    let cases: [Case; 17] = [
        ("half a copy", true, &|| copy(&ours, b"mad")),
        ("a whole copy", true, &|| copy(&ours, PHOTO)),
        ("a whole copy and its note", true, &|| (copy(&ours, PHOTO), note("x.jpg.trashinfo", &item, date())).1),
        ("a note alone, the second", true, &|| note("x.jpg.2.trashinfo", &item, date())),
        ("the tenth copy", true, &|| copy(&format!("{ours}0"), b"mad")),
        ("the file is longer now", false, &|| (copy(&ours, b"mad"), put(&item, b"made up, longer", date())).1),
        ("the file has another date", false, &|| (copy(&ours, b"mad"), put(&item, PHOTO, date() + Duration::from_secs(2))).1),
        ("the file is gone", false, &|| (copy(&ours, PHOTO), std::fs::remove_file(&item).unwrap()).1),
        ("not a name of ours", false, &|| copy(".eyecansee-trash-1", b"mad")),
        ("not a number", false, &|| copy(&format!("{}x", ours), b"mad")),
        ("a folder of that name", false, &|| std::fs::create_dir(bin.join(&ours)).unwrap()),
        ("a link of that name", false, &|| std::os::unix::fs::symlink("nowhere", bin.join(&ours)).unwrap()),
        ("maybe the bytes of a file of the trash", false, &|| (copy(&ours, PHOTO), copy("files/x.jpg", PHOTO), note("x.jpg.trashinfo", &item, date())).2),
        ("the note of another program", false, &|| note("x.jpg.trashinfo", &item, date() + Duration::from_secs(5 * 24 * 3600))),
        ("the note of a file of another folder", false, &|| note("x.jpg.trashinfo", &disk.run.join("other/x.jpg"), date())),
        ("a note with another name", false, &|| note("y.jpg.trashinfo", &item, date())),
        ("an empty note", false, &|| put(&bin.join("info/x.jpg.trashinfo"), b"", date())),
    ];
    let there = || (held(&disk.run), disk.hidden());
    for (what, goes, make) in cases {
        disk.anew("x.jpg");
        make();
        let (before, photo) = (there(), std::fs::read(&item).ok());
        disk.opened();
        assert_eq!(there(), if goes { Default::default() } else { before }, "{what}");
        assert_eq!(std::fs::read(&item).ok(), photo, "{what}");
    }
    // A deletion on its way holds its copy: neither that nor the note.
    disk.anew("x.jpg");
    copy(&ours, PHOTO);
    note("x.jpg.trashinfo", &item, date());
    let (before, working) = (there(), File::open(bin.join(&ours)).unwrap());
    working.lock().unwrap();
    disk.opened();
    assert_eq!(there(), before, "being worked on");
    drop(working);
    disk.opened();
    assert_eq!(there(), Default::default());
}

/// A copy whose file is no longer in the folder goes once it is a week old (K30.4): the file goes only when its copy has its
/// name in the trash, so a hidden one is never the only one. Not while it is worked on, nor if it may be the bytes of a
/// file of the trash.
#[test]
fn an_old_copy_goes_without_its_file() {
    if own_folder("trash::system::copied_tests::an_old_copy_goes_without_its_file") {
        return;
    }
    let disk = Disk::of("vfat", PHOTO);
    let (dir, bin) = (disk.run.join("work").canonicalize().unwrap(), disk.run.join("data/Trash"));
    let item = dir.join("x.jpg");
    let ours = bin.join(format!(".eyecansee-trash-{}-1", item_mark(&item, &item.metadata().unwrap()).unwrap()));
    let after = |days: u64| super::left::copies_of(&dir, &disk.run, &bin, SystemTime::now() + Duration::from_secs(days * 24 * 3600));
    std::fs::remove_file(&item).unwrap();
    put(&ours, PHOTO, date());
    put(&bin.join("files/other.jpg"), PHOTO, date());
    after(0);
    after(6);
    assert!(ours.exists(), "of this week");
    // R02.2: for a week, every folder opened asked the disk about every file of the trash.
    assert_eq!(super::left::TWINS.get(), 0, "the trash gone through for a copy that stays anyway");
    after(8);
    assert!(ours.exists(), "maybe the bytes of a file of the trash");
    std::fs::remove_file(bin.join("files/other.jpg")).unwrap();
    let working = File::open(&ours).unwrap();
    working.lock().unwrap();
    after(8);
    assert!(ours.exists(), "being worked on");
    drop(working);
    after(8);
    assert_eq!(disk.hidden(), Vec::<String>::new());
}

/// The same on a disk that does not say when a file was made, as NTFS through FUSE (R02.3): a whole copy, with the date of
/// its file, and half of one, with that of its last bytes. They stayed for ever.
#[test]
fn an_old_copy_goes_where_the_disk_does_not_say_when_it_was_made() {
    if own_folder("trash::system::copied_tests::an_old_copy_goes_where_the_disk_does_not_say_when_it_was_made") {
        return;
    }
    let disk = Disk::of("fuseblk", PHOTO);
    let (dir, bin) = (disk.run.join("work").canonicalize().unwrap(), disk.run.join("data/Trash"));
    let item = dir.join("x.jpg");
    let ours = bin.join(format!(".eyecansee-trash-{}-1", item_mark(&item, &item.metadata().unwrap()).unwrap()));
    std::fs::remove_file(&item).unwrap();
    super::left::UNBORN.set(true);
    let after = |days: u64| super::left::copies_of(&dir, &disk.run, &bin, SystemTime::now() + Duration::from_secs(days * 24 * 3600));
    for (what, make) in [("whole", &(|| put(&ours, PHOTO, date())) as &dyn Fn()), ("half", &|| std::fs::write(&ours, b"mad").unwrap())] {
        make();
        after(0);
        after(6);
        assert!(ours.exists(), "{what}, of this week");
        after(8);
        assert!(!ours.exists(), "{what}, a week old");
    }
}

/// Not on a disk that is not FAT.
#[test]
fn on_another_disk_a_copy_stays() {
    if own_folder("trash::system::copied_tests::on_another_disk_a_copy_stays") {
        return;
    }
    let disk = Disk::of("ext4", PHOTO);
    let item = disk.run.join("work/x.jpg");
    let ours = format!(".eyecansee-trash-{}-1", item_mark(&item, &item.metadata().unwrap()).unwrap());
    put(&disk.run.join("data/Trash").join(&ours), b"mad", date());
    assert_eq!((disk.opened(), disk.hidden(), steps::taken(&disk.run)), (1, vec![ours], Vec::new()));
}

/// The folder opened over and over while its photos are deleted: none is taken for one cut short.
#[test]
fn the_folder_opened_during_a_deletion() {
    if own_folder("trash::system::copied_tests::the_folder_opened_during_a_deletion") {
        return;
    }
    let disk = Disk::of("vfat", PHOTO);
    let names: Vec<_> = (0..60).map(|n| format!("photo-{n:02}.jpg")).collect();
    std::fs::remove_file(disk.run.join("work/x.jpg")).unwrap();
    names.iter().for_each(|n| put(&disk.run.join("work").join(n), PHOTO, date()));
    let over = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            while !over.load(std::sync::atomic::Ordering::Relaxed) {
                super::left::clear_copies(&disk.run.join("work"));
            }
        });
        let done: Vec<_> = names.iter().map(|n| disk.delete(n)).collect();
        over.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(done.iter().all(Result::is_ok), "{done:?}");
    });
    assert_eq!(held(&disk.run), [names.clone(), names.iter().map(|n| format!("{n}.trashinfo")).collect()]);
    assert!(names.iter().all(|n| disk.whole(n, n) == (false, true)) && disk.hidden().is_empty());
}

/// A measure (K30.7): what a trash of 10,000 files adds to the opening of a folder of its disk, with nothing left to clear.
/// In a folder said to be such a disk: a stick is slower the first time.
#[test]
#[ignore = "a measure: by name"]
fn time_to_look_into_a_full_trash() {
    if own_folder("trash::system::copied_tests::time_to_look_into_a_full_trash") {
        return;
    }
    let disk = Disk::of("vfat", PHOTO);
    let (dir, bin) = (disk.run.join("work"), disk.run.join("data/Trash"));
    let look = || {
        let start = std::time::Instant::now();
        super::left::clear_copies(&dir);
        start.elapsed()
    };
    let empty: Vec<_> = (0..5).map(|_| look()).collect();
    for n in 0..10_000 {
        std::fs::write(bin.join(format!("files/made-up-{n:05}.jpg")), "").unwrap();
        std::fs::write(bin.join(format!("info/made-up-{n:05}.jpg.trashinfo")), "").unwrap();
    }
    let full: Vec<_> = (0..5).map(|_| look()).collect();
    let said = format!("an empty trash {empty:.1?}, one of 10,000 files {full:.1?}\n");
    // A test in a folder of its own shows nothing: a file for who runs it.
    if let Some(out) = std::env::var_os("EYECANSEE_LIVE_OUT") {
        std::fs::write(out, said).unwrap();
    }
}

/// The mark of a file: its place, its size, its date to the 2 seconds FAT keeps.
#[test]
fn the_mark_of_a_file() {
    use super::copied::{mark, marked};
    let dir = std::env::temp_dir().join(format!("eyecansee-fat-mark-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let of = |place: &str, data: &[u8], date| {
        put(&dir.join("f"), data, date);
        mark(Path::new(place), &dir.join("f").metadata().unwrap()).unwrap()
    };
    let one = of("a/x.jpg", PHOTO, date());
    assert_eq!(one, of("a/x.jpg", PHOTO, date() + Duration::from_millis(1990)));
    for other in [of("b/x.jpg", PHOTO, date()), of("a/x.jpg", b"made", date()), of("a/x.jpg", PHOTO, date() + Duration::from_secs(2))] {
        assert_ne!(one, other);
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(marked(&format!(".eyecansee-trash-{one}-12")), Some(one.as_str()));
    for not in [format!(".eyecansee-trash-{one}-"), format!(".eyecansee-trash-{one}"), format!("eyecansee-trash-{one}-1"), format!(".eyecansee-trash-{}-1", &one[1..]), ".eyecansee-new".into()] {
        assert_eq!(marked(&not), None, "{not}");
    }
}
