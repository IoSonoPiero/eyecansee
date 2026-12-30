//! A link to a file in a folder copied or moved from a server that gives, for it, the size of the
//! link itself (FTPLF, 23/12; seen on ProFTPD 1.3.8 with `ShowSymlinks off`): the copy asked for
//! that many bytes, so a shorter file "stopped before its end" and a longer one was cut there
//! without a word, its link then deleted by a move. Server: `fake.rs`, `/lf/` and `/nosize/lk/`.

use super::super::Server;
use super::fake;
use crate::source::Store;
use crate::transfer::{Clip, Progress, run};

/// The files where the links of `/lf/` lead, as `fake.rs` has them.
const LONG: &[u8] = b"the first photo, longer than the path of a link";
const SHORT: &[u8] = b"not a jpeg";

/// `path` pasted into a new folder of this computer (`cut`: moved), on a server that tells its
/// folders from links; the test checks that folder and what the server saw.
fn pasted(what: &str, path: &str, cut: bool, check: impl FnOnce(&std::path::Path, &fake::Seen, &Progress, Result<(), crate::source::Error>)) {
    let dir = std::env::temp_dir().join(format!("eyecansee-ftplf-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let (target, seen) = fake::start();
    seen.tells.store(true, std::sync::atomic::Ordering::SeqCst);
    let clip = Clip { op: Store::Ftp(Server::shared(target)), base: "ftp://test-ftplf/".into(), paths: vec![path.into()], cut, text: String::new() };
    let p = Progress::default();
    let (gone, r) = tokio::runtime::Runtime::new().unwrap().block_on(run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p));
    println!("{path}: {r:?}, gone {gone:?}; not read {:?}; DELE {:?}", p.failed.lock().unwrap(), seen.deles.lock().unwrap());
    check(&dir, &seen, &p, r);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Each link arrives as the whole file it leads to, longer or shorter than the link, the hidden
/// one too, which LIST leaves out.
#[test]
fn ftplf_a_link_to_a_file_is_copied_whole() {
    pasted("copy", "lf/", false, |dir, seen, p, r| {
        assert_eq!(r, Ok(()));
        for (name, whole) in [("a.jpg", SHORT), ("long.jpg", LONG), ("short.jpg", SHORT), (".dot.jpg", LONG)] {
            assert_eq!(std::fs::read(dir.join("lf").join(name)).ok().as_deref(), Some(whole), "{name}");
        }
        assert!(p.failed.lock().unwrap().is_empty() && seen.deles.lock().unwrap().is_empty());
    });
}

/// Moved: whole, then only the links go from the server, never the files they lead to.
#[test]
fn ftplf_a_move_takes_the_link_not_its_file() {
    pasted("move", "lf/", true, |dir, seen, _, r| {
        assert!(!seen.deleted("lf-real", "long.jpg") && !seen.deleted("lf-real", "short.jpg"), "a file a link leads to was deleted");
        assert!(seen.deles.lock().unwrap().iter().all(|d| d.starts_with("/lf/")), "{:?}", seen.deles.lock().unwrap());
        assert_eq!(r, Ok(()));
        for (name, whole) in [("long.jpg", LONG), ("short.jpg", SHORT), (".dot.jpg", LONG)] {
            assert_eq!(std::fs::read(dir.join("lf").join(name)).ok().as_deref(), Some(whole), "{name}");
            assert!(seen.deleted("lf", name), "{name} still on the server");
        }
    });
}

/// A link whose file has no size to be known (a server without SIZE): not copied, named among the
/// files not read, and a move leaves it where it was. It arrived cut to the length of the link,
/// and the move deleted the link.
#[test]
fn ftplf_a_link_of_unknown_size_stays() {
    pasted("nosize", "nosize/lk/", true, |dir, seen, p, r| {
        assert!(!seen.deleted("nosize/lk", "l.jpg") && !seen.deleted("lf-real", "long.jpg"), "deleted, not copied whole");
        assert_eq!(r, Ok(()));
        let there: Vec<_> = std::fs::read_dir(dir.join("lk")).unwrap().map(|f| f.unwrap().file_name()).collect();
        assert!(there.is_empty(), "a piece of the file arrived: {there:?}");
        let failed: Vec<String> = p.failed.lock().unwrap().iter().map(|(path, _)| path.clone()).collect();
        assert_eq!(failed, ["nosize/lk/l.jpg"]);
    });
}

/// The grid shows the size of the file, not of the link.
#[test]
fn ftplf_the_listing_has_the_size_of_the_file() {
    let (target, _seen) = fake::start();
    let listed = tokio::runtime::Runtime::new().unwrap().block_on(Server::shared(target).list("lf/")).unwrap();
    let mut sizes: Vec<(String, u64)> = listed.files.iter().map(|f| (f.path.clone(), f.size)).collect();
    sizes.sort();
    assert_eq!(sizes.iter().filter(|(p, _)| !p.contains("/.")).cloned().collect::<Vec<_>>(), [("lf/a.jpg".to_string(), 10), ("lf/long.jpg".to_string(), LONG.len() as u64), ("lf/short.jpg".to_string(), 10)]);
}

/// The same against a real ProFTPD in a throwaway container (made-up user and data), `ShowSymlinks`
/// on or off. In the user's folder: `mkdir lf lf-real; echo hello > lf-real/short.txt;
/// head -c 300000 /dev/zero > lf-real/long.bin; ln -s ../lf-real/short.txt lf/short.txt;
/// ln -s ../lf-real/long.bin lf/long.bin; ln -s ../lf-real/long.bin lf/.dot.bin`. `lf/` copied,
/// then cut and pasted to this computer: every link arrives whole, both times; then `lf-real/` has
/// both its files. `EYECANSEE_FTP_HOST=127.0.0.1 EYECANSEE_FTP_PORT=… EYECANSEE_FTP_USER=…
/// EYECANSEE_FTP_PASSWORD=… cargo test ftplf_proftpd_live -- --ignored --nocapture`
#[test]
#[ignore = "needs the ProFTPD of a test container with the data made: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD"]
fn ftplf_proftpd_live() {
    let server = super::proftpd_live::live_server();
    let dir = std::env::temp_dir().join(format!("eyecansee-ftplf-live-{}", std::process::id()));
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let real = server.names("lf-real/").await.unwrap();
        assert!(real.contains("short.txt") && real.contains("long.bin"), "the server's data is not there: {real:?}");
        for cut in [false, true] {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
            let clip = Clip { op: Store::Ftp(server.clone()), base: "ftp://test-ftplf-live/".into(), paths: vec!["lf/".into()], cut, text: String::new() };
            let p = Progress::default();
            let (gone, r) = run(&clip, &local, "test-local://", "", &std::collections::HashMap::new(), &p).await;
            let size = |name: &str| std::fs::metadata(dir.join("lf").join(name)).map(|m| m.len()).ok();
            let sizes = ["short.txt", "long.bin", ".dot.bin"].map(size);
            println!("cut {cut}: {r:?}, gone {gone:?}; not read {:?}; sizes {sizes:?}", p.failed.lock().unwrap());
            assert_eq!((r, sizes), (Ok(()), [Some(6), Some(300_000), Some(300_000)]), "cut {cut}");
        }
        let real = server.names("lf-real/").await.unwrap();
        assert!(real.contains("short.txt") && real.contains("long.bin"), "a file a link leads to went: {real:?}");
    });
    let _ = std::fs::remove_dir_all(&dir);
}
