//! A name that ends with a space (`foto.jpg `), and a folder with a space in front at the top of
//! a place (review of 23/12). `opendal` takes the blanks off both ends of every path it is given
//! (`source/dal.rs`), so this computer read, wrote and deleted `foto.jpg ` as `foto.jpg`, over the
//! photo of that name and without a question. In 0.80.0 such an item was left out; now (SPZLOC) the
//! disks of this computer are asked with `std::fs`, and it goes under its name as any other. Under gvfs
//! and on Windows it is still left out (`transfer/exact.rs`): nothing is written over, no original
//! goes, no empty file is left, and the end of the paste names it (`Progress::refused`). The grid never
//! shows such a file (`jpg ` is no extension it knows): it travels inside a folder copied or moved.
//!
//! Made-up names and contents, in folders of these tests; the servers are the fake ones of the
//! other tests, the phone mtp-rs's virtual one. Not on Windows, whose own paths drop a space at
//! the end: the space in front, which it writes, is in `source/dal.rs`.

use std::path::{Path, PathBuf};

use super::*;
use crate::source::Deletion;

// Made-up contents: no real file.
const PLAIN: &str = "the photo named without the space";
const SPACED: &str = "the photo named with the space";
const THEIRS: &str = "a photo already on this computer";
/// What the fake FTP server holds as `foto.jpg` and as `foto.jpg ` (`ftp::tests::fake`).
const FTP_PLAIN: &str = "not a jpeg";
const FTP_SPACED: &str = "the first photo, longer than the path of a link";

/// A folder of this computer for one test, gone at its end.
pub(super) struct Folder(pub(super) PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Folder {
    pub(super) fn new(what: &str, files: &[(&str, &str)]) -> Folder {
        let dir = Folder(std::env::temp_dir().join(format!("eyecansee-end-space-{}-{what}", std::process::id())));
        let _ = std::fs::remove_dir_all(&dir.0);
        std::fs::create_dir_all(&dir.0).unwrap();
        dir.put(files);
        dir
    }

    /// The files `files` (path, content) put there; a path that ends with "/" is a folder.
    fn put(&self, files: &[(&str, &str)]) {
        for (path, content) in files {
            let full = self.0.join(path);
            if path.ends_with('/') {
                std::fs::create_dir_all(&full).unwrap();
            } else {
                std::fs::create_dir_all(full.parent().unwrap()).unwrap();
                std::fs::write(&full, content).unwrap();
            }
        }
    }

    /// The place of this folder, as the program opens a folder of this computer.
    fn store(&self) -> Store {
        store_of(&self.0)
    }

    /// Every file below `below` (a folder of it, "" for all), with its content, as the disk holds
    /// them, by path; an empty folder with "/" at its end.
    fn holds(&self, below: &str) -> Held {
        fn walk(top: &Path, dir: &Path, found: &mut Vec<(String, String)>) {
            let mut entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().collect();
            entries.sort_by_key(|e| e.file_name());
            if entries.is_empty() && dir != top {
                found.push((format!("{}/", dir.strip_prefix(top).unwrap().display()), String::new()));
            }
            for e in entries {
                if e.path().is_dir() {
                    walk(top, &e.path(), found);
                } else {
                    found.push((e.path().strip_prefix(top).unwrap().display().to_string(), String::from_utf8_lossy(&std::fs::read(e.path()).unwrap()).into_owned()));
                }
            }
        }
        let (top, mut found) = (self.0.join(below), Vec::new());
        walk(&top, &top, &mut found);
        found
    }
}

pub(super) fn store_of(dir: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap())
}

/// Files by path, with their content (`Folder::holds`).
type Held = Vec<(String, String)>;
/// A paste: the questions asked, how it ended, what arrived, what is left where it came from, and
/// the items left out for their name.
type Pasted<Left> = (usize, Result<(), Error>, Held, Left, Vec<String>);

/// `files` as `Folder::holds` gives them.
fn files(files: &[(&str, &str)]) -> Held {
    files.iter().map(|(p, c)| (p.to_string(), c.to_string())).collect()
}

/// The names left out of a paste, or left on a server.
pub(super) fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

/// The error of `foto.jpg ` asked of a folder under gvfs.
fn bad<T>() -> Result<T, Error> {
    Err((crate::source::BAD_NAME, "foto.jpg ".to_string()))
}

pub(super) fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Runtime::new().unwrap()
}

/// The paste of `paths` of `from` (`cut`: a move) into `to_dir` of `to`, as the program does it:
/// the questions it would ask first (`conflicts`), answered Replace, then the paste. How many
/// questions, how the paste ended, and the items it left out for their name. None was not read.
async fn paste(from: (&Store, &str), paths: &[&str], cut: bool, to: (&Store, &str), to_dir: &str) -> (usize, Result<(), Error>, Vec<String>) {
    let clip = Clip { op: from.0.clone(), base: from.1.into(), paths: paths.iter().map(|p| p.to_string()).collect(), cut, text: String::new() };
    let asked = match conflicts(&clip, to.0, to.1, to_dir).await {
        Ok(asked) => asked,
        Err(e) => return (0, Err(e), Vec::new()),
    };
    let choices = asked.iter().map(|(src, _)| (src.clone(), Choice::Replace)).collect();
    let p = Progress::default();
    let (_, r) = run(&clip, to.0, to.1, to_dir, &choices, &p).await;
    assert!(p.failed.lock().unwrap().is_empty(), "not read: {:?}", p.failed.lock().unwrap());
    let refused = p.refused.lock().unwrap().clone();
    (asked.len(), r, refused)
}

pub(super) const PC: &str = "test-end-space-pc://";

/// The folder `src` of the fake FTP server pasted into `to/` of a folder of this computer that
/// holds `there`: the questions asked, how it ended, what `to/` holds after, and the names the
/// server still has in `src`.
fn from_ftp(src: &str, cut: bool, there: &[(&str, &str)]) -> Pasted<Vec<String>> {
    let dir = Folder::new(&format!("ftp-{}-{cut}-{}", src.trim_end_matches('/'), there.len()), &[("to/", "")]);
    dir.put(there);
    let (target, seen) = crate::ftp::tests::fake::start();
    // A server whose listings tell a link from a folder (as ProFTPD): one a move deletes from.
    seen.tells.store(true, Ordering::SeqCst);
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    let (asked, r, refused) = rt().block_on(paste((&server, "ftp://test-end-space/"), &[src], cut, (&dir.store(), PC), "to/"));
    let mut left = seen.names(src);
    left.sort();
    (asked, r, dir.holds("to"), left, refused)
}

/// The names of `dir` of the fake FTP server as the program reads them (all of them, and those
/// the grid shows), and each file read through its name.
fn ftp_names(dir: &str) -> (Vec<String>, Vec<String>, Held) {
    let (target, _seen) = crate::ftp::tests::fake::start();
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    rt().block_on(async {
        let mut names: Vec<String> = server.names(dir).await.unwrap().into_iter().collect();
        names.sort();
        let grid = server.list(dir).await.unwrap().files.into_iter().map(|f| f.path).collect();
        let mut read = Vec::new();
        for n in &names {
            let content = server.read(&format!("{dir}{n}")).await.map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_else(|e| format!("error: {}", e.0));
            read.push((n.clone(), content));
        }
        (names, grid, read)
    })
}

