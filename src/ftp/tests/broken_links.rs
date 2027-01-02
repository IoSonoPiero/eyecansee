//! Emptying the trash of a server where a link leads nowhere (FTPRB, 23/12), and deleting for good one
//! folder that holds such a link (FTPDEL): a link put in the
//! trash with its folder breaks there when it is a relative one, ProFTPD leaves it out of MLSD,
//! and the folder that holds it is "not empty" for RMD. Emptying stopped with "Not found", the
//! rest of the trash still there. Server: `fake.rs` (`fake/broken.rs`).

use super::super::Server;
use super::fake;
use crate::source::{Deletion, Store};

/// The items of the trash of `/rb/` or `/rb-off/` (`top`) that went; "" the trash itself.
fn went(seen: &fake::Seen, top: &str) -> Vec<&'static str> {
    let trash = format!("{top}/.EyeCanSee-trash");
    let items = [("", ""), ("", "tr"), ("/tr", "t.jpg"), ("/tr", "gone"), ("/tr", "live"), ("", "dead.jpg"), ("", "zz.jpg")];
    let there = |dir: &str, name: &str| if name.is_empty() { seen.deleted(top, ".EyeCanSee-trash") } else { seen.deleted(&format!("{trash}{dir}"), name) };
    items.into_iter().filter(|(dir, name)| there(dir, name)).map(|(_, name)| name).collect()
}

/// What must stay whatever is emptied: where the live link leads, and the folder beside the trash.
fn untouched(seen: &fake::Seen, top: &str) {
    for (dir, name) in [("keep", "k.jpg"), ("out", "o.jpg"), ("out", "gone")] {
        assert!(!seen.deleted(&format!("{top}/{dir}"), name) && !seen.deleted(top, dir), "{top}/{dir}/{name} deleted");
    }
}

/// The links that LIST shows and MLSD does not go (DELE of the link), and the whole trash with
/// them; where the live one leads stays.
#[test]
fn ftprb_emptying_the_trash_takes_the_broken_links() {
    let (target, seen) = fake::start();
    let op = Store::Ftp(Server::shared(target));
    let r = tokio::runtime::Runtime::new().unwrap().block_on(op.delete("rb/.EyeCanSee-trash/", Deletion::Permanent));
    println!("{r:?}; went {:?}; DELE: {:?}", went(&seen, "rb"), seen.deles.lock().unwrap());
    untouched(&seen, "rb");
    assert_eq!(r, Ok(()));
    assert_eq!(went(&seen, "rb"), ["", "tr", "t.jpg", "gone", "live", "dead.jpg", "zz.jpg"]);
}

/// With `ShowSymlinks off` no listing gives the name of the broken link: its folder stays, the
/// rest of the trash goes, and the end says which folder stayed and why, not "Not found".
#[test]
fn ftprb_a_broken_link_no_listing_shows_leaves_its_folder_only() {
    let (target, seen) = fake::start();
    let op = Store::Ftp(Server::shared(target));
    let r = tokio::runtime::Runtime::new().unwrap().block_on(op.delete("rb-off/.EyeCanSee-trash/", Deletion::Permanent));
    println!("{r:?}; went {:?}; DELE: {:?}", went(&seen, "rb-off"), seen.deles.lock().unwrap());
    untouched(&seen, "rb-off");
    assert_eq!(went(&seen, "rb-off"), ["t.jpg", "live", "zz.jpg"]);
    assert_eq!(r, Err(("error-trash-folder-stays", "tr".to_string())));
}

