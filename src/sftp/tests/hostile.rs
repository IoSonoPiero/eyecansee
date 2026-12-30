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
