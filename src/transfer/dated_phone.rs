//! DT (6/12): a file of this computer pasted on a phone keeps its modification date, as on this
//! computer's disks (#381), both under a free name and over a file already there. MTP takes the
//! date only with the file (`Phone::upload`). Here on mtp-rs's virtual phone, made of folders of
//! this computer, which dates the file as Android does (`futimens` after the data).

use super::*;
use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

#[test]
fn dt_a_file_pasted_on_a_phone_keeps_its_date() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let root = std::env::temp_dir().join(format!("eyecansee-dt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["phone/DCIM", "pc"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    // 15/7/2025 10:20:30 UTC: a summer date, so an hour of zone or daylight saving would show.
    let then = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_752_574_830);
    for name in ["a.jpg", "b.jpg"] {
        std::fs::write(root.join("pc").join(name), "ours").unwrap();
        crate::source::set_modified(&root.join("pc").join(name), then).unwrap();
    }
    std::fs::write(root.join("phone/DCIM/b.jpg"), "theirs, longer").unwrap();
    let pc = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(root.join("pc").to_str().unwrap())).unwrap());
    let serial = format!("eyecansee-test-dt-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let p = Progress::default();
    let free = rt.block_on(copy_file(&pc, "a.jpg", (&phone, "Internal storage/DCIM/a.jpg", Some(false)), 4, &p)).is_ok();
    let over = rt.block_on(copy_file(&pc, "b.jpg", (&phone, "Internal storage/DCIM/b.jpg", Some(true)), 4, &p)).is_ok();
    drop((phone, rt));
    unregister_virtual_device(device.location_id);
    let on_phone = |name: &str| {
        let file = root.join("phone/DCIM").join(name);
        (std::fs::read_to_string(&file).ok(), std::fs::metadata(&file).and_then(|m| m.modified()).ok())
    };
    let (a, b) = (on_phone("a.jpg"), on_phone("b.jpg"));
    std::fs::remove_dir_all(&root).unwrap();
    assert!(free && over, "both copies made");
    assert_eq!(a, (Some("ours".to_string()), Some(then)), "under a free name");
    assert_eq!(b, (Some("ours".to_string()), Some(then)), "over a file already there");
}

/// DT on a real phone, on each of its storages: a file of this computer pasted under a free name
/// and over a file already there keeps its date; the phone lists it in its own zone, read here in
/// the computer's (the same, as for every phone at home). Also prints the date of a copy the phone
/// makes itself (`copy_inside`), not checked. Works in a new folder `EyeCanSee-data/` of each
/// storage, deleted at the end:
/// `EYECANSEE_MTP=<serial> cargo test dt_pasted_on_a_phone_live -- --ignored --nocapture`
#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn dt_pasted_on_a_phone_live() {
    let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
    let root = std::env::temp_dir().join(format!("eyecansee-dt-live-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let then = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_752_574_830);
    for name in ["a.jpg", "b.jpg"] {
        std::fs::write(root.join(name), "ours").unwrap();
        crate::source::set_modified(&root.join(name), then).unwrap();
    }
    let pc = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(root.to_str().unwrap())).unwrap());
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let phone = std::sync::Arc::new(crate::mtp::Phone::new(&serial));
        let storages = phone.list("").await.unwrap().dirs;
        let store = Store::Mtp(phone.clone());
        let mut results = Vec::new();
        for storage in &storages {
            let dir = format!("{storage}EyeCanSee-data/");
            assert!(!phone.exists(&dir).await, "{dir} already exists");
            phone.create_dir(&dir).await.unwrap();
            let theirs = bytes::Bytes::from_static(b"theirs, longer");
            phone.upload(&format!("{dir}b.jpg"), theirs.len() as u64, None, futures_util::stream::iter([Ok(theirs)])).await.unwrap();
            let p = Progress::default();
            let free = copy_file(&pc, "a.jpg", (&store, &format!("{dir}a.jpg"), Some(false)), 4, &p).await.is_ok();
            let over = copy_file(&pc, "b.jpg", (&store, &format!("{dir}b.jpg"), Some(true)), 4, &p).await.is_ok();
            let inside = phone.copy_inside(&format!("{dir}a.jpg"), &format!("{dir}c.jpg"), &AtomicBool::new(false)).await.is_ok();
            let listed = phone.list(&dir).await.unwrap().files;
            let date = |name: &str| listed.iter().find(|f| f.path == format!("{dir}{name}")).map(|f| f.modified.clone());
            let (a, b, c) = (date("a.jpg"), date("b.jpg"), date("c.jpg"));
            println!("{storage}: a.jpg {a:?}, b.jpg {b:?}, copy by the phone c.jpg {c:?} ({inside})");
            phone.delete(&dir).await.unwrap();
            results.push((storage.clone(), free && over, a, b));
        }
        let _ = std::fs::remove_dir_all(&root);
        let at = |d: &Option<String>| d.as_deref().and_then(crate::human::parse_modified).and_then(|t| std::time::SystemTime::try_from(t).ok());
        for (storage, made, a, b) in results {
            assert!(made, "{storage}: both copies made");
            assert_eq!((at(&a), at(&b)), (Some(then), Some(then)), "{storage}: the original's date");
        }
    });
}
