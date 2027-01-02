//! Files written on a USB stick reach it a step at a time (USBW). The system takes the data of a
//! file in its memory far faster than a stick writes it: a copy of 2 GB said "100%, 0 s left" for
//! minutes, with nearly all of it still to be written, and Cancel had nothing left to stop. Every
//! `STEP` bytes the writer waits here until they are on the stick, so what the copy box counts is
//! there. Only sticks and cards on USB that the system calls removable: disks inside and USB SSDs are
//! fast, and stay as they were. Windows does the same as Linux: a converted video was all "written"
//! in 10 s, and the bar and Cancel then waited up to 90 s for a FAT32 stick (Windows 11, 26/12).

use std::fs::File;
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::{sync::Mutex, time::Duration, time::Instant};

use crate::source::{Error, Store};
use crate::{devices, fault};

/// Bytes written between two waits. A file smaller than this never waits before its end, where it
/// always did (`sync_all` when it is closed): a thousand photos take the time they took. Larger,
/// the bar and Cancel would go by long jumps (8 MB are more than a second on a stick at 6 MB/s);
/// smaller, the stick would write its tables more often than it needs.
const STEP: u64 = 8 << 20;

/// The file being written at `file`, and how much of it was written since the last wait.
pub(crate) struct Steps {
    file: PathBuf,
    since: u64,
    /// Whether it is on a stick: asked once, at the first step.
    stick: Option<bool>,
}

impl Steps {
    pub(crate) fn new(file: PathBuf) -> Steps {
        Steps { file, since: 0, stick: None }
    }

    /// `n` more bytes went into `f`, the file itself: waits for the stick when a step is full.
    pub(crate) fn wrote(&mut self, f: &File, n: usize) -> std::io::Result<()> {
        if self.full(n) { wait(f, &self.file) } else { Ok(()) }
    }

    /// `wrote` for a writer that does not give its file (OpenDAL's): the wait is of the file, not
    /// of who opened it, so the same one opened again does (on Windows a handle that can write, and the
    /// writer's lets others in). One that cannot be opened again is not waited for: the writer goes on,
    /// and waits at its end as before. Off the threads of the runtime.
    pub(crate) async fn wrote_by_path(&mut self, n: usize) -> std::io::Result<()> {
        if !self.full(n) {
            return Ok(());
        }
        let file = self.file.clone();
        let again = move || match File::options().write(true).open(&file) {
            Ok(f) => wait(&f, &file),
            Err(e) => {
                log!("stick: {file:?} not opened again, not waited for: {e}");
                Ok(())
            }
        };
        tokio::task::spawn_blocking(again).await.map_err(std::io::Error::other)?
    }

    fn full(&mut self, n: usize) -> bool {
        self.since += n as u64;
        if self.since < STEP {
            return false;
        }
        self.since = 0;
        *self.stick.get_or_insert_with(|| on_stick(&self.file))
    }
}

/// After the raw text of an error whose disk is no longer there (`told`), for `fault::recognise`.
pub(crate) const GONE: &str = " [its disk is no longer there]";

/// `GONE` of a deletion of many files, with how many of them were not deleted (`how_many`).
pub(crate) fn not_deleted(files: usize) -> String {
    format!("{files} not deleted{GONE}")
}

/// The number in a text of `not_deleted`.
pub(crate) fn how_many(e: &str) -> Option<usize> {
    e.strip_suffix(GONE)?.strip_suffix(" not deleted")?.parse().ok()
}

/// The text `e` of a write of `file` that failed, with `GONE` after it when the disk was unplugged.
/// Linux says only "input/output error" of a stick pulled out (EIO, a real one on Fedora 45, 27/12),
/// the same as of a disk that fails (`unsure`): asked here, where the whole path is known, for as long
/// as `gone` waits, so off the threads of the runtime (`told_aside`). On Windows the code says it
/// (`fault::recognise`) of the file under way, or `DEV_NOT_EXIST`, of a disk of this computer; of those
/// after it, as on Linux once the mount is gone, only that they are not there (`lost`).
pub(crate) fn told(file: &Path, e: String) -> String {
    told_of(file, None, e)
}

/// `told` of a work that writes `file` and reads `other` too, its error being of either (FFmpeg's).
/// A code in it is taken as of `file`.
pub(crate) fn told_of(file: &Path, other: Option<&Path>, e: String) -> String {
    let went = !e.contains(GONE) && (lost(file, fault::os_code(&e)) || other.is_some_and(|f| lost(f, None)) || unsure(&e) && gone(file, other));
    if went { e + GONE } else { e }
}

/// `told` from a task of the runtime: an error that may be waited on (`gone`) is looked into in a
/// thread where that is fine.
pub(crate) async fn told_aside(file: &Path, e: String) -> String {
    if !unsure(&e) {
        return told(file, e);
    }
    let (file, raw) = (file.to_path_buf(), e.clone());
    tokio::task::spawn_blocking(move || told(&file, raw)).await.unwrap_or(e)
}

/// Whether Linux gives the error `e` both for a disk pulled out and for one that fails: EIO, which
/// FFmpeg says without its code, or not at all when it takes it for the end of the original
/// (`ffmpeg::run`).
fn unsure(e: &str) -> bool {
    cfg!(target_os = "linux") && (e.contains("(os error 5)") || e.contains("Input/output error") || e.starts_with(fault::JOB_UNREADABLE))
}

/// The result of a read of `path` of `op`, its error said of its disk when that was unplugged (`told`; D434,
/// 27/12): "damaged or cannot be read" and "not there any more" are for a disk that is there.
pub(crate) async fn unread<T>(op: &Store, path: &str, r: Result<T, Error>) -> Result<T, Error> {
    match (r, op.local_file(path)) {
        (Err((id @ ("error-detail" | crate::source::NOT_FOUND), e)), Some(file)) => Err((id, told_aside(&file, e).await)),
        (r, _) => r,
    }
}

/// Whether the disk of `file` was unplugged, by an error `e` of a command on it that may be of a stick
/// pulled out whatever it says (`undone`). It waits, as `gone`: off the threads of the runtime.
/// Not after one that says what is wrong with the file itself, which Linux never gives of a disk that went: refused (13),
/// a name the disk does not take (22) or too long (36), no room (28). A name taken (17) is waited on (D459).
pub(crate) fn out(file: &Path, e: &str) -> bool {
    let code = fault::os_code(e);
    lost(file, code) || !matches!(code, Some(13 | 22 | 28 | 36)) && goes(file)
}

