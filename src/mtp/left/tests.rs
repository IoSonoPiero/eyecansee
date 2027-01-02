use std::path::Path;

use super::*;

const NOW: u64 = 2_000_000_000;
const MB: u64 = 1 << 20;

fn left(copy: &str, size: u64, began: u64) -> Left {
    Left { serial: "TEST".into(), copy: copy.into(), size, original: "S/DCIM/a.mp4".into(), date: "2026-11-24T10:30:05".into(), began, lost: false }
}

fn there(size: u64) -> Seen {
    Seen::There(size, "2026-11-24T10:30:05".into())
}

/// C1 (#354): a copy left to the phone is removed only when it is surely that copy, whole, with
/// the original as it was. A copy smaller than the original may still be growing until the
/// longest the phone can take, then it was cut short and stays. Anything else stays as it is.
#[test]
fn c1_what_becomes_of_a_copy_left() {
    let l = left("S/Download/a.mp4", 100 * MB, NOW - 10);
    let original = there(100 * MB);
    let v = |copy: Seen, original: &Seen, now: u64| verdict(&l, &copy, original, now);
    assert_eq!(v(there(100 * MB), &original, NOW), Verdict::Remove, "whole, the original as it was");
    assert_eq!(v(there(MB), &original, NOW), Verdict::Keep, "smaller: the phone may still be copying");
    let late = l.began + super::super::across::deadline(l.size).as_secs();
    assert_eq!(v(there(MB), &original, late), Verdict::CutShort, "smaller after the longest the phone can take");
    assert_eq!(v(there(101 * MB), &original, NOW), Verdict::Forget, "bigger: not that copy");
    assert_eq!(v(Seen::Absent, &original, NOW), Verdict::Forget, "nothing there");
    assert_eq!(v(Seen::Unread, &original, NOW), Verdict::Keep, "not read: the phone busy, or the card out");
    // The original: never removed when the copy may be the only one, or the original changed.
    assert_eq!(v(there(100 * MB), &Seen::Absent, NOW), Verdict::Forget, "the original gone");
    assert_eq!(v(there(100 * MB), &there(99 * MB), NOW), Verdict::Forget, "the original of another size");
    assert_eq!(v(there(100 * MB), &Seen::There(100 * MB, "2026-12-01T08:00:00".into()), NOW), Verdict::Forget, "the original changed since");
    assert_eq!(v(there(MB), &Seen::Absent, late), Verdict::Forget, "cut short, the original gone: left and not said");
    assert_eq!(v(there(100 * MB), &Seen::Unread, NOW), Verdict::Keep, "the original not read");
    assert_eq!(v(there(100 * MB), &original, l.began + MAX_AGE + 1), Verdict::Forget, "too old");
}

/// C1: the ends of a copy after which the phone may still finish it: the wait for it left (Close
/// EyeCanSee), over, lost by Windows, the copy not shown, the phone gone. Not a copy refused,
/// cancelled and removed, or a full storage.
#[test]
fn c1_ends_the_phone_may_still_finish() {
    let e = |id: &'static str| (id, "S/DCIM/a.mp4".to_string());
    for id in [super::super::across::LEFT, "error-phone-timeout", unseen::LOST, unseen::UNSEEN, "error-phone-disconnected"] {
        assert!(may_finish(&e(id)), "{id}");
    }
    for id in ["error-cancelled", "error-copy-not-made", "error-phone-full", "error-not-found", "error-detail"] {
        assert!(!may_finish(&e(id)), "{id}");
    }
}

