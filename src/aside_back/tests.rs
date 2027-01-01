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

/// Linux: elsewhere the trash of the system would be the user's.
#[cfg(target_os = "linux")]
mod saves;

/// The copy's work: "restore", "long", "long-early", "paste", "paste-raw", "phone", "merge", "never" or "move", where (`open`) and the folder there ("merge": the phone's serial).
const JOB: &str = "EYECANSEE_TEST_CUT_JOB";
const WHERE: &str = "EYECANSEE_TEST_CUT_WHERE";
const FOLDER: &str = "EYECANSEE_TEST_CUT_FOLDER";
const REACHED: &str = "the new item is in its place";
const NOT_IN_TIME: &str = "neither halfway nor over in time";

/// The new item in its place, the one replaced still aside: the copy waits here to be killed.
pub(crate) fn in_place() {
    if std::env::var_os(JOB).is_some() {
        println!("{REACHED}");
        loop {
            std::thread::park();
        }
    }
}

thread_local! {
    /// Run before each rename, move and deletion a job of this thread makes.
    static STEP: std::cell::RefCell<Option<Box<dyn FnMut()>>> = const { std::cell::RefCell::new(None) };
}

/// `step` run before each of those of this thread from now on; `None`: nothing more.
pub(crate) fn at_each_step(step: Option<Box<dyn FnMut()>>) {
    STEP.set(step);
}

pub(crate) fn before_a_step() {
    // Out while it runs: what it does itself is no step.
    if let Some(mut step) = STEP.with(|s| s.borrow_mut().take()) {
        step();
        STEP.set(Some(step));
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
            "long" | "long-early" => {
                if job == "long-early" {
                    // The two there aside, nothing in their places yet.
                    let there = [long(""), long(".xmp")].map(|n| PathBuf::from(&place).join(&dir).join(n));
                    STEP.set(Some(Box::new(move || {
                        if !there.iter().any(|f| f.exists()) {
                            in_place();
                        }
                    })));
                }
                drop(restore(&op, &format!("{dir}{TRASH_DIR}/{}", long("")), Conflict::Replace, &mut Folders::new()).await)
            }
            "paste" => drop(crate::replace::write_file(&op, &format!("{dir}x.jpg"), 6, crate::replace::whole(b"pasted".to_vec()), Some(true)).await),
            "paste-raw" => drop(crate::replace::write_file(&op, &format!("{dir}r.CR2"), 3, crate::replace::whole(b"raw".to_vec()), Some(true)).await),
            "phone" => println!("moved: {:?}", move_on_a_phone(&place).await),
            "merge" => println!("moved: {:?}", moved(&Phone::with(&place, dir), "from/album/").await),
            "never" => loop {
                std::thread::park();
            },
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

/// Audit N25.d3: a copy that never says it is halfway nor ends is given up, not waited for.
#[test]
fn a_copy_that_never_arrives_is_given_up() {
    let place = std::env::temp_dir();
    let said = Cut::within(std::time::Duration::from_secs(2), "aside_back::tests::cut_halfway_job", "never", &place.to_string_lossy(), "").err();
    assert_eq!(said.as_ref().and_then(|s| s.last()).map(String::as_str), Some(NOT_IN_TIME), "{said:?}");
}

/// `from/r.CR2` and its sidecar, if any, moved with Replace onto those of `to/`, folders of a phone
/// (mtp-rs's virtual one, with a made-up serial) whose storage is the folder `root` of this computer.
async fn move_on_a_phone(root: &str) -> Result<(), Error> {
    moved(&Phone::new(root), "from/r.CR2").await
}

/// `path` of `phone` moved into its `to/`, with Replace.
async fn moved(phone: &Phone, path: &str) -> Result<(), Error> {
    let (op, base) = (&phone.op, &phone.base);
    let from = format!("Internal storage/{path}");
    let clip = crate::transfer::Clip { op: op.clone(), base: base.clone(), paths: vec![from.clone()], cut: true, text: String::new() };
    let replace = [(from, crate::transfer::Choice::Replace)].into();
    crate::transfer::run(&clip, op, base, "Internal storage/to/", &replace, &crate::transfer::Progress::default()).await.1
}

/// mtp-rs's virtual phone, with a made-up serial.
struct Phone {
    op: Store,
    base: String,
    location: u64,
}

impl Phone {
    fn new(root: &str) -> Phone {
        Phone::with(root, format!("eyecansee-test-aside-back-{}", std::process::id()))
    }

    fn with(root: &str, serial: String) -> Phone {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device};
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: root.into(), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let location = register_virtual_device(&config).location_id;
        Phone { op: Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial))), base: format!("mtp://{serial}/"), location }
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        mtp_rs::virtual_device::unregister_virtual_device(self.location);
    }
}

