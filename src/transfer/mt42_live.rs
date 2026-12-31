//! MT42 with a real phone (mtp-rs 0.42, `UploadPacing::KeepDates`), on each of its storages, in a
//! new folder `EyeCanSee-mt42/` deleted at the end:
//! - a big file of this computer with a date, pasted (`copy_file`, as the paste does) and Cancel
//!   asked half way: the paste waits for the end of the file (a phone given half a file stops
//!   answering), the file is there whole with its original's date, and the phone answers at once;
//! - the same file cut off half way, as a source that fails would cut it (`Phone::upload` given
//!   an error), with its date (in one piece on a phone that keeps dates) and without (in
//!   windows): nothing is left of it, and the phone answers at once.
//!
//! Each step says whether the status bar said the phone was busy (`turn::deaf`) meanwhile.
//! `adb -s <serial> shell stat` of the pasted file, when adb sees the phone, reads its date on
//! the phone's own file system.
//!
//! `EYECANSEE_MTP=<serial> MT42_SIZE=<bytes> cargo test --release mt42_cancel_to_phone_live -- --ignored --nocapture`

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;

use super::*;

/// 15/7/2025 10:20:30 UTC, the date of the file pasted: far from now, so mtp-rs reads it back once
/// to learn whether the phone keeps dates.
const THEN: u64 = 1_752_574_830;

