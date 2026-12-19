//! Links to folders that the server shows as folders, told without touching them (FCU, B2 of
//! 18/12; 19/12): ProFTPD with `ShowSymlinks off` lists them as folders in MLSD and in LIST, but
//! its ".." inside one is the folder above the one it leads to, and its `unique` that of a folder
//! seen already when it leads to one. Server: `fake.rs`, `/pf/` (`fake/proftpd.rs`).

use super::super::Server;
use super::fake;

/// The links to folders of `/pf/walk/`, as `walk` names them.
const LINKS: [&str; 5] = ["pf/walk/out", "pf/walk/self", "pf/walk/sib/deep", "pf/walk/up", "pf/walk/zsib"];

/// Copy of a folder: every link to a folder is left out and named (as where the server says it
/// is a link, #183), not gone down. Before, the copy brought the files of the folder each leads
/// to, and those of `self` and `up` again and again, down to the depth limit.
#[test]
fn fcu_walk_leaves_out_the_links_proftpd_shows_as_folders() {
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = Server::shared(target);
        let p = crate::transfer::Progress::default();
        let walked = server.walk("pf/walk/", &p).await.map(|w| w.into_iter().map(|(path, _)| path).collect::<Vec<_>>());
        let mut skipped = p.links_skipped.lock().unwrap().clone();
        skipped.sort();
        println!("walk: {walked:?}; links left out: {skipped:?}");
        assert_eq!(walked.as_deref().map_err(|e| e.0), Ok(&["pf/walk/a.jpg", "pf/walk/sib/", "pf/walk/sib/s.jpg", "pf/walk/sub/", "pf/walk/sub/b.jpg"].map(String::from)[..]));
        assert_eq!(skipped, LINKS);
        assert!(seen.deles.lock().unwrap().is_empty(), "DELE sent: {:?}", seen.deles.lock().unwrap());
    });
}

/// Elimina per sempre of a folder that holds links: the links go (DELE), the folders are gone
/// down without a DELE first (B2 of 18/12 (a): a server that refuses DELE of a folder with
/// "Permission denied" stopped every deletion), and where the links lead stays.
#[test]
fn fcu_delete_tells_links_without_dele_of_the_folders() {
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = Server::shared(target);
        let r = server.delete("pf/walk/").await;
        let deles = seen.deles.lock().unwrap().clone();
        println!("delete of pf/walk/: {r:?}; DELE: {deles:?}");
        assert!(!seen.deleted("pf/keep", "k.jpg") && !seen.deleted("", "pf"), "where a link leads was touched");
        assert_eq!(r, Ok(()));
        for folder in ["/pf/walk", "/pf/walk/sub", "/pf/walk/sib"] {
            assert!(!deles.iter().any(|d| d.trim_end_matches('/') == folder), "DELE of the folder {folder}: {deles:?}");
        }
        assert!(seen.deleted("pf", "walk"), "the folder is still there");
    });
}

/// B2 of 18/12 (b): a link the server shows as a folder, whose DELE it refuses with a "550" that
/// does not say "permission" (`/pf/locked/link`): it was taken for a folder, gone down, and the
/// files where it leads went. The deletion stops; what the link leads to stays.
#[test]
fn fcu_delete_of_a_link_the_server_does_not_delete() {
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = Server::shared(target);
        let r = server.delete("pf/locked/").await;
        println!("delete of pf/locked/: {r:?}; DELE: {:?}", seen.deles.lock().unwrap());
        assert!(!seen.deleted("pf/keep", "k.jpg"), "the file where the link leads was deleted");
        assert!(r.is_err(), "{r:?}");
    });
}

/// The link itself chosen and deleted (`pf/walk/out/`, a folder in the grid): only the link goes.
#[test]
fn fcu_delete_of_the_link_itself() {
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = Server::shared(target);
        let r = server.delete("pf/walk/out/").await;
        println!("delete of pf/walk/out/: {r:?}; DELE: {:?}", seen.deles.lock().unwrap());
        assert!(!seen.deleted("pf/keep", "k.jpg") && !seen.deleted("pf", "keep"), "where the link leads was touched");
        assert_eq!(r, Ok(()));
        assert!(seen.deleted("pf/walk", "out"), "the link is still there");
    });
}

/// Cut and Paste of the folder to this computer: what is copied goes from the server, the links
/// stay where they are, named, and what they lead to is not touched; no DELE of a folder.
#[test]
fn fcu_move_leaves_the_links_proftpd_shows_as_folders() {
    use crate::transfer::{Clip, Progress, run};
    let dir = std::env::temp_dir().join(format!("eyecansee-fcu-move-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = crate::source::Store::Ftp(Server::shared(target));
        let clip = Clip { op: server, base: "ftp://test-fcu/".into(), paths: vec!["pf/walk/".into()], cut: true, text: String::new() };
        let p = Progress::default();
        let (gone, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
        let deles = seen.deles.lock().unwrap().clone();
        println!("move of pf/walk/: {r:?}, gone {gone:?}; DELE: {deles:?}");
        assert_eq!(r, Ok(()));
        assert!(!seen.deleted("pf/keep", "k.jpg"), "where a link leads was touched");
        for f in ["walk/a.jpg", "walk/sub/b.jpg", "walk/sib/s.jpg"] {
            assert_eq!(std::fs::read(dir.join(f)).unwrap(), b"not a jpeg", "{f}");
        }
        assert!(!dir.join("walk/out").exists() && !dir.join("walk/self").exists(), "a link gone down");
        for (folder, name) in [("pf/walk", "out"), ("pf/walk", "self"), ("pf/walk", "up"), ("pf/walk", "zsib"), ("pf/walk/sib", "deep")] {
            assert!(!seen.deleted(folder, name), "{folder}/{name}: a link not copied went");
        }
        assert!(!deles.iter().any(|d| matches!(d.trim_end_matches('/'), "/pf/walk" | "/pf/walk/sub" | "/pf/walk/sib")), "DELE of a folder: {deles:?}");
        assert!(seen.deleted("pf/walk", "a.jpg") && seen.deleted("pf/walk/sub", "b.jpg"), "what was copied is still there");
    });
    let _ = std::fs::remove_dir_all(&dir);
}
