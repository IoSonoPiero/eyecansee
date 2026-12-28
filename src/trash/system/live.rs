//! The trash of a stick shared with the desktop, on a real FAT or exFAT disk (D461): what we send there is seen
//! and put back by `gio trash`, and what `gio trash` sends we put back. And the empty file of a deletion cut
//! short, with the date the disk keeps. Only what comes from the folder of the test is ever touched.

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};

use crate::audit_family_1::own_folder;
use crate::replaced::{Away, Trash};
use crate::source::fat_names::live_gap::Disk;

fn gio_of(args: &[&str]) -> String {
    let out = Command::new("gio").arg("trash").args(args).env("LC_ALL", "C.UTF-8").output().expect("gio");
    assert!(out.status.success(), "gio trash {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// What `gio trash --list` has from `dir`: the address of each item, and its place.
fn listed(dir: &Path) -> Vec<(String, PathBuf)> {
    let lines = gio_of(&["--list"]);
    lines.lines().filter_map(|l| l.split_once('\t')).map(|(uri, place)| (uri.to_string(), PathBuf::from(place))).filter(|(_, place)| place.starts_with(dir)).collect()
}

/// A program that watches the trash, as a window of the desktop open on it does: while one does, `gio trash --list`
/// says what the desktop was told, not what the trash has. One of the test, so that it is the same whether
/// the user has the trash open or not. It ends with the test, also one that fails.
struct Watcher {
    gio: Child,
    lines: Receiver<String>,
}

impl Watcher {
    /// It watches already: it told of a file of `dir` sent to the trash, which is back there and gone.
    fn new(dir: &Path) -> Self {
        let mut gio = Command::new("gio").args(["monitor", "trash:///"]).env("LC_ALL", "C.UTF-8").stdout(Stdio::piped()).spawn().expect("gio");
        let (out, (tell, lines)) = (gio.stdout.take().unwrap(), channel());
        std::thread::spawn(move || std::io::BufReader::new(out).lines().map_while(Result::ok).try_for_each(|l| tell.send(l)));
        let (watcher, wait) = (Self { gio, lines }, crate::test_wait::Wait::new());
        // One sent before it watches is never told: another, until one is.
        for n in 0.. {
            let sentinel = dir.join(format!("sentinel-{n}.jpg"));
            std::fs::write(&sentinel, FIRST).unwrap();
            gio_of(&[sentinel.to_str().unwrap()]);
            // Also of the trash itself it says something.
            let line = || watcher.lines.recv_timeout(std::time::Duration::from_secs(1)).ok();
            let told = std::iter::from_fn(line).any(|l| l.contains("sentinel-"));
            wait.until("the sentinel listed by gio", || listed(dir).len() == 1);
            gio_of(&["--restore", &listed(dir)[0].0]);
            std::fs::remove_file(&sentinel).unwrap();
            wait.until("the sentinel no longer listed by gio", || listed(dir).is_empty());
            if told {
                break;
            }
            wait.check(|| "a line of `gio monitor`".into());
        }
        watcher
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = (self.gio.kill(), self.gio.wait());
    }
}

/// A file, one with spaces and accents, a folder and a file of a name the trash has already: sent there
/// one after the other by `send`.
struct Items {
    plain: PathBuf,
    named: PathBuf,
    album: PathBuf,
}

const FIRST: &[u8] = b"the first, made up";
const SECOND: &[u8] = b"the second of that name, made up";

impl Items {
    fn sent(dir: &Path, send: &dyn Fn(&Path)) -> Self {
        let named = dir.join("una foto è così.jpg");
        // A FAT mounted without utf8 has no accents.
        let named = if std::fs::write(&named, FIRST).is_ok() { named } else { dir.join("a photo (1).jpg") };
        println!("the name with spaces: {named:?}");
        let all = Self { plain: dir.join("x.jpg"), named, album: dir.join("an album") };
        std::fs::write(&all.named, FIRST).unwrap();
        std::fs::create_dir(&all.album).unwrap();
        std::fs::write(all.album.join("in.jpg"), FIRST).unwrap();
        std::fs::write(&all.plain, FIRST).unwrap();
        for item in [&all.plain, &all.named, &all.album] {
            send(item);
        }
        std::fs::write(&all.plain, SECOND).unwrap();
        send(&all.plain);
        assert_eq!(std::fs::read_dir(dir).unwrap().count(), 0, "still in the folder");
        all
    }

    /// All back, the first and the second `x.jpg` as `plain`.
    fn back(&self, plain: [Vec<u8>; 2]) {
        let mut plain = plain;
        plain.sort();
        assert_eq!(plain, [FIRST, SECOND]);
        assert_eq!((std::fs::read(&self.named).unwrap(), std::fs::read(self.album.join("in.jpg")).unwrap()), (FIRST.to_vec(), FIRST.to_vec()));
        for item in [&self.plain, &self.named] {
            let _ = std::fs::remove_file(item);
        }
        std::fs::remove_dir_all(&self.album).unwrap();
    }
}

/// The names of the trash of the disk, those that were there before apart.
fn names(disk: &Disk) -> Vec<PathBuf> {
    let mut all: Vec<_> = ["files", "info"].into_iter().flat_map(|d| std::fs::read_dir(disk.trash.join(d)).into_iter().flatten()).map(|f| f.unwrap().path()).collect();
    all.sort();
    all
}

#[test]
#[ignore = "needs gio and a FAT or exFAT disk mounted: EYECANSEE_FAT_DIR"]
fn the_trash_shared_with_gio_live() {
    if own_folder("trash::system::live::the_trash_shared_with_gio_live") {
        return;
    }
    let disk = Disk::of("EYECANSEE_FAT_DIR", "eyecansee-gio");
    let before = names(&disk);
    let _watcher = Watcher::new(&disk.dir);
    let wait = crate::test_wait::Wait::new();

    let items = Items::sent(&disk.dir, &|item| disk.deleted(item));
    wait.until("what we sent listed by gio", || listed(&disk.dir).len() == 4);
    let mut plain = Vec::new();
    for (uri, place) in listed(&disk.dir) {
        gio_of(&["--restore", &uri]);
        if place == items.plain {
            plain.push(std::fs::read(&place).unwrap());
            std::fs::remove_file(&place).unwrap();
        }
    }
    items.back(plain.try_into().unwrap());
    assert_eq!(names(&disk), before, "left in the trash by gio");

    let from = crate::replaced::now();
    let items = Items::sent(&disk.dir, &|item| _ = gio_of(&[item.to_str().unwrap()]));
    let to = crate::replaced::now();
    let back = |place: &Path, size: usize| {
        let away = Away::System { place: place.to_path_buf(), size: size as u64, from, to };
        crate::replaced::bring_back(&away, &Trash::read(std::iter::once(&away))).unwrap_or_else(|_| panic!("{place:?} not put back"));
    };
    let plain = [FIRST, SECOND].map(|data| {
        back(&items.plain, data.len());
        let read = std::fs::read(&items.plain).unwrap();
        std::fs::remove_file(&items.plain).unwrap();
        assert_eq!(read, data);
        read
    });
    back(&items.named, FIRST.len());
    back(&items.album, 0);
    items.back(plain);
    assert_eq!(names(&disk), before, "left in the trash by us");
    wait.until("nothing of ours listed by gio", || listed(&disk.dir).is_empty());
}

/// A deletion cut short on a FAT disk before the empty file goes: opening the folder takes that away, with the
/// dates as the disk gives them; the photo is whole in the trash. One made there later stays.
#[test]
#[ignore = "needs a FAT32 disk mounted: EYECANSEE_FAT_DIR"]
fn the_empty_file_left_goes_on_a_real_fat_live() {
    use crate::source::{Deletion, fat_names::steps};
    if own_folder("trash::system::live::the_empty_file_left_goes_on_a_real_fat_live") {
        return;
    }
    let disk = Disk::of("EYECANSEE_FAT_DIR", "eyecansee-left");
    let (item, dir) = (disk.dir.join("x.jpg"), format!("{}/", Disk::path(&disk.dir)));
    let opened = || disk.rt.block_on(disk.op.list(&dir)).unwrap().files.len();
    // A file is exchanged when it cannot be copied. The first makes the trash, where it is not there: a step more.
    steps::never(&disk.top, "copied", libc::ENOSPC);
    steps::watch(&disk.top);
    let mut removed = 0;
    for _ in 0..2 {
        std::fs::write(&item, FIRST).unwrap();
        steps::taken(&disk.top);
        disk.deleted(&item);
        removed = steps::taken(&disk.top).iter().position(|s| s == "removed eyecansee-left/x.jpg").unwrap();
    }
    // An odd second.
    std::fs::write(&item, SECOND).unwrap();
    let date = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(1_700_000_001_700);
    std::fs::File::options().write(true).open(&item).unwrap().set_modified(date).unwrap();
    steps::fail(&disk.top, removed, true);
    disk.rt.block_on(disk.op.delete(&Disk::path(&item), Deletion::SystemTrash)).unwrap_err();
    steps::fail(&disk.top, usize::MAX, false);
    let held = disk.trash.join("files/x.jpg.3");
    println!("the empty one {:?}, the photo {:?}", item.metadata().unwrap().modified(), held.metadata().unwrap().modified());
    assert_eq!((item.metadata().unwrap().len(), opened(), item.exists()), (0, 0, false));
    assert_eq!(std::fs::read(&held).unwrap(), SECOND);
    std::fs::write(&item, "").unwrap();
    assert_eq!((opened(), item.exists()), (1, true));
}
