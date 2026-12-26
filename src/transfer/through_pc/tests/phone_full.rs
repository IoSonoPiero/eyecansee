//! A big file of a phone on its way to the memory card through this computer, with no room for it there.
//! The phone is mtp-rs's virtual one, two folders of this computer; its files are made up.

use super::*;
use crate::mtp::{DISCONNECTED, TESTS};
use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

/// A phone with `a.mp4`, of `BIG` bytes, in its own storage, and an empty card.
struct Phone {
    dir: PathBuf,
    device: u64,
    store: Store,
}

impl Phone {
    /// `room`: the free bytes of the card.
    fn new(what: &str, room: u64) -> Phone {
        let dir = own_dir(&format!("phone-{what}"));
        for d in ["inner", "card", "stage"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        std::fs::write(dir.join("inner/a.mp4"), vec![7; BIG as usize]).unwrap();
        let serial = format!("eyecansee-test-card-{what}-{}", std::process::id());
        let storage = |name: &str, folder: &str, capacity| VirtualStorageConfig { description: name.into(), capacity, backing_dir: dir.join(folder), read_only: false };
        let storages = vec![storage("Inner", "inner", 1 << 30), storage("Card", "card", room)];
        let config = VirtualDeviceConfig { serial: serial.clone(), storages, watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config).location_id;
        Phone { dir, device, store: Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial))) }
    }

    /// The file `name` copied to the card.
    async fn copy(&self, name: &str, p: &Progress) -> Result<(), Error> {
        let to = format!("Card/{name}");
        copied(&self.dir.join("stage"), &self.store, (&format!("Inner/{name}"), &to), BIG, p).await
    }

    fn card(&self) -> Vec<String> {
        all_in(&self.dir.join("card"))
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        unregister_virtual_device(self.device);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `copy_via` the folder `stage` inside one phone, to a free name. However it ends, nothing stays in
/// `stage`, and after an error nothing is counted.
async fn copied(stage: &Path, phone: &Store, (src, dest): (&str, &str), size: u64, p: &Progress) -> Result<(), Error> {
    let r = copy_via(stage, phone, src, (phone, dest, Some(false)), size, &p.cancel, p).await;
    let r = r.map(drop).map_err(|(Fail::Stop(e) | Fail::Source(e))| e);
    assert_eq!((files_in(stage), p.done.load(Ordering::Relaxed)), (0, if r.is_ok() { size } else { 0 }), "{r:?}");
    r
}

/// The room on the card is asked before the file is read: one byte short of the file and the margin, the
/// phone is said full, also for a file that is not there; with just enough, the file arrives.
#[test]
fn a_card_without_room_is_said_before_the_file_is_read() {
    let _one = TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let short = Phone::new("short", BIG + PHONE_MARGIN - 1);
    for name in ["a.mp4", "missing.mp4"] {
        let r = rt.block_on(short.copy(name, &Progress::default()));
        assert_eq!((r, short.card()), (Err(("error-phone-space", name.to_string())), Vec::new()));
    }
    let enough = Phone::new("enough", BIG + PHONE_MARGIN);
    assert_eq!(rt.block_on(enough.copy("a.mp4", &Progress::default())), Ok(()));
    assert_eq!(enough.card(), ["a.mp4"]);
    assert!(std::fs::read(enough.dir.join("card/a.mp4")).unwrap() == vec![7; BIG as usize], "not whole");
}

/// The room taken by another file while this one is read into the computer: the phone refuses it, and
/// is said full; nothing of it stays on the card, under its name or a hidden one, and the original does.
#[test]
fn a_card_that_fills_up_meanwhile_keeps_nothing_of_the_file() {
    let _one = TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (phone, p) = (Phone::new("meanwhile", BIG + PHONE_MARGIN), Progress::default());
    let fills = async {
        let wait = crate::test_wait::Wait::new();
        while p.staging.lock().unwrap().is_none() {
            wait.check(|| "the file being read".into());
            tokio::task::yield_now().await;
        }
        assert_eq!(*p.staging.lock().unwrap(), Some(Staging::Reading));
        std::fs::File::create(phone.dir.join("card/other.mp4")).unwrap().set_len(PHONE_MARGIN + 1).unwrap();
    };
    let (r, ()) = tokio::runtime::Runtime::new().unwrap().block_on(async { tokio::join!(phone.copy("a.mp4", &p), fills) });
    assert_eq!(r.map_err(|e| e.0), Err("error-phone-full"));
    assert_eq!(phone.card(), ["other.mp4"]);
    assert_eq!(std::fs::metadata(phone.dir.join("inner/a.mp4")).unwrap().len(), BIG, "the original");
}

/// The cable out as the phone is asked for its room: it is said unplugged, not full.
#[test]
fn a_phone_gone_as_its_room_is_asked_is_not_full() {
    let _one = TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let made_up = b"made up for the tests".to_vec();
    let size = made_up.len() as u64;
    let phone = crate::mtp::unplugged::Plugged::new("room", &[("DCIM/a.mp4", made_up)]);
    std::fs::create_dir_all(phone.file("Arrived")).unwrap();
    phone.goes_when(|call, _| call == "storage_info");
    let stage = own_dir("phone-gone");
    let paths = (phone.path("DCIM/a.mp4"), phone.path("Arrived/a.mp4"));
    let r = tokio::runtime::Runtime::new().unwrap().block_on(copied(&stage, &phone.store, (&paths.0, &paths.1), size, &Progress::default()));
    std::fs::remove_dir_all(&stage).unwrap();
    assert_eq!(r.map_err(|e| e.0), Err(DISCONNECTED));
    assert!(phone.asked()[0].starts_with("storage_info "), "{:?}", phone.asked());
    assert_eq!((files_in(&phone.file("Arrived")), files_in(&phone.file("DCIM"))), (0, 1));
}
