//! SPOSD (25/12): what is moved between the two storages of a phone keeps its date, whatever its
//! size, there and back, and what merges into a folder of the same storage; a copy is made by the
//! phone, as before. The virtual phone moves a file as a real one does, copied with the time of the
//! move and deleted, only between two disks: on one it renames it, and the date would stay anyway.
//! So on Linux the card is in `/dev/shm` (`Card`), and what only two disks tell is not asked elsewhere.

use super::*;

/// The files moved from `up/`: one of 4 KB with its `.xmp`, an empty one, one over the one there,
/// one kept beside it; `sub/` new there and `album/` merged into the one there.
const MOVED: [&str; 6] = ["aa.jpg", "empty.jpg", "old.jpg", "both.jpg", "sub/", "album/"];
/// Each file moved and what it is called there.
const PAIRS: [(&str, &str); 9] = [
    ("aa.jpg", "aa.jpg"),
    ("aa.jpg.xmp", "aa.jpg.xmp"),
    ("empty.jpg", "empty.jpg"),
    ("old.jpg", "old.jpg"),
    ("both.jpg", "both (2).jpg"),
    ("sub/b.jpg", "sub/b.jpg"),
    ("sub/in/c.jpg", "sub/in/c.jpg"),
    ("album/new.jpg", "album/new.jpg"),
    ("album/old.jpg", "album/old.jpg"),
];

/// A folder of the memory card, on Linux on another disk than the rest, taken away when dropped.
struct Card(PathBuf);

