//! Servers whose listings have no lines "." and "..", but whose LIST writes every link as one
//! (`tree::lists_links`: vsftpd, pyftpdlib, SFTPGo; 19/12, seen in podman and on a Storage Box):
//! Delete for good, emptying the trash and the end of a move work there as before B2C, a folder
//! told by LIST, and what a link leads to is never touched. Server: `fake.rs`, its greeting set
//! to the one of each server (made-up versions).

use super::super::Server;
use super::fake;

const VSFTPD: &str = "(vsFTPd 3.0.5)";
const PYFTPDLIB: &str = "pyftpdlib 1.5.10 ready.";
const SFTPGO: &str = "SFTPGo_2.7.5";

/// The fake server, greeting as `greeting`.
fn server(greeting: &'static str) -> (crate::ftp::Target, std::sync::Arc<fake::Seen>) {
    let (target, seen) = fake::start();
    *seen.greeting.lock().unwrap() = Some(greeting);
    (target, seen)
}

/// Delete for good, as emptying the trash deletes each item: on vsftpd (LIST only) `f2-to/album/`,
/// whose `2024` is a link to `f2-from/album/2024/`, then `f2-from/album/` itself; on pyftpdlib
/// (MLSD calls `link` a folder, LIST a link) `pyftpdlib/`; on SFTPGo (MLSD calls a link a file)
/// `links/`. Each folder goes; where a link leads stays. With B2C every one stopped with
/// "delete-unseen-failed", nothing deleted.
#[test]
fn b2c_delete_where_list_shows_every_link() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (target, seen) = server(VSFTPD);
        let s = Server::shared(target);
        let r = s.delete("f2-to/album/").await;
        println!("vsftpd, delete of f2-to/album/: {r:?}; DELE: {:?}", seen.deles.lock().unwrap());
        assert!(!seen.deleted("f2-from/album/2024", "x.jpg") && !seen.deleted("f2-from/album", "2024"), "vsftpd: where the link leads was touched");
        assert_eq!(r, Ok(()), "vsftpd, f2-to/album/");
        assert!(seen.deleted("f2-to/album", "2024") && seen.deleted("f2-to", "album"), "vsftpd: the link or its folder still there");
        let r = s.delete("f2-from/album/").await;
        println!("vsftpd, delete of f2-from/album/: {r:?}");
        assert_eq!(r, Ok(()), "vsftpd, f2-from/album/");
        assert!(seen.deleted("f2-from/album/2024", "x.jpg") && seen.deleted("f2-from", "album"), "vsftpd: the folder still there");

        let (target, seen) = server(PYFTPDLIB);
        let r = Server::shared(target).delete("pyftpdlib/").await;
        println!("pyftpdlib, delete of pyftpdlib/: {r:?}; DELE: {:?}", seen.deles.lock().unwrap());
        assert!(!seen.deleted("target", "precious.jpg") && !seen.deleted("", "target"), "pyftpdlib: where the link leads was touched");
        assert_eq!(r, Ok(()), "pyftpdlib");
        assert!(seen.deleted("pyftpdlib/sub", "b.jpg") && seen.deleted("", "pyftpdlib"), "pyftpdlib: the folder still there");

        let (target, seen) = server(SFTPGO);
        let r = Server::shared(target).delete("links/").await;
        println!("SFTPGo, delete of links/: {r:?}; DELE: {:?}", seen.deles.lock().unwrap());
        assert_eq!(r, Ok(()), "SFTPGo");
        assert!(seen.deleted("links", "uno.jpg") && seen.deleted("", "links"), "SFTPGo: the folder still there");
    });
}

/// A link to a folder that MLSD shows as a folder and LIST leaves out (a hidden name, `/py-dotless/`
/// with `.hidden`, to `/target/`): LIST does not say what it is, so even on pyftpdlib it is not
/// gone down; the deletion stops there, saying the folder could not be checked, and what the link
/// leads to stays.
#[test]
fn b2c_delete_of_a_link_list_leaves_out_stops() {
    let (target, seen) = server(PYFTPDLIB);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let r = Server::shared(target).delete("py-dotless/").await;
        println!("delete of py-dotless/: {r:?}; DELE: {:?}", seen.deles.lock().unwrap());
        assert!(!seen.deleted("target", "precious.jpg"), "the file where the link leads was deleted");
        assert_eq!(r.map_err(|e| e.0), Err("delete-unseen-failed"));
    });
}