/// The status bar's "busy" line of the phone at `base`, looked at every 20 ms until `done`:
/// whether it was said.
async fn said_busy(base: &str, done: &AtomicBool) -> bool {
    let mut said = false;
    while !done.load(Ordering::Relaxed) {
        said |= crate::mtp::turn::deaf(base).is_some();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    said
}

/// `size` bytes in chunks of 1 MiB, then, at `cut` bytes, an error as Cancel's ("cancelled"),
/// noting when it was given.
fn cut_off(size: u64, cut: u64, at: Arc<Mutex<Option<Instant>>>) -> impl futures_util::Stream<Item = std::io::Result<Bytes>> + Unpin + Send {
    let chunk = Bytes::from(vec![0x5Au8; 1 << 20]);
    Box::pin(futures_util::stream::unfold(0u64, move |sent| {
        let (chunk, at) = (chunk.clone(), at.clone());
        async move {
            if sent >= size {
                return None;
            }
            if sent >= cut {
                *at.lock().unwrap() = Some(Instant::now());
                return Some((Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled")), size));
            }
            let n = (size - sent).min(chunk.len() as u64);
            Some((Ok(chunk.slice(..n as usize)), sent + n))
        }
    }))
}

/// The file `name` in the folder `EyeCanSee-mt42/` of the phone's `storage`, read on the phone
/// by adb: its date and size, or why not.
fn stat_by_adb(serial: &str, storage: &str, name: &str) -> String {
    let adb = |cmd: &str| std::process::Command::new("adb").args(["-s", serial, "shell", cmd]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    // The internal storage is the first; a card is the folder of /storage named like its id.
    let top = if storage == "first" {
        "/sdcard".to_string()
    } else {
        match adb("ls /storage") {
            Ok(list) => match list.split_whitespace().find(|d| *d != "emulated" && *d != "self") {
                Some(card) => format!("/storage/{card}"),
                None => return format!("no card in /storage ({list})"),
            },
            Err(e) => return format!("adb: {e}"),
        }
    };
    adb(&format!("stat -c '%y %s' '{top}/EyeCanSee-mt42/{name}'")).unwrap_or_else(|e| format!("adb: {e}"))
}

/// What one storage gave.
#[derive(Debug, Default)]
struct Seen {
    storage: String,
    pasted: String,
    cancel_to_end_ms: u128,
    paste_busy: bool,
    after_paste: (u128, Vec<String>),
    size_there: Option<u64>,
    date_there: Option<std::time::SystemTime>,
    adb: String,
    cuts: Vec<(String, String, u128, bool, u128, Vec<String>)>,
}


/// The phone `phone`, at `base` and with this `serial`, seen as a `Store` (`store`).
struct OnPhone<'a> {
    phone: &'a crate::mtp::Phone,
    store: &'a Store,
    base: &'a str,
    serial: &'a str,
}

/// `big.mp4` of `size` bytes made in `root`, dated `then`: the file pasted.
fn made_here(root: &std::path::Path, size: u64, then: std::time::SystemTime) {
    use std::io::Write;
    let mut f = std::fs::File::create(root.join("big.mp4")).unwrap();
    let block: Vec<u8> = (0..1u32 << 20).map(|i| (i * 31 % 251) as u8).collect();
    let mut left = size;
    while left > 0 {
        let n = left.min(block.len() as u64) as usize;
        f.write_all(&block[..n]).unwrap();
        left -= n as u64;
    }
    drop(f);
    crate::source::set_modified(&root.join("big.mp4"), then).unwrap();
}

/// Step 1: `big.mp4` of `pc` pasted into `dir` of the phone, Cancel asked half way; noted in `s`.
async fn paste_cancelled(on: &OnPhone<'_>, pc: &Store, dir: &str, size: u64, s: &mut Seen) {
    let p = Progress::default();
    let dest = format!("{dir}big.mp4");
    let done = AtomicBool::new(false);
    let asked: Mutex<Option<Instant>> = Mutex::new(None);
    let paste = async {
        let r = copy_file(pc, "big.mp4", (on.store, &dest, Some(false)), size, &p).await;
        done.store(true, Ordering::Relaxed);
        r
    };
    let cancel = async {
        while !done.load(Ordering::Relaxed) {
            if asked.lock().unwrap().is_none() && p.done.load(Ordering::Relaxed) >= size / 2 {
                p.cancel.store(true, Ordering::Relaxed);
                *asked.lock().unwrap() = Some(Instant::now());
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let (r, busy, ()) = tokio::join!(paste, said_busy(on.base, &done), cancel);
    s.cancel_to_end_ms = asked.lock().unwrap().map_or(0, |t| t.elapsed().as_millis());
    s.pasted = match &r {
        Ok(()) => "Ok".into(),
        Err(Fail::Stop(e) | Fail::Source(e)) => format!("{e:?}"),
    };
    s.paste_busy = busy;
    let t = Instant::now();
    let names = on.phone.names(dir).await;
    s.after_paste = (t.elapsed().as_millis(), names.map_or_else(|e| vec![format!("ERROR {e:?}")], |n| n.into_iter().collect()));
    s.size_there = on.phone.size(&dest).await.ok();
    let listed = on.phone.list(dir).await.unwrap().files;
    s.date_there = listed.iter().find(|f| f.path == dest).and_then(|f| crate::human::parse_modified(&f.modified)).and_then(|t| std::time::SystemTime::try_from(t).ok());
    println!("{}: paste with Cancel half way: {} ({} ms after Cancel), busy said {busy}; listing after {} ms: {:?}; there {:?} bytes, date {:?}", s.storage, s.pasted, s.cancel_to_end_ms, s.after_paste.0, s.after_paste.1, s.size_there, s.date_there);
}

/// Step 2: a file of `size` bytes cut off half way in `dir` of the phone, with the date `then`
/// and without; noted in `s`.
async fn cut_offs(on: &OnPhone<'_>, dir: &str, size: u64, then: std::time::SystemTime, s: &mut Seen) {
    for (name, date) in [("cut-dated.bin", Some(then)), ("cut-undated.bin", None)] {
        let at = Arc::new(Mutex::new(None));
        let done = AtomicBool::new(false);
        let path = format!("{dir}{name}");
        let up = async {
            let r = on.phone.upload(&path, size, date, cut_off(size, size / 2, at.clone())).await;
            done.store(true, Ordering::Relaxed);
            r
        };
        let (r, busy) = tokio::join!(up, said_busy(on.base, &done));
        let back = at.lock().unwrap().map_or(0, |t| t.elapsed().as_millis());
        let t = Instant::now();
        let names = on.phone.names(dir).await;
        let listed = t.elapsed().as_millis();
        let names: Vec<String> = names.map_or_else(|e| vec![format!("ERROR {e:?}")], |n| n.into_iter().collect());
        println!("{}: {name} cut off half way: {r:?} {back} ms after the cut, busy said {busy}; listing after {listed} ms: {names:?}", s.storage);
        s.cuts.push((name.to_string(), format!("{r:?}"), back, busy, listed, names));
    }
}

/// What every storage must have given. A phone that stopped answering is one that takes longer than
/// any wait of the tests; how long it took is printed.
fn check(seen: &[Seen], size: u64, then: std::time::SystemTime) {
    let answers = |ms: u128| ms < crate::test_wait::limit(crate::test_wait::SECS).as_millis();
    for s in seen {
        let st = &s.storage;
        assert!(s.pasted.contains("error-cancelled"), "{st}: the paste ends as cancelled: {}", s.pasted);
        assert_eq!(s.size_there, Some(size), "{st}: the file being pasted when Cancel came is there whole");
        assert_eq!(s.date_there, Some(then), "{st}: with its original's date");
        assert!(answers(s.after_paste.0), "{st}: the phone answers after the paste");
        for (name, r, _, _, listed, names) in &s.cuts {
            assert!(r.starts_with("Err"), "{st}: {name} cut off: {r}");
            assert!(answers(*listed), "{st}: the phone answers after {name}");
            // Not listed, nothing is known of what is left (R06.2).
            assert!(!names.iter().any(|n| n.starts_with("ERROR ")), "{st}: the folder listed after {name}: {names:?}");
            assert!(!names.iter().any(|n| n.starts_with("cut-")), "{st}: nothing left of {name}: {names:?}");
        }
    }
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial> MT42_SIZE=<bytes>"]
fn mt42_cancel_to_phone_live() {
    let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
    let size: u64 = std::env::var("MT42_SIZE").map_or(64 << 20, |s| s.parse().unwrap());
    assert!((crate::mtp::LONG_COPY..4 << 30).contains(&size), "a big file (32 MB or more) a FAT32 card takes");
    let then = std::time::UNIX_EPOCH + Duration::from_secs(THEN);
    let root = crate::test_folders::Scratch::new("eyecansee-mt42-live");
    made_here(&root, size, then);
    let pc = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(root.to_str().unwrap())).unwrap());
    let base = format!("mtp://{serial}/");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let seen: Vec<Seen> = rt.block_on(async {
        let phone = Arc::new(crate::mtp::Phone::new(&serial));
        let storages = phone.list("").await.unwrap().dirs;
        let store = Store::Mtp(phone.clone());
        let on = OnPhone { phone: &phone, store: &store, base: &base, serial: &serial };
        let mut all = Vec::new();
        for (i, storage) in storages.iter().enumerate() {
            let dir = format!("{storage}EyeCanSee-mt42/");
            crate::test_live::in_a_folder(&store, &dir, async {
                let mut s = Seen { storage: storage.clone(), ..Default::default() };
                paste_cancelled(&on, &pc, &dir, size, &mut s).await;
                s.adb = stat_by_adb(on.serial, if i == 0 { "first" } else { "card" }, "big.mp4");
                println!("{storage}: adb stat of big.mp4: {}", s.adb);
                cut_offs(&on, &dir, size, then, &mut s).await;
                all.push(s);
            })
            .await;
        }
        all
    });
    drop(rt);
    check(&seen, size, then);
    println!("PASSED");
}
