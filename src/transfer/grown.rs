//! A file that another program is still writing while it is copied or moved (24/12, SPG): the copy
//! has the size read at the start, so it arrived cut there without a word, and a move then deleted
//! the original with what had been added to it. Now it is left out and named, nothing cut takes its
//! name, and the original stays; a file nobody touches is never told so. On this computer, on
//! servers, from a phone. Made-up names and contents.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::*;
use crate::fault::LONGER_THAN_SAID;
use crate::sftp::tests::fake;

mod before_going;
mod before_going_live;
#[cfg(unix)]
mod halfway;
#[cfg(unix)]
mod not_whole;

const GREW: &str = "error-file-grew";
/// Two chunks and more: `source::HALF_WAY` holds the copy after the second.
const BIG: usize = 3 << 20;

fn store(dir: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap())
}

/// Two new folders of this computer, `from` and `to`, removed when dropped.
struct Folders(PathBuf);

impl Folders {
    fn new(what: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("eyecansee-spg-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for d in ["from/f", "to"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        Folders(dir)
    }

    fn write(&self, path: &str, data: &[u8]) {
        std::fs::write(self.0.join(path), data).unwrap();
    }

    /// The bytes of `path`, none when it is not there.
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(path)).ok()
    }

    fn text(&self, path: &str) -> Option<String> {
        self.read(path).map(|b| String::from_utf8(b).unwrap())
    }

    /// Every name below `path`, hidden ones too.
    fn names(&self, path: &str) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.0.join(path)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    fn store(&self, path: &str) -> Store {
        store(&self.0.join(path))
    }
}