/// `foto.jpg ` of a fake SFTP server pasted (as a folder's copy pastes each file) into `to/` of a
/// folder of this computer that holds `foto.jpg`: how it ended, what `to/` holds, and the names
/// left on the server.
fn from_sftp(cut: bool) -> Pasted<Vec<String>> {
    let dir = Folder::new(&format!("sftp-{cut}"), &[("to/foto.jpg", THEIRS)]);
    rt().block_on(async {
        let (server, _world) = crate::sftp::tests::fake::start(&[("foto.jpg ", SPACED.len() as u64, SPACED.as_bytes())]).await;
        let server = Store::Sftp(server);
        let (asked, r, refused) = paste((&server, "sftp://test-end-space/"), &["foto.jpg "], cut, (&dir.store(), PC), "to/").await;
        let mut left: Vec<String> = server.names("").await.unwrap_or_default().into_iter().filter(|n| n.starts_with("foto")).collect();
        left.sort();
        (asked, r, dir.holds("to"), left, refused)
    })
}

/// The folder `DCIM/album/` of mtp-rs's virtual phone, with `foto.jpg` and `foto.jpg `, pasted
/// into `pc/` of this computer: how it ended, what `pc/` holds, and what the phone's folder
/// holds after.
fn from_phone(cut: bool) -> Pasted<Held> {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = Folder::new(&format!("phone-{cut}"), &[("phone/DCIM/album/foto.jpg", PLAIN), ("phone/DCIM/album/foto.jpg ", SPACED), ("pc/", "")]);
    // A made-up serial.
    let serial = format!("eyecansee-test-end-space-{}-{cut}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: dir.0.join("phone"), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (asked, r, refused) = rt.block_on(paste((&phone, &format!("mtp://{serial}/")), &["Internal storage/DCIM/album/"], cut, (&store_of(&dir.0.join("pc")), PC), ""));
    let (on_pc, on_phone) = (dir.holds("pc"), dir.holds("phone/DCIM"));
    drop((phone, rt));
    unregister_virtual_device(device.location_id);
    (asked, r, on_pc, on_phone, refused)
}

/// Two files of this computer pasted into `DCIM/` of the virtual phone, the first with a name of
/// 255 characters, one more than a phone holds: how it ended, what the phone holds, what is left
/// on this computer, and the names left out. With `side` the long name is the sidecar of the other
/// file, which is asked alone and brings it along.
fn to_phone(cut: bool, side: bool) -> Pasted<Held> {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let long = if side { format!("{}.jpg.xmp", "a".repeat(247)) } else { format!("{}.jpg", "a".repeat(251)) };
    let photo = if side { long.trim_end_matches(".xmp") } else { "b.jpg" };
    let chosen = if side { vec![photo] } else { vec![long.as_str(), photo] };
    let dir = Folder::new(&format!("to-phone-{cut}-{side}"), &[(&format!("pc/{long}"), SPACED), (&format!("pc/{photo}"), PLAIN), ("phone/DCIM/", "")]);
    // A made-up serial.
    let serial = format!("eyecansee-test-phone-names-{}-{cut}-{side}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: dir.0.join("phone"), read_only: false };
    let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
    let device = register_virtual_device(&config);
    let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (asked, r, refused) = rt.block_on(paste((&store_of(&dir.0.join("pc")), PC), &chosen, cut, (&phone, &format!("mtp://{serial}/")), "Internal storage/DCIM/"));
    let (on_phone, on_pc) = (dir.holds("phone/DCIM"), dir.holds("pc"));
    drop((phone, rt));
    unregister_virtual_device(device.location_id);
    (asked, r, on_phone, on_pc, refused)
}

/// A file whose name the phone does not take (24/12): it is left out, the paste goes on with the
/// file after it and ends well, naming it; in a move it stays where it was. The paste stopped at
/// it, and the files after it were not copied. Here a name longer than MTP holds, refused before
/// anything is sent as one the phone is asked about is (`mtp::NAME_REFUSED`, `Phone::takes_name`).
#[test]
fn a_name_the_phone_refuses_is_left_out_and_the_paste_goes_on() {
    let long = format!("{}.jpg", "a".repeat(251));
    for cut in [false, true] {
        let (asked, r, on_phone, on_pc, refused) = to_phone(cut, false);
        assert_eq!((asked, r, refused), (0, Ok(()), names(&[&long])), "cut {cut}");
        assert_eq!(on_phone, files(&[("b.jpg", PLAIN)]), "cut {cut}: on the phone");
        let left: &[(&str, &str)] = if cut { &[(&long, SPACED)] } else { &[(&long, SPACED), ("b.jpg", PLAIN)] };
        assert_eq!(on_pc, files(left), "cut {cut}: on this computer");
    }
    assert!(name_refused(&(crate::mtp::NAME_REFUSED, String::new())) && !name_refused(&("error-exists", String::new())));
}

/// The same for a sidecar whose name the phone refuses, its photo's taken (review of 24/12): in a
/// move the photo went and the sidecar was deleted with it, on no side any more. It stays.
#[test]
fn a_sidecar_the_phone_refuses_stays_when_its_photo_moves() {
    let photo = format!("{}.jpg", "a".repeat(247));
    let side = format!("{photo}.xmp");
    for cut in [false, true] {
        let (asked, r, on_phone, on_pc, refused) = to_phone(cut, true);
        assert_eq!((asked, r, refused), (0, Ok(()), names(&[&side])), "cut {cut}");
        assert_eq!(on_phone, files(&[(&photo, PLAIN)]), "cut {cut}: on the phone");
        let left: &[(&str, &str)] = if cut { &[(&side, SPACED)] } else { &[(&photo, PLAIN), (&side, SPACED)] };
        assert_eq!(on_pc, files(left), "cut {cut}: on this computer");
    }
}

/// A folder whose name the phone does not take (24/12), alone or inside another, new there or
/// merged: left out with all it holds and said once, the items after it copied, and in a move it
/// stays whole. The paste stopped at it. Undo is told of no folder that was not made.
#[test]
fn a_folder_the_phone_refuses_is_left_out_with_what_it_holds() {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let long = "a".repeat(255);
    let (alone, inside) = (format!("{long}/"), format!("trip/{long}/"));
    for (cut, merge) in [(false, false), (false, true), (true, false), (true, true)] {
        let what = format!("folder-{cut}-{merge}");
        let put = [(format!("pc/{alone}deep/p.jpg"), PLAIN), (format!("pc/{inside}deep/q.jpg"), PLAIN), (format!("pc/{inside}r.jpg"), PLAIN), ("pc/trip/z.jpg".into(), SPACED), ("pc/z.jpg".into(), PLAIN), ("phone/DCIM/".into(), "")];
        let dir = Folder::new(&what, &put.each_ref().map(|(path, content)| (path.as_str(), *content)));
        if merge {
            dir.put(&[("phone/DCIM/trip/there.jpg", THEIRS)]);
        }
        let before = dir.holds("pc");
        // A made-up serial.
        let serial = format!("eyecansee-test-phone-{what}-{}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: dir.0.join("phone"), read_only: false };
        let device = register_virtual_device(&VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, ..Default::default() });
        let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
        let clip = Clip { op: store_of(&dir.0.join("pc")), base: PC.into(), paths: names(&[&alone, "trip/", "z.jpg"]), cut, text: String::new() };
        let p = Progress::default();
        let runtime = rt();
        let (gone, r) = runtime.block_on(run(&clip, &phone, &format!("mtp://{serial}/"), "Internal storage/DCIM/", &HashMap::new(), &p));
        drop((phone, runtime));
        unregister_virtual_device(device.location_id);
        at_its_end(&p, 2, &what);
        assert_eq!((r, p.refused.into_inner().unwrap()), (Ok(()), names(&[&alone, &inside])), "{what}");
        let mut there = files(&[("trip/z.jpg", SPACED), ("z.jpg", PLAIN)]);
        if merge {
            there.insert(0, ("trip/there.jpg".into(), THEIRS.into()));
        }
        assert_eq!(dir.holds("phone/DCIM"), there, "{what}: on the phone");
        let left: Held = before.into_iter().filter(|(path, _)| !cut || path != "z.jpg").collect();
        assert_eq!(dir.holds("pc"), left, "{what}: on this computer");
        assert_eq!(gone, if cut { names(&["z.jpg"]) } else { Vec::new() }, "{what}");
        let did = p.did.into_inner().unwrap();
        assert!(!did.iter().any(|d| matches!(d, crate::file_undo::Did::Dir { .. })), "{what}: a folder not made told to Undo");
    }
}

/// The copy box once the paste ended: its bar full, every file gone by, and `came` files said
/// copied at the end.
fn at_its_end(p: &Progress, came: usize, what: &str) {
    let phase = p.phase();
    let Phase::Copying { files, files_total, done, total } = phase else { panic!("{what}: {phase:?}") };
    assert_eq!((phase.fraction(), files, done), (1.0, files_total, total), "{what}: the box at the end: {phase:?}");
    assert_eq!(p.files.load(Ordering::Relaxed), came, "{what}: files said copied");
}

/// A phone of this computer's folder `phone/` with `capacity` bytes, for `paste`; made-up serial.
pub(super) fn virtual_phone(dir: &Folder, what: &str, capacity: u64) -> (u64, Store, String) {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device};
    let serial = format!("eyecansee-test-phone-{what}-{}", std::process::id());
    let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity, backing_dir: dir.0.join("phone"), read_only: false };
    let device = register_virtual_device(&VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, ..Default::default() });
    (device.location_id, Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial))), format!("mtp://{serial}/"))
}

