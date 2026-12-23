//! A name that starts with a space, on a server with LIST only (SPX and SPC, Piero, 19/12):
//! `suppaftp` drops that space, so ` x.jpg` was read as a second `x.jpg`, and the folder ` x` as the
//! link `x` beside it: what was asked of one was done to the other. And the servers that put
//! spaces of their own before the names. Server: `fake.rs` (`fake/spaces.rs`), made-up files.

use super::super::Server;
use super::fake::{self, UNO};
use super::names_told::{VSFTPD, precious_kept, server};
use crate::source::Store;

const PHOTO: &[u8] = b"not a jpeg";

/// The names of `dir` in the grid, folders with "/".
async fn grid(s: &Server, dir: &str) -> Result<Vec<String>, &'static str> {
    let l = s.list(dir).await.map_err(|e| e.0)?;
    let mut names: Vec<String> = l.dirs.iter().chain(l.files.iter().map(|f| &f.path)).map(|p| p[dir.len()..].to_string()).collect();
    names.sort();
    Ok(names)
}

fn run<T>(f: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Runtime::new().unwrap().block_on(f)
}

/// A folder of this computer, gone at the end of a test.
struct Folder(std::path::PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The copy, or with `cut` the move, of `paths` to the folder `to/` of a folder of this computer (not
/// to its top, the root of the store, where `opendal` drops the spaces in front of a path): `to/`,
/// the links left out, the files kept on the server, and the server.
fn pasted(paths: &[&str], cut: bool) -> (Folder, Vec<String>, usize, std::sync::Arc<fake::Seen>) {
    let dir = Folder(std::env::temp_dir().join(format!("eyecansee-spaces-{}-{}-{cut}", std::process::id(), paths.concat().replace('/', "-"))));
    let _ = std::fs::remove_dir_all(&dir.0);
    std::fs::create_dir_all(dir.0.join("to")).unwrap();
    let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.0.to_str().unwrap())).unwrap());
    let (s, seen) = server(VSFTPD);
    let clip = crate::transfer::Clip { op: Store::Ftp(s), base: "ftp://test-spaces/".into(), paths: paths.iter().map(|p| p.to_string()).collect(), cut, text: String::new() };
    let p = crate::transfer::Progress::default();
    let (_, r) = run(crate::transfer::run(&clip, &local, "test-local://", "to/", &Default::default(), &p));
    assert_eq!(r, Ok(()));
    let links = p.links_skipped.lock().unwrap().clone();
    (dir, links, p.kept.load(std::sync::atomic::Ordering::Relaxed), seen)
}

/// SPX: the two photos are two in the grid, each opened as itself.
#[test]
fn two_photos_two_names() {
    let (s, _) = server(VSFTPD);
    run(async {
        assert_eq!(grid(&s, "fsp/").await.unwrap(), [" x.jpg", "x.jpg"]);
        let listed = s.list("fsp/").await.unwrap();
        for f in &listed.files {
            let data = s.read(&f.path).await.unwrap();
            assert_eq!((data.as_slice(), f.size), if f.path == "fsp/ x.jpg" { (UNO, UNO.len() as u64) } else { (PHOTO, PHOTO.len() as u64) }, "{}", f.path);
        }
    });
}

/// SPX: Delete for good, the trash and Rename of the one with the space, as the grid names it.
#[test]
fn what_is_asked_of_one_is_not_done_to_the_other() {
    let chosen = |s: std::sync::Arc<Server>| async move {
        let files = s.list("fsp/").await.unwrap().files;
        files.iter().find(|f| f.size == UNO.len() as u64).unwrap().path.clone()
    };
    run(async {
        let (s, seen) = server(VSFTPD);
        s.delete(&chosen(s.clone()).await).await.unwrap();
        assert!(seen.deleted("fsp", " x.jpg") && !seen.deleted("fsp", "x.jpg"), "deleted: {:?}", seen.deles.lock().unwrap());

        let (s, seen) = server(VSFTPD);
        let op = Store::Ftp(s.clone());
        let path = chosen(s).await;
        assert_eq!(op.rename(&path, "y.jpg").await, Ok("fsp/y.jpg".to_string()));
        assert_eq!(op.read("fsp/y.jpg").await.unwrap(), UNO, "the other one renamed");
        assert_eq!(seen.names("fsp"), ["x.jpg", "y.jpg"]);

        // A name taken by the one with the space is taken.
        let (s, seen) = server(VSFTPD);
        assert!(s.exists("fsp/ x.jpg").await);
        assert_eq!(Store::Ftp(s).rename("fsp/x.jpg", " x.jpg").await.map_err(|e| e.0), Err("error-exists"));
        assert_eq!(seen.names("fsp").len(), 2);

        let (s, seen) = server(VSFTPD);
        Store::Ftp(s).delete("fsp-trash/ x.jpg", crate::source::Deletion::TrashFolder).await.unwrap();
        assert_eq!((seen.names("fsp-trash"), seen.names("fsp-trash/.EyeCanSee-trash")), (vec!["x.jpg".into(), ".EyeCanSee-trash".into()], vec![" x.jpg".to_string()]));
    });
}

