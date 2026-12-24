//! Audit 15/12 T.1: a server that goes on sending is answering (Piero, 15/12: «Un server che sta
//! mandando dati sta rispondendo: finché i dati arrivano non si torna alla Home»), against the
//! server of `fake.rs`: a whole read or a listing longer than `GIVE_UP` keeps its place while its
//! bytes arrive; with nothing for `GIVE_UP`, the place is lost, as before.

use std::sync::atomic::Ordering;

use super::fake;
use crate::audit_family_1::{Harness, own_folder};
use crate::place_watch::tests::{LOOKS, age, seen_under_way};
use crate::place_watch::{GIVE_UP, State, last_answer};
use crate::source::Store;

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

/// `/slow/a.png` comes 64 KiB at a time: read whole, `GIVE_UP` and a second from the start, its place
/// is not lost once a piece came (the pieces since are answers), and would be with nothing more for
/// `GIVE_UP` and a second.
#[test]
fn a_whole_read_that_goes_on_arriving_keeps_its_place() {
    let (target, seen) = fake::start();
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    let place = op.place("slow/a.png").unwrap();
    let (then, later) = rt().block_on(seen_under_way(&place, &seen.steps, async move { op.read("slow/a.png").await }));
    assert!(matches!(then, State::Fine(_)), "a read that goes on arriving lost its place: {then:?}");
    assert_eq!(later, State::Lost, "nothing for GIVE_UP and the place kept");
}

/// `/slow-list/` is listed a line at a time: as a whole read.
#[test]
fn a_listing_that_goes_on_arriving_keeps_its_place() {
    let (target, seen) = fake::start();
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    let place = op.place("slow-list/").unwrap();
    let (then, later) = rt().block_on(seen_under_way(&place, &seen.steps, async move { op.list("slow-list/").await }));
    assert!(matches!(then, State::Fine(_)), "a listing that goes on arriving lost its place: {then:?}");
    assert_eq!(later, State::Lost, "nothing for GIVE_UP and the place kept");
}

/// The folder `dir` of a server entered from another of its folders (`/loop/`), its listing under way,
/// as if entered, and last answered, `GIVE_UP` before, seen once a line of it came (`comes`), or was
/// looked for twice and did not: whether it is still waited for on the server.
fn entered(dir: &str, comes: bool) -> (bool, Harness) {
    let (target, seen) = fake::start();
    let mut h = Harness::open(&format!("ftp://tester:x@127.0.0.1:{}/loop/", target.port));
    assert!(h.app.base.starts_with("ftp://") && h.app.dir == "loop/", "on the server: {}{}", h.app.base, h.app.dir);
    // Its thumbnail made: no answer of the server after the ageing but the listing's.
    h.until(|a| a.thumbs.contains_key(&0), "the thumbnail of loop/a.jpg");
    h.app.set_dir(dir.into());
    h.frame(Vec::new());
    let place = h.app.place_of(dir).expect("a place");
    let wait = crate::test_wait::Wait::new();
    wait.until("the listing asked", || seen.steps.held());
    h.app.network_folders.waiting.as_mut().expect("not waited for").since -= GIVE_UP;
    age(&place, GIVE_UP);
    let (aged, looks) = (std::time::Instant::now(), LOOKS.load(Ordering::Relaxed));
    if comes {
        seen.steps.give();
    }
    wait.until("the listing looked at", || match comes {
        true => last_answer(&place).is_some_and(|at| at > aged),
        false => LOOKS.load(Ordering::Relaxed) >= looks + 2,
    });
    h.frame(Vec::new());
    h.frame(Vec::new());
    let waited = h.app.base.starts_with("ftp://") && h.app.dir == dir && h.app.network_folders.waiting.is_some();
    (waited, h)
}

/// A folder of a server whose listing goes on arriving, a line at a time, is waited for past
/// `GIVE_UP` from its entering: not given up for the home folder (`share_wait`, `place_watch`).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_folder_whose_listing_goes_on_arriving_is_waited_for() {
    if own_folder("ftp::tests::slow::a_folder_whose_listing_goes_on_arriving_is_waited_for") {
        return;
    }
    let (waited, h) = entered("slow-list/", true);
    assert!(waited, "given up while its listing arrived: {}{} {:?}", h.app.base, h.app.dir, h.app.error);
}

/// A folder of a server whose listing sends nothing for `GIVE_UP` is given up for the home
/// folder, as before (Piero, 10/12 evening).
#[test]
#[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
fn a_folder_whose_listing_sends_nothing_is_given_up() {
    if own_folder("ftp::tests::slow::a_folder_whose_listing_sends_nothing_is_given_up") {
        return;
    }
    let (waited, h) = entered("mute-list/", false);
    assert!(!waited && !h.app.base.starts_with("ftp://") && h.app.error.is_some(), "not given up: {}{} {:?}", h.app.base, h.app.dir, h.app.error);
}

/// 16/12 D2: what an upload sends on its data connection is told (`place_watch::arrived`), as what
/// a download receives: while a paste goes up, the place answers (`place_watch::writing`).
#[test]
fn an_upload_tells_what_it_sent() {
    let (target, seen) = fake::start();
    let server = crate::ftp::Server::shared(target);
    let data = vec![7u8; 300_000];
    let (r, told) = rt().block_on(async {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        for piece in data.chunks(100_000) {
            tx.send(Ok(bytes::Bytes::copy_from_slice(piece))).await.unwrap();
        }
        drop(tx);
        crate::place_watch::tests::counted(server.write_chunks("loop/up.jpg", rx, false)).await
    });
    assert_eq!(r, Ok(()));
    assert_eq!(told, data.len() as u64, "what went up not told");
    assert!(seen.stored.lock().unwrap().values().any(|d| *d == data), "the file not there whole");
}
