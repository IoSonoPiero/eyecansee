//! EyeCanSee's own code kept in memory when it is read from an AppImage. That file is mounted by a small
//! program of its own (FUSE), which the end of the session may stop before EyeCanSee: opened from the
//! menu of Plasma 5 it is left among the processes of the panel, and goes with it. From then on the first
//! page of code never read before ends EyeCanSee (SIGBUS), and a Save half way was lost. So every page of
//! the program and of its libraries is read once as it starts, and again at each Save: for the libraries
//! loaded since, and for what the system took back. Nothing ever waits for it.
//! Not a promise: short of memory the system may still take those pages back, and before Linux 5.14 they
//! cannot be asked for (`MADV_POPULATE_READ`): there all stays as without this.
//! Nothing here may panic, as in `save_end`.

use std::io::Error;
use std::os::unix::fs::MetadataExt;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// The device of the program's file, as `/proc/self/maps` writes it, when it is on a FUSE mount. Looked at
/// once, as the program starts: a Save must not wait for an answer of that mount.
static FUSE: LazyLock<Option<String>> = LazyLock::new(|| {
    // SAFETY: a plain structure filled by the call; the path ends with its NUL.
    let fuse = unsafe {
        let mut fs: libc::statfs = std::mem::zeroed();
        libc::statfs(c"/proc/self/exe".as_ptr(), &mut fs) == 0 && fs.f_type == libc::FUSE_SUPER_MAGIC
    };
    let dev = std::fs::metadata("/proc/self/exe").ok().filter(|_| fuse)?.dev();
    Some(format!("{:02x}:{:02x}", libc::major(dev), libc::minor(dev)))
});

/// Whether the pages are being read now.
static BUSY: AtomicBool = AtomicBool::new(false);

/// `BUSY` until dropped, also by a thread that did not start.
struct Turn;