/// SPX: a copy of the folder and of the photo alone brings each one with its own name and
/// contents; the move of the photo alone takes that one from the server.
#[test]
fn two_photos_copied_and_moved() {
    let read = |dir: &Folder, p: &str| std::fs::read(dir.0.join("to").join(p)).unwrap_or_default();
    let (dir, ..) = pasted(&["fsp/"], false);
    assert_eq!((read(&dir, "fsp/x.jpg"), read(&dir, "fsp/ x.jpg")), (PHOTO.to_vec(), UNO.to_vec()));
    let (dir, _, _, seen) = pasted(&["fsp/ x.jpg"], true);
    assert_eq!(read(&dir, " x.jpg"), UNO);
    assert!(seen.deleted("fsp", " x.jpg") && !seen.deleted("fsp", "x.jpg"));
}

/// SPC: the folder ` x` beside the link `x`: a copy brings the files of ` x`, not those where the
/// link leads, which is left out and named; a move too, and it leaves ` x` on the server (`limits.md`).
#[test]
fn folder_beside_a_link_copied_and_moved() {
    for cut in [false, true] {
        let (dir, links, kept, seen) = pasted(&["sp/"], cut);
        let there = |p: &str| dir.0.join("to/sp").join(p).exists();
        assert_eq!((there(" x/in.jpg"), there("x"), links, kept), (true, false, vec!["sp/x".to_string()], usize::from(cut)), "cut: {cut}");
        assert!(precious_kept(&seen) && !seen.deleted("sp/ x", "in.jpg") && seen.deles.lock().unwrap().is_empty(), "cut: {cut}");
    }
}

/// Find duplicates, which reads the names of LIST too: both photos are told.
#[test]
fn files_told_one_by_one() {
    let (s, _) = server(VSFTPD);
    let mut names: Vec<String> = run(s.files_told("fsp/")).unwrap().into_keys().collect();
    names.sort();
    assert_eq!(names, [" x.jpg", "x.jpg"]);
}

/// A name with a space in front and none beside it without: the lines alone do not say whose the
/// space is, the server does (one SIZE).
#[test]
fn alone_the_server_is_asked() {
    let (s, seen) = server(VSFTPD);
    run(async {
        assert_eq!(grid(&s, "fsp-alone/").await.unwrap(), [" x.jpg"]);
        assert_eq!(*seen.asked.lock().unwrap(), ["SIZE /fsp-alone/ x.jpg"]);
        assert_eq!(s.read("fsp-alone/ x.jpg").await.unwrap(), UNO);
        // The other folders ask nothing.
        let before = seen.asked.lock().unwrap().len();
        s.names("fsp/").await.unwrap();
        assert_eq!(seen.asked.lock().unwrap().len(), before);
    });
}

/// A server that puts spaces of its own before the names: they are no part of them, after a time
/// and after a year; a name with a space of its own beside them keeps it.
#[test]
fn spaces_of_the_server_are_not_of_the_name() {
    let (s, _) = server("test server");
    run(async {
        assert_eq!(grid(&s, "pad/").await.unwrap(), ["sub/", "x.jpg"]);
        assert_eq!(grid(&s, "pad-years/").await.unwrap(), ["x.jpg", "y.jpg"]);
        assert_eq!(grid(&s, "pad-two/").await.unwrap(), [" x.jpg", "x.jpg"]);
        assert_eq!(s.read("pad-two/ x.jpg").await.unwrap(), UNO);
    });
}

/// Where nothing tells the names (no SIZE, two photos that differ in the spaces alone, both with
/// one), the folder is not listed: one could be taken for the other.
#[test]
fn names_that_cannot_be_told_stop() {
    let (target, seen) = fake::start();
    let s = Server::shared(target);
    run(async {
        assert_eq!(grid(&s, "nosize/two/").await, Err("error-bad-name"));
        assert!(seen.deles.lock().unwrap().is_empty());
    });
}

/// The lines of the FTP server of Windows (IIS): ten spaces after `<DIR>`, one after a size; what is
/// more is the name's. Nothing there is `sure`, as before.
#[test]
fn windows_lines() {
    let dos = "10-30-26  09:10AM       <DIR>          x\r\n10-30-26  09:10AM       <DIR>           x\r\n10-30-26  09:10AM                 1234 x.jpg\r\n10-30-26  09:10AM                 1234  x.jpg\r\n";
    let items = super::super::listing::items(dos, false);
    assert_eq!(items.iter().map(|f| (f.name.as_str(), f.dir, f.sure)).collect::<Vec<_>>(), [("x", true, false), (" x", true, false), ("x.jpg", false, false), (" x.jpg", false, false)]);
}

/// A folder that MLSD and LIST both list: MLSD has the names whole, LIST tells the links. The link
/// ` x`, a folder for MLSD, is one, also where it is alone, and the folder `x` beside it is not.
#[test]
fn a_link_with_a_space_told_beside_mlsd() {
    use super::super::listing::{items, mark_links};
    let link = "lrwxrwxrwx    1 me       users           7 Oct 30 09:10  x -> /target\r\n";
    let folder = "drwxr-xr-x    2 me       users        4096 Oct 30 09:10 x\r\n";
    for (mlsd, list, links) in [("type=dir;  x\r\n", link.to_string(), vec![true]), ("type=dir;  x\r\ntype=dir; x\r\n", format!("{link}{folder}"), vec![true, false])] {
        let mut found = items(mlsd, true);
        mark_links(&mut found, &list, true);
        assert_eq!(found.iter().map(|f| f.link).collect::<Vec<_>>(), links, "{mlsd:?}");
        assert!(found.iter().all(|f| !f.sure), "{mlsd:?}");
    }
}
