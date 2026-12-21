//! TD3, measured: the thumbnails of a phone's photos, as the grid makes them today (`generate`:
//! the whole photo read, then decoded), against a read of only the start of each photo, and
//! whether that start holds the small picture the camera writes in the photo (EXIF, its second
//! JPEG). Photos of `TD3_DIR` only read, the smallest first; the thumbnails go to the tests' own
//! cache. `TD3_DIR`: "<storage>/DCIM/Camera/", or "/DCIM/Camera/" in the phone's first storage.
//! `EYECANSEE_MTP=<serial> TD3_DIR=/DCIM/Camera/ TD3_HEAD=131072 cargo test --release
//! td3_phone_thumbnails_live -- --ignored --nocapture`

use std::time::{Duration, Instant};

use super::*;

/// The second JPEG inside the first segment of `head` (EXIF's thumbnail): its width and height,
/// its bytes and where it ends; `None` when the start holds none whole.
fn embedded(head: &[u8]) -> Option<(u32, u32, usize, usize)> {
    let start = head.windows(3).skip(2).position(|w| w == [0xFF, 0xD8, 0xFF])? + 2;
    let len = head[start..].windows(2).position(|w| w == [0xFF, 0xD9])? + 2;
    let img = image::load_from_memory(&head[start..start + len]).ok()?;
    Some((img.width(), img.height(), len, start + len))
}

#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial> and TD3_DIR"]
fn td3_phone_thumbnails_live() {
    let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
    let dir = std::env::var("TD3_DIR").expect("TD3_DIR not set (a folder of photos of the phone)");
    let head_len: u64 = std::env::var("TD3_HEAD").map_or(128 << 10, |s| s.parse().unwrap());
    let op = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
    let base = format!("mtp://{serial}/");
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        // "/DCIM/Camera/": in the phone's first storage.
        let dir = match dir.strip_prefix('/') {
            Some(rel) => format!("{}{rel}", op.list("").await.unwrap().dirs[0]),
            None => dir,
        };
        let mut files: Vec<File> = op.list(&dir).await.unwrap().files.into_iter().filter(|f| f.path.to_lowercase().ends_with(".jpg")).collect();
        files.sort_by_key(|f| f.size);
        let (mut today, mut heads, mut found) = (Duration::ZERO, Duration::ZERO, 0);
        for f in &files {
            let name = source::name(&f.path).to_string();
            let t = Instant::now();
            let made = generate(&op, &base, f.clone(), || true).await.map(|img| img.resolution());
            let whole = t.elapsed();
            let t = Instant::now();
            let head = op.read_range(&f.path, 0, head_len).await.unwrap();
            let start = t.elapsed();
            let inside = embedded(&head);
            println!("{name}: {} KB, thumbnail today {made:?} in {whole:?}; first {} KB in {start:?}, its picture: {inside:?}", f.size >> 10, head.len() >> 10);
            (today, heads) = (today + whole, heads + start);
            found += usize::from(inside.is_some());
        }
        println!("{} photos: today {today:?}, starts only {heads:?}; a picture inside the start in {found}", files.len());
    });
}
