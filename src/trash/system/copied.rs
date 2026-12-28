//! A file of a FAT or exFAT disk sent to the trash of that disk by a copy (D461, D462, 28/12/2026): no rename
//! there is safe, as two names of the same bytes, or none, are on the disk for a moment. The file is copied
//! next to "files" and "info", under a hidden name of ours that no desktop shows; its note is made only once the
//! copy is on the disk, then the copy takes its name, and only then the file goes. An error before that
//! leaves the file, and takes away what was made. A stick pulled out before that leaves the file whole, and
//! at most a hidden copy and a note with no file, which go when the folder is opened (`left::clear_copies`).

use std::fs::{File, FileTimes, Metadata};
use std::io::{ErrorKind, Read, Result, Seek, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::fat::{empty, make, not_here, numbered, parent, same, text};
use super::linux::note;
use crate::source::fat_names::{self, is};
use crate::source::{flag_refused, folder_on_disk, rename_flagged, rename_unflagged};

/// The largest file copied (D461, D462): a longer one would be minutes on a slow stick, for a moment of danger
/// as short.
const MOST: u64 = 256 << 20;

/// The beginning of the hidden name of a copy, before `mark` and a number.
const HIDDEN: &str = ".eyecansee-trash-";

/// Whether an item so is copied.
pub(super) fn copies(meta: &Metadata) -> bool {
    meta.is_file() && meta.len() <= MOST
}

/// What the hidden name of the copy of a file says of it: its place from the top of its disk, its size and its
/// date, to the 2 seconds FAT keeps. The same in every version.
pub(super) fn mark(place: &Path, was: &Metadata) -> Option<String> {
    let date = was.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() / 2;
    let mut all = place.as_os_str().as_bytes().to_vec();
    all.extend(format!("\0{}\0{date}", was.len()).bytes());
    Some(format!("{:x}", md5::compute(all)))
}

/// The `mark` in `name`, when it is one of ours.
pub(super) fn marked(name: &str) -> Option<&str> {
    let (mark, n) = name.strip_prefix(HIDDEN)?.split_once('-')?;
    let digits = !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    (digits && mark.len() == 32 && mark.bytes().all(|b| b.is_ascii_hexdigit())).then_some(mark)
}

/// `item`, open as `file`, sent to the trash `bin` of its disk, whose note says `place`; `mark`: its own. `None`:
/// not by a copy (no room, one that cannot be read, or is being written), it is as it was and nothing of ours is left.
/// With `stop` before the copy is on the disk it is given up, as after an error.
pub(super) fn send((file, item, was): (&File, &Path, &Metadata), bin: &Path, (place, mark): (&Path, &str), stop: &AtomicBool) -> Option<Result<()>> {
    let mut copy = match Copy::made(bin, mark) {
        Ok(copy) => copy,
        Err(e) => return not_here(item, bin, e),
    };
    let sent = copy.filled((file, item, was), stop).and_then(|()| copy.named(item, place, was)).and_then(|()| {
        #[cfg(test)]
        fat_names::steps::note("removed", item)?;
        // Written to since it was read: not whole in the trash.
        if same(file, item, was) { std::fs::remove_file(item) } else { Err(ErrorKind::ResourceBusy.into()) }
    });
    // `file` is open until the name is off the disk: only then its clusters are given back (`names_on_disk`).
    let Err(e) = sent else { return Some(fat_names::names_on_disk(parent(item))) };
    // Not there, or not known to be: the copy may be the only one.
    if copy.whole && item.symlink_metadata().is_err() {
        log!("{item:?} copied to {:?}, and no longer seen there: {e}", copy.at);
        return Some(Err(e));
    }
    let cancelled = e.get_ref().is_some_and(|e| e.to_string() == super::STOPPED);
    if copy.cleared() && !cancelled { not_here(item, bin, e) } else { Some(Err(e)) }
}

/// A copy being made in the trash `bin`.
struct Copy<'a> {
    bin: &'a Path,
    /// Open to read alone, and held (`flock`) as long as it is worked on: `left::clear_copies` leaves it.
    file: File,
    /// Its name now: the hidden one, then that of the trash.
    at: PathBuf,
    note: Option<PathBuf>,
    /// Under its name in the trash, all of it and its note on the disk.
    whole: bool,
}