/// One folder deleted for good of `/rb/` or `/rb-off/` (`top`), out of its trash and in it: what each
/// deletion said, with the items of the folder that went, itself last. Nothing else of `top` goes.
fn one_folder(top: &str) -> Vec<(Result<(), crate::source::Error>, Vec<&'static str>)> {
    let (target, seen) = fake::start();
    let op = Store::Ftp(Server::shared(target));
    let rt = tokio::runtime::Runtime::new().unwrap();
    let mut said = Vec::new();
    for (up, folder, items) in [("", "out", ["o.jpg", "gone", "live"]), ("/.EyeCanSee-trash", "tr", ["t.jpg", "gone", "live"])] {
        let (up, before) = (format!("{top}{up}"), seen.deles.lock().unwrap().len());
        let r = rt.block_on(op.delete(&format!("{up}/{folder}/"), Deletion::Permanent));
        let deles = seen.deles.lock().unwrap()[before..].to_vec();
        println!("{up}/{folder}: {r:?}; DELE: {deles:?}");
        assert!(deles.iter().all(|d| d.starts_with(&format!("/{up}/{folder}/"))), "{deles:?}");
        let mut went: Vec<_> = items.into_iter().filter(|name| seen.deleted(&format!("{up}/{folder}"), name)).collect();
        went.extend(seen.deleted(&up, folder).then_some(folder));
        said.push((r, went));
    }
    assert!(!seen.deleted(&format!("{top}/keep"), "k.jpg") && !seen.deleted(top, "keep"), "where the live link leads was touched");
    assert!(!seen.deleted(&format!("{top}/.EyeCanSee-trash"), "zz.jpg"), "the rest of the trash was touched");
    said
}

/// FTPDEL: one folder deleted for good, out of a trash or an item of it, goes with the link that leads
/// nowhere, which LIST shows and MLSD does not. It stopped with "Not found", the folder still there.
#[test]
fn ftpdel_a_folder_goes_with_its_broken_link() {
    assert_eq!(one_folder("rb"), [(Ok(()), vec!["o.jpg", "gone", "out"]), (Ok(()), vec!["t.jpg", "gone", "live", "tr"])]);
}

/// FTPDEL: where no listing gives the name of that link the folder stays, and the error says so, not
/// "Not found".
#[test]
fn ftpdel_a_folder_stays_with_a_link_no_listing_shows() {
    let out = Err(("error-folder-stays", "out".to_string()));
    let tr = Err(("error-trash-folder-stays", "tr".to_string()));
    assert_eq!(one_folder("rb-off"), [(out, vec!["o.jpg"]), (tr, vec!["t.jpg", "live"])]);
}

/// FTPDEL: a folder that stays inside the one chosen is said with its path from that one.
#[test]
fn ftpdel_a_folder_that_stays_deeper_is_named() {
    let (target, seen) = fake::start();
    let op = Store::Ftp(Server::shared(target));
    let r = tokio::runtime::Runtime::new().unwrap().block_on(op.delete("rb-off/deep/", Deletion::Permanent));
    assert_eq!(r, Err(("error-folder-stays", "deep/sub".to_string())));
    assert!(seen.deleted("rb-off/deep", "d.jpg") && !seen.deleted("rb-off", "deep"));
}

/// FTPDETTO: a refusal that does not say that the folder holds something is not said so: permission denied, as where the
/// server says that. The rest goes all the same.
#[test]
fn ftpdetto_a_folder_refused_with_no_reason_is_not_said_to_hold_something() {
    let (target, seen) = fake::start();
    *seen.greeting.lock().unwrap() = Some(fake::NO_REASON);
    let (op, rt) = (Store::Ftp(Server::shared(target)), tokio::runtime::Runtime::new().unwrap());
    let said = |path: &str| Err(("error-permission", path.to_string()));
    assert_eq!(rt.block_on(op.delete("rb-off/out/", Deletion::Permanent)), said("rb-off/out/"));
    assert_eq!(rt.block_on(op.delete("rb-off/.EyeCanSee-trash/", Deletion::Permanent)), said("rb-off/.EyeCanSee-trash/tr/"));
    assert_eq!(went(&seen, "rb-off"), ["t.jpg", "live", "zz.jpg"]);
    assert!(seen.deleted("rb-off/out", "o.jpg") && !seen.deleted("rb-off", "out") && !seen.deleted("rb-off/keep", "k.jpg"));
}

