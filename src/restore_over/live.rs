//! Replace of a Restore on real places (D320), each in a new folder deleted at the end even when a
//! step fails; all the files are made up. A server is only a test account.

use crate::replace::write_whole;
use crate::sidecar_follow::{Folders, restore};
use crate::source::{Conflict, Deletion, Store, TRASH_DIR};

async fn write(op: &Store, files: &[(String, &str)]) {
    for (path, text) in files {
        write_whole(op, path, text.as_bytes().to_vec()).await.unwrap();
    }
}

/// The names in the folder `dir`, hidden ones too, without the trash.
async fn names(op: &Store, dir: &str) -> Vec<String> {
    let mut names: Vec<String> = op.names(dir).await.unwrap().into_iter().filter(|n| n != TRASH_DIR).collect();
    names.sort();
    names
}

async fn text(op: &Store, path: &str) -> String {
    String::from_utf8(op.read(path).await.unwrap().to_vec()).unwrap()
}

/// In the new folder `dir`: a file and a RAW photo with its sidecar replaced; the same with an item
/// of the trash gone meanwhile, the first of two or the second, and everything as it was; an empty
/// folder in the way, which steps aside too (not on a phone, `Item::new`).
async fn steps(op: &Store, dir: &str) {
    let trash = format!("{dir}{TRASH_DIR}/");
    op.create_dir(dir).await.unwrap();
    op.create_dir(&trash).await.unwrap();
    let (at, bin) = (|n: &str| format!("{dir}{n}"), |n: &str| format!("{trash}{n}"));
    write(op, &[(at("a.jpg"), "there"), (at("r.CR2"), "raw there"), (at("r.CR2.xmp"), "xmp there"), (bin("r.CR2"), "raw")]).await;
    let before = ["a.jpg", "r.CR2", "r.CR2.xmp"];

    let r = restore(op, &bin("a.jpg"), Conflict::Replace, &mut Folders::new()).await;
    println!("the item gone: {r:?}");
    assert!(r.is_err());
    assert_eq!((names(op, dir).await, text(op, &at("a.jpg")).await), (before.map(String::from).to_vec(), "there".into()));

    // The trash read before its sidecar went.
    let mut run: Folders = [(trash.clone(), ["r.CR2", "r.CR2.xmp"].map(String::from).into())].into();
    let r = restore(op, &bin("r.CR2"), Conflict::Replace, &mut run).await;
    println!("the sidecar gone: {r:?}");
    assert!(r.is_err());
    assert_eq!(names(op, dir).await, before);
    assert_eq!((text(op, &at("r.CR2")).await, text(op, &at("r.CR2.xmp")).await), ("raw there".into(), "xmp there".into()));
    assert_eq!((names(op, &trash).await, text(op, &bin("r.CR2")).await), (vec!["r.CR2".to_string()], "raw".into()));

    write(op, &[(bin("a.jpg"), "a longer one"), (bin("r.CR2.xmp"), "xmp")]).await;
    for n in ["a.jpg", "r.CR2"] {
        let r = restore(op, &bin(n), Conflict::Replace, &mut Folders::new()).await;
        println!("{n} replaced: {r:?}");
        assert_eq!(r, Ok(at(n)));
    }
    assert_eq!(names(op, dir).await, before, "nothing left aside");
    assert_eq!([text(op, &at("a.jpg")).await, text(op, &at("r.CR2")).await, text(op, &at("r.CR2.xmp")).await], ["a longer one", "raw", "xmp"]);

    if matches!(op, Store::Mtp(_)) {
        return;
    }
    op.create_dir(&at("e.jpg/")).await.unwrap();
    in_the_way(op, dir, "e.jpg").await;
    assert_eq!(names(op, dir).await, ["a.jpg", "e.jpg", "r.CR2", "r.CR2.xmp"]);
}

