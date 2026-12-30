//! C1B (#354): "Close EyeCanSee" while the phone copies a file inside one storage, along the way
//! the program really takes: the paste of the app, the question of the ✕, the close of the window
//! (`eframe::App::on_exit`, then the app dropped, as eframe does), the end of the process; then a
//! new process opens the phone and the copy goes. Each in a process of its own (`own_folder_phases`),
//! with the same settings and data, as a program closed and started again.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use eframe::egui::Key;

use super::*;
use crate::audit_family_1::{Harness, guard, own_folder_phases, phase};

/// The file of the copies left, where the program keeps it (in the data folder of the run).
fn the_file() -> PathBuf {
    let file = data_file().expect("a data folder");
    *TEST_FILE.lock().unwrap() = Some(file.clone());
    file
}

/// The app at `address`, its first listing waited for up to `secs` (a real phone opens slower).
fn opened(address: &str, secs: u64) -> Harness {
    let mut h = Harness::start(address);
    h.until_within(secs, |app| !app.files().is_empty(), "the folder listed");
    h
}

/// Copy `src` of the place open in `h`, then paste into `dir`, as Ctrl+C and Ctrl+V do; then the
/// phone at work for `LONG_WORK` seconds (what the ✕ asks about), `secs` at most.
fn paste(h: &mut Harness, src: &str, dir: &str, secs: u64) {
    let op = h.app.loader.as_ref().unwrap().store();
    h.app.clip = Some(crate::transfer::Clip { op, base: h.app.base.clone(), paths: vec![src.to_string()], cut: false, text: String::new() });
    h.app.paste(Some(dir.to_string()));
    h.until_within(secs, |app| app.transfer.is_some(), "the paste started");
    h.until_within(secs, |_| super::super::working_long().is_some(), "the phone copying by itself for seconds");
}

/// The ✕, then "Close EyeCanSee" (the button left of the one highlighted), then the window closed
/// as eframe closes it: `on_exit`, and the app dropped (its runtime ends the copy under way).
fn close_eyecansee(mut h: Harness) {
    assert!(!h.close(), "the window closed with the phone at work, without asking");
    assert!(h.app.ending.quit_phone.asking.is_some(), "no question");
    h.frame(Vec::new());
    h.key(Key::ArrowLeft);
    h.key(Key::Enter);
    h.frame(Vec::new());
    assert!(super::super::leaving() && h.app.ending.quit_after_transfer, "Close EyeCanSee not answered");
    assert!(h.close(), "the window did not close after Close EyeCanSee");
    eframe::App::on_exit(&mut h.app);
    drop(h);
}

/// The records of the copies left of the phone `serial` in `file`.
fn records(file: &Path, serial: &str) -> Vec<Left> {
    read(file).into_iter().filter(|l| l.serial == serial).collect()
}

/// The phone of this test: mtp-rs's virtual phone, made of the folder `root`.
fn virtual_phone(serial: &str, root: &Path) -> u64 {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device};
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.to_path_buf(), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.into(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: Duration::from_millis(50), ..Default::default() };
    register_virtual_device(&config).location_id
}

const NAME: &str = "mtp::left::closing::c1b_close_eyecansee_then_the_copy_goes";

/// C1B (P7 of Piero, 5/12): Close EyeCanSee during a copy the phone makes inside one storage
/// writes the copy down before the process ends; the program started again opens the phone and
/// removes the copy, which the phone finished meanwhile, and says so; the original stays. On
/// mtp-rs's virtual phone, which copies at once: the copy is held (`HOLD`) as a phone copying a
/// big file, and in the second process the phone has finished it.
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn c1b_close_eyecansee_then_the_copy_goes() {
    if own_folder_phases(NAME, &[], &["close", "reopen"]) {
        return;
    }
    let serial = "eyecansee-test-c1b";
    let root = guard().join("phone");
    let (original, copy) = ("Internal storage/Download/big.mp4", "Internal storage/DCIM/big.mp4");
    let file = the_file();
    match phase().as_str() {
        "close" => {
            std::fs::create_dir_all(root.join("DCIM")).unwrap();
            std::fs::create_dir_all(root.join("Download")).unwrap();
            std::fs::write(root.join("Download/big.mp4"), vec![b'v'; 3000]).unwrap();
            let device = virtual_phone(serial, &root);
            HOLD.store(true, Ordering::Relaxed);
            let mut h = opened(&format!("mtp://{serial}/Internal storage/Download/"), 10);
            paste(&mut h, original, "Internal storage/DCIM/", 10);
            close_eyecansee(h);
            HOLD.store(false, Ordering::Relaxed);
            mtp_rs::virtual_device::unregister_virtual_device(device);
            let written = records(&file, serial);
            assert_eq!(written.iter().map(|l| (l.copy.as_str(), l.original.as_str(), l.size)).collect::<Vec<_>>(), [(copy, original, 3000)], "the copy under way not written down at the close");
            assert!(!written[0].date.is_empty(), "no date of the original: {written:?}");
        }
        "reopen" => {
            // The phone finished the copy by itself after the program closed.
            std::fs::copy(root.join("Download/big.mp4"), root.join("DCIM/big.mp4")).unwrap();
            let device = virtual_phone(serial, &root);
            // Not waited for in the grid: the copy may go before it is drawn.
            let mut h = Harness::start(&format!("mtp://{serial}/Internal storage/DCIM/"));
            let said = Tidied::Removed(copy.to_string());
            h.until(|app| app.phone_left_box.as_ref().is_some_and(|b| b.said.contains(&said)), "the copy removed, and said in the box");
            drop(h);
            mtp_rs::virtual_device::unregister_virtual_device(device);
            assert!(!root.join("DCIM/big.mp4").exists() && root.join("Download/big.mp4").exists(), "the copy goes, the original stays");
            assert!(records(&file, serial).is_empty() && !file.exists(), "the record stays after the copy went");
        }
        other => panic!("phase {other:?}"),
    }
}

