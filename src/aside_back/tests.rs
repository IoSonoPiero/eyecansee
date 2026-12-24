//! D328: what a paste, a move or a restore with Replace, closed by force once the new item had its
//! name, left under a hidden one is seen again at the next listing, and nothing is deleted. The
//! program really ends halfway here: a copy of the test program (`cut_halfway_job`) stops at
//! `in_place`, is looked at while it is there (another window at work), then is killed. All the
//! files are made up, in temporary folders, on `sftp/tests/fake.rs`; the live ones
//! on a test account only.

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use super::*;
use crate::replace::write_whole;
use crate::sidecar_follow::{Folders, restore};
use crate::source::{Conflict, Deletion, TRASH_DIR};

/// The copy's work: "restore", "paste" or "move", where (`open`) and the folder there.
const JOB: &str = "EYECANSEE_TEST_CUT_JOB";
const WHERE: &str = "EYECANSEE_TEST_CUT_WHERE";
const FOLDER: &str = "EYECANSEE_TEST_CUT_FOLDER";
const REACHED: &str = "the new item is in its place";

/// The new item in its place, the one replaced still aside: the copy waits here to be killed.
pub(crate) fn in_place() {
    if std::env::var_os(JOB).is_some() {
        println!("{REACHED}");
        loop {
            std::thread::park();
        }
    }
}

/// `place`: a folder of this computer, or the address of a server. A paste on one that replaces a
/// file in one rename is made as on those that refuse to, which put it aside.
fn open(place: &str) -> Store {
    if !place.contains("://") {
        return Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(place)).unwrap());
    }
    if place.starts_with("fake-sftp:") {
        return Store::Sftp(crate::sftp::tests::fake::again(place));
    }
    let op = source::open(place).unwrap().op;
    if let Store::Ftp(server) = &op {
        server.refuses_over();
    }
    op
}

/// Nothing, but in the copy of the test program `Cut::start` makes: its work on `r.CR2`.
#[test]
fn cut_halfway_job() {
    let Ok(job) = std::env::var(JOB) else { return };
    let (place, dir) = (std::env::var(WHERE).unwrap(), std::env::var(FOLDER).unwrap());
    let op = open(&place);
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        match job.as_str() {
            "restore" => drop(restore(&op, &format!("{dir}{TRASH_DIR}/r.CR2"), Conflict::Replace, &mut Folders::new()).await),
            "paste" => drop(crate::replace::write_file(&op, &format!("{dir}x.jpg"), 6, crate::replace::whole(b"pasted".to_vec()), Some(true)).await),
            _ => {
                let from = format!("{dir}from/r.CR2");
                let clip = crate::transfer::Clip { op: op.clone(), base: "made-up://".into(), paths: vec![from.clone()], cut: true, text: String::new() };
                let replace = [(from, crate::transfer::Choice::Replace)].into();
                let r = crate::transfer::run(&clip, &op, "made-up://", &dir, &replace, &crate::transfer::Progress::default()).await;
                println!("moved: {r:?}");
            }
        }
    });
    println!("over, not stopped halfway");
}

/// The copy of the test program stopped halfway; killed when dropped.
struct Cut(Child);

