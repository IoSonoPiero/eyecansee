//! TD3 through the grid's own way (`generate`), on mtp-rs's virtual phone: a phone's JPEG gets
//! the picture inside it as its thumbnail, and one whose picture inside is damaged gets the
//! photo itself, as before. Made-up photos: blue with noise, and a red picture inside.

use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

use super::*;
use crate::exif_thumb::tests::{Inside, jpeg, photo};

/// A blue photo with noise, so that its JPEG is longer than the start read (`exif_thumb::HEAD`).
fn noisy_blue(w: u32, h: u32) -> Vec<u8> {
    let mut seed = 12345u32;
    let img = image::RgbImage::from_fn(w, h, |_, _| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        let n = (seed >> 24) as u8 / 4;
        image::Rgb([20 + n, 20 + n, 200 + n / 2])
    });
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95).encode_image(&img).unwrap();
    out
}

/// The colour in the middle of a thumbnail.
fn middle(img: &ColorImage) -> [u8; 3] {
    let [w, h] = img.resolution();
    let c = img.pixels()[(h / 2) * w + w / 2];
    [c.r(), c.g(), c.b()]
}

#[test]
fn td3_a_phones_photo_gets_the_picture_inside_it_unless_damaged() {
    let root = std::env::temp_dir().join(format!("eyecansee-td3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("DCIM")).unwrap();
    let main = noisy_blue(1024, 768);
    let red = jpeg(320, 240, [220, 30, 30], 0);
    let junk = vec![0x5Au8; 3000];
    let inside = |thumb| Inside { thumb: Some(thumb), orientation: 1, pixels: None };
    let good = photo(&main, &inside(&red)).0;
    assert!(good.len() as u64 > crate::exif_thumb::HEAD, "the photo must be longer than the start read: {}", good.len());
    std::fs::write(root.join("DCIM/good.jpg"), &good).unwrap();
    std::fs::write(root.join("DCIM/damaged.jpg"), photo(&main, &inside(&junk)).0).unwrap();
    let serial = format!("eyecansee-test-td3-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let location = register_virtual_device(&config).location_id;
    let op = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
    let base = format!("mtp://{serial}/");
    let made = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let files = op.list("Internal storage/DCIM/").await.unwrap().files;
        let mut made = Vec::new();
        for name in ["good.jpg", "damaged.jpg"] {
            let f = files.iter().find(|f| f.path.ends_with(name)).unwrap().clone();
            made.push(generate(&op, &base, f, || true).await.map(|img| (img.resolution(), middle(&img))));
        }
        made
    });
    unregister_virtual_device(location);
    let _ = std::fs::remove_dir_all(&root);
    let (size, colour) = made[0].clone().unwrap();
    assert!(colour[0] > 150 && colour[2] < 100, "good.jpg: the picture inside, red: {colour:?}");
    assert_eq!(size, [256, 192], "scaled to the thumbnail's side");
    let (size, colour) = made[1].clone().unwrap();
    assert!(colour[2] > 150 && colour[0] < 100, "damaged.jpg: the photo itself, blue: {colour:?}");
    assert_eq!(size, [256, 192]);
}
