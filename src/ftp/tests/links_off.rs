//! A link to a folder that the server shows as a folder (16/12, FTL): ProFTPD with
//! `ShowSymlinks off` says `type=dir` in MLSD and `drwxr-xr-x` in LIST, so no listing tells it
//! from a folder. Deleting the folder that holds it, or the link itself, went down it and deleted
//! the files of the folder it leads to, then stopped on the link ("550 Not a directory"). So in
//! `/Foto [2024]/` and `/a*b/`, whose LIST finds other folders (`/Foto 0/`, `/axxb/`), as the
//! name is read as a pattern. Server: `fake.rs` (`OFF`, each `link` → `/target/`).

use super::super::Server;
use super::fake;

/// The folders of `fake.rs` whose `link` the server shows as a folder.
const OFF: [&str; 3] = ["proftpd-off", "Foto [2024]", "a*b"];

/// The folders that a name read as a pattern finds, beside those of `OFF`: never touched.
const OTHERS: [(&str, &str); 4] = [("Foto 0", "decoy0.jpg"), ("Foto 2", "decoy2.jpg"), ("Foto 4", "decoy4.jpg"), ("axxb", "decoyx.jpg")];

/// What must stay whatever is deleted: the file where the links lead, and the folders beside.
fn untouched(seen: &fake::Seen, what: &str) {
    assert!(!seen.deleted("target", "precious.jpg"), "{what}: the file where the link leads was deleted");
    assert!(!seen.deleted("", "target"), "{what}: the folder where the link leads was deleted");
    for (dir, name) in OTHERS {
        assert!(!seen.deleted(dir, name) && !seen.deleted("", dir), "{what}: {dir}/{name} deleted");
    }
}

/// The folder that holds the link goes, with its file and the link; where the link leads stays.
/// The folder above it listed as ProFTPD lists it too (`Seen::tells`), to tell the folder chosen.
#[test]
fn ftl_delete_of_a_folder_with_a_link_shown_as_a_folder() {
    let (target, seen) = fake::start();
    seen.tells.store(true, std::sync::atomic::Ordering::SeqCst);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = Server::shared(target);
        for dir in OFF {
            let r = server.delete(&format!("{dir}/")).await;
            println!("delete of {dir}/: {r:?}; listed {:?}", seen.listed.lock().unwrap());
            untouched(&seen, dir);
            assert_eq!(r, Ok(()), "{dir}");
            assert!(seen.deleted(dir, "link") && seen.deleted("", dir), "{dir}: the link or the folder is still there");
        }
    });
}

/// The link itself chosen and deleted, as the grid shows it (a folder): the link goes, not what
/// is in the folder it leads to. So too where the server says it is a link (ProFTPD with
/// `ShowSymlinks on`) or where only LIST says it (pyftpdlib): the grid follows the link.
#[test]
fn ftl_delete_of_the_link_itself() {
    let (target, seen) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = Server::shared(target);
        for dir in OFF.into_iter().chain(["proftpd", "pyftpdlib"]) {
            let r = server.delete(&format!("{dir}/link/")).await;
            println!("delete of {dir}/link/: {r:?}; listed {:?}", seen.listed.lock().unwrap());
            untouched(&seen, &format!("{dir}/link/"));
            assert_eq!(r, Ok(()), "{dir}");
            assert!(seen.deleted(dir, "link"), "{dir}: the link is still there");
        }
    });
}

/// The fake server lists as ProFTPD did (16/12): `LIST /Foto [2024]` the folders that the name
/// as a pattern finds, `LIST /a*b` the other one, then the folder itself.
#[test]
fn ftl_list_reads_the_name_as_a_pattern_as_proftpd() {
    let (_, seen) = fake::start();
    let foto = seen.list_answer("/Foto [2024]").unwrap();
    assert!(foto.lines().all(|l| l.starts_with('d')), "{foto}");
    assert_eq!(foto.lines().count(), 3, "{foto}");
    assert!(foto.contains(" /Foto 0\r\n") && foto.contains(" /Foto 2\r\n") && foto.contains(" /Foto 4\r\n"), "{foto}");
    let star = seen.list_answer("/a*b").unwrap();
    assert!(star.contains(" /axxb\r\n\r\n/a*b:\r\n") && star.contains(" link\r\n") && star.contains(" star.jpg\r\n"), "{star}");
    assert!(star.lines().any(|l| l.starts_with("drwxr-xr-x") && l.ends_with(" link")), "{star}");
}

