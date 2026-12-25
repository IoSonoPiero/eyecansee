//! D320: a Restore with Replace whose item does not come back leaves the file there as it was, on
//! this computer, on a phone (mtp-rs's virtual one) and on the servers of `ftp/tests/fake.rs` and
//! `sftp/tests/fake.rs`; it was deleted first, and lost. The item of the trash gone meanwhile (the
//! trash emptied by another program while the window asked) stops the move on every system. All the
//! files are made up, in temporary folders.

use std::cell::RefCell;
use std::sync::Arc;

use crate::ftp::tests::fake;
use crate::sidecar_follow::{Folders, restore};
use crate::source::{Conflict, Store, TRASH_DIR};

/// What a test does before the `n`-th move out of the trash, from 0.
type Halfway = Box<dyn FnMut(usize)>;

thread_local! {
    /// Run before each move out of the trash, the files in the way aside.
    static HALFWAY: RefCell<Option<Halfway>> = const { RefCell::new(None) };
}

/// Whether gvfs still says that something is at a path, where nothing is.
type Stale = Box<dyn FnMut(&str) -> bool>;

thread_local! {
    /// The old answers of gvfs (`super::look`).
    static STALE: RefCell<Option<Stale>> = const { RefCell::new(None) };
}

pub(super) fn said_there(path: &str) -> bool {
    STALE.with(|s| s.borrow_mut().as_mut().is_some_and(|stale| stale(path)))
}

pub(super) fn before_a_move(n: usize) {
    HALFWAY.with(|h| h.borrow_mut().iter_mut().for_each(|look| look(n)));
}

/// A temporary folder of this computer.
struct Folder {
    root: std::path::PathBuf,
    rt: tokio::runtime::Runtime,
}

impl Folder {
    fn new(tag: &str) -> Folder {
        let root = std::env::temp_dir().join(format!("eyecansee-restore-over-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Folder { root, rt: tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap() }
    }

    fn with(tag: &str, files: &[(&str, &str)]) -> Folder {
        let f = Folder::new(tag);
        for (rel, text) in files {
            let path = f.root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        f
    }

    fn op(&self) -> Store {
        Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&self.root.to_string_lossy())).unwrap())
    }

    /// The files of the folder `rel`, hidden ones too, sorted: "name = content".
    fn files(&self, rel: &str) -> Vec<String> {
        let read = std::fs::read_dir(self.root.join(rel)).into_iter().flatten().flatten().filter(|e| e.path().is_file());
        let mut out: Vec<String> = read.map(|e| format!("{} = {}", e.file_name().to_string_lossy(), std::fs::read_to_string(e.path()).unwrap())).collect();
        out.sort();
        out
    }