/// The copy of the test program stopped halfway; killed when dropped.
struct Cut(Child);

impl Cut {
    fn start(job: &str, place: &str, dir: &str) -> Cut {
        Cut::of("aside_back::tests::cut_halfway_job", job, place, dir).unwrap_or_else(|said| panic!("{job} not stopped halfway: {said:?}"))
    }

    /// The test `name` in a copy of the test program, for `job`: stopped halfway, or what it said to its end.
    fn of(name: &str, job: &str, place: &str, dir: &str) -> Result<Cut, Vec<String>> {
        Cut::within(crate::test_wait::limit(crate::test_wait::SECS), name, job, place, dir)
    }

    /// `of`: neither of the two within `limit`, it is killed.
    fn within(limit: std::time::Duration, name: &str, job: &str, place: &str, dir: &str) -> Result<Cut, Vec<String>> {
        let cache = crate::thumbcache::cache_dir().unwrap().parent().unwrap();
        let mut copy = Cut(
            Command::new(std::env::current_exe().unwrap())
                .args([name, "--exact", "--nocapture", "--test-threads=1"])
                .env(JOB, job)
                .env(WHERE, place)
                .env(FOLDER, dir)
                .env(crate::thumbcache::TEST_CACHE, cache)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let out = BufReader::new(copy.0.stdout.take().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || out.lines().map_while(Result::ok).try_for_each(|line| tx.send(line)));
        let start = std::time::Instant::now();
        let mut said = Vec::new();
        loop {
            match rx.recv_timeout(limit.saturating_sub(start.elapsed())) {
                Ok(line) if line.contains(REACHED) => return Ok(copy),
                Ok(line) => said.push(line),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err(said),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    said.push(NOT_IN_TIME.into());
                    return Err(said);
                }
            }
        }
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

/// XMPINT: a photo restored without a sidecar over one that has it. Closed halfway, the sidecar is
/// seen again with the photo it is of, never beside the new one; to the end, it stays as it was.
#[test]
fn a_restore_cut_halfway_takes_the_sidecar_along() {
    let rt = runtime();
    let made = [("lone/r.CR2", "raw there"), ("lone/r.CR2.xmp", "xmp there"), ("lone/.EyeCanSee-trash/r.CR2", "raw")];
    let (root, op) = disk("lone", &made);
    let copy = Cut::start("restore", &root.to_string_lossy(), "lone/");
    assert_eq!(listed(&rt, &op, "lone/"), [REPLACED[0], REPLACED[1], REPLACED[2]], "touched while the other window was at work");
    copy.kill();
    assert_eq!(listed(&rt, &op, "lone/"), [SEEN[0], SEEN[1], SEEN[2]]);

    let (_root, op) = disk("lone-whole", &made);
    let r = rt.block_on(restore(&op, &format!("lone/{TRASH_DIR}/r.CR2"), Conflict::Replace, &mut Folders::new()));
    assert_eq!((r, rt.block_on(files(&op, "lone/"))), (Ok("lone/r.CR2".to_string()), vec!["r.CR2 = raw".to_string(), "r.CR2.xmp = xmp there".to_string()]));
}

/// XMPINT: the same with a move on a phone, the photo in its place and its sidecar not yet.
#[test]
fn a_move_on_a_phone_cut_halfway_takes_the_sidecar_along() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = runtime();
    let there = [("to/r.CR2", "raw there"), ("to/r.xmp", "xmp there"), ("from/r.CR2", "raw"), ("from/r.xmp", "xmp")];
    let (root, op) = disk("phone", &there);
    Cut::start("phone", &root.to_string_lossy(), "").kill();
    assert_eq!(listed(&rt, &op, "to/"), ["r (2).CR2 = raw there", "r (2).xmp = xmp there", "r.CR2 = raw"]);
    assert_eq!(rt.block_on(files(&op, "from/")), ["r.xmp = xmp"]);

    // To the end: with its sidecar, and without one.
    for (tag, files_there, xmp) in [("phone-whole", &there[..], "r.xmp = xmp"), ("phone-alone", &there[..3], "r.xmp = xmp there")] {
        let (root, op) = disk(tag, files_there);
        assert_eq!(rt.block_on(move_on_a_phone(&root.to_string_lossy())), Ok(()));
        assert_eq!(rt.block_on(files(&op, "to/")), ["r.CR2 = raw", xmp], "{tag}");
    }
}

/// D380: a folder merged into the one there, inside one storage, closed by force between a photo put
/// aside and its deletion: the next listing of that folder on the phone shows it again with its
/// sidecar, beside the new one, and what had not gone is still where it was.
#[test]
fn sposd_a_merge_on_a_phone_cut_halfway_loses_nothing() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = runtime();
    let there = [("to/album/r.CR2", "raw there"), ("to/album/r.CR2.xmp", "xmp there"), ("from/album/r.CR2", "raw"), ("from/album/r.CR2.xmp", "xmp")];
    let (root, op) = disk("merge", &there);
    // The same phone for the window killed and for this one.
    let (place, serial) = (root.to_string_lossy(), format!("eyecansee-test-aside-back-merge-{}", std::process::id()));
    Cut::start("merge", &place, &serial).kill();
    assert_eq!(rt.block_on(files(&op, "to/album/")), REPLACED[..3], "not closed where it should be");
    let phone = Phone::with(&place, serial);
    assert_eq!(listed(&rt, &phone.op, "Internal storage/to/album/"), SEEN[..3]);
    assert_eq!(rt.block_on(files(&op, "to/album/")), SEEN[..3], "on the phone's disk");
    assert_eq!(rt.block_on(files(&op, "from/album/")), ["r.CR2.xmp = xmp"]);
}

