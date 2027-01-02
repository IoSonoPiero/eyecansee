//! 24/12: a server whose `limits@openssh.com` allows reads over 256 KiB (`fake::LARGE`, what a real
//! one said, twice OpenSSH's). A piece of 256 KiB was asked, and its answer, 9 bytes longer with
//! its header, is over the largest packet russh-sftp takes (256 KiB): the library ended the SFTP
//! channel ("sender dropped"), on every try, so no file over 262135 bytes could be read. Since
//! 0.69.0, and not seen: OpenSSH never answers more than 255 KiB. Against the server of `fake.rs`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use russh_sftp::extensions::LimitsExtension;

use super::fake;
use crate::source::Store;
use crate::source::grown::Span;

/// `n` bytes that differ from piece to piece, so that a piece out of place shows.
fn pattern(n: usize) -> Vec<u8> {
    (0..n as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
}

/// The pieces for the limits servers tell (packet, read, write): OpenSSH's are taken as they are,
/// larger ones stop where a piece and its header fit in a packet, a server that tells none (0)
/// gets the piece every server takes, and a write fits the server's packets too.
#[test]
fn pieces_fit_in_a_packet() {
    let pieces = |packet, read, write| crate::sftp::pieces(&LimitsExtension { max_packet_len: packet, max_read_len: read, max_write_len: write, max_open_handles: 0 });
    assert_eq!(pieces(262_144, 261_120, 261_120), (261_120, 261_120), "OpenSSH");
    assert_eq!(pieces(fake::LARGE[0], fake::LARGE[1], fake::LARGE[2]), (261_120, 261_120), "twice OpenSSH's");
    assert_eq!(pieces(u64::MAX, u64::MAX, u64::MAX), (261_120, 261_120));
    assert_eq!(pieces(0, 262_144, 262_144), (261_120, 261_120), "no packet told");
    assert_eq!(pieces(0, 0, 0), (32 << 10, 32 << 10), "no limits told");
    assert_eq!(pieces(262_144, 100_000, 50_000), (100_000, 50_000), "smaller ones");
    assert_eq!(pieces(34_000, 65_536, 65_536), (65_536, 32_976), "a write in the server's packets");
    assert_eq!(pieces(1000, 1000, 1000), (32 << 10, 32 << 10), "never under the piece every server takes");
    // The answer to a read: the bytes and 9 more.
    assert!(pieces(u64::MAX, u64::MAX, u64::MAX).0 + 9 <= crate::sftp::PACKET);
}

/// The smallest file that could not be read (262136 bytes) and one of several pieces, read whole,
/// in a range and as a copy reads them: the same bytes, and on the one connection made at the
/// start, never on a new one after a drop. With the limits of that server, and with one that
/// allows any size: each answers a read with all the bytes asked.
#[test]
fn a_server_with_large_limits_is_read_whole() {
    for limits in [fake::LARGE, [u64::MAX; 4]] {
        read_whole_with(limits);
    }
}

fn read_whole_with(limits: [u64; 4]) {
    let (edge, large) = (pattern(262_136), pattern(3 * (256 << 10) + 12_345));
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[("edge.bin", edge.len() as u64, &edge), ("large.bin", large.len() as u64, &large)]).await;
        *world.limits.lock().unwrap() = Some(limits);
        for (name, data) in [("edge.bin", &edge), ("large.bin", &large)] {
            let whole = server.read(name).await;
            assert!(whole.as_ref().is_ok_and(|d| d == data), "{name} read whole: {:?}", whole.map(|d| d.len()));
            let end = data.len() - 1000;
            let range = server.read_range(name, 1000, end as u64 - 1000).await;
            assert!(range.as_ref().is_ok_and(|d| d[..] == data[1000..end]), "{name}, a range: {:?}", range.map(|d| d.len()));
            let (got, cancel) = (Mutex::new(Vec::new()), AtomicBool::new(false));
            let sent = server.send(name, Span { from: 0, size: data.len() as u64, whole: false }, 1 << 20, &cancel, |part| {
                got.lock().unwrap().extend_from_slice(&part);
                async { Ok(()) }
            });
            assert_eq!(sent.await, Ok(()), "{name} read as a copy does");
            assert!(got.into_inner().unwrap() == *data, "{name} read as a copy does: not the file's bytes");
        }
        assert_eq!(world.connections.load(Ordering::SeqCst), 1, "a read ended its connection");
    });
}

/// A file written to that server, in the pieces its limits allow, is there whole.
#[test]
fn a_server_with_large_limits_is_written_whole() {
    let data = pattern(3 * (256 << 10) + 12_345);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        *world.limits.lock().unwrap() = Some(fake::LARGE);
        let op = Store::Sftp(server);
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        tx.try_send(Ok(bytes::Bytes::from(data.clone()))).unwrap();
        drop(tx);
        assert_eq!(op.write_chunks("up/large.bin", data.len() as u64, rx).await, Ok(()));
        assert!(world.wrote("large.bin") == Some(data), "the file not there whole");
        assert_eq!(world.connections.load(Ordering::SeqCst), 1, "the write ended its connection");
    });
}

/// Audit 30/12 N03.d2: a chunk of many pieces, as a copy from this computer gives them, goes out
/// `IN_FLIGHT` pieces at a time, not all at once: the file is there whole.
#[test]
fn a_long_chunk_goes_out_a_few_pieces_at_a_time() {
    let data = pattern(100 * (32 << 10) + 123);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        tx.try_send(Ok(bytes::Bytes::from(data.clone()))).unwrap();
        drop(tx);
        assert_eq!(server.write_chunks("up/many.bin", rx, true, None).await, Ok(()));
        assert!(world.wrote("many.bin") == Some(data), "the file not there whole");
        let most = server.conn.lock().await.as_ref().unwrap().watch.waiting.lock().unwrap().1;
        assert!((2..=crate::sftp::IN_FLIGHT).contains(&most), "{most} pieces together");
    });
}

/// A folder listed in one answer of some 400 KB (`/wide/`), over the 256 KiB that were the
/// longest packet taken: the channel ended, on every try. It is read now, on the one connection.
/// An answer over `PACKET_IN` (`/too-wide/`) is still refused, not kept in memory: an error, and
/// the next request is answered on a new connection.
#[test]
fn a_listing_in_one_long_answer_is_read() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        assert_eq!(server.names("wide/").await.map(|n| n.len()), Ok(fake::WIDE));
        assert_eq!(world.connections.load(Ordering::SeqCst), 1, "the listing ended its connection");
        assert!(server.names("too-wide/").await.is_err(), "an answer over the longest packet taken");
        assert_eq!(server.names("wide/").await.map(|n| n.len()), Ok(fake::WIDE));
    });
}