impl Drop for Folders {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn add(file: &Path, data: &str) {
    use std::io::Write;
    std::fs::OpenOptions::new().append(true).open(file).unwrap().write_all(data.as_bytes()).unwrap();
}

/// What a paste came to: the items gone from the source, its result, its progress.
type Done = (Vec<String>, Result<(), Error>, Progress);

/// `paths` of `from` pasted into the top of `to`; `then` is done once `begun` says so, before the
/// paste goes on: it is held half way through its first big file of this computer until then.
async fn pasted(from: Store, to: &Store, paths: &[&str], cut: bool, begun: impl Fn(&Progress) -> bool, then: impl FnOnce()) -> Done {
    pasted_as(from, to, (paths, cut, crate::replaced::Replaced::Deleted), begun, then).await
}

/// `pasted`; `replaced`: how a file it replaces goes.
async fn pasted_as(from: Store, to: &Store, (paths, cut, replaced): (&[&str], bool, crate::replaced::Replaced), begun: impl Fn(&Progress) -> bool, then: impl FnOnce()) -> Done {
    let clip = Clip { op: from, base: "test-spg-a://".into(), paths: paths.iter().map(|p| p.to_string()).collect(), cut, text: String::new() };
    let (p, choices) = (Progress { replaced, ..Default::default() }, HashMap::new());
    let go = Arc::new(tokio::sync::Semaphore::new(0));
    let (gone, r) = {
        let mut pasting = Box::pin(crate::source::HALF_WAY.scope(go.clone(), run(&clip, to, "test-spg-b://", "", &choices, &p)));
        let wait = crate::test_wait::Wait::within(60);
        let ready = async {
            while !begun(&p) {
                wait.check(|| "the paste under way".into());
                tokio::task::yield_now().await;
            }
        };
        tokio::select! {
            biased;
            () = ready => {}
            r = &mut pasting => panic!("ended before the file grew: {r:?}"),
        }
        then();
        go.close();
        pasting.await
    };
    println!("cut {cut}: {r:?}, gone {gone:?}, not read {:?}, kept {:?}", p.failed.lock().unwrap(), p.kept);
    (gone, r, p)
}

/// The files looked at, nothing copied yet.
fn listed(p: &Progress) -> bool {
    p.started.get().is_some()
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

/// The files not read, each with why.
fn not_read(p: &Progress) -> Vec<(String, &'static str)> {
    p.failed.lock().unwrap().iter().map(|(path, e)| (path.clone(), e.0)).collect()
}

/// A photo grown while the video before it is copied, its size read before, and the video grown
/// while it is read: neither arrives cut; both stay, the photo with its `.xmp`, the rest goes.
#[test]
fn spg_a_file_grown_is_left_out_here() {
    for cut in [false, true] {
        let d = Folders::new(if cut { "move" } else { "copy" });
        d.write("from/f/a.mp4", &vec![7; BIG]);
        for (path, data) in [("from/f/b.jpg", "whole"), ("from/f/c.jpg", "photo"), ("from/f/c.jpg.xmp", "its xmp")] {
            d.write(path, data.as_bytes());
        }
        let grow = || ["a.mp4", "c.jpg"].iter().for_each(|f| add(&d.0.join("from/f").join(f), ", more"));
        let (gone, r, p) = rt().block_on(pasted(d.store("from"), &d.store("to"), &["f/"], cut, listed, grow));
        assert_eq!(r, Ok(()), "the others go on");
        assert_eq!(not_read(&p), [("f/a.mp4".to_string(), GREW), ("f/c.jpg".to_string(), GREW)]);
        // Gone by in the copy box, whose bar comes to its end.
        let (by, done, total) = p.counted();
        assert_eq!((by, done), (p.files_total.load(Ordering::Relaxed), total), "cut {cut}: the bar");
        assert!(gone.is_empty());
        assert_eq!(d.read("from/f/a.mp4").map(|b| b.len()), Some(BIG + 6));
        assert_eq!(d.text("from/f/c.jpg").as_deref(), Some("photo, more"));
        assert_eq!(d.text("to/f/b.jpg").as_deref(), Some("whole"));
        assert!(!d.names("to/f").iter().any(|n| n.contains("a.mp4") || n.ends_with("c.jpg")), "cut there: {:?}", d.names("to/f"));
        assert_eq!(d.text("from/f/b.jpg").is_some(), !cut);
    }
}

/// In a folder moved, a photo not copied, whatever the reason, keeps its `.xmp`: it is copied and
/// its original stays too, counted among those copied and not moved; the others go (SPX, 24/12).
#[test]
fn spx_a_photo_left_out_of_a_folder_keeps_its_sidecar() {
    let d = Folders::new("spx");
    d.write("from/f/a.mp4", &vec![7; BIG]);
    for name in ["b.jpg", "b.jpg.xmp", "c.jpg", "c.jpg.xmp", "c.xmp"] {
        d.write(&format!("from/f/{name}"), name.as_bytes());
    }
    let (_, r, p) = rt().block_on(pasted(d.store("from"), &d.store("to"), &["f/"], true, listed, || add(&d.0.join("from/f/c.jpg"), ", more")));
    assert_eq!((r, not_read(&p)), (Ok(()), vec![("f/c.jpg".to_string(), GREW)]));
    assert_eq!(d.names("from/f"), ["c.jpg", "c.jpg.xmp", "c.xmp"]);
    assert_eq!(p.kept.load(Ordering::Relaxed), 2);
}

/// A photo chosen with the grid, grown: its `.xmp` stays with it, not copied either.
#[test]
fn spg_a_photo_grown_keeps_its_sidecar() {
    let d = Folders::new("side");
    d.write("from/a.jpg", &vec![7; BIG]);
    d.write("from/a.jpg.xmp", b"its xmp");
    let (gone, r, p) = rt().block_on(pasted(d.store("from"), &d.store("to"), &["a.jpg"], true, listed, || add(&d.0.join("from/a.jpg"), "more")));
    assert_eq!((r, gone.len()), (Ok(()), 0));
    assert_eq!(not_read(&p), [("a.jpg".to_string(), GREW)]);
    assert_eq!(d.names("from"), ["a.jpg", "a.jpg.xmp", "f"]);
    assert!(d.names("to").is_empty(), "{:?}", d.names("to"));
}

/// Pasted over a file there ("Replace"): the old one stays as it was.
#[test]
fn spg_the_file_it_would_replace_stays() {
    for cut in [false, true] {
        let d = Folders::new(if cut { "over-move" } else { "over-copy" });
        d.write("from/a.jpg", &vec![7; BIG]);
        d.write("to/a.jpg", b"the old one");
        let (_, r, p) = rt().block_on(pasted(d.store("from"), &d.store("to"), &["a.jpg"], cut, listed, || add(&d.0.join("from/a.jpg"), "more")));
        assert_eq!((r, not_read(&p)), (Ok(()), vec![("a.jpg".to_string(), GREW)]));
        assert_eq!(d.text("to/a.jpg").as_deref(), Some("the old one"));
        assert_eq!((d.names("to"), d.names("from")), (vec!["a.jpg".to_string()], vec!["a.jpg".to_string(), "f".to_string()]));
    }
}

/// Copied whole, then grown while the rest of its folder is copied, before the originals go: the
/// original stays, and the end of the move counts it among those copied and not moved.
#[test]
fn spg_grown_after_its_copy_stays() {
    let d = Folders::new("after");
    d.write("from/f/a.jpg", b"photo");
    d.write("from/f/a.jpg.xmp", b"its xmp");
    d.write("from/f/b.mp4", &vec![7; BIG]);
    // Half the video there: the photo was copied before it.
    let half = |p: &Progress| p.done.load(Ordering::Relaxed) >= 2 << 20;
    let (_, r, p) = rt().block_on(pasted(d.store("from"), &d.store("to"), &["f/"], true, half, || add(&d.0.join("from/f/a.jpg"), ", more")));
    assert_eq!((r, not_read(&p)), (Ok(()), vec![]));
    assert_eq!(d.text("from/f/a.jpg").as_deref(), Some("photo, more"));
    assert_eq!(d.names("from/f"), ["a.jpg", "a.jpg.xmp"]);
    assert_eq!(p.kept.load(Ordering::Relaxed), 2);
    assert_eq!(d.names("to/f"), ["a.jpg", "a.jpg.xmp", "b.mp4"]);
}

/// Audit 30/12 F30b.1: written again with as many bytes once copied, before the originals go (the stars of a
/// photo in its `.xmp`, by another program): the original stays. Its photo stays with it (R06.1: it was
/// left there alone), and it is named, its copy gone, as on a server (`before_going`).
#[test]
fn written_again_as_long_after_its_copy_stays() {
    for now in ["stars 4", "stars 4, more"] {
        let d = Folders::new("again");
        for (path, data) in [("from/f/a.jpg", "photo"), ("from/f/a.jpg.xmp", "stars 3"), ("from/f/c.jpg", "other")] {
            d.write(path, data.as_bytes());
        }
        d.write("from/f/z.mp4", &vec![7; BIG]);
        let half = |p: &Progress| p.done.load(Ordering::Relaxed) >= 2 << 20;
        let (_, r, p) = rt().block_on(pasted(d.store("from"), &d.store("to"), &["f/"], true, half, || rewrite(&d.0.join("from/f/a.jpg.xmp"), now)));
        let why = if now.len() > 7 { GREW } else { "error-file-changed" };
        assert_eq!((r, not_read(&p)), (Ok(()), vec![("f/a.jpg.xmp".to_string(), why)]));
        assert_eq!(d.text("from/f/a.jpg.xmp").as_deref(), Some(now), "what was written since is lost");
        assert_eq!(d.names("from/f"), ["a.jpg", "a.jpg.xmp"], "the others went");
        assert_eq!(d.names("to/f"), ["a.jpg", "c.jpg", "z.mp4"], "the copy it no longer is");
        assert_eq!(p.kept.load(Ordering::Relaxed), 1, "the photo, copied and not moved");
    }
}

/// `file` written again by another program, with another date whatever the clock of the disk tells apart.
fn rewrite(file: &Path, now: &str) {
    std::fs::write(file, now).unwrap();
    crate::source::set_modified(file, std::time::SystemTime::now() + std::time::Duration::from_secs(60)).unwrap();
}

/// R06.1 with photos chosen in the grid: the `.xmp` written again as soon as it was copied stays with its
/// photo; one of two photos with both (TD13); the photo beside goes with its own.
#[test]
fn r06_1_a_sidecar_written_again_keeps_its_photo() {
    let cases: [(&str, &[&str], &[&str]); 2] = [("r061-a.jpg.xmp", &["r061-a.jpg"], &["r061-a.jpg"]), ("r061-b.xmp", &["r061-b.CR2", "r061-b.NEF"], &["r061-b.CR2", "r061-b.NEF"])];
    for (side, photos, stay) in cases {
        let d = Folders::new(&format!("r061-{}", photos.len()));
        for name in photos.iter().chain(&[side, "r061-z.jpg", "r061-z.jpg.xmp"]) {
            d.write(&format!("from/{name}"), b"made up");
        }
        let file = d.0.join("from").join(side);
        crate::source::arrived::LATE.lock().unwrap().push((Path::new(side).join("arrived"), Box::new(move || rewrite(&file, "MADE UP"))));
        let paths = [photos, &["r061-z.jpg"]].concat();
        let (gone, r, p) = rt().block_on(pasted(d.store("from"), &d.store("to"), &paths, true, listed, || {}));
        assert_eq!((r, not_read(&p), gone), (Ok(()), vec![(side.to_string(), "error-file-changed")], vec!["r061-z.jpg".to_string()]));
        let from = ["f"].iter().chain(stay).chain(&[side]).map(|n| n.to_string()).collect::<std::collections::BTreeSet<_>>();
        assert_eq!(d.names("from"), Vec::from_iter(from));
        assert_eq!(d.text(&format!("from/{side}")).as_deref(), Some("MADE UP"));
        assert_eq!(d.names("to"), [stay, &["r061-z.jpg", "r061-z.jpg.xmp"]].concat());
        // The photos moved and those only copied add up to the photos.
        assert_eq!((p.files.load(Ordering::Relaxed), p.kept.load(Ordering::Relaxed)), (stay.len() + 1, stay.len()));
    }
}

/// On an SFTP server; then the same file, no longer written, moves with no word.
#[test]
fn spg_a_file_grown_is_left_out_from_sftp() {
    let d = Folders::new("sftp");
    rt().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let op = Store::Sftp(server);
        for cut in [false, true] {
            let name = format!("grown-{cut}.jpg");
            let path = format!("up/{name}");
            op.write_chunks(&path, 5, crate::replace::whole(b"photo".to_vec())).await.unwrap();
            let grow = || world.written.lock().unwrap().get_mut(&format!("/{path}")).unwrap().extend(b", more");
            let (gone, r, p) = pasted(op.clone(), &d.store("to"), &[&path], cut, listed, grow).await;
            assert_eq!((r, not_read(&p)), (Ok(()), vec![(path.clone(), GREW)]));
            assert!(gone.is_empty() && d.names("to").is_empty(), "{gone:?}, {:?}", d.names("to"));
            assert_eq!(world.wrote(&name).unwrap(), b"photo, more");
            let (_, r, p) = pasted(op.clone(), &d.store("to"), &[&path], cut, listed, || {}).await;
            assert_eq!((r, not_read(&p)), (Ok(()), vec![]));
            assert_eq!(d.text(&format!("to/{name}")).as_deref(), Some("photo, more"));
            assert_eq!(world.wrote(&name).is_some(), !cut);
            std::fs::remove_file(d.0.join("to").join(&name)).unwrap();
        }
    });
}

