//! The encrypted file read again from the disk, decrypted whole and compared, byte by byte, with the
//! originals. Only what passes here (`Checked`) may cost the originals anything.

use std::cell::RefCell;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use super::archive::{self, zip_error};
use super::list::{self, List, Original, Stamp};
use super::unfinished::Print;
use super::{Error, Left, PIECE, Phase, Progress, SecretString, aged};

/// The originals found, as they are now, in an encrypted file. Made only by `check`.
#[derive(Debug)]
pub(crate) struct Checked {
    pub(super) items: Vec<Original>,
    /// The encrypted file, and how it was when it was read last; `None`: read again, it was not whole.
    sealed: (PathBuf, RefCell<Option<Stamp>>),
    /// The SHA-256 of what was written in it, once it has its own name.
    print: Option<Print>,
}

impl Checked {
    /// The encrypted file is `path` now: its own name, given once it was checked; `print`: the
    /// SHA-256 of what was written in it. Refused when what
    /// is there is not the file that was read: nobody deletes it, so said as changed, not as
    /// `Error::Different`.
    pub(super) fn named(self, path: &Path, print: Print) -> Result<Self, Error> {
        let (_, now) = list::open(path).map_err(|e| Error::Read(path.into(), e))?;
        if !self.sealed.1.borrow().as_ref().is_some_and(|was| was.renamed(&now)) {
            return Err(Error::Changed(path.into()));
        }
        Ok(Self { sealed: (path.into(), RefCell::new(Some(now))), print: Some(print), ..self })
    }

    /// Each original as the listing of any folder that leads to it has it: its name alone, its size, its date.
    pub(crate) fn seen(&self) -> std::collections::HashMap<PathBuf, crate::source::File> {
        let listed = |one: &Original| {
            let modified = one.stamp.modified.and_then(crate::source::listed_date)?;
            Some((one.path.clone(), crate::source::File { path: one.path.file_name()?.to_string_lossy().into_owned(), size: one.stamp.len, modified }))
        };
        self.items.iter().filter(|one| !one.dir).filter_map(listed).collect()
    }

    /// What tells later that the encrypted file is whole: its path, its size, its SHA-256.
    pub(super) fn whole(&self) -> Option<(&Path, u64, &str)> {
        Some((&self.sealed.0, self.sealed.1.borrow().as_ref()?.len, self.print.as_deref()?))
    }

    /// Whether the encrypted file is still there, as it was read, or why an original stays: without it they
    /// are the only copy. One only marked since, as a program that keeps the folder in step does (the same
    /// file, as long and with the same date, but touched: R15.1), is read again whole from the disk, and is
    /// good only if every byte is still the one written.
    pub(super) fn still_there(&self, p: &Progress) -> Result<(), Left> {
        let path = &self.sealed.0;
        let Some(was) = self.sealed.1.borrow().clone() else { return Err(Left::NoCopy) };
        let marked = match (there(path, &was), &self.print) {
            (Err(Left::NoCopy), Some(print)) if list::open(path).is_ok_and(|(_, now)| was.renamed(&now)) => print,
            (as_it_is, _) => return as_it_is,
        };
        log!("crypt: the encrypted file {path:?} was touched: read again");
        // It can be marked again while it is read.
        for _ in 0..3 {
            forget_cached(path);
            let now = super::unfinished::whole_now(path, (was.len, marked), || p.stopped().is_err());
            if p.stopped().is_err() {
                return Err(Left::Stopped);
            }
            match now {
                Ok(now) if was.renamed(&now) => {
                    *self.sealed.1.borrow_mut() = Some(now);
                    return Ok(());
                }
                Ok(_) => break,
                Err(why) => log!("crypt: {why}"),
            }
        }
        *self.sealed.1.borrow_mut() = None;
        Err(Left::NoCopy)
    }
}