/// The same against a real ProFTPD 1.3.9, in a throwaway container on this computer (made-up user
/// and data: `notes/rapporti/giorno-2026-12-16/ftplink.md`), with `ShowSymlinks` on and off:
/// `del/`, `Foto [2024]/`, `a*b/` deleted for good, each with a file and `link` to its own
/// `keep-*/`; `lnk/link/` (to `keep-lnk/`) deleted itself; `tr/` (a file and `link` to
/// `keep-tr/`) put in EyeCanSee's trash, then the trash emptied. Every `keep.txt` must stay, and
/// so the folders that a name read as a pattern finds; Duplicates of `dup/` (`real/x.jpg` and
/// `link`, to `real/`) finds no copies; `mv/` (a file and `link` to `keep-mv/`) and `mvl/link/` (to
/// `keep-mvl/`) cut and pasted to this computer. The data is made again before each run.
/// `EYECANSEE_FTP_HOST=127.0.0.1 EYECANSEE_FTP_PORT=2121 EYECANSEE_FTP_USER=… EYECANSEE_FTP_PASSWORD=…
/// cargo test ftl_proftpd_live -- --ignored --nocapture`
#[test]
#[ignore = "needs the ProFTPD of the test container: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD"]
fn ftl_proftpd_live() {
    use crate::source::{Deletion, Store, TRASH_DIR};
    let server = super::proftpd_live::live_server();
    let op = Store::Ftp(server.clone());
    let mut lost = Vec::new();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        // Nothing deleted nor moved where the made-up data is not there.
        for kept in ["keep-del/", "keep-foto/", "keep-star/", "keep-tr/", "keep-lnk/", "keep-mv/", "keep-mvl/"] {
            assert!(server.names(kept).await.unwrap().contains("keep.txt"), "the server's data is not there: {kept}");
        }
        // `dup/real/x.jpg` and `dup/link`, a link to `dup/real/`: one file, no copies.
        let groups = crate::duplicates::find(&op, "dup/", true, &Default::default()).await.map(|g| g.into_iter().map(|g| g.files.into_iter().map(|f| f.path).collect::<Vec<_>>()).collect::<Vec<_>>());
        println!("Duplicates of dup/: {groups:?}");
        if !groups.as_ref().is_ok_and(|g| g.is_empty()) {
            lost.push(format!("Duplicates of dup/: {groups:?}"));
        }
        let deletions = [("del/", Deletion::Permanent), ("Foto [2024]/", Deletion::Permanent), ("a*b/", Deletion::Permanent), ("lnk/link/", Deletion::Permanent), ("tr/", Deletion::TrashFolder)];
        let trash = format!("{TRASH_DIR}/tr/");
        for (path, how) in deletions.into_iter().chain([(trash.as_str(), Deletion::Permanent)]) {
            let r = op.delete(path, how).await;
            println!("{path} ({how:?}): {r:?}; still there: {}", server.exists(path.trim_end_matches('/')).await);
            // The link of `tr/`, a relative one, leads nowhere in the trash: with `ShowSymlinks off` no
            // listing shows it, and its folder stays (FTPDEL).
            let stays = path == trash && r == Err(("error-trash-folder-stays", "tr".to_string()));
            if r.is_err() && !stays {
                lost.push(format!("{path}: {r:?}"));
            }
        }
        // Cut and Paste to this computer: `mv/` (a file and `link` to `keep-mv/`), `mvl/link/`
        // itself (to `keep-mvl/`). With `ShowSymlinks on` the link in `mv/` is told, left out of
        // the walk and named (#183): `mv/` stays with only the link in it.
        let to = std::env::temp_dir().join(format!("eyecansee-ftl-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&to);
        std::fs::create_dir_all(&to).unwrap();
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(to.to_str().unwrap())).unwrap());
        for path in ["mv/", "mvl/link/"] {
            let clip = crate::transfer::Clip { op: op.clone(), base: "ftp://test-ftl-live/".into(), paths: vec![path.into()], cut: true, text: String::new() };
            let p = crate::transfer::Progress::default();
            let (_, r) = crate::transfer::run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
            let left = if server.exists(path.trim_end_matches('/')).await { server.names(path).await.unwrap_or_default() } else { Default::default() };
            let named = p.links_skipped.lock().unwrap().clone();
            println!("{path} (Cut, Paste): {r:?}; left there: {left:?}; links left out and named: {named:?}");
            let only_the_named_link = path == "mv/" && left.len() == 1 && left.contains("link") && named == ["mv/link"];
            if r.is_err() || !(left.is_empty() || only_the_named_link) {
                lost.push(format!("{path} moved: {r:?}, left there {left:?}"));
            }
        }
        if !to.join("mv/m.txt").exists() {
            lost.push("mv/m.txt not arrived".into());
        }
        let _ = std::fs::remove_dir_all(&to);
        for kept in ["keep-del/", "keep-foto/", "keep-star/", "keep-tr/", "keep-lnk/", "keep-mv/", "keep-mvl/"] {
            let names = server.names(kept).await.unwrap_or_default();
            println!("{kept} {names:?}");
            if !names.contains("keep.txt") {
                lost.push(format!("{kept}keep.txt deleted, behind a link"));
            }
        }
        for (dir, name) in [("Foto 0/", "decoy0.txt"), ("Foto 2/", "decoy2.txt"), ("Foto 4/", "decoy4.txt"), ("axxb/", "decoyx.txt")] {
            if !server.names(dir).await.unwrap_or_default().contains(name) {
                lost.push(format!("{dir}{name} deleted"));
            }
        }
        for gone in ["del", "Foto [2024]", "a*b"] {
            if server.exists(gone).await {
                lost.push(format!("{gone}/ still there"));
            }
        }
        if server.names("lnk/").await.unwrap_or_default().contains("link") {
            lost.push("lnk/link still there".into());
        }
    });
    assert!(lost.is_empty(), "{lost:#?}");
}

