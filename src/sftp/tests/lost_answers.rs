//! 24/12: a deletion or a rename done by the server, its answer lost with the connection
//! (`sftp/lost.rs`). Tried again on a new connection, it found the item gone and said "not found":
//! a folder being deleted was left half deleted. Against the server of `fake.rs`, which does what
//! it is asked and ends the connection instead of answering.

use std::sync::atomic::Ordering;

use super::fake::{self, Renames};
use crate::source::NOT_FOUND;

fn chunks(data: &'static [u8]) -> crate::source::ChunksIn {
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    tx.try_send(Ok(bytes::Bytes::from_static(data))).unwrap();
    rx
}

/// A file, then a folder with all it holds, each deletion done and never answered: deleted, on a
/// new connection each time. A file that is not there, asked on a connection that works, is "not
/// found" as before, and a deletion that is answered goes as before.
#[test]
fn a_deletion_whose_answer_was_lost_is_done() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[("unsaid-a.bin", 4, b"data"), ("plain.bin", 4, b"data")]).await;
        let made = || world.connections.load(Ordering::SeqCst);
        assert_eq!(server.delete("nothing.bin").await.map_err(|e| e.0), Err(NOT_FOUND), "at the first try");
        assert_eq!(made(), 1);
        assert_eq!(server.delete("unsaid-a.bin").await, Ok(()));
        assert_eq!(made(), 2, "the deletion went again on a new connection");
        // `a.jpg`, `sub/b.jpg`, `sub/` and the folder: four deletions, four answers lost.
        assert_eq!(server.delete("unsaid/").await, Ok(()));
        assert_eq!(made(), 6);
        assert_eq!(server.delete("plain.bin").await, Ok(()));
        let left = server.names("").await.unwrap();
        assert!(!["unsaid-a.bin", "unsaid", "plain.bin"].iter().any(|n| left.contains(*n)), "{left:?}");
        assert_eq!(made(), 6);
    });
}

/// A rename done and never answered: renamed, as the file at the new name shows (the size and
/// the date the old one had, and nothing at the old name). A rename never answered after which
/// the file is gone and another file has the new name is not said done: "not found", as before.
#[test]
fn a_rename_whose_answer_was_lost_is_done_only_when_sure() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        for (name, data) in [("r1.jpg", &b"ours"[..]), ("v1.jpg", b"ours"), ("v2.jpg", b"another file")] {
            server.write_chunks(&format!("up/{name}"), chunks(data), true, None).await.unwrap();
        }
        *world.renames.lock().unwrap() = Renames::Unanswered;
        assert_eq!(server.rename("up/r1.jpg", "up/r2.jpg").await, Ok(()));
        assert_eq!(world.connections.load(Ordering::SeqCst), 2, "the rename went again on a new connection");
        assert_eq!((world.wrote("r1.jpg"), world.wrote("r2.jpg")), (None, Some(b"ours".to_vec())));
        *world.renames.lock().unwrap() = Renames::Vanished;
        assert_eq!(server.rename("up/v1.jpg", "up/v2.jpg").await.map_err(|e| e.0), Err(NOT_FOUND), "not sure: not done");
        assert_eq!(world.wrote("v2.jpg"), Some(b"another file".to_vec()));
        // At the first try, a file that is not there is "not found" as before.
        assert_eq!(server.rename("up/nothing.jpg", "up/n2.jpg").await.map_err(|e| e.0), Err(NOT_FOUND));
    });
}

/// Each deletion and each rename taken as done is a line of the log, which names no file.
#[test]
fn the_log_says_what_was_taken_as_done() {
    let log = std::env::temp_dir().join(format!("eyecansee-sftp-lost-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log);
    if crate::audit_family_1::own_folder_with("sftp::tests::lost_answers::the_log_says_what_was_taken_as_done", &[("EYECANSEE_LOG", log.as_os_str())]) {
        let _ = std::fs::remove_file(&log);
        return;
    }
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[("unsaid-a.bin", 4, b"data")]).await;
        server.write_chunks("up/r1.jpg", chunks(b"ours"), true, None).await.unwrap();
        assert_eq!(server.delete("nothing.bin").await.map_err(|e| e.0), Err(NOT_FOUND));
        assert_eq!(server.delete("unsaid-a.bin").await, Ok(()));
        *world.renames.lock().unwrap() = Renames::Unanswered;
        assert_eq!(server.rename("up/r1.jpg", "up/r2.jpg").await, Ok(()));
    });
    let log = std::fs::read_to_string(std::env::var_os("EYECANSEE_LOG").unwrap()).unwrap();
    let said: Vec<&str> = log.lines().filter(|l| l.contains("taken as done")).collect();
    assert_eq!(said.len(), 2, "{log}");
    assert!(said[0].contains("sftp: a deletion") && said[1].contains("sftp: a rename"), "{said:?}");
    assert!(!said.iter().any(|l| l.contains("unsaid") || l.contains(".jpg")), "a name in the log: {said:?}");
}

/// Audit 30/12 T30c.4: a new file made by the server and the answer lost with the connection: asked
/// again, its own name was taken, and the paste said "there is already an item with this name". It is
/// written, on the new connection. An empty file of someone else, with no connection lost, stays
/// (Q42).
#[test]
fn a_new_file_whose_answer_was_lost_is_written() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        world.lose_open.store(true, Ordering::SeqCst);
        assert_eq!(server.write_chunks("up/new.jpg", chunks(b"ours"), true, None).await, Ok(()));
        assert_eq!((world.wrote("new.jpg"), world.connections.load(Ordering::SeqCst)), (Some(b"ours".to_vec()), 2));
        let (tx, none) = tokio::sync::mpsc::channel(1);
        drop(tx);
        server.write_chunks("up/empty.jpg", none, true, None).await.unwrap();
        assert_eq!(server.write_chunks("up/empty.jpg", chunks(b"ours"), true, None).await.map_err(|e| e.0), Err("error-exists"));
        assert_eq!(world.wrote("empty.jpg"), Some(Vec::new()), "written over an item there");
    });
}
