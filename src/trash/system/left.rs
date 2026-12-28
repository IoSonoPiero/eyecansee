//! The empty file a deletion cut short leaves under the name of a photo of a FAT disk (D461, 28/12/2026): the
//! two names are exchanged there (`fat`), and with the program killed, or the stick pulled out, before the
//! empty one goes, the folder has an empty photo and the trash the real one. It goes when the folder is
//! opened, if it is surely ours: it has the date of the photo, which `fat` gives it, and the trash of that
//! disk has a file with something in it, of that date, whose note says that very place. Any doubt: it stays,
//! as when the photo went within 2 seconds of its date: an empty one made then would have the same.
//! A photo with two names is never touched: neither of them is empty.

use std::fs::{File, Metadata};
use std::io::Result;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::fat::remove_empty;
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
    let file = opened(&item)?;
    let date = || file.metadata().ok().filter(|m| m.is_file() && m.len() == 0 && is(&file, &item))?.modified().ok();
    let was = date()?;
    let disk = file.metadata().ok()?.dev();
    let top = PathBuf::from(crate::devices::mount_of(&item.parent()?.to_string_lossy())?);
    let (photo, held) = bins(&item).iter().find_map(|bin| in_trash(bin, &item, &top, (was, disk)))?;
    // The deletion may be on its way in this moment: the photo is on the disk under its new name first.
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

/// The file of the trash `bin` that was `item`, of the disk mounted at `top`: with something in it, of the
/// date and on the disk given.
fn in_trash(bin: &Path, item: &Path, top: &Path, (date, disk): (SystemTime, u64)) -> Option<(File, PathBuf)> {
    let own = item.file_name()?.as_bytes();
    let whole = |m: &Metadata| m.is_file() && m.len() > 0 && m.dev() == disk && m.modified().is_ok_and(|d| same_date(d, date));
    std::fs::read_dir(bin.join("info")).ok()?.flatten().find_map(|note| {
        let name = note.file_name();
        let name = name.as_bytes().strip_suffix(b".trashinfo")?;
        // As `fat` names it: "x.jpg", then "x.jpg.2".
        let number = name.strip_prefix(own)?;
        if !number.is_empty() && !number.strip_prefix(b".").is_some_and(|n| !n.is_empty() && n.iter().all(u8::is_ascii_digit)) {
            return None;
        }
        let held = bin.join("files").join(std::ffi::OsStr::from_bytes(name));
        let photo = opened(&held)?;
        // A place is said from the top of the disk, or whole in the trash of the home folder.
        let place = place(&std::fs::read(note.path()).ok()?)?;
        let sent = note.metadata().ok()?.modified().ok()?;
        if sent.duration_since(date).ok()? < DATES {
            return None;
        }
        (top.join(place) == item && whole(&photo.metadata().ok()?) && is(&photo, &held)).then_some((photo, held))
    })
}

/// The place that a note says.
fn place(note: &[u8]) -> Option<PathBuf> {
    let text = note.strip_prefix(b"[Trash Info]\n")?;
    let path = text.split(|b| *b == b'\n').find_map(|line| line.strip_prefix(b"Path="))?;
    Some(std::ffi::OsString::from_vec(percent_encoding::percent_decode(path).collect()).into())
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