impl<'a> Copy<'a> {
    /// The empty file, never one that is there.
    fn made(bin: &'a Path, mark: &str) -> Result<Self> {
        make(bin)?;
        // What is written in a folder made since the disk was mounted is of the folder above until that is written
        // once: always, as another program may have made the trash. Otherwise the hidden name erased by the rename
        // stayed on the disk next to the new one.
        folder_on_disk(parent(bin))?;
        for n in 1.. {
            let at = bin.join(format!("{HIDDEN}{mark}-{n}"));
            #[cfg(test)]
            fat_names::steps::note("made", &at)?;
            let file = match empty(&at, false) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                made => made?,
            };
            // Taken for one left behind, in the moment before it was held: it goes.
            if matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)) || !is(&file, &at) {
                continue;
            }
            return Ok(Copy { bin, file, at, note: None, whole: false });
        }
        Err(ErrorKind::AlreadyExists.into())
    }

    /// All that `item` is, `was` its state: its bytes, permissions and dates, on the disk.
    fn filled(&self, (mut file, item, was): (&File, &Path, &Metadata), stop: &AtomicBool) -> Result<()> {
        let go_on = || if stop.load(Ordering::Relaxed) { Err(std::io::Error::other(super::STOPPED)) } else { Ok(()) };
        #[cfg(test)]
        fat_names::steps::note("copied", &self.at)?;
        if crate::transfer::free_space(self.bin).is_some_and(|free| free < was.len()) {
            return Err(ErrorKind::StorageFull.into());
        }
        let mut copy = File::options().write(true).custom_flags(libc::O_NOFOLLOW).open(&self.at)?;
        if !is(&copy, &self.at) || !is(&self.file, &self.at) {
            return Err(ErrorKind::ResourceBusy.into());
        }
        file.rewind()?;
        let (mut buf, mut len) = (vec![0; 1 << 20], 0);
        loop {
            go_on()?;
            // One that cannot be read can still be renamed: not an error of the disk for `not_here`.
            let n = match file.read(&mut buf) {
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                read => read.map_err(|e| std::io::Error::other(format!("not read: {e}")))?,
            };
            if n == 0 {
                break;
            }
            copy.write_all(&buf[..n])?;
            len += n as u64;
        }
        if len != was.len() || !same(file, item, was) {
            return Err(ErrorKind::ResourceBusy.into());
        }
        crate::replace::keep(&copy, item, was);
        copy.set_times(FileTimes::new().set_accessed(was.accessed()?).set_modified(was.modified()?))?;
        self.table_first()?;
        fat_names::written(&copy, &self.at)?;
        // Closed before anything else is changed: a disk mounted with `flush` writes at the closing too.
        drop(copy);
        folder_on_disk(self.bin)?;
        go_on()
    }

    /// The first name free in the trash for `item`, as the crate looks for it: its note, on the disk, then the
    /// copy under that name, never over anything.
    fn named(&mut self, item: &Path, place: &Path, was: &Metadata) -> Result<()> {
        let (files, info) = (self.bin.join("files"), self.bin.join("info"));
        for n in 1.. {
            let name = numbered(item, n);
            let (note, held) = (note(self.bin, &name), files.join(&name));
            if held.symlink_metadata().is_ok() {
                continue;
            }
            let mut paper = match File::options().write(true).create_new(true).open(&note) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                made => made?,
            };
            self.note = Some(note.clone());
            paper.write_all(text(place).as_bytes())?;
            // The date of the file: a note of ours left with no file is told by that (`left`).
            if let Err(e) = was.modified().and_then(|date| paper.set_modified(date)) {
                log!("{note:?} without the date of {item:?}: {e}");
            }
            self.table_first()?;
            fat_names::written(&paper, &note)?;
            drop(paper);
            folder_on_disk(&info)?;
            match name_free(&self.at, &held) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    std::fs::remove_file(&note)?;
                    self.note = None;
                    continue;
                }
                done => done?,
            }
            self.at = held;
            // The hidden name goes from the disk before the other is written: never two of the same bytes.
            folder_on_disk(self.bin)?;
            fat_names::written(&self.file, &self.at)?;
            folder_on_disk(&files)?;
            self.whole = true;
            return Ok(());
        }
        Err(ErrorKind::AlreadyExists.into())
    }

    /// The clusters of a file just written, on the disk as taken before its name has them: the FAT of Linux writes
    /// the name of a file, with its size, before the table, and a stick pulled out between the two had a name on
    /// clusters not taken, which cannot be read. Any folder written takes the table with it; not the folder of the
    /// new name, which would be on the disk empty.
    fn table_first(&self) -> Result<()> {
        folder_on_disk(&self.bin.join("files")).map(drop)
    }

    /// What was made taken away, the item being in its place. Under the hidden name the note goes first: what
    /// cannot go is seen by no one. Under the other the copy does: one that cannot go keeps its note, and is a
    /// whole item of the trash. Whether nothing is left.
    fn cleared(&self) -> bool {
        let remove = |path: &Path| {
            let remove = || {
                #[cfg(test)]
                fat_names::steps::note("cleared", path)?;
                std::fs::remove_file(path)
            };
            let gone = remove();
            log!("{path:?}, made for the trash and given up, removed: {gone:?}");
            gone.is_ok() || path.symlink_metadata().is_err_and(|e| e.kind() == ErrorKind::NotFound)
        };
        let copy = || if is(&self.file, &self.at) { remove(&self.at) } else { self.at.symlink_metadata().is_err() };
        let note = || self.note.as_deref().is_none_or(remove);
        let gone = if self.at.parent() == Some(self.bin) { note() & copy() } else { copy() && note() };
        // The copy is open until its name is off the disk.
        let off = fat_names::names_on_disk(parent(&self.at)).inspect_err(|e| log!("{:?}, made for the trash and given up: its name not known to be off the disk: {e}", self.at));
        gone && off.is_ok()
    }
}

/// `from` renamed to `to`, of the same disk, never over anything: also where the disk cannot be asked for that.
/// `to` is not written to the disk.
fn name_free(from: &Path, to: &Path) -> Result<()> {
    let rename = || {
        #[cfg(test)]
        fat_names::steps::note("named", to)?;
        rename_flagged(from, to, libc::RENAME_NOREPLACE)
    };
    rename().or_else(|e| if flag_refused(&e) { rename_unflagged(from, to) } else { Err(e) })
}