/// On an FTP server.
#[test]
fn spg_a_file_grown_is_left_out_from_ftp() {
    let d = Folders::new("ftp");
    d.write("from/a.jpg", b"photo");
    let (target, seen) = crate::ftp::tests::fake::start();
    *seen.disk.lock().unwrap() = Some(d.0.join("from"));
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    rt().block_on(async {
        for cut in [true, false] {
            let (gone, r, p) = pasted(op.clone(), &d.store("to"), &["disk/a.jpg"], cut, listed, || add(&d.0.join("from/a.jpg"), ", more")).await;
            assert_eq!((r, not_read(&p)), (Ok(()), vec![("disk/a.jpg".to_string(), GREW)]));
            assert!(gone.is_empty() && seen.deles.lock().unwrap().is_empty() && d.names("to").is_empty(), "{gone:?}, {:?}", d.names("to"));
        }
        let (_, r, p) = pasted(op.clone(), &d.store("to"), &["disk/a.jpg"], false, listed, || {}).await;
        assert_eq!((r, not_read(&p)), (Ok(()), vec![]));
        assert_eq!(d.text("to/a.jpg").as_deref(), Some("photo, more, more"));
    });
}

/// A server that says a file is smaller than it is, or does not say how large, and nobody touches
/// it: never "became larger", as it did not; the server is said wrong, nothing cut arrives, and a
/// move leaves the file there (without a size it arrived empty, and went). An empty one arrives.
#[test]
fn spg_a_size_the_server_gets_wrong_is_not_growth() {
    let d = Folders::new("wrong");
    rt().block_on(async {
        let (server, world) = fake::start(&[("untold.jpg", fake::NO_SIZE, b"photo"), ("small.jpg", 3, b"photo"), ("empty.jpg", fake::NO_SIZE, b"")]).await;
        let sftp = Store::Sftp(server);
        let (target, seen) = crate::ftp::tests::fake::start();
        let ftp = Store::Ftp(crate::ftp::Server::shared(target));
        for (op, path) in [(&sftp, "untold.jpg"), (&sftp, "small.jpg"), (&ftp, "long/declared.png")] {
            let (gone, r, p) = pasted(op.clone(), &d.store("to"), &[path], true, listed, || {}).await;
            assert_eq!((r, not_read(&p)), (Ok(()), vec![(path.to_string(), LONGER_THAN_SAID)]));
            assert!(gone.is_empty() && d.names("to").is_empty(), "{path}: {gone:?}, {:?}", d.names("to"));
        }
        assert!(world.names("").contains(&"untold.jpg".to_string()) && seen.deles.lock().unwrap().is_empty());
        let (gone, r, p) = pasted(sftp, &d.store("to"), &["empty.jpg"], true, listed, || {}).await;
        assert_eq!((r, not_read(&p), gone), (Ok(()), vec![], vec!["empty.jpg".to_string()]));
        assert_eq!(d.names("to"), ["empty.jpg"]);
    });
}