impl Cut {
    fn start(job: &str, place: &str, dir: &str) -> Cut {
        let cache = crate::thumbcache::cache_dir().unwrap().parent().unwrap();
        let mut copy = Cut(
            Command::new(std::env::current_exe().unwrap())
                .args(["aside_back::tests::cut_halfway_job", "--exact", "--nocapture", "--test-threads=1"])
                .env(JOB, job)
                .env(WHERE, place)
                .env(FOLDER, dir)
                .env(crate::thumbcache::TEST_CACHE, cache)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut said = Vec::new();
        for line in BufReader::new(copy.0.stdout.take().unwrap()).lines().map_while(Result::ok) {
            if line.contains(REACHED) {
                return copy;
            }
            said.push(line);
        }
        panic!("{job} not stopped halfway: {said:?}");
    }

    fn kill(mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

impl Drop for Cut {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Runtime::new().unwrap()
}

/// The files of `dir`, hidden ones too, as they are after a listing: "name = content", sorted.
fn listed(rt: &tokio::runtime::Runtime, op: &Store, dir: &str) -> Vec<String> {
    rt.block_on(async {
        op.list(dir).await.unwrap();
        files(op, dir).await
    })
}

async fn files(op: &Store, dir: &str) -> Vec<String> {
    let mut names: Vec<String> = op.names(dir).await.unwrap().into_iter().filter(|n| n != TRASH_DIR && n != "from").collect();
    names.sort();
    let mut all = Vec::new();
    for n in names {
        let read = op.read(&format!("{dir}{n}")).await.map(|b| String::from_utf8_lossy(&b).into_owned());
        all.push(format!("{n} = {}", read.unwrap_or_else(|e| format!("{e:?}"))));
    }
    all
}

/// A folder of this computer with `files`.
fn disk(tag: &str, files: &[(&str, &str)]) -> (crate::test_folders::Scratch, Store) {
    let root = crate::test_folders::Scratch::new(&format!("eyecansee-aside-back-{tag}"));
    for (path, text) in files {
        let path: PathBuf = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let op = open(&root.to_string_lossy());
    (root, op)
}

const REPLACED: [&str; 4] = [".r.CR2.eyecansee-aside = raw there", ".r.CR2.xmp.eyecansee-aside = xmp there", "r.CR2 = raw", "r.CR2.xmp = xmp"];
const SEEN: [&str; 4] = ["r (2).CR2 = raw there", "r (2).CR2.xmp = xmp there", "r.CR2 = raw", "r.CR2.xmp = xmp"];

/// `r.CR2` and its sidecar in the way, and the two of the trash, of `dir`.
async fn to_restore(op: &Store, dir: &str) {
    for d in [dir.to_string(), format!("{dir}{TRASH_DIR}/")] {
        op.create_dir(&d).await.unwrap();
    }
    for (n, text) in [("r.CR2", "raw there"), ("r.CR2.xmp", "xmp there")] {
        write_whole(op, &format!("{dir}{n}"), text.into()).await.unwrap();
        write_whole(op, &format!("{dir}{TRASH_DIR}/{n}"), text.trim_end_matches(" there").into()).await.unwrap();
    }
}

/// A Restore of a photo with its sidecar: left alone while another window makes it; that window
/// killed, the two replaced are seen again together.
fn a_restore_cut(rt: &tokio::runtime::Runtime, place: &str, dir: &str) {
    rt.block_on(to_restore(&open(place), dir));
    let copy = Cut::start("restore", place, dir);
    assert_eq!(listed(rt, &open(place), dir), REPLACED, "touched while the other window was at work");
    copy.kill();
    assert_eq!(listed(rt, &open(place), dir), SEEN);
    assert_eq!(listed(rt, &open(place), dir), SEEN, "changed again");
}

/// A cut `r.CR2` pasted with Replace. Its sidecar goes after it: the one there keeps its name.
fn a_move_cut(rt: &tokio::runtime::Runtime, place: &str, dir: &str) {
    rt.block_on(async {
        let op = open(place);
        for d in [dir.to_string(), format!("{dir}from/")] {
            op.create_dir(&d).await.unwrap();
        }
        for (n, text) in [("r.CR2", "raw there"), ("from/r.CR2", "raw")] {
            write_whole(&op, &format!("{dir}{n}"), text.into()).await.unwrap();
        }
    });
    let copy = Cut::start("move", place, dir);
    let aside = [".r.CR2.eyecansee-aside = raw there", "r.CR2 = raw"];
    assert_eq!(listed(rt, &open(place), dir), aside, "touched while the other window was at work");
    copy.kill();
    assert_eq!(listed(rt, &open(place), dir), ["r (2).CR2 = raw there", "r.CR2 = raw"]);
}

#[test]
fn a_restore_cut_halfway() {
    let (root, _) = disk("restore", &[]);
    a_restore_cut(&runtime(), &root.to_string_lossy(), "cut-restore/");
}

/// A copy pasted with Replace on a server that does not rename over a file. Seen at the first
/// listing, by the mark of the window that left it. A paste on this computer's disk replaces in one
/// step (`replace::local`); a move is in the live tests.
#[test]
fn a_paste_cut_halfway() {
    let rt = runtime();
    let (server, world) = rt.block_on(crate::sftp::tests::fake::start(&[]));
    let place = crate::sftp::tests::fake::address(&server, &world);
    rt.block_on(write_whole(&Store::Sftp(server), "up/x.jpg", b"there".to_vec())).unwrap();
    let before = world.up();
    let copy = Cut::start("paste", &place, "up/");
    let aside: Vec<String> = [".x.jpg.eyecansee-aside", "x.jpg"].map(String::from).into();
    rt.block_on(open(&place).list("up/")).unwrap();
    let new = |v: Vec<String>| v.into_iter().filter(|n| n == "x.jpg" || !before.contains(n)).collect::<Vec<_>>();
    assert_eq!(new(world.up()), aside, "touched while the other window was at work");
    copy.kill();
    rt.block_on(open(&place).list("up/")).unwrap();
    assert_eq!(new(world.up()), ["x (2).jpg", "x.jpg"]);
    assert_eq!([world.wrote("x (2).jpg"), world.wrote("x.jpg")], [Some(b"there".to_vec()), Some(b"pasted".to_vec())]);
}

/// What no window of this computer left on a server may be another computer's work: it stays until
/// it has been the same for five minutes, by this computer's clock.
#[test]
fn on_a_server_another_computers_is_left_alone() {
    runtime().block_on(async {
        let (server, world) = crate::sftp::tests::fake::start(&[]).await;
        let op = Store::Sftp(server);
        for (n, text) in [("r.CR2", "raw"), (".r.CR2.eyecansee-aside", "raw there")] {
            write_whole(&op, &format!("up/{n}"), text.into()).await.unwrap();
        }
        let before = world.up();
        op.list("up/").await.unwrap();
        assert_eq!(world.up(), before, "another computer's work touched");
        let left = [File { path: "up/.r.CR2.eyecansee-aside".into(), ..op.list("up/").await.unwrap().leftovers[0].clone() }];
        assert!(op.recover_at("up/", &left, Instant::now() + std::time::Duration::from_secs(5 * 60 + 1)).await);
        assert_eq!(world.wrote("r (2).CR2").as_deref(), Some(&b"raw there"[..]));
        assert_eq!(world.wrote("r.CR2").as_deref(), Some(&b"raw"[..]));
    });
}

/// Closed between the photo and its sidecar: the sidecar replaced goes with its photo, never beside
/// the new one, though its name is free; a "(2)" taken is passed by; a folder too.
#[test]
fn a_sidecar_goes_with_its_photo() {
    let (root, op) = disk("pair", &[("pair/r.CR2", "raw"), ("pair/.r.CR2.eyecansee-aside", "raw there"), ("pair/.r.CR2.xmp.eyecansee-aside", "xmp there"), ("pair/R (2).CR2", "another"), ("pair/e.jpg", "e")]);
    std::fs::create_dir(root.join("pair/.e.jpg.eyecansee-aside")).unwrap();
    let rt = runtime();
    rt.block_on(op.list("pair/")).unwrap();
    assert!(root.join("pair/e (2).jpg").is_dir());
    std::fs::remove_dir(root.join("pair/e (2).jpg")).unwrap();
    assert_eq!(listed(&rt, &op, "pair/"), ["R (2).CR2 = another", "e.jpg = e", "r (3).CR2 = raw there", "r (3).CR2.xmp = xmp there", "r.CR2 = raw"]);
}

/// Another paste over the same names before any listing: what the first one left is seen again, the
/// photo and its sidecar together, not deleted; as `replace::aside` and as `ReplaceFileW` do it.
#[test]
fn the_next_replace_deletes_nothing() {
    let left = [("next/r.CR2", "raw"), ("next/r.CR2.xmp", "xmp"), ("next/.r.CR2.eyecansee-aside", "raw there"), ("next/.r.CR2.xmp.eyecansee-aside", "xmp there")];
    let rt = runtime();
    let (_root, op) = disk("next", &left);
    assert_eq!(rt.block_on(crate::replace::aside(&op, "next/r.CR2", "next/.r.CR2.eyecansee-aside")), Ok(true));
    let after = ["r (2).CR2 = raw there", "r (2).CR2.xmp = xmp there"];
    assert_eq!(rt.block_on(files(&op, "next/")), [".r.CR2.eyecansee-aside = raw", after[0], after[1], "r.CR2.xmp = xmp"]);
    // The sidecar after its photo: the photo, aside for this very job, stays so.
    std::fs::write(_root.join("next/.r.CR2.xmp.eyecansee-aside"), "earlier").unwrap();
    assert_eq!(rt.block_on(crate::replace::aside(&op, "next/r.CR2.xmp", "next/.r.CR2.xmp.eyecansee-aside")), Ok(true));
    let now = rt.block_on(files(&op, "next/"));
    assert!(now.contains(&".r.CR2.eyecansee-aside = raw".to_string()) && now.contains(&"r.CR2 (2).xmp = earlier".to_string()), "{now:?}");

    let (root, op) = disk("next-here", &left);
    make_way_here(&root.join("next/r.CR2")).unwrap();
    make_way_here(&root.join("next/none.jpg")).unwrap();
    assert_eq!(rt.block_on(files(&op, "next/")), SEEN);
}

/// `run` in a new folder of the first folder of `var`'s server, deleted at the end.
fn on_server(var: &str, run: impl Fn(&tokio::runtime::Runtime, &str, &str)) {
    let rt = runtime();
    let (op, top, _) = rt.block_on(crate::kept::tests::server(var));
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let dir = format!("{top}eyecansee-aside-back-{secs}/");
    let place = std::env::var(var).unwrap();
    rt.block_on(op.create_dir(&dir)).unwrap();
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&rt, &place, &dir)));
    println!("the test folder deleted: {:?}", rt.block_on(op.delete(&dir, Deletion::Permanent)));
    assert!(done.is_ok() && !rt.block_on(op.is_dir(&dir)));
}

/// A restore and a move really killed halfway.
#[test]
#[ignore = "needs a real SFTP server: EYECANSEE_SFTP"]
fn cut_halfway_sftp_live() {
    on_server("EYECANSEE_SFTP", |rt, place, dir| {
        a_restore_cut(rt, place, &format!("{dir}restore/"));
        a_move_cut(rt, place, &format!("{dir}move/"));
    });
}

/// The same, and a paste.
#[test]
#[ignore = "needs a real FTP server: EYECANSEE_FTP"]
fn cut_halfway_ftp_live() {
    on_server("EYECANSEE_FTP", |rt, place, dir| {
        a_restore_cut(rt, place, &format!("{dir}restore/"));
        a_move_cut(rt, place, &format!("{dir}move/"));
        let (op, dir) = (open(place), format!("{dir}paste/"));
        rt.block_on(op.create_dir(&dir)).unwrap();
        rt.block_on(write_whole(&op, &format!("{dir}x.jpg"), b"there".to_vec())).unwrap();
        Cut::start("paste", place, &dir).kill();
        assert_eq!(listed(rt, &open(place), &dir), ["x (2).jpg = there", "x.jpg = pasted"]);
    });
}
