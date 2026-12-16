//! Audit 2.31 (17/11): a file read from a server in pieces (`read_at`, `read_piece`), and the tries
//! of a request whose connection drops (`retry!`), against the server of `fake.rs`.

use std::sync::atomic::Ordering;

use super::fake;
use crate::sftp::{IN_FLIGHT, READ_TRIES};

/// The size of a piece with the server of the tests, which gives no `limits@openssh.com`.
const PIECE: usize = 32 << 10;

/// `n` bytes that differ from piece to piece, so that a piece out of place shows.
fn pattern(n: usize) -> Vec<u8> {
    (0..n as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Runtime::new().unwrap()
}

/// A file of several batches of pieces (`IN_FLIGHT` pieces at a time), read whole and in ranges
/// across pieces and batches, to its end and beyond: the same bytes, each in its place.
/// `exact.bin` ends with a batch, `odd.bin` in the middle of a piece.
#[test]
fn a_file_of_many_pieces_read_in_place() {
    let batch = IN_FLIGHT * PIECE;
    let (exact, odd) = (pattern(2 * batch), pattern(2 * batch + 12_345));
    rt().block_on(async {
        let (server, _world) = fake::start(&[("exact.bin", exact.len() as u64, &exact), ("odd.bin", odd.len() as u64, &odd)]).await;
        assert!(server.read("exact.bin").await.unwrap() == exact, "exact.bin read whole differs");
        assert!(server.read("odd.bin").await.unwrap() == odd, "odd.bin read whole differs");
        let n = odd.len();
        let ranges = [(1, 40_000), (PIECE - 1, 2), (batch - 100, 200), (300_000, 600_000), (n - 5_000, 5_000), (n - 5_000, 100_000), (n, 10)];
        for (from, len) in ranges {
            let part = server.read_range("odd.bin", from as u64, len as u64).await.unwrap();
            assert!(part == odd[from..n.min(from + len)], "range {from} + {len}: {} bytes, not the file's", part.len());
        }
    });
}

/// A server that answers fewer bytes than asked before the end of the file (`fake::SHORT` a read,
/// as servers may): each piece is asked again from where the answer stopped, and the file comes
/// whole, not cut at the first short answer nor with holes.
#[test]
fn short_answers_make_the_file_whole() {
    let data = pattern(3 * PIECE + 777);
    rt().block_on(async {
        let (server, _world) = fake::start(&[("short-a.bin", data.len() as u64, &data)]).await;
        assert!(server.read("short-a.bin").await.unwrap() == data, "read whole differs");
        let part = server.read_range("short-a.bin", 5_000, 70_000).await.unwrap();
        assert!(part == data[5_000..75_000], "range: {} bytes, not the file's", part.len());
    });
}

/// `retry!`: a read whose connection drops goes again on a new one, up to `READ_TRIES` times; a
/// deletion (it changes something, and may be done already) twice. When every try drops, an
/// error, and the next request takes a new connection: the dropped one is forgotten even with no
/// try left.
#[test]
fn a_request_goes_again_on_a_new_connection() {
    assert_eq!(READ_TRIES, 3, "the names of the files below count on three tries");
    let data = pattern(70_000);
    let files = [("drop-2-a.bin", &data), ("drop-3-b.bin", &data), ("c.bin", &data), ("drop-1-d.bin", &data), ("drop-2-e.bin", &data)];
    let files: Vec<(&str, u64, &[u8])> = files.iter().map(|(n, d)| (*n, d.len() as u64, d.as_slice())).collect();
    rt().block_on(async {
        let (server, world) = fake::start(&files).await;
        let made = || world.connections.load(Ordering::SeqCst);
        let read = server.read("drop-2-a.bin").await;
        assert!(read.is_ok_and(|d| d == data), "read on the third try");
        assert_eq!(made(), 3, "a connection for each try");
        // The first try on the connection still open, the two others on new ones.
        assert!(server.read("drop-3-b.bin").await.is_err(), "every try dropped");
        assert_eq!(made(), 5, "three tries, no more");
        assert!(server.read("c.bin").await.is_ok_and(|d| d == data));
        assert_eq!(made(), 6, "a new connection after the last one dropped");
        assert_eq!(server.delete("drop-1-d.bin").await, Ok(()), "deleted on the second try");
        assert_eq!(made(), 7);
        assert!(server.delete("drop-2-e.bin").await.is_err(), "both tries dropped");
        assert_eq!(made(), 8, "two tries for a deletion");
    });
}

/// Audit 6/12 T.3: a folder whose listing never ends was read until the memory ran out (FTP
/// stopped it already, `LISTING_MAX`). Now it stops past `LISTING_MAX`, with FTP's error.
#[test]
fn an_endless_listing_is_stopped() {
    rt().block_on(async {
        let (server, _world) = fake::start(&[]).await;
        let r = tokio::time::timeout(std::time::Duration::from_secs(120), server.names("endless/")).await;
        let said = r.expect("the listing read without an end").map(|names| names.len());
        assert_eq!(said, Err(("error-ftp-listing-too-big", "endless/".to_string())));
        // The connection is still good.
        assert!(server.names("loop/").await.is_ok_and(|n| n.contains("a.jpg")));
    });
}

/// Audit 6/12 T.3: a file whose size the server does not tell was read whole to its end, and a
/// file without an end filled the memory. Now no further than half of it, as FTP; a file without
/// a size that ends is read whole, and one with a size stops there, even when more comes.
#[test]
fn a_file_without_a_size_stops_at_half_the_memory() {
    let data = pattern(3 * PIECE + 5);
    let ram = 4 * PIECE as u64;
    let files: [(&str, u64, &[u8]); 3] = [("endless-unsized.bin", fake::NO_SIZE, b"x"), ("unsized.bin", fake::NO_SIZE, &data[..PIECE]), ("endless-sized.bin", data.len() as u64, b"x")];
    rt().block_on(async {
        let (server, _world) = fake::start(&files).await;
        let r = tokio::time::timeout(std::time::Duration::from_secs(120), server.read_within("endless-unsized.bin", ram)).await;
        let said = r.expect("the file read without an end").map(|d| d.len());
        assert_eq!(said, Err((crate::fault::OVER_HALF_MEMORY, format!("endless-unsized.bin\u{1}{}", ram / 2))));
        assert!(server.read_within("unsized.bin", ram).await.is_ok_and(|d| d == data[..PIECE]), "a file without a size that ends");
        assert_eq!(server.read_within("endless-sized.bin", ram).await.map(|d| d.len()), Ok(data.len()), "no further than the size");
    });
}

/// Audit 6/12 T.3: a file whose size the server says is over the whole memory (2^50 bytes, and
/// more each time it is read) is refused before a byte is read, as on FTP (`ftp::over_memory`);
/// one said larger than half of the memory and smaller than all of it still comes whole (opened
/// anyway, 28/11), and the connection stays good. `huge.bin`, first, fails at once without the
/// refusal (read whole, 8 pieces), before the endless one is read.
#[test]
fn a_file_said_larger_than_the_memory_is_not_read() {
    let data = pattern(8 * PIECE);
    let ram = 4 * PIECE as u64;
    let files: [(&str, u64, &[u8]); 3] = [("huge.bin", data.len() as u64, &data), ("endless-huge.bin", 1 << 50, b"x"), ("half.bin", 3 * PIECE as u64, &data[..3 * PIECE])];
    rt().block_on(async {
        let (server, _world) = fake::start(&files).await;
        assert_eq!(server.read_within("huge.bin", ram).await.map(|d| d.len()).map_err(|e| e.0), Err(crate::model_limit::MEMORY));
        let r = tokio::time::timeout(std::time::Duration::from_secs(120), server.read_within("endless-huge.bin", ram)).await;
        assert_eq!(r.expect("2^50 bytes read").map(|d| d.len()).map_err(|e| e.0), Err(crate::model_limit::MEMORY));
        assert!(server.read_within("half.bin", ram).await.is_ok_and(|d| d == data[..3 * PIECE]), "over half of the memory, under all of it");
    });
}

/// Audit 15/12 T.1: a server that goes on sending is answering (Piero, 15/12). `slow-a.bin` comes
/// a piece every `fake::SLOW`, 32 s in all, and `/slow/` is listed an answer every `fake::SLOW`
/// (on another server):
/// 5 s after the start of each, its place is not lost at `GIVE_UP` and a second from the start
/// (the pieces since are answers), and would be with nothing more for `GIVE_UP` and a second.
#[test]
fn a_read_or_a_listing_that_goes_on_arriving_keeps_its_place() {
    use crate::place_watch::State;
    use crate::source::Store;
    let data = pattern(64 * PIECE);
    rt().block_on(async {
        let (server, _world) = fake::start(&[("slow-a.bin", data.len() as u64, &data)]).await;
        let op = Store::Sftp(server);
        let place = op.place("slow-a.bin").unwrap();
        let reading = op.clone();
        let (then, later) = crate::place_watch::tests::seen_under_way(&place, async move { reading.read("slow-a.bin").await }).await;
        assert!(matches!(then, State::Fine(_)), "a read that goes on arriving lost its place: {then:?}");
        assert_eq!(later, State::Lost, "nothing for GIVE_UP and the place kept");
        // Another server: this one still answers the reads asked before.
        let (server, _world) = fake::start(&[]).await;
        let op = Store::Sftp(server);
        let place = op.place("slow/").unwrap();
        let (then, later) = crate::place_watch::tests::seen_under_way(&place, async move { op.list("slow/").await }).await;
        assert!(matches!(then, State::Fine(_)), "a listing that goes on arriving lost its place: {then:?}");
        assert_eq!(later, State::Lost, "nothing for GIVE_UP and the place kept");
    });
}
