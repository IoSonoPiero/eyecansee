//! LISTLN: on a server with LIST only, a link whose own name holds " -> " was read as what comes before
//! its first one: `x.jpg -> y.jpg`, a link, as a second `x.jpg`, and what was asked of it was done to the
//! file beside it. Its name is told by the length of where it leads, the size servers give a link.
//! Server: `fake.rs`, `/sized/`; files and greeting made-up.

use super::super::{Conn, Server, after, error};
use super::names_told::{VSFTPD, precious_kept, server};
use crate::source::Error;

/// Each item is listed once, with its own name, and a deletion for good takes that item alone: the
/// link to a file, the link to a folder, then the folder holding the files they were taken for.
#[test]
fn arrow_told_by_its_size() {
    let (s, seen) = server(VSFTPD);
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let listing = s.list("sized/").await.unwrap();
        let files: Vec<&str> = listing.files.iter().map(|f| f.path.as_str()).collect();
        // The one of the link, whatever it was read as.
        let r = s.delete(files.last().unwrap()).await;
        println!("files {files:?}; folders {:?}; delete {r:?}; DELE {:?}", listing.dirs, seen.deles.lock().unwrap());
        assert!(!seen.deleted("sized", "x.jpg"), "the file beside the link was deleted in its place");
        assert_eq!(files, ["sized/x.jpg", "sized/x.jpg -> y.jpg"]);
        let mut folders = listing.dirs.clone();
        folders.sort();
        assert_eq!(folders, ["sized/a -> b/", "sized/a/"]);
        assert_eq!(r, Ok(()));
        assert_eq!(s.delete("sized/a -> b/").await, Ok(()));
        assert_eq!(*seen.deles.lock().unwrap(), ["/sized/x.jpg -> y.jpg", "/sized/a -> b"]);
        assert!(precious_kept(&seen) && !seen.deleted("sized/a", "in.jpg") && !seen.deleted("lf-real", "short.jpg"));
        assert_eq!(s.delete("sized/").await, Ok(()));
        assert!(seen.deleted("sized/a", "in.jpg") && seen.deleted("", "sized") && precious_kept(&seen));
    });
}

/// The answer to LIST of `dir`, as the server writes it.
async fn list_text(server: &Server, dir: &str) -> Result<String, Error> {
    with!(server, dir, transfer |c| server.listing(&mut c.s, "LIST", dir).await)
}

/// On a real server, the data made before (`EYECANSEE_FTP_HOST`, `_PORT`, `_USER`, `_PASSWORD`), made up:
/// `mkdir -p arrow/a arrow-abs keep-arrow; echo in > arrow/a/in.txt; echo x > arrow/x.jpg;
/// echo keep > keep-arrow/keep.txt; echo y > keep-arrow/y.jpg; echo z > keep-arrow/però.jpg;
/// ln -s ../keep-arrow 'arrow/a -> b'; ln -s ../keep-arrow/y.jpg 'arrow/x.jpg -> y.jpg';
/// ln -s ../keep-arrow/però.jpg 'arrow/u.jpg -> v.jpg'; ln -s "$PWD/keep-arrow" 'arrow-abs/c -> d'`.
/// The size LIST gives a link is the length in bytes of where it leads, and each name is read whole;
/// then the two links are deleted for good, and neither what is beside them nor what they lead to goes.
/// Where LIST shows a link as what it leads to (ProFTPD with `ShowSymlinks off`) its line has no " -> where".
#[test]
#[ignore = "needs a real FTP server in a test container with the data made: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD"]
fn arrow_live() {
    let server = super::proftpd_live::live_server();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let text = list_text(&server, "arrow/").await.unwrap();
        println!("LIST of arrow/:\n{text}");
        let items = server.read_list("arrow/", &text).await.unwrap();
        for (name, to) in [("a -> b", "../keep-arrow"), ("x.jpg -> y.jpg", "../keep-arrow/y.jpg"), ("u.jpg -> v.jpg", "../keep-arrow/però.jpg")] {
            let whole = format!(" {name} -> {to}");
            if let Some(line) = text.lines().find(|l| l.starts_with('l') && l.trim_end().ends_with(&whole)) {
                let size = line.split_whitespace().nth(4);
                assert_eq!(size, Some(to.len().to_string().as_str()), "the size of the link is not the length of where it leads: {line}");
            }
            let read: Vec<_> = items.iter().filter(|f| f.name == name).collect();
            assert!(matches!(&read[..], [f] if f.sure), "{name:?} not read once and for sure: {items:?}");
        }
        for name in ["a", "x.jpg"] {
            assert_eq!(items.iter().filter(|f| f.name == name).count(), 1, "{name}: {items:?}");
        }
        // Where the server shows another path than the one it measured (a folder it starts in taken off),
        // the name is not read for sure: never as another's for sure.
        let text = list_text(&server, "arrow-abs/").await.unwrap();
        let items = server.read_list("arrow-abs/", &text).await.unwrap();
        println!("LIST of arrow-abs/:\n{text}read as {items:?}");
        assert!(items.iter().all(|f| f.name == "c -> d" || !f.sure), "{items:?}");

        let listing = server.list("arrow/").await.unwrap();
        let files: Vec<&str> = listing.files.iter().map(|f| f.path.as_str()).collect();
        println!("files {files:?}; folders {:?}", listing.dirs);
        for path in ["arrow/x.jpg", "arrow/x.jpg -> y.jpg"] {
            assert_eq!(files.iter().filter(|f| **f == path).count(), 1, "{path}: {files:?}");
        }
        for path in ["arrow/x.jpg -> y.jpg", "arrow/a -> b/"] {
            let r = server.delete(path).await;
            println!("{path}: delete {r:?}");
            assert_eq!(r, Ok(()), "{path}");
        }
        let left = server.names("arrow/").await.unwrap();
        assert!(left.contains("a") && left.contains("x.jpg") && !left.contains("a -> b") && !left.contains("x.jpg -> y.jpg"), "{left:?}");
        assert!(server.names("arrow/a/").await.unwrap().contains("in.txt"), "the folder beside the link was emptied");
        let kept = server.names("keep-arrow/").await.unwrap();
        assert!(["keep.txt", "y.jpg", "però.jpg"].iter().all(|f| kept.contains(*f)), "where the links lead was touched: {kept:?}");
    });
}
