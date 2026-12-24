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

/// Delete for good of a folder that holds links: the links go (DELE), the folders are gone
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

/// First fault of the review of 19/12: the link `pf/walk/zsib` (to `sib/`, beside it) itself chosen
/// and deleted for good. Its ".." is the folder it is listed in, as that of a real folder: it was
/// taken for one, gone down, and the files of `sib/` went. Only the link goes.
#[test]
fn fcu_delete_of_a_link_to_a_folder_beside_it() {
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = Server::shared(target);
        let r = server.delete("pf/walk/zsib/").await;
        println!("delete of pf/walk/zsib/: {r:?}; DELE: {:?}", seen.deles.lock().unwrap());
        assert!(!seen.deleted("pf/walk/sib", "s.jpg") && !seen.deleted("pf/walk", "sib"), "the folder the link leads to was emptied");
        assert_eq!(r, Ok(()));
        assert!(seen.deleted("pf/walk", "zsib"), "the link is still there");
    });
}

/// First fault of the review of 19/12, at the end of a move: the link `pf/walk/zsib` itself cut and pasted to this
/// computer. What it leads to is copied, then only the link goes from the server, never the files
/// of `sib/`.
#[test]
fn fcu_move_of_a_link_to_a_folder_beside_it() {
    use crate::transfer::{Clip, Progress, run};
    let dir = std::env::temp_dir().join(format!("eyecansee-fcu-zsib-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = crate::source::Store::Ftp(Server::shared(target));
        let clip = Clip { op: server, base: "ftp://test-fcu/".into(), paths: vec!["pf/walk/zsib/".into()], cut: true, text: String::new() };
        let p = Progress::default();
        let (gone, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
        println!("move of pf/walk/zsib/: {r:?}, gone {gone:?}; DELE: {:?}", seen.deles.lock().unwrap());
        assert!(!seen.deleted("pf/walk/sib", "s.jpg") && !seen.deleted("pf/walk", "sib"), "the folder the link leads to was emptied");
        assert_eq!(std::fs::read(dir.join("zsib/s.jpg")).unwrap(), b"not a jpeg", "the copy");
        assert_eq!(r, Ok(()));
        assert!(seen.deleted("pf/walk", "zsib"), "the link is still there");
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// B2C of 19/12: where the server tells no link from a folder without touching it (no `unique`
/// nor lines "."/".." in its listing: LIST only, as `f2-from/`; MLSD without them, as pyftpdlib
/// and Pure-FTPd with `-b`, whose MLSD calls `link` a folder; and a greeting that names no server
/// whose LIST writes every link as one, `lists_links`), DELE was sent to each folder to
/// tell it. That a server never deletes a folder with its files on DELE cannot be shown, so
/// nothing goes there: Delete for good stops before anything, saying that the folder may be a
/// link.
#[test]
fn b2c_delete_where_links_cannot_be_told_stops() {
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = Server::shared(target);
        for (dir, own) in [("f2-from/album", "2024"), ("pyftpdlib", "sub"), ("pure-ftpd-b", "a.jpg")] {
            let r = server.delete(&format!("{dir}/")).await;
            println!("delete of {dir}/: {r:?}; DELE: {:?}", seen.deles.lock().unwrap());
            assert!(!seen.deleted("target", "precious.jpg") && !seen.deleted("f2-from/album/2024", "x.jpg"), "{dir}: a file went");
            assert!(!seen.deleted(dir, own) && !seen.deleted("pyftpdlib/sub", "b.jpg"), "{dir}: a file went");
            assert_eq!(r.map_err(|e| e.0), Err("delete-folder-or-link"), "{dir}");
        }
        assert!(seen.deles.lock().unwrap().is_empty(), "DELE sent: {:?}", seen.deles.lock().unwrap());
    });
}

/// B2C of 19/12, at the end of a move: `pure-ftpd-b/` cut and pasted to this computer. It is
/// copied; on the server nothing goes, and the end says its file copied but not moved; not among
/// the items that arrived during the move (second point of the review of 19/12: not true).
#[test]
fn b2c_move_where_links_cannot_be_told_leaves_the_originals() {
    use crate::transfer::{Clip, Progress, run};
    let dir = std::env::temp_dir().join(format!("eyecansee-b2c-move-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = crate::source::Store::Ftp(Server::shared(target));
        let clip = Clip { op: server, base: "ftp://test-b2c/".into(), paths: vec!["pure-ftpd-b/".into()], cut: true, text: String::new() };
        let p = Progress::default();
        let (gone, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
        let left = p.left.lock().unwrap().clone();
        let kept = p.kept.load(std::sync::atomic::Ordering::Relaxed);
        println!("move of pure-ftpd-b/: {r:?}, gone {gone:?}; left {left:?}; kept {kept}; DELE: {:?}", seen.deles.lock().unwrap());
        assert!(!seen.deleted("pure-ftpd-b", "a.jpg") && !seen.deleted("target", "precious.jpg"), "a file went");
        assert!(seen.deles.lock().unwrap().is_empty(), "DELE sent: {:?}", seen.deles.lock().unwrap());
        assert_eq!(std::fs::read(dir.join("pure-ftpd-b/a.jpg")).unwrap(), b"not a jpeg", "the copy");
        assert!(gone.is_empty(), "{gone:?}");
        assert_eq!((left.len(), kept), (0, 1), "said arrived during the move, or not said copied but not moved");
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// FTPVUO (23/12): empty folders cut and pasted from a server that does not tell a folder from a
/// link: made here, they stay there, and the end of the move names them; nothing said it, as only
/// the files that stay were counted. `f2-from/album/`, with a file, is told by its file alone.
#[test]
fn ftpvuo_empty_folders_that_stay_are_named() {
    use crate::transfer::{Clip, Progress, run};
    let dir = std::env::temp_dir().join(format!("eyecansee-ftpvuo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = crate::source::Store::Ftp(Server::shared(target));
        let clip = Clip { op: server, base: "ftp://test-ftpvuo/".into(), paths: ["ve/empty/", "ve/more/", "f2-from/album/"].map(String::from).into(), cut: true, text: String::new() };
        let p = Progress::default();
        let (gone, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
        let kept = p.kept.load(std::sync::atomic::Ordering::Relaxed);
        println!("{r:?}, gone {gone:?}; empty {:?}; kept {kept}", p.kept_empty.lock().unwrap());
        assert_eq!((r, gone), (Ok(()), vec![]));
        assert!(dir.join("empty").is_dir() && dir.join("more/deep").is_dir(), "the copies");
        assert!(!seen.deleted("ve", "empty") && !seen.deleted("ve/more", "deep") && seen.deles.lock().unwrap().is_empty(), "something went from the server");
        assert_eq!(*p.kept_empty.lock().unwrap(), ["ve/empty", "ve/more"]);
        assert_eq!(kept, 1);
        assert_eq!(p.kept_why.get().map(|e| e.1.as_str()), Some("empty"));
        // One empty folder alone: it arrived, so not "No file moved" (#454).
        std::fs::remove_dir(dir.join("empty")).unwrap();
        let (p, clip) = (Progress::default(), Clip { paths: ["ve/empty/"].map(String::from).into(), ..clip });
        run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await.1.unwrap();
        let told = crate::transfer_end::transfer_notice(&crate::i18n::I18n::new("en"), true, ["/in/"; 2], &Ok(()), &p).unwrap();
        assert_eq!(told.title, "Partly moved");
    });
    let _ = std::fs::remove_dir_all(&dir);
}
