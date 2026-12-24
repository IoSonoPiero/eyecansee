//! How many pixels each file of a folder has, for its order by resolution in the details view
//! (#449, `pixel_order`): from the cache all at once, the missing ones from the start of the files.

use std::sync::Weak;
use std::time::Duration;

use super::{Loader, Msg};
use crate::source::{File, Store};
use crate::thumb_details::version;
use crate::thumb_queue::{HEAD, video_info};
use crate::{decode, thumbcache};

/// How long the order waits for what is not in the cache: a small folder is in order whole, a large
/// one with what is known by then. The rows move once for a click, never while the rest comes.
const SORT_WITHIN: Duration = Duration::from_secs(1);

fn count(info: &crate::thumb_details::Info) -> Option<u64> {
    info.pixels.map(|[w, h]| u64::from(w) * u64::from(h))
}

impl Loader {
    /// The pixels of `files`, each with whether it may be read when the cache does not say, one
    /// after the other in the background. It stops once `of` is gone: another order or folder.
    pub(crate) fn load_pixels(&self, of: Weak<()>, files: Vec<(File, bool)>) {
        let (op, tx, ctx, base) = (self.op.clone(), self.tx.clone(), self.ctx.clone(), self.base.clone());
        self.rt.spawn(async move {
            let tell = |found, sort| {
                let _ = tx.send(Msg::Pixels { of: of.clone(), found, sort });
                // Those that come after the order show nothing by themselves.
                if sort {
                    ctx.request_repaint();
                }
            };
            let (listed, may_read): (Vec<File>, Vec<bool>) = files.into_iter().unzip();
            let source = base.clone();
            let Ok((infos, listed)) = tokio::task::spawn_blocking(move || (thumbcache::load_infos(&source, &listed), listed)).await else {
                return tell(Vec::new(), true);
            };
            let (mut found, mut missing) = (Vec::new(), Vec::new());
            for ((file, may_read), info) in listed.into_iter().zip(may_read).zip(infos) {
                match info {
                    Some(info) => found.push((version(&file), count(&info))),
                    None if may_read => missing.push(file),
                    None => {}
                }
            }
            log!("order by resolution: {} from the cache, {} to read", found.len(), missing.len());
            tell(found, missing.is_empty());
            let read = async {
                for file in missing {
                    if of.strong_count() == 0 {
                        return;
                    }
                    if let Some(pixels) = measure(&op, &base, &file).await {
                        tell(vec![(version(&file), pixels)], false);
                    }
                }
                tell(Vec::new(), true);
            };
            tokio::pin!(read);
            if tokio::time::timeout(SORT_WITHIN, &mut read).await.is_err() {
                tell(Vec::new(), true);
                read.await;
            }
        });
    }
}