/// XMPINT: a photo pasted on a server that does not rename over a file.
#[test]
fn a_paste_cut_halfway_takes_the_sidecar_along() {
    let rt = runtime();
    let (server, world) = rt.block_on(crate::sftp::tests::fake::start(&[]));
    let place = crate::sftp::tests::fake::address(&server, &world);
    let op = Store::Sftp(server);
    let raw = |names: Vec<String>| names.into_iter().filter(|n| n.contains("CR2")).collect::<Vec<_>>();
    for (n, text) in [("r.CR2", "raw there"), ("r.CR2.xmp", "xmp there")] {
        rt.block_on(write_whole(&op, &format!("up/{n}"), text.into())).unwrap();
    }
    rt.block_on(crate::replace::write_file(&op, "up/r.CR2", 9, crate::replace::whole(b"raw there".to_vec()), Some(true))).unwrap();
    assert_eq!(raw(world.up()), ["r.CR2", "r.CR2.xmp"], "to the end");
    Cut::start("paste-raw", &place, "up/").kill();
    rt.block_on(open(&place).list("up/")).unwrap();
    assert_eq!(raw(world.up()), ["r (2).CR2", "r (2).CR2.xmp", "r.CR2"]);
    let wrote = |n: &str| String::from_utf8(world.wrote(n).unwrap()).unwrap();
    assert_eq!([wrote("r (2).CR2"), wrote("r (2).CR2.xmp"), wrote("r.CR2")], ["raw there", "xmp there", "raw"]);
}