/// A folder the phone does not make and does not say why, its name one it would take (24/12):
/// left out, said among what was not copied with that reason, the rest goes on, the bar to its end. The same answer from
/// a phone with no room left stops the paste, with nothing said left out, and so does a phone
/// unplugged. The virtual phone says it (GeneralError) of a folder too far down for this
/// computer's disk, whose paths end at 4096 bytes; a shorter name is taken there.
#[test]
fn a_folder_the_phone_does_not_make_is_left_out_unless_it_is_full_or_gone() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for what in ["refused", "full", "gone"] {
        let album = format!("album{}", "-".repeat(200));
        let (photo, inside) = (format!("pc/{album}/deep/a.jpg"), format!("pc/trip/{album}/b.jpg"));
        let dir = Folder::new(&format!("unnamed-{what}"), &[(&photo, PLAIN), (&inside, PLAIN), ("pc/trip/y.jpg", SPACED), ("pc/z.jpg", SPACED)]);
        // Room for the hidden name of a file being written, not for the folder.
        let mut far = String::from("DCIM/");
        while let left @ 1.. = (4096 - 120_usize).saturating_sub(dir.0.join("phone").join(&far).as_os_str().len()) {
            far += &format!("{}/", "d".repeat((left - 1).clamp(1, 200)));
        }
        dir.put(&[(&format!("phone/{far}"), "")]);
        let far = format!("Internal storage/{far}");
        let (location, phone, base) = virtual_phone(&dir, what, if what == "full" { 1 << 10 } else { 1 << 30 });
        let (runtime, p) = (rt(), Progress::default());
        if what == "gone" {
            let e = runtime.block_on(phone.create_dir(&format!("{far}{album}/"))).unwrap_err();
            mtp_rs::virtual_device::unregister_virtual_device(location);
            // The session of a virtual phone outlives it: asked in a new one.
            let serial = base.strip_prefix("mtp://").unwrap().trim_end_matches('/');
            assert_eq!(e, (crate::mtp::UNEXPLAINED, album.clone()));
            let answer = ("error-detail", mtp_rs::Error::Other { detail: "GeneralError".into() }.to_string());
            let r = runtime.block_on(crate::mtp::Phone::new(serial).unexplained(&format!("{far}{album}/"), answer));
            assert!(!["error-detail", crate::mtp::UNEXPLAINED].contains(&r.0), "a phone gone taken for a folder refused: {r:?}");
            continue;
        }
        let clip = Clip { op: store_of(&dir.0.join("pc")), base: PC.into(), paths: names(&[&format!("{album}/"), "trip/", "z.jpg"]), cut: true, text: String::new() };
        let (gone, r) = runtime.block_on(run(&clip, &phone, &base, &far, &HashMap::new(), &p));
        drop((phone, runtime));
        mtp_rs::virtual_device::unregister_virtual_device(location);
        assert!(p.refused.lock().unwrap().is_empty(), "{what}: not for its name");
        let failed = p.failed.lock().unwrap().clone();
        if what == "full" {
            assert_eq!((r, failed, gone), (Err(("error-phone-space", album.clone())), Vec::new(), Vec::new()));
        } else {
            assert_eq!((r, failed, gone), (Ok(()), [format!("{album}/"), format!("trip/{album}/")].map(|f| (f, (crate::mtp::UNEXPLAINED, album.clone()))).to_vec(), names(&["z.jpg"])));
            at_its_end(&p, 2, what);
        }
        let left = [&photo, &inside, "pc/trip/y.jpg"].map(|f| std::fs::read_to_string(dir.0.join(f)).ok());
        assert_eq!(left, [PLAIN, PLAIN, SPACED].map(|c| Some(c.to_string())), "{what}: the originals");
    }
}

/// A folder the phone did not make and lists all the same until its next session, as Android does
/// (24/12): a second paste in the same session does not take it for one that is there. No question
/// about it, its files are left out again and stay on this computer in a move, and the grid does
/// not show it; once something is in it, it is there. The virtual phone lists no such folder:
/// here it makes it, and its answer is turned into the refusal (`mtp::LISTED_ONLY`).
#[test]
fn a_folder_not_made_and_still_listed_is_not_there() {
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = Folder::new("ghost", &[("pc/album/a.jpg", PLAIN), ("phone/DCIM/", "")]);
    let (location, phone, base) = virtual_phone(&dir, "ghost", 1 << 30);
    let (runtime, to) = (rt(), "Internal storage/DCIM/");
    let clip = Clip { op: store_of(&dir.0.join("pc")), base: PC.into(), paths: names(&["album/"]), cut: true, text: String::new() };
    let asked = || runtime.block_on(conflicts(&clip, &phone, &base, to)).unwrap().len();
    crate::mtp::LISTED_ONLY.with(|l| *l.borrow_mut() = Some(format!("{to}album/")));
    for paste in ["first", "second"] {
        assert_eq!(asked(), 0, "{paste}: asked about");
        let p = Progress::default();
        let (gone, r) = runtime.block_on(run(&clip, &phone, &base, to, &HashMap::new(), &p));
        let failed = vec![("album/".to_string(), (crate::mtp::UNEXPLAINED, "album".to_string()))];
        assert_eq!((r, gone, p.failed.into_inner().unwrap()), (Ok(()), Vec::new(), failed), "{paste}");
        assert_eq!((dir.holds("phone/DCIM"), dir.holds("pc")), (files(&[("album/", "")]), files(&[("album/a.jpg", PLAIN)])), "{paste}: (listed by the phone, on this computer)");
        assert_eq!(runtime.block_on(phone.list(to)).unwrap().dirs, [""; 0], "{paste}: in the grid");
    }
    crate::mtp::LISTED_ONLY.with(|l| *l.borrow_mut() = None);
    dir.put(&[("phone/DCIM/album/there.jpg", THEIRS)]);
    assert_eq!(runtime.block_on(phone.list(to)).unwrap().dirs, [format!("{to}album/")], "with a file in it");
    assert_eq!(asked(), 1, "and asked about");
    drop((phone, runtime));
    mtp_rs::virtual_device::unregister_virtual_device(location);
}

