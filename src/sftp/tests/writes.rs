//! 16/12 D2: a paste to a server on a slow line out, against the server of `fake.rs`, which
//! answers its requests one at a time, in order. The check of every second of the folder shown
//! (`App::watch_place`, `Store::check_dir`) waits behind the pieces of the write sent before it on
//! the same connection; the pieces the server confirms meanwhile are answers of the place, so the
//! window does not go back to the home folder while the data go up.

use std::time::{Duration, Instant};

use super::fake;
use crate::place_watch::tests::age;
use crate::place_watch::{GIVE_UP, State, forget, state};
use crate::source::Store;

/// The size of a piece with the server of the tests, which gives no `limits@openssh.com`.
const PIECE: usize = 32 << 10;

/// `slow-up.bin` written in 8 pieces, each confirmed after `fake::SLOW` (4 s in all), and the
/// check of the folder sent just after them. With the place last answered, and the check waiting,
/// since `GIVE_UP` less a second (as on a line where the pieces took that long), 2 s later the
/// place is not lost: the pieces confirmed since are its answers. Then the file is there whole.
#[test]
fn a_write_that_goes_on_being_confirmed_keeps_its_place() {
    let data: Vec<u8> = (0..8 * PIECE as u32).map(|i| (i % 251) as u8).collect();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[("slow-up.bin", 1, b"x")]).await;
        let op = Store::Sftp(server);
        let place = op.place("slow-up.bin").unwrap();
        op.check_dir("").await.expect("the folder there");
        let (writing, size) = (op.clone(), data.len() as u64);
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        tx.try_send(Ok(bytes::Bytes::from(data.clone()))).unwrap();
        drop(tx);
        let write = tokio::spawn(async move { writing.write_chunks("slow-up.bin", size, rx).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        let checking = op.clone();
        let check = tokio::spawn(async move { checking.check_dir("").await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        age(&place, GIVE_UP - Duration::from_secs(1));
        tokio::time::sleep(Duration::from_secs(2)).await;
        let seen = state(&place, Instant::now());
        assert!(!check.is_finished(), "the check did not wait behind the pieces: the case is not shown");
        assert!(matches!(seen, State::Fine(_)), "a write that goes on being confirmed lost its place: {seen:?}");
        assert_eq!(write.await.unwrap(), Ok(()));
        assert_eq!(check.await.unwrap(), Ok(()));
        assert!(world.written.lock().unwrap().get("/slow-up.bin") == Some(&data), "the file not there whole");
        forget(&place);
    });
}
