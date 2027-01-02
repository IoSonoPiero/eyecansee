//! What a deletion cut short leaves on a FAT or exFAT disk, the program killed or the stick pulled out, goes when
//! the folder is opened.
//!
//! The empty file under the name of a photo (D461, 28/12/2026): the
//! two names are exchanged there (`fat`), and with the program killed, or the stick pulled out, before the
//! empty one goes, the folder has an empty photo and the trash the real one. It goes when the folder is
//! opened, if it is surely ours: it has the date of the photo, which `fat` gives it, and the trash of that
//! disk has a file with something in it, of that date, whose note says that very place. Any doubt: it stays,
//! as when the photo went within 2 seconds of its date: an empty one made then would have the same. Not so with the
//! new file of a save or a paste next to it, whole before the photo went (`new_beside`), which then takes the name
//! (FATVUOTO).
//! A photo with two names is never touched: neither of them is empty.
//!
//! And the copy of a file not yet under its name in the trash, with its note (`copied`, D462): the file is whole in its
//! place. Only a hidden name of ours that says that very file, its size and its date; a note with no file that says
//! its place, with the date of the file, which no other program gives it. Never one being worked on. A copy whose file is
//! not there goes once it is a week old.

use std::fs::{File, Metadata};
use std::io::Result;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::copied::{mark, marked};
use super::fat::{real_bin, remove_empty};
use super::linux::bins;
use crate::source::fat_names::{self, is};
use crate::source::folder_on_disk;

/// Those of `empty`, files of one folder, that are such files go. Whether one did.
pub(crate) fn clear(empty: &[PathBuf]) -> bool {
    let Some(dir) = empty.first().and_then(|f| f.parent()) else { return false };
    if !crate::crypt::late_names(dir) {
        return false;
    }
    let gone = |item: &PathBuf| match one(item) {
        Some(r) => {
            log!("{item:?}, the empty file of a deletion cut short, its photo in the trash: {r:?}");
            r.is_ok()
        }
        None => false,
    };
    empty.iter().filter(|item| gone(item)).count() > 0
}

/// `None`: `item` is not surely such a file.
fn one(item: &Path) -> Option<Result<()>> {
    // As its note says it.
    let item = item.parent()?.canonicalize().ok()?.join(item.file_name()?);
    // Held by a deletion on its way, which takes it away itself (`fat::Seat`, GARAVUOTO).
    let file = opened(&item).filter(|f| f.try_lock().is_ok())?;
    let date = || file.metadata().ok().filter(|m| m.is_file() && m.len() == 0 && is(&file, &item))?.modified().ok();
    let was = date()?;
    let disk = file.metadata().ok()?.dev();
    let top = PathBuf::from(crate::devices::mount_of(&item.parent()?.to_string_lossy())?);
    let new = new_beside(&item);
    let (photo, held) = bins(&item).iter().filter(|bin| real_bin(bin).is_ok()).find_map(|bin| in_trash(bin, &item, &top, (was, disk), new))?;
    // The deletion may have been cut short just now: the photo is on the disk under its new name first.
    let safe = fat_names::written(&photo, &held).and_then(|()| folder_on_disk(held.parent().unwrap_or(&held)).map(drop));
    if let Err(e) = safe {
        return Some(Err(e));
    }
    // Asked again last of all: written to meanwhile, or another file.
    if date() != Some(was) {
        return None;
    }
    Some(remove_empty(&file, &item).and_then(|()| folder_on_disk(item.parent().unwrap_or(&item)).map(drop)))
}

/// When the hidden new file of a save or a paste over `item` was last written, if it is next to it.
fn new_beside(item: &Path) -> Option<SystemTime> {
    let new = item.with_file_name(crate::source::save_names(item.file_name()?.to_str()?).0);
    new.symlink_metadata().ok().filter(|m| m.is_file() && m.len() > 0)?.modified().ok()
}

/// The file of the trash `bin` that was `item`, of the disk mounted at `top`: with something in it, of the
/// date and on the disk given. With a `new` file next to `item`: sent there by what wrote that one, whole first. One
/// written after that may be half of another, whatever the clock says now: a paste gives its file the date of the original
/// only once it has its name.
fn in_trash(bin: &Path, item: &Path, top: &Path, (date, disk): (SystemTime, u64), new: Option<SystemTime>) -> Option<(File, PathBuf)> {
    let whole = |m: &Metadata| m.is_file() && m.len() > 0 && m.dev() == disk && m.modified().is_ok_and(|d| same_date(d, date));
    std::fs::read_dir(bin.join("info")).ok()?.flatten().find_map(|note| {
        let name = note.file_name();
        let name = name.as_bytes().strip_suffix(b".trashinfo")?;
        if !named_for(name, item) {
            return None;
        }
        let held = bin.join("files").join(std::ffi::OsStr::from_bytes(name));
        let photo = opened(&held)?;
        // A place is said from the top of the disk, or whole in the trash of the home folder.
        let (text, paper) = read(&note.path())?;
        let place = place(&text)?;
        let sent = paper.modified().ok()?;
        let ours = match new {
            Some(new) => new <= sent,
            None => sent.duration_since(date).ok()? >= DATES,
        };
        if !ours {
            return None;
        }
        (top.join(place) == item && whole(&photo.metadata().ok()?) && is(&photo, &held)).then_some((photo, held))
    })
}