/// A file the phone does not make and does not say why (24/12): it stopped the paste. Left out with
/// that reason, its original there in a move, nothing of it on the phone, and the others go on; a
/// small one, one of more than a window, one replacing the file there, and one the phone copies by
/// itself. The virtual phone says it (GeneralError) of a folder of this computer nothing can be
/// written in.
#[test]
fn a_file_the_phone_does_not_make_is_left_out() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_skip::as_a_user();
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let big = "made up ".repeat(3 << 17);
    for (what, content, there, inside) in [("small", PLAIN, false, false), ("big", big.as_str(), false, false), ("over", PLAIN, true, false), ("inside", PLAIN, false, true)] {
        let from = if inside { "phone/Pictures" } else { "pc" };
        let dir = Folder::new(&format!("no-file-{what}"), &[(&format!("{from}/trip/a.jpg"), content), (&format!("{from}/trip/a.jpg.xmp"), SPACED), (&format!("{from}/z.jpg"), SPACED), ("phone/DCIM/trip/", "")]);
        if there {
            dir.put(&[("phone/DCIM/trip/a.jpg", THEIRS)]);
        }
        let shut = |mode| std::fs::set_permissions(dir.0.join("phone/DCIM/trip"), std::fs::Permissions::from_mode(mode)).unwrap();
        shut(0o555);
        let (location, phone, base) = virtual_phone(&dir, &format!("file-{what}"), 1 << 30);
        let (op, own) = if inside { (phone.clone(), "Internal storage/Pictures/") } else { (store_of(&dir.0.join("pc")), "") };
        let clip = Clip { op, base: if inside { base.clone() } else { PC.into() }, paths: ["trip/", "z.jpg"].map(|n| format!("{own}{n}")).to_vec(), cut: !inside, text: String::new() };
        let (runtime, p) = (rt(), Progress::default());
        let (gone, r) = runtime.block_on(run(&clip, &phone, &base, "Internal storage/DCIM/", &HashMap::new(), &p));
        // A save over it says its name, not the hidden one it is written under.
        if there {
            let saved = runtime.block_on(crate::replace::replace(&phone, "Internal storage/DCIM/trip/a.jpg", SPACED.into(), Deletion::Permanent));
            assert_eq!(saved, Err((crate::mtp::UNEXPLAINED, "a.jpg".to_string())));
        }
        drop((clip, phone, runtime));
        mtp_rs::virtual_device::unregister_virtual_device(location);
        shut(0o755);
        let failed: Vec<_> = p.failed.lock().unwrap().iter().map(|(path, e)| (path.clone(), e.0)).collect();
        let out = [("a.jpg", crate::mtp::UNEXPLAINED), ("a.jpg.xmp", crate::mtp::UNEXPLAINED)].map(|(n, id)| (format!("{own}trip/{n}"), id));
        assert_eq!((r, failed), (Ok(()), out.to_vec()), "{what}");
        assert_eq!(gone, if inside { Vec::new() } else { names(&["z.jpg"]) }, "{what}");
        assert_eq!(std::fs::read_to_string(dir.0.join(from).join("trip/a.jpg")).unwrap(), content, "{what}: the original");
        let on_phone: &[(&str, &str)] = if there { &[("trip/a.jpg", THEIRS), ("z.jpg", SPACED)] } else { &[("trip/", ""), ("z.jpg", SPACED)] };
        assert_eq!(dir.holds("phone/DCIM"), files(on_phone), "{what}: on the phone");
        at_its_end(&p, 1, what);
    }
}

/// The bar comes to its end with files left out (24/12), new there or in a folder that merges: a
/// photo whose name the phone does not take, with its sidecar, one alike in a folder, and one that
/// cannot be read. They stayed in the total, and the bar stopped short of it.
#[test]
fn the_bar_comes_to_its_end_past_the_files_left_out() {
    use std::os::unix::fs::PermissionsExt;
    crate::test_skip::as_a_user();
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let long = "b".repeat(251);
    let (photo, side, inside) = (format!("{long}.jpg"), format!("{long}.xmp"), format!("trip/{long}.jpg"));
    for merge in [false, true] {
        let what = format!("bar-{merge}");
        let put = [&photo, &side, &inside, "trip/shut.jpg", "trip/y.jpg", "z.jpg"].map(|n| (format!("pc/{n}"), PLAIN));
        let dir = Folder::new(&what, &put.each_ref().map(|(path, content)| (path.as_str(), *content)));
        dir.put(&[(if merge { "phone/DCIM/trip/" } else { "phone/DCIM/" }, "")]);
        std::fs::set_permissions(dir.0.join("pc/trip/shut.jpg"), std::fs::Permissions::from_mode(0o000)).unwrap();
        let (location, phone, base) = virtual_phone(&dir, &what, 1 << 30);
        let clip = Clip { op: store_of(&dir.0.join("pc")), base: PC.into(), paths: names(&[&photo, "trip/", "z.jpg"]), cut: false, text: String::new() };
        let (runtime, p) = (rt(), Progress::default());
        let (_, r) = runtime.block_on(run(&clip, &phone, &base, "Internal storage/DCIM/", &HashMap::new(), &p));
        drop((phone, runtime));
        mtp_rs::virtual_device::unregister_virtual_device(location);
        assert_eq!((r, p.refused.lock().unwrap().clone()), (Ok(()), names(&[&photo, &inside])), "{what}");
        assert_eq!(p.failed.lock().unwrap().iter().map(|f| f.0.clone()).collect::<Vec<_>>(), ["trip/shut.jpg"], "{what}");
        assert_eq!(p.done.load(Ordering::Relaxed), 2 * PLAIN.len() as u64, "{what}: bytes said copied");
        at_its_end(&p, 2, &what);
    }
}

/// The folder `album/` of a disk of this computer, with `foto.jpg ` (`spaced`) and, with `plain`,
/// `foto.jpg`, pasted into another disk of it (two places: a copy, never a rename), or with
/// `same` into `to/` of its own disk: how it ended, what arrived, and what the folder holds after.
fn from_disk(plain: Option<&str>, spaced: &str, cut: bool, same: bool) -> Pasted<Held> {
    let what = format!("{}-{}-{cut}-{same}", plain.is_some(), spaced.len());
    let from = Folder::new(&format!("disk-{what}"), &[("album/foto.jpg ", spaced), ("to/", "")]);
    if let Some(plain) = plain {
        from.put(&[("album/foto.jpg", plain)]);
    }
    let to = Folder::new(&format!("disk-to-{what}"), &[]);
    let (to_store, to_base, to_dir) = if same { (from.store(), PC, "to/") } else { (to.store(), "test-end-space-other://", "") };
    let (asked, r, refused) = rt().block_on(paste((&from.store(), PC), &["album/"], cut, (&to_store, to_base), to_dir));
    let arrived = if same { from.holds("to") } else { to.holds("") };
    (asked, r, arrived, from.holds("album"), refused)
}

