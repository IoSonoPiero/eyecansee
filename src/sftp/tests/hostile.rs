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

/// T30c.1: Cancel of a copy while a folder of the server is being listed. The folder does not stay open on
/// the server, whose connection goes on (R05.4).
#[test]
fn cancel_stops_a_folder_being_listed() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        crate::ftp::tests::hostile::cancelled_while_listed(Store::Sftp(server.clone()), "slow/", &world.steps).await;
        assert_eq!(world.open_dirs.load(Ordering::SeqCst), 1, "the server is still busy with its listing");
        world.steps.open();
        let wait = crate::test_wait::Wait::new();
        while world.open_dirs.load(Ordering::SeqCst) > 0 {
            wait.check(|| "the folder closed on the server".into());
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        assert_eq!(server.names("loop/").await.map(|n| n.len()), Ok(2));
        assert_eq!((world.connections.load(Ordering::SeqCst), world.open_dirs.load(Ordering::SeqCst)), (1, 0));
    });
}

/// T30c.2: folders one inside another without an end, deleted: stopped at `MAX_DEPTH`, as a copy
/// is, with nothing deleted; it went down them all. Nor the file listed before them (R09.1).
#[test]
fn folders_without_an_end_are_not_deleted() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        assert_eq!(server.delete("deep/").await.map_err(|e| e.0), Err("error-too-deep"));
        assert_eq!(world.removes.load(Ordering::SeqCst), 0, "a deletion asked");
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

/// What `list`, `kinds` and `walk` say of `/many-links/` where the server never answers about a link, and
/// how many links it was asked about: one a connection. `alone`: nor lets a second connection in.
fn links_never_answered(alone: bool) -> Vec<(&'static str, Result<(), &'static str>, usize)> {
    let mut said = Vec::new();
    for way in ["list", "kinds", "walk"] {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            let (server, world) = fake::start(&[]).await;
            world.deaf.store(true, Ordering::SeqCst);
            world.alone.store(alone, Ordering::SeqCst);
            let r = match way {
                "list" => server.list("many-links/").await.map(drop),
                "kinds" => server.kinds("many-links/").await.map(drop),
                _ => server.walk("many-links/", &Default::default()).await.map(drop),
            };
            said.push((way, r.map_err(|e| e.0), world.asked.lock().unwrap().len()));
        });
    }
    said
}

/// N48.d2, E.50: a server that lets new connections in and never answers about the links of a folder: said
/// so at the first ones, asked together, not after the wait of each: no more connections are made than
/// for one link.
#[test]
fn a_silent_server_is_left_at_the_first_link() {
    let tries = crate::sftp::READ_TRIES as usize;
    assert_eq!(links_never_answered(false), ["list", "kinds", "walk"].map(|way| (way, Err(crate::source::SILENT), tries)));
}

/// E.55: the connection lost while the links of a folder are looked at, and no new one let in: said, not
/// a folder without an error whose links to folders are files.
#[test]
fn no_new_connection_ends_the_listing_at_the_first_link() {
    assert_eq!(links_never_answered(true), ["list", "kinds", "walk"].map(|way| (way, Err("error-login-ssh"), 1)));
}

/// E.55: a link the server answers about with a no (nothing there, no permission, a plain failure) is an
/// answer: it stays in the listing, as a file, with all the others. `/lf/` has a file, a folder's link,
/// and those of two photos: `gone.jpg` leads nowhere, `long.jpg` is refused here.
#[test]
fn a_link_refused_stays_in_the_listing() {
    use russh_sftp::protocol::StatusCode;
    use std::collections::BTreeMap;
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for (how, id) in [(StatusCode::PermissionDenied, "error-permission"), (StatusCode::Failure, "error-detail")] {
            let (server, world) = fake::start(&[]).await;
            world.untold.lock().unwrap().insert("/lf/long.jpg".into(), how);
            let listed = server.list("lf/").await.unwrap();
            let files: Vec<_> = listed.files.iter().map(|f| f.path.as_str()).collect();
            assert_eq!((files, listed.dirs), (vec!["lf/a.jpg", "lf/gone.jpg", "lf/long.jpg"], vec!["lf/out/".to_string()]), "{id}");
            let kinds: BTreeMap<String, bool> = server.kinds("lf/").await.unwrap().into_iter().collect();
            assert_eq!(kinds, [("a.jpg", false), ("gone.jpg", false), ("long.jpg", false), ("out", true)].map(|(n, folder)| (n.to_string(), folder)).into(), "{id}");
            // A copy names them as not read, and goes on.
            let p = crate::transfer::Progress::default();
            assert!(server.walk("lf/", &p).await.is_ok(), "{id}");
            let failed: BTreeMap<String, &str> = p.failed.lock().unwrap().iter().map(|(path, e)| (path.clone(), e.0)).collect();
            assert_eq!(failed, [("lf/gone.jpg", crate::source::NOT_FOUND), ("lf/long.jpg", id)].map(|(path, id)| (path.to_string(), id)).into());
        }
    });
}

/// E.50: a request left without an answer is said as on FTP (`ftp::error`), with the server's name; what the
/// server answers keeps its own words.
#[test]
fn a_request_never_answered_is_said_as_such() {
    use russh_sftp::client::error::Error as SftpError;
    let said = |e| crate::sftp::error(e, "Foto/a.jpg", "nas.invalid");
    assert_eq!(said(SftpError::Timeout), (crate::source::SILENT, "nas.invalid".to_string()));
    let (id, detail) = said(SftpError::UnexpectedPacket);
    assert_eq!((id, detail.starts_with("Foto/a.jpg: ")), ("error-detail", true));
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