/// The result `r` of a command on `path` of `op` (Delete, Restore, Rename, New folder, the names asked
/// before a paste, a folder made by a paste or by Convert, the name of a new file), said of its disk alone
/// when that was unplugged, the error in the log (D458, Kubuntu 28/12; D459). `unread` waits only on an input/output
/// error; here any may be of a stick pulled out: the library of the trash and a rename say that the file
/// is not there (2). Not a name taken.
pub(crate) async fn undone<T>(op: &Store, path: &str, r: Result<T, Error>) -> Result<T, Error> {
    let (Err((id @ ("error-detail" | crate::source::NOT_FOUND), e)), Some(file)) = (&r, op.local_file(path)) else { return r };
    let raw = e.clone();
    if !tokio::task::spawn_blocking(move || out(&file, &raw)).await.unwrap_or(false) {
        return r;
    }
    log!("{path:?}: its disk is no longer there: {id} {e}");
    Err(("error-detail", GONE.to_string()))
}

/// `source::open` of a folder chosen or typed for new files: one that is not there because its disk was
/// unplugged is said of the disk, not as an address to check. On Windows not one on a letter never seen
/// in this run (`win_root::seen_here`): that one may be mistyped. It does not wait (`lost`).
pub(crate) fn opened(address: &str) -> Result<crate::source::Source, Error> {
    opened_as(address, crate::source::open(address))
}

/// `opened`, for an opening already done (`opening`).
pub(crate) fn opened_as(address: &str, opened: crate::opening::Opened) -> crate::opening::Opened {
    opened.map_err(|(id, e)| {
        let file = Path::new(address);
        let code = fault::os_code(&e);
        // Seen before it is asked: `lost` asks its drive, which is then seen.
        if !may_be_gone(id, code) || !crate::win_root::seen_here(file) || !lost(file, code) {
            return (id, e);
        }
        log!("a folder for new files: its disk is no longer there: {id}");
        ("error-detail", GONE.to_string())
    })
}

/// Whether the error `id` of `source::open`, with the system's `code`, may be of a disk unplugged. Not a
/// refusal: the folder where the desktop mounts the disks of another user cannot be looked into.
fn may_be_gone(id: &str, code: Option<i32>) -> bool {
    let denied = code.is_some_and(|c| std::io::Error::from_raw_os_error(c).kind() == std::io::ErrorKind::PermissionDenied);
    matches!(id, crate::source::ADDRESS_MISSING | "error-path") && !denied
}

/// Why a work stops at the error `e` of one of its files, read or written in `places` (each a file or
/// a folder), when a disk was unplugged (D434, 27/12): each file left would be tried for nothing, as
/// with a phone (`mtp::stops`, asked first). It is `GONE` alone, without a name, which
/// `mtp::unanswering` knows; of a work on one file only, `alone` its name, the sentence with a name
/// (also when `e` is `GONE` alone, by `undone`).
/// `None`: `e` is of that file alone, its disk there, or Cancel. Its code is not looked at here, where
/// it may be of any of the places, a share too: `told` did, knowing the file.
pub(crate) fn stops(places: &[(&Store, &str)], e: &Error, alone: Option<&str>) -> Option<Error> {
    let said = fault::recognise(&e.1).is_some_and(|(kind, _)| kind == fault::Kind::Unplugged) || e.1.ends_with(": fault-unplugged-brief\u{1}");
    if e.0 == "error-cancelled" || !said && !places.iter().any(|(op, path)| op.local_file(path).is_some_and(|file| lost(&file, None))) {
        return None;
    }
    log!("a disk unplugged stops the work: {e:?}");
    Some(match alone {
        Some(_) if said && e.1 != GONE => e.clone(),
        Some(name) => fault::job_failed(name, GONE),
        None => ("error-detail", GONE.to_string()),
    })
}

/// Whether the disk of `file`, a file or a folder of this computer, is no longer there, whatever error
/// it gave: a file or a folder deleted, its disk there, is not. Never of a share or a phone, as `gone`.
/// On Linux by the first folder above still there: on a disk /sys no longer has, or the one where the
/// desktop had mounted it. `said`: the code of an error of `file` itself, for Windows (`root_gone`).
#[cfg_attr(not(windows), allow(unused_variables))]
pub(crate) fn lost(file: &Path, said: Option<i32>) -> bool {
    #[cfg(test)]
    if pretend::pulled(file) {
        return true;
    }
    #[cfg(windows)]
    {
        let ask = |root: &str| std::fs::metadata(root).inspect_err(|e| log!("{root:?} asked after an error: {e}")).err()?.raw_os_error();
        !devices::on_network_now(file) && crate::win_root::real_root_here(file).is_some_and(|(root, _, kind)| root_gone(&root, kind, said, ask))
    }
    #[cfg(target_os = "linux")]
    {
        if devices::gvfs_device(&file.to_string_lossy()) || devices::on_network(file) {
            return false;
        }
        let file = devices::real_on_this_computer(file);
        let Some((above, there)) = file.ancestors().find_map(|dir| Some((dir, dir.metadata().ok()?))) else { return false };
        let above = format!("{}/", above.to_string_lossy().trim_end_matches('/'));
        let empty = || std::fs::read_dir(&above).is_ok_and(|mut d| d.next().is_none());
        gone_in(Path::new("/sys"), Ok(std::os::unix::fs::MetadataExt::dev(&there))) || unmounted(&above, &file.to_string_lossy(), devices::mount_of(&above).as_deref(), empty)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        false
    }
}

/// Whether the disk of `file` went from where the desktop had mounted it: `above`, the first folder still there, is what held
/// its folder (`folder_gone::desktop_mount`), or that folder itself, `empty`, which the desktop removes a moment after it has
/// unmounted the disk (Kubuntu, 29/12: a deletion failed in between, and was said "unexpected error").
#[cfg(target_os = "linux")]
fn unmounted(above: &str, file: &str, mount: Option<&str>, empty: impl FnOnce() -> bool) -> bool {
    use crate::folder_gone::desktop_mount;
    let there = |at: &str| mount.is_some_and(|m| m.trim_matches('/') == at.trim_matches('/'));
    desktop_mount(above, file, mount).is_some() || !there(above) && desktop_mount(&crate::source::parent(above), above, mount).is_some() && empty()
}

/// ERROR_DEV_NOT_EXIST: what Windows may say, in place of 433, of a stick pulled out while it is
/// written (a move, Windows 11, 27/12); also of a share out of reach.
#[cfg_attr(not(windows), allow(dead_code))]
const DEV_NOT_EXIST: i32 = 55;

