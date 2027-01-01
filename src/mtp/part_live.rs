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
/// its end, which a memory card writes over the file named without it: refused too (`dotted`),
/// and the file there stays as it was. Then an empty file of each name refused, which is its own
/// question: refused the same way, nothing left; and in a session of its own nothing of those
/// names is listed, and an ordinary file goes.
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
            assert_eq!(dotted, Err((NAME_REFUSED, "ordinary.mp4.".to_string())), "a dot at the end, next to the name without it");
            assert_eq!(phone.size(&format!("{dir}ordinary.mp4")).await, Ok(BIG), "written over by the name with a dot");
            assert_eq!(names(phone, dir).await, there, "after the name with a dot");
            // An empty file: the question of the name is the file itself (D315). With the name
            // too long, where it was refused above; then with a character the phone does not
            // write, which the virtual phone of Unix, a folder of this computer, takes.
            if !there.contains(&long) {
                let empty = phone.upload(&format!("{dir}{long}"), 0, None, futures_util::stream::empty()).await;
                assert_eq!(empty, Err((NAME_REFUSED, long.clone())), "an empty file of a name too long");
                assert_eq!(names(phone, dir).await, there, "after the empty file of a name too long");
            }
            let empty = phone.upload(&format!("{dir}empty?.mp4"), 0, None, futures_util::stream::empty()).await;
            println!("empty?.mp4, no bytes: {empty:?}");
            if at.real || cfg!(windows) {
                assert_eq!(empty, Err((NAME_REFUSED, "empty?.mp4".to_string())), "an empty file of a name refused");
            } else {
                assert_eq!(empty, Ok(()));
                there.push("empty?.mp4".to_string());
                there.sort();
            }
            assert_eq!(names(phone, dir).await, there, "after the empty file");
        });
        // As EyeCanSee opened anew: nothing of the names refused is listed, and the phone answers.
        session(serial, async |phone| {
            let mut there = names(phone, dir).await;
            assert!(!there.iter().any(|n| (at.real || cfg!(windows)) && n.contains('?')), "{there:?}");
            let sent = phone.upload(&format!("{dir}after.mp4"), 7, None, futures_util::stream::iter([Ok("made up".into())])).await;
            assert_eq!((sent, phone.size(&format!("{dir}after.mp4")).await), (Ok(()), Ok(7)), "(sent, its size) an ordinary file after them");
            there.push("after.mp4".to_string());
            there.sort();
            assert_eq!(names(phone, dir).await, there);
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

/// `path`, an item of the phone, renamed `name` by the phone itself, not asked whether it may.
async fn renamed_raw(phone: &Phone, path: &str, name: &str) {
    let (storage, handle) = phone.locate(path).await.unwrap();
    phone.queued("rename", path, storage.rename(handle.unwrap(), name)).await.unwrap();
}

/// D322: no item of a phone is given a name that ends with a dot or a blank, by a rename, a move
/// or a copy inside the phone, a new folder or a new file, empty too (`NAME_REFUSED`), next to
/// an item named without them or not: the phone is not asked, and everything stays as it was. A
/// memory card drops them, and the item was written over the one there: a file renamed
/// "photo.jpg." replaced "photo.jpg" (Redmi Note 9 Pro, FAT32 card, 24/12).
/// Items that have such a name already, which a phone's own storage holds (made here by the
/// phone itself, `renamed_raw`), are still read, saved over next to the one named without the
/// dot (on a real phone: the virtual one takes no ".." inside a name, and a save's hidden name
/// has it), renamed to a good name, sent to the trash and deleted; and an item under a hidden
/// name of ours takes such a name, as a save's does, a hidden file of someone else does not. Not on a memory card, nor on the virtual phone of
/// Windows, a folder of NTFS: they hold no such name.
fn dotted(at: &At) {
    let serial = at.serial.as_str();
    let files = [("photo.jpg", "first"), ("Capitals.jpg", "second"), ("x.jpg", "third"), ("album/in.jpg", "fourth"), ("other/in.jpg", "fifth"), ("sub/photo.jpg", "sixth")];
    let keeps = (at.real && at.storage == 0) || (!at.real && cfg!(unix));
    in_a_folder(at, "dotted", |dir| {
        let p = |name: &str| format!("{dir}{name}");
        let read = async |phone: &Phone, name: &str| phone.read(&p(name)).await.map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let open = || Store::Mtp(Arc::new(Phone::new(serial)));
        fn refused<T>(name: &str) -> Result<T, Error> {
            Err((NAME_REFUSED, name.to_string()))
        }
        let op = open();
        let Store::Mtp(phone) = &op else { unreachable!() };
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            for folder in ["album/", "other/", "sub/"] {
                op.create_dir(&p(folder)).await.unwrap();
            }
            for (name, data) in files {
                crate::replace::write_whole(&op, &p(name), data.into()).await.unwrap();
            }
            for new in ["photo.jpg.", "photo.jpg ", "photo.jpg..", "photo.jpg. .", "capitals.jpg.", "alone.jpg.", "alone.jpg "] {
                assert_eq!(op.rename(&p("x.jpg"), new).await, refused(new), "x.jpg renamed {new:?}");
                assert_eq!(crate::replace::write_whole(&op, &p(new), b"new".to_vec()).await, refused(new), "a new file {new:?}");
                assert_eq!(crate::replace::write_whole(&op, &p(new), Vec::new()).await, refused(new), "a new empty file {new:?}");
            }
            for new in ["album.", "alone.", "alone "] {
                assert_eq!(op.rename(&p("other/"), new).await, refused(new), "a folder renamed {new:?}");
                assert_eq!(op.create_dir(&format!("{}/", p(new))).await, refused(new), "a new folder {new:?}");
            }
            assert_eq!(op.move_into(&p("x.jpg"), &p("sub/"), "photo.jpg.").await, refused("photo.jpg."), "moved next to it");
            // Renamed in its own folder first, moved then: refused before that.
            assert_eq!(op.move_into(&p("x.jpg"), &p("album/"), "photo.jpg.").await, refused("photo.jpg."), "moved away from it");
            assert_eq!(phone.copy_inside(&p("x.jpg"), &p("sub/photo.jpg."), &AtomicBool::new(false)).await, refused("photo.jpg."), "copied");
        });
        drop(op);
        // As the phone tells it anew: what this app remembers of the folder is not asked.
        session(serial, async |phone| {
            assert_eq!(names(phone, dir).await, ["Capitals.jpg", "album", "other", "photo.jpg", "sub", "x.jpg"]);
            for (name, data) in files {
                assert_eq!(read(phone, name).await.as_deref(), Ok(data), "{name}");
            }
            if keeps {
                for (from, to) in [("x.jpg", "x.jpg."), ("Capitals.jpg", "Capitals.jpg."), ("other/", "other."), ("album/in.jpg", "in.jpg.")] {
                    renamed_raw(phone, &p(from), to).await;
                }
            }
        });
        if !keeps {
            return;
        }
        let op = open();
        let Store::Mtp(phone) = &op else { unreachable!() };
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            assert_eq!(names(phone, dir).await, ["Capitals.jpg.", "album", "other.", "photo.jpg", "sub", "x.jpg."], "renamed by the phone");
            assert_eq!(read(phone, "other./in.jpg").await.as_deref(), Ok("fifth"), "read in a folder named so");
            // The one named without the dot, next to it.
            crate::replace::write_whole(&op, &p("x.jpg"), b"seventh".to_vec()).await.unwrap();
            assert_eq!(read(phone, "x.jpg.").await.as_deref(), Ok("third"), "read");
            let saved = if at.real { "saved" } else { "third" };
            if at.real {
                assert_eq!(crate::replace::replace(&op, &p("x.jpg."), saved.into(), Deletion::Permanent).await, Ok(()), "saved over");
            }
            assert_eq!((read(phone, "x.jpg.").await.as_deref(), read(phone, "x.jpg").await.as_deref()), (Ok(saved), Ok("seventh")), "(saved, the one without the dot)");
            // A hidden file of someone else is no exception; a hidden name of ours (a made-up
            // step of a rename) is.
            crate::replace::write_whole(&op, &p(".hidden"), b"ninth".to_vec()).await.unwrap();
            assert_eq!(op.rename(&p(".hidden"), "photo.jpg.").await, Err((NAME_REFUSED, "photo.jpg.".to_string())), "from a hidden file");
            assert_eq!(op.rename(&p(".hidden"), ".eyecansee-rename-1-2").await, Ok(p(".eyecansee-rename-1-2")));
            assert_eq!(op.rename(&p(".eyecansee-rename-1-2"), "photo.jpg.").await, Ok(p("photo.jpg.")), "from a hidden name of ours, next to the one without the dot");
            assert_eq!((read(phone, "photo.jpg.").await.as_deref(), read(phone, "photo.jpg").await.as_deref()), (Ok("ninth"), Ok("first")));
            assert_eq!(op.rename(&p("x.jpg."), "y.jpg").await, Ok(p("y.jpg")), "renamed to a good name");
            assert_eq!(op.rename(&p("other./"), "others").await, Ok(p("others/")), "a folder renamed to a good name");
            crate::replace::write_whole(&op, &p("Capitals.jpg"), b"eighth".to_vec()).await.unwrap();
            assert_eq!(op.delete(&p("Capitals.jpg."), Deletion::TrashFolder).await, Ok(()), "to the trash, from next to the one without the dot");
            assert_eq!(names(phone, &p(&format!("{TRASH_DIR}/"))).await, ["Capitals.jpg."], "the trash");
            assert_eq!(op.delete(&p("album/in.jpg."), Deletion::Permanent).await, Ok(()), "deleted");
            assert_eq!(names(phone, &p("album/")).await, [""; 0]);
            assert_eq!(names(phone, dir).await, [TRASH_DIR, "Capitals.jpg", "album", "others", "photo.jpg", "photo.jpg.", "sub", "x.jpg", "y.jpg"]);
            assert_eq!((read(phone, "y.jpg").await.as_deref(), read(phone, "others/in.jpg").await.as_deref(), read(phone, "Capitals.jpg").await.as_deref()), (Ok(saved), Ok("fifth"), Ok("eighth")));
        });
    });
}

