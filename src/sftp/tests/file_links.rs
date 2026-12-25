//! A link to a file in a folder copied or moved from an SFTP server (24/12, SPL; on FTP
//! `ftp/tests/file_links.rs`): a listing gives the size of the link itself, a few bytes, so the
//! file arrived cut there without a word, and a move then deleted the link. Server: `fake.rs`,
//! `/lf/`.

use std::path::Path;

use super::fake;
use crate::source::Store;
use crate::transfer::{Clip, Progress, run};

/// `lf/` pasted into a new folder of this computer (`cut`: moved); the test checks that folder and
/// what the server saw.
fn pasted(what: &str, cut: bool, check: impl FnOnce(&Path, &fake::World, &Progress, Result<(), crate::source::Error>)) {
    let dir = std::env::temp_dir().join(format!("eyecansee-spl-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let clip = Clip { op: Store::Sftp(server), base: "sftp://test-spl/".into(), paths: vec!["lf/".into()], cut, text: String::new() };
        let p = Progress::default();
        let (gone, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
        println!("{what}: {r:?}, gone {gone:?}; not read {:?}", p.failed.lock().unwrap());
        check(&dir, &world, &p, r);
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// The files not read, by path.
fn not_read(p: &Progress) -> Vec<String> {
    p.failed.lock().unwrap().iter().map(|(path, _)| path.clone()).collect()
}

/// The link arrives as the whole file it leads to; the one that leads nowhere is named among the
/// files not read. Only the links are asked about, once each: a large folder costs what it did.
#[test]
fn spl_a_link_to_a_file_is_copied_whole() {
    pasted("copy", false, |dir, world, p, r| {
        assert_eq!(r, Ok(()));
        assert_eq!(std::fs::read(dir.join("lf/long.jpg")).unwrap(), fake::LONG, "cut to the size of its link");
        assert_eq!(std::fs::read(dir.join("lf/a.jpg")).unwrap(), b"not a jpeg");
        assert_eq!(not_read(p), ["lf/gone.jpg"]);
        let mut there: Vec<_> = std::fs::read_dir(dir.join("lf")).unwrap().map(|f| f.unwrap().file_name()).collect();
        there.sort();
        assert_eq!(there, ["a.jpg", "long.jpg", "out"], "nothing of gone.jpg");
        let mut asked = world.asked.lock().unwrap().clone();
        asked.retain(|a| a.starts_with("/lf/"));
        asked.sort();
        assert_eq!(asked, ["/lf/gone.jpg", "/lf/long.jpg", "/lf/out", "/lf/out/again"]);
    });
}

/// Moved: whole here, then the link goes from the server, never the file it leads to, nor what is
/// in the folder a link leads to; the link that leads nowhere stays.
#[test]
fn spl_a_move_takes_the_link_not_its_file() {
    pasted("move", true, |dir, world, p, r| {
        assert_eq!(r, Ok(()));
        assert_eq!(std::fs::read(dir.join("lf/long.jpg")).unwrap(), fake::LONG, "cut to the size of its link");
        assert_eq!(world.names("lf"), ["gone.jpg"], "on the server");
        assert_eq!(world.names("lf-real"), ["long.jpg"], "the file the link leads to");
        assert_eq!(world.names("loop"), ["a.jpg", "again"], "the folder the link leads to");
        assert_eq!(not_read(p), ["lf/gone.jpg"]);
    });
}

/// The grid shows the size of the file, not of the link.
#[test]
fn spl_the_listing_has_the_size_of_the_file() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, _world) = fake::start(&[]).await;
        let listed = server.list("lf/").await.unwrap();
        let long = listed.files.iter().find(|f| f.path == "lf/long.jpg").unwrap();
        assert_eq!(long.size, fake::LONG.len() as u64);
    });
}

/// The same on a real server, with a real link, in a new folder that is deleted: `lf/` copied, then
/// moved. Of 200000 bytes: a file larger than one read is `g24-sftp`'s test, not this one's.
/// `EYECANSEE_SFTP=sftp://user:password@host:port/folder/ cargo test spl_links_live -- --ignored --nocapture`
#[test]
#[ignore = "needs a real SFTP server where links can be made: EYECANSEE_SFTP"]
fn spl_links_live() {
    let dir = std::env::temp_dir().join(format!("eyecansee-spl-live-{}", std::process::id()));
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (op, home, _) = crate::kept::tests::server("EYECANSEE_SFTP").await;
        let Store::Sftp(server) = &op else { panic!("not SFTP") };
        let top = format!("{home}eyecansee-spl-{}/", std::process::id());
        let data: Vec<u8> = (0..200_000).map(|i| (i % 251) as u8).collect();
        for d in ["", "lf/", "lf-real/"] {
            op.create_dir(&format!("{top}{d}")).await.unwrap();
        }
        for (path, data) in [("lf-real/long.jpg", data.clone()), ("lf/a.jpg", b"made up".to_vec())] {
            op.write_chunks(&format!("{top}{path}"), data.len() as u64, crate::replace::whole(data)).await.unwrap();
        }
        // OpenSSH takes what the link holds first, then where it goes: the other way round makes
        // nothing here, as "../lf-real/long.jpg" is no place for a new item.
        let made = server.session().await.unwrap().raw.symlink("../lf-real/long.jpg", format!("/{top}lf/long.jpg")).await;
        println!("link made: {:?}; listed as {:?} bytes", made.as_ref().map(|s| s.status_code), op.list(&format!("{top}lf/")).await.unwrap().files.iter().map(|f| f.size).collect::<Vec<_>>());
        let mut seen = Vec::new();
        for cut in [false, true] {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
            let clip = Clip { op: op.clone(), base: "sftp://test-spl-live/".into(), paths: vec![format!("{top}lf/")], cut, text: String::new() };
            let p = Progress::default();
            let (_, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
            let whole = std::fs::read(dir.join("lf/long.jpg")).unwrap_or_default();
            let failed = p.failed.lock().unwrap().clone();
            println!("cut {cut}: {r:?}, {} bytes arrived of {}, not read {failed:?}, the link still there: {}", whole.len(), data.len(), op.exists(&format!("{top}lf/long.jpg")).await);
            seen.push((r, whole == data));
        }
        let real = op.size(&format!("{top}lf-real/long.jpg")).await;
        op.delete(&top, crate::source::Deletion::Permanent).await.unwrap();
        println!("the file it led to: {real:?}; {top:?} deleted: {}", !op.exists(top.trim_end_matches('/')).await);
        assert_eq!(real, Ok(data.len() as u64), "the file the link led to");
        assert_eq!(seen, [(Ok(()), true), (Ok(()), true)], "(result, arrived whole)");
    });
    let _ = std::fs::remove_dir_all(&dir);
}