/// FTPDEL: a folder that the server refuses to remove, and that is no longer there, is not said to stay,
/// whether it held a broken link or not.
#[test]
fn ftpdel_a_folder_gone_is_not_said_to_stay() {
    let (target, seen) = fake::start();
    let op = Store::Ftp(Server::shared(target));
    let rt = tokio::runtime::Runtime::new().unwrap();
    for folder in ["told-no", "told-no-link"] {
        assert_eq!(rt.block_on(op.delete(&format!("rb/{folder}/"), Deletion::Permanent)), Ok(()), "{folder}");
        assert!(seen.deleted("rb", folder), "{folder} is there");
    }
}

/// What the bar says of a folder that stays, and of the trash itself with nothing else in it.
#[test]
fn ftprb_what_stays_is_said() {
    let i18n = crate::i18n::I18n::new("it");
    assert_eq!(i18n.error("error-trash-folder-stays", "tr"), "tr è rimasta nel cestino: contiene qualcosa che il server non mostra, forse un collegamento rotto.");
    assert_eq!(i18n.error("error-trash-stays", ""), "Il cestino contiene ancora qualcosa che il server non mostra, forse un collegamento rotto.");
    assert_eq!(i18n.error("error-folder-stays", "deep/sub"), "deep/sub non è stata eliminata del tutto: è rimasta la cartella, con dentro qualcosa che il server non mostra, forse un collegamento rotto.");
    let i18n = crate::i18n::I18n::new("en");
    assert_eq!(i18n.error("error-folder-stays", "deep/sub"), "deep/sub was not completely deleted: the folder stayed, with something in it that the server does not show, perhaps a broken link.");
    assert_eq!(i18n.error("error-trash-folder-stays", "tr"), "tr stayed in the trash: it holds something the server does not show, perhaps a broken link.");
}

/// The same against a real ProFTPD in a throwaway container (made-up user and data), with
/// `ShowSymlinks` as `EYECANSEE_FTP_SYMLINKS` says (`on` or `off`). In the user's folder:
/// `mkdir -p keep .EyeCanSee-trash/tr; echo k > keep/k.txt; echo t > .EyeCanSee-trash/tr/t.txt;
/// echo z > .EyeCanSee-trash/zz.txt; ln -s ../keep .EyeCanSee-trash/tr/gone;
/// ln -s ../../keep .EyeCanSee-trash/tr/live`. Emptied: `on`, all of it goes; `off`, only `tr/`
/// stays, with `gone`. `keep/k.txt` stays. `EYECANSEE_FTP_HOST=127.0.0.1 EYECANSEE_FTP_PORT=…
/// EYECANSEE_FTP_USER=… EYECANSEE_FTP_PASSWORD=… EYECANSEE_FTP_SYMLINKS=on
/// cargo test ftprb_proftpd_live -- --ignored --nocapture`
#[test]
#[ignore = "needs the ProFTPD of a test container with the data made: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD, _SYMLINKS"]
fn ftprb_proftpd_live() {
    let on = std::env::var("EYECANSEE_FTP_SYMLINKS").expect("EYECANSEE_FTP_SYMLINKS not set") == "on";
    let server = super::proftpd_live::live_server();
    let op = Store::Ftp(server.clone());
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert!(server.names("keep/").await.unwrap().contains("k.txt"), "the server's data is not there");
        let r = op.delete(".EyeCanSee-trash/", Deletion::Permanent).await;
        let there = server.is_dir(".EyeCanSee-trash/tr/").await;
        println!("emptied: {r:?}; tr/ there {there}; zz.txt there {}", server.exists(".EyeCanSee-trash/zz.txt").await);
        assert!(server.names("keep/").await.unwrap().contains("k.txt"), "where the links lead was touched");
        assert!(!server.exists(".EyeCanSee-trash/zz.txt").await, "the rest of the trash stayed");
        assert_eq!((r, there), if on { (Ok(()), false) } else { (Err(("error-trash-folder-stays", "tr".to_string())), true) });
    });
}
