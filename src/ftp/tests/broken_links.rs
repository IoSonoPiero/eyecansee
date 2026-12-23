//! Emptying the trash of a server where a link leads nowhere (FTPRB, 23/12): a link put in the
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

/// Only emptying a trash looks for them: a folder out of a trash
/// deleted for good stops as before, its broken link not touched, and so does one item of the
/// trash deleted alone.
#[test]
fn ftprb_nothing_new_goes_outside_an_emptied_trash() {
    let (target, seen) = fake::start();
    let op = Store::Ftp(Server::shared(target));
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        for (path, dir) in [("rb/out/", "rb/out"), ("rb/.EyeCanSee-trash/tr/", "rb/.EyeCanSee-trash/tr")] {
            let r = op.delete(path, Deletion::Permanent).await;
            println!("{path}: {r:?}");
            assert_eq!(r.map_err(|e| e.0), Err(crate::source::NOT_FOUND), "{path}");
            assert!(!seen.deleted(dir, "gone"), "{path}: the broken link went");
        }
    });
    assert!(!seen.deleted("rb/keep", "k.jpg"), "where the live link leads was touched");
}

/// What the bar says of a folder that stays, and of the trash itself with nothing else in it.
#[test]
fn ftprb_what_stays_is_said() {
    let i18n = crate::i18n::I18n::new("it");
    assert_eq!(i18n.error("error-trash-folder-stays", "tr"), "tr è rimasta nel cestino: contiene qualcosa che il server non mostra, forse un collegamento rotto.");
    assert_eq!(i18n.error("error-trash-stays", ""), "Il cestino contiene ancora qualcosa che il server non mostra, forse un collegamento rotto.");
    let i18n = crate::i18n::I18n::new("en");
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
