//! DATTEL (25/12): what is copied or moved from a phone, a server or a folder under gvfs has the
//! date of its original, in July and in January, under a free name, over a file there, kept beside
//! one, with its `.xmp` and inside a folder. The phones are mtp-rs's virtual ones, made of folders of
//! this computer, with their clocks in its zone. Made-up names and contents.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use mtp_rs::virtual_device::{VirtualDeviceConfig, VirtualStorageConfig, register_virtual_device, unregister_virtual_device};

use super::super::{Choice, Clip, Progress, run};
use super::*;
use crate::source::Store;

mod across;
mod couples;
mod servers;

/// 15/7/2025 and 15/1/2025, 10:20:30 UTC.
const DATES: [i64; 2] = [1_752_574_830, 1_736_936_430];

/// The files pasted one by one: `old.jpg` replaces the one there, `both.jpg` is kept beside it.
const FILES: [&str; 4] = ["aa.jpg", "both.jpg", "v.mp4", "old.jpg"];
/// And a folder with a file.
const ALL: [&str; 5] = ["aa.jpg", "both.jpg", "v.mp4", "old.jpg", "sub/"];

/// What is there of an item of `ALL` once pasted.
fn copies(item: &str) -> &[&str] {
    match item {
        "aa.jpg" => &["aa.jpg", "aa.jpg.xmp"],
        "both.jpg" => &["both (2).jpg"],
        "v.mp4" => &["v.mp4"],
        "old.jpg" => &["old.jpg"],
        _ => &["sub/b.jpg"],
    }
}

fn date(secs: i64) -> SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs as u64)
}

/// The folders of a test and its virtual phones, taken away when dropped.
struct Places {
    root: PathBuf,
    phones: Vec<u64>,
    _one: std::sync::MutexGuard<'static, ()>,
}

impl Places {
    fn new(what: &str) -> Self {
        let _one = crate::mtp::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-dattel-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Places { root, phones: Vec::new(), _one }
    }

    /// `name` new, with the files to paste, dated `then`; `sub/` with one more.
    fn originals(&self, name: &str, then: i64) -> PathBuf {
        let dir = self.root.join(name);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for f in FILES.iter().chain(&["aa.jpg.xmp", "sub/b.jpg"]) {
            std::fs::write(dir.join(f), format!("ours, {f}")).unwrap();
            crate::source::set_modified(&dir.join(f), date(then)).unwrap();
        }
        dir
    }

    /// `name` new, with the files the paste finds there.
    fn there(&self, name: &str) -> PathBuf {
        let dir = self.root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["old.jpg", "both.jpg"] {
            std::fs::write(dir.join(f), "theirs, another length").unwrap();
        }
        dir
    }

    /// A phone whose storages are `dirs`, its clock that of this computer at `then`.
    fn phone(&mut self, dirs: &[&Path], then: i64) -> Store {
        let zone = jiff::tz::TimeZone::system().to_offset(jiff::Timestamp::from_second(then).unwrap()).seconds() / 60;
        let serial = format!("eyecansee-test-dattel-{}-{}", self.root.file_name().unwrap().to_string_lossy(), self.phones.len());
        let storage = |(i, dir): (usize, &&Path)| VirtualStorageConfig { description: format!("Storage {i}"), capacity: 1 << 30, backing_dir: dir.to_path_buf(), read_only: false };
        let config = VirtualDeviceConfig {
            serial: serial.clone(),
            storages: dirs.iter().enumerate().map(storage).collect(),
            watch_backing_dirs: false,
            event_poll_interval: std::time::Duration::from_millis(50),
            utc_offset: mtp_rs::UtcOffset::from_minutes(zone as i16).unwrap(),
            ..Default::default()
        };
        self.phones.push(register_virtual_device(&config).location_id);
        Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial)))
    }
}

