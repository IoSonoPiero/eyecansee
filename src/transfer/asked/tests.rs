//! A file changed between the answer Replace and its turn in the paste, on each kind of place. On
//! mtp-rs's virtual phone, on the servers of `ftp::tests::fake` and `sftp::tests::fake`, on folders of
//! this computer. Every name and every content is made up.

use std::path::{Path, PathBuf};

use crate::replaced::Replaced;
use crate::source::{Deletion, TRASH_DIR};
use crate::transfer::*;

const OURS: &[u8] = b"made up: the file pasted";
const BEFORE: &[u8] = b"made up: there as the user answered";
const AFTER: &[u8] = b"made up: there, and written again after the answer";
const CHANGED: &str = "save-changed-meanwhile";

fn folder(what: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("eyecansee-asked-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `bytes` in the file `path`, its folder made.
fn write(path: PathBuf, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn disk(dir: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap())
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

/// `path` of `op` copied or moved into `dir` of `to` with Replace, `change` run at the turn of each file
/// with where it goes: where the files not replaced were to go, each with why.
async fn pasted((op, base, path, cut): (&Store, &str, &str, bool), (to, to_base, dir): (&Store, &str, &str), replaced: Replaced, change: impl FnMut(&str) + 'static) -> Vec<(String, &'static str)> {
    let clip = Clip { op: op.clone(), base: base.into(), paths: vec![path.into()], cut, text: String::new() };
    let p = Progress { replaced, ..Default::default() };
    super::TURN.with(|turn| *turn.borrow_mut() = Some(Box::new(change)));
    let (_, r) = run(&clip, to, to_base, dir, &HashMap::new(), &p).await;
    super::TURN.with(|turn| *turn.borrow_mut() = None);
    r.unwrap_or_else(|e| panic!("{path} into {dir}: {e:?}"));
    p.not_replaced.into_inner().unwrap().into_iter().map(|(_, dest, e)| (dest, e.0)).collect()
}

/// `path` of `op` copied or moved into `dir` of `to`, as the app does it: the question, `change` while it is open, then
/// the answer Replace. As `pasted`.
async fn answered_after((op, base, path, cut): (&Store, &str, &str, bool), (to, to_base, dir): (&Store, &str, &str), replaced: Replaced, change: impl FnOnce()) -> Vec<(String, &'static str)> {
    let clip = Clip { op: op.clone(), base: base.into(), paths: vec![path.into()], cut, text: String::new() };
    let (found, question) = question(&clip, to, to_base, dir).await.unwrap();
    assert_eq!(found.len(), 1, "{path} into {dir}: asked about");
    change();
    let p = Progress { replaced, question, ..Default::default() };
    let (_, r) = run(&clip, to, to_base, dir, &HashMap::from([(path.to_string(), Choice::Replace)]), &p).await;
    r.unwrap_or_else(|e| panic!("{path} into {dir}: {e:?}"));
    p.not_replaced.into_inner().unwrap().into_iter().map(|(_, dest, e)| (dest, e.0)).collect()
}

/// INCSOSDOM on a phone: the file there changed while the question is open stays, copied or moved over, from this
/// computer or from the phone; one left alone is replaced.
#[test]
fn incsosdom_on_a_phone() {
    use Meanwhile::*;
    let mut v = Virtual::new("question");
    let cases: Vec<_> = [("pc", false), ("pc", true), ("phone/DCIM", true)].into_iter().flat_map(|(from, cut)| [Nothing, Written, AsLong].map(|m| (from, cut, m))).collect();
    for (n, (from, ..)) in cases.iter().enumerate() {
        write(v.root.join(from).join(format!("{n}.jpg")), OURS);
        write(v.root.join(format!("phone/Pictures/{n}.jpg")), BEFORE);
    }
    let (phone, pc, rt) = (v.open(), disk(&v.root.join("pc")), rt());
    for (n, (from, cut, meanwhile)) in cases.into_iter().enumerate() {
        let (case, name) = (format!("from {from}, cut {cut}, {meanwhile:?}"), format!("{n}.jpg"));
        let file = v.root.join("phone/Pictures").join(&name);
        let now = [OURS.to_vec(), AFTER.to_vec(), BEFORE.to_ascii_uppercase()][meanwhile as usize].clone();
        let change = || {
            if meanwhile != Nothing {
                std::fs::write(&file, &now).unwrap();
                crate::source::set_modified(&file, std::time::SystemTime::now() + std::time::Duration::from_secs(100)).unwrap();
            }
        };
        let source = match from {
            "pc" => (&pc, "test-pc://", name.clone()),
            _ => (&phone, "mtp://test/", format!("Internal storage/DCIM/{name}")),
        };
        let kept = rt.block_on(answered_after((source.0, source.1, &source.2, cut), (&phone, "mtp://test/", "Internal storage/Pictures/"), Replaced::Trash, change));
        let original = v.read(&format!("{from}/{name}")).is_some();
        let told = if meanwhile == Nothing { Vec::new() } else { vec![(format!("Internal storage/Pictures/{name}"), CHANGED)] };
        assert_eq!((kept, std::fs::read(&file).unwrap(), original), (told, now, !cut || meanwhile != Nothing), "{case}");
    }
}

/// INCSOSDOM on an FTP server: with MLSD, whose dates tell a file as long as it was. Nothing is asked of each file for
/// it: of `a.jpg` only whether capitals count there, as before.
#[test]
fn incsosdom_on_ftp() {
    use crate::ftp::tests::fake;
    let dir = folder("question-ftp");
    write(dir.join("pc/a.jpg"), OURS);
    let (target, seen) = fake::start();
    let (server, pc, rt) = (Store::Ftp(crate::ftp::Server::shared(target)), disk(&dir.join("pc")), rt());
    let to = |dir| (&server, "ftp://test/", dir);
    let asked = || {
        let asked = std::mem::take(&mut *seen.asked.lock().unwrap());
        assert_eq!(asked, ["SIZE /loop/a.jpg", "SIZE /loop/A.JPG"], "asked with the question");
    };
    assert_eq!(rt.block_on(answered_after((&pc, "test-pc://", "a.jpg", false), to("loop/"), Replaced::Trash, asked)), []);
    assert_eq!(rt.block_on(server.read("loop/a.jpg")).unwrap(), OURS, "left alone, not replaced");
    *seen.disk.lock().unwrap() = Some(dir.join("server"));
    seen.disk_dated.store(true, Ordering::SeqCst);
    for after in [AFTER.to_vec(), BEFORE.to_ascii_uppercase()] {
        for cut in [false, true] {
            let file = dir.join("server/a.jpg");
            write(file.clone(), BEFORE);
            let change = || {
                std::fs::write(&file, &after).unwrap();
                crate::source::set_modified(&file, std::time::SystemTime::now() + std::time::Duration::from_secs(100)).unwrap();
            };
            let kept = rt.block_on(answered_after((&pc, "test-pc://", "a.jpg", cut), to("disk/"), Replaced::Trash, change));
            assert_eq!((kept, std::fs::read(&file).unwrap()), (vec![("disk/a.jpg".to_string(), CHANGED)], after.clone()), "cut {cut}");
            assert!(dir.join("pc/a.jpg").is_file(), "cut {cut}: the original");
        }
    }
    let sent: Vec<_> = seen.stors.lock().unwrap().iter().filter(|s| s.contains("/disk/")).cloned().collect();
    assert!(sent.is_empty(), "sent for nothing: {sent:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// INCSOSDOM on an SFTP server, where the file has another date, as long as it was.
#[test]
fn incsosdom_on_sftp() {
    let dir = folder("question-sftp");
    for (from, cut, changed) in [("pc", false, false), ("pc", false, true), ("pc", true, true), ("server", true, false), ("server", true, true)] {
        let case = format!("from {from}, cut {cut}, changed {changed}");
        write(dir.join("b.jpg"), OURS);
        rt().block_on(async {
            let (server, world) = crate::sftp::tests::fake::start(&[]).await;
            world.trash.store(true, Ordering::SeqCst);
            let (server, pc) = (Store::Sftp(server), disk(&dir));
            let on_server = format!("up/{TRASH_DIR}/b.jpg");
            server.write_chunks("up/b.jpg", BEFORE.len() as u64, crate::replace::whole(BEFORE)).await.unwrap();
            server.write_chunks(&on_server, OURS.len() as u64, crate::replace::whole(OURS)).await.unwrap();
            let source = if from == "pc" { (&pc, "test-pc://", "b.jpg", cut) } else { (&server, "sftp://test/", on_server.as_str(), cut) };
            let change = || {
                if changed {
                    world.dates.lock().unwrap().insert("/up/b.jpg".into(), 1_700_000_100);
                }
            };
            let kept = answered_after(source, (&server, "sftp://test/", "up/"), Replaced::Trash, change).await;
            let (there, original) = (world.wrote("b.jpg").unwrap_or_default(), source.0.exists(source.2).await);
            let (told, now) = if changed { (vec![("up/b.jpg".to_string(), CHANGED)], BEFORE) } else { (Vec::new(), OURS) };
            assert_eq!((kept, there, original), (told, now.to_vec(), !cut || changed), "{case}");
        });
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// INCSOSDOM on this computer: deleted for good, the file changed while the question is open stays, and so the `.xmp`
/// that was there, its photo replaced; where there is a trash it goes there, as any other replaced.
#[test]
fn incsosdom_on_this_computer() {
    let dir = folder("question-disk");
    let op = disk(&dir);
    for (how, changed, stays) in [(Replaced::Deleted, "a.jpg", true), (Replaced::Deleted, "a.xmp", true), (Replaced::Into(Deletion::TrashFolder), "a.jpg", false)] {
        let case = format!("{how:?}, {changed}");
        let _ = std::fs::remove_dir_all(dir.join("to"));
        for name in ["a.jpg", "a.xmp"] {
            write(dir.join("from").join(name), OURS);
            write(dir.join("to").join(name), BEFORE);
        }
        let file = dir.join("to").join(changed);
        let kept = rt().block_on(answered_after((&op, "x", "from/a.jpg", false), (&op, "x", "to/"), how, || std::fs::write(&file, AFTER).unwrap()));
        let (told, now) = if stays { (vec![(format!("to/{changed}"), CHANGED)], AFTER) } else { (Vec::new(), OURS) };
        assert_eq!((kept, std::fs::read(&file).unwrap()), (told, now.to_vec()), "{case}");
        if changed == "a.xmp" {
            assert_eq!(std::fs::read(dir.join("to/a.jpg")).unwrap(), OURS, "{case}: the photo");
        }
        if !stays {
            assert_eq!(std::fs::read(dir.join("to").join(TRASH_DIR).join(changed)).unwrap(), AFTER, "{case}: in the trash");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// What happens to the file there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Meanwhile {
    Nothing,
    /// Other bytes, of another length.
    Written,
    /// Other bytes, as many, later.
    AsLong,
    /// The phone has it as another object.
    Another,
}

/// A phone with a folder of this computer as its storage; only one at a time, as in every test of it.
struct Virtual {
    root: PathBuf,
    serial: String,
    location: u64,
    _one: std::sync::MutexGuard<'static, ()>,
}

impl Virtual {
    fn new(what: &str) -> Self {
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = folder(what);
        for dir in ["phone/DCIM", "phone/Pictures", "pc"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        Virtual { root, serial: format!("eyecansee-test-asked-{what}-{}", std::process::id()), location: 0, _one }
    }

    /// Plugged in, with the files written before.
    fn open(&mut self) -> Store {
        use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device};
        let storage = VirtualStorageConfig { description: "Internal storage".into(), capacity: 1 << 30, backing_dir: self.root.join("phone"), read_only: false };
        let config = VirtualDeviceConfig { serial: self.serial.clone(), storages: vec![storage], watch_backing_dirs: false, event_poll_interval: std::time::Duration::from_millis(50), ..Default::default() };
        self.location = register_virtual_device(&config).location_id;
        Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&self.serial)))
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(path)).ok()
    }
}

impl Drop for Virtual {
    fn drop(&mut self) {
        mtp_rs::virtual_device::unregister_virtual_device(self.location);
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// On a phone: a file of this computer or of the phone itself, copied or moved.
#[test]
fn incsos_on_a_phone() {
    use Meanwhile::*;
    let mut v = Virtual::new("phone");
    let cases: Vec<_> = ["pc", "phone/DCIM"].into_iter().flat_map(|from| [false, true].map(|cut| (from, cut))).flat_map(|(from, cut)| [Nothing, Written, AsLong, Another].map(|m| (from, cut, m))).collect();
    for (n, (from, ..)) in cases.iter().enumerate() {
        write(v.root.join(from).join(format!("{n}.jpg")), OURS);
        write(v.root.join(format!("phone/Pictures/{n}.jpg")), BEFORE);
    }
    let (phone, pc, rt) = (v.open(), disk(&v.root.join("pc")), rt());
    for (n, (from, cut, meanwhile)) in cases.into_iter().enumerate() {
        let (case, name) = (format!("from {from}, cut {cut}, {meanwhile:?}"), format!("{n}.jpg"));
        let (file, serial, rel) = (v.root.join("phone/Pictures").join(&name), v.serial.clone(), format!("Pictures/{name}"));
        let change = move |_: &str| match meanwhile {
            Nothing => {}
            AsLong => {
                std::fs::write(&file, BEFORE.to_ascii_uppercase()).unwrap();
                crate::source::set_modified(&file, std::time::SystemTime::now() + std::time::Duration::from_secs(100)).unwrap();
            }
            Written | Another => {
                std::fs::write(&file, AFTER).unwrap();
                if meanwhile == Another {
                    mtp_rs::virtual_device::rekey_virtual_object(&serial, Path::new(&rel)).unwrap();
                }
            }
        };
        let source = match from {
            "pc" => (&pc, "test-pc://", name.clone()),
            _ => (&phone, "mtp://test/", format!("Internal storage/DCIM/{name}")),
        };
        let kept = rt.block_on(pasted((source.0, source.1, &source.2, cut), (&phone, "mtp://test/", "Internal storage/Pictures/"), Replaced::Trash, change));
        let there = v.read(&format!("phone/Pictures/{name}")).unwrap_or_default();
        let original = v.read(&format!("{from}/{name}")).is_some();
        if meanwhile == Nothing {
            assert_eq!((kept, there, original), (Vec::new(), OURS.to_vec(), !cut), "{case}");
        } else {
            let now = if meanwhile == AsLong { BEFORE.to_ascii_uppercase() } else { AFTER.to_vec() };
            assert_eq!((kept, there, original), (vec![(format!("Internal storage/Pictures/{name}"), CHANGED)], now, true), "{case}");
        }
        let hidden: Vec<_> = std::fs::read_dir(v.root.join("phone/Pictures")).unwrap().map(|e| e.unwrap().file_name()).filter(|n| n.to_string_lossy().starts_with('.')).collect();
        assert!(hidden.is_empty(), "{case}: {hidden:?}");
    }
}

/// A folder merged into one of a phone, from this computer and from the phone itself, whose files the
/// phone moves one by one: of its files only the one changed stays, and in a move its original, with
/// the `.xmp` beside it on the phone.
#[test]
fn incsos_a_folder_merged_on_a_phone() {
    for from in ["pc", "phone/DCIM"] {
        let mut v = Virtual::new(if from == "pc" { "merge-pc" } else { "merge" });
        for name in ["a.jpg", "b.jpg", "c.jpg"] {
            write(v.root.join(from).join("album").join(name), OURS);
        }
        write(v.root.join(from).join("album/a.xmp"), b"made up");
        for name in ["a.jpg", "b.jpg"] {
            write(v.root.join("phone/Pictures/album").join(name), BEFORE);
        }
        let (phone, pc, rt) = (v.open(), disk(&v.root.join("pc")), rt());
        let file = v.root.join("phone/Pictures/album/a.jpg");
        let change = move |dest: &str| {
            if dest.ends_with("a.jpg") {
                std::fs::write(&file, AFTER).unwrap();
            }
        };
        let source = if from == "pc" { (&pc, "test-pc://", "album/", true) } else { (&phone, "mtp://test/", "Internal storage/DCIM/album/", true) };
        let kept = rt.block_on(pasted(source, (&phone, "mtp://test/", "Internal storage/Pictures/"), Replaced::Trash, change));
        assert_eq!(kept.first(), Some(&("Internal storage/Pictures/album/a.jpg".to_string(), CHANGED)), "{from}: {kept:?}");
        let there = ["a.jpg", "b.jpg", "c.jpg"].map(|name| v.read(&format!("phone/Pictures/album/{name}")).unwrap_or_default());
        assert_eq!(there, [AFTER, OURS, OURS], "{from}");
        let stayed = ["a.jpg", "b.jpg", "c.jpg"].map(|name| v.read(&format!("{from}/album/{name}")).is_some());
        assert_eq!(stayed, [true, false, false], "{from}: the originals");
        if from != "pc" {
            assert!(v.read(&format!("{from}/album/a.xmp")).is_some(), "the .xmp of a photo that stayed");
        }
    }
}

/// On an FTP server, which here gives sizes and no dates: a file of this computer copied and moved,
/// and one of the server itself.
#[test]
fn incsos_on_ftp() {
    use crate::ftp::tests::fake::{self, IN_REFUSED};
    let dir = folder("ftp");
    for (from, cut) in [("pc", false), ("pc", true), ("server", false), ("server", true)] {
        for changed in [false, true] {
            let case = format!("from {from}, cut {cut}, changed {changed}");
            write(dir.join("a.jpg"), OURS);
            let (target, seen) = fake::start();
            let (server, pc, rt) = (Store::Ftp(crate::ftp::Server::shared(target)), disk(&dir), rt());
            let on_server = format!("{IN_REFUSED}/a.jpg");
            let source = if from == "pc" { (&pc, "test-pc://", "a.jpg", cut) } else { (&server, "ftp://test/", on_server.as_str(), cut) };
            let (ours, before) = rt.block_on(async { (source.0.read(source.2).await.unwrap(), server.read("loop/a.jpg").await.unwrap()) });
            let files = seen.clone();
            let change = move |_: &str| {
                if changed {
                    files.stored.lock().unwrap().insert("/loop/a.jpg".into(), AFTER.to_vec());
                }
            };
            let kept = rt.block_on(pasted(source, (&server, "ftp://test/", "loop/"), Replaced::Trash, change));
            let there = rt.block_on(server.read("loop/a.jpg")).unwrap();
            let original = rt.block_on(source.0.exists(source.2));
            assert_ne!(ours, before);
            if changed {
                assert_eq!((kept, there, original), (vec![("loop/a.jpg".to_string(), CHANGED)], AFTER.to_vec(), true), "{case}");
            } else {
                assert_eq!((kept, there, original), (Vec::new(), ours, !cut), "{case}");
            }
            let hidden: Vec<_> = seen.stored.lock().unwrap().keys().filter(|k| k.contains("eyecansee")).cloned().collect();
            assert!(hidden.is_empty(), "{case}: {hidden:?}");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// On an SFTP server, where the file has another date, as long as it was.
#[test]
fn incsos_on_sftp() {
    let dir = folder("sftp");
    for (from, cut) in [("pc", false), ("pc", true), ("server", true)] {
        for changed in [false, true] {
            let case = format!("from {from}, cut {cut}, changed {changed}");
            write(dir.join("b.jpg"), OURS);
            rt().block_on(async {
                let (server, world) = crate::sftp::tests::fake::start(&[]).await;
                world.trash.store(true, Ordering::SeqCst);
                let (server, pc) = (Store::Sftp(server), disk(&dir));
                // In the folder of the trash, the only other one there where files are made.
                let on_server = format!("up/{TRASH_DIR}/b.jpg");
                server.write_chunks("up/b.jpg", BEFORE.len() as u64, crate::replace::whole(BEFORE)).await.unwrap();
                server.write_chunks(&on_server, OURS.len() as u64, crate::replace::whole(OURS)).await.unwrap();
                let source = if from == "pc" { (&pc, "test-pc://", "b.jpg", cut) } else { (&server, "sftp://test/", on_server.as_str(), cut) };
                let seen = world.clone();
                let change = move |_: &str| {
                    if changed {
                        seen.dates.lock().unwrap().insert("/up/b.jpg".into(), 1_700_000_100);
                    }
                };
                let kept = pasted(source, (&server, "sftp://test/", "up/"), Replaced::Trash, change).await;
                let there = world.wrote("b.jpg").unwrap_or_default();
                let original = source.0.exists(source.2).await;
                if changed {
                    assert_eq!((kept, there, original), (vec![("up/b.jpg".to_string(), CHANGED)], BEFORE.to_vec(), true), "{case}");
                } else {
                    assert_eq!((kept, there, original), (Vec::new(), OURS.to_vec(), !cut), "{case}");
                }
                assert_eq!(world.up(), [TRASH_DIR, "a.jpg", "b.jpg", "full-b.jpg"], "{case}");
            });
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// On this computer a file changed meanwhile goes to the trash as any other replaced, whole, and Undo
/// gives it back. One the trash does not take is replaced for good, and stays as the others: with
/// more names (hard links), or where the paste deletes.
#[test]
fn incsos_on_this_computer() {
    let dir = folder("disk");
    let op = disk(&dir);
    for (how, links, stays) in [(Replaced::Into(Deletion::TrashFolder), false, false), (Replaced::Into(Deletion::TrashFolder), true, true), (Replaced::Deleted, false, true)] {
        for changed in [false, true] {
            let case = format!("{how:?}, links {links}, changed {changed}");
            let _ = std::fs::remove_dir_all(dir.join("to"));
            write(dir.join("from/a.jpg"), OURS);
            write(dir.join("to/a.jpg"), BEFORE);
            if links {
                std::fs::hard_link(dir.join("to/a.jpg"), dir.join("to/b.jpg")).unwrap();
            }
            let file = dir.join("to/a.jpg");
            let change = move |_: &str| {
                if changed {
                    std::fs::write(&file, AFTER).unwrap();
                }
            };
            let kept = rt().block_on(pasted((&op, "x", "from/a.jpg", false), (&op, "x", "to/"), how, change));
            let there = std::fs::read(dir.join("to/a.jpg")).unwrap();
            if changed && stays {
                assert_eq!((kept, there), (vec![("to/a.jpg".to_string(), CHANGED)], AFTER.to_vec()), "{case}");
                let left = std::fs::read_dir(dir.join("to")).unwrap().count();
                assert_eq!(left, if links { 2 } else { 1 }, "{case}: something left");
            } else {
                assert_eq!((kept, there), (Vec::new(), OURS.to_vec()), "{case}");
            }
            if !stays {
                let gone = std::fs::read(dir.join("to").join(TRASH_DIR).join("a.jpg")).unwrap();
                assert_eq!(gone, if changed { AFTER } else { BEFORE }, "{case}: in the trash");
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// INCSOSLNK: a link that leads out of the folder is replaced itself. One made meanwhile to lead to another file, or in
/// place of a file, stays where the paste deletes for good, and goes to the trash elsewhere; what it leads to is never touched.
#[cfg(unix)]
#[test]
fn incsos_over_a_link_that_leads_out() {
    use std::os::unix::fs::symlink;
    let dir = folder("link");
    let op = disk(&dir);
    write(dir.join("out/a.jpg"), BEFORE);
    write(dir.join("out/b.jpg"), AFTER);
    write(dir.join("from/a.jpg"), OURS);
    for (how, stays) in [(Replaced::Deleted, true), (Replaced::Into(Deletion::TrashFolder), false)] {
        for (link, changed) in [(true, false), (true, true), (false, true)] {
            let case = format!("{how:?}, a link {link}, changed {changed}");
            let _ = std::fs::remove_dir_all(dir.join("to"));
            let file = dir.join("to/a.jpg");
            write(file.clone(), BEFORE);
            if link {
                std::fs::remove_file(&file).unwrap();
                symlink("../out/a.jpg", &file).unwrap();
            }
            let there = file.clone();
            let change = move |_: &str| {
                if changed {
                    std::fs::remove_file(&there).unwrap();
                    symlink("../out/b.jpg", &there).unwrap();
                }
            };
            let kept = rt().block_on(pasted((&op, "x", "from/a.jpg", false), (&op, "x", "to/"), how, change));
            let leads = |at: &Path| std::fs::read_link(at).ok();
            if changed && stays {
                assert_eq!((kept, leads(&file)), (vec![("to/a.jpg".to_string(), CHANGED)], Some("../out/b.jpg".into())), "{case}");
                assert_eq!(std::fs::read_dir(dir.join("to")).unwrap().count(), 1, "{case}: something left");
            } else {
                assert_eq!((kept, leads(&file), std::fs::read(&file).unwrap()), (Vec::new(), None, OURS.to_vec()), "{case}");
            }
            if !stays {
                let gone = leads(&dir.join("to").join(TRASH_DIR).join("a.jpg"));
                assert_eq!(gone, Some(if changed { "../out/b.jpg" } else { "../out/a.jpg" }.into()), "{case}: in the trash");
            }
            let out = ["a.jpg", "b.jpg"].map(|n| std::fs::read(dir.join("out").join(n)).unwrap());
            assert_eq!(out, [BEFORE, AFTER], "{case}: where the links lead");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Two files of the same name from two folders, both with Replace: the second takes the place of the
/// first, as ever, which no one else changed; after a file left where it is for the first, the second
/// does not take its place either.
#[test]
fn incsos_two_files_of_one_name() {
    let mut v = Virtual::new("twice");
    for name in ["a.jpg", "b.jpg"] {
        write(v.root.join("pc/one").join(name), BEFORE);
        write(v.root.join("pc/two").join(name), OURS);
        write(v.root.join("phone/Pictures").join(name), b"made up");
    }
    let (phone, pc, rt) = (v.open(), disk(&v.root.join("pc")), rt());
    for (name, changed) in [("a.jpg", false), ("b.jpg", true)] {
        let clip = Clip { op: pc.clone(), base: "test-pc://".into(), paths: ["one", "two"].map(|sub| format!("{sub}/{name}")).to_vec(), cut: false, text: String::new() };
        let (p, mut file) = (Progress::default(), changed.then(|| v.root.join("phone/Pictures").join(name)));
        super::TURN.with(|turn| *turn.borrow_mut() = Some(Box::new(move |_| file.take().into_iter().for_each(|file| std::fs::write(file, AFTER).unwrap()))));
        let (_, r) = rt.block_on(run(&clip, &phone, "mtp://test/", "Internal storage/Pictures/", &HashMap::new(), &p));
        super::TURN.with(|turn| *turn.borrow_mut() = None);
        assert_eq!(r, Ok(()));
        let there = v.read(&format!("phone/Pictures/{name}")).unwrap();
        assert_eq!((p.not_replaced.lock().unwrap().len(), &there[..]), if changed { (2, AFTER) } else { (0, OURS) }, "{name}");
    }
}
