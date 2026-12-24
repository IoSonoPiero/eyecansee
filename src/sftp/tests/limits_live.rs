//! The pieces of a read on real servers (24/12, `limits.rs`): a server that allows reads of
//! 256 KiB and more, and how fast a file comes. `EYECANSEE_SFTP` as for `sftp_live`; with a key,
//! `EYECANSEE_SSH_KEY` and `EYECANSEE_SSH_DIR` as for `key_live.rs` (an OpenSSH server on
//! 127.0.0.1 will do for the speed). Each test in a new folder, deleted at the end; made-up data.

use std::time::Instant;

use crate::source::grown::Span;
use crate::source::{self, Deletion, File, Store};

/// `n` bytes that differ from piece to piece.
fn pattern(n: usize) -> Vec<u8> {
    (0..n as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
}

/// A picture of `side` × `side` made-up pixels as a BMP (`side` a multiple of 4: no padding).
fn bmp(side: u32) -> Vec<u8> {
    let pixels = pattern((side * side * 3) as usize);
    let mut file = b"BM".to_vec();
    for n in [54 + pixels.len() as u32, 0, 54, 40, side, side, 24 << 16 | 1, 0, pixels.len() as u32, 2835, 2835, 0, 0] {
        file.extend(n.to_le_bytes());
    }
    file.extend(pixels);
    file
}

/// The server of `EYECANSEE_SFTP`, logged in with the key of `EYECANSEE_SSH_KEY` if there is one,
/// its `base`, and a new folder made there.
async fn place() -> (Store, String, String) {
    let s = source::open(&std::env::var("EYECANSEE_SFTP").expect("EYECANSEE_SFTP not set")).unwrap();
    let op = match std::env::var("EYECANSEE_SSH_KEY") {
        Ok(key) => Store::Sftp(super::key_live::server(&key, "").0),
        Err(_) => s.op.clone(),
    };
    let Store::Sftp(server) = &op else { panic!("not SFTP") };
    let home = server.home().await.unwrap();
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let dir = format!("{}eyecansee-test-pieces-{secs}/", if s.home { &home } else { &s.dir });
    op.create_dir(&dir).await.unwrap();
    (op, s.base, dir)
}

/// Pictures of 300 KB, 5 MB and 200 MB written to the server, then each read whole, copied to
/// this computer as a paste does, and its thumbnail made: the same bytes each time. On a server
/// that allows reads of 256 KiB and more, no file over 262135 bytes came before 24/12.
/// `EYECANSEE_SFTP=sftp://user:password@host:port/folder/ cargo test sftp_large_pieces_live -- --ignored --nocapture`
#[test]
#[ignore = "needs a real SFTP server, best one whose limits allow reads of 256 KiB and more: EYECANSEE_SFTP"]
fn sftp_large_pieces_live() {
    use crate::transfer::{Clip, Progress, run};
    let local = std::env::temp_dir().join(format!("eyecansee-sftp-pieces-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&local);
    std::fs::create_dir_all(&local).unwrap();
    let here = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(local.to_str().unwrap())).unwrap());
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (op, base, dir) = place().await;
        let Store::Sftp(server) = &op else { panic!("not SFTP") };
        let c = server.session().await.unwrap();
        println!("limits: {:?}; pieces of {} (read) and {} (write)", c.raw.limits().await.ok(), c.read_len, c.write_len);
        drop(c);
        let mut failed = Vec::new();
        for (name, side) in [("300kb.bmp", 316), ("5mb.bmp", 1292), ("200mb.bmp", 8164)] {
            let (data, path) = (bmp(side), format!("{dir}{name}"));
            super::write(&op, &path, &data).await;
            assert_eq!(op.size(&path).await, Ok(data.len() as u64), "{name} written");
            let t = Instant::now();
            let whole = op.read(&path).await;
            println!("{name}, {} bytes: read whole in {:.1?}: {:?}", data.len(), t.elapsed(), whole.as_ref().map(Vec::len));
            let t = Instant::now();
            let clip = Clip { op: op.clone(), base: base.clone(), paths: vec![path.clone()], cut: false, text: String::new() };
            let (_, copied) = run(&clip, &here, "test-local://", "", &std::collections::HashMap::new(), &Progress::default()).await;
            println!("{name}: copied in {:.1?}: {copied:?}", t.elapsed());
            let same = std::fs::read(local.join(name)).is_ok_and(|d| d == data);
            let t = Instant::now();
            let thumb = crate::thumb_queue::thumbnail(&op, &base, File { path, size: data.len() as u64, modified: String::new() }).await.map(|img| [img.width(), img.height()]);
            println!("{name}: thumbnail in {:.1?}: {thumb:?}", t.elapsed());
            if !(whole.is_ok_and(|d| d == data) && copied.is_ok() && same && thumb.is_ok()) {
                failed.push(name);
            }
        }
        op.delete(&dir, Deletion::Permanent).await.unwrap();
        assert!(failed.is_empty(), "not read, copied and shown whole: {failed:?}");
    });
    let _ = std::fs::remove_dir_all(&local);
}

/// A measure, nothing asserted on the times: a file of `EYECANSEE_SFTP_MB` MiB (200) read three
/// times whole and three times as a copy reads it, and a file of 262135 bytes (one piece before
/// 24/12 on a server that allows it, two since) read 30 times. To compare two builds.
/// `EYECANSEE_SFTP=… cargo test --release sftp_read_speed_live -- --ignored --nocapture`
#[test]
#[ignore = "a measure, in --release, --nocapture; needs a real SFTP server: EYECANSEE_SFTP"]
fn sftp_read_speed_live() {
    let mb: usize = std::env::var("EYECANSEE_SFTP_MB").ok().and_then(|n| n.parse().ok()).unwrap_or(200);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (op, _, dir) = place().await;
        let Store::Sftp(server) = &op else { panic!("not SFTP") };
        println!("SPEED pieces of {} bytes (read)", server.session().await.unwrap().read_len);
        let (big, small) = (format!("{dir}big.bin"), format!("{dir}small.bin"));
        super::write(&op, &big, &pattern(mb << 20)).await;
        super::write(&op, &small, &pattern(262_135)).await;
        for round in 1..=3 {
            let t = Instant::now();
            let whole = op.read(&big).await.map(|d| format!("{:.1} MiB/s of {} bytes", mb as f64 / t.elapsed().as_secs_f64(), d.len()));
            let (got, cancel) = (std::sync::atomic::AtomicU64::new(0), std::sync::atomic::AtomicBool::new(false));
            let t = Instant::now();
            let sent = server.send(&big, Span { from: 0, size: (mb << 20) as u64, whole: false }, 4 << 20, &cancel, |part| {
                got.fetch_add(part.len() as u64, std::sync::atomic::Ordering::Relaxed);
                async { Ok(()) }
            });
            let sent = sent.await.map(|()| format!("{:.1} MiB/s of {} bytes", mb as f64 / t.elapsed().as_secs_f64(), got.into_inner()));
            println!("SPEED {mb} MiB, round {round}: whole {whole:?}, as a copy {sent:?}");
        }
        let mut times = Vec::new();
        for _ in 0..30 {
            let t = Instant::now();
            if let Err(e) = op.read(&small).await {
                println!("SPEED 262135 bytes: {e:?}");
            }
            times.push(t.elapsed());
        }
        times.sort();
        println!("SPEED 262135 bytes, 30 reads: median {:.1?}, fastest {:.1?}, slowest {:.1?}", times[15], times[0], times[29]);
        op.delete(&dir, Deletion::Permanent).await.unwrap();
    });
}
