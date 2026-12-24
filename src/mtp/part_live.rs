//! The hidden names of a phone (`part`, MT62) on a real one: a file copied in windows, a name the
//! phone refuses, two saves one after the other, a rest found again; and a name with a dot at its
//! end next to the one without it (D319). Every name and byte is made up. Not run by `cargo test` (`#[ignore]`), each by its name, the phone not mounted by the
//! desktop:
//!
//! `EYECANSEE_MTP=<serial> [EYECANSEE_MTP_STORAGE=<n>] [EYECANSEE_MTP_DIR=<folder>] cargo test mt62_part_left_live -- --ignored --nocapture`
//!
//! Each works in a new folder of its own, `EyeCanSee-<test>-test/`, in `EYECANSEE_MTP_DIR` (a
//! folder that is there, with the final "/"; default `DCIM/`) of the storage
//! `EYECANSEE_MTP_STORAGE` (0, the first, or 1, the memory card), and deletes only that at the
//! end. `mt62_live_checks_on_the_virtual_phone` runs the same checks on mtp-rs's virtual phone.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use ring::digest::{Context, SHA256};

use super::paced_tests::{Virtual, redmi, then};
use super::sd_live::{hex, made, read_back};
use super::{Error, NAME_REFUSED, Phone};
use crate::source::{Deletion, Listing, Store, TRASH_DIR};

const MIB: u64 = 1 << 20;
/// Several windows, and big enough for mtp-rs to ask whether windows keep dates.
const BIG: u64 = 48 * MIB;

/// `check` in a session of its own with the phone, as EyeCanSee opened anew.
fn session<R>(serial: &str, check: impl AsyncFnOnce(&Phone) -> R) -> R {
    tokio::runtime::Runtime::new().unwrap().block_on(async { check(&Phone::new(serial)).await })
}

/// Where a check works: a phone, one of its storages and a folder of it that is there, with the
/// final "/"; `real`: not mtp-rs's virtual phone.
struct At {
    serial: String,
    storage: usize,
    under: String,
    real: bool,
}

impl At {
    /// The real phone `EYECANSEE_MTP`, in `EYECANSEE_MTP_DIR` of its storage `EYECANSEE_MTP_STORAGE`.
    /// Only the checks on a real phone read them: set for those, they are not for `cargo test`.
    fn real() -> Self {
        let storage = std::env::var("EYECANSEE_MTP_STORAGE").map_or(0, |n| n.parse().expect("EYECANSEE_MTP_STORAGE: a number"));
        let under = std::env::var("EYECANSEE_MTP_DIR").unwrap_or_else(|_| "DCIM/".to_string());
        At { serial: std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set"), storage, under, real: true }
    }
}

/// `check` on a new folder of the phone, deleted at the end, passed or not.
fn in_a_folder(at: &At, test: &str, check: impl FnOnce(&str)) {
    let serial = at.serial.as_str();
    let dir = session(serial, async |phone| {
        let dir = format!("{}{}EyeCanSee-{test}-test/", phone.list("").await.unwrap().dirs[at.storage], at.under);
        assert!(!phone.taken(&dir).await.unwrap(), "{dir} already exists");
        phone.create_dir(&dir).await.unwrap();
        dir
    });
    println!("{test}: {dir}");
    let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(&dir)));
    let deleted = session(serial, async |phone| phone.delete(&dir).await);
    println!("{dir} deleted: {deleted:?}");
    checked.unwrap_or_else(|e| std::panic::resume_unwind(e));
    deleted.unwrap();
}

/// The names in `dir` as the phone gives them, hidden ones too.
async fn names(phone: &Phone, dir: &str) -> Vec<String> {
    let mut names: Vec<String> = phone.names(dir).await.unwrap().into_iter().collect();
    names.sort();
    names
}

/// `BIG` made-up bytes written as `path`: what came of it, the MiB asked for, their SHA-256.
async fn send(phone: &Phone, path: &str, date: Option<std::time::SystemTime>) -> (Result<(), Error>, usize, String) {
    let (hash, asked) = (Arc::new(Mutex::new(Context::new(&SHA256))), AtomicUsize::new(0));
    let data = made(BIG, hash.clone(), std::time::Instant::now()).then(|chunk| {
        asked.fetch_add(1, Ordering::Relaxed);
        // The virtual phone never waits: the listings of `while_listed` get their go here.
        tokio::task::yield_now().map(|()| chunk)
    });
    let sent = phone.upload(path, BIG, date, Box::pin(data)).await;
    let hash = hash.lock().unwrap().clone();
    (sent, asked.load(Ordering::Relaxed), hex(hash.finish()))
}

