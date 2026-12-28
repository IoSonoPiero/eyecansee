//! The folder the new files go into: made by the work when it is not there, and taken away again
//! when nothing was saved in it (cancelled at once, or every file failed), so that no empty folder
//! stays behind. Only one this work made, only if still empty, never one that was there.

use crate::source::{self, Store};

/// The folder the files go into, and whether it was made here: a server's starting folder for
/// `home`, made first if `create`.
pub(super) async fn made(out: &Store, dest: String, create: bool, home: bool) -> Result<(String, bool), source::Error> {
    let dest = match (out, home) {
        (Store::Sftp(server), true) => server.home().await?,
        (Store::Ftp(server), true) => server.home().await?,
        _ => dest,
    };
    let new = create && absent(out, &dest).await;
    if create {
        crate::stick::undone(out, &dest, out.create_dir(&dest).await).await?;
    }
    Ok((dest, new))
}

/// Nothing is at the folder `dir`, as the one above says and it says itself (an FTP server may not
/// list a hidden one). Also one with other capitals counts as there, the same folder on Windows
/// and on a phone; so does an answer that does not come.
async fn absent(out: &Store, dir: &str) -> bool {
    let own = source::name(dir);
    out.names(&source::parent(dir)).await.is_ok_and(|names| !names.iter().any(|n| source::same_name(n, own))) && !out.is_dir(dir).await
}

