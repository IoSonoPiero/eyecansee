//! FTPCOL (audit 0.80.0 E.56; on SFTP E.55): a server that stops answering, or a connection lost, while
//! the links of a folder are looked at: said, not a folder without an error whose links to folders are
//! files. Server: `fake.rs` (`Seen::stops`), its `/links/` with `self`, a link to a folder, then
//! `zeta.jpg`, a link to a file.

use super::super::Server;
use super::fake::{self, Stop};
use crate::source::SILENT;
use crate::test_wait::Wait;

/// What `way` says of `/links/` where the server stops at the command `at`, and the items it was asked
/// about with it. The silence is the server's: the clock, stopped only once it was asked, then goes to
/// the end of the wait at once.
fn stopped(way: &'static str, at: &'static str, how: Stop) -> (Result<(), &'static str>, Vec<String>) {
    let (target, seen) = fake::start();
    *seen.stops.lock().unwrap() = Some((at, how));
    let asked = || {
        let mut asked: Vec<String> = seen.asked.lock().unwrap().iter().filter(|a| a.starts_with(at)).cloned().collect();
        asked.dedup();
        asked
    };
    let server = Server::shared(target);
    let r = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let looking = tokio::spawn(async move {
            match way {
                "list" => server.list("links/").await.map(drop),
                "kinds" => server.kinds("links/").await.map(drop),
                "folder_links" => server.folder_links("links/").await.map(drop),
                _ => server.walk("links/", &Default::default()).await.map(drop),
            }
        });
        if how == Stop::Silent {
            let wait = Wait::new();
            while asked().is_empty() {
                wait.check(|| format!("{at} asked by {way}"));
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            tokio::time::pause();
        }
        looking.await.unwrap()
    });
    (r.map_err(|e| e.0), asked())
}

/// Silent or gone, every way of looking at the links ends with that error at the first one.
#[test]
fn ftpcol_a_server_that_stops_at_a_link_is_said() {
    for (how, id) in [(Stop::Silent, SILENT), (Stop::Gone, "error-detail")] {
        for way in ["list", "kinds", "folder_links", "walk"] {
            assert_eq!(stopped(way, "CWD", how), (Err(id), vec!["CWD /links/self".to_string()]), "{way} {how:?}");
        }
        // The size of a link to a file, not that of the link in its place.
        for way in ["list", "walk"] {
            assert_eq!(stopped(way, "SIZE", how), (Err(id), vec!["SIZE /links/zeta.jpg".to_string()]), "{way} {how:?}");
        }
    }
}

/// The server's no about a link is an answer: it stays in the listing, as a file, with its own size where
/// the server has no SIZE.
#[test]
fn ftpcol_a_link_refused_stays_in_the_listing() {
    let (target, _seen) = fake::start();
    let server = Server::shared(target);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let listed = server.list("nosize/lk/").await.unwrap();
        assert_eq!(listed.files.iter().map(|f| (f.path.as_str(), f.size)).collect::<Vec<_>>(), [("nosize/lk/l.jpg", 1)]);
        let mut kinds = server.kinds("caps-odd/").await.unwrap();
        kinds.sort();
        assert_eq!(kinds, [("gone".to_string(), false), ("img_002.jpg".to_string(), false)]);
    });
}