/// Whether `name` is one the trash gives `item` (`fat::numbered`): "x.jpg", then "x.jpg.2".
fn named_for(name: &[u8], item: &Path) -> bool {
    let number = item.file_name().and_then(|own| name.strip_prefix(own.as_bytes()));
    number.is_some_and(|n| n.is_empty() || n.strip_prefix(b".").is_some_and(|n| !n.is_empty() && n.iter().all(u8::is_ascii_digit)))
}

/// What is in the note `path`, and its state. `None` for one that no deletion writes: a link, a pipe, or one of 64 KB,
/// which a disk made ready by others may have (audit of 30/12, S30b.3).
fn read(path: &Path) -> Option<(Vec<u8>, Metadata)> {
    let note = opened(path)?;
    let meta = note.metadata().ok().filter(|m| m.is_file() && m.len() < 1 << 16)?;
    let mut text = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(note, 1 << 16), &mut text).ok()?;
    Some((text, meta))
}

/// What the line `key` of a note says.
fn said<'a>(note: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    note.strip_prefix(b"[Trash Info]\n")?.split(|b| *b == b'\n').find_map(|line| line.strip_prefix(key)?.strip_prefix(b"="))
}

/// The place that a note says.
fn place(note: &[u8]) -> Option<PathBuf> {
    Some(std::ffi::OsString::from_vec(percent_encoding::percent_decode(said(note, b"Path")?).collect()).into())
}

/// How far apart two dates may be and be the same: FAT keeps them to 2 seconds, and may give them whole until it
/// is mounted again.
const DATES: Duration = Duration::from_secs(2);

fn same_date(a: SystemTime, b: SystemTime) -> bool {
    a.duration_since(b).unwrap_or_else(|e| e.duration()) < DATES
}

/// Not a link, nor a pipe waited on.
fn opened(path: &Path) -> Option<File> {
    File::options().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path).ok()
}

/// The copies of files of the folder `dir` on their way to the trash of its disk, left there with their notes.
pub(crate) fn clear_copies(dir: &Path) {
    if !crate::crypt::late_names(dir) {
        return;
    }
    let Ok(dir) = dir.canonicalize() else { return };
    let Some((top, disk)) = crate::devices::mount_of(&dir.to_string_lossy()).map(PathBuf::from).zip(dir.metadata().ok().map(|m| m.dev())) else { return };
    for bin in bins(&dir.join("any")).iter().filter(|bin| bin.metadata().is_ok_and(|m| m.dev() == disk) && real_bin(bin).is_ok()) {
        copies_of(&dir, &top, bin, SystemTime::now());
    }
}

fn names(dir: &Path) -> Vec<std::ffi::OsString> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.file_name()).collect()
}

/// `clear_copies` in the trash `bin` of the disk mounted at `top`. In the order in which a deletion makes them:
/// the notes, the copies, then the files. So a note whose copy is on its way to its name meanwhile has one or the other.
pub(super) fn copies_of(dir: &Path, top: &Path, bin: &Path, now: SystemTime) {
    let notes = names(&bin.join("info"));
    let copies: Vec<_> = names(bin).into_iter().filter(|n| n.to_str().is_some_and(|n| marked(n).is_some())).collect();
    let files: std::collections::HashSet<_> = names(&bin.join("files")).into_iter().collect();
    let alone = |note: &std::ffi::OsString| note.as_bytes().strip_suffix(b".trashinfo").map(|n| std::ffi::OsStr::from_bytes(n).to_os_string()).filter(|n| !files.contains(n));
    let alone: Vec<_> = notes.iter().filter_map(alone).collect();
    if copies.is_empty() && alone.is_empty() {
        return;
    }
    // `fat::item_mark`, the disk known: the mounts are not read again for each file.
    let item_mark = |item: &Path, was: &Metadata| mark(item.strip_prefix(top).ok()?, was);
    // Each copy with the file it is of, held; one that cannot be is being worked on, and so is the file.
    let (mut held, mut busy) = (Vec::new(), Vec::new());
    let items: std::collections::HashMap<_, _> = if copies.is_empty() { Default::default() } else { names(dir).iter().map(|n| dir.join(n)).filter_map(|i| Some((item_mark(&i, &i.symlink_metadata().ok().filter(Metadata::is_file)?)?, i))).collect() };
    for copy in copies {
        let path = bin.join(&copy);
        let item = copy.to_str().and_then(marked).and_then(|mark| items.get(mark));
        // `twin` last, it asks the disk about every file of the trash: one of no file here only when it is to go (R02.2).
        let free = opened(&path).filter(|f| f.try_lock().is_ok() && is(f, &path) && (item.is_some() || old(f, now)) && !twin(f, item.map(PathBuf::as_path), bin, &files));
        let Some(item) = item else {
            // Its file is of another folder, or changed, or gone. It went only once its copy had its name: a hidden one is
            // never the only one.
            if let Some(file) = free {
                let gone = removed(&file, &path, bin);
                log!("{path:?}, the copy of a deletion cut short days ago, removed: {gone:?}");
            }
            continue;
        };
        match free {
            Some(file) => held.push((path, file, item)),
            None => busy.push(item),
        }
    }
    for name in alone {
        let Some(item) = note_of(bin, &name, dir, top).filter(|item| !busy.contains(&item)) else { continue };
        let note = super::linux::note(bin, &name);
        // Asked last: its file may have come meanwhile.
        if bin.join("files").join(&name).symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
            let gone = fat_names::remove(&note);
            log!("{note:?}, the note of a deletion of {item:?} cut short, removed: {gone:?}");
        }
    }
    for (path, file, item) in held {
        let same = item.symlink_metadata().ok().and_then(|m| item_mark(item, &m));
        if is(&file, &path) && same.as_deref() == path.file_name().and_then(|n| marked(n.to_str()?)) {
            let gone = removed(&file, &path, bin);
            log!("{path:?}, the copy of a deletion of {item:?} cut short, removed: {gone:?}");
        }
    }
}