/// `dir`, made here and with nothing saved in it, goes if still empty (`Store::remove_empty_dir`: on
/// this computer, on a phone and on the servers). If it cannot, it stays, as before.
pub(super) async fn unused(out: &Store, dir: &str) {
    let r = out.remove_empty_dir(dir).await;
    log!("batch: nothing saved in {dir:?}, made for it: removed {r:?}");
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    use crate::batch::{Dest, Job, Progress, run};
    use crate::encode::Format;
    use crate::source::Store;

    /// A folder with a small picture (`a.png`) and a file that is none (`bad.png`).
    fn pictures(what: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-made-dir-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbImage::from_pixel(4, 3, image::Rgb([9, 99, 199])).save(dir.join("a.png")).unwrap();
        std::fs::write(dir.join("bad.png"), b"not a picture").unwrap();
        dir
    }

    /// `names` of `from` converted into `from`/out/, cancelled at once if `cancel`.
    fn converted(op: &Store, from: &str, names: &[&str], job: Job, cancel: bool) -> Arc<Progress> {
        let p = Arc::new(Progress::default());
        p.cancel.store(cancel, Ordering::Relaxed);
        let to = Dest { op: op.clone(), dir: format!("{from}out/"), create: true, home: false };
        let paths = names.iter().map(|n| format!("{from}{n}")).collect();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(run(op, paths, to, job, p.clone()));
        assert!(p.finished.load(Ordering::Relaxed));
        p
    }

    fn here(dir: &Path) -> Store {
        Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap())
    }

    fn to(format: Format) -> Job {
        Job { format: Some(format), ..Default::default() }
    }

    /// CONVV: Convert cancelled before it wrote anything, or with every file failed, left the
    /// subfolder it had made, empty; in every format, a single PDF too. One with a file in it stays.
    #[test]
    fn an_unused_folder_goes() {
        let dir = pictures("goes");
        let op = here(&dir);
        let one_pdf = || Job { one_pdf: Some("All.pdf".into()), ..to(Format::Pdf) };
        for (what, names, job, cancel) in [
            ("cancelled", &["a.png"][..], to(Format::Jpeg), true),
            ("failed", &["bad.png"], to(Format::Webp), false),
            ("PDF cancelled", &["a.png"], one_pdf(), true),
            ("PDF failed", &["bad.png"], one_pdf(), false),
        ] {
            let p = converted(&op, "", names, job, cancel);
            assert!(p.saved.lock().unwrap().is_empty(), "{what}");
            assert!(!dir.join("out").exists(), "{what}: the empty folder stayed");
        }
        let p = converted(&op, "", &["bad.png", "a.png"], to(Format::Jpeg), false);
        assert_eq!((p.saved.lock().unwrap().as_slice(), p.failed.lock().unwrap().len()), (&["out/a.jpg".to_string()][..], 1));
        assert!(dir.join("out/a.jpg").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A folder that was there stays, empty or not, also with other capitals (the same one on
    /// Windows); so does one made here in which something else was put meanwhile.
    #[test]
    fn a_folder_that_was_there_stays() {
        let dir = pictures("stays");
        let op = here(&dir);
        std::fs::create_dir(dir.join("out")).unwrap();
        converted(&op, "", &["a.png"], to(Format::Jpeg), true);
        converted(&op, "", &["bad.png"], to(Format::Jpeg), false);
        assert!(dir.join("out").is_dir(), "empty, but not of this work");
        std::fs::rename(dir.join("out"), dir.join("OUT")).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        assert!(!rt.block_on(super::absent(&op, "out/")), "OUT taken for another folder");
        std::fs::rename(dir.join("OUT"), dir.join("out")).unwrap();
        std::fs::write(dir.join("out/other.txt"), b"of another program").unwrap();
        rt.block_on(super::unused(&op, "out/"));
        assert_eq!(std::fs::read(dir.join("out/other.txt")).unwrap(), b"of another program");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The same on a phone (mtp-rs's virtual one, made of a folder of this computer): the folder
    /// made goes, one that was there stays.
    #[test]
    fn on_a_phone_too() {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = pictures("phone");
        let serial = format!("eyecansee-test-made-dir-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: dir.clone(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let op = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
        let mut there = Vec::new();
        for (names, cancel) in [(&["a.png"][..], true), (&["bad.png"], false), (&["a.png"], false), (&["a.png"], true)] {
            converted(&op, "Internal storage/", names, to(Format::Jpeg), cancel);
            there.push(dir.join("out").is_dir());
        }
        drop(op);
        unregister_virtual_device(device.location_id);
        let left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).filter(|n| n.to_string_lossy().starts_with('.')).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(there, [false, false, true, true]);
        assert!(left.is_empty(), "left aside: {left:?}");
    }

    /// Convert into a new folder whose name the phone refuses (24/12): said once, with the name,
    /// and nothing is there.
    #[test]
    fn a_folder_the_phone_refuses_is_said() {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = pictures("refused");
        // A made-up serial.
        let serial = format!("eyecansee-test-made-refused-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: dir.clone(), read_only: false };
        let device = register_virtual_device(&VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, ..Default::default() });
        let op = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
        let refused = if cfg!(windows) { "what?".to_string() } else { "\u{e8}".repeat(200) };
        let p = Arc::new(Progress::default());
        let to = Dest { op: op.clone(), dir: format!("Internal storage/{refused}/"), create: true, home: false };
        let paths = ["a.png", "bad.png"].map(|n| format!("Internal storage/{n}")).to_vec();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(run(&op, paths, to, self::to(Format::Jpeg), p.clone()));
        drop((op, rt));
        unregister_virtual_device(device.location_id);
        let left = std::fs::read_dir(&dir).unwrap().count();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(p.finished.load(Ordering::Relaxed) && p.saved.lock().unwrap().is_empty());
        assert_eq!(*p.failed.lock().unwrap(), [(crate::mtp::NAME_REFUSED, refused)]);
        assert_eq!(left, 2, "left on the phone");
    }

    /// The same on a real server, in a folder of its own deleted at the end.
    /// `EYECANSEE_SFTP=sftp://user:password@host:port/folder/ cargo test unused_folder_server_live -- --ignored`
    #[test]
    #[ignore = "needs a real server: EYECANSEE_SFTP or EYECANSEE_FTP"]
    fn unused_folder_server_live() {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (op, top, _) = rt.block_on(crate::kept::tests::server_dir(secs));
        let dir = pictures("server");
        rt.block_on(async {
            op.create_dir(&top).await.unwrap();
            for name in ["a.png", "bad.png"] {
                crate::replace::write_whole(&op, &format!("{top}{name}"), std::fs::read(dir.join(name)).unwrap()).await.unwrap();
            }
        });
        let work = |names: &[&str], cancel| {
            let p = Arc::new(Progress::default());
            p.cancel.store(cancel, Ordering::Relaxed);
            let to_dir = Dest { op: op.clone(), dir: format!("{top}out/"), create: true, home: false };
            rt.block_on(run(&op, names.iter().map(|n| format!("{top}{n}")).collect(), to_dir, to(Format::Jpeg), p));
            rt.block_on(op.names(&top)).unwrap().iter().any(|n| n.trim_end_matches('/') == "out")
        };
        let there = [work(&["a.png"], true), work(&["bad.png"], false), work(&["a.png"], false), work(&["a.png"], true)];
        rt.block_on(op.delete(&top, crate::source::Deletion::Permanent)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(there, [false, false, true, true]);
    }
}