/// `album/foto.jpg ` of this computer, with `both` beside `foto.jpg`, pasted (as a folder's copy
/// pastes each file: the fake server makes no folder) into `/loop/` of the fake FTP server: how it
/// ended, what the server received (path, content), and what the folder holds after.
fn to_ftp(both: bool, cut: bool) -> Pasted<Held> {
    let from = Folder::new(&format!("to-ftp-{both}-{cut}"), &[("album/foto.jpg ", SPACED)]);
    if both {
        from.put(&[("album/foto.jpg", PLAIN)]);
    }
    let (target, seen) = crate::ftp::tests::fake::start();
    let server = Store::Ftp(crate::ftp::Server::shared(target));
    let (asked, r, refused) = rt().block_on(paste((&from.store(), PC), &["album/foto.jpg "], cut, (&server, "ftp://test-end-space/"), "loop/"));
    let mut sent: Vec<(String, String)> = seen.stored.lock().unwrap().iter().map(|(p, c)| (p.clone(), String::from_utf8_lossy(c).into_owned())).collect();
    sent.sort();
    (asked, r, sent, from.holds("album"), refused)
}

/// What one request about `d/foto.jpg ` of this computer, beside `d/foto.jpg`, did: its answer,
/// and what `d/` holds after.
fn asked_of_the_spaced<T: std::fmt::Debug>(what: &str, ask: impl AsyncFnOnce(Store) -> T) -> (T, Held) {
    let dir = Folder::new(what, &[("d/foto.jpg", PLAIN), ("d/foto.jpg ", SPACED)]);
    let answer = rt().block_on(ask(dir.store()));
    (answer, dir.holds("d"))
}

/// A name that ends with a space comes whole from an FTP server (MLSD and LIST), and is read as
/// itself there; the grid does not show it, on a server or on this computer (`jpg ` is no
/// extension of a picture): it is never chosen alone, it travels with its folder.
#[test]
fn the_grid_does_not_show_it() {
    for dir in ["end-space/", "end-space-list/"] {
        assert_eq!(ftp_names(dir), (vec!["foto.jpg ".to_string()], Vec::new(), files(&[("foto.jpg ", FTP_SPACED)])), "{dir}");
    }
    let (listed, _) = asked_of_the_spaced("listed", async |op| {
        let l = op.list("d/").await.unwrap();
        (l.files.into_iter().map(|f| f.path).collect::<Vec<_>>(), l.unseen)
    });
    assert_eq!(listed, (vec!["d/foto.jpg".to_string()], vec!["foto.jpg ".to_string()]));
}

/// A folder copied from an FTP server: `foto.jpg ` arrives as itself. Its content arrived as `foto.jpg`,
/// beside an empty `foto.jpg `, then (0.80.0) it was left out.
#[test]
fn a_folder_copied_from_ftp_brings_it() {
    assert_eq!(from_ftp("end-space/", false, &[]), (0, Ok(()), files(&[("end-space/foto.jpg ", FTP_SPACED)]), names(&["foto.jpg "]), Vec::new()));
}

/// The same from a server with LIST only, moved: it leaves the server.
#[test]
fn a_folder_moved_from_ftp_with_list_only_brings_it() {
    assert_eq!(from_ftp("end-space-list/", true, &[]), (0, Ok(()), files(&[("end-space-list/foto.jpg ", FTP_SPACED)]), Vec::new(), Vec::new()));
}

/// A folder from an FTP server merged into one of this computer that holds `foto.jpg`, copied and
/// moved: that photo stays as it is, the other beside it. It was written over, not sent to the trash,
/// and nothing said it.
#[test]
fn a_folder_merged_from_ftp_never_writes_over_the_other_name() {
    let there = [("to/end-space/foto.jpg", THEIRS)];
    let after = |left: &[&str]| (1, Ok(()), files(&[("end-space/foto.jpg", THEIRS), ("end-space/foto.jpg ", FTP_SPACED)]), names(left), Vec::new());
    assert_eq!([false, true].map(|cut| from_ftp("end-space/", cut, &there)), [after(&["foto.jpg "]), after(&[])]);
}

/// A folder of an FTP server with `foto.jpg` and `foto.jpg `, two photos, moved to this computer: both
/// arrive, each as itself. One photo was left of the two.
#[test]
fn a_folder_moved_from_ftp_with_both_names_loses_none() {
    let both = files(&[("end-space-two/foto.jpg", FTP_PLAIN), ("end-space-two/foto.jpg ", FTP_SPACED)]);
    assert_eq!(from_ftp("end-space-two/", true, &[]), (0, Ok(()), both, Vec::new(), Vec::new()));
}

/// `foto.jpg ` of an SFTP server, copied and moved to a folder of this computer that holds
/// `foto.jpg`: that one stays as it is, the other beside it.
#[test]
fn a_file_from_sftp_never_writes_over_the_other_name() {
    let after = |left: &[&str]| (0, Ok(()), files(&[("foto.jpg", THEIRS), ("foto.jpg ", SPACED)]), names(left), Vec::new());
    assert_eq!([false, true].map(from_sftp), [after(&["foto.jpg "]), after(&[])]);
}

/// A folder of a phone with both names, copied and moved to this computer: both arrive, each as
/// itself. Moved, the photo `foto.jpg` was nowhere.
#[test]
fn a_folder_from_a_phone_with_both_names_loses_none() {
    let both = files(&[("album/foto.jpg", PLAIN), ("album/foto.jpg ", SPACED)]);
    assert_eq!([false, true].map(from_phone), [(0, Ok(()), both.clone(), both.clone(), Vec::new()), (0, Ok(()), both, Vec::new(), Vec::new())]);
}

/// A folder of this computer with both names, copied and moved to another disk of it: both arrive
/// whole. `foto.jpg ` was read as `foto.jpg`: the shorter of the two, it cut the copy of `foto.jpg`; the
/// longer, its failed copy removed it; and moved, its original went.
#[test]
fn a_folder_of_a_disk_with_both_names_loses_none() {
    // Made up, longer than `PLAIN`.
    const LONGER: &str = "the photo named with the space, the longer of the two by far";
    for spaced in [SPACED, LONGER] {
        let arrived = files(&[("album/foto.jpg", PLAIN), ("album/foto.jpg ", spaced)]);
        let here = files(&[("foto.jpg", PLAIN), ("foto.jpg ", spaced)]);
        assert_eq!([false, true].map(|cut| from_disk(Some(PLAIN), spaced, cut, false)), [(0, Ok(()), arrived.clone(), here, Vec::new()), (0, Ok(()), arrived, Vec::new(), Vec::new())]);
    }
}

/// A folder of this computer with `foto.jpg ` alone, copied and moved to another disk; one of more than a
/// piece of a read arrives whole too.
#[test]
fn a_folder_of_a_disk_with_the_spaced_one_alone_goes_whole() {
    for spaced in [SPACED.to_string(), "made up ".repeat(1 << 20)] {
        let (arrived, here) = (files(&[("album/foto.jpg ", &spaced)]), files(&[("foto.jpg ", &spaced)]));
        let expected = [(0, Ok(()), arrived.clone(), here, Vec::new()), (0, Ok(()), arrived, Vec::new(), Vec::new())];
        assert!([false, true].map(|cut| from_disk(None, &spaced, cut, false)) == expected, "{} bytes", spaced.len());
    }
}