/// Under gvfs a server may keep only a part of a file, or none, and say so once it is closed, to
/// nobody (24/12, SPV): the original stays, nothing cut is left there, and the message says it;
/// a file that arrives whole goes with no word. gvfs made of folders of this computer (a path with
/// `gvfs/ftp:host=`), the server a made-up name.
#[cfg(unix)]
#[test]
fn spv_a_copy_cut_after_its_end_under_gvfs() {
    let d = Folders::new("late");
    let there = "to/gvfs/ftp:host=made-up.example/";
    std::fs::create_dir_all(d.0.join(there)).unwrap();
    for (name, left) in [("cut.jpg", Some(2)), ("none.jpg", None), ("whole.jpg", Some(5))] {
        let (from, to) = (format!("from/{name}"), d.0.join(there).join(name));
        d.write(&from, b"photo");
        let file = to.clone();
        let late = move || match left {
            Some(n) => std::fs::OpenOptions::new().write(true).open(file).unwrap().set_len(n).unwrap(),
            None => std::fs::remove_file(file).unwrap(),
        };
        crate::source::arrived::LATE.lock().unwrap().push((to.clone(), Box::new(late)));
        let (gone, r, p) = rt().block_on(pasted(d.store("from"), &d.store(there), &[name], true, listed, || {}));
        assert!(!crate::source::arrived::LATE.lock().unwrap().iter().any(|(late, _)| *late == to), "{name}: not looked at once closed");
        if name == "whole.jpg" {
            assert_eq!((r, gone, d.read(&from)), (Ok(()), vec![name.to_string()], None));
            continue;
        }
        assert_eq!((r, not_read(&p), gone.len()), (Ok(()), vec![(name.to_string(), crate::source::arrived::NOT_WHOLE)], 0));
        assert_eq!(d.text(&from).as_deref(), Some("photo"), "{name}: the original went");
        assert!(!to.exists(), "{name}: cut there");
    }
}

