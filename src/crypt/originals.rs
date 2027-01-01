//! The originals destroyed, once they are in an encrypted file read again and compared (`Checked`,
//! which only `verify` makes): written over once and deleted where that helps, only deleted where the
//! disk would write elsewhere, never through a trash. Not one byte goes before that, and a file
//! changed since, or another one under its name, stays. A link is never followed nor deleted.

use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use ring::rand::{SecureRandom, SystemRandom};

use super::list::{self, Original, Stamp};
use super::verify::Checked;
use super::{Phase, Progress, disk, part, unfinished};
use crate::source::fat_names::{self, Going};

/// What can be said of the files deleted from a place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Promise {
    /// Written over in place on a disk with platters: programs that recover files read nothing.
    Gone,
    /// Written over, on a disk made of memory, or not known to have platters: those programs find
    /// nothing, a laboratory could still find old copies in the chips.
    Flash,
    /// Not to be promised.
    Unsure(Why),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Why {
    /// btrfs, ZFS: what is written over goes elsewhere, and snapshots keep the file. Only deleted.
    Snapshots,
    /// A file compressed or encrypted by NTFS, or with holes: written elsewhere too. Only deleted.
    Elsewhere,
    /// A disk not known. Written over all the same.
    UnknownDisk,
    /// The file has another name elsewhere, which keeps it. Only this name is deleted.
    OtherName,
}

/// Why an original is still there.
#[derive(Debug, PartialEq, Eq, Clone)]
pub(crate) enum Left {
    /// Another content, or another file, since it was compared: as it is.
    Changed,
    /// The encrypted file is not there any more, or is another one: as it is.
    NoCopy,
    /// Cancel, before its turn: as it is.
    Stopped,
    /// A folder with something in it that is not in the archive.
    NotEmpty,
    /// The system refused, with its words: as it is.
    Refused(String),
    /// Written over, all or in part, and then not deleted, with the system's words: what is there
    /// is ruined, and good only in the encrypted file.
    Ruined(String),
}

impl Left {
    /// Between where the file is now and the system's words, in a reason of `hidden`.
    pub(crate) const AT: char = '\u{2}';

    /// Not deleted, with the system's words `why`, and not given its own name back: it is at `hidden`. Also
    /// the encrypted file at `hidden`, refused by the system (`verify::there`).
    pub(crate) fn hidden(hidden: &Path, why: &str) -> Left {
        Left::Refused(format!("{}{}{why}", hidden.display(), Left::AT))
    }
}

/// What `destroy` did.
#[derive(Debug, Default)]
pub(crate) struct Destroyed {
    /// The files deleted, each with what can be said of it.
    pub(crate) gone: Vec<(PathBuf, Promise)>,
    pub(crate) left: Vec<(PathBuf, Left)>,
}

/// What can be said beforehand of the files of the folder `dir`.
pub(super) fn promise(dir: &Path) -> Promise {
    way_of(dir).1
}

/// `promise` of all `items`, the least that can be said of one: a folder by the disk it is on, which
/// can be another than that of the folder it is in.
pub(crate) fn promise_of(items: &[PathBuf]) -> Promise {
    // The pictures of the guide are taken in a folder in memory, of no disk known: they show the
    // usual case.
    if cfg!(feature = "shots") {
        return Promise::Flash;
    }
    let place = |i: &PathBuf| if i.is_dir() { i.clone() } else { i.parent().unwrap_or(Path::new("")).to_path_buf() };
    let places: std::collections::BTreeSet<PathBuf> = items.iter().map(place).collect();
    least(places.iter().map(|p| promise(p)))
}

pub(super) fn least(said: impl Iterator<Item = Promise>) -> Promise {
    let less = |p: &Promise| match p {
        Promise::Gone => 0,
        Promise::Flash => 1,
        Promise::Unsure(_) => 2,
    };
    said.max_by_key(less).unwrap_or(Promise::Unsure(Why::UnknownDisk))
}

fn way_of(dir: &Path) -> (bool, Promise) {
    way(disk::file_system(dir).as_deref(), disk::has_platters(dir))
}