/// A folder of its own for each test, under the temporary folder.
fn folder(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("eyecansee-c1-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// E.52: the names of the phone's files were open to others, and stayed so in a file a version before made.
#[cfg(target_os = "linux")]
#[test]
fn copies_left_written_for_their_user_only() {
    use crate::replace::private_tests::linux::mode;
    let dir = folder("private");
    let file = dir.join(FILE_NAME);
    std::fs::write(&file, b"[]").unwrap();
    assert_ne!(mode(&file), 0o600, "any new file is private here: this proves nothing");
    remember_in(&file, left("S/Download/a.mp4", MB, NOW));
    let now = (format!("{:o}", mode(&file)), read(&file).len());
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(now, ("600".into(), 1));
}

/// C1: the copies left are written down whole, once each, and forgotten when this program puts
/// something else at that name; the file goes with the last one.
#[test]
fn c1_copies_left_written_down() {
    let dir = folder("store");
    let file = dir.join("data").join(FILE_NAME);
    let (a, b) = (left("S/Download/a.mp4", MB, NOW), left("S/Download/b.mp4", MB, NOW));
    remember_in(&file, a.clone());
    remember_in(&file, a.clone());
    remember_in(&file, b.clone());
    assert_eq!(read(&file), [a.clone(), b.clone()]);
    taken_in(&file, "OTHER", "S/Download/a.mp4");
    taken_in(&file, "TEST", "S/Download/a.mp4");
    assert_eq!(read(&file), std::slice::from_ref(&b), "a copy of this program to the same name");
    taken_in(&file, "TEST", "S/Download/b.mp4");
    assert!(!file.exists(), "nothing left, no file");
    let left: Vec<_> = std::fs::read_dir(file.parent().unwrap()).unwrap().collect();
    assert!(left.is_empty(), "nothing else in the folder: {left:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// C1: a copy under way that failed in a way the phone may still finish is written down only
/// after Cancel, and the program closed with "Close EyeCanSee" writes down the copies under way.
/// A copy that ended, or a close without that answer, writes nothing.
#[test]
fn c1_a_copy_under_way_written_down_only_after_cancel() {
    let _one = super::super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = folder("flight");
    let file = dir.join(FILE_NAME);
    let mine = |f: &Path| read(f).into_iter().filter(|l| l.serial == "C1-FLIGHT").map(|l| l.copy).collect::<Vec<_>>();
    let flight = |name: &str| Flight::start(Left { serial: "C1-FLIGHT".into(), ..left(&format!("S/DCIM/{name}"), MB, NOW) });
    let left_wait = || Err::<(), Error>((super::super::across::LEFT, "S/DCIM/a.mp4".into()));
    let _ = landed_in(Some(&file), left_wait(), Some(flight("not-cancelled.mp4")), false);
    let _ = landed_in(Some(&file), Err::<(), Error>(("error-copy-not-made", String::new())), Some(flight("refused.mp4")), true);
    let _ = landed_in(Some(&file), Ok::<(), Error>(()), Some(flight("made.mp4")), true);
    assert_eq!(mine(&file), Vec::<String>::new());
    assert_eq!(landed_in(Some(&file), left_wait(), Some(flight("left.mp4")), true), left_wait(), "the result as it was");
    assert_eq!(mine(&file), ["S/DCIM/left.mp4"]);
    // The program closes while the phone copies.
    let under_way = flight("under-way.mp4");
    at_exit_in(&file, false);
    assert_eq!(mine(&file), ["S/DCIM/left.mp4"], "closed without Close EyeCanSee");
    at_exit_in(&file, true);
    assert_eq!(mine(&file), ["S/DCIM/left.mp4", "S/DCIM/under-way.mp4"], "Close EyeCanSee");
    drop(under_way);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A phone made of folders of this computer (mtp-rs's virtual device) with these files.
struct Virtual {
    root: std::path::PathBuf,
    serial: String,
    location: u64,
}

impl Virtual {
    fn new(name: &str, files: &[(&str, usize)]) -> Self {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device};
        let root = folder(name);
        for (path, size) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, vec![b'v'; *size]).unwrap();
            // One date for all: the phone gives it to the second.
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_764_000_000)).unwrap();
        }
        let serial = format!("eyecansee-test-{name}-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let location = register_virtual_device(&config).location_id;
        Virtual { root, serial, location }
    }

    fn has(&self, path: &str) -> bool {
        self.root.join("phone").join(path).exists()
    }
}

impl Drop for Virtual {
    fn drop(&mut self) {
        mtp_rs::virtual_device::unregister_virtual_device(self.location);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// C1 (#354, Piero 27/11 night, choice 1): the phone finished by itself a copy the user had
/// cancelled, or one under way when EyeCanSee was closed with "Close EyeCanSee". When EyeCanSee
/// opens the phone again it removes that copy, and only that: whole, at the name it was written
/// down with, and with its original as it was. A copy cut short stays and is said; one still
/// growing, or on a storage not there, waits for the next time; any other file stays, the
/// original always. On mtp-rs's virtual phone, made of folders of this computer.
#[test]
fn c1_copies_left_removed_when_the_phone_is_seen_again() {
    let _one = super::super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let files = ["a", "b", "c", "d", "f"].map(|n| (format!("phone/Download/{n}.mp4"), 3000));
    let mut all: Vec<(&str, usize)> = files.iter().map(|(p, s)| (p.as_str(), *s)).collect();
    all.extend([("phone/DCIM/a.mp4", 3000), ("phone/DCIM/b.mp4", 1000), ("phone/DCIM/c.mp4", 1000), ("phone/DCIM/d.mp4", 3000), ("phone/DCIM/e.mp4", 3000), ("phone/DCIM/f.mp4", 4000)]);
    all.extend([("phone/DCIM/z.mp4", 3000), ("phone/Pictures/p.mp4", 3000), ("phone/Pictures/.EyeCanSee-copy/p.mp4", 3000)]);
    let phone_files = Virtual::new("c1-seen-again", &all);
    let file = phone_files.root.join(FILE_NAME);
    let phone = Phone::new(&phone_files.serial);
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let date = match rt.block_on(phone.seen("Internal storage/Download/a.mp4")).0 {
        Seen::There(3000, date) => date,
        seen => panic!("the original as the phone shows it: {seen:?}"),
    };
    let now = now();
    let record = |name: &str, size: u64, began: u64| Left {
        serial: phone_files.serial.clone(),
        copy: format!("Internal storage/DCIM/{name}.mp4"),
        size,
        original: format!("Internal storage/Download/{name}.mp4"),
        date: date.clone(),
        began,
        lost: false,
    };
    // "a": under way when EyeCanSee was closed with Close EyeCanSee.
    let a = Flight::start(record("a", 3000, now));
    at_exit_in(&file, true);
    drop(a);
    let long_ago = now - super::super::across::deadline(3000).as_secs() - 1;
    let gone = Left { original: "Internal storage/Download/e.mp4".into(), ..record("e", 3000, now) };
    let changed = Left { date: "2001-01-01T00:00:00".into(), ..record("d", 3000, now) };
    let card = Left { copy: "SD card/DCIM/h.mp4".into(), ..record("h", 3000, now) };
    let hidden = Left { copy: "Internal storage/Pictures/.EyeCanSee-copy/p.mp4".into(), original: "Internal storage/Pictures/p.mp4".into(), ..record("p", 3000, now) };
    let other = Left { serial: "ANOTHER-PHONE".into(), ..record("z", 3000, now) };
    for l in [record("b", 3000, long_ago), record("c", 3000, now), changed, gone, record("f", 3000, now), record("g", 3000, now), card, hidden, other.clone()] {
        remember_in(&file, l);
    }
    let (said, kept) = rt.block_on(phone.tidy_in(&file, now));
    drop(phone);
    drop(rt);
    let removed = |n: &str| Tidied::Removed(format!("Internal storage/DCIM/{n}.mp4"));
    assert_eq!(said, [removed("a"), Tidied::CutShort("Internal storage/DCIM/b.mp4".into())]);
    assert!(kept, "a copy still growing, and one on a card not there");
    let records: Vec<_> = read(&file).into_iter().filter(|l| [&phone_files.serial, &other.serial].contains(&&l.serial)).map(|l| l.copy).collect();
    assert_eq!(records, ["Internal storage/DCIM/c.mp4", "SD card/DCIM/h.mp4", "Internal storage/DCIM/z.mp4"], "kept for the next time, and the other phone's");
    let present: Vec<_> = ["a", "b", "c", "d", "e", "f", "z"].iter().filter(|n| phone_files.has(&format!("DCIM/{n}.mp4"))).copied().collect();
    assert_eq!(present, ["b", "c", "d", "e", "f", "z"], "only the whole copy with its original as it was removed");
    let originals: Vec<_> = ["a", "b", "c", "d", "f"].iter().filter(|n| phone_files.has(&format!("Download/{n}.mp4"))).copied().collect();
    assert_eq!(originals, ["a", "b", "c", "d", "f"], "the originals stay");
    assert!(!phone_files.has("Pictures/.EyeCanSee-copy") && phone_files.has("Pictures/p.mp4"), "the hidden folder of a copy goes, the original stays");
}

/// T.1 (audit 6/12, Windows): a cancelled copy Windows lost (`LOST`, `UNSEEN`) is in none of
/// Windows's listings until the phone is plugged in again (prova W5). Nothing at its name then is
/// no proof it is gone: its record stays, and once the phone shows it whole it is removed. A copy
/// left otherwise (the wait left, over, the phone gone) is shown by the phone's own listing:
/// nothing there, the record goes, as before.
#[test]
fn t1_a_copy_windows_lost_stays_written_down_until_it_is_shown() {
    let _one = super::super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = folder("t1-lost");
    let file = dir.join(FILE_NAME);
    let original = there(100 * MB);
    for id in [unseen::LOST, unseen::UNSEEN, super::super::across::LEFT, "error-phone-timeout", "error-phone-disconnected"] {
        let flight = Flight::start(Left { serial: "T1-LOST".into(), ..left("S/Download/a.mp4", 100 * MB, NOW - 60) });
        let _ = landed_in(Some(&file), Err::<(), Error>((id, "S/DCIM/a.mp4".into())), Some(flight), true);
        let written: Vec<Left> = read(&file).into_iter().filter(|l| l.serial == "T1-LOST").collect();
        assert_eq!(written.len(), 1, "{id}: written down");
        let l = &written[0];
        let lost = [unseen::LOST, unseen::UNSEEN].contains(&id);
        let absent = if lost { Verdict::Keep } else { Verdict::Forget };
        assert_eq!(verdict(l, &Seen::Absent, &original, NOW), absent, "{id}: nothing in the listing");
        assert_eq!(verdict(l, &there(100 * MB), &original, NOW), Verdict::Remove, "{id}: shown whole");
        assert_eq!(verdict(l, &Seen::Absent, &original, l.began + MAX_AGE + 1), Verdict::Forget, "{id}: too old");
        taken_in(&file, "T1-LOST", "S/Download/a.mp4");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// T.1 on mtp-rs's virtual phone: the copy Windows lost, not in the listing of the session where
/// it was lost (the phone opened again after 30 s, or its folder left and opened again), stays
/// written down; in a new session, with the phone showing it whole, it is removed and said.
#[test]
fn t1_a_copy_windows_lost_removed_once_shown() {
    let _one = super::super::busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let phone_files = Virtual::new("t1-lost", &[("phone/Download/a.mp4", 3000), ("phone/DCIM/b.mp4", 1000)]);
    let file = phone_files.root.join(FILE_NAME);
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let date = match rt.block_on(Phone::new(&phone_files.serial).seen("Internal storage/Download/a.mp4")).0 {
        Seen::There(3000, date) => date,
        seen => panic!("the original as the phone shows it: {seen:?}"),
    };
    let copy = "Internal storage/DCIM/a.mp4";
    let flight = Flight::start(Left::new(&phone_files.serial, copy.into(), ("Internal storage/Download/a.mp4", 3000, date)));
    let _ = landed_in(Some(&file), Err::<(), Error>((unseen::LOST, "Internal storage/Download/a.mp4".into())), Some(flight), true);
    let (said, kept) = rt.block_on(Phone::new(&phone_files.serial).tidy_in(&file, now()));
    assert!(said.is_empty(), "nothing done: {said:?}");
    assert!(kept, "the copy Windows does not show stays written down");
    // Plugged in again: the phone shows the copy, whole.
    std::fs::copy(phone_files.root.join("phone/Download/a.mp4"), phone_files.root.join("phone/DCIM/a.mp4")).unwrap();
    let (said, kept) = rt.block_on(Phone::new(&phone_files.serial).tidy_in(&file, now()));
    drop(rt);
    assert_eq!(said, [Tidied::Removed(copy.into())]);
    assert!(!kept, "nothing left to look at");
    assert!(!phone_files.has("DCIM/a.mp4") && phone_files.has("Download/a.mp4"), "the copy removed, the original stays");
}

/// T.5 (audit 6/12): a rename onto the name of a copy left to the phone is refused ("already
/// exists") and keeps the record of that copy, which is removed later as before; a rename that
/// takes a free name drops the record of a copy once left there. Before, the record went before
/// the name was checked. In a process of its own: the record file of the phone is the one of the
/// program (`TEST_FILE`), which other tests running at once would read and write.
#[test]
fn t5_a_refused_rename_keeps_the_copy_left() {
    if crate::audit_family_1::own_folder("mtp::left::tests::t5_a_refused_rename_keeps_the_copy_left") {
        return;
    }
    let phone_files = Virtual::new("t5-rename", &[("phone/Download/a.mp4", 3000), ("phone/Download/b.mp4", 1000)]);
    let file = phone_files.root.join(FILE_NAME);
    *TEST_FILE.lock().unwrap() = Some(file.clone());
    let record = |copy: &str| Left::new(&phone_files.serial, format!("Internal storage/Download/{copy}"), ("Internal storage/DCIM/a.mp4", 3000, "2026-11-24T10:30:05".into()));
    remember_in(&file, record("a.mp4"));
    remember_in(&file, record("c.mp4"));
    let phone = Phone::new(&phone_files.serial);
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let refused = rt.block_on(phone.rename("Internal storage/Download/b.mp4", "a.mp4"));
    let after_refused: Vec<String> = read(&file).into_iter().map(|l| l.copy).collect();
    let renamed = rt.block_on(phone.rename("Internal storage/Download/b.mp4", "c.mp4"));
    let after_renamed: Vec<String> = read(&file).into_iter().map(|l| l.copy).collect();
    drop(phone);
    drop(rt);
    *TEST_FILE.lock().unwrap() = None;
    assert_eq!(refused.map_err(|e| e.0), Err("error-exists"));
    assert_eq!(after_refused, ["Internal storage/Download/a.mp4", "Internal storage/Download/c.mp4"], "the record of the copy left at the name refused");
    assert_eq!(renamed, Ok(()));
    assert_eq!(after_renamed, ["Internal storage/Download/a.mp4"], "a free name taken: what is there now is no copy left");
    assert!(phone_files.has("Download/a.mp4") && phone_files.has("Download/c.mp4") && !phone_files.has("Download/b.mp4"));
}

/// C1 on a real phone, on Windows: a big copy inside its internal storage, made by the phone,
/// cancelled and left while the phone is still copying (as "Close EyeCanSee" leaves it): written
/// down with the size and the date of the original; once the phone is done, a new session
/// removes it, and the original stays. `EYECANSEE_MTP_BIG`: a file the phone takes more than 30 s
/// to copy inside its storage (6 GB on a Redmi Note 9 Pro; 2 GB took 20 s), left as it is; the
/// copy goes to the folder `EyeCanSee-c1` at the top of that storage, removed at the end:
/// `EYECANSEE_MTP=<serial> EYECANSEE_MTP_BIG="<storage>/Download/big.mp4" cargo test --release c1_copy_left_removed_live -- --ignored --nocapture`
/// Windows only: the copy is left to the phone when WPD gives its call up, near 30 s. Through USB
/// (Linux) mtp-rs 0.42 waits for the phone's answer as long as it is connected, so a copy is
/// never left this way there, and Cancel removes it once the phone is done
/// (`mtp_copy_cancel_live`); on Linux the copy is left by closing the program
/// (`closing::c1b_close_eyecansee_live`) or by unplugging the phone.
#[cfg(windows)]
#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial> and EYECANSEE_MTP_BIG"]
fn c1_copy_left_removed_live() {
    let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
    let big = std::env::var("EYECANSEE_MTP_BIG").expect("EYECANSEE_MTP_BIG not set");
    let dir = folder("live");
    let file = dir.join(FILE_NAME);
    *TEST_FILE.lock().unwrap() = Some(file.clone());
    let storage = big.split('/').next().unwrap().to_string();
    let (folder_there, dest) = (format!("{storage}/EyeCanSee-c1/"), format!("{storage}/EyeCanSee-c1/{}", source::name(&big)));
    let rt = tokio::runtime::Runtime::new().unwrap();
    let r: Result<(), String> = rt.block_on(async {
        let size = {
            let phone = Phone::new(&serial);
            phone.list("").await.map_err(|e| format!("open: {e:?}"))?;
            let size = phone.size(&big).await.map_err(|e| format!("size: {e:?}"))?;
            // Deleted at the end: only one made here.
            assert!(!phone.exists(&folder_there).await, "{folder_there} already exists");
            phone.create_dir(&folder_there).await.map_err(|e| format!("folder: {e:?}"))?;
            // Cancel pressed, then the wait left 10 s in, while the phone copies.
            let cancel = std::sync::atomic::AtomicBool::new(true);
            super::super::stay();
            let leave = async {
                tokio::time::sleep(std::time::Duration::from_secs(10)).await;
                super::super::leave();
            };
            let (copied, ()) = futures_util::future::join(phone.copy_inside(&big, &dest, &cancel), leave).await;
            super::super::stay();
            println!("copy: {copied:?}");
            if copied != Err((super::super::across::LEFT, big.clone())) {
                return Err(format!("the copy was not left to the phone (a file it copies before Windows gives the call up, near 30 s?): {copied:?}"));
            }
            size
        };
        let written: Vec<Left> = read(&file).into_iter().filter(|l| l.serial == serial).collect();
        println!("written down: {written:?}");
        if written.len() != 1 || written[0].copy != dest || written[0].size != size || written[0].date.is_empty() {
            return Err(format!("written down: {written:?}"));
        }
        // A new session, as at the next opening: looked at until the phone is done.
        let start = std::time::Instant::now();
        let said = loop {
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
            let phone = Phone::new(&serial);
            let (said, kept) = phone.tidy_in(&file, now()).await;
            println!("{:.0} s: {said:?}, kept {kept}", start.elapsed().as_secs_f32());
            if !kept || start.elapsed() > std::time::Duration::from_secs(600) {
                break said;
            }
        };
        let phone = Phone::new(&serial);
        let (original, copy) = (phone.exists(&big).await, phone.exists(&dest).await);
        if said != [Tidied::Removed(dest.clone())] || !original || copy {
            return Err(format!("said {said:?}, original there {original}, copy there {copy}"));
        }
        Ok(())
    });
    let phone = Phone::new(&serial);
    rt.block_on(async {
        if phone.exists(&dest).await {
            let _ = phone.delete(&dest).await;
        }
        let _ = phone.delete(&folder_there).await;
    });
    *TEST_FILE.lock().unwrap() = None;
    let _ = std::fs::remove_dir_all(&dir);
    assert!(r.is_ok(), "{r:?}");
}

/// The phone unplugged between the question of a name (`Phone::takes_name`, an empty file of
/// that name) and its deletion: the empty file stayed, and the next copy of the file answered
/// "already exists". It is written down and removed when the phone is seen again, only while it
/// is empty: a file put at that name since stays, and nothing is said of either. The name of a
/// folder (`create_dir`) is asked so too, and written down as the file it left there. On Unix: the
/// virtual phone of Windows, a folder of NTFS, takes no "?" in a name, and a name that cannot
/// be refused is not asked. In a process of its own (`TEST_FILE`). Every name is made up.
#[cfg(unix)]
#[test]
fn an_empty_file_left_by_a_name_asked_goes_when_the_phone_is_seen_again() {
    if crate::audit_family_1::own_folder("mtp::left::tests::an_empty_file_left_by_a_name_asked_goes_when_the_phone_is_seen_again") {
        return;
    }
    let phone_files = Virtual::new("asked-left", &[("phone/DCIM/a.jpg", 10)]);
    let file = phone_files.root.join(FILE_NAME);
    *TEST_FILE.lock().unwrap() = Some(file.clone());
    let (first, second, folder) = ("Internal storage/DCIM/what?.mp4", "Internal storage/DCIM/who?.mp4", "Internal storage/DCIM/when?");
    let on_disk = |path: &str| phone_files.root.join("phone").join(path.strip_prefix("Internal storage/").unwrap());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    // The phone goes as soon as it has taken the empty file: its next call fails.
    let serial = phone_files.serial.clone();
    super::super::part::HELD.with(|held| {
        *held.borrow_mut() = Some(Box::new(move |at| {
            if at.contains('?') {
                assert!(mtp_rs::virtual_device::force_operation_wedge(&serial));
            }
            false
        }));
    });
    let phone = Phone::new(&phone_files.serial);
    let data = || futures_util::stream::iter([Ok(bytes::Bytes::from_static(b"made up"))]);
    let sent = [rt.block_on(phone.upload(first, 7, None, data())), rt.block_on(phone.upload(second, 7, None, data())), rt.block_on(phone.create_dir(&format!("{folder}/")))];
    super::super::part::HELD.with(|held| *held.borrow_mut() = None);
    let written: Vec<String> = read(&file).into_iter().map(|l| l.copy).collect();
    let left = [first, second, folder].map(|path| std::fs::metadata(on_disk(path)).map(|m| m.len()).ok());
    drop(phone);
    // Someone's file at the second name meanwhile; then the phone seen again.
    std::fs::write(on_disk(second), b"someone's").unwrap();
    mtp_rs::virtual_device::rescan_virtual_device(&phone_files.serial);
    let phone = Phone::new(&phone_files.serial);
    let tidied = rt.block_on(phone.tidy_in(&file, now()));
    // A copy to the name freed goes.
    let again = rt.block_on(phone.upload(first, 7, None, data()));
    drop(phone);
    drop(rt);
    *TEST_FILE.lock().unwrap() = None;
    assert!(sent.iter().all(Result::is_err), "{sent:?}");
    assert_eq!(written, [first, second, folder], "written down");
    assert_eq!(left, [Some(0); 3], "the empty files left");
    assert_eq!(tidied, (Vec::new(), false), "(said, kept)");
    assert_eq!(std::fs::read(on_disk(second)).ok().as_deref(), Some(&b"someone's"[..]), "a file with bytes stays");
    assert!(!on_disk(folder).exists(), "left by a folder's name");
    assert_eq!(read(&file), Vec::new(), "no record left");
    assert_eq!((again, std::fs::read(on_disk(first)).ok().as_deref()), (Ok(()), Some(&b"made up"[..])), "the name is free again");
}

/// MTPINTANN: a file cancelled once all its bytes were on the phone, which goes before the hidden file is
/// deleted: seen again, however long after, it never has the name of the file, and goes; nothing is said of it. With
/// the phone there nothing is left, no record either. Made-up names and bytes, in a process of its own
/// (`TEST_FILE`).
#[test]
fn a_whole_file_cancelled_does_not_come_back() {
    use super::super::unplugged::Plugged;
    if crate::audit_family_1::own_folder("mtp::left::tests::a_whole_file_cancelled_does_not_come_back") {
        return;
    }
    // Sent in windows, under a hidden name.
    const SIZE: u64 = 48 * MB;
    let plugged = Plugged::new("whole-cancelled", &[("DCIM/a.jpg", vec![1; 10])]);
    let file = crate::audit_family_1::guard().join(FILE_NAME);
    *TEST_FILE.lock().unwrap() = Some(file.clone());
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let names = || {
        let mut names: Vec<_> = std::fs::read_dir(plugged.file("DCIM")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    let phone = |store: &source::Store| match store {
        source::Store::Mtp(phone) => phone.clone(),
        _ => unreachable!("a phone"),
    };
    // Cancel after the last byte; with `cable`, the phone goes at the deletion that follows.
    let cancelled = |name: &str, cable: bool| {
        let given = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let all = given.clone();
        plugged.goes_when(move |what, _| cable && what == "delete" && all.load(Ordering::SeqCst));
        let chunk = bytes::Bytes::from(vec![7u8; MB as usize]);
        let data = futures_util::stream::iter((0..=SIZE / MB).map(move |i| {
            if i < SIZE / MB {
                return Ok(chunk.clone());
            }
            given.store(true, Ordering::SeqCst);
            Err(std::io::Error::from(std::io::ErrorKind::Interrupted))
        }));
        let sent = rt.block_on(phone(&plugged.store).upload(&plugged.path(&format!("DCIM/{name}")), SIZE, None, data));
        assert!(sent.is_err(), "{name}: {sent:?}");
    };
    cancelled("b.mp4", false);
    assert_eq!((names(), read(&file)), (vec!["a.jpg".to_string()], Vec::new()), "cancelled with the phone there");
    cancelled("c.mp4", true);
    let left = names();
    assert!(left.len() == 2 && super::super::part::is_part(&left[0]), "{left:?}");
    assert_eq!(std::fs::metadata(plugged.file("DCIM").join(&left[0])).unwrap().len(), SIZE, "not whole: the test tries nothing");
    let again = plugged.plugged_again();
    let listed: Vec<_> = rt.block_on(again.list(&plugged.path("DCIM/"))).unwrap().files.into_iter().map(|f| f.path).collect();
    assert!(!listed.iter().any(|p| p.ends_with("/c.mp4")) && !names().contains(&"c.mp4".to_string()), "back with its name: {listed:?}");
    let late = now() + 2 * MAX_AGE;
    assert_eq!(rt.block_on(phone(&again).tidy_in(&file, late)), (Vec::new(), false), "(said, kept)");
    assert_eq!((names(), read(&file)), (vec!["a.jpg".to_string()], Vec::new()), "seen again");
    *TEST_FILE.lock().unwrap() = None;
}