/// Whether the root `root` of a Windows path, of the kind `kind` (`GetDriveTypeW`; `None`: not asked, a
/// share), is a drive letter whose disk is no longer there. The letter may stay for a moment after
/// the disk (27/12): then by `said`, the code of the error met, or by the one the root gives, asked
/// once (`ask`) and not waited for. So a code that may be of a disk failing (31, 1117, 21, 1006, 1112), or
/// an error without one (FFmpeg's), counts only if the disk went. Never of a drive of the network.
#[cfg_attr(not(windows), allow(dead_code))]
fn root_gone(root: &str, kind: Option<u32>, said: Option<i32>, ask: impl Fn(&str) -> Option<i32>) -> bool {
    use crate::win_root::{DRIVE_FIXED, DRIVE_REMOVABLE, root_key};
    let gone = |code: i32| code == DEV_NOT_EXIST || fault::disk_gone(true, code);
    matches!(root_key(root).as_bytes(), [_, b':', b'\\'])
        && match kind {
            Some(devices::DRIVE_NO_ROOT_DIR) => true,
            // Not found (2, 3), of the root itself: the letter went since its kind was asked.
            Some(DRIVE_REMOVABLE | DRIVE_FIXED) => said.is_some_and(gone) || ask(root).is_some_and(|c| matches!(c, 2 | 3) || gone(c)),
            _ => false,
        }
}

/// How many times more a disk still there is looked at after an error that may be of one pulled out
/// (`gone_soon`), and how long after one another: the error comes first, and /sys loses the disk up to
/// 0.3 s later (Kubuntu, 27/12: a save was said as of a disk that fails). About 2 s in all.
#[cfg(target_os = "linux")]
const LOOKS: u32 = 20;
#[cfg(target_os = "linux")]
const PAUSE: Duration = Duration::from_millis(100);

/// For how long a disk that was still there after all the looks is not waited for again: on one that
/// fails, each file of a work would wait as long.
#[cfg(target_os = "linux")]
const STAYS: Duration = Duration::from_secs(10);

/// Whether the disk that held `file`, or `other`, is no longer there, or goes in a moment
/// (`gone_soon`: this waits). Never of a share or a phone, which are not even asked: they may not
/// answer.
#[cfg(target_os = "linux")]
fn gone(file: &Path, other: Option<&Path>) -> bool {
    let files = || std::iter::once(file).chain(other);
    #[cfg(test)]
    if let Some((sys, between)) = files().find_map(pretend::looked_at) {
        return gone_soon(&[(sys, libc::makedev(8, 17))], Instant::now(), &*between);
    }
    let sys = Path::new("/sys");
    let mut disks = Vec::new();
    for dir in files().filter(|f| !devices::gvfs_device(&f.to_string_lossy()) && !devices::on_network(f)).filter_map(Path::parent) {
        let dev = dir.metadata().map(|m| std::os::unix::fs::MetadataExt::dev(&m));
        if let Ok(dev) = dev {
            disks.push((sys.to_path_buf(), dev));
        } else if gone_in(sys, dev) {
            return true;
        }
    }
    // No test waits: those of a disk that goes have their own pause (`pretend::on_disk`).
    gone_soon(&disks, Instant::now(), || if !cfg!(test) { std::thread::sleep(PAUSE) })
}

#[cfg(not(target_os = "linux"))]
fn gone(_: &Path, _: Option<&Path>) -> bool {
    false
}

/// `gone` of `file` after an error that may be of it alone, its folder deleted too: by the first folder
/// still there, as `lost`, asked again in case its mount went between the two.
#[cfg(target_os = "linux")]
fn goes(file: &Path) -> bool {
    if devices::gvfs_device(&file.to_string_lossy()) || devices::on_network(file) {
        return false;
    }
    file.ancestors().find(|dir| dir.is_dir()).is_some_and(|dir| gone(&dir.join("any"), None)) || lost(file, None)
}

#[cfg(not(target_os = "linux"))]
fn goes(_: &Path) -> bool {
    false
}

/// Whether one of `disks` (the folder /sys and the device) is no longer there, or goes while it is
/// looked at again, `LOOKS` times with a `pause` before each. Not waited for: a disk inside, which is never
/// pulled out (D475), a device of which nothing can be known (`gone_in`), and a disk that stayed through all
/// the looks less than `STAYS` before `now`.
#[cfg(target_os = "linux")]
fn gone_soon(disks: &[(PathBuf, u64)], now: Instant, mut pause: impl FnMut()) -> bool {
    static STAYED: Mutex<Vec<(PathBuf, u64, Instant)>> = Mutex::new(Vec::new());
    let gone = || disks.iter().any(|(sys, dev)| gone_in(sys, Ok(*dev)));
    if gone() {
        return true;
    }
    let stayed = |sys: &Path, dev: u64| STAYED.lock().unwrap().iter().any(|(s, d, at)| s == sys && *d == dev && now.saturating_duration_since(*at) < STAYS);
    if !disks.iter().any(|(sys, dev)| libc::major(*dev) != 0 && sys.join("dev/block").is_dir() && !stayed(sys, *dev) && !devices::numbered_inside(sys, *dev)) {
        return false;
    }
    for _ in 0..LOOKS {
        pause();
        if gone() {
            log!("a disk went a moment after an input/output error on it");
            return true;
        }
    }
    let mut stayed = STAYED.lock().unwrap();
    stayed.retain(|(sys, dev, _)| !disks.iter().any(|(s, d)| s == sys && d == dev));
    stayed.extend(disks.iter().map(|(sys, dev)| (sys.clone(), *dev, Instant::now())));
    false
}