/// Whether writing over a file helps on a disk with the file system `kind`, and what can be said.
pub(super) fn way(kind: Option<&str>, platters: bool) -> (bool, Promise) {
    match kind {
        Some("btrfs" | "zfs") => (false, Promise::Unsure(Why::Snapshots)),
        Some("ntfs" | "ntfs3" | "ext2" | "ext3" | "ext4" | "vfat" | "msdos" | "fat" | "fat32" | "exfat") => (true, if platters { Promise::Gone } else { Promise::Flash }),
        _ => (true, Promise::Unsure(Why::UnknownDisk)),
    }
}

/// Destroys the originals of `checked`; Cancel stops between two files.
pub(crate) fn destroy(checked: Checked, p: &Progress) -> Destroyed {
    destroy_with(checked, p, way_of)
}

pub(super) fn destroy_with(checked: Checked, p: &Progress, way: impl Fn(&Path) -> (bool, Promise)) -> Destroyed {
    let mut did = Destroyed::default();
    let size = checked.items.iter().filter(|i| !i.dir).map(|i| i.stamp.len).sum();
    p.start(Phase::Destroying, size);
    let mut ways: HashMap<PathBuf, (bool, Promise)> = HashMap::new();
    // Files with two names, both here: deleting the first changes when the other changed last.
    let mut seen: HashMap<Stamp, Stamp> = HashMap::new();
    // Of each of those, where it is in `did.gone` as having another name.
    let mut names: HashMap<&Stamp, Vec<usize>> = HashMap::new();
    // The names they are to have before they go, written down before the first is touched: one that is not
    // stays.
    let mut way_for = |path: &Path| *ways.entry(path.parent().unwrap_or(Path::new("")).to_path_buf()).or_insert_with_key(|dir| way(dir));
    let mut files: Vec<_> = checked.items.iter().filter(|i| !i.dir).map(|i| (i, hidden(&i.path), way_for(&i.path))).collect();
    let note = unfinished::write(&checked, &mut files);
    // On a stick their names are written off the disk together.
    let going = fat_names::going();
    for (one, hidden, way) in &files {
        let left = if p.stopped().is_err() {
            Left::Stopped
        } else if let Err(left) = checked.still_there(p) {
            left
        } else {
            p.at(&one.path);
            match hidden.as_deref().map_err(Left::clone).and_then(|hidden| file(one, hidden, *way, (&mut seen, &going), p)) {
                Ok(promise) => {
                    // With its last name goes what could be read under the names before it (audit 30/12 X30.5).
                    let names = names.entry(&one.stamp).or_default();
                    if promise != Promise::Unsure(Why::OtherName) {
                        names.drain(..).for_each(|at| did.gone[at].1 = promise);
                    } else {
                        names.push(did.gone.len());
                    }
                    did.gone.push((one.path.clone(), promise));
                    continue;
                }
                Err(left) => left,
            }
        };
        did.left.push((one.path.clone(), left));
    }
    drop(going);
    if note.is_some() {
        // Gone from the disk too before the note is, as far as it can be asked. One still there under a
        // hidden name was refused, and is told.
        ways.keys().for_each(|dir| _ = part::folder_on_disk(dir));
        part::forget(note.as_deref());
    }
    // Each folder after what it holds, and only if nothing is left in it.
    let going = fat_names::going();
    for one in checked.items.iter().rev().filter(|i| i.dir) {
        if let Err(left) = folder(&one.path, &going, p) {
            did.left.push((one.path.clone(), left));
        }
    }
    did
}

fn folder(path: &Path, going: &Going, p: &Progress) -> Result<(), Left> {
    p.stopped().map_err(|_| Left::Stopped)?;
    // Windows deletes a link to a folder as an empty folder.
    if !path.symlink_metadata().map_err(refused)?.is_dir() {
        return Err(Left::Changed);
    }
    let gone = going.delete(path, false).unwrap_or_else(|| std::fs::remove_dir(path));
    gone.map_err(|e| if e.kind() == std::io::ErrorKind::DirectoryNotEmpty { Left::NotEmpty } else { refused(e) })
}