    fn replace(&self, op: &Store, path: &str, run: &mut Folders) -> Result<String, crate::source::Error> {
        self.rt.block_on(restore(op, path, Conflict::Replace, run))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A file alone, one there with other capitals (#434), one of Android's trash, a RAW photo alone.
#[test]
fn a_file_that_does_not_come_leaves_the_one_there() {
    let f = Folder::with("gone", &[("d/a.jpg", "there"), ("d/B.JPG", "THERE"), ("d/c.jpg", "c there"), ("d/r.CR2", "raw there"), (&format!("d/{TRASH_DIR}/other.jpg"), "other")]);
    let before = f.files("d");
    for gone in [format!("d/{TRASH_DIR}/a.jpg"), format!("d/{TRASH_DIR}/b.jpg"), "d/.trashed-1-c.jpg".to_string(), format!("d/{TRASH_DIR}/r.CR2")] {
        let r = f.replace(&f.op(), &gone, &mut Folders::new());
        assert!(r.is_err(), "{gone}: {r:?}");
        assert_eq!(f.files("d"), before, "{gone}: {r:?}");
    }
}

/// A photo whose sidecar does not come after it: the photo there and its sidecar stay the two they
/// were, and the photo back from the trash returns there. The sidecar went after the trash was read.
#[test]
fn a_photo_whose_sidecar_does_not_come_goes_back_to_the_trash() {
    let f = Folder::with("sidecar", &[("d/R.CR2", "raw there"), ("d/R.CR2.xmp", "xmp there"), (&format!("d/{TRASH_DIR}/r.CR2"), "raw")]);
    let trash = format!("d/{TRASH_DIR}/");
    let mut run: Folders = [(trash.clone(), ["r.CR2", "r.CR2.xmp"].map(String::from).into())].into();
    let r = f.replace(&f.op(), &format!("{trash}r.CR2"), &mut run);
    assert!(r.is_err(), "{r:?}");
    assert_eq!(f.files("d"), ["R.CR2 = raw there", "R.CR2.xmp = xmp there"]);
    assert_eq!(f.files(&trash), ["r.CR2 = raw"]);
    assert!(run.is_empty(), "the folders read are read again");
}

/// The same when the photo cannot return to the trash either (another one took its name there
/// meanwhile): it stays, and what it replaced, which stayed hidden, is seen under a free name, the
/// photo and its sidecar together.
#[test]
fn a_double_fault_hides_nothing() {
    let trash = format!("double/{TRASH_DIR}/");
    let f = Folder::with("double", &[("double/r.CR2", "raw there"), ("double/r.CR2.xmp", "xmp there"), (&format!("{trash}r.CR2"), "raw")]);
    let mut run: Folders = [(trash.clone(), ["r.CR2", "r.CR2.xmp"].map(String::from).into())].into();
    let meanwhile = f.root.join(&trash).join("r.CR2");
    HALFWAY.set(Some(Box::new(move |n| {
        if n == 1 {
            std::fs::write(&meanwhile, "another").unwrap();
        }
    })));
    let r = f.replace(&f.op(), &format!("{trash}r.CR2"), &mut run);
    HALFWAY.set(None);
    assert!(r.is_err(), "{r:?}");
    assert_eq!(f.files("double"), ["r (2).CR2 = raw there", "r (2).CR2.xmp = xmp there", "r.CR2 = raw"]);
    assert_eq!(f.files(&trash), ["r.CR2 = another"]);
}

/// A folder with something in it in the way of the sidecar is not replaced: nor is the photo then.
#[test]
fn a_folder_in_the_way_stops_everything() {
    let f = Folder::with("folder", &[("d/a.CR2", "raw there"), ("d/a.CR2.xmp/in.jpg", "in"), (&format!("d/{TRASH_DIR}/a.CR2"), "raw"), (&format!("d/{TRASH_DIR}/a.CR2.xmp"), "xmp")]);
    let r = f.replace(&f.op(), &format!("d/{TRASH_DIR}/a.CR2"), &mut Folders::new());
    assert!(r.is_err(), "{r:?}");
    assert_eq!((f.files("d"), f.files("d/a.CR2.xmp")), (vec!["a.CR2 = raw there".to_string()], vec!["in.jpg = in".to_string()]));
    assert_eq!(f.files(&format!("d/{TRASH_DIR}")), ["a.CR2 = raw", "a.CR2.xmp = xmp"]);
}

/// An empty folder in the way of a file goes only once the file is back: it was removed first.
#[test]
fn an_empty_folder_in_the_way() {
    let trash = format!("empty/{TRASH_DIR}/");
    let f = Folder::with("empty", &[(&format!("{trash}b.jpg"), "b")]);
    let (a, b) = (f.root.join("empty/a.jpg"), f.root.join("empty/b.jpg"));
    std::fs::create_dir(&a).unwrap();
    std::fs::create_dir(&b).unwrap();
    let gone = f.replace(&f.op(), &format!("{trash}a.jpg"), &mut Folders::new());
    assert!(gone.is_err() && a.is_dir(), "the folder is gone: {gone:?}");
    let back = f.replace(&f.op(), &format!("{trash}b.jpg"), &mut Folders::new());
    assert_eq!((back, f.files("empty")), (Ok("empty/b.jpg".to_string()), vec!["b.jpg = b".to_string()]));
    let mut all: Vec<String> = std::fs::read_dir(f.root.join("empty")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    all.sort();
    assert_eq!(all, [TRASH_DIR, "a.jpg", "b.jpg"], "something is left hidden");
    // Closed halfway, the next listing shows it again.
    std::fs::rename(&a, f.root.join("empty/.a.jpg.eyecansee-aside")).unwrap();
    let listed = f.rt.block_on(f.op().list("empty/")).unwrap();
    assert_eq!(listed.dirs, ["empty/a.jpg/"]);
}

/// A link to a folder in the way: the link goes only once the file is back, and never what it leads
/// to. On this computer it could not be replaced.
#[cfg(unix)]
#[test]
fn a_link_to_a_folder_in_the_way() {
    let trash = format!("link/{TRASH_DIR}/");
    let f = Folder::with("link", &[(&format!("{trash}b.jpg"), "b"), ("far/in.jpg", "in")]);
    for n in ["a.jpg", "b.jpg"] {
        std::os::unix::fs::symlink("../far", f.root.join("link").join(n)).unwrap();
    }
    let gone = f.replace(&f.op(), &format!("{trash}a.jpg"), &mut Folders::new());
    assert!(gone.is_err() && f.files("link/a.jpg") == ["in.jpg = in"], "the link is gone: {gone:?}");
    let back = f.replace(&f.op(), &format!("{trash}b.jpg"), &mut Folders::new());
    assert_eq!((back, f.files("link")), (Ok("link/b.jpg".to_string()), vec!["b.jpg = b".to_string()]));
    assert_eq!(f.files("far"), ["in.jpg = in"]);
}

/// The same on an FTP server, which refuses to move the item out of the trash of `/bin-link/`.
#[test]
fn a_link_to_a_folder_on_a_server() {
    let (_, _, seen, r) = on_ftp("bin-link", "x.jpg");
    assert!(r.is_err(), "{r:?}");
    assert_eq!(names(&seen, "bin-link"), [TRASH_DIR, "x.jpg"]);
    assert!(!seen.deleted("bin-link", "x.jpg"), "the link was deleted: {r:?}");
    let (_, _, seen, r) = on_ftp("bin-link-ok", "x.jpg");
    assert_eq!(r, Ok("bin-link-ok/x.jpg".to_string()));
    assert_eq!(names(&seen, "bin-link-ok"), [TRASH_DIR, "x.jpg"]);
    assert!(seen.deleted("bin-link-ok", "x.jpg"), "the link stayed");
    assert_eq!(names(&seen, "photos/album"), ["x.jpg"], "what the link leads to");
}

/// The program closed halfway: the disk as it is then, seen by the next listing of the folder, has
/// the files there under their names. The Restore that goes on leaves nothing hidden.
#[test]
fn closed_halfway_the_next_listing_gives_the_names_back() {
    let trash = format!("halfway/{TRASH_DIR}");
    let f = Folder::with("halfway", &[("halfway/a.CR2", "raw there"), ("halfway/a.CR2.xmp", "xmp there"), (&format!("{trash}/a.CR2"), "raw"), (&format!("{trash}/a.CR2.xmp"), "xmp")]);
    let closed = Folder::with("halfway-closed", &[("halfway/z.jpg", "z")]);
    let (from, to) = (f.root.join("halfway"), closed.root.join("halfway"));
    HALFWAY.set(Some(Box::new(move |n| {
        for e in std::fs::read_dir(&from).unwrap().flatten().filter(|e| n == 0 && e.path().is_file()) {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    })));
    let r = f.replace(&f.op(), &format!("{trash}/a.CR2"), &mut Folders::new());
    HALFWAY.set(None);
    assert_eq!(r, Ok("halfway/a.CR2".to_string()));
    assert_eq!((f.files("halfway"), f.files(&trash)), (vec!["a.CR2 = raw".to_string(), "a.CR2.xmp = xmp".to_string()], Vec::new()));
    assert_eq!(closed.files("halfway"), [".a.CR2.eyecansee-aside = raw there", ".a.CR2.xmp.eyecansee-aside = xmp there", "z.jpg = z"]);
    closed.rt.block_on(closed.op().list("halfway/")).unwrap();
    assert_eq!(closed.files("halfway"), ["a.CR2 = raw there", "a.CR2.xmp = xmp there", "z.jpg = z"]);
}

/// On a phone: an item of the trash that is there replaces the file, one gone leaves it.
#[test]
fn on_a_phone() {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let trash = format!("d/{TRASH_DIR}");
    let f = Folder::with("phone", &[("d/a.jpg", "a there"), ("d/b.jpg", "b there"), (&format!("{trash}/b.jpg"), "b")]);
    let serial = format!("eyecansee-test-restore-over-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: f.root.clone(), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let op = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
    let gone = f.replace(&op, &format!("Internal storage/{trash}/a.jpg"), &mut Folders::new());
    let left = f.files("d");
    let back = f.replace(&op, &format!("Internal storage/{trash}/b.jpg"), &mut Folders::new());
    drop(op);
    unregister_virtual_device(device.location_id);
    assert!(gone.is_err(), "{gone:?}");
    assert_eq!(left, ["a.jpg = a there", "b.jpg = b there"], "{gone:?}");
    assert_eq!(back, Ok("Internal storage/d/b.jpg".to_string()));
    assert_eq!(f.files("d"), ["a.jpg = a there", "b.jpg = b"]);
}

/// Restore of `own` from the trash of `dir` of the FTP server, with Replace.
fn on_ftp(dir: &str, own: &str) -> (tokio::runtime::Runtime, Store, Arc<fake::Seen>, Result<String, crate::source::Error>) {
    let (target, seen) = fake::start();
    let op = Store::Ftp(crate::ftp::Server::shared(target));
    let rt = tokio::runtime::Runtime::new().unwrap();
    let r = rt.block_on(restore(&op, &format!("{dir}/{TRASH_DIR}/{own}"), Conflict::Replace, &mut Folders::new()));
    (rt, op, seen, r)
}

/// The names in the folder `dir` of the FTP server, sorted.
fn names(seen: &fake::Seen, dir: &str) -> Vec<String> {
    let mut names = seen.names(dir);
    names.sort();
    names
}

/// On an FTP server that refuses to move the item out of the trash.
#[test]
fn on_a_server_that_refuses() {
    let (rt, op, seen, r) = on_ftp("bin-no", "x.jpg");
    assert!(r.is_err(), "{r:?}");
    assert!(!seen.deleted("bin-no", "x.jpg"), "the file there was deleted: {r:?}");
    assert_eq!(names(&seen, "bin-no"), [TRASH_DIR, "x.jpg"]);
    assert_eq!(rt.block_on(op.read("bin-no/x.jpg")).unwrap(), fake::ELSE);
    assert_eq!(names(&seen, &format!("bin-no/{TRASH_DIR}")), ["x.jpg"]);
}

/// The answer to the move lost with the connection: the item is back, and nothing stays hidden.
#[test]
fn on_a_server_whose_answer_is_lost() {
    let (rt, op, seen, r) = on_ftp("bin-lost", "x.jpg");
    assert_eq!(r, Ok("bin-lost/x.jpg".to_string()));
    assert_eq!(names(&seen, "bin-lost"), [TRASH_DIR, "x.jpg"]);
    assert_eq!(rt.block_on(op.read("bin-lost/x.jpg")).unwrap(), b"not a jpeg");
}

/// The server gone halfway: once it is back, the next listing gives the file there its name back.
#[test]
fn on_a_server_gone_halfway() {
    let (rt, op, seen, r) = on_ftp("bin-gone", "x.jpg");
    assert!(r.is_err(), "{r:?}");
    assert_eq!(names(&seen, "bin-gone"), [TRASH_DIR, ".x.jpg.eyecansee-aside"], "the file there was deleted: {r:?}");
    seen.gone.store(false, std::sync::atomic::Ordering::SeqCst);
    rt.block_on(op.list("bin-gone/")).unwrap();
    assert_eq!(names(&seen, "bin-gone"), [TRASH_DIR, "x.jpg"]);
    assert_eq!(rt.block_on(op.read("bin-gone/x.jpg")).unwrap(), fake::ELSE);
    assert_eq!(names(&seen, &format!("bin-gone/{TRASH_DIR}")), ["x.jpg"]);
}

/// The server gone with the photo back and its sidecar not: the photo cannot return to the trash,
/// nor can anything be renamed. Once it is back, the next listing shows what was replaced under a
/// free name, the photo and its sidecar together.
#[test]
fn on_a_server_gone_between_a_photo_and_its_sidecar() {
    let (rt, op, seen, r) = on_ftp("bin-pair", "r.CR2");
    assert!(r.is_err(), "{r:?}");
    assert_eq!(names(&seen, "bin-pair"), [TRASH_DIR, ".r.CR2.eyecansee-aside", ".r.CR2.xmp.eyecansee-aside", "r.CR2"]);
    seen.gone.store(false, std::sync::atomic::Ordering::SeqCst);
    rt.block_on(op.list("bin-pair/")).unwrap();
    assert_eq!(names(&seen, "bin-pair"), [TRASH_DIR, "r (2).CR2", "r (2).CR2.xmp", "r.CR2"]);
    assert_eq!(rt.block_on(op.read("bin-pair/r (2).CR2")).unwrap(), fake::ELSE);
}

/// The same, and the photo restored once more before the folder is listed: what waits aside under the
/// hidden name of the first time is not deleted for the second.
#[test]
fn a_second_replace_never_deletes_what_the_first_left_aside() {
    let (rt, op, seen, r) = on_ftp("bin-pair", "r.CR2");
    assert!(r.is_err(), "{r:?}");
    seen.gone.store(false, std::sync::atomic::Ordering::SeqCst);
    let trashed = format!("bin-pair/{TRASH_DIR}/r.CR2");
    rt.block_on(crate::replace::write_whole(&op, &trashed, b"second".to_vec())).unwrap();
    let r = rt.block_on(restore(&op, &trashed, Conflict::Replace, &mut Folders::new()));
    assert_eq!(r, Ok("bin-pair/r.CR2".to_string()));
    assert_eq!(rt.block_on(op.read("bin-pair/r.CR2")).unwrap(), b"second");
    assert_eq!(rt.block_on(op.read("bin-pair/r (2).CR2")).unwrap(), fake::ELSE);
}

/// A folder as gvfs mounts it, by its name (a ':' no Windows path may hold): made-up phone.
#[cfg(unix)]
const DCIM: &str = "gvfs/mtp:host=Made_up_phone/DCIM";

/// One test at a time in `DCIM`: a listing leaves alone the files of a job on its way, told by their
/// path alone (`trash::being_saved`), that of another test too.
#[cfg(unix)]
static IN_DCIM: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `a.jpg` there and another in the trash, under gvfs, which answers `stale`; Replace.
#[cfg(unix)]
fn under_gvfs(tag: &str, more: &[(&str, &str)], stale: impl FnMut(&str) -> bool + 'static) -> (Folder, Result<String, crate::source::Error>) {
    let trashed = format!("{DCIM}/{TRASH_DIR}/a.jpg");
    let mut files = vec![(format!("{DCIM}/a.jpg"), "there"), (trashed.clone(), "from the trash")];
    files.extend(more.iter().map(|(n, text)| (format!("{DCIM}/{n}"), *text)));
    let f = Folder::with(tag, &files.iter().map(|(n, text)| (n.as_str(), *text)).collect::<Vec<_>>());
    assert!(f.op().gvfs(&trashed));
    STALE.set(Some(Box::new(stale)));
    let r = f.replace(&f.op(), &trashed, &mut Folders::new());
    STALE.set(None);
    (f, r)
}

/// gvfs goes on saying that the name of the file aside is taken: a rename onto it could delete that
/// very file (#45). Nothing is put there, the file has its name back; asked again.
#[cfg(unix)]
#[test]
fn under_gvfs_nothing_goes_onto_a_name_still_said_to_be_there() {
    let _one = IN_DCIM.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let there = format!("{DCIM}/a.jpg");
    let (f, r) = under_gvfs("gvfs-taken", &[], move |p| p == there);
    assert_eq!(r, Err(("error-exists", "a.jpg".to_string())));
    assert_eq!(f.files(DCIM), ["a.jpg = there"]);
    assert_eq!(f.files(&format!("{DCIM}/{TRASH_DIR}")), ["a.jpg = from the trash"]);
    // Said only the first times: waited for.
    let (there, mut times) = (format!("{DCIM}/a.jpg"), 3);
    let (f, r) = under_gvfs("gvfs-late", &[], move |p| p == there && times > 0 && { times -= 1; true });
    assert_eq!((r, f.files(DCIM)), (Ok(format!("{DCIM}/a.jpg")), vec!["a.jpg = from the trash".to_string()]));
}

/// The item not seen for sure to have left the trash: the file it replaces is kept aside, and goes
/// at the next listing, once it is.
#[cfg(unix)]
#[test]
fn under_gvfs_the_file_aside_goes_only_when_the_new_one_is_seen() {
    let _one = IN_DCIM.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (f, r) = under_gvfs("gvfs-unsure", &[], |p| p.contains(TRASH_DIR));
    assert_eq!(r, Ok(format!("{DCIM}/a.jpg")));
    assert_eq!(f.files(DCIM), [".a.jpg.eyecansee-aside = there", "a.jpg = from the trash"]);
    f.rt.block_on(f.op().list(&format!("{DCIM}/"))).unwrap();
    assert_eq!(f.files(DCIM), ["a.jpg = from the trash"]);
}

/// A file already under the hidden name is not deleted for another one: under gvfs it could be the
/// only copy. It is shown.
#[cfg(unix)]
#[test]
fn under_gvfs_an_earlier_file_aside_is_shown() {
    let _one = IN_DCIM.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (f, r) = under_gvfs("gvfs-earlier", &[(".a.jpg.eyecansee-aside", "earlier")], |_| false);
    assert_eq!(r, Ok(format!("{DCIM}/a.jpg")));
    assert_eq!(f.files(DCIM), ["a (2).jpg = earlier", "a.jpg = from the trash"]);
}

/// A read-only file is replaced as any other, and nothing hidden is left of it (Windows, where a
/// deletion may refuse one).
#[test]
fn a_read_only_file_is_replaced() {
    let trashed = format!("read-only/{TRASH_DIR}/a.jpg");
    let f = Folder::with("read-only", &[("read-only/a.jpg", "there"), (&trashed, "back")]);
    let there = f.root.join("read-only/a.jpg");
    let mut mode = std::fs::metadata(&there).unwrap().permissions();
    mode.set_readonly(true);
    std::fs::set_permissions(&there, mode).unwrap();
    assert_eq!(f.replace(&f.op(), &trashed, &mut Folders::new()), Ok("read-only/a.jpg".to_string()));
    assert_eq!(f.files("read-only"), ["a.jpg = back"]);
}

/// On an SFTP server, the item of the trash gone. A name of its own: `SAVING`, one for
/// all the tests, goes by the path alone.
#[test]
fn on_an_sftp_server() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = crate::sftp::tests::fake::start(&[]).await;
        let op = Store::Sftp(server);
        crate::replace::write_whole(&op, "up/in-way.jpg", b"there".to_vec()).await.unwrap();
        let before = world.up();
        let r = restore(&op, &format!("up/{TRASH_DIR}/in-way.jpg"), Conflict::Replace, &mut Folders::new()).await;
        assert!(r.is_err(), "{r:?}");
        assert_eq!(world.up(), before, "{r:?}");
        assert_eq!(world.wrote("in-way.jpg").as_deref(), Some(&b"there"[..]));
    });
}