/// A move to this computer (Cut, Paste) of `dir`, from the fake server: the result, and what
/// arrived (paths below the folder of the test).
fn moved(target: crate::ftp::Target, dir: &str) -> (Result<(), crate::source::Error>, Vec<String>) {
    use crate::source::Store;
    use crate::transfer::{Clip, Progress, run};
    let to = std::env::temp_dir().join(format!("eyecansee-ftl-move-{}-{}", std::process::id(), dir.replace(['/', ' ', '*', '[', ']'], "_")));
    let _ = std::fs::remove_dir_all(&to);
    std::fs::create_dir_all(&to).unwrap();
    let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(to.to_str().unwrap())).unwrap());
    let clip = Clip { op: Store::Ftp(Server::shared(target)), base: "ftp://test-ftl/".into(), paths: vec![dir.to_string()], cut: true, text: String::new() };
    let p = Progress::default();
    let (_, r) = tokio::runtime::Runtime::new().unwrap().block_on(run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p));
    let mut arrived = Vec::new();
    let mut todo = vec![to.clone()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            // Paths on this computer, written with `/` on every system.
            arrived.push(e.path().strip_prefix(&to).unwrap().components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"));
            if e.path().is_dir() {
                todo.push(e.path());
            }
        }
    }
    arrived.sort();
    let _ = std::fs::remove_dir_all(&to);
    (r, arrived)
}

/// A folder that holds a link the server shows as a folder, moved to this computer: before, what
/// the link leads to was copied (FTP could not tell the link), then only the link went from the
/// server. Its ".." tells it now (FCU, 19/12): it is left out and named, as where the server says
/// it is a link (#183), so it stays on the server with the folder that holds it; never the files
/// of the folder it leads to.
#[test]
fn ftl_move_of_a_folder_with_a_link_shown_as_a_folder() {
    // `a*b` cannot be a folder's name on Windows: that case only on Linux.
    for dir in OFF.into_iter().filter(|d| cfg!(unix) || !d.contains('*')) {
        let (target, seen) = fake::start();
        let (r, arrived) = moved(target, &format!("{dir}/"));
        println!("move of {dir}/: {r:?}; arrived {arrived:?}");
        untouched(&seen, dir);
        assert_eq!(r, Ok(()), "{dir}");
        assert!(!arrived.iter().any(|a| a.starts_with(&format!("{dir}/link"))), "{dir}: the link was gone down: {arrived:?}");
        assert!(!seen.deleted(dir, "link") && !seen.deleted("", dir), "{dir}: the link left out went, or its folder");
    }
}

/// The link itself moved to this computer, as the grid shows it (a folder): what it leads to is
/// copied, then only the link goes.
#[test]
fn ftl_move_of_the_link_itself() {
    for dir in OFF.into_iter().chain(["proftpd", "pyftpdlib"]) {
        let (target, seen) = fake::start();
        let (r, arrived) = moved(target, &format!("{dir}/link/"));
        println!("move of {dir}/link/: {r:?}; arrived {arrived:?}");
        untouched(&seen, &format!("{dir}/link/"));
        assert_eq!(r, Ok(()), "{dir}");
        assert_eq!(arrived, ["link", "link/precious.jpg"], "{dir}");
        assert!(seen.deleted(dir, "link"), "{dir}: the link is still there");
    }
}