/// Under gvfs (here a folder of this computer under a made-up mount) what is asked is a phone or a server
/// through the file manager: as before, `foto.jpg ` is left out, copied to it and from it, and `foto.jpg`
/// stays as it is.
#[test]
fn under_gvfs_it_is_left_out() {
    const MOUNT: &str = "gvfs/ftp:host=made-up/";
    let spaced = format!("{MOUNT}album/foto.jpg ");
    let under = Folder::new("gvfs", &[(&format!("{MOUNT}foto.jpg"), THEIRS), (&spaced, SPACED), ("pc/foto.jpg ", SPACED), ("to/", "")]);
    let (op, before) = (under.store(), under.holds(""));
    for (src, to) in [(spaced.as_str(), "to/"), ("pc/foto.jpg ", MOUNT)] {
        let pasted = rt().block_on(paste((&op, PC), &[src], true, (&op, "test-end-space-other://"), to));
        assert_eq!((pasted, under.holds("")), ((0, Ok(()), names(&[src])), before.clone()));
    }
    let asked = rt().block_on(async { (text(op.read(&spaced).await), op.delete(&spaced, Deletion::Permanent).await) });
    assert_eq!((asked, under.holds("")), ((bad(), bad()), before));
}

/// The other blanks `opendal` drops at the end of a name (the space that does not break, the
/// Japanese one, a tab) stay, and so does what it does not touch: a blank at the end of a folder's name in the
/// middle of the path, and one in front of a name below it. Moved to another disk.
#[test]
fn the_other_blanks_and_those_in_the_middle() {
    for blank in ["\u{a0}", "\u{3000}", "\t"] {
        let (from, to) = (Folder::new(&format!("blank-{}", blank.escape_unicode()), &[]), Folder::new("blank-to", &[]));
        let (odd, middle, front) = (format!("album/foto.jpg{blank}"), format!("trip{blank}/foto.jpg"), format!("trip{blank}/{blank}foto.jpg"));
        from.put(&[("album/foto.jpg", PLAIN), (&odd, SPACED), (&middle, PLAIN), (&front, SPACED)]);
        let trip = format!("trip{blank}/");
        let pasted = rt().block_on(paste((&from.store(), PC), &["album/", &trip], true, (&to.store(), "test-end-space-other://"), ""));
        assert_eq!(pasted, (0, Ok(()), Vec::new()), "{blank:?}");
        let mut arrived = files(&[("album/foto.jpg", PLAIN), (&odd, SPACED), (&middle, PLAIN), (&front, SPACED)]);
        arrived.sort();
        let mut there = to.holds("");
        there.sort();
        assert_eq!((there, from.holds("")), (arrived, Vec::new()), "{blank:?}");
    }
}

/// In `album /`, a folder whose name ends with a space, every request of this computer works.
#[test]
fn a_folder_that_ends_with_a_space_is_itself() {
    let dir = Folder::new("folder-end", &[("album /foto.jpg", SPACED), ("album/foto.jpg", PLAIN)]);
    let op = dir.store();
    rt().block_on(async {
        assert_eq!(text(op.read("album /foto.jpg").await), Ok(SPACED.to_string()));
        assert_eq!((op.size("album /foto.jpg").await, op.exists("album /foto.jpg").await), (Ok(SPACED.len() as u64), true));
        assert_eq!((op.is_dir("album /").await, op.check_dir("album /").await), (true, Ok(())));
        assert_eq!(crate::replace::write_new(&op, "album /nuova.jpg", b"new".to_vec()).await, Ok(()));
        assert_eq!(op.create_dir("album /sub /").await, Ok(()));
        assert_eq!(op.delete("album /foto.jpg", Deletion::Permanent).await, Ok(()));
    });
    assert_eq!(dir.holds(""), files(&[("album/foto.jpg", PLAIN), ("album /nuova.jpg", "new"), ("album /sub /", "")]));
}