/// Two real file systems: `EYECANSEE_OTHER_DISK=<a folder of another disk>`, TMPDIR on the first
/// one. The move is asked as the app does, on one source, and its rename fails by itself. A new
/// folder in each, removed. `cargo test spg_two_disks_live -- --ignored --nocapture`
#[test]
#[ignore = "needs a folder on another disk than TMPDIR: EYECANSEE_OTHER_DISK"]
fn spg_two_disks_live() {
    let d = Folders::new("disks");
    let other = Folders(PathBuf::from(std::env::var("EYECANSEE_OTHER_DISK").expect("EYECANSEE_OTHER_DISK")).join(format!("eyecansee-spg-{}", std::process::id())));
    std::fs::create_dir_all(&other.0).unwrap();
    let whole = |path: &Path| path.to_str().unwrap().trim_start_matches('/').to_string() + "/";
    let (op, from, to) = (store(Path::new("/")), whole(&d.0.join("from/f")), whole(&other.0));
    d.write("from/f/a.mp4", &vec![7; BIG]);
    d.write("from/f/c.jpg", b"photo");
    d.write("from/f/c.jpg.xmp", b"its xmp");
    assert!(std::fs::rename(d.0.join("from/f/c.jpg"), other.0.join("c.jpg")).is_err_and(|e| e.kind() == std::io::ErrorKind::CrossesDevices), "one disk only");
    let clip = Clip { op: op.clone(), base: "/".into(), paths: vec![from], cut: true, text: String::new() };
    let (p, choices, go) = (Progress::default(), HashMap::new(), Arc::new(tokio::sync::Semaphore::new(0)));
    let r = rt().block_on(async {
        let mut pasting = Box::pin(crate::source::HALF_WAY.scope(go.clone(), run(&clip, &op, "/", &to, &choices, &p)));
        tokio::select! {
            biased;
            // The rename refused, the folder is listed after that: the first file under way.
            () = async { while p.done.load(Ordering::Relaxed) == 0 { tokio::task::yield_now().await } } => {}
            r = &mut pasting => panic!("ended before the file grew: {r:?}"),
        }
        add(&d.0.join("from/f/c.jpg"), ", more");
        go.close();
        pasting.await.1
    });
    let arrived = other.text("f/c.jpg");
    println!("{r:?}, not read {:?}; c.jpg there: {arrived:?}, here: {:?}; its .xmp here: {:?}", p.failed.lock().unwrap(), d.text("from/f/c.jpg"), d.text("from/f/c.jpg.xmp"));
    assert_eq!(d.text("from/f/c.jpg").as_deref(), Some("photo, more"), "the original went");
    assert_eq!((arrived, not_read(&p).len()), (None, 1));
    assert_eq!(other.read("f/a.mp4").map(|b| b.len()), Some(BIG));
}

