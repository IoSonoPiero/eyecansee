//! 24/12: a deletion or a rename done by the server, its answer lost with the connection. Sent
//! again on a new connection (`with!`), it found the item gone and said "not found", as on SFTP
//! (`sftp/tests/lost_answers.rs`). Against the server of `fake.rs`, which does what it is asked
//! and closes the connection instead of answering.

use std::sync::atomic::Ordering;

use super::fake;
use super::names_told::{VSFTPD, server};
use crate::source::NOT_FOUND;

/// A folder with all it holds, each DELE and RMD done and never answered: deleted. A file that
/// is not there, asked on a connection that works, is "not found" as before; and so is a folder
/// that is not empty, refused on a new connection after the idle one was closed: it is there.
/// The server greets as vsftpd, whose listings tell a folder from a link.
#[test]
fn a_deletion_whose_answer_was_lost_is_done() {
    let (server, seen) = server(VSFTPD);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert_eq!(server.delete("loop/nothing.jpg").await.map_err(|e| e.0), Err(NOT_FOUND), "at the first try");
        let before = seen.connections.load(Ordering::SeqCst);
        assert_eq!(server.delete("unsaid/").await, Ok(()));
        assert!(seen.connections.load(Ordering::SeqCst) >= before + 4, "four answers lost, a new connection after each");
        assert!(!server.names("").await.unwrap().contains("unsaid"));
        assert!(!server.is_dir("unsaid/").await);
        // Answered, then the server closes the connection, which goes back to the pool.
        assert_eq!(server.size("hang-up.jpg").await, Ok(10));
        assert_eq!(server.remove_dir("loop/").await.map_err(|e| e.0), Err(NOT_FOUND), "refused on the second try: not done");
        assert!(server.is_dir("loop/").await);
    });
}

/// A rename made and never answered (`/hush/`): renamed, since the new name, free just before,
/// is there now and the old one is gone. A file that is not there is "not found" as before.
#[test]
fn a_rename_whose_answer_was_lost_is_done() {
    let (target, _seen) = fake::start();
    let server = crate::ftp::Server::shared(target);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert_eq!(server.rename("hush/a.jpg", "hush/.a.jpg.eyecansee-moving").await, Ok(()));
        assert_eq!((server.size("hush/a.jpg").await.map_err(|e| e.0), server.size("hush/.a.jpg.eyecansee-moving").await), (Err(NOT_FOUND), Ok(10)));
        assert_eq!(server.rename("loop/nothing.jpg", "loop/n2.jpg").await.map_err(|e| e.0), Err(NOT_FOUND), "at the first try");
    });
}

/// A rename over a file made and never answered: the second try finds nothing to rename, which
/// was taken as "this server does not rename over a file", for good, and the new file was then
/// moved aside as if it were the old one. An error now, and the next rename over a file is tried.
#[test]
fn a_rename_over_whose_answer_was_lost_teaches_nothing() {
    let (target, _seen) = fake::start();
    let server = crate::ftp::Server::shared(target);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        // A connection in the pool: only a command sent on one of those is sent again.
        assert_eq!(server.size("hush/a.jpg").await, Ok(10));
        let lost = server.rename_over("hush/a.jpg", "hush/.a.jpg.eyecansee-moving").await;
        assert_eq!(lost.map(|r| r.map_err(|e| e.0)), Some(Err(NOT_FOUND)));
        assert_eq!(server.rename_over("loop/a.jpg", "loop/b.jpg").await, Some(Ok(())), "renames over a file still tried");
    });
}

/// Each deletion and each rename taken as done is a line of the log, which names no file.
#[test]
fn the_log_says_what_was_taken_as_done() {
    let log = std::env::temp_dir().join(format!("eyecansee-ftp-lost-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    if crate::audit_family_1::own_folder_with("ftp::tests::lost_answers::the_log_says_what_was_taken_as_done", &[("EYECANSEE_LOG", log.as_os_str())]) {
        let _ = std::fs::remove_file(&log);
        return;
    }
    let (server, _seen) = server(VSFTPD);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert_eq!(server.delete("loop/nothing.jpg").await.map_err(|e| e.0), Err(NOT_FOUND));
        assert_eq!(server.delete("unsaid/a.jpg").await, Ok(()));
        assert_eq!(server.rename("hush/a.jpg", "hush/.a.jpg.eyecansee-moving").await, Ok(()));
    });
    let log = std::fs::read_to_string(std::env::var_os("EYECANSEE_LOG").unwrap()).unwrap();
    let said: Vec<&str> = log.lines().filter(|l| l.contains("taken as done")).collect();
    assert_eq!(said.len(), 2, "{log}");
    assert!(said[0].contains("ftp: a deletion") && said[1].contains("ftp: a rename"), "{said:?}");
    assert!(!said.iter().any(|l| l.contains("unsaid") || l.contains(".jpg")), "a name in the log: {said:?}");
}