/// Moved by a rename that cannot be made (`/dev/shm`, another disk of one place, `/`), so copied:
/// the file and the folder that hold the name go, and `foto.jpg` there is not written over.
#[cfg(target_os = "linux")]
#[test]
fn a_move_whose_rename_fails_brings_it() {
    use std::os::unix::fs::MetadataExt;
    let to = Folder::new("rename-to", &[("foto.jpg", THEIRS)]);
    let from = Folder(PathBuf::from(format!("/dev/shm/eyecansee-end-space-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&from.0);
    let dev = |p: &Path| std::fs::metadata(p).unwrap().dev();
    if std::fs::create_dir_all(&from.0).is_err() || dev(&from.0) == dev(&to.0) {
        crate::test_skip::skip("no second disk (/dev/shm)");
        return;
    }
    from.put(&[("album/foto.jpg", PLAIN), ("album/foto.jpg ", SPACED), ("foto.jpg ", SPACED)]);
    let (op, rel) = (store_of(Path::new("/")), |p: &Path| p.to_str().unwrap().trim_start_matches('/').to_string());
    let [album, file] = ["album/", "foto.jpg "].map(|n| format!("{}/{n}", rel(&from.0)));
    let pasted = rt().block_on(paste((&op, PC), &[&album, &file], true, (&op, PC), &format!("{}/", rel(&to.0))));
    assert_eq!(pasted, (0, Ok(()), Vec::new()));
    let arrived = files(&[("album/foto.jpg", PLAIN), ("album/foto.jpg ", SPACED), ("foto.jpg", THEIRS), ("foto.jpg ", SPACED)]);
    assert_eq!((from.holds(""), to.holds("")), (Vec::new(), arrived));
}

/// On one disk a move is a rename by `std::fs`: both names arrive as they are.
#[test]
fn a_folder_moved_on_one_disk_keeps_both_names() {
    let both = files(&[("album/foto.jpg", PLAIN), ("album/foto.jpg ", SPACED)]);
    assert_eq!(from_disk(Some(PLAIN), SPACED, true, true), (0, Ok(()), both, Vec::new(), Vec::new()));
}

/// `foto.jpg ` of this computer copied to an FTP server, alone and beside `foto.jpg`, then moved: it
/// arrives as itself, and `foto.jpg` stays here. The server received the content of `foto.jpg` in its
/// place, and moved, `foto.jpg` was the one that went.
#[test]
fn a_file_of_this_computer_is_not_sent_to_ftp_as_the_other() {
    let after = |here: &[(&str, &str)]| (0, Ok(()), files(&[("/loop/foto.jpg ", SPACED)]), files(here), Vec::new());
    let two = [("foto.jpg", PLAIN), ("foto.jpg ", SPACED)];
    let outcomes = [(false, false), (true, false), (true, true)].map(|(both, cut)| to_ftp(both, cut));
    assert_eq!(outcomes, [after(&two[1..]), after(&two), after(&two[..1])]);
}

fn text(r: Result<Vec<u8>, Error>) -> Result<String, Error> {
    r.map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Read whole, in part, in pieces and measured, `foto.jpg ` of this computer is itself, never `foto.jpg`;
/// looked for too, there or not. Shorter than what is asked of it, it is said so.
#[test]
fn a_file_of_this_computer_is_never_read_as_the_other() {
    let (read, _) = asked_of_the_spaced("read", async |op| {
        let (tx, mut rx) = tokio::sync::mpsc::channel(4);
        let sent = op.send_chunks("d/foto.jpg ", SPACED.len() as u64, tx, &Default::default(), &AtomicBool::new(false)).await;
        let mut got = Vec::new();
        while let Some(piece) = rx.recv().await {
            got.extend_from_slice(&piece.unwrap());
        }
        ([text(op.read("d/foto.jpg ").await), text(op.read_range("d/foto.jpg ", 4, 5).await), text(Ok(got))], sent, op.size("d/foto.jpg ").await)
    });
    assert_eq!(read, ([SPACED, "photo", SPACED].map(|t| Ok(t.to_string())), Ok(()), Ok(SPACED.len() as u64)));
    let (shorter, _) = asked_of_the_spaced("read-shorter", async |op| {
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        op.send_chunks("d/foto.jpg ", 1 + SPACED.len() as u64, tx, &Default::default(), &AtomicBool::new(false)).await
    });
    assert_eq!(shorter, Err((crate::fault::FILE_SHRANK, "foto.jpg \u{1}".to_string())));
    let (there, _) = asked_of_the_spaced("there", async |op| {
        std::fs::write(op.local_file("d/altra.jpg").unwrap(), PLAIN).unwrap();
        let gone = [op.size("d/altra.jpg ").await.unwrap_err().0, op.read("d/altra.jpg ").await.unwrap_err().0];
        ([op.exists("d/foto.jpg ").await, op.exists("d/altra.jpg ").await, op.exists("d/altra.jpg").await], gone)
    });
    assert_eq!(there, ([true, false, true], [crate::source::NOT_FOUND; 2]));
}

/// Deleted for good, `foto.jpg ` of this computer goes, alone or from the trash, and `foto.jpg` stays: it
/// was the one that went. A trash emptied with both in it goes whole.
#[test]
fn delete_for_good_never_takes_the_other() {
    let (r, left) = asked_of_the_spaced("delete-for-good", async |op| op.delete("d/foto.jpg ", Deletion::Permanent).await);
    assert_eq!((r, left), (Ok(()), files(&[("foto.jpg", PLAIN)])));
    let (plain, trashed) = (("foto.jpg", PLAIN), (".EyeCanSee-trash/foto.jpg", PLAIN));
    for (what, left) in [(".EyeCanSee-trash/foto.jpg ", files(&[trashed, plain])), (".EyeCanSee-trash/", files(&[plain]))] {
        let dir = Folder::new("delete-trash", &[("d/foto.jpg", PLAIN), ("d/.EyeCanSee-trash/foto.jpg", PLAIN), ("d/.EyeCanSee-trash/foto.jpg ", SPACED)]);
        assert_eq!(rt().block_on(dir.store().delete(&format!("d/{what}"), Deletion::Permanent)), Ok(()), "{what}");
        assert_eq!(dir.holds("d"), left, "{what}");
    }
}

/// A new file written as `foto.jpg ` (Save as…, a copy under a new name) is itself, and `foto.jpg` stays
/// as it is. Also by a caller that did not take the name first.
#[test]
fn a_new_file_is_never_written_as_the_other() {
    let dir = Folder::new("new-file", &[("d/foto.jpg", PLAIN)]);
    let op = dir.store();
    rt().block_on(async {
        assert_eq!(crate::replace::write_new(&op, "d/foto.jpg ", b"new".to_vec()).await, Ok(()));
        assert_eq!(crate::replace::write_new(&op, "d/foto.jpg ", b"another".to_vec()).await.map_err(|e| e.0), Err("error-exists"));
        assert_eq!(crate::replace::write_whole(&op, "d/altra.jpg ", b"whole".to_vec()).await, Ok(()));
    });
    assert_eq!(dir.holds("d"), files(&[("altra.jpg ", "whole"), ("foto.jpg", PLAIN), ("foto.jpg ", "new")]));
}

/// A write that fails halfway takes away what it wrote, under its own name, and only that: not `foto.jpg`,
/// nor what has the name and could not be opened (a folder, here with nothing in it).
#[test]
fn a_write_that_fails_takes_away_only_what_it_made() {
    let dir = Folder::new("write-fails", &[("d/foto.jpg", PLAIN), ("d/altra.jpg /", "")]);
    let op = dir.store();
    for name in ["foto.jpg ", "altra.jpg "] {
        let wrote = rt().block_on(async {
            let (tx, rx) = tokio::sync::mpsc::channel(2);
            tx.send(Ok(bytes::Bytes::from_static(b"half"))).await.unwrap();
            tx.send(Err(std::io::Error::other("made up"))).await.unwrap();
            drop(tx);
            op.write_chunks(&format!("d/{name}"), 8, rx).await
        });
        assert!(wrote.is_err_and(|e| e.0 != crate::source::BAD_NAME), "{name:?}");
        assert_eq!(dir.holds("d"), files(&[("altra.jpg /", ""), ("foto.jpg", PLAIN)]), "{name:?}");
    }
}

/// What goes through `std::fs` keeps the name: Rename from it, to it and onto the other one, the
/// trash folder, a folder deleted for good with it inside, a file saved over it (its new content
/// written under a hidden name, then renamed) and one written over it.
#[test]
fn renames_trash_and_saves_keep_the_name() {
    let both = |spaced: &str| files(&[("foto.jpg", PLAIN), ("foto.jpg ", spaced)]);
    let (r, left) = asked_of_the_spaced("rename", async |op| op.rename("d/foto.jpg ", "nuova.jpg").await);
    assert_eq!((r, left), (Ok("d/nuova.jpg".to_string()), files(&[("foto.jpg", PLAIN), ("nuova.jpg", SPACED)])));
    let (r, left) = asked_of_the_spaced("rename-to-spaced", async |op| op.rename("d/foto.jpg", "altra.jpg ").await);
    assert_eq!((r, left), (Ok("d/altra.jpg ".to_string()), files(&[("altra.jpg ", PLAIN), ("foto.jpg ", SPACED)])));
    let (r, left) = asked_of_the_spaced("rename-onto", async |op| op.rename("d/foto.jpg ", "foto.jpg").await);
    assert_eq!((r.map_err(|e| e.0), left), (Err("error-exists"), both(SPACED)));
    let (r, left) = asked_of_the_spaced("delete-trash-folder", async |op| op.delete("d/foto.jpg ", Deletion::TrashFolder).await);
    assert_eq!((r, left), (Ok(()), files(&[(".EyeCanSee-trash/foto.jpg ", SPACED), ("foto.jpg", PLAIN)])));
    let (r, left) = asked_of_the_spaced("delete-folder", async |op| op.delete("d/", Deletion::Permanent).await);
    assert_eq!((r, left), (Ok(()), Vec::new()));
    let (r, left) = asked_of_the_spaced("save", async |op| crate::replace::replace(&op, "d/foto.jpg ", b"saved".to_vec(), Deletion::Permanent).await);
    assert_eq!((r, left), (Ok(()), both("saved")));
    let (r, left) = asked_of_the_spaced("save-trash-folder", async |op| crate::replace::replace(&op, "d/foto.jpg ", b"saved".to_vec(), Deletion::TrashFolder).await);
    assert_eq!((r, left), (Ok(()), files(&[(".EyeCanSee-trash/foto.jpg ", SPACED), ("foto.jpg", PLAIN), ("foto.jpg ", "saved")])));
    let (r, left) = asked_of_the_spaced("write-over", async |op| crate::replace::write_whole(&op, "d/foto.jpg ", b"over".to_vec()).await);
    assert_eq!((r, left), (Ok(()), both("over")));
}

/// At the top of a place (here the folder of the test) a folder with a space in front, ` album`, beside
/// `album`: its files are read, written and deleted, never those of `album`.
#[test]
fn a_folder_with_a_space_in_front_at_the_top_is_never_the_other() {
    let top = Folder::new("top", &[(" album/a.jpg", SPACED), ("album/a.jpg", PLAIN)]);
    let op = top.store();
    let asked = rt().block_on(async { (text(op.read(" album/a.jpg").await), crate::replace::write_new(&op, " album/b.jpg", b"new".to_vec()).await, op.delete(" album/a.jpg", Deletion::Permanent).await) });
    assert_eq!((asked, top.holds("")), ((Ok(SPACED.to_string()), Ok(()), Ok(())), files(&[(" album/b.jpg", "new"), ("album/a.jpg", PLAIN)])));
}

/// A folder ` album` copied and moved to and from the top of a place that holds `album`: it arrives under
/// its name. Moved on its own disk, a rename, too.
#[test]
fn a_folder_with_a_space_in_front_goes_to_the_top() {
    for (src, to_dir, arrived) in [(" album/", "", " album/c.jpg"), (" album/", "album/", "album/ album/c.jpg"), ("sub/ album/", "", " album/c.jpg")] {
        for cut in [false, true] {
            let from = Folder::new("top-from", &[(&format!("{src}c.jpg"), SPACED)]);
            let to = Folder::new("top-to", &[("album/c.jpg", THEIRS)]);
            let pasted = rt().block_on(paste((&from.store(), PC), &[src], cut, (&to.store(), "test-end-space-other://"), to_dir));
            assert_eq!(pasted, (0, Ok(()), Vec::new()), "{src:?} into {to_dir:?}");
            let mut there = files(&[(arrived, SPACED), ("album/c.jpg", THEIRS)]);
            there.sort();
            assert_eq!((from.0.join(src).exists(), to.holds("")), (!cut, there), "{src:?} into {to_dir:?}, cut {cut}");
        }
    }
    let from = Folder::new("top-from", &[(" album/c.jpg", SPACED), ("other/", "")]);
    let pasted = rt().block_on(paste((&from.store(), PC), &[" album/"], true, (&from.store(), PC), "other/"));
    assert_eq!((pasted, from.holds("other")), ((0, Ok(()), Vec::new()), files(&[(" album/c.jpg", SPACED)])));
}

/// D322 (24/12): items of this computer whose name ends with a dot, pasted to the virtual phone,
/// alone, as a folder, and inside a folder next to others: left out, a folder with all it holds,
/// nothing of them asked of the phone; the others arrive, and the end of the paste names them.
/// In a move they stay where they were, and so does the whole folder that holds one (as with
/// every name left out, `left_below`); the others go. A memory card drops the dot and wrote them
/// over the items named without it (Redmi Note 9 Pro).
#[test]
fn names_that_end_with_a_dot_are_not_pasted_to_a_phone() {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let ours = [("g.jpg.", "one"), ("album./e.jpg", "two"), ("trip/a.jpg.", "three"), ("trip/b.jpg", "four"), ("trip/sub./c.jpg", "five"), ("trip/ok/d.jpg", "six"), ("h.jpg", "seven")];
    for cut in [false, true] {
        let all: Vec<(String, &str)> = ours.iter().map(|(path, content)| (format!("pc/{path}"), *content)).collect();
        let all: Vec<(&str, &str)> = all.iter().map(|(path, content)| (path.as_str(), *content)).collect();
        let dir = Folder::new(&format!("dots-to-phone-{cut}"), &all);
        dir.put(&[("phone/DCIM/", "")]);
        // A made-up serial.
        let serial = format!("eyecansee-test-phone-dots-{}-{cut}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: dir.0.join("phone"), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (asked, r, mut refused) = rt.block_on(paste((&store_of(&dir.0.join("pc")), PC), &["g.jpg.", "album./", "trip/", "h.jpg"], cut, (&phone, &format!("mtp://{serial}/")), "Internal storage/DCIM/"));
        let (on_phone, on_pc) = (dir.holds("phone/DCIM"), dir.holds("pc"));
        drop((phone, rt));
        unregister_virtual_device(device.location_id);
        refused.sort();
        assert_eq!((asked, r, refused), (0, Ok(()), names(&["album./", "g.jpg.", "trip/a.jpg.", "trip/sub./", "trip/sub./c.jpg"])), "cut {cut}");
        assert_eq!(on_phone, files(&[("h.jpg", "seven"), ("trip/b.jpg", "four"), ("trip/ok/d.jpg", "six")]), "cut {cut}: on the phone");
        let mut left = files(&ours);
        left.retain(|(path, _)| !(cut && path == "h.jpg"));
        left.sort();
        assert_eq!(on_pc, left, "cut {cut}: on this computer");
    }
}

/// D322: a file the phone already has under a name that ends with a dot (its own storage holds
/// them) is not pasted into another folder of the phone, copied or moved: left out and named at
/// the end, it stays where it was, whole; the file chosen with it goes. Copied to this computer,
/// it arrives under its name.
#[test]
fn a_name_that_ends_with_a_dot_is_not_pasted_inside_the_phone() {
    use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};
    let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for cut in [false, true] {
        let dir = Folder::new(&format!("dots-in-phone-{cut}"), &[("phone/DCIM/a/old.jpg.", "one"), ("phone/DCIM/a/ok.jpg", "two"), ("phone/DCIM/b/", "")]);
        // A made-up serial.
        let serial = format!("eyecansee-test-phone-dots-in-{}-{cut}", std::process::id());
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: dir.0.join("phone"), read_only: false };
        let config = VirtualDeviceConfig { serial: serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        let device = register_virtual_device(&config);
        let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)));
        let base = format!("mtp://{serial}/");
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let chosen = ["Internal storage/DCIM/a/old.jpg.", "Internal storage/DCIM/a/ok.jpg"];
        let (asked, r, refused) = rt.block_on(paste((&phone, &base), &chosen, cut, (&phone, &base), "Internal storage/DCIM/b/"));
        dir.put(&[("pc/to/", "")]);
        let away = rt.block_on(paste((&phone, &base), &chosen[..1], false, (&store_of(&dir.0.join("pc")), PC), "to/"));
        assert_eq!((away, dir.holds("pc")), ((0, Ok(()), Vec::new()), files(&[("to/old.jpg.", "one")])), "cut {cut}: copied to this computer");
        let on_phone = dir.holds("phone/DCIM");
        drop((phone, rt));
        unregister_virtual_device(device.location_id);
        assert_eq!((asked, r, refused), (0, Ok(()), names(&chosen[..1])), "cut {cut}");
        let held: &[(&str, &str)] = if cut { &[("a/old.jpg.", "one"), ("b/ok.jpg", "two")] } else { &[("a/ok.jpg", "two"), ("a/old.jpg.", "one"), ("b/ok.jpg", "two")] };
        assert_eq!(on_phone, files(held), "cut {cut}: on the phone");
    }
}