/// P267 (Piero, 24/12): a big file written to the phone, then one read from it, when the phone
/// leaves the USB devices, as with the cable pulled. No hand needed: once 64 MiB went the phone's
/// "File transfer" is switched off by adb, and on again once the copy ended (USB debugging on, `adb`
/// installed; left to the phone itself, "on again" never came: its shell ends with the USB link).
/// The copy ends saying that the phone was unplugged, or that it answers no more, never with the
/// words of the USB library ("I/O error: hardware fault or protocol violation" in the window, that
/// day); so does everything asked in the same session after it. Once the phone answers again, a
/// session of its own reads the folder and writes to it.
fn unplugged(at: &At) {
    const SIZE: u64 = 1024 * MIB;
    const READ: u64 = 512 * MIB;
    let serial = at.serial.as_str();
    in_a_folder(at, "unplugged", |dir| {
        let (big, there) = (format!("{dir}big.mp4"), format!("{dir}there.mp4"));
        let bytes = |size| made(size, Arc::new(Mutex::new(Context::new(&SHA256))), std::time::Instant::now());
        let written = session(serial, async |phone| {
            phone.upload(&there, READ, None, Box::pin(bytes(READ))).await.unwrap();
            let handed = AtomicUsize::new(0);
            let data = bytes(SIZE).inspect(|_| {
                if handed.fetch_add(1, Ordering::Relaxed) == 64 {
                    transfer_off(serial);
                }
            });
            let cut = phone.upload(&big, SIZE, None, Box::pin(data)).await;
            (cut, asked_after(phone, dir, &there).await)
        });
        println!("written: {written:?}");
        let back = transfer_on(serial);
        let read = session(serial, async |phone| {
            let (mut file, mut got) = (phone.download(&there).await?, 0);
            let cut = loop {
                match phone.next_chunk(&mut file).await {
                    Some(Ok(chunk)) => {
                        if got < 64 * MIB && got + chunk.len() as u64 >= 64 * MIB {
                            transfer_off(serial);
                        }
                        got += chunk.len() as u64;
                    }
                    Some(Err(e)) => break Err(e),
                    None => break Ok(()),
                }
            };
            drop(file);
            println!("{got} bytes read of {READ}");
            Ok::<_, Error>((cut, asked_after(phone, dir, &there).await))
        });
        println!("read: {read:?}");
        // Until the phone answers again nothing is checked: the folder is deleted at the end
        // whatever comes of the checks.
        let back = [back, transfer_on(serial)];
        assert_eq!(back, [true; 2], "the phone came back (after the write, after the read)");
        for (what, (cut, after)) in [("written", written), ("read", read.expect("the file is there"))] {
            for (what, r) in std::iter::once((what, cut)).chain(after) {
                let (id, detail) = r.expect_err(what);
                assert!(matches!(id, super::DISCONNECTED | "error-phone-timeout"), "{what}, said with the library's words: {id}: {detail}");
            }
        }
        session(serial, async |phone| {
            println!("in the folder after it: {:?}", names(phone, dir).await);
            let sent = phone.upload(&format!("{dir}after.mp4"), 7, None, futures_util::stream::iter([Ok("made up".into())])).await;
            assert_eq!((sent, phone.size(&format!("{dir}after.mp4")).await), (Ok(()), Ok(7)), "(sent, its size) a file after the phone came back");
        });
    });
}

