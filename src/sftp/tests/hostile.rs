//! Audit 30/12: servers whose listings or folders have no end, against the server of `fake.rs`.

use std::sync::atomic::Ordering;

use super::fake;
use crate::source::Store;

/// T30c.1: an answer to the listing with no names is its end, as for OpenSSH's own client: a server
/// that gives nothing else kept the listing going for ever, under the limit of its bytes.
#[test]
fn an_answer_without_names_ends_the_listing() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        assert_eq!(server.names("blank/").await.map(|n| n.len()), Ok(0));
        assert_eq!(world.blanks.load(Ordering::SeqCst), 1, "asked again after an answer without names");
    });
}

/// T30c.1: Cancel of a copy while a folder of the server is being listed.
#[test]
fn cancel_stops_a_folder_being_listed() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        crate::ftp::tests::hostile::cancelled_while_listed(Store::Sftp(server), "slow/", &world.steps).await;
    });
}

/// T30c.2: folders one inside another without an end, deleted: stopped at `MAX_DEPTH`, as a copy
/// is, with nothing deleted; it went down them all.
#[test]
fn folders_without_an_end_are_not_deleted() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        assert_eq!(server.delete("deep/").await.map_err(|e| e.0), Err("error-too-deep"));
        assert_eq!(world.names(&format!("deep{}", "/a".repeat(99))), ["a"], "the last folder deleted");
    });
}

/// N48.d1: a link that the listing shows as a folder: it goes, and what is in the folder it leads to
/// stays; that folder is not even listed.
#[test]
fn a_link_listed_as_a_folder_is_not_gone_down() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        assert_eq!(server.delete("told-dir/").await, Ok(()));
        assert_eq!((world.names("led-to"), world.names("told-dir")), (vec!["kept.jpg".to_string()], vec![]));
        assert_eq!(*world.listed.lock().unwrap(), ["/told-dir"]);
    });
}

/// N48.d2: a server that stops answering while the links of a folder are looked at: said so at the
/// first ones, asked together, not after the wait of each: this server gets one a connection, and no
/// more connections are made than for one link. Once the first is asked the clock of the runtime,
/// stopped, goes to the next wait at once.
#[test]
fn a_silent_server_is_left_at_the_first_link() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        world.deaf.store(true, Ordering::SeqCst);
        let listing = tokio::spawn(async move { server.list("many-links/").await.map(|_| ()).map_err(|e| e.0) });
        let wait = crate::test_wait::Wait::new();
        while world.asked.lock().unwrap().is_empty() {
            wait.check(|| "the first link asked".into());
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        tokio::time::pause();
        assert_eq!(listing.await.unwrap(), Err(crate::source::SILENT));
        let asked = world.asked.lock().unwrap().len();
        assert!(asked <= crate::sftp::READ_TRIES as usize, "{asked} links waited for");
    });
}

/// N03.d1: the links of a folder are asked about together, `IN_FLIGHT` at most, not each after the
/// answer about the one before; the names stay in the server's order.
#[test]
fn the_links_of_a_folder_asked_together() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, _world) = fake::start(&[]).await;
        let expected: Vec<(String, bool)> = fake::MANY_LINKS.chars().map(|c| (c.to_string(), true)).collect();
        for listed in [true, false] {
            if let Some(conn) = server.conn.lock().await.as_ref() {
                *conn.watch.waiting.lock().unwrap() = (0, 0);
            }
            if listed {
                assert_eq!(server.list("many-links/").await.map(|l| l.dirs.len()), Ok(expected.len()));
            } else {
                assert_eq!(server.kinds("many-links/").await.as_ref(), Ok(&expected));
            }
            let most = server.conn.lock().await.as_ref().unwrap().watch.waiting.lock().unwrap().1;
            assert!((2..=crate::sftp::IN_FLIGHT).contains(&most), "{most} requests together, listed: {listed}");
        }
    });
}