/// Duplicates with the subfolders, on FTP: one file reached by two paths (`move/a.jpg` and
/// `move/keep/back/a.jpg`, `back` a link to `/move/`) is one file, not a copy: deleting the "copy"
/// deletes it. On this computer and on SFTP the real paths tell them apart (`duplicates::distinct`);
/// on FTP the links the listing tells are not gone down (this server has no MLST). The folders
/// are, on a server whose LIST shows every link (vsftpd): `move/sub/b.jpg` is a copy (FTPDUP).
#[test]
fn ftl_duplicates_one_file_through_a_link_is_no_copy() {
    let (target, seen) = fake::start();
    *seen.greeting.lock().unwrap() = Some("(vsFTPd 3.0.5)");
    let op = crate::source::Store::Ftp(Server::shared(target));
    let groups = tokio::runtime::Runtime::new().unwrap().block_on(crate::duplicates::find(&op, "move/", true, &Default::default())).unwrap();
    let paths: Vec<Vec<String>> = groups.iter().map(|g| g.files.iter().map(|f| f.path.clone()).collect()).collect();
    println!("groups: {paths:?}");
    let twice = paths.iter().any(|g| g.contains(&"move/a.jpg".to_string()) && g.contains(&"move/keep/back/a.jpg".to_string()));
    assert!(!twice, "move/a.jpg and move/keep/back/a.jpg, one file, given as copies: {paths:?}");
    assert_eq!(paths, [["move/a.jpg", "move/sub/b.jpg"]], "the copy in a folder not found");
}

/// FTPDUP (23/12): Duplicates with the subfolders on a server that shows a link to a folder as the
/// folder and tells nothing of it: no `unique`, no "." nor "..", a greeting not known. The same
/// file was given twice (`dup-untold/link/x.jpg`, `dup-untold/real/x.jpg`), and deleting the
/// "copy" deleted the only one. Such folders are left out, and named.
#[test]
fn ftpdup_folders_not_told_from_links_are_left_out() {
    let (target, _) = fake::start();
    let op = crate::source::Store::Ftp(Server::shared(target));
    let p = crate::duplicates::Progress::default();
    let groups = tokio::runtime::Runtime::new().unwrap().block_on(crate::duplicates::find(&op, "dup-untold/", true, &p)).unwrap();
    let paths: Vec<Vec<String>> = groups.iter().map(|g| g.files.iter().map(|f| f.path.clone()).collect()).collect();
    assert!(paths.is_empty(), "one file given as copies: {paths:?}");
    let left = p.left_out.lock().unwrap().clone();
    assert_eq!(left, ["dup-untold/link/", "dup-untold/real/"], "the folders left out not named");
}

/// FTPDUP (23/12): a link to a file beside it, which the listing shows as a link, is no copy of
/// it either: with the link kept and the file deleted, nothing was left.
#[test]
fn ftpdup_a_link_to_a_file_is_no_copy() {
    let (target, _) = fake::start();
    let op = crate::source::Store::Ftp(Server::shared(target));
    let groups = tokio::runtime::Runtime::new().unwrap().block_on(crate::duplicates::find(&op, "dup-file/", false, &Default::default())).unwrap();
    let paths: Vec<Vec<String>> = groups.iter().map(|g| g.files.iter().map(|f| f.path.clone()).collect()).collect();
    assert!(paths.is_empty(), "a file and a link to it given as copies: {paths:?}");
}

/// Duplicates with the subfolders, on FTP, where the server shows a link to a folder as the
/// folder (ProFTPD with `ShowSymlinks off`): `dup-off/link/x.jpg` and `dup-off/real/x.jpg` are one
/// file, not copies (MLST gives them the same `unique`, as ProFTPD does).
#[test]
fn ftl_duplicates_one_file_through_a_link_shown_as_a_folder() {
    let (target, _) = fake::start();
    let op = crate::source::Store::Ftp(Server::shared(target));
    let groups = tokio::runtime::Runtime::new().unwrap().block_on(crate::duplicates::find(&op, "dup-off/", true, &Default::default())).unwrap();
    let paths: Vec<Vec<String>> = groups.iter().map(|g| g.files.iter().map(|f| f.path.clone()).collect()).collect();
    println!("groups: {paths:?}");
    assert!(paths.is_empty(), "one file given as copies: {paths:?}");
}

/// A copy of a folder that holds a link the server shows as a folder: neither MLSD nor LIST says
/// it is a link, and `walk` went down it, the copy bringing the files of the folder it leads to; a
/// link to a folder above brought them again and again. Its ".." tells it (FCU, 19/12,
/// `tree.rs`): it is left out.
#[test]
fn ftl_walk_leaves_out_a_link_shown_as_a_folder() {
    let (target, _) = fake::start();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let server = Server::shared(target);
        for dir in OFF {
            let p = crate::transfer::Progress::default();
            let walked = server.walk(&format!("{dir}/"), &p).await.unwrap();
            let paths: Vec<&str> = walked.iter().map(|(path, _)| path.as_str()).collect();
            assert!(paths.iter().all(|path| !path.contains("link")), "{dir}: the link gone down: {paths:?}");
        }
    });
}
