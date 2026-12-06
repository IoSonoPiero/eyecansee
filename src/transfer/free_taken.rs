//! Q42 (4/12): a file a paste writes under a name it saw free ("Keep both", a file new there) is
//! never written over an item that took that name meanwhile: the copy stops with "already exists",
//! as on this computer (`claim`). On a phone the item there was deleted and replaced, from this
//! computer (`Phone::upload`) and inside the phone (`Phone::copy_inside`). Here on mtp-rs's
//! virtual phone, made of folders of this computer, with the name taken before the copy.

use super::*;
use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

#[test]
fn q42_a_name_taken_meanwhile_on_a_phone_is_not_written_over() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let root = std::env::temp_dir().join(format!("eyecansee-q42-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["phone/Pictures", "phone/DCIM", "pc"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::fs::write(root.join("phone/Pictures/x.jpg"), "theirs").unwrap();
    std::fs::write(root.join("phone/DCIM/a.jpg"), "ours").unwrap();
    std::fs::write(root.join("pc/a.jpg"), "ours").unwrap();
    let pc = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(root.join("pc").to_str().unwrap())).unwrap());
    let serial = format!("eyecansee-test-q42-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    let dest = "Internal storage/Pictures/x.jpg";
    let there = || std::fs::read_to_string(root.join("phone/Pictures/x.jpg")).ok();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let outcome = |r: Result<(), Fail>| match r {
        Ok(()) => Ok(()),
        Err(Fail::Stop(e) | Fail::Source(e)) => Err(e),
    };
    let p = Progress::default();
    let from_pc = rt.block_on(copy_file(&pc, "a.jpg", (&phone, dest, Some(false)), 4, &p));
    let from_pc = (outcome(from_pc), there());
    let inside = rt.block_on(copy_file(&phone, "Internal storage/DCIM/a.jpg", (&phone, dest, Some(false)), 4, &p));
    let inside = (outcome(inside), there());
    drop((phone, rt));
    unregister_virtual_device(device.location_id);
    std::fs::remove_dir_all(&root).unwrap();
    let kept = (Err(("error-exists", "x.jpg".to_string())), Some("theirs".to_string()));
    assert_eq!(from_pc, kept, "from this computer");
    assert_eq!(inside, kept, "inside the phone");
}

/// #422 (audit 6/12, 2.12): a name taken meanwhile with other capitals ("X.JPG" where the paste
/// saw "x.jpg" free) was still free for the check, which compared names as they are: Android
/// takes them for one file and writes over it [Inference from its sources]. Here on mtp-rs's
/// virtual phone over a folder of Linux, which keeps both: the outcome is what counts.
#[test]
fn i422_a_name_taken_with_other_capitals_on_a_phone_is_not_free() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let root = std::env::temp_dir().join(format!("eyecansee-i422-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["phone/Pictures", "phone/DCIM", "pc"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::fs::write(root.join("phone/Pictures/X.JPG"), "theirs").unwrap();
    std::fs::write(root.join("phone/Pictures/Y.JPG"), "theirs").unwrap();
    std::fs::write(root.join("phone/DCIM/a.jpg"), "ours").unwrap();
    std::fs::write(root.join("pc/a.jpg"), "ours").unwrap();
    let pc = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(root.join("pc").to_str().unwrap())).unwrap());
    let serial = format!("eyecansee-test-i422-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let outcome = |r: Result<(), Fail>| match r {
        Ok(()) => Ok(()),
        Err(Fail::Stop(e) | Fail::Source(e)) => Err(e),
    };
    let p = Progress::default();
    let from_pc = outcome(rt.block_on(copy_file(&pc, "a.jpg", (&phone, "Internal storage/Pictures/x.jpg", Some(false)), 4, &p)));
    let inside = outcome(rt.block_on(copy_file(&phone, "Internal storage/DCIM/a.jpg", (&phone, "Internal storage/Pictures/y.jpg", Some(false)), 4, &p)));
    // By the names as they are: on Windows the folder ignores capitals, "x.jpg" is "X.JPG".
    let mut there: Vec<_> = std::fs::read_dir(root.join("phone/Pictures")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    there.sort();
    drop((phone, rt));
    unregister_virtual_device(device.location_id);
    std::fs::remove_dir_all(&root).unwrap();
    let kept = |n: &str| Err(("error-exists", n.to_string()));
    assert_eq!((from_pc, inside, there), (kept("x.jpg"), kept("y.jpg"), vec!["X.JPG".to_string(), "Y.JPG".to_string()]), "(from this computer, inside the phone, names there)");
}