impl Card {
    fn new(d: &Places) -> Self {
        let name = d.root.file_name().unwrap().to_string_lossy().into_owned();
        let dir = if cfg!(target_os = "linux") { PathBuf::from("/dev/shm").join(format!("{name}-card")) } else { d.root.join("card") };
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let card = Card(dir);
        #[cfg(target_os = "linux")]
        {
            use std::os::linux::fs::MetadataExt;
            let disk = |dir: &Path| dir.metadata().unwrap().st_dev();
            assert_ne!(disk(&card.0), disk(&d.root), "the card has to be on another disk, or these tests prove nothing: point TMPDIR to a folder that is not on the one of /dev/shm");
        }
        card
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Made-up bytes, told apart by `f`; `size` of them.
fn bytes(f: &str, size: usize) -> Vec<u8> {
    f.bytes().cycle().take(size).collect()
}

fn write(file: &Path, data: &[u8], then: i64) {
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, data).unwrap();
    crate::source::set_modified(file, date(then)).unwrap();
}

/// `paths` pasted from a place of `phone` into its folder `dir`, as the app does it.
async fn paste(phone: &Store, paths: &[String], cut: bool, dir: &str, p: &Progress) -> (Vec<String>, Result<(), crate::source::Error>) {
    let answer = |p: &String| (p.clone(), if p.ends_with("both.jpg") { Choice::KeepBoth } else { Choice::Replace });
    let clip = Clip { op: phone.clone(), base: "test-sposd://".into(), paths: paths.to_vec(), cut, text: String::new() };
    run(&clip, phone, "test-sposd://", dir, &paths.iter().map(answer).collect(), p).await
}

/// The modification date the phone gives of `path`.
async fn dated(phone: &Store, path: &str) -> Option<i64> {
    crate::human::parse_modified(&phone.stamp(path).await.unwrap().modified).map(|t| t.as_second())
}

/// Small files, both ways: whole, with their dates, none left where they were, all counted.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "only between two disks does the virtual phone lose the date; one is sure to be there on Linux")]
fn sposd_small_files_moved_across_keep_their_dates() {
    for (then, back) in DATES.into_iter().flat_map(|then| [(then, false), (then, true)]) {
        let mut d = Places::new(&format!("sposd-small-{then}-{back}"));
        let (inner, card) = (d.root.join("inner"), Card::new(&d));
        std::fs::create_dir(&inner).unwrap();
        let phone = d.phone(&[&inner, &card.0], then);
        let (a, b, from, to) = if back { (&card.0, &inner, "Storage 1/up/", "Storage 0/there/") } else { (&inner, &card.0, "Storage 0/up/", "Storage 1/there/") };
        let size = |f: &str| if f.starts_with("empty") { 0 } else { 4096 };
        PAIRS.iter().for_each(|(f, _)| write(&a.join("up").join(f), &bytes(f, size(f)), then));
        for f in ["old.jpg", "both.jpg", "album/old.jpg", "album/stays.jpg"] {
            write(&b.join("there").join(f), b"theirs, another length", 1_600_000_000);
        }
        let p = Progress::default();
        rt().block_on(async {
            let paths = MOVED.map(|f| format!("{from}{f}"));
            let (gone, r) = paste(&phone, &paths, true, to, &p).await;
            assert_eq!((r, p.failed.lock().unwrap().len(), gone.len()), (Ok(()), 0, MOVED.len()), "{gone:?}");
            // Through this computer, not by the phone.
            for f in MOVED.iter().filter(|f| !f.ends_with('/')) {
                assert!(p.last.size(&format!("{from}{f}")).is_some(), "{f} moved by the phone, back {back}");
            }
            for (_, f) in PAIRS {
                assert_eq!(dated(&phone, &format!("{to}{f}")).await, Some(then), "{f}, back {back}");
            }
        });
        for (f, there) in PAIRS {
            assert_eq!(std::fs::read(b.join("there").join(there)).unwrap(), bytes(f, size(f)), "{there}");
        }
        assert_eq!(std::fs::read(b.join("there/both.jpg")).unwrap(), b"theirs, another length");
        assert_eq!(std::fs::read(b.join("there/album/stays.jpg")).unwrap(), b"theirs, another length");
        assert_eq!(std::fs::read_dir(a.join("up")).unwrap().count(), 0, "originals left");
        let (files, done, total) = p.counted();
        assert_eq!((files, done), (8, total), "the .xmp is not a file more");
        assert_eq!((p.files_total.load(Ordering::Relaxed), p.kept.load(Ordering::Relaxed)), (8, 0));
    }
}

/// 4 KB and 40 MB moved to the card and then back, which is what undoes it: a phone has no Undo.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "only between two disks does the virtual phone lose the date; one is sure to be there on Linux")]
fn sposd_there_and_back() {
    let then = DATES[0];
    let mut d = Places::new("sposd-back");
    let (inner, card) = (d.root.join("inner"), Card::new(&d));
    let files = [("small.jpg", 4096), ("small.jpg.xmp", 300), ("big.dng", 40 << 20), ("big.dng.xmp", 300)];
    files.iter().for_each(|(f, size)| write(&inner.join("up").join(f), &bytes(f, *size), then));
    let phone = d.phone(&[&inner, &card.0], then);
    let ways = [("Storage 0/up/", "Storage 1/", &card.0), ("Storage 1/", "Storage 0/up/", &inner.join("up"))];
    rt().block_on(async {
        for (from, to, there) in ways {
            let (gone, r) = paste(&phone, &["small.jpg", "big.dng"].map(|f| format!("{from}{f}")), true, to, &Progress::default()).await;
            assert_eq!((r, gone.len()), (Ok(()), 2));
            for (f, size) in files {
                assert_eq!(dated(&phone, &format!("{to}{f}")).await, Some(then), "{f} in {to}");
                assert!(std::fs::read(there.join(f)).unwrap() == bytes(f, size), "{f} in {to} is another file");
                assert!(!phone.exists(&format!("{from}{f}")).await, "{f} left in {from}");
            }
        }
    });
}

/// A copy is the phone's, with the time of the copy, and so is the move of a file it gives no date of.
#[test]
fn sposd_a_copy_and_a_file_without_a_date_stay_the_phones() {
    let began = SystemTime::now() - std::time::Duration::from_secs(5);
    for (then, cut) in [(DATES[0], false), (0, true)] {
        let mut d = Places::new(&format!("sposd-phone-{cut}"));
        let (inner, card) = (d.root.join("inner"), Card::new(&d));
        write(&inner.join("a.jpg"), &bytes("a", 4096), then);
        let phone = d.phone(&[&inner, &card.0], then);
        let p = Progress::default();
        let (_, r) = rt().block_on(paste(&phone, &["Storage 0/a.jpg".into()], cut, "Storage 1/", &p));
        assert_eq!((r, inner.join("a.jpg").exists()), (Ok(()), !cut));
        assert_eq!(std::fs::read(card.0.join("a.jpg")).unwrap(), bytes("a", 4096));
        assert!(p.last.size("Storage 0/a.jpg").is_none(), "through this computer, cut {cut}");
        // One disk only: the virtual phone renames what it moves (see above).
        if !cut || cfg!(target_os = "linux") {
            assert!(card.0.join("a.jpg").metadata().unwrap().modified().unwrap() >= began, "cut {cut}");
        }
        if !cut {
            assert_eq!(inner.join("a.jpg").metadata().unwrap().modified().unwrap(), date(then));
        }
    }
}

/// Cancel while the third file is written: it is finished and moved, as when the phone moves it, and
/// the others are whole where they were, each with its date.
#[test]
fn sposd_cancel_leaves_every_file_in_one_place() {
    let then = DATES[1];
    let mut d = Places::new("sposd-cancel");
    let (inner, card) = (d.root.join("inner"), Card::new(&d));
    let names = ["sposd-0.jpg", "sposd-1.jpg", "sposd-2.jpg", "sposd-3.jpg", "sposd-4.jpg"];
    names.iter().for_each(|f| write(&inner.join(f), &bytes(f, 4096), then));
    let phone = d.phone(&[&inner, &card.0], then);
    let p = Progress::default();
    let cancel = p.cancel.clone();
    crate::source::arrived::LATE.lock().unwrap().push(("Storage 1/sposd-2.jpg".into(), Box::new(move || cancel.store(true, Ordering::Relaxed))));
    rt().block_on(async {
        let (gone, r) = paste(&phone, &names.map(|f| format!("Storage 0/{f}")), true, "Storage 1/", &p).await;
        assert_eq!((r.map_err(|e| e.0), gone.len()), (Err("error-cancelled"), 3));
        for (i, f) in names.iter().enumerate() {
            let moved = i < 3;
            assert_eq!(p.last.size(&format!("Storage 0/{f}")).is_some(), moved, "{f}: through this computer, if at all");
            assert_eq!((inner.join(f).exists(), card.0.join(f).exists()), (!moved, moved), "{f}");
            assert_eq!(std::fs::read(if moved { &card.0 } else { &inner }.join(f)).unwrap(), bytes(f, 4096), "{f}");
            assert_eq!(dated(&phone, &format!("Storage {}/{f}", u8::from(moved))).await, Some(then), "{f}");
        }
    });
}

/// A copy cut short on the phone is not one: the original stays, and nothing under its name there.
#[test]
fn sposd_a_copy_not_whole_keeps_its_original() {
    let then = DATES[0];
    let mut d = Places::new("sposd-not-whole");
    let (inner, card) = (d.root.join("inner"), Card::new(&d));
    for f in ["sposd-cut.jpg", "sposd-good.jpg"] {
        write(&inner.join(f), &bytes(f, 4096), then);
    }
    let phone = d.phone(&[&inner, &card.0], then);
    let cut = card.0.join("sposd-cut.jpg");
    let late = move || std::fs::OpenOptions::new().write(true).open(cut).unwrap().set_len(2).unwrap();
    crate::source::arrived::LATE.lock().unwrap().push(("Storage 1/sposd-cut.jpg".into(), Box::new(late)));
    let p = Progress::default();
    let (gone, r) = rt().block_on(paste(&phone, &["Storage 0/sposd-cut.jpg".into(), "Storage 0/sposd-good.jpg".into()], true, "Storage 1/", &p));
    assert_eq!((r, gone), (Ok(()), vec!["Storage 0/sposd-good.jpg".to_string()]));
    assert_eq!(p.failed.lock().unwrap()[0].1.0, crate::source::arrived::NOT_WHOLE);
    assert_eq!(std::fs::read(inner.join("sposd-cut.jpg")).unwrap(), bytes("sposd-cut.jpg", 4096));
    assert!(!card.0.join("sposd-cut.jpg").exists() && card.0.join("sposd-good.jpg").exists());
}

/// The photos of `album/`, merged into the one there of the same storage: `aa.jpg` with its `.xmp`,
/// one over the one there, one below in a folder that is there and one in a new one.
const ALBUM: [&str; 5] = ["aa.jpg", "aa.jpg.xmp", "old.jpg", "in/b.jpg", "new/c.jpg"];

/// `up/album/` moved onto `there/album/` of the same storage, `refused` a file the phone does not
/// move. The phone's folder, and what the paste came to.
fn merged(what: &str, refused: Option<&'static str>, then: impl FnOnce(&Path, &Store, (Vec<String>, Result<(), crate::source::Error>), &Progress)) {
    let mut d = Places::new(&format!("sposd-merge-{what}"));
    let inner = d.root.join("inner");
    ALBUM.iter().for_each(|f| write(&inner.join("up/album").join(f), &bytes(f, 4096), DATES[0]));
    for f in ["old.jpg", "in/stays.jpg"] {
        write(&inner.join("there/album").join(f), b"theirs, another length", 1_600_000_000);
    }
    let phone = d.phone(&[&inner], DATES[0]);
    let p = Progress::default();
    crate::mtp::NOT_MOVED.set(refused);
    let done = rt().block_on(paste(&phone, &["Storage 0/up/album/".into()], true, "Storage 0/there/", &p));
    crate::mtp::NOT_MOVED.set(None);
    then(&inner, &phone, done, &p);
}

/// D380: a folder merged into one of the same storage: every file whole, with its date, moved by the
/// phone or, where it does not move one, through this computer.
#[test]
fn sposd_a_merge_inside_one_storage_keeps_the_dates() {
    for (what, refused) in [("moved", None), ("refused", Some(".jpg")), ("one", Some("old.jpg"))] {
        merged(what, refused, |inner, phone, (gone, r), p| {
            assert_eq!((r, gone, p.failed.lock().unwrap().len()), (Ok(()), vec!["Storage 0/up/album/".to_string()], 0), "{what}");
            for f in ALBUM {
                assert_eq!(std::fs::read(inner.join("there/album").join(f)).unwrap(), bytes(f, 4096), "{what}, {f}");
                assert_eq!(rt().block_on(dated(phone, &format!("Storage 0/there/album/{f}"))), Some(DATES[0]), "{what}, {f}");
            }
            assert_eq!(std::fs::read(inner.join("there/album/in/stays.jpg")).unwrap(), b"theirs, another length");
            // Nothing hidden left beside them, and nothing where they were.
            let count = |dir: &str| std::fs::read_dir(inner.join(dir)).unwrap().count();
            assert_eq!((count("there/album"), count("there/album/in"), count("up")), (5, 2, 0), "{what}");
            let (files, done, total) = p.counted();
            assert_eq!((files, done, p.kept.load(Ordering::Relaxed)), (ALBUM.len(), total, 0), "{what}");
            // The `.xmp` as its photo.
            let moved = if refused.is_none() { 5 } else if what == "one" { 4 } else { 0 };
            assert_eq!(p.in_place.lock().unwrap().len(), moved, "{what}");
        });
    }
}

/// D380: Cancel while the phone moves the third file of such a merge: the three are moved, and said so;
/// the others are where they were.
#[test]
fn sposd_a_merge_cancelled_says_moved_what_went() {
    let mut d = Places::new("sposd-merge-cancel");
    let inner = d.root.join("inner");
    let names = ["0.jpg", "1.jpg", "2.jpg", "3.jpg", "4.jpg"];
    names.iter().for_each(|f| write(&inner.join("up/album").join(f), &bytes(f, 4096), DATES[0]));
    std::fs::create_dir_all(inner.join("there/album")).unwrap();
    let phone = d.phone(&[&inner], DATES[0]);
    let p = Progress::default();
    let (cancel, mut left) = (p.cancel.clone(), 3);
    crate::aside_back::tests::at_each_step(Some(Box::new(move || {
        left -= 1;
        cancel.fetch_or(left == 0, Ordering::Relaxed);
    })));
    let (gone, r) = rt().block_on(paste(&phone, &["Storage 0/up/album/".into()], true, "Storage 0/there/", &p));
    crate::aside_back::tests::at_each_step(None);
    let there = |dir: &str| names.iter().filter(|f| inner.join(dir).join(f).exists()).count();
    assert_eq!((there("there/album"), there("up/album"), gone.len()), (3, 2, 0));
    assert_eq!((p.files.load(Ordering::Relaxed), p.kept.load(Ordering::Relaxed)), (3, 0));
    assert_eq!(r.as_ref().map_err(|e| e.0), Err("error-cancelled"));
    // No window for a move cancelled, only the count where more jobs are told.
    let (i18n, to) = (crate::i18n::I18n::new("en"), ["Made-up", "/made-up/"]);
    assert!(crate::transfer_end::transfer_notice(&i18n, true, to, &r, &p).is_none());
    assert_eq!(crate::transfer_end::quiet_copy(&i18n, true, to, &r, &p).copy, "3 of 5 files moved to /made-up/ before you cancelled.");
}

/// The names in `dir`, in their order.
fn all_in(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// Three photos, each with its `.xmp`, the last under the name Adobe gives it.
const COUPLES: [&str; 6] = ["0.jpg", "0.jpg.xmp", "1.jpg", "1.jpg.xmp", "2.jpg", "2.xmp"];

/// D380: Cancel while the phone moves the first photo of such a merge: its `.xmp` goes with it, and
/// the others stay two by two.
#[test]
fn sposd_a_merge_cancelled_never_parts_a_photo_from_its_xmp() {
    let mut d = Places::new("sposd-merge-couples");
    let inner = d.root.join("inner");
    COUPLES.iter().for_each(|f| write(&inner.join("up/album").join(f), &bytes(f, 4096), DATES[0]));
    std::fs::create_dir_all(inner.join("there/album")).unwrap();
    let phone = d.phone(&[&inner], DATES[0]);
    let p = Progress::default();
    let cancel = p.cancel.clone();
    crate::aside_back::tests::at_each_step(Some(Box::new(move || cancel.store(true, Ordering::Relaxed))));
    let (gone, r) = rt().block_on(paste(&phone, &["Storage 0/up/album/".into()], true, "Storage 0/there/", &p));
    crate::aside_back::tests::at_each_step(None);
    assert_eq!((r.map_err(|e| e.0), gone.len()), (Err("error-cancelled"), 0));
    let (went, stayed) = (all_in(&inner.join("there/album")), all_in(&inner.join("up/album")));
    // Whichever the phone lists first.
    let couple = COUPLES.chunks(2).find(|c| went == **c);
    assert!(couple.is_some(), "there: {went:?}, still here: {stayed:?}");
    assert_eq!(stayed, COUPLES.iter().map(|f| f.to_string()).filter(|f| !went.contains(f)).collect::<Vec<_>>());
    assert_eq!((p.files.load(Ordering::Relaxed), p.kept.load(Ordering::Relaxed)), (2, 0));
}

/// D380: photos the phone does not move are only copied until the whole folder is: so are their
/// `.xmp`, and after Cancel every original is still there, two by two.
#[test]
fn sposd_a_merge_cancelled_keeps_the_xmp_of_a_photo_only_copied() {
    let mut d = Places::new("sposd-merge-copied");
    let inner = d.root.join("inner");
    let names = ["sposd-k0.jpg", "sposd-k0.jpg.xmp", "sposd-k1.jpg", "sposd-k1.jpg.xmp"];
    names.iter().for_each(|f| write(&inner.join("up/album").join(f), &bytes(f, 4096), DATES[0]));
    std::fs::create_dir_all(inner.join("there/album")).unwrap();
    let phone = d.phone(&[&inner], DATES[0]);
    let p = Progress::default();
    // Cancel once the second photo is there, whichever it is.
    let seen = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    for f in [names[0], names[2]] {
        let (cancel, seen) = (p.cancel.clone(), seen.clone());
        let late = move || cancel.store(seen.fetch_add(1, Ordering::Relaxed) == 1, Ordering::Relaxed);
        crate::source::arrived::LATE.lock().unwrap().push((format!("Storage 0/there/album/{f}").into(), Box::new(late)));
    }
    crate::mtp::NOT_MOVED.set(Some(".jpg"));
    let (gone, r) = rt().block_on(paste(&phone, &["Storage 0/up/album/".into()], true, "Storage 0/there/", &p));
    crate::mtp::NOT_MOVED.set(None);
    assert_eq!((r.map_err(|e| e.0), gone.len()), (Err("error-cancelled"), 0));
    assert_eq!(all_in(&inner.join("up/album")), names, "an .xmp gone without its photo");
    assert_eq!(p.files.load(Ordering::Relaxed), p.kept.load(Ordering::Relaxed), "copied, not moved");
}

/// Three photos, each with its `.xmp`, the last under the name Adobe gives it. In no other test:
/// `LATE` is of all of them.
const ACROSS: [&str; 6] = ["unicop-0.jpg", "unicop-0.jpg.xmp", "unicop-1.jpg", "unicop-1.jpg.xmp", "unicop-2.jpg", "unicop-2.xmp"];
const THEIRS: &str = "unicop-theirs.jpg";

/// `up/album/`, with `ACROSS`, moved to the other storage, where `album/` is there with a file of its
/// own (`merges`) or not, and cancelled as soon as one of its files, whichever, has arrived. `then`
/// gets the two folders `album`, the phone, what the paste came to and its progress.
fn cancelled_across(what: &str, merges: bool, then: impl FnOnce([&Path; 2], &Store, (Vec<String>, Result<(), crate::source::Error>), &Progress)) {
    let mut d = Places::new(&format!("unicop-{what}-{merges}"));
    let (inner, card) = (d.root.join("inner"), Card::new(&d));
    // Each `.xmp` made before its photo: so a folder of btrfs or ext4 may list them, and the phone.
    ACROSS.iter().rev().for_each(|f| write(&inner.join("up/album").join(f), &bytes(f, 4096), DATES[0]));
    std::fs::create_dir_all(card.0.join("there")).unwrap();
    if merges {
        write(&card.0.join("there/album").join(THEIRS), b"theirs, another length", 1_600_000_000);
    }
    let phone = d.phone(&[&inner, &card.0], DATES[0]);
    let p = Progress::default();
    for f in ACROSS {
        let cancel = p.cancel.clone();
        crate::source::arrived::LATE.lock().unwrap().push((format!("Storage 1/there/album/{f}").into(), Box::new(move || cancel.store(true, Ordering::Relaxed))));
    }
    let done = rt().block_on(paste(&phone, &["Storage 0/up/album/".into()], true, "Storage 1/there/", &p));
    // Those of the files that did not arrive.
    crate::source::arrived::LATE.lock().unwrap().retain(|(file, _)| !file.starts_with("Storage 1/there/album") || !ACROSS.iter().any(|f| file.ends_with(f)));
    then([&inner.join("up/album"), &card.0.join("there/album")], &phone, done, &p);
}

/// Cancel while a folder goes to the other storage, merged into one there or new: the photo that
/// arrived has its `.xmp` there, whatever the order the phone lists them in, and every original stays.
#[test]
fn unicop_a_folder_cancelled_across_never_parts_a_photo_from_its_xmp() {
    for merges in [true, false] {
        cancelled_across("cancel", merges, |[here, there], _, (gone, r), p| {
            assert_eq!((r.map_err(|e| e.0), gone.len()), (Err("error-cancelled"), 0), "merges {merges}");
            assert_eq!(all_in(here), ACROSS, "merges {merges}");
            let mut went = all_in(there);
            assert_eq!(went.iter().any(|f| f == THEIRS), merges);
            went.retain(|f| f != THEIRS);
            assert!(ACROSS.chunks(2).any(|couple| went == *couple), "merges {merges}, there: {went:?}");
            assert_eq!((p.files.load(Ordering::Relaxed), p.kept.load(Ordering::Relaxed)), (2, 2), "copied, not moved");
        });
    }
}

/// The same move asked again after that Cancel, answered Merge to its only question: everything is
/// there once, whole, with its date, and nothing where it was.
#[test]
fn unicop_the_same_merge_after_a_cancel_puts_all_together() {
    for merges in [true, false] {
        cancelled_across("again", merges, |[here, there], phone, _, _| {
            let paths = ["Storage 0/up/album/".to_string()];
            let clip = Clip { op: phone.clone(), base: "test-sposd://".into(), paths: paths.to_vec(), cut: true, text: String::new() };
            let p = Progress::default();
            let (asked, (gone, r)) = rt().block_on(async {
                let asked = crate::transfer::conflicts(&clip, phone, "test-sposd://", "Storage 1/there/").await.unwrap();
                (asked, paste(phone, &paths, true, "Storage 1/there/", &p).await)
            });
            assert_eq!(asked.iter().map(|(src, _)| src.as_str()).collect::<Vec<_>>(), paths, "merges {merges}");
            assert_eq!((r, gone, p.failed.lock().unwrap().len(), p.kept.load(Ordering::Relaxed)), (Ok(()), paths.to_vec(), 0, 0), "merges {merges}");
            let all: Vec<&str> = ACROSS.into_iter().chain(merges.then_some(THEIRS)).collect();
            assert_eq!(all_in(there), all, "merges {merges}");
            for f in ACROSS {
                assert_eq!(std::fs::read(there.join(f)).unwrap(), bytes(f, 4096), "{f}, merges {merges}");
                assert_eq!(rt().block_on(dated(phone, &format!("Storage 1/there/album/{f}"))), Some(DATES[0]), "{f}, merges {merges}");
            }
            if merges {
                assert_eq!(std::fs::read(there.join(THEIRS)).unwrap(), b"theirs, another length");
            }
            assert!(!here.exists(), "merges {merges}");
        });
    }
}

/// Cancel while a photo is written to the other storage: its `.xmp` goes after it, and a small one is
/// moved, a big one only copied, its original there with its `.xmp`. The photo after them stays with its own.
#[test]
fn sposd_cancel_never_parts_a_photo_from_its_xmp() {
    for size in [4096, 33 << 20] {
        let mut d = Places::new(&format!("sposd-couples-{size}"));
        let (inner, card) = (d.root.join("inner"), Card::new(&d));
        for (f, size) in [("sposd-p.jpg", size), ("sposd-p.jpg.xmp", 300), ("sposd-q.jpg", 4096), ("sposd-q.jpg.xmp", 300)] {
            write(&inner.join(f), &bytes(f, size), DATES[0]);
        }
        let phone = d.phone(&[&inner, &card.0], DATES[0]);
        let p = Progress::default();
        let cancel = p.cancel.clone();
        if size < crate::transfer::through_pc::BIG as usize {
            crate::source::arrived::LATE.lock().unwrap().push(("Storage 1/sposd-p.jpg".into(), Box::new(move || cancel.store(true, Ordering::Relaxed))));
        }
        let paths = ["sposd-p.jpg", "sposd-q.jpg"].map(|f| format!("Storage 0/{f}"));
        let (gone, r) = rt().block_on(async {
            let mut pasting = std::pin::pin!(paste(&phone, &paths, true, "Storage 1/", &p));
            // A big one: once it is being written, which Cancel waits for.
            tokio::select! {
                biased;
                () = async { while !matches!(*p.staging.lock().unwrap(), Some(crate::transfer::through_pc::Staging::Writing(_))) { tokio::task::yield_now().await } } => p.cancel.store(true, Ordering::Relaxed),
                done = &mut pasting => return done,
            }
            pasting.await
        });
        let all = ["sposd-p.jpg", "sposd-p.jpg.xmp", "sposd-q.jpg", "sposd-q.jpg.xmp"];
        let small = size < crate::transfer::through_pc::BIG as usize;
        let (went, there, here, kept) = if small { (&paths[..1], &all[..2], &all[2..], 0) } else { (&paths[..0], &all[..2], &all[..], 1) };
        assert_eq!((r.map_err(|e| e.0), &gone[..]), (Err("error-cancelled"), went), "{size}");
        assert_eq!((all_in(&card.0), all_in(&inner)), (there.iter().map(|f| f.to_string()).collect(), here.iter().map(|f| f.to_string()).collect()), "{size}");
        assert_eq!((p.files.load(Ordering::Relaxed), p.kept.load(Ordering::Relaxed)), (1, kept), "{size}");
    }
}

/// A photo alone the phone does not move inside one storage goes through this computer with its
/// `.xmp`, and both keep their date.
#[test]
fn sposd_a_photo_the_phone_does_not_move_keeps_its_date() {
    let mut d = Places::new("sposd-alone");
    let inner = d.root.join("inner");
    let names = ["a.jpg", "a.jpg.xmp"];
    names.iter().for_each(|f| write(&inner.join("up").join(f), &bytes(f, 4096), DATES[0]));
    std::fs::create_dir_all(inner.join("there")).unwrap();
    let phone = d.phone(&[&inner], DATES[0]);
    crate::mtp::NOT_MOVED.set(Some("a.jpg"));
    let (gone, r) = rt().block_on(paste(&phone, &["Storage 0/up/a.jpg".into()], true, "Storage 0/there/", &Progress::default()));
    crate::mtp::NOT_MOVED.set(None);
    assert_eq!((r, gone.len(), all_in(&inner.join("up")).len()), (Ok(()), 1, 0));
    for f in names {
        assert_eq!(std::fs::read(inner.join("there").join(f)).unwrap(), bytes(f, 4096), "{f}");
        assert_eq!(rt().block_on(dated(&phone, &format!("Storage 0/there/{f}"))), Some(DATES[0]), "{f}");
    }
}

/// D380: a photo that stays keeps its `.xmp`, which is told with it; the others go.
#[test]
fn sposd_a_merge_leaves_the_xmp_with_its_photo() {
    // Not moved by the phone, and its copy through this computer is cut short there.
    let mut d = Places::new("sposd-merge-xmp");
    let inner = d.root.join("inner");
    for f in ["sposd-x.jpg", "sposd-x.jpg.xmp", "z.jpg", "z.jpg.xmp"] {
        write(&inner.join("up/album").join(f), &bytes(f, 4096), DATES[0]);
    }
    std::fs::create_dir_all(inner.join("there/album")).unwrap();
    let phone = d.phone(&[&inner], DATES[0]);
    let cut = inner.join("there/album/sposd-x.jpg");
    let late = move || std::fs::OpenOptions::new().write(true).open(cut).unwrap().set_len(2).unwrap();
    crate::source::arrived::LATE.lock().unwrap().push(("Storage 0/there/album/sposd-x.jpg".into(), Box::new(late)));
    let p = Progress::default();
    crate::mtp::NOT_MOVED.set(Some("sposd-x.jpg"));
    let (gone, r) = rt().block_on(paste(&phone, &["Storage 0/up/album/".into()], true, "Storage 0/there/", &p));
    crate::mtp::NOT_MOVED.set(None);
    assert_eq!((r, gone.len(), p.kept.load(Ordering::Relaxed)), (Ok(()), 0, 0));
    assert_eq!((all_in(&inner.join("up/album")), all_in(&inner.join("there/album"))), (vec!["sposd-x.jpg".into(), "sposd-x.jpg.xmp".into()], vec!["z.jpg".into(), "z.jpg.xmp".into()]));
    let failed: Vec<String> = p.failed.lock().unwrap().iter().map(|(f, _)| crate::source::name(f).to_string()).collect();
    assert_eq!((failed, p.left.lock().unwrap().len()), (vec!["sposd-x.jpg".to_string(), "sposd-x.jpg.xmp".to_string()], 0));
}