/// The folder, or the link to one, `name` of `dir`: still there when the item of the trash is gone,
/// replaced when it is not.
async fn in_the_way(op: &Store, dir: &str, name: &str) {
    let (there, item) = (format!("{dir}{name}"), format!("{dir}{TRASH_DIR}/{name}"));
    let r = restore(op, &item, Conflict::Replace, &mut Folders::new()).await;
    println!("{name}, a folder, the item gone: {r:?}");
    assert!(r.is_err() && op.is_dir(&format!("{there}/")).await);
    let _ = op.create_dir(&format!("{dir}{TRASH_DIR}/")).await;
    write(op, &[(item.clone(), "back")]).await;
    let r = restore(op, &item, Conflict::Replace, &mut Folders::new()).await;
    println!("{name}, a folder, replaced: {r:?}");
    assert_eq!((r, text(op, &there).await), (Ok(there), "back".into()));
}

/// `steps` in a new folder of `top`; then, with `EYECANSEE_LINK=<a folder of top>`, made for this,
/// with "to/in.jpg" and the link "l.jpg" to "to": the link in the way, what it leads to untouched.
async fn live(op: Store, top: String) {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let own = format!("eyecansee-restore-over-{secs}");
    let dir = format!("{top}{own}/");
    let run = (op.clone(), dir.clone());
    let done = tokio::spawn(async move { steps(&run.0, &run.1).await }).await;
    let cleaned = op.delete(&dir, Deletion::Permanent).await;
    println!("the test folder deleted: {cleaned:?}");
    done.unwrap();
    assert!(cleaned.is_ok() && !op.names(&top).await.unwrap().contains(&own));
    let Ok(folder) = std::env::var("EYECANSEE_LINK") else { return };
    let dir = format!("{top}{folder}/");
    if op.gvfs(&dir) {
        // gvfs shows a link as the folder it leads to: with something in it, not replaced.
        let item = format!("{dir}{TRASH_DIR}/l.jpg");
        op.create_dir(&format!("{dir}{TRASH_DIR}/")).await.unwrap();
        write(&op, &[(item.clone(), "back")]).await;
        let r = restore(&op, &item, Conflict::Replace, &mut Folders::new()).await;
        println!("l.jpg, a link: {r:?}");
        assert!(r.is_err() && op.exists(&item).await && op.is_dir(&format!("{dir}l.jpg/")).await);
    } else {
        in_the_way(&op, &dir, "l.jpg").await;
    }
    assert_eq!((names(&op, &dir).await, names(&op, &format!("{dir}to/")).await), (vec!["l.jpg".to_string(), "to".into()], vec!["in.jpg".to_string()]));
}

fn on_server(var: &str) {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (op, top, _) = crate::kept::tests::server(var).await;
        live(op, top).await;
    });
}

#[test]
#[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
fn restore_over_sftp_live() {
    on_server("EYECANSEE_SFTP");
}

#[test]
#[ignore = "needs a real FTP server: EYECANSEE_FTP"]
fn restore_over_ftp_live() {
    on_server("EYECANSEE_FTP");
}

/// EyeCanSee closed. In the first storage of the phone.
#[test]
#[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
fn restore_over_mtp_live() {
    let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let op = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
        let first = op.list("").await.unwrap().dirs[0].clone();
        live(op, first).await;
    });
}

/// `EYECANSEE_GVFS_DIR=<a folder under /run/user/<uid>/gvfs/…>`: a phone opened by the file manager
/// or a server mounted by it.
#[test]
#[ignore = "needs a folder of a gvfs mount: EYECANSEE_GVFS_DIR"]
fn restore_over_gvfs_live() {
    let folder = std::env::var("EYECANSEE_GVFS_DIR").expect("EYECANSEE_GVFS_DIR");
    let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root("/")).unwrap());
    let top = format!("{}/", folder.trim_matches('/'));
    assert!(op.gvfs(&top), "{folder} is not under gvfs");
    tokio::runtime::Runtime::new().unwrap().block_on(live(op, top));
}
