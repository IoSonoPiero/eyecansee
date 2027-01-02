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
pub(super) struct Folder(pub(super) std::path::PathBuf);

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
/// link leads, which is left out and named; a move too, and it leaves ` x` on the server.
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

/// The connection lost as the server is asked (FTPCOL): said, not taken for its no, which gave the photo
/// another name.
#[test]
fn alone_and_the_server_gone() {
    let (s, seen) = server(VSFTPD);
    *seen.stops.lock().unwrap() = Some(("SIZE", fake::Stop::Gone));
    assert_eq!(run(grid(&s, "fsp-alone/")), Err("error-detail"));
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

/// SPX and SPC against a real vsftpd (24/12; 3.0.3 of Debian 12, its hidden names as installed), in
/// a throwaway container on this computer, made-up data. Each case has its own folder of the
/// server's top, so the server's files before and after tell what was touched. In most of them a
/// pair: `x.jpg` (`PLAIN`) and ` x.jpg` (`SPACED`), or the folders `sub/` and ` sub/`, each with
/// one of those as `x.jpg`; in `spc-*/` a link `x` to `../tgt` (with `precious.jpg`) and the folder
/// ` x` (with `in.jpg`, `SPACED`); in `dot*/` names that start with a dot, which vsftpd leaves out
/// of its lists: what happens to them is printed, not asked. Each operation is the one the app runs
/// for it. `EYECANSEE_FTP_HOST=127.0.0.1 EYECANSEE_FTP_PORT=… EYECANSEE_FTP_USER=…
/// EYECANSEE_FTP_PASSWORD=… cargo test spaces_vsftpd_live -- --ignored --nocapture`
mod vsftpd_live {
    use crate::ftp::Server;
    use crate::source::{Conflict, Deletion, Store, TRASH_DIR};
    use crate::transfer::{Clip, Progress};

    const PLAIN: &[u8] = b"plain x, made up\n";
    const SPACED: &[u8] = b"x with a space in front, made up\n";

    struct Live {
        server: std::sync::Arc<Server>,
        op: Store,
        here: super::Folder,
        wrong: Vec<String>,
    }

    impl Live {
        fn check(&mut self, ok: bool, what: &str) {
            if !ok {
                println!("WRONG: {what}");
                self.wrong.push(what.to_string());
            }
        }

        /// The names of `dir` on the server, sorted.
        async fn names(&self, dir: &str) -> Vec<String> {
            let mut names: Vec<String> = self.server.names(dir).await.map(|n| n.into_iter().collect()).unwrap_or_default();
            names.sort();
            names
        }

        async fn holds(&mut self, dir: &str, names: &[&str]) {
            let found = self.names(dir).await;
            self.check(found == names, &format!("{dir} holds {found:?}, not {names:?}"));
        }

        async fn reads(&mut self, path: &str, data: &[u8]) {
            let found = self.op.read(path).await;
            self.check(found.as_deref() == Ok(data), &format!("{path:?} opened as {:?}", found.map(|d| String::from_utf8_lossy(&d).into_owned())));
        }

        fn arrived(&mut self, path: &str, data: &[u8]) {
            let found = std::fs::read(self.here.0.join(path));
            self.check(found.as_deref().ok() == Some(data), &format!("on this computer {path:?} is {:?}", found.map(|d| String::from_utf8_lossy(&d).into_owned())));
        }

        /// Copy, or with `cut` Cut, of `paths` and Paste into the folder `to` of this computer.
        async fn paste(&self, paths: &[&str], to: &str, cut: bool) {
            std::fs::create_dir_all(self.here.0.join(to)).unwrap();
            let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(self.here.0.to_str().unwrap())).unwrap());
            let clip = Clip { op: self.op.clone(), base: "ftp://test-spaces-live/".into(), paths: paths.iter().map(|p| p.to_string()).collect(), cut, text: String::new() };
            let p = Progress::default();
            let (_, r) = crate::transfer::run(&clip, &local, "test-local://", to, &Default::default(), &p).await;
            println!(
                "{} {paths:?}: {r:?}; links left out {:?}; kept {}; left {:?}; failed {:?}",
                if cut { "move" } else { "copy" },
                p.links_skipped.lock().unwrap(),
                p.kept.load(std::sync::atomic::Ordering::Relaxed),
                p.left.lock().unwrap(),
                p.failed.lock().unwrap(),
            );
        }

        async fn delete(&self, path: &str, how: Deletion) -> Result<(), &'static str> {
            let r = crate::sidecar_follow::delete(&self.op, path, how, &mut Default::default()).await;
            println!("delete {path:?} ({how:?}): {r:?}");
            r.map_err(|e| e.0)
        }

        /// `path`, a folder with the file `inside` (its name and contents) deleted for ever: gone if
        /// the answer says so, whole if it refuses. Never said gone and still there, nor half gone.
        async fn deleted_or_whole(&mut self, path: &str, inside: &str, data: &[u8]) {
            let r = self.delete(path, Deletion::Permanent).await;
            let whole = path.trim_end_matches('/');
            let (dir, name) = whole.rsplit_once('/').map_or(("", whole), |(d, n)| (d, n));
            let dir = if dir.is_empty() { String::new() } else { format!("{dir}/") };
            let there = match name.starts_with('.') {
                // vsftpd leaves such a name out of its lists: the folder itself is asked for (R09.2).
                true => match self.server.check_dir(path).await {
                    Err(e) if e.0 == crate::source::NOT_FOUND => Ok(false),
                    r => r.map(|()| true),
                },
                false => self.server.names(&dir).await.map(|n| n.contains(name)),
            };
            self.check(there == Ok(r.is_err()), &format!("{path:?} deleted: {r:?}; there after it: {there:?}"));
            if r.is_err() {
                self.reads(&format!("{path}{inside}"), data).await;
            }
        }

        async fn restore(&self, path: &str, conflict: Conflict) -> Result<String, &'static str> {
            let r = crate::sidecar_follow::restore(&self.op, path, conflict, &mut Default::default()).await;
            println!("restore {path:?} ({conflict:?}): {r:?}");
            r.map_err(|e| e.0)
        }

        async fn rename(&self, path: &str, to: &str) -> Result<String, &'static str> {
            let r = crate::sidecar_follow::rename(&self.op, path, to).await;
            println!("rename {path:?} to {to:?}: {r:?}");
            r.map_err(|e| e.0)
        }

        /// What the grid shows of `dir`: folders (with "/") and files with their sizes, and
        /// whether it says there is a trash.
        async fn grid(&self, dir: &str) -> (Vec<String>, Vec<(String, u64)>, Option<String>) {
            let l = self.op.list(dir).await.unwrap_or_default();
            let cut = |p: &str| p[dir.len()..].to_string();
            let found = (l.dirs.iter().map(|p| cut(p)).collect::<Vec<_>>(), l.files.iter().map(|f| (cut(&f.path), f.size)).collect::<Vec<_>>(), l.trash.clone());
            println!("grid of {dir:?}: folders {:?}, files {:?}, trash {:?}", found.0, found.1, found.2);
            found
        }
    }

    /// Listing, opening, copy, move and rename of the photo with the space beside the other.
    async fn files(t: &mut Live) {
        let (_, files, _) = t.grid("list/").await;
        t.check(files == [(" x.jpg".into(), SPACED.len() as u64), ("x.jpg".into(), PLAIN.len() as u64)], "list/: the grid");
        t.reads("list/ x.jpg", SPACED).await;
        t.reads("list/x.jpg", PLAIN).await;

        t.paste(&["copy/ x.jpg"], "one/", false).await;
        t.arrived("one/ x.jpg", SPACED);
        t.paste(&["copy/x.jpg"], "plain/", false).await;
        t.arrived("plain/x.jpg", PLAIN);
        t.paste(&["copy/"], "all/", false).await;
        t.arrived("all/copy/ x.jpg", SPACED);
        t.arrived("all/copy/x.jpg", PLAIN);

        t.paste(&["move/ x.jpg"], "moved/", true).await;
        t.arrived("moved/ x.jpg", SPACED);
        t.holds("move/", &["x.jpg"]).await;
        t.reads("move/x.jpg", PLAIN).await;

        t.rename("ren/ x.jpg", "y.jpg").await.ok();
        t.holds("ren/", &["x.jpg", "y.jpg"]).await;
        t.reads("ren/y.jpg", SPACED).await;
        t.reads("ren/x.jpg", PLAIN).await;
        t.rename("ren2/x.jpg", "y.jpg").await.ok();
        t.holds("ren2/", &[" x.jpg", "y.jpg"]).await;
        t.reads("ren2/y.jpg", PLAIN).await;
        let r = t.rename("ren3/x.jpg", " x.jpg").await;
        t.check(r == Err("error-exists"), "ren3/: the name of the one with the space not said taken");
        t.reads("ren3/ x.jpg", SPACED).await;
        t.reads("ren3/x.jpg", PLAIN).await;

        t.delete("del/ x.jpg", Deletion::Permanent).await.ok();
        t.holds("del/", &["x.jpg"]).await;
        t.reads("del/x.jpg", PLAIN).await;
        t.delete("del2/x.jpg", Deletion::Permanent).await.ok();
        t.holds("del2/", &[" x.jpg"]).await;
        t.reads("del2/ x.jpg", SPACED).await;

        // A name with a space in front and no other beside it, and two that differ in the spaces.
        let (_, files, _) = t.grid("alone/").await;
        t.check(files == [(" x.jpg".into(), SPACED.len() as u64)], "alone/: the grid");
        t.reads("alone/ x.jpg", SPACED).await;
        t.delete("alone/ x.jpg", Deletion::Permanent).await.ok();
        t.holds("alone/", &[]).await;
        t.grid("two/").await;
        t.holds("two/", &["  x.jpg", " x.jpg"]).await;
        t.reads("two/  x.jpg", PLAIN).await;
        t.reads("two/ x.jpg", SPACED).await;
        t.delete("two/  x.jpg", Deletion::Permanent).await.ok();
        t.holds("two/", &[" x.jpg"]).await;
    }

    /// The trash of the folder and Restore, then deleting from it.
    async fn trash(t: &mut Live) {
        let bin = |dir: &str| format!("{dir}{TRASH_DIR}/");
        t.delete("trash/ x.jpg", Deletion::TrashFolder).await.ok();
        t.holds("trash/", &["x.jpg"]).await;
        t.grid("trash/").await;
        let (_, files, _) = t.grid(&bin("trash/")).await;
        t.check(files == [(" x.jpg".into(), SPACED.len() as u64)], "trash/: the grid of the trash");
        t.restore(&format!("{} x.jpg", bin("trash/")), Conflict::Ask).await.ok();
        t.reads("trash/ x.jpg", SPACED).await;
        t.reads("trash/x.jpg", PLAIN).await;

        for name in [" x.jpg", "x.jpg"] {
            t.delete(&format!("trash2/{name}"), Deletion::TrashFolder).await.ok();
        }
        t.restore(&format!("{} x.jpg", bin("trash2/")), Conflict::Ask).await.ok();
        t.holds("trash2/", &[" x.jpg"]).await;
        t.holds(&bin("trash2/"), &["x.jpg"]).await;
        t.reads("trash2/ x.jpg", SPACED).await;
        t.reads(&format!("{}x.jpg", bin("trash2/")), PLAIN).await;

        // Deleting one of the two from the trash, then emptying a trash with the two or one.
        for name in [" x.jpg", "x.jpg"] {
            for dir in ["trash3/", "trash4/"] {
                t.delete(&format!("{dir}{name}"), Deletion::TrashFolder).await.ok();
            }
        }
        t.delete(&format!("{} x.jpg", bin("trash3/")), Deletion::Permanent).await.ok();
        t.holds(&bin("trash3/"), &["x.jpg"]).await;
        t.delete(&bin("trash4/"), Deletion::Permanent).await.ok();
        t.holds(&bin("trash4/"), &[" x.jpg", "x.jpg"]).await;
        t.delete("trash5/ x.jpg", Deletion::TrashFolder).await.ok();
        t.delete(&bin("trash5/"), Deletion::Permanent).await.ok();
        t.holds(&bin("trash5/"), &[" x.jpg"]).await;

        // The name already in the trash, and already back in the folder.
        t.delete("trash6/ x.jpg", Deletion::TrashFolder).await.ok();
        t.holds(&bin("trash6/"), &[" x (2).jpg", " x.jpg"]).await;
        t.reads(&format!("{} x (2).jpg", bin("trash6/")), SPACED).await;
        t.reads(&format!("{} x.jpg", bin("trash6/")), PLAIN).await;
        let r = t.restore(&format!("{} x.jpg", bin("trash7/")), Conflict::Ask).await;
        t.check(r == Err("error-exists"), "trash7/: the taken name not asked");
        t.restore(&format!("{} x.jpg", bin("trash7/")), Conflict::KeepBoth).await.ok();
        t.holds("trash7/", &[" x (2).jpg", " x.jpg", "x.jpg"]).await;
        t.reads("trash7/ x.jpg", SPACED).await;
        t.restore(&format!("{} x.jpg", bin("trash8/")), Conflict::Replace).await.ok();
        t.holds("trash8/", &[" x.jpg", "x.jpg"]).await;
        t.reads("trash8/x.jpg", PLAIN).await;
        t.reads("trash8/ x.jpg", b"the one in the trash\n").await;
    }

    /// The folder ` sub` beside `sub`, and alone.
    async fn folders(t: &mut Live) {
        let (dirs, _, _) = t.grid("dlist/").await;
        t.check(dirs == [" sub/", "sub/"], "dlist/: the grid");
        t.grid("dlist/ sub/").await;
        t.reads("dlist/ sub/x.jpg", SPACED).await;
        t.reads("dlist/sub/x.jpg", PLAIN).await;

        t.paste(&["dcopy/ sub/"], "dir-one/", false).await;
        t.arrived("dir-one/ sub/x.jpg", SPACED);
        t.paste(&["dcopy/"], "dir-all/", false).await;
        t.arrived("dir-all/dcopy/ sub/x.jpg", SPACED);
        t.arrived("dir-all/dcopy/sub/x.jpg", PLAIN);
        t.paste(&["dmove/ sub/"], "dir-moved/", true).await;
        t.arrived("dir-moved/ sub/x.jpg", SPACED);
        t.reads("dmove/sub/x.jpg", PLAIN).await;

        t.rename("dren/ sub/", "other").await.ok();
        t.holds("dren/", &["other", "sub"]).await;
        t.reads("dren/other/x.jpg", SPACED).await;
        t.reads("dren/sub/x.jpg", PLAIN).await;

        for (path, inside, data) in [("ddel/ sub/", "x.jpg", SPACED), ("ddel2/sub/", "x.jpg", PLAIN), ("dpar/", "sub/x.jpg", PLAIN), ("solo/ sub/", "x.jpg", SPACED)] {
            t.deleted_or_whole(path, inside, data).await;
        }
        if t.server.is_dir("dpar/").await {
            t.reads("dpar/ sub/x.jpg", SPACED).await;
        }
        t.reads("ddel/sub/x.jpg", PLAIN).await;
        t.reads("ddel2/ sub/x.jpg", SPACED).await;
        t.delete("dfile/ sub/x.jpg", Deletion::Permanent).await.ok();
        t.holds("dfile/ sub/", &[]).await;
        t.reads("dfile/sub/x.jpg", PLAIN).await;

        t.delete("dtrash/ sub/", Deletion::TrashFolder).await.ok();
        t.holds("dtrash/", &["sub"]).await;
        t.grid(&format!("dtrash/{TRASH_DIR}/")).await;
        t.restore(&format!("dtrash/{TRASH_DIR}/ sub/"), Conflict::Ask).await.ok();
        t.holds("dtrash/", &[" sub", "sub"]).await;
        t.reads("dtrash/ sub/x.jpg", SPACED).await;
        t.delete("dempty/ sub/", Deletion::TrashFolder).await.ok();
        t.deleted_or_whole(&format!("dempty/{TRASH_DIR}/"), " sub/x.jpg", SPACED).await;
    }

    /// SPC: the folder ` x` beside the link `x`.
    async fn links(t: &mut Live) {
        let (dirs, _, _) = t.grid("spc-copy/").await;
        t.check(dirs == [" x/", "x/"], "spc-copy/: the grid");
        t.paste(&["spc-copy/"], "spc-all/", false).await;
        t.arrived("spc-all/spc-copy/ x/in.jpg", SPACED);
        let link = t.here.0.join("spc-all/spc-copy/x").exists();
        t.check(!link, "spc-copy/: where the link leads copied");
        t.paste(&["spc-one/ x/"], "spc-single/", false).await;
        t.arrived("spc-single/ x/in.jpg", SPACED);
        t.paste(&["spc-move/"], "spc-moved/", true).await;
        t.arrived("spc-moved/spc-move/ x/in.jpg", SPACED);

        let precious = t.op.read("tgt/precious.jpg").await.unwrap_or_default();
        t.check(!precious.is_empty(), "tgt/precious.jpg not there before the deletions");
        for (path, inside, data) in [("spc-delsp/ x/", "in.jpg", SPACED), ("spc-delln/x/", "precious.jpg", &precious), ("spc-del/", " x/in.jpg", SPACED)] {
            t.deleted_or_whole(path, inside, data).await;
        }
        let link = t.names("spc-delsp/").await.iter().any(|n| n == "x");
        t.check(link, "spc-delsp/x, the link beside, is gone");
        t.reads("spc-delln/ x/in.jpg", SPACED).await;
        t.rename("spc-ren/ x/", "y").await.ok();
        t.holds("spc-ren/", &["x", "y"]).await;
        t.reads("spc-ren/y/in.jpg", SPACED).await;
        t.rename("spc-ren2/x/", "z").await.ok();
        t.holds("spc-ren2/", &[" x", "z"]).await;
        t.delete("spc-trash/ x/", Deletion::TrashFolder).await.ok();
        t.holds("spc-trash/", &["x"]).await;
        t.restore(&format!("spc-trash/{TRASH_DIR}/ x/"), Conflict::Ask).await.ok();
        t.reads("spc-trash/ x/in.jpg", SPACED).await;
        t.holds("tgt/", &["precious.jpg"]).await;
        t.reads("tgt/precious.jpg", &precious).await;
    }

    /// Names that start with a dot: only printed.
    async fn dots(t: &mut Live) {
        t.grid("dot/").await;
        println!("dot/: names {:?}; .x.jpg there: {}", t.names("dot/").await, t.server.exists("dot/.x.jpg").await);
        println!("dot/.x.jpg read by its path: {:?}", t.op.read("dot/.x.jpg").await.map(|d| d.len()));
        t.paste(&["dot/"], "dot-copy/", false).await;
        println!("on this computer: {:?}", std::fs::read_dir(t.here.0.join("dot-copy/dot")).map(|d| d.flatten().map(|e| e.file_name()).collect::<Vec<_>>()));
        t.paste(&["dotmove/"], "dot-moved/", true).await;
        t.rename("dotren/x.jpg", ".x.jpg").await.ok();
        println!("dotren/: names {:?}; .x.jpg now {:?}", t.names("dotren/").await, t.op.read("dotren/.x.jpg").await.map(|d| String::from_utf8_lossy(&d).into_owned()));
        t.delete("dotdel/", Deletion::Permanent).await.ok();
        t.delete("dottrash/x.jpg", Deletion::TrashFolder).await.ok();
        t.grid("dottrash/").await;
        println!("dottrash/: names {:?}; trash there: {}; in it {:?}", t.names("dottrash/").await, t.server.exists(&format!("dottrash/{TRASH_DIR}")).await, t.names(&format!("dottrash/{TRASH_DIR}/")).await);
        t.restore(&format!("dottrash/{TRASH_DIR}/x.jpg"), Conflict::Ask).await.ok();
    }

    #[test]
    #[ignore = "needs the vsftpd of a test container with the data made: EYECANSEE_FTP_HOST, _PORT, _USER, _PASSWORD"]
    fn spaces_vsftpd_live() {
        let target = crate::test_live::ftp_target();
        let server = Server::shared(target);
        let here = super::Folder(std::env::temp_dir().join(format!("eyecansee-spaces-vsftpd-{}", std::process::id())));
        let _ = std::fs::remove_dir_all(&here.0);
        let mut t = Live { op: Store::Ftp(server.clone()), server, here, wrong: Vec::new() };
        // On a thread with room: in a debug build each of these long functions keeps on the stack a
        // slot for every future it awaits (1.1 MiB for `files`), and below it a copy or a listing
        // takes 1.3 MiB more (0.1 MiB in a release build): too much for the 2 MiB of a test's thread.
        let all = move || {
            super::run(async {
                files(&mut t).await;
                trash(&mut t).await;
                folders(&mut t).await;
                links(&mut t).await;
                dots(&mut t).await;
            });
            t.wrong
        };
        let wrong = std::thread::Builder::new().stack_size(8 << 20).spawn(all).unwrap().join().unwrap();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
