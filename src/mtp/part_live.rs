//! The hidden names of a phone (`part`, MT62) on a real one: a file copied in windows, a name the
//! phone refuses, two saves one after the other, a rest found again. Every name and byte is made
//! up. Not run by `cargo test` (`#[ignore]`), each by its name, the phone not mounted by the
//! desktop:
//!
//! `EYECANSEE_MTP=<serial> [EYECANSEE_MTP_DIR=<folder>] cargo test mt62_part_left_live -- --ignored --nocapture`
//!
//! Each works in a new folder of its own, `EyeCanSee-<test>-test/`, in `EYECANSEE_MTP_DIR` (a
//! folder of the first storage that is there, with the final "/"; default `DCIM/`), and deletes
//! only that at the end. `mt62_live_checks_on_the_virtual_phone` runs the same checks on mtp-rs's
//! virtual phone.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use ring::digest::{Context, SHA256};

use super::paced_tests::{Virtual, redmi, then};
use super::sd_live::{hex, made, read_back};
use super::{Error, Phone};
use crate::source::{Deletion, Listing, Store, TRASH_DIR};

const MIB: u64 = 1 << 20;
/// Several windows, and big enough for mtp-rs to ask whether windows keep dates.
const BIG: u64 = 48 * MIB;

/// `check` in a session of its own with the phone, as EyeCanSee opened anew.
fn session<R>(serial: &str, check: impl AsyncFnOnce(&Phone) -> R) -> R {
    tokio::runtime::Runtime::new().unwrap().block_on(async { check(&Phone::new(serial)).await })
}

/// `check` on a new folder of the phone, deleted at the end, passed or not.
fn in_a_folder(serial: &str, test: &str, check: impl FnOnce(&str)) {
    let under = std::env::var("EYECANSEE_MTP_DIR").unwrap_or_else(|_| "DCIM/".to_string());
    let dir = session(serial, async |phone| {
        let dir = format!("{}{under}EyeCanSee-{test}-test/", phone.list("").await.unwrap().dirs[0]);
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
fn copied(serial: &str) {
    in_a_folder(serial, "copied", |dir| {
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

/// Names the phone may refuse: one of more bytes than its disk takes (256, in 130 characters),
/// refused for sure, and one with a character only a memory card refuses. Refused, it is before
/// the file is sent, and nothing is left; taken, the file is there whole. A file with an ordinary
/// name goes right after them.
fn refused(serial: &str) {
    in_a_folder(serial, "refused", |dir| {
        session(serial, async |phone| {
            let long = format!("{}.mp4", "\u{e8}".repeat(126));
            let mut there = Vec::new();
            for name in [&long, "what?.mp4", "ordinary.mp4"] {
                let t = std::time::Instant::now();
                let (sent, asked, hash) = send(phone, &format!("{dir}{name}"), None).await;
                println!("{name}: {sent:?}, {asked} MiB of {} asked for, {:.2} s", BIG / MIB, t.elapsed().as_secs_f32());
                match sent {
                    Ok(()) => {
                        assert_eq!(read_back(phone, &format!("{dir}{name}")).await, (BIG, hash), "{name}: read back");
                        there.push(name.to_string());
                    }
                    Err(_) => assert!(asked <= 4, "{name}: refused only after {asked} MiB"),
                }
                there.sort();
                assert_eq!(names(phone, dir).await, there, "after {name}");
            }
            // The virtual phone on Windows writes to NTFS, which counts characters, not bytes.
            assert!(cfg!(windows) || !there.contains(&long), "a name of 256 bytes taken");
            assert!(there.iter().any(|n| n == "ordinary.mp4"), "an ordinary name after them refused");
        });
    });
}

/// Two saves of one image, the second right after the first, its folder listed meanwhile: the
/// second version is there, in the listing after it too, and with the trash the first is in it.
fn saved_twice(serial: &str) {
    in_a_folder(serial, "saved", |dir| {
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
fn left(serial: &str) {
    in_a_folder(serial, "left", |dir| {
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

fn serial() -> String {
    std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set")
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn mt62_part_left_live() {
    left(&serial());
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn mt62_saved_twice_live() {
    saved_twice(&serial());
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn mt62_name_refused_live() {
    refused(&serial());
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn mt62_copied_live() {
    copied(&serial());
}

/// The checks above hold on mtp-rs's virtual phone, so what fails on a real one is the phone's.
#[test]
fn mt62_live_checks_on_the_virtual_phone() {
    let v = Virtual::new("live", redmi());
    for check in [left, saved_twice, refused, copied] {
        check(&v.serial);
    }
    assert!(v.names().is_empty(), "left on the phone: {:?}", v.names());
}