fn refused(e: std::io::Error) -> Left {
    Left::Refused(e.to_string())
}

/// The file `one` given the name `hidden`, that says nothing, written over (when the first of the way
/// says so) and deleted. In this order: cut short at any point, it is whole under its own name, or
/// under one that the next start finds in the note and deletes (`unfinished`); the power gone, too, as
/// the new name is on the disk before the first byte is written over. A large one takes long
/// to write over, and one half written over under its own name would be there for good, untold.
fn file(one: &Original, hidden: &Path, way: (bool, Promise), (seen, going): (&mut HashMap<Stamp, Stamp>, &Going), p: &Progress) -> Result<Promise, Left> {
    let expected = seen.get(&one.stamp).unwrap_or(&one.stamp).clone();
    let (promise, after) = under((hidden, going), &one.path, &expected, way, p)?;
    if let Some(after) = after {
        seen.insert(one.stamp.clone(), after);
    }
    Ok(promise)
}

/// An original that a start finds at `path`, as `stamp` says (`unfinished`): destroyed as `file` does,
/// under the name `hidden`, which it can have already; gone from the disk too when this returns, as
/// far as that can be asked.
pub(super) fn left_over(path: &Path, stamp: &Stamp, hidden: &Path) -> Result<(), Left> {
    let dir = path.parent().unwrap_or(Path::new(""));
    under((hidden, &fat_names::going()), path, stamp, way_of(dir), &Progress::default())?;
    let _ = part::folder_on_disk(dir);
    Ok(())
}

/// The work of `file` on what is at `path`, only if it is as `expected`; how it is once deleted.
fn under((hidden, going): (&Path, &Going), path: &Path, expected: &Stamp, (over, promise): (bool, Promise), p: &Progress) -> Result<(Promise, Option<Stamp>), Left> {
    if !path.symlink_metadata().map_err(refused)?.is_file() {
        return Err(Left::Changed);
    }
    let same = |stamp: &Stamp| if expected.is(stamp) { Ok(()) } else { Err(Left::Changed) };
    let (file, stamp) = list::open(path).map_err(refused)?;
    same(&stamp)?;
    // Written over, the file would be lost under its other name too, which nobody chose.
    let (over, promise) = if disk::names(&file).map_err(refused)? > 1 {
        (false, Promise::Unsure(Why::OtherName))
    } else if disk::elsewhere(&file) {
        // Of a disk where that helps no file, that is said.
        (false, if over { Promise::Unsure(Why::Elsewhere) } else { promise })
    } else {
        (over, promise)
    };
    // Windows: opened again to delete it, which nobody else may have it open for.
    drop(file);
    let (mut file, stamp) = list::open_as(path, &mut to_destroy(over)).map_err(refused)?;
    same(&stamp)?;
    if path != hidden {
        hide(path, hidden, &file)?;
    }
    if over {
        name_on_disk(hidden, &file).map_err(|left| show(path, hidden, &file, left))?;
    }
    #[cfg(test)]
    assert!(CUT.get() != Some(Cut::Hidden), "cut short by the test");
    let written = if over { write_over(&mut file, stamp.len, p).map_err(refused) } else { p.moved(usize::try_from(stamp.len).unwrap_or(usize::MAX)); Ok(()) };
    #[cfg(test)]
    assert!(CUT.get() != Some(Cut::WrittenOver), "cut short by the test");
    written.and_then(|()| remove((hidden, going), &file)).map_err(|left| match show(path, hidden, &file, left) {
        Left::Refused(why) if over => Left::Ruined(why),
        left => left,
    })?;
    let after = Stamp::of(&file).ok();
    #[cfg(windows)]
    let after = after.map(Stamp::undated);
    Ok((promise, after))
}

/// How the file is opened: to write in it without emptying it (`over`), and, on Windows, to delete
/// it from there.
pub(super) fn to_destroy(over: bool) -> std::fs::OpenOptions {
    let mut how = File::options();
    how.read(true).write(over);
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_GENERIC_WRITE, FILE_READ_ATTRIBUTES};
        std::os::windows::fs::OpenOptionsExt::access_mode(&mut how, DELETE | FILE_READ_ATTRIBUTES | if over { FILE_GENERIC_WRITE } else { 0 });
    }
    how
}

