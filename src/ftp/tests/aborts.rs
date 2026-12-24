//! A transfer stopped before its end: a read of part of a file and a copy cancelled. ABOR goes on
//! our own data connection (since suppaftp 13 its `abort` takes only its own transfers), and the
//! connection stays in the pool for what comes next. Against the server of `fake.rs`, and against
//! a real one (`abort_live`, the bytes only).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::fake;
use crate::ftp::Server;

/// Made-up bytes: each is its offset modulo 251, so a piece read from the wrong place shows.
fn byte(at: u64) -> u8 {
    (at % 251) as u8
}

/// Whether the connection went back to the pool after an abort, for `what`: required against
/// the fake server (`strict`); against a real one only printed (vsftpd answers ABOR "225 No
/// transfer to ABOR", which is not taken, so the connection is closed and the next request opens
/// another, the same with suppaftp 10 and 13).
fn kept(server: &Server, what: &str, strict: bool) {
    let kept = server.idle.lock().unwrap().len() == 1;
    println!("{what}: connection kept after the abort: {kept}");
    assert!(kept || !strict, "the connection kept after the abort, {what}");
}

/// Two reads of part of `path` (at least 1 MiB of `byte`), then its size: the right bytes.
async fn part_reads(server: &Server, path: &str, size: u64, strict: bool) {
    for (from, len) in [(1000, 3000), (70_000, 10)] {
        let part = server.read_range(path, from, len).await.unwrap();
        assert_eq!(part, (from..from + len).map(byte).collect::<Vec<u8>>(), "from {from}");
        kept(server, &format!("a part from {from}"), strict);
    }
    assert_eq!(server.size(path).await, Ok(size));
}

/// A copy of `path` cancelled after its first piece: "cancelled", and the next read right.
async fn cancelled_copy(server: &Server, path: &str, size: u64, strict: bool) {
    let cancel = AtomicBool::new(false);
    let r = server.send(path, crate::source::grown::Span { from: 0, size, whole: false }, 64 << 10, &cancel, |_| async { cancel.store(true, Ordering::Relaxed); Ok(()) }).await;
    assert_eq!(r, Err(("error-cancelled", String::new())));
    kept(server, "a copy cancelled", strict);
    assert_eq!(server.read_range(path, 5, 3).await.unwrap(), [byte(5), byte(6), byte(7)]);
}

/// The fake server, with `big.bin` (1 MiB of `byte`) in its `disk/`, sent at 1 MiB/s: a read of
/// its first bytes stops the transfer long before its end, and the server answers "426" and then
/// the ABOR, as a real one.
fn fake_server(name: &str) -> (Arc<Server>, Arc<fake::Seen>, std::path::PathBuf) {
    let disk = std::env::temp_dir().join(format!("eyecansee-ftp-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&disk).unwrap();
    std::fs::write(disk.join("big.bin"), (0..1 << 20).map(byte).collect::<Vec<u8>>()).unwrap();
    let (target, seen) = fake::start();
    *seen.disk.lock().unwrap() = Some(disk.clone());
    *seen.pace.lock().unwrap() = Some((Duration::ZERO, 1 << 20));
    (Server::shared(target), seen, disk)
}

/// The two transfers of a test (each of the whole 1 MiB file, from near its start) were stopped
/// by the abort, not sent to their end: less than one file's worth sent in all.
fn stopped_early(seen: &fake::Seen) {
    let sent = seen.sent.load(Ordering::SeqCst);
    assert!(sent < 1 << 20, "{sent} bytes sent: the server was not stopped");
}

/// Within the usual limit: an abort that waits for an answer the server gives only after it fails here.
fn in_time(op: impl std::future::Future<Output = ()>) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async { tokio::time::timeout(crate::test_wait::limit(60), op).await.expect("an abort hung") });
}

#[test]
fn a_part_read_is_aborted_and_the_connection_kept() {
    let (server, seen, disk) = fake_server("part");
    in_time(part_reads(&server, "disk/big.bin", 1 << 20, true));
    assert_eq!((seen.connections.load(Ordering::SeqCst), seen.retrs.load(Ordering::SeqCst)), (1, 2), "one connection, two transfers");
    stopped_early(&seen);
    let _ = std::fs::remove_dir_all(&disk);
}

#[test]
fn a_cancelled_copy_is_aborted_and_the_connection_kept() {
    let (server, seen, disk) = fake_server("cancel");
    in_time(cancelled_copy(&server, "disk/big.bin", 1 << 20, true));
    assert_eq!(seen.connections.load(Ordering::SeqCst), 1, "one connection");
    stopped_early(&seen);
    let _ = std::fs::remove_dir_all(&disk);
}

/// The same against a real server (L80, 21/12: vsftpd, pyftpdlib and ProFTPD in throwaway
/// containers), with `big.bin` in its top folder: 8 MiB of `byte`. Plain FTP:
/// `EYECANSEE_FTP_HOST=… EYECANSEE_FTP_PORT=… EYECANSEE_FTP_USER=… EYECANSEE_FTP_PASSWORD=…
/// cargo test abort_live -- --ignored --nocapture`
#[test]
#[ignore = "needs a real FTP server with big.bin: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD"]
fn abort_live() {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} not set"));
    let target = crate::ftp::Target { host: var("EYECANSEE_FTP_HOST"), port: var("EYECANSEE_FTP_PORT").parse().unwrap(), user: var("EYECANSEE_FTP_USER"), password: var("EYECANSEE_FTP_PASSWORD"), secure: false };
    let server = Server::shared(target);
    in_time(async {
        part_reads(&server, "big.bin", 8 << 20, false).await;
        cancelled_copy(&server, "big.bin", 8 << 20, false).await;
    });
}