/// Cut and Paste to this computer: on vsftpd `f2-from/album/` goes from the server once copied;
/// on pyftpdlib `pyftpdlib/` is copied but its link (left out of the copy, named) and the folder
/// holding it stay, and what the link leads to is not touched. With B2C the originals all stayed.
#[test]
fn b2c_move_where_list_shows_every_link() {
    use crate::transfer::{Clip, Progress, run};
    let dir = std::env::temp_dir().join(format!("eyecansee-b2c-listed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = crate::source::Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for (greeting, path) in [(VSFTPD, "f2-from/album/"), (PYFTPDLIB, "pyftpdlib/")] {
            let (target, seen) = server(greeting);
            let clip = Clip { op: crate::source::Store::Ftp(Server::shared(target)), base: "ftp://test-b2c-listed/".into(), paths: vec![path.into()], cut: true, text: String::new() };
            let p = Progress::default();
            let (gone, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
            let (left, kept, named) = (p.left.lock().unwrap().clone(), p.kept.load(std::sync::atomic::Ordering::Relaxed), p.links_skipped.lock().unwrap().clone());
            println!("{greeting}, move of {path}: {r:?}, gone {gone:?}; left {left:?}; kept {kept}; links named {named:?}; DELE: {:?}", seen.deles.lock().unwrap());
            assert_eq!(r, Ok(()), "{greeting}");
            assert!(!seen.deleted("target", "precious.jpg"), "{greeting}: where the link leads was touched");
            assert_eq!((left.len(), kept), (0, 0), "{greeting}: an original said not moved");
            if greeting == VSFTPD {
                assert_eq!(std::fs::read(dir.join("album/2024/x.jpg")).unwrap(), b"not a jpeg", "the copy");
                assert!(seen.deleted("f2-from/album/2024", "x.jpg") && seen.deleted("f2-from", "album"), "vsftpd: the original still there");
            } else {
                assert_eq!(std::fs::read(dir.join("pyftpdlib/sub/b.jpg")).unwrap(), b"not a jpeg", "the copy");
                assert_eq!(named, ["pyftpdlib/link"], "the link left out, named");
                assert!(seen.deleted("pyftpdlib/sub", "b.jpg") && seen.deleted("pyftpdlib", "sub"), "pyftpdlib: the original still there");
                assert!(!seen.deleted("pyftpdlib", "link"), "pyftpdlib: the link left out went");
            }
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// The greetings of the servers that list every link as one, as each says it, and of others.
#[test]
fn lists_links_by_greeting() {
    for (greeting, lists) in [(VSFTPD, true), (PYFTPDLIB, true), (SFTPGO, true), ("ProFTPD Server (Debian) [127.0.0.1]", false), ("test server", false), ("Microsoft FTP Service", false), ("", false)] {
        assert_eq!(crate::ftp::tree::lists_links(greeting), lists, "{greeting:?}");
    }
}

/// The same against a real server (19/12): vsftpd, pyftpdlib, ProFTPD with `ShowSymlinks` on and
/// off in throwaway containers, a Storage Box's test account (SFTPGo). Made-up data below
/// `EYECANSEE_FTP_DIR` (default the top folder): `a/a.txt`, `la` (a link to `a`, beside it),
/// `top/sub/s.txt` and `top/ls` (a link to `sub`), `del/d.txt` with `del/link` (to
/// `../keep-del`), the same in `tr/` (to `../keep-tr`) and `mv/` (to `../keep-mv`), each
/// `keep-*/keep.txt`, and `.EyeCanSee-trash/keep-tr/keep.txt`, where `tr/link` leads once in the
/// trash; `odd/ x/in.txt` (a folder whose name starts with a space) beside `odd/x`, a link to
/// `odd/target/` (with `precious.txt`). Delete for good of `la/`, `top/ls/`, `del/`, `a/` and
/// `top/`; `tr/` into the trash, then its item deleted; `mv/` cut and pasted to this computer;
/// `odd/x/`, which must not empty either folder (third round of the review of 19/12); then the
/// whole trash emptied (on vsftpd its LIST leaves it out). Nothing behind a link may go, and each
/// deletion but that of `odd/x/` must end. `EYECANSEE_FTP_HOST=… EYECANSEE_FTP_PORT=…
/// EYECANSEE_FTP_USER=… EYECANSEE_FTP_PASSWORD=… cargo test links_live -- --ignored --nocapture`
#[test]
#[ignore = "needs a real FTP server with the data made: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD"]
fn links_live() {
    use crate::source::{Deletion, Store, TRASH_DIR};
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} not set"));
    let top = std::env::var("EYECANSEE_FTP_DIR").unwrap_or_default();
    let target = crate::ftp::Target { host: var("EYECANSEE_FTP_HOST"), port: var("EYECANSEE_FTP_PORT").parse().unwrap(), user: var("EYECANSEE_FTP_USER"), password: var("EYECANSEE_FTP_PASSWORD"), secure: false };
    let server = Server::shared(target);
    let op = Store::Ftp(server.clone());
    let mut wrong = Vec::new();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let at = |p: &str| format!("{top}{p}");
        let trash = format!("{top}{TRASH_DIR}/tr/");
        let steps = [(at("la/"), Deletion::Permanent), (at("top/ls/"), Deletion::Permanent), (at("del/"), Deletion::Permanent), (at("tr/"), Deletion::TrashFolder), (trash, Deletion::Permanent)];
        for (path, how) in steps {
            let r = op.delete(&path, how).await;
            println!("{path} ({how:?}): {r:?}; still there: {}", server.exists(path.trim_end_matches('/')).await);
            if r.is_err() {
                wrong.push(format!("{path}: {r:?}"));
            }
        }
        for (dir, name) in [("a/", "a.txt"), ("top/sub/", "s.txt"), ("keep-del/", "keep.txt"), ("keep-tr/", "keep.txt"), (".EyeCanSee-trash/keep-tr/", "keep.txt")] {
            if !server.names(&at(dir)).await.unwrap_or_default().contains(name) {
                wrong.push(format!("{dir}{name} deleted, behind a link"));
            }
        }
        let to = std::env::temp_dir().join(format!("eyecansee-links-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&to);
        std::fs::create_dir_all(&to).unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(to.to_str().unwrap())).unwrap());
        let clip = crate::transfer::Clip { op: op.clone(), base: "ftp://test-links-live/".into(), paths: vec![at("mv/")], cut: true, text: String::new() };
        let p = crate::transfer::Progress::default();
        let (_, r) = crate::transfer::run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
        let left = server.names(&at("mv/")).await.unwrap_or_default();
        let (named, kept) = (p.links_skipped.lock().unwrap().clone(), p.kept.load(std::sync::atomic::Ordering::Relaxed));
        println!("mv/ (Cut, Paste): {r:?}; left there {left:?}; links named {named:?}; kept {kept}; m.txt arrived {}", to.join("mv/m.txt").exists());
        if r.is_err() || left.contains("m.txt") || !to.join("mv/m.txt").exists() || !server.names(&at("keep-mv/")).await.unwrap_or_default().contains("keep.txt") {
            wrong.push(format!("mv/ moved: {r:?}, left there {left:?}"));
        }
        let _ = std::fs::remove_dir_all(&to);
        for path in [at("a/"), at("top/")] {
            let r = op.delete(&path, Deletion::Permanent).await;
            let there = server.exists(path.trim_end_matches('/')).await;
            println!("{path}: {r:?}; still there: {there}");
            if r.is_err() || there {
                wrong.push(format!("{path}: {r:?}, still there {there}"));
            }
        }
        let r = op.delete(&at("odd/x/"), Deletion::Permanent).await;
        println!("odd/x/ (a link, beside the folder \" x\"): {r:?}");
        for (dir, name) in [("odd/ x/", "in.txt"), ("odd/target/", "precious.txt")] {
            if !server.names(&at(dir)).await.unwrap_or_default().contains(name) {
                wrong.push(format!("{dir}{name} deleted"));
            }
        }
        let trash = format!("{top}{TRASH_DIR}/");
        let r = op.delete(&trash, Deletion::Permanent).await;
        let there = server.is_dir(&trash).await;
        println!("{trash} emptied: {r:?}; still there: {there}");
        if r.is_err() || there || !server.names(&at("keep-tr/")).await.unwrap_or_default().contains("keep.txt") {
            wrong.push(format!("{trash} emptied: {r:?}, still there {there}"));
        }
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Names with a space at an end against a real server (21/12, the stop on them taken out): below
/// `EYECANSEE_FTP_DIR`, in each of `a/` to `h/` a link `x` to `../target-<letter>/` (with
/// `precious.txt`) beside a folder named `x` with a space (with `in.txt`): ` x` in `a`, `c`, `e`,
/// `h`, `x ` in the others. Delete for good of the link `a/x/` and `b/x/`, of the folder `c/ x/`
/// and `d/x /`, of `e/` and `f/`; `g/` and `h/` cut and pasted to this computer. Each must end
/// or stop with "delete-unseen-failed" (at a name with a space in front, on every server), and
/// nothing where a link leads may go; what went, and the folder `x` that arrived, are printed,
/// to compare with the server's own files. Then `i/`, with `a.jpg` and the folder ` x` (with
/// `in.txt`) and no `x`: its Delete for good stops on every server, `a.jpg` still there (review
/// of 21/12). Made-up data; same variables as `links_live`.
#[test]
#[ignore = "needs a real FTP server with the data made: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD"]
fn spaces_live() {
    use crate::source::{Deletion, Store};
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} not set"));
    let top = std::env::var("EYECANSEE_FTP_DIR").unwrap_or_default();
    let target = crate::ftp::Target { host: var("EYECANSEE_FTP_HOST"), port: var("EYECANSEE_FTP_PORT").parse().unwrap(), user: var("EYECANSEE_FTP_USER"), password: var("EYECANSEE_FTP_PASSWORD"), secure: false };
    let server = Server::shared(target);
    let op = Store::Ftp(server.clone());
    let mut wrong = Vec::new();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let at = |p: &str| format!("{top}{p}");
        for (case, path) in [("a", "a/x/"), ("b", "b/x/"), ("c", "c/ x/"), ("d", "d/x /"), ("e", "e/"), ("f", "f/")] {
            let r = op.delete(&at(path), Deletion::Permanent).await;
            println!("SPACES {case}: delete {:?}: {r:?}; left in {case}/: {:?}", at(path), server.names(&at(&format!("{case}/"))).await);
            if r.as_ref().is_err_and(|e| e.0 != "delete-unseen-failed") {
                wrong.push(format!("{path}: {r:?}"));
            }
        }
        for case in ["g", "h"] {
            let to = std::env::temp_dir().join(format!("eyecansee-spaces-live-{case}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&to);
            std::fs::create_dir_all(&to).unwrap();
            let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(to.to_str().unwrap())).unwrap());
            let clip = crate::transfer::Clip { op: op.clone(), base: "ftp://test-spaces-live/".into(), paths: vec![at(&format!("{case}/"))], cut: true, text: String::new() };
            let p = crate::transfer::Progress::default();
            let (_, r) = crate::transfer::run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
            let arrived: Vec<String> = std::fs::read_dir(to.join(case)).map(|d| d.filter_map(|e| Some(format!("{:?}", e.ok()?.file_name()))).collect()).unwrap_or_default();
            let (named, kept, left) = (p.links_skipped.lock().unwrap().clone(), p.kept.load(std::sync::atomic::Ordering::Relaxed), p.left.lock().unwrap().len());
            println!("SPACES {case}: cut and paste: {r:?}; arrived in {case}/: {arrived:?}; links named {named:?}; kept {kept}; left {left}; still there: {:?}", server.names(&at(&format!("{case}/"))).await);
            if r.is_err() {
                wrong.push(format!("{case}/ moved: {r:?}"));
            }
            let _ = std::fs::remove_dir_all(&to);
        }
        let r = op.delete(&at("i/"), Deletion::Permanent).await;
        let left = server.names(&at("i/")).await;
        println!("SPACES i: delete {:?}: {r:?}; left in i/: {left:?}", at("i/"));
        if !r.as_ref().is_err_and(|e| e.0 == "delete-unseen-failed") || !left.unwrap_or_default().contains("a.jpg") {
            wrong.push(format!("i/: {r:?}, a.jpg gone or not stopped"));
        }
        for case in ["a", "b", "c", "d", "e", "f", "g", "h"] {
            if !server.names(&at(&format!("target-{case}/"))).await.unwrap_or_default().contains("precious.txt") {
                wrong.push(format!("target-{case}/precious.txt deleted, behind a link"));
            }
        }
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}