/// XMPINT: a sidecar beside the new photo, which may have come with it, stays there; so does one of
/// two photos of the same name, while one of them is replaced.
#[test]
fn a_sidecar_that_may_be_the_new_photos_stays() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = runtime();
    let (_root, op) = disk("doubt", &[("doubt/r.CR2", "raw"), ("doubt/r.CR2.xmp", "xmp"), ("doubt/.r.CR2.eyecansee-aside", "raw there")]);
    assert_eq!(listed(&rt, &op, "doubt/"), ["r (2).CR2 = raw there", "r.CR2 = raw", "r.CR2.xmp = xmp"]);
    let (_root, op) = disk("shared", &[("shared/r.CR2", "raw"), ("shared/r.NEF", "nef"), ("shared/r.xmp", "xmp")]);
    assert!(rt.block_on(Sides::of(&op, "shared/r.CR2")).paths.is_empty());
    // Beside a RAW and its JPEG only the one with the whole name is surely of one of them.
    let (_root, op) = disk("own", &[("own/r.CR2", "raw"), ("own/r.JPG", "jpg"), ("own/r.xmp", "xmp"), ("own/r.CR2.xmp", "xmp")]);
    assert_eq!(rt.block_on(Sides::of(&op, "own/r.CR2")).paths, ["own/r.CR2.xmp"]);
    assert!(rt.block_on(Sides::of(&op, "own/r.JPG")).paths.is_empty());
    let there = [("to/r.CR2", "raw there"), ("to/r.JPG", "jpg there"), ("to/r.xmp", "xmp there"), ("from/r.CR2", "raw")];
    let (root, op) = disk("own-phone", &there);
    Cut::start("phone", &root.to_string_lossy(), "").kill();
    assert_eq!(listed(&rt, &op, "to/"), ["r (2).CR2 = raw there", "r.CR2 = raw", "r.JPG = jpg there", "r.xmp = xmp there"]);
}

/// XMPINT: the new photo that does not come, its original gone meanwhile, or read only in part,
/// leaves the one there and its sidecar as they were, nothing hidden.
#[test]
fn a_photo_that_does_not_come_leaves_the_two_there() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = runtime();
    let both = ["r.CR2 = raw there", "r.xmp = xmp there"];
    let (root, op) = disk("fails", &[("to/r.CR2", "raw there"), ("to/r.xmp", "xmp there"), ("from/r.CR2", "raw"), ("trash/r.CR2", "raw there"), ("trash/r.xmp", "xmp there")]);
    let gone = root.join("from/r.CR2");
    let steps = std::rc::Rc::new(std::cell::Cell::new(0));
    let seen = steps.clone();
    // Before the third step, the move itself: the photo there and its sidecar are aside.
    STEP.set(Some(Box::new(move || {
        seen.set(seen.get() + 1);
        if seen.get() == 3 {
            std::fs::remove_file(&gone).unwrap();
        }
    })));
    let r = rt.block_on(move_on_a_phone(&root.to_string_lossy()));
    STEP.set(None);
    assert!(steps.get() > 3, "{r:?} after {} steps", steps.get());
    assert_eq!(rt.block_on(files(&op, "to/")), both, "{r:?}");
    let r = rt.block_on(restore(&op, &format!("trash/{TRASH_DIR}/r.CR2"), Conflict::Replace, &mut Folders::new()));
    assert!(r.is_err());
    assert_eq!(rt.block_on(files(&op, "trash/")), both, "{r:?}");

    // Cancelled halfway through the bytes, on a server.
    let (server, world) = rt.block_on(crate::sftp::tests::fake::start(&[]));
    let op = Store::Sftp(server);
    for (n, text) in [("c.CR2", "raw there"), ("c.xmp", "xmp there")] {
        rt.block_on(write_whole(&op, &format!("up/{n}"), text.into())).unwrap();
    }
    let (tx, rx) = tokio::sync::mpsc::channel(2);
    tx.try_send(Ok("ra".into())).unwrap();
    tx.try_send(Err(std::io::Error::other("cancelled"))).unwrap();
    assert!(rt.block_on(crate::replace::write_file(&op, "up/c.CR2", 3, rx, Some(true))).is_err());
    assert_eq!([world.wrote("c.CR2"), world.wrote("c.xmp")], [Some(b"raw there".to_vec()), Some(b"xmp there".to_vec())]);
    assert!(!world.up().iter().any(|n| source::leftover(n)), "{:?}", world.up());
}

