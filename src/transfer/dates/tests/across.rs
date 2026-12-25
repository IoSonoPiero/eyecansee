//! SPOSD (25/12): what is moved between the two storages of a phone keeps its date, whatever its
//! size, there and back; a copy is made by the phone, as before. On Linux the card is in
//! `/dev/shm`, another disk: there the virtual phone moves a file as a real one does, copied with
//! the time of the move and deleted (on one disk it renames it, and the date would stay anyway).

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

/// A folder of the memory card, on another disk where there is one, taken away when dropped.
struct Card(PathBuf);

impl Card {
    fn new(d: &Places) -> Self {
        let name = d.root.file_name().unwrap().to_string_lossy().into_owned();
        let shm = PathBuf::from("/dev/shm").join(format!("{name}-card"));
        let _ = std::fs::remove_dir_all(&shm);
        let dir = if cfg!(target_os = "linux") && std::fs::create_dir(&shm).is_ok() { shm } else { d.root.join("card") };
        std::fs::create_dir_all(&dir).unwrap();
        Card(dir)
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
        // One disk only: the virtual phone renames what it moves (see above).
        if !cut || card.0.starts_with("/dev/shm") {
            assert!(card.0.join("a.jpg").metadata().unwrap().modified().unwrap() >= began, "cut {cut}");
        }
        if !cut {
            assert_eq!(inner.join("a.jpg").metadata().unwrap().modified().unwrap(), date(then));
        }
    }
}

/// Cancel in the middle: every file is whole in one place only, with its date.
#[test]
fn sposd_cancel_leaves_every_file_in_one_place() {
    let then = DATES[1];
    let mut d = Places::new("sposd-cancel");
    let (inner, card) = (d.root.join("inner"), Card::new(&d));
    let names: Vec<String> = (0..20).map(|n| format!("{n}.jpg")).collect();
    names.iter().for_each(|f| write(&inner.join(f), &bytes(f, 4096), then));
    let phone = d.phone(&[&inner, &card.0], then);
    let p = Progress::default();
    rt().block_on(async {
        let cancel = async {
            while p.files.load(Ordering::Relaxed) == 0 {
                tokio::task::yield_now().await;
            }
            p.cancel.store(true, Ordering::Relaxed);
        };
        let paths: Vec<String> = names.iter().map(|f| format!("Storage 0/{f}")).collect();
        let ((gone, r), ()) = tokio::join!(paste(&phone, &paths, true, "Storage 1/", &p), cancel);
        assert_eq!(r.map_err(|e| e.0), Err("error-cancelled"));
        assert!((1..20).contains(&gone.len()), "{gone:?}");
        for f in &names {
            let moved = gone.contains(&format!("Storage 0/{f}"));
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
