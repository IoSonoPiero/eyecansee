//! How long the new files of a paste take under a hidden name first (D16D), beside the time under
//! their own names from the start: many small files on a disk (`TMPDIR`), and on the SFTP server of
//! the tests behind a line with a delay. A measure, not a check:
//! `cargo test d16d_speed -- --ignored --nocapture`

use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;
use crate::replace::{whole, write_file, write_new, write_replacing};

/// `files` files of `size` bytes pasted in `dir` of `op`, hidden first or not; the time of each.
async fn pasted(op: &Store, dir: &str, tag: &str, (files, size): (usize, usize), hidden: bool) -> Duration {
    let start = Instant::now();
    for i in 0..files {
        let (path, data) = (format!("{dir}{tag}-{i:05}.jpg"), vec![(i % 251) as u8; size]);
        if hidden {
            write_replacing(op, &path, size as u64, whole(data), Some(false), None, None).await.unwrap();
        } else if op.local_file(&path).is_some() {
            write_new(op, &path, data).await.unwrap();
        } else {
            write_file(op, &path, size as u64, whole(data), Some(false)).await.unwrap();
        }
        // As a paste between two folders of this computer (`transfer::keep_date`).
        if let Some(file) = op.local_file(&path) {
            source::set_modified(&file, std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000)).unwrap();
        }
    }
    start.elapsed() / files as u32
}

#[test]
#[ignore = "a measure"]
fn d16d_speed_disk() {
    let dir = std::env::temp_dir().join(format!("eyecansee-speed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for size in [8 << 10, 4 << 20] {
            for round in 0..5 {
                let files = if size > 1 << 20 { 60 } else { 1000 };
                let mut took = [Duration::ZERO; 2];
                // Each way first in turn.
                for hidden in [round % 2 == 0, round % 2 != 0] {
                    let sub = format!("{size}-{round}-{hidden}/");
                    std::fs::create_dir(dir.join(&sub)).unwrap();
                    took[usize::from(hidden)] = pasted(&op, &sub, "f", (files, size), hidden).await;
                }
                println!("disk, {files} files of {size} bytes: own name {:.3?} each, hidden first {:.3?}", took[0], took[1]);
            }
        }
    });
    std::fs::remove_dir_all(&dir).unwrap();
}

/// What `from` sends, passed to `to` after `delay`, in order.
async fn later(mut from: tokio::net::tcp::OwnedReadHalf, mut to: tokio::net::tcp::OwnedWriteHalf, delay: Duration) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
    let send = async {
        while let Some((at, data)) = rx.recv().await {
            tokio::time::sleep_until((at + delay).into()).await;
            if to.write_all(&data).await.is_err() {
                return;
            }
        }
    };
    let read = async move {
        let mut buf = vec![0; 64 << 10];
        while let Ok(n @ 1..) = from.read(&mut buf).await {
            let _ = tx.send((Instant::now(), buf[..n].to_vec()));
        }
    };
    tokio::join!(read, send);
}

#[test]
#[ignore = "a measure"]
fn d16d_speed_sftp() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for ms in [0, 5, 20] {
            let (server, _world) = crate::sftp::tests::fake::start_far(Duration::from_millis(ms) / 2, later).await;
            let op = Store::Sftp(server);
            op.exists("up").await;
            for size in [8 << 10, 1 << 20] {
                for round in 0..3 {
                    let mut took = [Duration::ZERO; 2];
                    for hidden in [round % 2 == 0, round % 2 != 0] {
                        took[usize::from(hidden)] = pasted(&op, "up/", &format!("{size}-{round}-{hidden}"), (50, size), hidden).await;
                    }
                    println!("SFTP, {ms} ms there and back, 50 files of {size} bytes: own name {:.2?} each, hidden first {:.2?}", took[0], took[1]);
                }
            }
        }
    });
}