/// The files in a folder, by name.
type Files = BTreeMap<String, String>;

/// `job` on the folder `to` (a phone's or this computer's, the disk of `root`), closed by force before each of
/// its steps: what a listing makes of the files as they are then.
fn at_every_step(root: &std::path::Path, to: &str, job: impl FnOnce()) -> Vec<(Files, Files)> {
    let snaps = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let (into, dir) = (snaps.clone(), root.join(to));
    let look = move || {
        let files = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.path().is_file());
        let files: Files = files.map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(e.path()).unwrap())).collect();
        into.borrow_mut().push(files);
    };
    STEP.set(Some(Box::new(look)));
    job();
    before_a_step();
    STEP.set(None);
    let rt = runtime();
    let snaps = snaps.take();
    let after = |i: usize, files: &Files| {
        let made: Vec<(String, &str)> = files.iter().map(|(n, text)| (format!("step-{i}/{n}"), text.as_str())).collect();
        let (_root, op) = disk(&format!("step-{i}"), &made.iter().map(|(n, text)| (n.as_str(), *text)).collect::<Vec<_>>());
        let now = listed(&rt, &op, &format!("step-{i}/"));
        now.iter().map(|l| l.split_once(" = ").map(|(n, t)| (n.to_string(), t.to_string())).unwrap()).collect()
    };
    snaps.iter().enumerate().map(|(i, files)| (files.clone(), after(i, files))).collect()
}

/// XMPINT: closed by force before any step of a Restore and of a move, with a sidecar and without:
/// nothing stays hidden, a photo there keeps its sidecar as long as it is there, the sidecar of the
/// new one is never beside the old one, and of a photo that is still there nothing is lost.
#[test]
fn closed_at_any_step_no_sidecar_is_lost_or_changes_photo() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = runtime();
    for (phone, sided) in [(false, true), (false, false), (true, true), (true, false)] {
        let from = if phone { "from".to_string() } else { format!("to/{TRASH_DIR}") };
        let new = [(format!("{from}/r.CR2"), "raw"), (format!("{from}/r.CR2.xmp"), "xmp")];
        let mut made = vec![("to/r.CR2", "raw there"), ("to/r.CR2.xmp", "xmp there")];
        made.extend(new.iter().take(1 + usize::from(sided)).map(|(n, text)| (n.as_str(), *text)));
        let (root, op) = disk(&format!("every-{phone}-{sided}"), &made);
        let steps = at_every_step(&root, "to", || {
            if phone {
                assert_eq!(rt.block_on(move_on_a_phone(&root.to_string_lossy())), Ok(()));
            } else {
                rt.block_on(restore(&op, &format!("{from}/r.CR2"), Conflict::Replace, &mut Folders::new())).unwrap();
            }
        });
        assert!(steps.len() > 4, "{steps:?}");
        for (then, now) in &steps {
            let case = format!("phone {phone}, sidecar {sided}: {then:?} seen as {now:?}");
            assert!(!now.keys().any(|n| source::leftover(n)), "hidden: {case}");
            let of = |text: &str| now.iter().find(|(_, t)| *t == text).map(|(n, _)| n.clone());
            match of("raw there") {
                Some(old) => assert_eq!(of("xmp there"), Some(format!("{old}.xmp")), "{case}"),
                None => assert_eq!(of("raw").as_deref(), Some("r.CR2"), "{case}"),
            }
            assert!(of("raw there").is_some() || sided || of("xmp there").as_deref() == Some("r.CR2.xmp"), "{case}");
            assert!(of("xmp").is_none_or(|n| n == "r.CR2.xmp"), "{case}");
        }
        let end = if sided { "xmp" } else { "xmp there" };
        assert_eq!(steps.last().unwrap().1, [("r.CR2", "raw"), ("r.CR2.xmp", end)].map(|(n, t)| (n.to_string(), t.to_string())).into());
    }
}

