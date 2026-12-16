//! TFD (16/12): a move with Replace on one phone or server is a rename, and there a rename goes
//! only onto a free name. The item there was deleted first: when the rename then failed, it was
//! lost, and the moved file stayed where it was. It steps aside under its hidden name now, and is
//! deleted only once the moved file has its name; a rename that fails gives it its name back.
//! On the FTP server of `ftp::tests::fake` (its folder `in-refused`) and on mtp-rs's virtual phone.

use super::*;
use crate::ftp::tests::fake::{self, ELSE, IN_REFUSED};
use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

/// The fake FTP server, `loop/a.jpg` cut to be moved with Replace onto `in-refused/a.jpg`.
fn ftp() -> (Store, std::sync::Arc<fake::Seen>, Clip) {
    let (target, seen) = fake::start();
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    let clip = Clip { op: server.clone(), base: "ftp://test-tfd/".into(), paths: vec!["loop/a.jpg".into()], cut: true, text: String::new() };
    (server, seen, clip)
}

/// The rename of the moved file refused by the server: the file there keeps its name and its
/// content, nothing is left under a hidden name, and the file goes to be copied over it, as one
/// that is there (`exists`).
#[test]
fn tfd_ftp_a_rename_refused_keeps_the_file_there() {
    let (server, seen, clip) = ftp();
    let dest = format!("{IN_REFUSED}/a.jpg");
    let planned = ("loop/a.jpg".to_string(), dest.clone(), true, Vec::new());
    let rt = tokio::runtime::Runtime::new().unwrap();
    let left = rt.block_on(renamed_on_device(&clip, (&server, &format!("{IN_REFUSED}/")), planned, (&mut Vec::new(), &Progress::default())));
    let there = rt.block_on(server.read(&dest)).ok();
    assert!(!seen.deleted(IN_REFUSED, "a.jpg"), "the file there was deleted (rename: {left:?})");
    assert_eq!(there.as_deref(), Some(ELSE), "the file there");
    assert_eq!(seen.names(IN_REFUSED), ["a.jpg"], "left aside");
    assert_eq!(left, Ok(Some(("loop/a.jpg".to_string(), dest, true, Vec::new()))));
}

/// The whole paste: the rename refused, and the copy after it too (the server writes nothing in
/// that folder). The move stops with an error, and both files stay as they were.
#[test]
fn tfd_ftp_a_move_that_fails_keeps_the_file_there() {
    let (server, seen, clip) = ftp();
    let replace = HashMap::from([("loop/a.jpg".to_string(), Choice::Replace)]);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (gone, r) = rt.block_on(run(&clip, &server, "ftp://test-tfd/", &format!("{IN_REFUSED}/"), &replace, &Progress::default()));
    assert!(r.is_err(), "{r:?}");
    assert!(gone.is_empty(), "{gone:?}");
    assert!(!seen.deleted(IN_REFUSED, "a.jpg"), "the file there was deleted (paste: {r:?})");
    assert_eq!(rt.block_on(server.read(&format!("{IN_REFUSED}/a.jpg"))).ok().as_deref(), Some(ELSE), "the file there");
    assert_eq!(seen.names(IN_REFUSED), ["a.jpg"], "left aside");
    assert!(seen.names("loop").contains(&"a.jpg".to_string()), "the moved file");
}

/// A move with Replace on mtp-rs's virtual phone, over folders of this computer: `DCIM/a.jpg`
/// ("ours") onto `Pictures/a.jpg` ("theirs"). `fail`: the moved file gone from under the phone
/// after the paste saw it, so that its move fails, as one the phone refuses (for root too, unlike
/// a file without permissions: the CI runs as root). What `renamed_on_device` gave, the names in
/// `Pictures` and the content of `Pictures/a.jpg`.
fn on_the_phone(fail: bool) -> (Result<Option<Planned>, Error>, Vec<String>, Option<String>) {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let root = std::env::temp_dir().join(format!("eyecansee-tfd-{}-{fail}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["phone/Pictures", "phone/DCIM"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::fs::write(root.join("phone/Pictures/a.jpg"), "theirs").unwrap();
    std::fs::write(root.join("phone/DCIM/a.jpg"), "ours").unwrap();
    // A made-up serial, for the tests.
    let serial = format!("eyecansee-test-tfd-{}-{fail}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    let (src, dest) = ("Internal storage/DCIM/a.jpg", "Internal storage/Pictures/a.jpg");
    let clip = Clip { op: phone.clone(), base: format!("mtp://{serial}/"), paths: vec![src.into()], cut: true, text: String::new() };
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let left = rt.block_on(async {
        // As the paste: both folders read, the handles known.
        phone.names("Internal storage/DCIM/").await.unwrap();
        phone.names("Internal storage/Pictures/").await.unwrap();
        if fail {
            std::fs::remove_file(root.join("phone/DCIM/a.jpg")).unwrap();
        }
        let planned = (src.to_string(), dest.to_string(), true, Vec::new());
        renamed_on_device(&clip, (&phone, "Internal storage/Pictures/"), planned, (&mut Vec::new(), &Progress::default())).await
    });
    let mut names: Vec<_> = std::fs::read_dir(root.join("phone/Pictures")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    let there = std::fs::read_to_string(root.join("phone/Pictures/a.jpg")).ok();
    drop((phone, rt));
    unregister_virtual_device(device.location_id);
    std::fs::remove_dir_all(&root).unwrap();
    (left, names, there)
}

/// On a phone, a move that fails: the file there stays, under its name.
#[test]
fn tfd_phone_a_move_that_fails_keeps_the_file_there() {
    let (left, names, there) = on_the_phone(true);
    assert_eq!((there.as_deref(), names), (Some("theirs"), vec!["a.jpg".to_string()]), "the file there, and the names of its folder (move: {left:?})");
}

/// On a phone, a move that works: the moved file takes the name, the file there goes, nothing is
/// left under a hidden name.
#[test]
fn tfd_phone_a_move_replaces_the_file_there() {
    let (left, names, there) = on_the_phone(false);
    assert_eq!((left, there.as_deref(), names), (Ok(None), Some("ours"), vec!["a.jpg".to_string()]));
}