/// From a real SFTP server, in a new folder that is deleted: of two photos moved, the second is
/// written longer once their sizes were read, while the first is copied; the others nobody
/// touches. `EYECANSEE_SFTP=sftp://user:password@host:port/folder/ cargo test spg_sftp_live -- --ignored --nocapture`
#[test]
#[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
fn spg_sftp_live() {
    let d = Folders::new("sftp-live");
    rt().block_on(async {
        let (op, home, _) = crate::kept::tests::server("EYECANSEE_SFTP").await;
        let top = format!("{home}eyecansee-spg-{}/", std::process::id());
        crate::test_live::in_a_folder(&op, &top, async {
            for (name, size) in [("a.jpg", 200_000), ("b.jpg", 200_000), ("empty.jpg", 0)] {
                op.write_chunks(&format!("{top}{name}"), size as u64, crate::replace::whole(vec![7; size])).await.unwrap();
            }
            let paths = ["a.jpg", "b.jpg", "empty.jpg"].map(|n| format!("{top}{n}")).to_vec();
            let clip = Clip { op: op.clone(), base: "test-spg-live://".into(), paths, cut: true, text: String::new() };
            let (p, choices, to) = (Progress::default(), HashMap::new(), d.store("to"));
            let r = {
                let mut pasting = Box::pin(run(&clip, &to, "test-local://", "", &choices, &p));
                tokio::select! {
                    biased;
                    () = async { while !listed(&p) { tokio::task::yield_now().await } } => {}
                    r = &mut pasting => panic!("ended before the file grew: {r:?}"),
                }
                // The paste is not polled meanwhile: it is still at the first photo.
                op.write_chunks(&format!("{top}b.jpg"), 230_000, crate::replace::whole(vec![7; 230_000])).await.unwrap();
                pasting.await.1
            };
            let there = op.list(&top).await.map(|l| l.files.iter().map(|f| (name(&f.path).to_string(), f.size)).collect::<Vec<_>>());
            let here: Vec<_> = d.names("to").iter().map(|n| (n.clone(), d.read(&format!("to/{n}")).unwrap().len())).collect();
            println!("{r:?}, not read {:?}; here {here:?}; still there {there:?}", not_read(&p));
            assert_eq!(there, Ok(vec![("b.jpg".to_string(), 230_000)]));
            assert_eq!(here, [("a.jpg".to_string(), 200_000), ("empty.jpg".to_string(), 0)]);
            assert_eq!((r, not_read(&p)), (Ok(()), vec![(format!("{top}b.jpg"), GREW)]));
        })
        .await;
    });
}