/// `work` done while `dir` is listed again and again: what came of it, and the listings.
async fn while_listed<R>(phone: &Phone, dir: &str, work: impl Future<Output = R>) -> (R, Vec<Listing>) {
    let over = AtomicBool::new(false);
    let work = work.inspect(|_| over.store(true, Ordering::Relaxed));
    let lists = async {
        let mut lists = Vec::new();
        while !over.load(Ordering::Relaxed) {
            lists.push(phone.list(dir).await.unwrap());
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        lists
    };
    tokio::join!(work, lists)
}

/// A file copied, without a date (always in windows) and with one (in windows if the phone keeps
/// it so), its folder listed meanwhile: seen under its name only once whole, then read back the
/// same, nothing hidden left.
fn copied(at: &At) {
    let serial = at.serial.as_str();
    in_a_folder(at, "copied", |dir| {
        session(serial, async |phone| {
            for (name, date) in [("undated.mp4", None), ("dated.mp4", Some(then()))] {
                let path = format!("{dir}{name}");
                let ((sent, _, hash), lists) = while_listed(phone, dir, send(phone, &path, date)).await;
                let hidden = lists.iter().filter(|l| l.unseen.iter().any(|n| super::part::is_part(n))).count();
                println!("{name}: {sent:?}, {} listings meanwhile, {hidden} with its hidden name", lists.len());
                assert_eq!(sent, Ok(()), "{name}");
                assert!(hidden > 0 || date.is_some() || cfg!(windows), "{name}: never seen under a hidden name");
                let early: Vec<u64> = lists.iter().flat_map(|l| &l.files).filter(|f| f.path == path && f.size != BIG).map(|f| f.size).collect();
                assert!(early.is_empty(), "{name}: under its name with {early:?} bytes of {BIG}");
                assert_eq!(read_back(phone, &path).await, (BIG, hash), "{name}: read back");
            }
            assert_eq!(names(phone, dir).await, ["dated.mp4", "undated.mp4"], "nothing hidden left");
        });
    });
}

/// Names the phone may refuse, each for a file of several windows: one of more bytes than a disk
/// of Android takes (256, in 130 characters), and one with a character Android writes in no
/// file's name. Refused, it is by its name (`NAME_REFUSED`) before any byte of the file is asked
/// for, and nothing is left; taken (the virtual phone, a folder of Linux, takes the "?"), the file
/// is there whole. After each a file with an ordinary name goes: refused with the bytes of the
/// file on their way, a Redmi Note 9 Pro answered nothing more (24/12). Then a name with a dot at
/// its end, which a memory card writes over the file named without it: "already exists", and
/// the file there stays as it was.
fn refused(at: &At) {
    let serial = at.serial.as_str();
    in_a_folder(at, "refused", |dir| {
        session(serial, async |phone| {
            let long = format!("{}.mp4", "\u{e8}".repeat(126));
            let mut there = Vec::new();
            for name in [&long, "ordinary.mp4", "what?.mp4", "ordinary 2.mp4"] {
                let t = std::time::Instant::now();
                let (sent, asked, hash) = send(phone, &format!("{dir}{name}"), None).await;
                println!("{name}: {sent:?}, {asked} MiB of {} asked for, {:.2} s", BIG / MIB, t.elapsed().as_secs_f32());
                match sent {
                    Ok(()) => {
                        assert_eq!(read_back(phone, &format!("{dir}{name}")).await, (BIG, hash), "{name}: read back");
                        there.push(name.to_string());
                    }
                    Err(e) => assert_eq!((e, asked), ((NAME_REFUSED, name.to_string()), 0), "{name}: not refused by its name before any byte"),
                }
                there.sort();
                assert_eq!(names(phone, dir).await, there, "after {name}");
            }
            // The virtual phone of Windows is a folder of NTFS, which takes it.
            assert!(!there.contains(&long) || !(at.real || cfg!(unix)), "a name of 256 bytes taken");
            assert_eq!(there.iter().filter(|n| n.starts_with("ordinary")).count(), 2, "an ordinary name after them refused");
            let dotted = phone.upload(&format!("{dir}ordinary.mp4."), 7, None, futures_util::stream::iter([Ok("made up".into())])).await;
            println!("ordinary.mp4.: {dotted:?}");
            assert_eq!(dotted, Err(("error-exists", "ordinary.mp4".to_string())), "a dot at the end, next to the name without it");
            assert_eq!(phone.size(&format!("{dir}ordinary.mp4")).await, Ok(BIG), "written over by the name with a dot");
            assert_eq!(names(phone, dir).await, there, "after the name with a dot");
        });
    });
}

/// Two saves of one image, the second right after the first, its folder listed meanwhile: the
/// second version is there, in the listing after it too, and with the trash the first is in it.
fn saved_twice(at: &At) {
    let serial = at.serial.as_str();
    in_a_folder(at, "saved", |dir| {
        let op = Store::Mtp(Arc::new(Phone::new(serial)));
        let Store::Mtp(phone) = &op else { unreachable!() };
        let version = |n: u8| vec![n; (4 - usize::from(n)) << 20];
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            for (name, how) in [("a.jpg", Deletion::TrashFolder), ("b.jpg", Deletion::Permanent)] {
                let path = format!("{dir}{name}");
                crate::replace::write_whole(&op, &path, version(1)).await.unwrap();
                let saves = async { (crate::replace::replace(&op, &path, version(2), how).await, crate::replace::replace(&op, &path, version(3), how).await) };
                let (saved, lists) = while_listed(phone, dir, saves).await;
                println!("{name}: {saved:?}, {} listings meanwhile", lists.len());
                assert_eq!(saved, (Ok(()), Ok(())), "{name}");
                let listed = op.list(dir).await.unwrap().files.into_iter().find(|f| f.path == path).map(|f| f.size);
                assert_eq!(listed, Some(version(3).len() as u64), "{name}: in the listing after the second save");
                assert!(op.read(&path).await.unwrap() == version(3), "{name}: not the second save");
            }
            assert_eq!(names(phone, dir).await, [TRASH_DIR, "a.jpg", "b.jpg"], "nothing hidden left");
            let trash = format!("{dir}{TRASH_DIR}/");
            assert_eq!(names(phone, &trash).await, ["a (2).jpg", "a.jpg"], "the trash");
            for (name, n) in [("a.jpg", 1), ("a (2).jpg", 2)] {
                assert!(op.read(&format!("{trash}{name}")).await.unwrap() == version(n), "{name} in the trash: not version {n}");
            }
        });
    });
}

