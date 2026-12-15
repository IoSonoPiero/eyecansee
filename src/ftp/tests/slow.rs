//! Audit 15/12 T.1: a server that goes on sending is answering (Piero, 15/12: «Un server che sta
//! mandando dati sta rispondendo: finché i dati arrivano non si torna alla Home»), against the
//! server of `fake.rs`: a whole read or a listing longer than `GIVE_UP` keeps its place while its
//! bytes arrive; with nothing for `GIVE_UP`, the place is lost, as before.

use super::fake;
use crate::place_watch::tests::seen_under_way;
use crate::place_watch::State;
use crate::source::Store;

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

/// `/slow/a.png` comes 64 KiB every 2 s, 32 s in all: read whole, 5 s after its start, its place
/// is not lost at `GIVE_UP` and a second from the start (the pieces since are answers), and would
/// be with nothing more for `GIVE_UP` and a second.
#[test]
fn a_whole_read_that_goes_on_arriving_keeps_its_place() {
    let (target, _) = fake::start();
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    let place = op.place("slow/a.png").unwrap();
    let (then, later) = rt().block_on(seen_under_way(&place, async move { op.read("slow/a.png").await }));
    assert!(matches!(then, State::Fine(_)), "a read that goes on arriving lost its place: {then:?}");
    assert_eq!(later, State::Lost, "nothing for GIVE_UP and the place kept");
}

/// `/slow-list/` is listed a line every 2 s, 32 s in all: as a whole read.
#[test]
fn a_listing_that_goes_on_arriving_keeps_its_place() {
    let (target, _) = fake::start();
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    let place = op.place("slow-list/").unwrap();
    let (then, later) = rt().block_on(seen_under_way(&place, async move { op.list("slow-list/").await }));
    assert!(matches!(then, State::Fine(_)), "a listing that goes on arriving lost its place: {then:?}");
    assert_eq!(later, State::Lost, "nothing for GIVE_UP and the place kept");
}