/// Into a folder mounted by gvfs, whose errors may come only once the file is closed, when nobody
/// is told: `EYECANSEE_GVFS_DIR=<a folder under /run/user/<uid>/gvfs/>`, of a server that takes
/// `whole.jpg`, and of `late.jpg` keeps a part and says so only at the end.
/// `cargo test spv_gvfs_live -- --ignored --nocapture`
#[test]
#[ignore = "needs a folder on a gvfs mount whose server refuses late.jpg at its end: EYECANSEE_GVFS_DIR"]
fn spv_gvfs_live() {
    let d = Folders::new("gvfs");
    let to = crate::test_live::gvfs("EYECANSEE_GVFS_DIR");
    let data = vec![7u8; 300_000];
    let mut stay = Vec::new();
    for name in ["whole.jpg", "late.jpg"] {
        d.write(&format!("from/{name}"), &data);
        let (gone, r, p) = rt().block_on(pasted(d.store("from"), &store(&to), &[name], true, listed, || {}));
        let there = std::fs::metadata(to.join(name)).map(|m| m.len()).ok();
        println!("{name}: {r:?}, gone {gone:?}, not read {:?}; there {there:?} bytes of {}, the original here: {}", not_read(&p), data.len(), d.read(&format!("from/{name}")).is_some());
        stay.push((d.read(&format!("from/{name}")).is_some(), there == Some(data.len() as u64)));
    }
    assert_eq!(stay, [(false, true), (true, false)], "(original here, copy whole there)");
}