/// What an EyeCanSee closed by force leaves, put there by the test under names such as it gives
/// (of a process no Linux has): at the first listing of the next session the one cut short goes
/// (on Linux), the one as big as its name tells stays, whole maybe (D312).
fn left(at: &At) {
    let serial = at.serial.as_str();
    in_a_folder(at, "left", |dir| {
        let data: &[u8] = b"made up";
        let [cut, whole] = [(0, 99), (1, data.len())].map(|(n, size)| format!(".EyeCanSee-part-1-{}-{n}-{size}", u32::MAX));
        session(serial, async |phone| {
            for name in [&cut, &whole] {
                phone.upload(&format!("{dir}{name}"), data.len() as u64, None, futures_util::stream::iter([Ok(data.into())])).await.unwrap();
            }
            assert_eq!(names(phone, dir).await, [cut.clone(), whole.clone()], "put there");
        });
        session(serial, async |phone| {
            phone.list(dir).await.unwrap();
            let left = names(phone, dir).await;
            println!("after the first listing: {left:?}");
            assert_eq!(left, if cfg!(target_os = "linux") { vec![whole.clone()] } else { vec![cut, whole.clone()] });
            assert_eq!(phone.read(&format!("{dir}{whole}")).await.unwrap(), data);
        });
    });
}

