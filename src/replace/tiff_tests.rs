//! A TIFF written over the original is read again before the original is touched (#439), on this
//! computer and on a phone. The files are made here, their pages grey.

use super::*;
use crate::source::Deletion;

/// A made-up TIFF of `n` pages, each of a grey of its own.
fn tiff(n: u8) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    let mut enc = tiff::encoder::TiffEncoder::new(&mut out).unwrap();
    for grey in 0..n {
        enc.write_image::<tiff::encoder::colortype::Gray8>(8, 8, &[grey * 20; 64]).unwrap();
    }
    out.into_inner()
}

/// The files of a folder, by name.
type Files = Vec<(String, Vec<u8>)>;

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

/// A folder of this computer with `scan.tif`, `before`, and what is in it after `save`.
fn on_disk(name: &str, before: &[u8], save: impl AsyncFnOnce(&Store) -> Result<(), source::Error>) -> (Result<(), &'static str>, Files) {
    let dir = std::env::temp_dir().join(format!("eyecansee-replace-tiff-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("scan.tif"), before).unwrap();
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let r = rt().block_on(save(&op)).map_err(|e| e.0);
    let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap())).collect();
    left.sort();
    std::fs::remove_dir_all(&dir).unwrap();
    (r, left)
}

/// What is written comes short, or with a page less, or otherwise in one byte: the original stays
/// where it is, the new file goes, and the error says so.
#[test]
fn tiff_not_written_whole_leaves_the_original() {
    let (before, made) = (tiff(3), tiff(4));
    let mut other = made.clone();
    other[20] ^= 0xFF;
    for (what, written) in [("cut", made[..made.len() - 30].to_vec()), ("a page less", tiff(3)), ("empty", Vec::new()), ("one byte", other)] {
        let (r, left) = on_disk("cut", &before, async |op: &Store| {
            let write = |new: String| async move { op.write_chunks(&new, written.len() as u64, whole(written)).await };
            swap(op, "scan.tif", write, Some(Reread::tiff(made.clone().into(), 4)), Deletion::Permanent, false, None).await.map(|_| ())
        });
        assert_eq!(r, Err("tiff-error-check"), "{what}");
        assert_eq!(left, [("scan.tif".to_string(), before.clone())], "{what}");
    }
}

/// A new file whose pages are not all there is not even written; a whole one, of one page too,
/// takes the place of the original.
#[test]
fn tiff_whole_takes_the_place_of_the_original() {
    let before = tiff(3);
    let save = |data: Vec<u8>| on_disk("whole", &before, async |op: &Store| replace(op, "scan.tif", data, Deletion::Permanent).await);
    let made = tiff(4);
    let (r, left) = save(made[..made.len() - 30].to_vec());
    assert_eq!((r, left), (Err("tiff-error-cut"), vec![("scan.tif".to_string(), before.clone())]));
    for data in [tiff(1), tiff(2), crate::tiff_file::rewrite::keep(&before, &[1]).unwrap(), b"not a TIFF".to_vec()] {
        assert_eq!(save(data.clone()), (Ok(()), vec![("scan.tif".to_string(), data)]));
    }
}

/// The same on mtp-rs's virtual phone: the new file is read again under its hidden name.
#[test]
fn tiff_read_again_on_a_phone() {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let root = std::env::temp_dir().join(format!("eyecansee-replace-tiff-phone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Pictures")).unwrap();
    let file = root.join("Pictures/scan.tif");
    std::fs::write(&file, tiff(3)).unwrap();
    let serial = format!("eyecansee-test-tiff-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    let rt = rt();
    let path = "Internal storage/Pictures/scan.tif";
    let short = tiff(2);
    let cut = rt.block_on(swap(&phone, path, |new| async { let new = new; phone.write_chunks(&new, short.len() as u64, whole(short)).await }, Some(Reread::tiff(tiff(4).into(), 4)), Deletion::Permanent, false, None));
    let there = std::fs::read(&file);
    let saved = rt.block_on(replace(&phone, path, tiff(4), Deletion::Permanent));
    drop((phone, rt));
    unregister_virtual_device(device.location_id);
    let after = std::fs::read(&file);
    let names = std::fs::read_dir(root.join("Pictures")).unwrap().count();
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(cut.map(|_| ()).map_err(|e| e.0), Err("tiff-error-check"));
    assert_eq!(there.unwrap(), tiff(3), "the original changed");
    assert_eq!((saved, after.unwrap(), names), (Ok(()), tiff(4), 1));
}