/// The pixels of `file`, `Some(None)` when it has none or its start does not say; `None`: not read,
/// to be tried again. Never a file read whole (Piero, 23/12, #449), a video least of all.
async fn measure(op: &Store, base: &str, file: &File) -> Option<Option<u64>> {
    let path = &file.path;
    // Deleted, moved or renamed since the click: asked for, the phone lists its whole folder.
    if let Store::Mtp(phone) = op
        && !phone.known(path)
    {
        return None;
    }
    if decode::is_audio(path) || crate::thumb_queue::without_pixels(path) {
        return Some(None);
    }
    // Kept meanwhile, with its thumbnail.
    let (b, f) = (base.to_string(), file.clone());
    if let Some(info) = tokio::task::spawn_blocking(move || thumbcache::load_info(&b, &f)).await.ok()? {
        return Some(count(&info));
    }
    if decode::is_played(path) {
        return video_info(op, base, file).await.map(|info| count(&info));
    }
    let (head, name) = (op.read_range(path, 0, HEAD.min(file.size)).await.ok()?, path.clone());
    // Not kept in the cache: which way it is up comes with its thumbnail.
    let header = tokio::task::spawn_blocking(move || decode::header(&head, &name)).await;
    Some(header.ok().flatten().map(|h| u64::from(h.size[0]) * u64::from(h.size[1])))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The start of a file at most: a size further on is not known, nothing of a sound, a PDF, a
    /// model or an encrypted file is read; one that cannot be read is tried again, not taken for one without a size.
    #[test]
    fn never_read_whole() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let op = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
            let mut png = Vec::new();
            image::DynamicImage::new_rgb8(40, 20).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
            // Longer than its picture: only its start is read.
            png.resize(3_000_000, 0);
            let made_up = vec![7; 3_000_000];
            // Its directory after the picture: its start does not say how large it is.
            let mut tiff = Vec::new();
            image::DynamicImage::new_rgb8(1000, 1000).write_to(&mut std::io::Cursor::new(&mut tiff), image::ImageFormat::Tiff).unwrap();
            let head = Some(HEAD);
            for (name, bytes, wanted, read) in [
                ("large.png", Some(&png), Some(Some(800)), head),
                ("no-size.jpg", Some(&made_up), Some(None), head),
                ("directory-last.tif", Some(&tiff), Some(None), head),
                ("no-size.dng", Some(&made_up), Some(None), head),
                ("sound.mp3", Some(&made_up), Some(None), Some(0)),
                #[cfg(feature = "pdf")]
                ("pages.pdf", Some(&made_up), Some(None), Some(0)),
                ("model.stl", Some(&made_up), Some(None), Some(0)),
                ("sealed.png.age", Some(&made_up), Some(None), Some(0)),
                ("gone.png", None, None, None),
            ] {
                if let Some(bytes) = bytes {
                    op.write(name, bytes.clone()).await.unwrap();
                }
                let file = File { path: name.into(), size: 3_000_000, modified: String::new() };
                crate::source::BYTES_READ.with(|n| n.set(0));
                assert_eq!(measure(&Store::Dal(op.clone()), "test-pixels/", &file).await, wanted, "{name}");
                if let Some(read) = read {
                    assert_eq!(crate::source::BYTES_READ.with(std::cell::Cell::get), read, "{name}: bytes read");
                }
            }
        });
    }

    /// A phone (mtp-rs's, made of a folder of this computer): files deleted, renamed or moved while
    /// the others are read are not asked for, each one was the whole folder listed again; nor is it
    /// for the `.SRT` a video does not have.
    #[test]
    fn files_gone_from_a_phone_cost_no_listing() {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-pixels-gone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("DCIM/other")).unwrap();
        for name in ["a", "b", "c", "d", "e"] {
            image::RgbImage::new(40, 20).save(root.join(format!("DCIM/{name}.png"))).unwrap();
        }
        std::fs::write(root.join("DCIM/f.mp4"), b"made up").unwrap();
        let serial = format!("eyecansee-test-pixels-gone-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: Duration::from_millis(50), ..Default::default() };
        let location = register_virtual_device(&config).location_id;
        let phone = std::sync::Arc::new(crate::mtp::Phone::new(&serial));
        let op = Store::Mtp(phone.clone());
        let base = format!("mtp://{serial}/");
        let listings = || crate::mtp::READ.with(|r| r.borrow().len());
        let (read, asked) = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            // As the order asks them: all of the folder at the click.
            let files = op.list("Internal storage/DCIM/").await.unwrap().files;
            assert_eq!(files.len(), 6);
            let mut read = vec![measure(&op, &base, &files[0]).await];
            phone.delete(&files[1].path).await.unwrap();
            op.rename(&files[2].path, "z.png").await.unwrap();
            op.move_into(&files[3].path, "Internal storage/DCIM/other/", "d.png").await.unwrap();
            let before = listings();
            for file in &files[1..] {
                read.push(measure(&op, &base, file).await);
            }
            (read, listings() - before)
        });
        unregister_virtual_device(location);
        let _ = std::fs::remove_dir_all(&root);
        let sized = Some(Some(800));
        assert_eq!(read[..5], [sized, None, None, None, sized]);
        assert_eq!(asked, 0, "the folder listed again");
    }
}