/// A name with dots or blanks at its end, next to an item named without them: never given to
/// another item, by a rename, a move or a copy inside the phone, or to a new folder ("already
/// exists"), and everything stays as it was. A memory card drops them, and the item was written
/// over the one there: a file renamed "photo.jpg." replaced "photo.jpg" (Redmi Note 9 Pro, FAT32
/// card, 24/12). Alone, such a name is the phone's to take, as it is or without them, or to
/// refuse: the file is still there, whole.
fn dotted(at: &At) {
    let serial = at.serial.as_str();
    let files = [("photo.jpg", "first"), ("Capitals.jpg", "second"), ("x.jpg", "third"), ("album/in.jpg", "fourth"), ("other/in.jpg", "fifth"), ("sub/photo.jpg", "sixth")];
    in_a_folder(at, "dotted", |dir| {
        let p = |name: &str| format!("{dir}{name}");
        let read = async |phone: &Phone, name: &str| phone.read(&p(name)).await.map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let op = Store::Mtp(Arc::new(Phone::new(serial)));
        let Store::Mtp(phone) = &op else { unreachable!() };
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            for folder in ["album/", "other/", "sub/"] {
                op.create_dir(&p(folder)).await.unwrap();
            }
            for (name, data) in files {
                crate::replace::write_whole(&op, &p(name), data.into()).await.unwrap();
            }
            fn there<T>(name: &str) -> Result<T, Error> {
                Err(("error-exists", name.to_string()))
            }
            for new in ["photo.jpg.", "photo.jpg ", "photo.jpg..", "photo.jpg. .", "capitals.jpg."] {
                assert_eq!(op.rename(&p("x.jpg"), new).await, there(new.trim_end_matches(['.', ' '])), "x.jpg renamed {new:?}");
            }
            assert_eq!(op.rename(&p("other/"), "album.").await, there("album"), "a folder renamed");
            assert_eq!(op.create_dir(&p("album./")).await, there("album"), "a new folder");
            assert_eq!(op.move_into(&p("x.jpg"), &p("sub/"), "photo.jpg.").await, there("photo.jpg"), "moved next to it");
            // Renamed in its own folder first, moved then: the name is taken there.
            assert_eq!(op.move_into(&p("x.jpg"), &p("album/"), "photo.jpg.").await, there("photo.jpg"), "moved away from it");
            assert_eq!(phone.copy_inside(&p("x.jpg"), &p("sub/photo.jpg."), &AtomicBool::new(false)).await, there("photo.jpg"), "copied");
        });
        drop(op);
        // As the phone tells it anew: what this app remembers of the folder is not asked.
        session(serial, async |phone| {
            assert_eq!(names(phone, dir).await, ["Capitals.jpg", "album", "other", "photo.jpg", "sub", "x.jpg"]);
            for (name, data) in files {
                assert_eq!(read(phone, name).await.as_deref(), Ok(data), "{name}");
            }
            let alone = phone.rename(&p("x.jpg"), "alone.jpg.").await;
            println!("x.jpg renamed \"alone.jpg.\", nothing named alone.jpg: {alone:?}");
        });
        session(serial, async |phone| {
            let found: Vec<String> = names(phone, dir).await.into_iter().filter(|n| ["x.jpg", "alone.jpg", "alone.jpg."].contains(&n.as_str())).collect();
            println!("it is {found:?}");
            assert_eq!(found.len(), 1, "one file, under one name");
            assert_eq!(read(phone, &found[0]).await.as_deref(), Ok("third"));
        });
    });
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn mt62_part_left_live() {
    left(&At::real());
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn mt62_saved_twice_live() {
    saved_twice(&At::real());
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn mt62_name_refused_live() {
    refused(&At::real());
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn mt62_copied_live() {
    copied(&At::real());
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn d319_name_with_a_dot_live() {
    dotted(&At::real());
}

/// The checks above hold on mtp-rs's virtual phone, so what fails on a real one is the phone's.
#[test]
fn mt62_live_checks_on_the_virtual_phone() {
    let v = Virtual::new("live", redmi());
    for check in [left, saved_twice, refused, copied, dotted] {
        check(&At { serial: v.serial.clone(), storage: 0, under: "DCIM/".into(), real: false });
    }
    assert!(v.names().is_empty(), "left on the phone: {:?}", v.names());
}