/// The new name `hidden` of `file` written to the disk: a power cut could give its own back to a file
/// written over, which would look whole. A folder that cannot be asked (Windows, some disks of other
/// programs) is no obstacle: the file is, which takes its name along on the disks that keep a journal.
fn name_on_disk(hidden: &Path, file: &File) -> Result<(), Left> {
    let sure = part::folder_on_disk(hidden.parent().unwrap_or(Path::new(""))).map_err(|e| refused(part::system(e)))?;
    if sure { Ok(()) } else { file.sync_all().map_err(refused) }
}

/// The first `len` bytes of `file` written over with random ones, once, and on the disk before this
/// returns: deleted earlier, the system would never write them.
fn write_over(file: &mut File, len: u64, p: &Progress) -> std::io::Result<()> {
    #[cfg(test)]
    part::step("written over", Path::new(""));
    let random = SystemRandom::new();
    // No larger than the file: made for each.
    let mut buf = vec![0; usize::try_from(len).unwrap_or(usize::MAX).min(1 << 20)];
    let mut todo = len;
    while todo > 0 {
        let n = buf.len().min(usize::try_from(todo).unwrap_or(usize::MAX));
        random.fill(&mut buf[..n]).map_err(|_| std::io::Error::other("no random numbers"))?;
        file.write_all(&buf[..n])?;
        todo -= n as u64;
        p.moved(n);
    }
    file.sync_all()
}

/// A name in the folder of `path` that says nothing of it.
fn hidden(path: &Path) -> Result<PathBuf, Left> {
    let mut random = [0; 8];
    SystemRandom::new().fill(&mut random).map_err(|_| Left::Refused("no random numbers".into()))?;
    Ok(path.with_file_name(format!(".{:016x}", u64::from_ne_bytes(random))))
}

