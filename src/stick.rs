//! Files written on a USB stick reach it a step at a time (USBW). The system takes the data of a
//! file in its memory far faster than a stick writes it: a copy of 2 GB said "100%, 0 s left" for
//! minutes, with nearly all of it still to be written, and Cancel had nothing left to stop. Every
//! `STEP` bytes the writer waits here until they are on the stick, so what the copy box counts is
//! there. Only sticks and cards that Linux calls removable: disks inside and USB SSDs are fast,
//! and stay as they were.

use std::fs::File;
use std::path::{Path, PathBuf};

use crate::devices;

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
    /// of who opened it, so the same one opened again does. Off the threads of the runtime.
    pub(crate) async fn wrote_by_path(&mut self, n: usize) -> std::io::Result<()> {
        if !self.full(n) {
            return Ok(());
        }
        let file = self.file.clone();
        tokio::task::spawn_blocking(move || wait(&File::options().write(true).open(&file)?, &file)).await.map_err(std::io::Error::other)?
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

fn wait(f: &File, file: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    pretend::waited(f, file);
    #[cfg(not(test))]
    let _ = file;
    f.sync_data()
}

/// Is `file` of this computer on a USB stick? Only the mount table, the links on this computer
/// and /sys are read, never a share. Not looked for on Windows, which by default does not keep in
/// memory what it writes on a removable disk [Unverified].
pub(crate) fn on_stick(file: &Path) -> bool {
    #[cfg(test)]
    if pretend::stick(file) {
        return true;
    }
    if cfg!(windows) {
        return false;
    }
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    stick_in(&mounts, Path::new("/sys/class/block"), &devices::real_on_this_computer(file))
}

/// `on_stick` with the mount table `mounts`, and `block` in place of /sys/class/block. On USB as
/// well as removable: a SATA disk in a hot-swap bay can be called removable too.
fn stick_in(mounts: &str, block: &Path, file: &Path) -> bool {
    let Some(dev) = devices::disk_of(mounts, &file.to_string_lossy()).and_then(|d| d.strip_prefix("/dev/")) else { return false };
    devices::external_in(block, dev) && removable(block, dev)
}

/// What /sys says of the disk of `dev`: a partition (`sda1`) is a folder inside its disk's (`sda`),
/// the only one with the answer.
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
    type Seen = std::sync::Arc<dyn Fn() + Send + Sync>;
    static SEEN: Mutex<Vec<(PathBuf, Seen)>> = Mutex::new(Vec::new());

    /// `dir` is a stick from now on.
    pub(crate) fn plug(dir: &Path) {
        STICKS.lock().unwrap().push(dir.to_path_buf());
    }

    pub(super) fn stick(file: &Path) -> bool {
        STICKS.lock().unwrap().iter().any(|s| file.starts_with(s))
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