/// A photo's name as long as its sidecar's lets it be (255 bytes), with `end` after it.
fn long(end: &str) -> String {
    format!("{}.CR2{end}", "n".repeat(247))
}

/// The same with a "(2)", cut to leave it room.
fn long_2(end: &str) -> String {
    format!("{} (2).CR2{end}", "n".repeat(243))
}

/// NOM255: a name that has no room for a "(2)", and whose hidden name holds only its beginning. Closed
/// halfway, the photo replaced and its sidecar are seen again under a shorter name, or under their
/// own when it is free; also by a computer that did not leave them there, which finds no mark.
#[test]
fn a_name_with_no_room_for_a_number() {
    let rt = runtime();
    let there = |n: &str| (format!("{n}{}", long("")), format!("{n}{}", long(".xmp")));
    let ((photo, side), (new, new_side)) = (there("long/"), there(&format!("long/{TRASH_DIR}/")));
    let pair = [(photo.as_str(), "raw there"), (side.as_str(), "xmp there"), (new.as_str(), "raw"), (new_side.as_str(), "xmp")];
    let line = |n: String, text: &str| format!("{n} = {text}");
    let mut seen = vec![line(long_2(""), "raw there"), line(long_2(".xmp"), "xmp there"), line(long(""), "raw"), line(long(".xmp"), "xmp")];
    seen.sort();
    assert_eq!([long_2(".xmp").len(), long(".xmp").len()], [255, 255]);

    let (root, op) = disk("long", &pair);
    Cut::start("long", &root.to_string_lossy(), "long/").kill();
    assert_eq!(listed(&rt, &op, "long/"), seen);

    let (root, op) = disk("long-early", &pair);
    Cut::start("long-early", &root.to_string_lossy(), "long/").kill();
    assert!(!root.join(&photo).exists() && !root.join(&side).exists());
    let mut back = [line(long(""), "raw there"), line(long(".xmp"), "xmp there")];
    back.sort();
    assert_eq!(listed(&rt, &op, "long/"), back);

    // Left by another computer, the new sidecar not come yet.
    let aside = [aside_name(&photo), aside_name(&side)];
    let (_root, op) = disk("long-other", &[(&photo, "raw"), (&aside[0], "raw there"), (&aside[1], "xmp there")]);
    let first: Vec<String> = seen.iter().filter(|l| !l.ends_with(" = xmp")).cloned().collect();
    assert_eq!(listed(&rt, &op, "long/"), first);

    // The next Replace finds them there.
    let (_root, op) = disk("long-next", &[(&photo, "raw"), (&aside[0], "raw there"), (&aside[1], "xmp there")]);
    assert_eq!(rt.block_on(crate::replace::aside(&op, &photo, &aside[0])), Ok(true));
    let now = rt.block_on(files(&op, "long/"));
    assert!(now.contains(&line(long_2(""), "raw there")) && now.contains(&line(long_2(".xmp"), "xmp there")), "{now:?}");
}