/// Whether `name` is one of `hidden`.
pub(super) fn is_hidden(name: &str) -> bool {
    name.strip_prefix('.').is_some_and(|n| n.len() == 16 && n.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// The program closed by force, or the power gone, as a file has its hidden name or once it is
/// written over: a panic.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Cut {
    Hidden,
    WrittenOver,
}

#[cfg(test)]
thread_local! {
    pub(super) static CUT: std::cell::Cell<Option<Cut>> = const { std::cell::Cell::new(None) };
    /// The disk refuses the hidden names.
    pub(super) static NO_NAME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Deletes the file open as `file`, now at `path` under a name of `hidden`; another one is left.
#[cfg(unix)]
fn remove((path, going): (&Path, &Going), file: &File) -> Result<(), Left> {
    if !disk::is_at(file, path) {
        return Err(Left::Changed);
    }
    going.delete(path, false).unwrap_or_else(|| std::fs::remove_file(path)).map_err(refused)
}

/// Deletes the file open as `file` (`to_destroy`), whatever is now at its path.
#[cfg(windows)]
fn remove(_: (&Path, &Going), file: &File) -> Result<(), Left> {
    dispose(file).map_err(refused)
}

/// Gives `path`, open as `file`, the name `hidden`, that says nothing. The system does it by name, and
/// another file can have taken this one: looked at under the new name, which nobody else knows, and
/// given its own back.
#[cfg(unix)]
pub(super) fn hide(path: &Path, hidden: &Path, file: &File) -> Result<(), Left> {
    if let Err(left) = named(hidden, || crate::source::rename_free(path, hidden)) {
        // Renamed, but not written to the disk (`source::fat_names`): its own name back.
        return Err(if disk::is_at(file, hidden) { show(path, hidden, file, left) } else { left });
    }
    if disk::is_at(file, hidden) { Ok(()) } else { Err(show(path, hidden, file, Left::Changed)) }
}

/// Gives the open `file`, whatever is now at `path`, the name `hidden`, that says nothing.
#[cfg(windows)]
pub(super) fn hide(_: &Path, hidden: &Path, file: &File) -> Result<(), Left> {
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    // Windows lets a read-only file change its name, and only then refuses to delete it.
    if file.metadata().map_err(refused)?.permissions().readonly() {
        return Err(refused(std::io::Error::from_raw_os_error(ERROR_ACCESS_DENIED as i32)));
    }
    named(hidden, || give_name(file, hidden))
}

/// The name `hidden` given by `give`. A disk, or a folder, that refuses it keeps the file whole, and it
/// is told: written over under its own name and cut short there, it would be there for good, untold.
fn named(hidden: &Path, give: impl FnOnce() -> std::io::Result<()>) -> Result<(), Left> {
    #[cfg(test)]
    if NO_NAME.get() {
        return Err(Left::Refused("made up".into()));
    }
    #[cfg(test)]
    part::step("named", hidden);
    #[cfg(not(test))]
    let _ = hidden;
    give().map_err(refused)
}

/// Its own name, `path`, given back to what is at `hidden`, not deleted for `left`; refused too, that
/// says where it is. One found under `hidden` (`left_over`) stays there.
fn show(path: &Path, hidden: &Path, file: &File, left: Left) -> Left {
    if path == hidden {
        return left;
    }
    #[cfg(unix)]
    let _ = file;
    #[cfg(unix)]
    let shown = part::rename(hidden, path).map(|_| ());
    #[cfg(windows)]
    let shown = crate::source::patiently((hidden, path), true, || give_name(file, path));
    let Err(e) = shown else { return left };
    log!("crypt: an original is now {hidden:?}: {e:?}");
    match left {
        Left::Refused(why) => Left::hidden(hidden, &why),
        _ => Left::hidden(hidden, &format!("{e:?}")),
    }
}

/// The open `file` deleted, once it is closed: also by a program that has it open to be read, on the disks
/// that can take its name away before that one closes it (NTFS), or its folder would not be empty.
#[cfg(windows)]
fn dispose(file: &File) -> std::io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX, FileDispositionInfo, FileDispositionInfoEx, SetFileInformationByHandle};
    let at_once = FILE_DISPOSITION_INFO_EX { Flags: FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS };
    // SAFETY: a plain structure, alive for the call, of the size said.
    if unsafe { SetFileInformationByHandle(file.as_raw_handle(), FileDispositionInfoEx, (&raw const at_once).cast(), size_of::<FILE_DISPOSITION_INFO_EX>() as u32) != 0 } {
        return Ok(());
    }
    let gone = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    // SAFETY: a plain structure, alive for the call, of the size said.
    let ok = unsafe { SetFileInformationByHandle(file.as_raw_handle(), FileDispositionInfo, (&raw const gone).cast(), size_of::<FILE_DISPOSITION_INFO>() as u32) != 0 };
    if ok { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// The name `to`, never over another item, given to the open `file`, whatever is at its path now.
#[cfg(windows)]
fn give_name(file: &File, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{FILE_RENAME_INFO, FileRenameInfo, SetFileInformationByHandle};
    let name: Vec<u16> = std::path::absolute(to)?.as_os_str().encode_wide().collect();
    let at = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    // The name at the end of the structure, with a zero after it. In u64, for its alignment.
    let size = (at + (name.len() + 1) * 2).max(size_of::<FILE_RENAME_INFO>());
    let mut info = vec![0u64; size.div_ceil(8)];
    // SAFETY: `info` is large and aligned enough for the structure and the name after it, and
    // alive for the call; all zeros is a good value of it (no folder, nothing replaced).
    let named = unsafe {
        let info = info.as_mut_ptr().cast::<FILE_RENAME_INFO>();
        (*info).FileNameLength = (name.len() * 2) as u32;
        std::ptr::copy_nonoverlapping(name.as_ptr(), info.cast::<u8>().add(at).cast::<u16>(), name.len());
        SetFileInformationByHandle(file.as_raw_handle(), FileRenameInfo, info.cast_const().cast(), size as u32) != 0
    };
    if named { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}