/// P267 (Piero, 26/12, with a true cable: after it every photo left was tried and listed): five files
/// copied from the phone to this computer as Paste does (`transfer::run`), the phone leaving the USB
/// devices half way through the third, or a little later: adb takes its time. The copy stops there,
/// with that error and no file listed; those that arrived are whole, nothing else is in the folder, and
/// the originals are on the phone. `unplugged` asks the phone alone, one file at a time: what the paste
/// does with the error is seen only here.
fn unplugged_paste(at: &At) {
    let serial = at.serial.as_str();
    in_a_folder(at, "unplugged-paste", |dir| {
        let files = ["a", "b", "c", "d", "e"].map(|n| format!("{n}.mp4"));
        let sent = session(serial, async |phone| {
            let mut sent = Vec::new();
            for file in &files {
                let (r, _, hash) = send(phone, &format!("{dir}{file}"), None).await;
                r.unwrap();
                sent.push(hash);
            }
            sent
        });
        let pc = std::env::temp_dir().join(format!("eyecansee-unplugged-paste-{}", std::process::id()));
        std::fs::create_dir_all(pc.join("in")).unwrap();
        let to = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&pc.to_string_lossy())).unwrap());
        let p = crate::transfer::Progress::default();
        let r = tokio::runtime::Runtime::new().unwrap().block_on(async {
            let clip = crate::transfer::Clip { op: Store::Mtp(Arc::new(Phone::new(serial))), base: format!("mtp://{serial}/"), paths: files.iter().map(|f| format!("{dir}{f}")).collect(), cut: false, text: String::new() };
            let (over, choices) = (AtomicBool::new(false), std::collections::HashMap::new());
            let pasting = crate::transfer::run(&clip, &to, "test-pc://", "in/", &choices, &p).inspect(|_| over.store(true, Ordering::Relaxed));
            // Told by the bytes that arrived, not by the time.
            let cable = async {
                while !over.load(Ordering::Relaxed) && p.done.load(Ordering::Relaxed) < 2 * BIG + BIG / 2 {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                transfer_off(serial);
            };
            tokio::join!(pasting, cable).0.1
        });
        println!("pasted: {r:?}, {} of 5 files, left out: {:?}", p.files.load(Ordering::Relaxed), p.failed.lock().unwrap());
        let back = transfer_on(serial);
        let mut arrived: Vec<(String, String)> = std::fs::read_dir(pc.join("in")).unwrap().flatten().map(|f| (f.file_name().into_string().unwrap(), hex(ring::digest::digest(&SHA256, &std::fs::read(f.path()).unwrap())))).collect();
        arrived.sort();
        std::fs::remove_dir_all(&pc).unwrap();
        assert!(back, "the phone did not come back");
        assert!(matches!(r, Err((super::DISCONNECTED | "error-phone-timeout", _))), "{r:?}");
        assert!(p.failed.lock().unwrap().is_empty(), "listed: {:?}", p.failed.lock().unwrap());
        assert!(arrived.len() < files.len(), "the phone went only once all had arrived");
        assert_eq!(arrived, files.iter().cloned().zip(sent).take(p.files.load(Ordering::Relaxed)).collect::<Vec<_>>(), "(name, SHA-256): not whole, or something else there");
        assert_eq!(session(serial, async |phone| names(phone, dir).await), files, "the originals");
    });
}