/// NOM255: on a phone the original is deleted before the new file, whole, has its name: with a name
/// too long for the hidden one, closed there, the new file was deleted too, at the next listing.
/// It takes its name now; one this computer has no mark of stays as it is.
#[test]
fn a_long_name_closed_halfway_on_a_phone_is_not_lost() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = runtime();
    let (root, op) = disk("long-phone", &[("to/z.jpg", "z")]);
    let hidden = source::save_names(&format!("to/{}", long(""))).0;
    std::fs::write(root.join(&hidden), "raw").unwrap();
    let phone = Phone::new(&root.to_string_lossy());
    let left = |marked: bool| {
        if marked {
            crate::save_lock::saving(&phone.op, vec![format!("Internal storage/to/{}", long(""))]).killed();
        }
        rt.block_on(phone.op.list("Internal storage/to/")).unwrap();
        rt.block_on(files(&op, "to/"))
    };
    let mut all = [format!("{} = raw", source::name(&hidden)), "z.jpg = z".to_string()];
    all.sort();
    assert_eq!(left(false), all);
    assert_eq!(left(true), [format!("{} = raw", long("")), "z.jpg = z".to_string()]);

    // Replaced there: a hidden name of 255 characters is one more than a phone takes.
    let photo = format!("Internal storage/to/{}", long(""));
    assert_eq!(rt.block_on(write_whole(&phone.op, &photo, b"new".to_vec())), Ok(()));
    assert_eq!(rt.block_on(files(&op, "to/")), [format!("{} = new", long("")), "z.jpg = z".to_string()]);

    // A name that fits in UTF-16 units and that this phone, whose disk counts bytes, refuses: seen
    // again all the same, shorter, the photo and its sidecar together.
    let own = |end: &str| format!("{}.CR2{end}", "\u{e8}".repeat(123));
    for (n, text) in [(own(""), "raw"), (aside_name(&own("")), "raw there"), (aside_name(&own(".xmp")), "xmp there")] {
        std::fs::write(root.join("to").join(n), text).unwrap();
    }
    rt.block_on(phone.op.list("Internal storage/to/")).unwrap();
    let now = rt.block_on(files(&op, "to/"));
    let short = |end: &str| format!("{} (2).CR2{end}", "\u{e8}".repeat(121));
    if cfg!(target_os = "linux") {
        assert!(now.contains(&format!("{} = raw there", short(""))) && now.contains(&format!("{} = xmp there", short(".xmp"))), "{now:?}");
    }
    assert!(!now.iter().any(|n| source::leftover(n.split(" = ").next().unwrap())), "{now:?}");

    // NOMTAG: the original of a save, its photo not there and no mark of it: seen again too.
    let old = source::save_names(&format!("to/{}", long("").replace('n', "m"))).1;
    std::fs::write(root.join(&old), "raw before").unwrap();
    rt.block_on(phone.op.list("Internal storage/to/")).unwrap();
    let now = rt.block_on(files(&op, "to/"));
    assert!(now.iter().any(|n| n.starts_with("mmm") && n.ends_with(".CR2 = raw before")), "{now:?}");
}

/// DUETEL: two phones open, with a file at the same path of each. A save on one ends, or goes on: only
/// the hidden files of that phone are left alone, also once it was unplugged and plugged in again.
#[test]
fn a_save_on_one_phone_is_not_taken_for_one_on_another() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = runtime();
    let (root, op) = disk("two-phones", &[("to/x.jpg", "x"), ("to/.x.jpg.eyecansee-new", "being written")]);
    let here = Phone::new(&root.to_string_lossy());
    let saving = |phone: &Store| crate::save_lock::saving(phone, vec!["Internal storage/to/x.jpg".into()]);
    // Never opened: the phone before it was unplugged, another object for the same one, and another phone.
    let Store::Mtp(open) = &here.op else { unreachable!() };
    let before = saving(&Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(open.serial()))));
    let other = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new("eyecansee-test-made-up-other")));
    let listed = || {
        rt.block_on(here.op.list("Internal storage/to/")).unwrap();
        rt.block_on(files(&op, "to/"))
    };
    let both = [".x.jpg.eyecansee-new = being written", "x.jpg = x"];
    assert_eq!(listed(), both, "one on its way there");
    drop(saving(&other));
    assert_eq!(listed(), both, "one at the same path of another phone over");
    let _other = saving(&other);
    drop(before);
    assert_eq!(listed(), both[1..], "one at the same path of another phone still on its way");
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
