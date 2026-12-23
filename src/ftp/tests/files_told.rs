//! FTPFC (23/12): a link to a file that a server shows as the file, given by Duplicates as a copy
//! of it: the file deleted, only a link to nothing was left. Server: `fake.rs`
//! (`fake/followed.rs`).

use std::sync::Arc;

use super::super::Server;
use super::fake;
use crate::duplicates::Progress;
use crate::source::Store;

/// The groups Duplicates gives for `dir`, by path, and what it says it could not tell.
fn found(server: Arc<Server>, dir: &str) -> (Vec<Vec<String>>, Vec<String>) {
    let p = Progress::default();
    let groups = tokio::runtime::Runtime::new().unwrap().block_on(crate::duplicates::find(&Store::Ftp(server), dir, true, &p)).unwrap();
    let groups = groups.into_iter().map(|g| g.files.into_iter().map(|f| f.path.rsplit('/').next().unwrap().to_string()).collect()).collect();
    (groups, p.untold.into_inner().unwrap())
}

/// Where no listing tells the link (the Apache FtpServer): a file with the date of another of its
/// group may be a link to it, and is left out and named; a copy with another date is still given.
#[test]
fn ftpfc_a_link_nothing_tells_is_not_given_as_a_copy() {
    let (target, _) = fake::start();
    let server = Server::shared(target);
    let (groups, untold) = found(server.clone(), "dup-apache-two/");
    assert!(groups.is_empty(), "a file and a link to it given as copies: {groups:?}");
    assert_eq!(untold.len(), 1, "{untold:?}");
    let (groups, untold) = found(server, "dup-apache/");
    assert_eq!(groups.len(), 1, "the copy is not found any more: {groups:?}");
    assert!(groups[0].len() == 2 && groups[0].contains(&"copy.jpg".to_string()), "a file and a link to it given as copies: {groups:?}");
    assert_eq!(untold.len(), 1, "{untold:?}");
}

/// Where LIST tells the link and MLSD does not, on a server known to list every link as one: the
/// link is no copy, a copy is, even with the same date. That LIST only for a folder with files
/// that would make a group.
#[test]
fn ftpfc_a_link_only_list_tells_is_no_copy() {
    let (target, seen) = fake::start();
    *seen.greeting.lock().unwrap() = Some("pyftpdlib 1.5.10 ready.");
    let server = Server::shared(target);
    let (groups, untold) = found(server.clone(), "dup-big-two/");
    assert!(groups.is_empty() && untold.is_empty(), "a file and a link to it given as copies: {groups:?}, {untold:?}");
    let (groups, untold) = found(server.clone(), "dup-big/");
    assert_eq!((groups, untold), (vec![vec!["twin.jpg".to_string(), "photo.jpg".to_string()]], vec![]));
    seen.listed.lock().unwrap().clear();
    tokio::runtime::Runtime::new().unwrap().block_on(server.list("dup-big/")).unwrap();
    assert_eq!(*seen.listed.lock().unwrap(), ["MLSD /dup-big"], "a listing asks no more than before");
}

/// The same against real servers in containers on this computer (made-up user and data:
/// `notes/rapporti/giorno-2026-12-23/ftpfc.md`), the Apache FtpServer 1.2.1 and pyftpdlib 2.2.0.
/// `solo/`: `photo.jpg` and `link.jpg`, a link to it; `vera/`: `photo.jpg` and `copy.jpg`, with
/// another date; `misto/`: all three; `gemelle/`: a copy with the same date, given or named.
/// `EYECANSEE_FTP_HOST=127.0.0.1 EYECANSEE_FTP_PORT=2150 EYECANSEE_FTP_USER=… EYECANSEE_FTP_PASSWORD=…
/// cargo test ftpfc_live -- --ignored --nocapture`
#[test]
#[ignore = "needs an FTP server of the test containers: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD"]
fn ftpfc_live() {
    let var = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("{k} not set"));
    let port = var("EYECANSEE_FTP_PORT").parse().unwrap();
    let target = crate::ftp::Target { host: var("EYECANSEE_FTP_HOST"), port, user: var("EYECANSEE_FTP_USER"), password: var("EYECANSEE_FTP_PASSWORD"), secure: false };
    let server = Server::shared(target);
    let seen: Vec<_> = ["solo/", "vera/", "misto/", "gemelle/"].into_iter().map(|d| found(server.clone(), d)).collect();
    println!("port {port}: solo {:?}, vera {:?}, misto {:?}, gemelle {:?}", seen[0], seen[1], seen[2], seen[3]);
    assert!(seen[0].0.is_empty(), "a file and a link to it given as copies");
    assert!(seen[1].0.len() == 1 && seen[1].0[0].len() == 2, "a copy not found");
    assert!(seen[2].0.len() == 1 && seen[2].0[0].len() == 2 && seen[2].0[0].contains(&"copy.jpg".to_string()), "a file and a link to it given as copies, or no copy");
    assert_eq!(seen[3].0.len() + seen[3].1.len(), 1, "a copy with the same date neither given nor named");
}
