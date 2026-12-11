//! Whether the phone open still answers, asked while nothing else is (`place_watch`, P102W):
//! on Windows a phone whose USB interface was switched off stays in the list of devices, and the
//! folder shown, read from memory (`check_dir`), looked fine for minutes.

use super::*;

/// Tests: the serials of the phones asked by `answers`.
#[cfg(test)]
pub(crate) static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl Phone {
    /// Whether the phone answers, the folder `dir` shown (Piero, 11/12: a real request, light):
    /// its list of storages, asked to it now. Not the information of one storage, which mtp-rs
    /// on Windows (WPD) reads without telling when it fails; the list fails as the listing of a
    /// folder does, on the same call (`EnumObjects`), seen on a session broken on Windows (1/11,
    /// 0x802a0002). Only for this check: `check_dir` serves the thumbnails and the copy too.
    pub async fn answers(&self, dir: &str) -> Result<(), Error> {
        #[cfg(test)]
        ASKED.lock().unwrap().push(self.serial.clone());
        self.storages().await?;
        let (device, _) = self.open.get().ok_or((NOT_FOUND, dir.to_string()))?;
        self.queued("storages", dir, device.storages()).await.map(|_| ()).map_err(error)
    }
}

/// mtp-rs's virtual phone, made of a folder of this computer with `Pictures/a.jpg`.
#[cfg(test)]
pub(crate) fn virtual_phone(test: &str) -> (String, u64, std::path::PathBuf) {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device};
    let root = std::env::temp_dir().join(format!("eyecansee-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("Pictures")).unwrap();
    std::fs::write(root.join("Pictures/a.jpg"), "a").unwrap();
    let serial = format!("eyecansee-test-{test}-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.clone(), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    (serial, register_virtual_device(&config).location_id, root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mtp_rs::virtual_device::{force_operation_wedge, unregister_virtual_device};

    /// P102W (Windows, 11/12): a phone that stops answering, its folder already read, was never
    /// found out while nothing was asked of it: the check of the folder shown read the phone's
    /// handles from memory, Ok, and at the top of the phone did not even look. Its check asks the
    /// phone now, in a folder and at the top: the next command failing, the check fails.
    #[test]
    fn the_check_asks_the_phone() {
        let _one = TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        for (i, dir) in ["Internal storage/Pictures/", "Internal storage/", ""].into_iter().enumerate() {
            let (serial, location, root) = virtual_phone(&format!("alive{i}"));
            let phone = Phone::new(&serial);
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let (before, after) = rt.block_on(async {
                phone.list("Internal storage/Pictures/").await.unwrap();
                let before = phone.answers(dir).await;
                assert!(force_operation_wedge(&serial), "no session open");
                (before, phone.answers(dir).await)
            });
            drop((phone, rt));
            unregister_virtual_device(location);
            let _ = std::fs::remove_dir_all(&root);
            assert_eq!(before, Ok(()), "{dir:?}: the phone answering");
            assert!(after.is_err(), "{dir:?}: the phone not answering found fine");
        }
    }
}