impl Drop for Turn {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

/// The pages read on a thread of their own, unless they are being read already. Nothing outside FUSE
/// (packages, Flatpak, an AppImage unpacked).
pub(crate) fn keep() {
    #[cfg(test)]
    tests::ASKED.fetch_add(1, Ordering::Relaxed);
    let Some(dev) = FUSE.as_deref() else { return };
    if BUSY.swap(true, Ordering::Acquire) {
        return;
    }
    let turn = Turn;
    let read = move || {
        let _turn = turn;
        let begun = std::time::Instant::now();
        // Not always UTF-8: it has the paths.
        let maps = std::fs::read("/proc/self/maps").unwrap_or_default();
        let zones = ranges(&String::from_utf8_lossy(&maps), dev);
        let (bytes, errors) = read_in(&zones);
        log!("own code: {} MiB kept in memory in {} ms, {} of {} parts not read {:?}", bytes >> 20, begun.elapsed().as_millis(), errors.len(), zones.len(), errors.first());
    };
    if let Err(e) = std::thread::Builder::new().name("own code".into()).spawn(read) {
        log!("own code: not kept in memory: {e}");
    }
}

/// Where the readable parts of the files of `dev` are, start and end, from the text of `/proc/self/maps`.
fn ranges(maps: &str, dev: &str) -> Vec<(usize, usize)> {
    let range = |line: &str| {
        // "start-end rwxp offset device inode path"
        let mut words = line.split_ascii_whitespace();
        let (start, end) = words.next()?.split_once('-')?;
        let ours = words.next()?.starts_with('r') && words.nth(1)? == dev;
        ours.then_some((usize::from_str_radix(start, 16).ok()?, usize::from_str_radix(end, 16).ok()?))
    };
    maps.lines().filter_map(range).collect()
}

/// The pages of `zones` read into memory: the bytes of the zones read whole, and an error for each other.
/// Only by `madvise`: a page read by hand once the mount is gone would end the program here.
fn read_in(zones: &[(usize, usize)]) -> (usize, Vec<Error>) {
    let (mut bytes, mut errors) = (0, Vec::new());
    for (start, end) in zones {
        let len = end - start;
        // SAFETY: it only reads pages in, and changes none. A zone gone meanwhile, or whose file cannot be
        // read any more, is an error, not a signal.
        if unsafe { libc::madvise(*start as *mut libc::c_void, len, libc::MADV_POPULATE_READ) } == 0 {
            bytes += len;
        } else {
            errors.push(Error::last_os_error());
        }
    }
    (bytes, errors)
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::FileExt;
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::audit_family_1::own_folder;

    /// How many times `keep` was called in this process.
    pub(super) static ASKED: AtomicUsize = AtomicUsize::new(0);

    const PAGES: usize = 8;

    fn page() -> usize {
        // SAFETY: only a number asked for.
        unsafe { libc::sysconf(libc::_SC_PAGESIZE) as usize }
    }

    /// A made-up file of `PAGES` pages, mapped to be read and never read yet; it stays mapped.
    fn mapped(name: &str) -> (File, (usize, usize)) {
        let path = std::env::temp_dir().join(format!("eyecansee-own-code-{name}-{}", std::process::id()));
        std::fs::write(&path, vec![7; PAGES * page()]).unwrap();
        let file = File::options().read(true).write(true).open(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        // SAFETY: a new mapping, where the system wants it, of a file open now.
        let at = unsafe { libc::mmap(std::ptr::null_mut(), PAGES * page(), libc::PROT_READ, libc::MAP_PRIVATE, file.as_raw_fd(), 0) };
        assert_ne!(at, libc::MAP_FAILED, "{}", Error::last_os_error());
        (file, (at as usize, at as usize + PAGES * page()))
    }

    /// How many pages of a zone this process has at hand (the top bit of each entry). Not `mincore`: it
    /// counts what is in the system's cache, where a file just written is already.
    fn at_hand((start, end): (usize, usize)) -> usize {
        let mut entries = vec![0; (end - start) / page() * 8];
        File::open("/proc/self/pagemap").unwrap().read_exact_at(&mut entries, (start / page() * 8) as u64).unwrap();
        entries.as_chunks::<8>().0.iter().filter(|e| u64::from_ne_bytes(**e) >> 63 == 1).count()
    }

    /// Only the parts of the device asked for that can be read; the paths, with blanks too, count for nothing.
    #[test]
    fn the_readable_parts_of_one_device() {
        let maps = "\
1000-2000 r--p 00000000 00:a0 7                          /made up/a folder/eyecansee
2000-4000 r-xp 00001000 00:a0 7                          /made up/a folder/eyecansee
4000-5000 ---p 00003000 00:a0 7                          /made up/a folder/eyecansee
5000-6000 rw-p 00004000 00:a0 7                          /made up/a folder/eyecansee
6000-7000 rw-p 00000000 00:00 0                          [heap]
7000-8000 r-xp 00000000 00:1b 8                          /made up/r--p 00:a0 9/other.so
8000-9000 r--p 00000000 00:00 0
not a line of it
7f00deadb000-7f00deadd000 r--s 00000000 00:a0 9          /made up/lib.so (deleted)
";
        assert_eq!(ranges(maps, "00:a0"), [(0x1000, 0x2000), (0x2000, 0x4000), (0x5000, 0x6000), (0x7f00_dead_b000, 0x7f00_dead_d000)]);
    }

    #[test]
    fn every_page_is_read_in() {
        let (_file, zone) = mapped("whole");
        assert_eq!(at_hand(zone), 0, "read before it was asked for");
        let (bytes, errors) = read_in(&[zone]);
        assert!(bytes == PAGES * page() && errors.is_empty(), "{bytes} bytes, {errors:?}");
        assert_eq!(at_hand(zone), PAGES);
    }

    /// As with the mount gone half way: a file cut after it was mapped is an error, not the end of the
    /// process, and the zone after it is read the same. In a process of its own, which a signal would end.
    #[test]
    fn a_file_gone_is_an_error_not_a_signal() {
        if own_folder("save_end::code::tests::a_file_gone_is_an_error_not_a_signal") {
            return;
        }
        let ((cut, gone), (_file, whole)) = (mapped("cut"), mapped("after"));
        cut.set_len(page() as u64).unwrap();
        let (bytes, errors) = read_in(&[gone, whole]);
        assert!(bytes == PAGES * page() && errors.len() == 1, "{bytes} bytes, {errors:?}");
        assert_eq!(at_hand(whole), PAGES);
    }

    /// A Save asks for it once, and outside FUSE, as here, nothing is begun. In a process of its own, as
    /// the saves of the other tests ask too.
    #[test]
    fn asked_once_by_a_save_and_nothing_outside_fuse() {
        if own_folder("save_end::code::tests::asked_once_by_a_save_and_nothing_outside_fuse") {
            return;
        }
        let saved = tokio::runtime::Runtime::new().unwrap().block_on(crate::save_end::under_way(async { "saved" }));
        assert_eq!((saved, ASKED.load(Ordering::Relaxed)), ("saved", 1));
        assert!(FUSE.is_none() && !BUSY.load(Ordering::Relaxed), "the tests run from a FUSE mount? {:?}", *FUSE);
    }
}