impl Drop for Places {
    fn drop(&mut self) {
        self.phones.iter().for_each(|id| unregister_virtual_device(*id));
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn local(dir: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap())
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

/// The date the grid shows of each file of `dir`.
async fn grid(op: &Store, dir: &str) -> HashMap<String, Option<i64>> {
    let files = op.list(dir).await.unwrap().files;
    files.into_iter().map(|f| (f.path[dir.len()..].to_string(), crate::human::parse_modified(&f.modified).map(|t| t.as_second()))).collect()
}

/// `paths` of `from` pasted into the folder `dir` of `to`, `old.jpg` over the one there and
/// `both.jpg` beside it.
async fn pasted(from: &Store, paths: Vec<String>, cut: bool, (to, dir): (&Store, &str)) -> Progress {
    let answer = |p: &String| (p.clone(), if p.ends_with("both.jpg") { Choice::KeepBoth } else { Choice::Replace });
    let choices: HashMap<String, Choice> = paths.iter().map(answer).collect();
    let (clip, p) = (Clip { op: from.clone(), base: "test-dattel-a://".into(), paths, cut, text: String::new() }, Progress::default());
    let (gone, r) = run(&clip, to, "test-dattel-b://", dir, &choices, &p).await;
    assert_eq!((r, p.failed.lock().unwrap().clone()), (Ok(()), vec![]));
    assert_eq!(gone.len(), if cut { clip.paths.len() } else { 0 }, "{gone:?}");
    p
}

/// The items `items` of the folder `at` of `from`, copied or moved to `to`, have the date `then`
/// there, as the grid showed them before.
async fn keeps(from: &Store, at: &str, (to, dir): (&Store, &str), (cut, items): (bool, &[&str]), then: i64) {
    let before = grid(from, at).await;
    assert!(FILES.iter().all(|f| before[*f] == Some(then)), "{then}, before: {before:?}");
    pasted(from, items.iter().map(|f| format!("{at}{f}")).collect(), cut, (to, dir)).await;
    let after = grid(to, dir).await;
    for f in items.iter().flat_map(|item| copies(item)) {
        let now = to.stamp(&format!("{dir}{f}")).await.unwrap().modified;
        assert_eq!(crate::human::parse_modified(&now).map(|t| t.as_second()), Some(then), "{f}, cut {cut}: {now:?}");
        if !f.contains('/') && !f.ends_with(".xmp") {
            assert_eq!(after[*f], Some(then), "{f} in the grid, cut {cut}");
        }
    }
}

/// `then` and `cut` of every way to paste.
fn ways() -> impl Iterator<Item = (i64, bool)> {
    DATES.into_iter().flat_map(|then| [(then, false), (then, true)])
}

#[test]
fn dattel_from_a_phone_to_another() {
    for (then, cut) in ways() {
        let mut d = Places::new(&format!("phones-{then}-{cut}"));
        let (a, b) = (d.originals("a", then), d.there("b"));
        let (a, b) = (d.phone(&[&a], then), d.phone(&[&b], then));
        rt().block_on(keeps(&a, "Storage 0/", (&b, "Storage 0/"), (cut, &ALL), then));
    }
}

#[test]
fn dattel_from_a_phone_to_the_computer() {
    for (then, cut) in ways() {
        let mut d = Places::new(&format!("phone-pc-{then}-{cut}"));
        let (a, b) = (d.originals("a", then), d.there("b"));
        rt().block_on(keeps(&d.phone(&[&a], then), "Storage 0/", (&local(&b), ""), (cut, &ALL), then));
    }
}

/// A big file from a storage of a phone to the other goes through this computer
/// (`transfer::through_pc`). A small one the phone copies by itself, with the time of the copy.
#[test]
fn dattel_through_the_computer() {
    for (then, cut) in ways() {
        let mut d = Places::new(&format!("through-{then}-{cut}"));
        let (a, b) = (d.originals("a", then), d.there("b"));
        for f in ["aa.jpg", "old.jpg"] {
            std::fs::write(a.join(f), vec![7; super::super::through_pc::BIG as usize]).unwrap();
            crate::source::set_modified(&a.join(f), date(then)).unwrap();
        }
        let phone = d.phone(&[&a, &b], then);
        rt().block_on(async {
            let clip = Clip { op: phone.clone(), base: "test-dattel://".into(), paths: ["aa.jpg", "old.jpg"].map(|f| format!("Storage 0/{f}")).to_vec(), cut, text: String::new() };
            let choices = clip.paths.iter().map(|p| (p.clone(), Choice::Replace)).collect();
            let (_, r) = run(&clip, &phone, "test-dattel://", "Storage 1/", &choices, &Progress::default()).await;
            r.unwrap();
            let after = grid(&phone, "Storage 1/").await;
            assert_eq!((after["aa.jpg"], after["old.jpg"]), (Some(then), Some(then)), "cut {cut}");
        });
    }
}

/// An SFTP server with `FILES` in `up/`, dated `then`.
async fn sftp(then: i64) -> (Store, std::sync::Arc<crate::sftp::tests::fake::World>) {
    let (server, world) = crate::sftp::tests::fake::start(&[]).await;
    let op = Store::Sftp(server);
    for f in FILES.iter().chain(&["aa.jpg.xmp"]) {
        op.write_chunks(&format!("up/{f}"), 4, crate::replace::whole(b"ours".to_vec())).await.unwrap();
        world.dates.lock().unwrap().insert(format!("/up/{f}"), then as u32);
    }
    (op, world)
}

#[test]
fn dattel_from_sftp() {
    for (then, cut) in ways() {
        let mut d = Places::new(&format!("sftp-{then}-{cut}"));
        let (pc, b, whole) = (d.there("pc"), d.there("b"), d.root.join("whole"));
        std::fs::create_dir(&whole).unwrap();
        let phone = d.phone(&[&b], then);
        rt().block_on(async {
            let (op, _world) = sftp(then).await;
            keeps(&op, "up/", (&local(&pc), ""), (cut, &FILES), then).await;
            let (op, _world) = sftp(then).await;
            keeps(&op, "up/", (&phone, "Storage 0/"), (cut, &FILES), then).await;
            let (op, _world) = sftp(then).await;
            pasted(&op, vec!["up/".into()], false, (&local(&whole), "")).await;
        });
        assert_eq!(whole.join("up/aa.jpg").metadata().unwrap().modified().unwrap(), date(then), "in a folder");
    }
}

/// An FTP server that gives the files of `dir` as `disk/`; `dated`: with MLSD and MLST.
fn ftp(dir: &Path, dated: bool) -> Store {
    let (target, seen) = crate::ftp::tests::fake::start();
    *seen.disk.lock().unwrap() = Some(dir.to_path_buf());
    seen.disk_dated.store(dated, Ordering::SeqCst);
    Store::Ftp(crate::ftp::Server::shared(target))
}

#[test]
fn dattel_from_ftp() {
    for (then, cut) in ways() {
        let mut d = Places::new(&format!("ftp-{then}-{cut}"));
        let (a, c, pc, b, whole) = (d.originals("a", then), d.originals("c", then), d.there("pc"), d.there("b"), d.root.join("whole"));
        std::fs::create_dir(&whole).unwrap();
        let phone = d.phone(&[&b], then);
        // The fake server renames nothing there, and a move over a file asks for that first.
        let files = &FILES[..if cut { 3 } else { 4 }];
        rt().block_on(async {
            pasted(&ftp(&a, true), vec!["disk/".into()], false, (&local(&whole), "")).await;
            keeps(&ftp(&a, true), "disk/", (&local(&pc), ""), (cut, files), then).await;
            keeps(&ftp(&c, true), "disk/", (&phone, "Storage 0/"), (cut, files), then).await;
        });
        assert_eq!(whole.join("disk/aa.jpg").metadata().unwrap().modified().unwrap(), date(then), "in a folder");
    }
}

/// A server that has LIST alone: the date is the one the grid shows. A file its folder was not
/// listed for is asked (MLST), where the server has that.
#[test]
fn dattel_from_ftp_listed_or_not() {
    let d = Places::new("ftp-list");
    let (a, pc) = (d.originals("a", DATES[0]), d.there("pc"));
    let modified = |f: &str| pc.join(f).metadata().unwrap().modified().unwrap();
    rt().block_on(async {
        let op = ftp(&a, false);
        let shown = grid(&op, "disk/").await["v.mp4"].unwrap();
        pasted(&op, vec!["disk/v.mp4".into()], false, (&local(&pc), "")).await;
        assert_eq!(modified("v.mp4"), date(shown), "of LIST");
        std::fs::remove_file(pc.join("v.mp4")).unwrap();
        pasted(&ftp(&a, true), vec!["disk/v.mp4".into()], false, (&local(&pc), "")).await;
        assert_eq!(modified("v.mp4"), date(DATES[0]), "never listed");
    });
}

/// A folder under gvfs, a phone or a share the desktop opened.
// gvfs mounts are Linux's; the mount's name has a ':' no Windows path may hold.
#[cfg(unix)]
#[test]
fn dattel_from_gvfs() {
    const DCIM: &str = "gvfs/mtp:host=Made_up/DCIM";
    for (then, cut) in ways() {
        let mut d = Places::new(&format!("gvfs-{then}-{cut}"));
        d.originals(DCIM, then);
        let (pc, b) = (d.there("pc"), d.there("b"));
        let phone = d.phone(&[&b], then);
        let (from, at) = (local(&d.root), format!("{DCIM}/"));
        assert!(from.gvfs(&at));
        rt().block_on(async {
            keeps(&from, &at, (&local(&pc), ""), (cut, &ALL), then).await;
            d.originals(DCIM, then);
            keeps(&from, &at, (&phone, "Storage 0/"), (cut, &ALL), then).await;
        });
    }
}

/// A phone that gives 1/1/1970: the copy has the time of the copy, as before.
#[test]
fn dattel_a_date_not_to_be_believed_is_not_kept() {
    let mut d = Places::new("none");
    let (a, b) = (d.originals("a", 0), d.root.join("b"));
    std::fs::create_dir(&b).unwrap();
    let began = SystemTime::now() - std::time::Duration::from_secs(5);
    let phone = d.phone(&[&a], 0);
    rt().block_on(pasted(&phone, vec!["Storage 0/aa.jpg".into(), "Storage 0/sub/".into()], false, (&local(&b), "")));
    for f in ["aa.jpg", "sub/b.jpg"] {
        assert!(b.join(f).metadata().unwrap().modified().unwrap() >= began, "{f}");
    }
}

/// A phone's clock is read in the zone of this computer, with the daylight saving time of that date.
#[test]
fn dattel_the_instant_of_a_date() {
    // Rome's rule written here: by its name it is read from the system's time zones, which a container may not have.
    let rome = jiff::tz::TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
    for (modified, expected) in [
        ("2025-07-15T12:20:30", Some(DATES[0])),
        ("2025-01-15T11:20:30", Some(DATES[1])),
        ("1752574830", Some(DATES[0])),
        ("2025-01-15T10:20:30Z", Some(DATES[1])),
        ("", None),
        ("0", None),
        ("1970-01-01T00:00:00", None),
        ("1970-01-01T01:00:00", None),
        ("1601-01-01T00:00:00Z", None),
        ("not a date", None),
    ] {
        assert_eq!(instant(modified, &rome), expected.map(date), "{modified:?}");
    }
}