/// `gone` by the device `dev` of the folder, with `sys` in place of /sys: the folder went with its
/// mount, or is still there (for a second) and its disk is not. Of a device that is no disk (major 0:
/// btrfs, a share, a disk in memory), or without the list of the disks, nothing is known.
#[cfg(target_os = "linux")]
fn gone_in(sys: &Path, dev: std::io::Result<u64>) -> bool {
    let disks = sys.join("dev/block");
    match dev {
        Ok(dev) => libc::major(dev) != 0 && disks.is_dir() && !disks.join(format!("{}:{}", libc::major(dev), libc::minor(dev))).exists(),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

fn wait(f: &File, file: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    pretend::waited(f, file);
    // Its clusters before its name has them.
    crate::source::fat_names::table_first(file.parent().unwrap_or(file))?;
    f.sync_data()
}

/// Is `file` of this computer on a USB stick? Only the mount table, the links on this computer
/// and /sys are read, never a share; on Windows its drive is asked (`windows_stick`), unless it is
/// known to be of the network.
pub(crate) fn on_stick(file: &Path) -> bool {
    #[cfg(test)]
    if pretend::stick(file) {
        return true;
    }
    #[cfg(windows)]
    {
        !devices::on_network_now(file) && crate::win_root::real_root_here(file).is_some_and(|(root, _, kind)| windows_stick(&root, kind, devices::drive_disk))
    }
    #[cfg(not(windows))]
    {
        let mounts = crate::mounts::text().unwrap_or_default();
        stick_in(&mounts, Path::new("/sys/class/block"), &devices::real_on_this_computer(file))
    }
}

/// Whether the root `root` of a Windows path (`E:\`, `\\?\E:\`), of the kind `kind` (`GetDriveTypeW`,
/// `None` for one not asked: a share), is a USB stick, or a card in a USB reader, by what `disk` tells
/// of its letter; asked only of a removable drive. As on Linux: not a USB SSD, whose media stay in,
/// nor a card in a slot that is not on USB. One mounted in a folder, without a letter, is not known.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_stick(root: &str, kind: Option<u32>, disk: impl Fn(char) -> Option<devices::DriveDisk>) -> bool {
    let key = crate::win_root::root_key(root);
    let &[letter, b':', b'\\'] = key.as_bytes() else { return false };
    kind == Some(crate::win_root::DRIVE_REMOVABLE) && disk(letter.into()).is_some_and(|d| d.bus == devices::Bus::Usb && d.removable_media)
}

/// `on_stick` with the mount table `mounts`, and `block` in place of /sys/class/block. On USB as
/// well as removable: a SATA disk in a hot-swap bay can be called removable too.
#[cfg_attr(windows, allow(dead_code))]
fn stick_in(mounts: &str, block: &Path, file: &Path) -> bool {
    let Some(dev) = devices::disk_of(mounts, &file.to_string_lossy()).and_then(|d| d.strip_prefix("/dev/")) else { return false };
    devices::external_in(block, dev) && removable(block, dev)
}

/// What /sys says of the disk of `dev`: a partition (`sda1`) is a folder inside its disk's (`sda`),
/// the only one with the answer.
#[cfg_attr(windows, allow(dead_code))]
fn removable(block: &Path, dev: &str) -> bool {
    let Ok(dir) = block.join(dev).canonicalize() else { return false };
    let said = |dir: &Path| std::fs::read_to_string(dir.join("removable")).ok();
    said(&dir).or_else(|| said(dir.parent()?)).is_some_and(|r| r.trim() == "1")
}

/// Folders the tests take for sticks, and the waits made there.
#[cfg(test)]
pub(crate) mod pretend {
    use super::*;
    use std::sync::Mutex;

    static STICKS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    static WAITS: Mutex<Vec<(PathBuf, u64)>> = Mutex::new(Vec::new());
    static PULLED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    type Seen = std::sync::Arc<dyn Fn() + Send + Sync>;
    static SEEN: Mutex<Vec<(PathBuf, Seen)>> = Mutex::new(Vec::new());
    #[cfg(target_os = "linux")]
    static LOOKED_AT: Mutex<Vec<(PathBuf, PathBuf, Seen)>> = Mutex::new(Vec::new());

    /// What is below `dir` is from now on on the disk 8:17 of a folder made here as /sys, given back:
    /// the disk is there until the test removes it (`gone_from`). `between` is called in place of each
    /// pause between two looks at it.
    #[cfg(target_os = "linux")]
    pub(crate) fn on_disk(dir: &Path, between: impl Fn(&Path) + Send + Sync + 'static) -> PathBuf {
        let sys = dir.with_extension("sys");
        std::fs::create_dir_all(sys.join("dev/block/8:17")).unwrap();
        let made = sys.clone();
        LOOKED_AT.lock().unwrap().push((dir.to_path_buf(), sys.clone(), std::sync::Arc::new(move || between(&made))));
        sys
    }

    /// The disk of `on_disk` goes from its /sys, as when it is pulled out.
    #[cfg(target_os = "linux")]
    pub(crate) fn gone_from(sys: &Path) {
        std::fs::remove_dir(sys.join("dev/block/8:17")).unwrap();
    }

    #[cfg(target_os = "linux")]
    pub(super) fn looked_at(file: &Path) -> Option<(PathBuf, Seen)> {
        LOOKED_AT.lock().unwrap().iter().find(|(dir, ..)| file.starts_with(dir)).map(|(_, sys, between)| (sys.clone(), between.clone()))
    }

    /// `dir` is a stick from now on.
    pub(crate) fn plug(dir: &Path) {
        STICKS.lock().unwrap().push(dir.to_path_buf());
    }

    pub(super) fn stick(file: &Path) -> bool {
        STICKS.lock().unwrap().iter().any(|s| file.starts_with(s))
    }

    /// The disk `dir` (a real path) is pulled out, once: what is on it goes to `<dir>.away`, and no
    /// folder can be made there again, as where the desktop mounts disks.
    pub(crate) fn pull(dir: &Path) {
        let mut pulled = PULLED.lock().unwrap();
        if !pulled.iter().any(|d| d == dir) {
            std::fs::rename(dir, dir.with_extension("away")).unwrap();
            std::fs::write(dir, "").unwrap();
            pulled.push(dir.to_path_buf());
        }
    }

    pub(super) fn pulled(file: &Path) -> bool {
        PULLED.lock().unwrap().iter().any(|d| file.starts_with(d))
    }

    pub(super) fn waited(f: &File, file: &Path) {
        let len = f.metadata().map_or(0, |m| m.len());
        WAITS.lock().unwrap().push((file.to_path_buf(), len));
        let seen: Vec<Seen> = SEEN.lock().unwrap().iter().filter(|(d, _)| file.starts_with(d)).map(|(_, f)| f.clone()).collect();
        seen.iter().for_each(|f| f());
    }

    /// `f` called at each wait of a file below `dir`, which goes on once it returns.
    pub(crate) fn at_waits(dir: &Path, f: impl Fn() + Send + Sync + 'static) {
        SEEN.lock().unwrap().push((dir.to_path_buf(), std::sync::Arc::new(f)));
    }

    /// How long the files below `dir` were at each wait, in order; forgotten once given.
    pub(crate) fn waits(dir: &Path) -> Vec<u64> {
        WAITS.lock().unwrap().extract_if(.., |(f, _)| f.starts_with(dir)).map(|(_, len)| len).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stick, a USB SSD, a disk inside in a hot-swap bay and one that stays, in a folder made as
    /// /sys: only the stick counts, by its partition, by the whole disk, and mounted by ntfs-3g
    /// (`fuseblk`). All names made up.
    #[cfg(unix)]
    #[test]
    fn only_a_stick_is_waited_for() {
        let sys = std::env::temp_dir().join(format!("eyecansee-stick-sys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sys);
        let class = sys.join("class");
        std::fs::create_dir_all(&class).unwrap();
        let disk = |bus: &str, name: &str, removable: &str| {
            let dir = sys.join(bus).join("block").join(name);
            let part = format!("{name}1");
            std::fs::create_dir_all(dir.join(&part)).unwrap();
            std::fs::write(dir.join("removable"), format!("{removable}\n")).unwrap();
            std::os::unix::fs::symlink(&dir, class.join(name)).unwrap();
            std::os::unix::fs::symlink(dir.join(&part), class.join(&part)).unwrap();
        };
        disk("usb1", "sda", "1");
        disk("usb2", "sdb", "0");
        disk("ata1", "sdc", "1");
        disk("ata2", "sdd", "0");
        let mounts = "/dev/sdd1 / ext4 rw 0 0\n\
                      /dev/sda1 /media/FAKE\\040STICK fuseblk rw 0 0\n\
                      /dev/sda /media/whole vfat rw 0 0\n\
                      /dev/sdb1 /media/ssd exfat rw 0 0\n\
                      /dev/sdc1 /media/bay ext4 rw 0 0\n\
                      /dev/sde1 /media/gone vfat rw 0 0\n\
                      fake-host:/share /media/share nfs4 rw 0 0\n";
        let stick = |file: &str| stick_in(mounts, &class, Path::new(file));
        assert!(stick("/media/FAKE STICK/a/b.mp4"), "a partition of a stick, through ntfs-3g");
        assert!(stick("/media/whole/b.mp4"), "a stick without partitions");
        assert!(!stick("/media/ssd/b.mp4"), "a USB SSD");
        assert!(!stick("/media/bay/b.mp4"), "a disk inside that can be taken out");
        assert!(!stick("/home/b.mp4") && !stick("/media/b.mp4"), "the disk inside");
        assert!(!stick("/media/gone/b.mp4"), "a disk /sys does not have");
        assert!(!stick("/media/share/b.mp4"), "a share");
        let _ = std::fs::remove_dir_all(&sys);
    }

    /// The same on Windows, by the drive of the path, written either way: a stick, or a card in a USB
    /// reader, only; a share, a drive of the network, one that is not there and one of another kind are
    /// not even asked what disk they are. All made up.
    #[test]
    fn only_a_stick_is_waited_for_on_windows() {
        use crate::devices::{Bus, DriveDisk};
        use crate::win_root::{DRIVE_FIXED, DRIVE_REMOVABLE};
        let with = |bus, removable_media| move |letter: char| (letter == 'e').then_some(DriveDisk { bus, removable_media });
        let stick = |root: &str| windows_stick(root, Some(DRIVE_REMOVABLE), with(Bus::Usb, true));
        assert!(stick(r"E:\") && stick(r"e:\") && stick(r"\\?\E:\"), "a stick");
        assert!(!stick(r"F:\"), "a drive that does not answer");
        for (bus, removable) in [(Bus::Usb, false), (Bus::Sd, true), (Bus::Mmc, true), (Bus::Other, true)] {
            assert!(!windows_stick(r"E:\", Some(DRIVE_REMOVABLE), with(bus, removable)), "{bus:?}, {removable}");
        }
        let never = |root: &str, kind| windows_stick(root, kind, |letter| panic!("{letter}: asked for {root}"));
        // `GetDriveTypeW`: 1 a root that is not there, 4 a drive of the network.
        for kind in [None, Some(1), Some(DRIVE_FIXED), Some(4)] {
            assert!(!never(r"E:\", kind), "{kind:?}");
        }
        for root in [r"\\fake-host\share\", r"\\?\UNC\fake-host\share\", r"\\?\Volume{0000-1111}\", ""] {
            assert!(!never(root, Some(DRIVE_REMOVABLE)), "{root}");
        }
    }

    /// By hand on Windows, with a folder of a real stick (`EYECANSEE_STICK`): known as one, for a file
    /// not there yet too, as typed and as OpenDAL writes it; the temporary folder is not.
    #[cfg(windows)]
    #[ignore = "needs a USB stick"]
    #[test]
    fn a_real_stick_known_on_windows_live() {
        let stick = PathBuf::from(crate::test_skip::needed("EYECANSEE_STICK"));
        let temp = std::env::temp_dir();
        for (dir, is) in [(&stick, true), (&stick.canonicalize().unwrap(), true), (&temp, false), (&temp.canonicalize().unwrap(), false)] {
            println!("{dir:?}: {}", on_stick(dir));
            assert_eq!((on_stick(dir), on_stick(&dir.join("made up.mp4"))), (is, is), "{dir:?}");
        }
    }

    /// Piero, 27/12: a stick pulled out, told from a disk that fails by what /sys has, in a folder made
    /// as it; nothing is said of a device that is no disk, nor where /sys cannot tell. Made-up numbers.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_disk_gone_is_told_from_one_that_fails() {
        let sys = std::env::temp_dir().join(format!("eyecansee-gone-sys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sys);
        std::fs::create_dir_all(sys.join("dev/block/8:1")).unwrap();
        let of = |sys: &Path, major, minor| gone_in(sys, Ok(libc::makedev(major, minor)));
        let said = [of(&sys, 8, 1), of(&sys, 8, 17), of(&sys, 0, 45), of(&sys.join("none"), 8, 17)];
        let errors = [libc::ENOENT, libc::EIO, libc::EACCES].map(|code| gone_in(&sys, Err(std::io::Error::from_raw_os_error(code))));
        std::fs::remove_dir_all(&sys).unwrap();
        assert_eq!(said, [false, true, false, false], "there, gone, no disk, no list of the disks");
        assert_eq!(errors, [true, false, false], "the folder gone, not read, refused");
    }

    /// D440 (Kubuntu, 27/12): the disk goes from /sys a moment after the error, here between two looks at
    /// it: gone. One that stays is one that fails, waited for once, not again for each file until
    /// `STAYS` later; nor is a device of which nothing can be known. Made-up numbers.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_disk_gone_a_moment_after_its_error() {
        let sys = std::env::temp_dir().join(format!("eyecansee-gone-soon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sys);
        for disk in ["8:17", "8:33"] {
            std::fs::create_dir_all(sys.join("dev/block").join(disk)).unwrap();
        }
        // Whether the disk is gone, and the pauses made; it goes in the pause `goes`.
        let looked = |minors: &[u32], now, goes| {
            let disks: Vec<_> = minors.iter().map(|minor| (sys.clone(), libc::makedev(8, *minor))).collect();
            let mut pauses = 0u32;
            let gone = gone_soon(&disks, now, || {
                pauses += 1;
                if pauses == goes {
                    std::fs::remove_dir(sys.join("dev/block/8:17")).unwrap();
                }
            });
            (gone, pauses)
        };
        let now = Instant::now();
        let stays = [looked(&[33], now, 0), looked(&[33], now, 0), looked(&[33], Instant::now() + STAYS, 0)];
        // With the one that stays beside it: a video converted from one disk to another.
        let goes = [looked(&[33, 17], now, 3), looked(&[17], now, 0)];
        let unknown = [(sys.clone(), libc::makedev(0, 45)), (sys.join("none"), libc::makedev(8, 17))].map(|disk| gone_soon(&[disk], now, || panic!("waited for")));
        std::fs::remove_dir_all(&sys).unwrap();
        assert_eq!(stays, [(false, LOOKS), (false, 0), (false, LOOKS)], "one that fails");
        assert_eq!(goes, [(true, 3), (true, 0)], "one pulled out");
        assert_eq!(unknown, [false, false]);
    }

    /// Kubuntu, 29/12: a disk just unmounted, its folder left empty for a moment. Not one still mounted there, nor a folder
    /// with something in it, nor an empty one of a disk that is there. Made-up names.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_disk_unmounted_with_its_folder_still_there() {
        let gone = |above: &str, mount: &str, empty: bool| unmounted(above, &format!("{above}photos/a.jpg"), Some(mount), || empty);
        for at in ["/run/media/someone/MADE-UP/", "/media/someone/MADE-UP/"] {
            assert!(gone(at, "/run", true) && gone(at, "/", true), "{at}: just unmounted");
            assert!(!gone(at, "/", false), "{at}: a folder with something in it");
            assert!(!gone(at, at.trim_end_matches('/'), true), "{at}: mounted");
            assert!(!gone(&format!("{at}empty/"), at.trim_end_matches('/'), true), "{at}: an empty folder on it");
        }
        assert!(gone("/run/media/someone/", "/run", false), "its folder gone too");
        assert!(!gone("/media/MADE-UP/empty/", "/media/MADE-UP", true), "an empty folder on a disk of fstab");
        assert!(!gone("/home/someone/empty/", "/", true));
    }

    /// D475: only a disk that can be pulled out is waited for: one on USB, encrypted too, and one of which it is not known; not
    /// one inside, encrypted or not. An answer without a pause is "still there". In a folder made as /sys, with made-up numbers.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_disk_inside_is_not_waited_for() {
        let sys = std::env::temp_dir().join(format!("eyecansee-gone-inside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&sys);
        ["class/block", "dev/block"].iter().for_each(|d| std::fs::create_dir_all(sys.join(d)).unwrap());
        for (at, name, number, under) in [
            ("pci0/ata1/block/sdb", "sdb1", "8:17", None),
            ("pci0/usb2/block/sdc", "sdc1", "8:33", None),
            ("virtual/block", "dm-0", "253:0", Some("sdb1")),
            ("virtual/block", "dm-1", "253:1", Some("sdc1")),
            ("virtual/block", "loop0", "7:0", None),
        ] {
            let dir = sys.join("devices").join(at).join(name);
            std::fs::create_dir_all(dir.join("slaves")).unwrap();
            under.iter().for_each(|u| std::fs::write(dir.join("slaves").join(u), "").unwrap());
            for link in [sys.join("class/block").join(name), sys.join("dev/block").join(number)] {
                std::os::unix::fs::symlink(&dir, link).unwrap();
            }
        }
        let looked = |disks: &[(u32, u32)]| {
            let disks: Vec<_> = disks.iter().map(|(major, minor)| (sys.clone(), libc::makedev(*major, *minor))).collect();
            let mut pauses = 0;
            // Long after any other look, so that each is waited for anew.
            (gone_soon(&disks, Instant::now() + STAYS, || pauses += 1), pauses)
        };
        let inside = [looked(&[(8, 17)]), looked(&[(253, 0)]), looked(&[(8, 17), (253, 0)])];
        let outside = [looked(&[(8, 33)]), looked(&[(253, 1)]), looked(&[(7, 0)]), looked(&[(8, 17), (8, 33)])];
        std::fs::remove_dir_all(&sys).unwrap();
        assert_eq!(inside, [(false, 0); 3]);
        assert_eq!(outside, [(false, LOOKS); 4]);
    }

    /// The same by the whole path, of a file read (`unread`) and of one written (`told`), their folder
    /// still answering. Another error is not waited on.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_stick_gone_a_moment_after_is_said() {
        let dir = std::env::temp_dir().join(format!("eyecansee-gone-moment-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let eio = "made up (os error 5)";
        for how in ["read", "written", "stays", "another"] {
            let stick = dir.join(how);
            std::fs::create_dir_all(&stick).unwrap();
            pretend::on_disk(&stick, move |sys| match how {
                "another" => panic!("waited on"),
                "stays" => {}
                _ => pretend::gone_from(sys),
            });
            let said = match how {
                "written" => told(&stick.join("a.jpg"), eio.into()),
                "another" => told(&stick.join("a.jpg"), "made up (os error 28)".into()),
                _ => rt.block_on(unread(&op, &format!("{how}/a.jpg"), Err::<(), _>(("error-detail", eio.into())))).unwrap_err().1,
            };
            assert_eq!(said.ends_with(GONE), matches!(how, "read" | "written"), "{how}: {said}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The errors of a stick pulled out, as they came (Kubuntu, 28/12): the library of the trash, a
    /// rename, a new folder. Made-up names.
    const PULLED_OUT: [&str; 3] = [
        r#"Error during a `trash` operation: FileSystem { path: "/made-up/a.jpg", source: Os { code: 2, kind: NotFound, message: "No such file or directory" } }"#,
        "No such file or directory (os error 2)",
        "Unexpected (temporary) at create_dir, context: { service: fs, path: made-up/new/ } => uncategorized error, source: Input/output error (os error 5)",
    ];

    /// D458: a command on a stick pulled out says so, whatever its error, also when the disk goes only
    /// between two looks at it; the error stays as it came with the disk there, its folder deleted too.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_command_on_a_stick_pulled_out_says_so() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let dir = std::env::temp_dir().join(format!("eyecansee-undone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = dir.canonicalize().unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mut n = 0;
        for how in ["at once", "between two looks", "stays", "folder deleted"] {
            for raw in PULLED_OUT {
                for id in ["error-detail", crate::source::NOT_FOUND] {
                    n += 1;
                    let (stick, looks) = (dir.join(format!("stick{n}")), AtomicU32::new(0));
                    std::fs::create_dir_all(&stick).unwrap();
                    let sys = pretend::on_disk(&stick, move |sys| {
                        if how == "between two looks" && looks.fetch_add(1, Ordering::Relaxed) == 2 {
                            pretend::gone_from(sys);
                        }
                    });
                    if how == "at once" {
                        pretend::gone_from(&sys);
                    }
                    let path = if how == "folder deleted" { "deleted/a.jpg" } else { "a.jpg" };
                    let came = Err::<(), _>((id, raw.to_string()));
                    let said = rt.block_on(undone(&op, &format!("stick{n}/{path}"), came.clone()));
                    let gone = matches!(how, "at once" | "between two looks");
                    assert_eq!(said, if gone { Err(("error-detail", GONE.to_string())) } else { came }, "{how}: {raw}");
                }
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// An error that says what is wrong with the file itself, its disk there, is said at once; one that a stick pulled out
    /// gives waits for it to go (`LOOKS`).
    #[cfg(target_os = "linux")]
    #[test]
    fn an_error_of_the_file_itself_is_not_waited_on() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let dir = std::env::temp_dir().join(format!("eyecansee-stick-codes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let looks = |code: i32| {
            let (stick, looks) = (dir.join(format!("stick{code}")), std::sync::Arc::new(AtomicU32::new(0)));
            std::fs::create_dir_all(&stick).unwrap();
            let counted = looks.clone();
            pretend::on_disk(&stick, move |_| _ = counted.fetch_add(1, Ordering::Relaxed));
            assert!(!out(&stick.join("a.jpg"), &std::io::Error::from_raw_os_error(code).to_string()), "{code}: the disk is there");
            looks.load(Ordering::Relaxed)
        };
        let of_the_file = [libc::EINVAL, libc::EACCES, libc::ENAMETOOLONG, libc::ENOSPC].map(looks);
        let of_a_stick = [libc::ENOENT, libc::EIO, libc::ENXIO, libc::ENODEV, libc::EROFS, libc::EEXIST].map(looks);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((of_the_file, of_a_stick), ([0; 4], [LOOKS; 6]));
    }

    /// The same on every system, by `lost`: a name taken, what was done, a phone and a server are left as
    /// they are.
    #[test]
    fn only_a_command_that_failed_on_a_disk_is_looked_into() {
        let dir = std::env::temp_dir().join(format!("eyecansee-undone-pulled-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&dir);
        std::fs::create_dir_all(dir.join("stick")).unwrap();
        let disk = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        // As the store tells it: on Windows its root is canonical (`\\?\C:\`).
        pretend::pull(&disk.local_file("stick").unwrap());
        let phone = Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new("eyecansee-test-no-phone")));
        let server = Store::Ftp(crate::ftp::Server::shared(crate::ftp::tests::fake::start().0));
        let rt = tokio::runtime::Runtime::new().unwrap();
        let after = |op: &Store, r: Result<(), Error>| rt.block_on(undone(op, "stick/a.jpg", r));
        for raw in PULLED_OUT {
            let came = Err(("error-detail", raw.to_string()));
            assert_eq!(after(&disk, came.clone()), Err(("error-detail", GONE.to_string())), "{raw}");
            assert_eq!([after(&phone, came.clone()), after(&server, came.clone())], [came.clone(), came], "{raw}");
        }
        let taken = Err(("error-exists", "a.jpg".to_string()));
        assert_eq!([after(&disk, taken.clone()), after(&disk, Ok(()))], [taken, Ok(())]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `told` marks only an input/output error, FFmpeg's too, of a file whose folder went away; not where
    /// it is still there, nor under gvfs, a phone or a share.
    #[cfg(target_os = "linux")]
    #[test]
    fn only_an_input_output_error_is_told_gone() {
        let dir = std::env::temp_dir().join(format!("eyecansee-gone-told-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let marked = |file: &Path, e: &str| {
            let said = told(file, e.to_string());
            assert!(said.starts_with(e), "the raw text stays: {said}");
            said.ends_with(GONE)
        };
        let (raw, ffmpeg) = ("made up (os error 5)", "Error writing trailer: Input/output error");
        let away = dir.join("stick/a.jpg");
        assert!(marked(&away, raw) && marked(&away, ffmpeg));
        assert!(!marked(&away, "made up (os error 28)") && !marked(&away, "made up"));
        assert!(!marked(&dir.join("a.jpg"), raw), "its folder is there");
        for phone in ["mtp:host=FAKE_PHONE", "gphoto2:host=FAKE_CAMERA"] {
            assert!(!marked(Path::new(&format!("/run/user/0/gvfs/{phone}/DCIM/a.jpg")), raw), "{phone}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// D434: a letter that is no longer there is a disk unplugged; not one that is, a share, nor a volume
    /// without a letter. As `GetDriveTypeW` says it; all made up.
    #[test]
    fn a_windows_drive_gone() {
        use crate::win_root::{DRIVE_FIXED, DRIVE_REMOVABLE};
        let never = |root: &str| -> Option<i32> { panic!("{root}: asked") };
        assert!(root_gone(r"E:\", Some(1), None, never) && root_gone(r"\\?\E:\", Some(1), None, never));
        for kind in [DRIVE_REMOVABLE, DRIVE_FIXED] {
            assert!(!root_gone(r"E:\", Some(kind), None, |_| None), "{kind}: it answers");
        }
        // 4: a drive of the network.
        for kind in [None, Some(4)] {
            assert!(!root_gone(r"E:\", kind, None, never), "{kind:?}");
        }
        for root in [r"\\fake-host\share\", r"\\?\UNC\fake-host\share\", r"\\?\Volume{0000-1111}\", ""] {
            assert!(!root_gone(root, Some(1), None, never), "{root}");
        }
    }

    /// A stick pulled out whose letter is still there: 55 is enough of a disk of this computer (as 433),
    /// the root not asked; not of a share or a drive of the network, which are not asked either.
    #[test]
    fn a_windows_letter_left_with_55() {
        use crate::win_root::{DRIVE_FIXED, DRIVE_REMOVABLE};
        let never = |root: &str| -> Option<i32> { panic!("{root}: asked") };
        for code in [55, 433] {
            for (root, kind) in [(r"E:\", DRIVE_REMOVABLE), (r"\\?\E:\", DRIVE_FIXED)] {
                assert!(root_gone(root, Some(kind), Some(code), never), "{root}, {code}");
            }
            for (root, kind) in [(r"Z:\", Some(4)), (r"\\fake-host\share\", None), (r"\\fake-host\share\", Some(4)), (r"\\?\UNC\fake-host\share\", Some(DRIVE_FIXED))] {
                assert!(!root_gone(root, kind, Some(code), never), "{root}, {kind:?}, {code}");
            }
        }
    }

    /// The codes that may be of a disk that fails, or of a file deleted (2, 3), and an error without one:
    /// gone only if the root says so, asked once, itself not found too (the letter just went); one that
    /// answers, or gives a doubtful code, is there.
    #[test]
    fn a_windows_letter_left_with_another_code() {
        for code in [Some(31), Some(1117), Some(21), Some(1006), Some(1112), Some(2), Some(3), None] {
            for (says, gone) in [(None, false), (Some(31), false), (Some(1117), false), (Some(21), false), (Some(5), false), (Some(2), true), (Some(3), true), (Some(55), true), (Some(433), true), (Some(1167), true), (Some(1617), true)] {
                let asked = std::cell::Cell::new(0);
                let ask = |_: &str| {
                    asked.set(asked.get() + 1);
                    says
                };
                assert_eq!((root_gone(r"E:\", Some(crate::win_root::DRIVE_REMOVABLE), code, ask), asked.get()), (gone, 1), "{code:?}, the root {says:?}");
            }
        }
    }

    /// D485: a folder typed where the desktop mounts the disks is said of the disk, also one that was never
    /// there; anywhere else the address is to be checked. Nor is it said of a folder of another user, which
    /// the system refuses. Made-up names; nothing of this computer is looked at.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_folder_typed_where_disks_are_mounted() {
        let gone = |above: &str| unmounted(above, &format!("{above}MADE-UP/out"), Some("/"), || panic!("{above}: looked into"));
        assert!(gone("/run/media/someone/") && gone("/media/someone/") && !gone("/home/someone/"));
        assert!(may_be_gone(crate::source::ADDRESS_MISSING, None) && may_be_gone("error-path", Some(libc::EIO)));
        assert!(!may_be_gone("error-path", Some(libc::EACCES)) && !may_be_gone("error-no-host", None));
    }

    /// A folder typed on a letter without a disk: the address is to be checked, unless the letter was a
    /// disk of this computer before in this run. The folder is made up.
    #[cfg(windows)]
    #[test]
    fn a_folder_on_a_letter_gone_only_if_it_was_seen() {
        let none = |root: &String| crate::win_root::drive_kind(root.encode_utf16().collect()) == devices::DRIVE_NO_ROOT_DIR;
        let root = ('J'..='U').map(|letter| format!(r"{letter}:\")).find(none).expect("a letter free");
        let said = || opened(&format!(r"{root}made-up\")).err().map(|(id, _)| id);
        assert_eq!(said(), Some(crate::source::ADDRESS_MISSING));
        crate::win_root::seen(&root);
        assert_eq!(opened(&format!(r"{root}made-up\")).err(), Some(("error-detail", GONE.to_string())));
    }

    /// The same on Windows, by the whole path: a file of a disk that is there, and one of a share.
    #[cfg(windows)]
    #[test]
    fn a_code_told_on_windows() {
        let here = std::env::temp_dir().join("eyecansee-made-up.jpg");
        let marked = |file: &Path, code: i32| told(file, format!("made up (os error {code})")).ends_with(GONE);
        assert!(marked(&here, 55));
        for code in [31, 1117, 21, 1006, 1112, 2, 3] {
            assert!(!marked(&here, code), "{code}: the disk is there");
        }
        assert!(!marked(Path::new(r"\\fake-host\share\a.jpg"), 55), "a share");
    }

    /// D434: any error of a file whose disk is gone is of the disk: without a name for a work on many
    /// files, with it for one. With the disk there, or after Cancel, the error stays; and one that says
    /// so already is enough.
    #[test]
    fn a_disk_gone_stops_a_work() {
        let dir = std::env::temp_dir().join(format!("eyecansee-disk-stops-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("disk/album")).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let places = [(&op, "a.jpg"), (&op, "disk/album/")];
        let many = Some(("error-detail", GONE.to_string()));
        let errors = [("error-detail", "made up (os error 3)"), (crate::source::NOT_FOUND, "made up"), ("batch-failed", "a.mp4: batch-failed-unreadable\u{1}")].map(|(id, e)| (id, e.to_string()));
        for e in &errors {
            assert_eq!((stops(&places, e, None), stops(&places, e, Some("a.mp4"))), (None, None), "{e:?}: the disk is there");
        }
        for said in [("error-detail", format!("made up{GONE}")), fault::job_failed("a.mp4", GONE)] {
            assert_eq!((stops(&places, &said, None), stops(&places, &said, Some("b.mp4"))), (many.clone(), Some(said.clone())));
        }
        std::fs::remove_dir(dir.join("disk/album")).unwrap();
        assert_eq!(stops(&places, &errors[0], None), None, "a folder deleted, its disk there");
        pretend::pull(&dir.canonicalize().unwrap().join("disk"));
        for e in &errors {
            assert_eq!((stops(&places, e, None), stops(&places, e, Some("a.mp4"))), (many.clone(), Some(fault::job_failed("a.mp4", GONE))), "{e:?}");
            assert_eq!(stops(&places[..1], e, None), None, "{e:?}: another disk");
        }
        assert_eq!(stops(&places, &("error-cancelled", String::new()), None), None);
        std::fs::remove_dir_all(&dir).unwrap();
        for (lang, one, all) in [("en", "a.mp4: the disk was disconnected", "The disk was disconnected."), ("it", "a.mp4: il disco è stato scollegato", "Il disco è stato scollegato.")] {
            let i18n = crate::i18n::I18n::new(lang);
            let said = |(id, detail): Error| i18n.error(id, &detail);
            assert_eq!((said(fault::job_failed("a.mp4", &format!("batch-failed-unreadable\u{1}{GONE}"))), said(many.clone().unwrap())), (one.to_string(), all.to_string()));
        }
    }

    /// D434: a file read from a disk that was unplugged, whole or in part, is said of the disk, in the
    /// viewer too; one deleted from a disk that is there is not. Made-up names.
    #[test]
    fn a_read_from_a_disk_gone() {
        let dir = std::env::temp_dir().join(format!("eyecansee-disk-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("disk")).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let read = || [rt.block_on(op.read("disk/a.jpg")).unwrap_err(), rt.block_on(op.read_range("disk/a.jpg", 0, 9)).unwrap_err()];
        let there = read();
        assert!(there.iter().all(|(id, e)| *id == crate::source::NOT_FOUND && !e.contains(GONE)), "{there:?}");
        pretend::pull(&dir.canonicalize().unwrap().join("disk"));
        let gone = read();
        std::fs::remove_dir_all(&dir).unwrap();
        for (lang, said, viewer) in [
            ("en", "\"a.jpg\": the disk was disconnected.", "Cannot open a.jpg\nThe disk was disconnected."),
            ("it", "\"a.jpg\": il disco è stato scollegato.", "Impossibile aprire a.jpg\nIl disco è stato scollegato."),
        ] {
            let i18n = crate::i18n::I18n::new(lang);
            for (id, e) in &gone {
                assert_eq!((i18n.error(id, e).as_str(), i18n.cannot_load("a.jpg", e).as_str()), (said, viewer));
            }
        }
    }

    /// A file that cannot be opened again (here it is not there) is no error of its writer.
    #[test]
    fn a_wait_that_cannot_be_made_stops_nothing() {
        let file = std::env::temp_dir().join(format!("eyecansee-stick-not-there-{}", std::process::id()));
        let mut steps = Steps { file, since: 0, stick: Some(true) };
        let r = tokio::runtime::Runtime::new().unwrap().block_on(steps.wrote_by_path(STEP as usize));
        assert!(r.is_ok(), "{r:?}");
    }

    /// A step is waited for when it is full, whatever the size of the writes; never elsewhere.
    #[test]
    fn a_wait_every_step() {
        let mut steps = Steps { file: PathBuf::new(), since: 0, stick: Some(true) };
        let full = (0..32).filter(|_| steps.full(1 << 20)).count();
        assert_eq!(full as u64, (32 << 20) / STEP);
        assert!(!steps.full(STEP as usize - 1) && steps.full(1));
        let mut elsewhere = Steps { file: PathBuf::new(), since: 0, stick: Some(false) };
        assert!((0..32).all(|_| !elsewhere.full(1 << 20)));
    }
}