/// The phone's "File transfer" switched off by adb: to the computer it is unplugged. Not waited
/// for: the copy goes on meanwhile, and is cut with bytes on their way, as by the cable.
fn transfer_off(serial: &str) {
    let serial = serial.to_string();
    std::thread::spawn(move || println!("file transfer switched off by adb: {:?}", adb(&serial, &["shell", "svc", "usb", "setFunctions"])));
}

/// On again: whether the phone answers after it. Asked every second, for two minutes at most.
fn transfer_on(serial: &str) -> bool {
    println!("file transfer switched on again by adb: {:?}", adb(serial, &["wait-for-device", "shell", "svc", "usb", "setFunctions", "mtp"]));
    let back = (0..120).find(|_| {
        let answers = session(serial, async |phone| phone.list("").await).is_ok();
        if !answers {
            std::thread::sleep(Duration::from_secs(1));
        }
        answers
    });
    println!("the phone answers again: after {back:?} s");
    back.is_some()
}

fn adb(serial: &str, ask: &[&str]) -> std::io::Result<std::process::ExitStatus> {
    std::process::Command::new("adb").args(["-s", serial]).args(ask).status()
}

/// What each call of a session says once the phone went: `there`, a file of `dir`, is known to it.
async fn asked_after(phone: &Phone, dir: &str, there: &str) -> Vec<(&'static str, Result<(), Error>)> {
    vec![
        ("list", phone.list(dir).await.map(drop)),
        ("thumbnail", phone.thumbnail(there).await.map(drop)),
        ("details", phone.read_range(there, 0, 4096).await.map(drop)),
        ("size", phone.size(there).await.map(drop)),
        ("rename", phone.rename(there, "renamed.mp4").await),
        ("move", phone.move_into(there, &crate::source::parent(dir.trim_end_matches('/')), "moved.mp4").await),
        ("new folder", phone.create_dir(&format!("{dir}new/")).await),
        ("copy inside", phone.copy_inside(there, &format!("{dir}copy.mp4"), &AtomicBool::new(false)).await),
        ("delete", phone.delete(there).await),
    ]
}

#[test]
#[ignore = "needs the phone with USB debugging on and adb, EYECANSEE_MTP=<serial>: its file transfer goes off and on again"]
fn p267_unplugged_during_a_copy_live() {
    unplugged(&At::real());
}

#[test]
#[ignore = "needs the phone with USB debugging on and adb, EYECANSEE_MTP=<serial>: its file transfer goes off and on again"]
fn p267_unplugged_during_a_paste_live() {
    unplugged_paste(&At::real());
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