/// The copy `path` removed, `_held` open until its name is off the disk (`names_on_disk`).
fn removed(_held: &File, path: &Path, bin: &Path) -> Result<()> {
    std::fs::remove_file(path).and_then(|()| fat_names::names_on_disk(bin))
}

/// Whether the copy `file` was made a week ago or more. The date it has is that of what it is of. A disk through FUSE (NTFS,
/// an old exFAT) does not say when it was made: when it last changed then (R02.3), which is as it got that date, the last
/// thing done to it. The old exFAT gives the date of the file for that too: there it goes before.
fn old(file: &File, now: SystemTime) -> bool {
    let Ok(meta) = file.metadata() else { return false };
    let changed = || Some(SystemTime::UNIX_EPOCH + Duration::from_secs(meta.ctime().try_into().ok()?));
    let made = born(&meta).ok().or_else(changed);
    made.is_some_and(|made| now.duration_since(made).is_ok_and(|age| age >= Duration::from_secs(7 * 24 * 3600)))
}

/// When the file of `meta` was made, as its disk says it.
fn born(meta: &Metadata) -> Result<SystemTime> {
    #[cfg(test)]
    if UNBORN.get() {
        return Err(std::io::ErrorKind::Unsupported.into());
    }
    meta.created()
}

#[cfg(test)]
thread_local! {
    /// The disks of this thread do not say when a file was made, as those through FUSE.
    pub(super) static UNBORN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How many times this thread went through the files of the trash for a copy (`twin`).
    pub(super) static TWINS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether the `copy` of `item` (`None`: not known of which) may be a second name of the bytes of a file of the trash, as
/// when the disk had the new name and not yet the old one erased: one of them deleted, the other is lost.
fn twin(copy: &File, item: Option<&Path>, bin: &Path, files: &std::collections::HashSet<std::ffi::OsString>) -> bool {
    #[cfg(test)]
    TWINS.set(TWINS.get() + 1);
    let Ok(own) = copy.metadata() else { return true };
    let like = |m: Metadata| m.len() == own.len() && matches!((m.modified(), own.modified()), (Ok(a), Ok(b)) if same_date(a, b));
    own.len() > 0 && files.iter().any(|n| item.is_none_or(|item| named_for(n.as_bytes(), item)) && bin.join("files").join(n).symlink_metadata().is_ok_and(like))
}

/// The file of `dir`, still there, whose deletion the note of `name`, with no file, is surely of (`copied`): it says
/// its place and has its date, not that of the deletion, which it has when another program wrote it.
fn note_of(bin: &Path, name: &std::ffi::OsStr, dir: &Path, top: &Path) -> Option<PathBuf> {
    let (text, note) = read(&super::linux::note(bin, name))?;
    let date = note.modified().ok()?;
    let item = top.join(place(&text)?);
    let sent = jiff::civil::DateTime::strptime("%Y-%m-%dT%H:%M:%S", said(&text, b"DeletionDate")?).ok()?.to_zoned_datetime(jiff::tz::TimeZone::system()).ok()?;
    let sent = SystemTime::UNIX_EPOCH + Duration::from_secs(sent.timestamp().as_second().try_into().ok()?);
    let there = item.symlink_metadata().ok().filter(|m| m.is_file() && m.modified().is_ok_and(|d| same_date(d, date)))?;
    let ours = item.parent() == Some(dir) && named_for(name.as_bytes(), &item) && there.dev() == note.dev();
    (ours && !same_date(sent, date)).then_some(item)
}
