//! NV (doubts of 16/12, FTP 1 and 2), against a real ProFTPD 1.3.9 in a throwaway container on
//! this computer (made-up user and data, `notes/rapporti/giorno-2026-12-16/provelinux.md`).
//! With `ShowSymlinks off` ProFTPD follows a link to a folder in MLSD **and** in LIST: both say
//! `link` is a folder (`type=dir`, `drwxr-xr-x`), so `mark_links` has nothing to go by and
//! `delete_but` goes down the link and deletes what is in the folder it leads to. And `LIST
//! /Foto [2024]` is taken as a pattern: ProFTPD answers with the folders `/Foto 0`, `/Foto 2`,
//! `/Foto 4`, not with what is in `Foto [2024]` (`a*b` the same, with `axxb`).
//!
//! The server's folders: `del/`, `Foto [2024]/`, `a*b/`, each with a file and `link`, a link to
//! its own `keep-*/` with `keep.txt` in it (next to them `Foto 0/`, `Foto 2/`, `Foto 4/`, `axxb/`).
//! `EYECANSEE_FTP_HOST=127.0.0.1 EYECANSEE_FTP_PORT=2121 EYECANSEE_FTP_USER=… EYECANSEE_FTP_PASSWORD=…
//! cargo test proftpd_links_live -- --ignored --nocapture`; the data is made again before each run.

#[test]
#[ignore = "shows NV FTP 1 (doubts of 16/12): needs the ProFTPD of the test container, EYECANSEE_FTP_PORT"]
fn proftpd_links_live() {
    let server = live_server();
    let mut lost = Vec::new();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for (folder, kept) in [("del/", "keep-del/"), ("Foto [2024]/", "keep-foto/"), ("a*b/", "keep-star/")] {
            let before = server.names(kept).await.unwrap();
            assert!(before.contains("keep.txt"), "the server's data is not there: {kept} {before:?}");
            let r = server.delete(folder).await;
            let after = server.names(kept).await.unwrap_or_default();
            println!("{folder}: delete {r:?}; {kept} now {after:?}; {folder} there: {}", server.exists(folder.trim_end_matches('/')).await);
            if !after.contains("keep.txt") {
                lost.push(format!("deleting {folder} deleted {kept}keep.txt, behind the link"));
            }
        }
    });
    assert!(lost.is_empty(), "{lost:#?}");
}

/// Same server: `tr/` (a file and `link` to `keep-tr/`) moved into EyeCanSee's trash, as Delete
/// does with the Options as they come, then the trash emptied (each item deleted for good, as
/// "Empty the trash"). The move renames the folder: `keep-tr/keep.txt` stays. Emptying the trash
/// goes down `link` with `ShowSymlinks off`.
#[test]
#[ignore = "shows NV FTP 1 (doubts of 16/12): needs the ProFTPD of the test container, EYECANSEE_FTP_PORT"]
fn proftpd_trash_live() {
    let server = live_server();
    let op = crate::source::Store::Ftp(server.clone());
    let trash = format!("{}/", crate::source::TRASH_DIR);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert!(server.names("keep-tr/").await.unwrap().contains("keep.txt"), "the server's data is not there");
        op.delete("tr/", crate::source::Deletion::TrashFolder).await.unwrap();
        let in_trash = server.names(&trash).await.unwrap();
        let kept = server.names("keep-tr/").await.unwrap();
        println!("in the trash {in_trash:?}; keep-tr/ {kept:?}");
        assert!(kept.contains("keep.txt"), "moving tr/ into the trash deleted keep-tr/keep.txt");
        let r = op.delete(&format!("{trash}tr/"), crate::source::Deletion::Permanent).await;
        let kept = server.names("keep-tr/").await.unwrap_or_default();
        println!("trash emptied: {r:?}; keep-tr/ {kept:?}");
        assert!(kept.contains("keep.txt"), "emptying the trash deleted keep-tr/keep.txt, behind the link");
    });
}

/// Same server, any `ShowSymlinks`: `Vero [2024]/` (`y.txt`, `sub/x.txt`, no link) next to
/// `Vero 0/` and `Vero 2/`, `v*w/` (`sub/x.txt`) next to `vxxw/`, deleted for good: whether the
/// LIST taken as a pattern touches the folders next to them.
#[test]
#[ignore = "NV FTP 2 (doubts of 16/12): needs the ProFTPD of the test container, EYECANSEE_FTP_PORT"]
fn proftpd_patterns_live() {
    let server = live_server();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for folder in ["Vero [2024]/", "v*w/"] {
            let r = server.delete(folder).await;
            println!("{folder}: delete {r:?}; still there: {}", server.exists(folder.trim_end_matches('/')).await);
        }
        for decoy in ["Vero 0/", "Vero 2/", "vxxw/"] {
            let names = server.names(decoy).await.unwrap_or_default();
            println!("{decoy} {names:?}");
            assert!(names.contains("decoy.txt"), "{decoy}decoy.txt deleted");
        }
    });
}

pub(super) fn live_server() -> std::sync::Arc<crate::ftp::Server> {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} not set"));
    crate::ftp::Server::shared(crate::ftp::Target {
        host: var("EYECANSEE_FTP_HOST"),
        port: var("EYECANSEE_FTP_PORT").parse().unwrap(),
        user: var("EYECANSEE_FTP_USER"),
        password: var("EYECANSEE_FTP_PASSWORD"),
        secure: false,
    })
}
