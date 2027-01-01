//! How long the new files of a paste take under a hidden name first (D16D), beside the time under
//! their own names from the start: many small files on a disk (`TMPDIR`), and on the SFTP server of
//! the tests behind a line with a delay. A measure, not a check; `/tmp` is often kept in memory, and
//! says nothing of a disk:
//! `TMPDIR=<a folder on a disk> cargo test d16d_speed -- --ignored --nocapture`

use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;
use crate::replace::{take_name, whole, write_file, write_replacing};

/// How the files are written.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Under their own names from the start.
    Own,
    /// Under a hidden name first; the folder written to the disk once at the end, as a copy does.
    Hidden,
    /// The same, the folder written after each file, as a move of files between two disks does.
    Moved,
}

const WAYS: [Way; 3] = [Way::Own, Way::Hidden, Way::Moved];

/// `files` files of `size` bytes pasted in `dir` of `op`; the time of each.
async fn pasted(op: &Store, dir: &str, tag: &str, (files, size): (usize, usize), way: Way) -> Duration {
    let folder = op.local_file(dir);
    let start = Instant::now();
    for i in 0..files {
        let (path, data) = (format!("{dir}{tag}-{i:05}.jpg"), vec![(i % 251) as u8; size]);
        if way != Way::Own {
            write_replacing(op, &path, size as u64, whole(data), Some(false), None, None).await.unwrap();
        } else if op.local_file(&path).is_some() {
            take_name(op, &path).await.unwrap();
            write_file(op, &path, size as u64, whole(data), Some(false)).await.unwrap();
        } else {
            write_file(op, &path, size as u64, whole(data), Some(false)).await.unwrap();
        }
        // As a paste between two folders of this computer (`transfer::keep_date`).
        if let Some(file) = op.local_file(&path) {
            source::set_modified(&file, std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000)).unwrap();
        }
        if let Some(folder) = folder.as_ref().filter(|_| way == Way::Moved || (way == Way::Hidden && i + 1 == files)) {
            source::folder_on_disk(folder).unwrap();
        }
    }
    start.elapsed() / files as u32
}

#[test]
#[ignore = "a measure"]
fn d16d_speed_disk() {
    let temp = std::env::temp_dir();
    #[cfg(target_os = "linux")]
    {
        let kind = std::process::Command::new("stat").args(["-f", "-c", "%T"]).arg(&temp).output().unwrap().stdout;
        assert_ne!(kind.trim_ascii(), b"tmpfs", "{} is in memory: set TMPDIR to a folder on a disk", temp.display());
    }
    let dir = temp.join(format!("eyecansee-speed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for size in [8 << 10, 4 << 20] {
            for round in 0..5 {
                let files = if size > 1 << 20 { 60 } else { 1000 };
                let mut took = [Duration::ZERO; 3];
                // Each way first in turn.
                for i in (0..3).map(|i| (i + round) % 3) {
                    let sub = format!("{size}-{round}-{i}/");
                    std::fs::create_dir(dir.join(&sub)).unwrap();
                    took[i] = pasted(&op, &sub, "f", (files, size), WAYS[i]).await;
                    // One at a time on the disk: 3.6 GB all together.
                    std::fs::remove_dir_all(dir.join(&sub)).unwrap();
                }
                println!("disk, {files} files of {size} bytes: own name {:.3?} each, hidden first {:.3?}, in a move {:.3?}", took[0], took[1], took[2]);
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
                    for i in [round % 2, 1 - round % 2] {
                        took[i] = pasted(&op, "up/", &format!("{size}-{round}-{i}"), (50, size), WAYS[i]).await;
                    }
                    println!("SFTP, {ms} ms there and back, 50 files of {size} bytes: own name {:.2?} each, hidden first {:.2?}", took[0], took[1]);
                }
            }
        }
    });
}

/// The same on a real server, in a new folder that is deleted, with a file of 200 MB too.
/// `EYECANSEE_SFTP=sftp://user:password@host:port/folder/ cargo test --release d16d_speed_server_live -- --ignored --nocapture`
#[test]
#[ignore = "a measure on a real SFTP server: EYECANSEE_SFTP"]
fn d16d_speed_server_live() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (op, top, _) = crate::kept::tests::server("EYECANSEE_SFTP").await;
        let dir = format!("{top}eyecansee-speed-{}/", std::process::id());
        crate::test_live::in_a_folder(&op, &dir, async {
            for (files, size) in [(30, 8 << 10), (10, 1 << 20), (1, 200 << 20)] {
                for round in 0..5 {
                    let mut took = [Duration::ZERO; 2];
                    for i in [round % 2, 1 - round % 2] {
                        took[i] = pasted(&op, &dir, &format!("{size}-{round}-{i}"), (files, size), WAYS[i]).await;
                    }
                    println!("server, {files} files of {size} bytes: own name {:.1?} each, hidden first {:.1?}", took[0], took[1]);
                }
            }
        })
        .await;
    });
}