/// Whether the encrypted file at `path` is as `stamp` says. One that is there and cannot be opened, being
/// written by another program (Windows) say, is told with the system's words, not as gone or changed.
pub(super) fn there(path: &Path, stamp: &Stamp) -> Result<(), Left> {
    match list::open(path) {
        Ok((_, now)) if now == *stamp => Ok(()),
        Err(e) if path.symlink_metadata().is_ok_and(|m| m.is_file()) => Err(Left::hidden(path, &e.to_string())),
        _ => Err(Left::NoCopy),
    }
}

/// Compares the encrypted `sealed` with the originals of `list`, all of them and nothing else.
pub(super) fn check(sealed: &Path, password: &SecretString, list: List, archive: bool, p: &Progress) -> Result<Checked, Error> {
    p.start(Phase::Checking, list.size());
    forget_cached(sealed);
    let (_, stamp) = list::open(sealed).map_err(|e| Error::Read(sealed.into(), e))?;
    let mut plain = aged::open(sealed, password)?;
    if archive {
        let ours = archive::is_ours(&mut plain, sealed)?;
        // The names as a decryption looks at them: an archive it would refuse is found here.
        let (mut zip, entries) = archive::entries(plain, sealed)?;
        if !ours || entries.len() != list.items.len() {
            return Err(Error::Different(sealed.into()));
        }
        for (i, (one, entry)) in list.items.iter().zip(&entries).enumerate() {
            if one.entry != entry.name || one.dir != entry.dir || (!one.dir && one.stamp.len != entry.size) {
                return Err(Error::Different(one.path.clone()));
            }
            if !one.dir {
                let at = p.done.load(Ordering::Relaxed);
                compare(&mut zip.by_index(i).map_err(|e| zip_error(e, sealed, at))?, one, sealed, p)?;
            }
        }
    } else {
        compare(&mut plain, &list.items[0], sealed, p)?;
    }
    Ok(Checked { items: list.items, sealed: (sealed.into(), RefCell::new(Some(stamp))), print: None })
}

/// `copy`, what `sealed` holds of the original `one`, to its end, as that file is now.
fn compare(copy: &mut impl Read, one: &Original, sealed: &Path, p: &Progress) -> Result<(), Error> {
    p.at(&one.path);
    let read = |e| Error::Read(one.path.clone(), e);
    let (mut file, stamp) = list::open(&one.path).map_err(read)?;
    let changed = || Error::Changed(one.path.clone());
    if stamp != one.stamp {
        return Err(changed());
    }
    let (mut a, mut b) = (vec![0; PIECE], vec![0; PIECE]);
    loop {
        p.stopped()?;
        let n = full(copy, &mut a).map_err(|e| aged::read_error(e, sealed, p.done.load(Ordering::Relaxed)))?;
        let m = full(&mut file, &mut b).map_err(read)?;
        if a[..n] != b[..m] {
            let same = Stamp::of(&file).is_ok_and(|now| now == one.stamp);
            return Err(if same { Error::Different(one.path.clone()) } else { changed() });
        }
        if n == 0 {
            break;
        }
        p.moved(n);
    }
    if Stamp::of(&file).map_err(read)? != one.stamp {
        return Err(changed());
    }
    Ok(())
}

/// Fills `buf`, less only at the end.
fn full(from: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match from.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(m) => n += m,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

/// Asks the system to let go of what it keeps in memory of `path`, already on the disk: the next
/// read comes from the disk, and tells one that took the data and did not keep it.
pub(crate) fn forget_cached(path: &Path) {
    #[cfg(target_os = "linux")]
    if let Ok(file) = File::open(path) {
        // SAFETY: a plain call on a file open for its length.
        unsafe { libc::posix_fadvise(std::os::fd::AsRawFd::as_raw_fd(&file), 0, 0, libc::POSIX_FADV_DONTNEED) };
    }
    // A file opened without buffering loses what is kept of it, when nobody else has it open.
    #[cfg(windows)]
    {
        let mut how = File::options();
        how.read(true);
        std::os::windows::fs::OpenOptionsExt::custom_flags(&mut how, windows_sys::Win32::Storage::FileSystem::FILE_FLAG_NO_BUFFERING);
        drop(how.open(path));
    }
}
