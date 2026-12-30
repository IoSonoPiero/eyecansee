//! USBW: a file pasted on a USB stick reaches it as it is counted (`stick::Steps`), on every way
//! a paste writes on this computer. The stick is a folder the test calls so (`stick::pretend`).

use super::*;
use crate::stick::pretend;

/// 20 MB, made up.
const BIG: usize = 20 << 20;

/// A new file and one replaced, 20 MB each: waited for every 8 MB, not only at the end. Until then
/// the box had said 100% with everything still in the memory of the computer. A small file on the
/// stick, and a big one on another disk, wait only at their end, as before.
#[test]
fn a_big_file_reaches_the_stick_in_steps() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let dir = std::env::temp_dir().join(format!("eyecansee-usbw-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["from", "stick", "disk"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(dir.join("from/big.mp4"), vec![7u8; BIG]).unwrap();
    std::fs::write(dir.join("from/small.jpg"), vec![7u8; 3 << 20]).unwrap();
    std::fs::write(dir.join("stick/there.mp4"), b"old").unwrap();
    // As OpenDAL makes its root: on Windows "\\?\C:\…", which does not start with "C:\…".
    let real = dir.canonicalize().unwrap();
    pretend::plug(&real.join("stick"));
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let waits = |from: &str, to: &str, existed| {
        let p = Progress::default();
        let size = std::fs::metadata(dir.join(from)).unwrap().len();
        assert!(rt.block_on(copy_file(&op, from, (&op, to, Some(existed)), size, &p)).is_ok(), "{to}");
        assert_eq!(std::fs::metadata(dir.join(to)).unwrap().len(), size, "{to}: whole");
        pretend::waits(&real).len()
    };
    let new = waits("from/big.mp4", "stick/big.mp4", false);
    let replaced = waits("from/big.mp4", "stick/there.mp4", true);
    let small = waits("from/small.jpg", "stick/small.jpg", false);
    let elsewhere = waits("from/big.mp4", "disk/big.mp4", false);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((new, replaced), (2, 2), "waits of a new file, of one replaced");
    assert_eq!((small, elsewhere), (0, 0), "waits of a small file, of a file on another disk");
}

/// By hand, in a folder of a real stick (`EYECANSEE_STICK`), or of a disk whose writes are held
/// back, called a stick with `EYECANSEE_PRETEND=1`: a paste of 100 MB, its length once the box
/// said 100%, and how long Cancel takes a third of the way. Random bytes, removed at the end.
#[ignore = "needs a USB stick"]
#[test]
fn save_live_usbw_paste_on_a_stick() {
    let Some(stick) = std::env::var_os("EYECANSEE_STICK").map(PathBuf::from) else { return };
    let size = 100u64 << 20;
    let rt = tokio::runtime::Runtime::new().unwrap();
    let from_dir = std::env::temp_dir().join(format!("eyecansee-usbw-live-{}", std::process::id()));
    let to_dir = stick.join(format!("eyecansee-usbw-live-to-{}", std::process::id()));
    std::fs::create_dir_all(&from_dir).unwrap();
    std::fs::create_dir_all(&to_dir).unwrap();
    if std::env::var_os("EYECANSEE_PRETEND").is_some() {
        pretend::plug(&to_dir);
    }
    let mut x = 88172645463325252u64;
    let random: Vec<u8> = (0..size / 8).flat_map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x.to_le_bytes() }).collect();
    std::fs::write(from_dir.join("big.bin"), random).unwrap();
    // Windows flushes only a file opened to be written.
    std::fs::File::options().write(true).open(from_dir.join("big.bin")).unwrap().sync_all().unwrap();
    let store = |d: &std::path::Path| Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(d.to_str().unwrap())).unwrap());
    let (from, to) = (store(&from_dir), store(&to_dir));
    for cancel_at in [size, size / 3] {
        let p = Progress::default();
        let start = Instant::now();
        let (copied, reached) = rt.block_on(async {
            let watch = async {
                let wait = crate::test_wait::Wait::within(600);
                while p.done.load(Ordering::Relaxed) < cancel_at {
                    wait.check(|| format!("{cancel_at} bytes copied"));
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
                p.cancel.store(cancel_at < size, Ordering::Relaxed);
                start.elapsed()
            };
            tokio::join!(copy_file(&from, "big.bin", (&to, "big.bin", Some(false)), size, &p), watch)
        });
        let all = start.elapsed();
        println!("{} MB counted after {reached:.1?}, ended {:.1?} later, whole: {}, waits: {}", cancel_at >> 20, all - reached, copied.is_ok(), pretend::waits(&to_dir).len());
        assert_eq!(copied.is_ok(), cancel_at == size);
        assert_eq!(to_dir.join("big.bin").exists(), cancel_at == size, "a copy stopped leaves nothing");
        let _ = std::fs::remove_file(to_dir.join("big.bin"));
    }
    let _ = std::fs::remove_dir_all(&from_dir);
    let _ = std::fs::remove_dir_all(&to_dir);
}
