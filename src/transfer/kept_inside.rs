//! Audit 6/12 T.4 (#357), inside one phone: a picture open from a phone is kept on this computer,
//! and the saves of the viewer read that copy when the file has the same size. A paste with
//! "Replace" over it from the same phone is made by the phone itself (`Phone::copy_inside`), not
//! through `replace::write_replacing`, which drops the copy: here too it must go, or a Save right
//! after (BMP, TIFF: same size) turns the picture of before in place of the one pasted. On
//! mtp-rs's virtual phone, made of folders of this computer.

use super::*;
use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

#[test]
fn t4_a_paste_inside_the_phone_over_an_open_picture_drops_its_copy() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let bmp = |rgb: [u8; 3]| {
        let mut b = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(64, 48, image::Rgb(rgb))).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Bmp).unwrap();
        b
    };
    let (before, pasted) = (bmp([200, 0, 0]), bmp([0, 0, 200]));
    assert_eq!(before.len(), pasted.len());
    let root = std::env::temp_dir().join(format!("eyecansee-t4-inside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["phone/DCIM", "phone/Pictures"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    std::fs::write(root.join("phone/DCIM/a.bmp"), &before).unwrap();
    std::fs::write(root.join("phone/Pictures/a.bmp"), &pasted).unwrap();
    let serial = format!("eyecansee-test-t4-inside-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.join("phone"), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    let path = "Internal storage/DCIM/a.bmp";
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let opened = rt.block_on(crate::view_memory::read(&phone, path, None, crate::view_memory::Use::View, false)).is_ok();
    let kept_before = rt.block_on(crate::open_copy::kept(&phone, path)).is_some();
    let p = Progress::default();
    let r = rt.block_on(copy_file(&phone, "Internal storage/Pictures/a.bmp", (&phone, path, Some(true)), pasted.len() as u64, &p));
    let kept = rt.block_on(crate::open_copy::kept(&phone, path));
    let on_phone = std::fs::read(root.join("phone/DCIM/a.bmp")).unwrap();
    crate::open_copy::forget(&phone, path);
    drop((phone, rt));
    unregister_virtual_device(device.location_id);
    std::fs::remove_dir_all(&root).unwrap();
    assert!(opened && kept_before, "the picture opened and kept on this computer");
    assert!(r.is_ok(), "the copy inside the phone failed");
    assert!(on_phone == pasted, "the paste replaced the file on the phone");
    assert!(kept.is_none_or(|k| k == pasted), "the copy of the picture of before used for the one pasted");
}