const LIVE: &str = "mtp::left::closing::c1b_close_eyecansee_live";

/// C1B on a real phone, along the way the program takes (as `c1b_close_eyecansee_then_the_copy_goes`):
/// in a first process the app copies `EYECANSEE_MTP_BIG` into the folder `EyeCanSee-c1` at the
/// top of its storage (made by the test), the phone copying it by itself; after 2 s the ✕, Close
/// EyeCanSee, the window closed and the process ended. The copy must be written down. A second
/// process opens that folder, again every 10 s until the phone is done, until the copy goes, and
/// the box in the corner says so (5 minutes at most: each process is a test run without `--ignored`, which
/// the guardian of the tests stops after 10); the original stays. At the end the copy, if
/// still there, and the folder are removed. A file the phone copies in more than 3 s (2 GB):
/// `EYECANSEE_MTP=<serial> EYECANSEE_MTP_BIG="<storage>/Download/prova-2GB.mp4" cargo test --release c1b_close_eyecansee_live -- --ignored --nocapture`
#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial> and EYECANSEE_MTP_BIG"]
fn c1b_close_eyecansee_live() {
    let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
    let big = std::env::var("EYECANSEE_MTP_BIG").expect("EYECANSEE_MTP_BIG not set");
    if own_folder_phases(LIVE, &[], &["close", "reopen"]) {
        return;
    }
    let storage = big.split('/').next().unwrap().to_string();
    let (there, dest) = (format!("{storage}/EyeCanSee-c1/"), format!("{storage}/EyeCanSee-c1/{}", source::name(&big)));
    let file = the_file();
    let rt = tokio::runtime::Runtime::new().unwrap();
    match phase().as_str() {
        "close" => {
            rt.block_on(async {
                let phone = Phone::new(&serial);
                // Deleted at the end: only one made here.
                assert!(!phone.exists(&there).await, "{there} already exists");
                phone.create_dir(&there).await.expect("the folder EyeCanSee-c1 not made");
            });
            std::fs::write(guard().join("made"), "").unwrap();
            let mut h = opened(&format!("mtp://{serial}/{}", source::parent(&big)), 60);
            paste(&mut h, &big, &there, 60);
            close_eyecansee(h);
            let written = records(&file, &serial);
            println!("written down: {written:?}");
            assert!(written.len() == 1 && written[0].copy == dest && written[0].original == big && !written[0].date.is_empty(), "the copy under way not written down at the close: {written:?}");
        }
        "reopen" => {
            assert!(guard().join("made").exists(), "{there} not made by this test");
            let start = Instant::now();
            let mut said = None;
            while said.is_none() && !records(&file, &serial).is_empty() && start.elapsed() < Duration::from_secs(300) {
                std::thread::sleep(Duration::from_secs(10));
                let mut h = Harness::start(&format!("mtp://{serial}/{there}"));
                let end = Instant::now() + Duration::from_secs(60);
                let gone = Tidied::Removed(dest.clone());
                let removed = |h: &Harness| h.app.phone_left_box.as_ref().is_some_and(|b| b.said.contains(&gone));
                while Instant::now() < end && !removed(&h) {
                    h.frame(Vec::new());
                    std::thread::sleep(Duration::from_millis(50));
                }
                said = h.app.phone_left_box.as_ref().map(|b| b.said.clone()).filter(|_| removed(&h));
                println!("{:.0} s: box {said:?}, written down {:?}", start.elapsed().as_secs_f32(), records(&file, &serial));
            }
            let (original, copy) = rt.block_on(async {
                let phone = Phone::new(&serial);
                let found = (phone.exists(&big).await, phone.exists(&dest).await);
                if found.1 {
                    let _ = phone.delete(&dest).await;
                }
                let _ = phone.delete(&there).await;
                found
            });
            println!("said {said:?}, original there {original}, copy there {copy}");
            assert!(original && !copy, "original there {original}, copy there {copy}");
            assert!(said.is_some_and(|s| s.contains(&Tidied::Removed(dest.clone()))), "the box did not say the copy went");
        }
        other => panic!("phase {other:?}"),
    }
}
