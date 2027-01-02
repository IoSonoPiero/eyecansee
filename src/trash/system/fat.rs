//! An item sent to the trash of its own FAT or exFAT disk so that at each moment the disk has it whole under a
//! name (28/12/2026). On a disk that is pulled out a file up to 256 MB is copied (`copied`). A larger one, a folder, a
//! file the disk has no room to copy, and any item of an internal disk have their name exchanged with that of an empty one made in the trash
//! (`fat_names::swap`), both written, and only then the empty one goes; where the names cannot be exchanged
//! (exFAT, FUSE, Linux before 6.0) they are renamed to a free name, which writes nothing by itself. The
//! trash, the name and the note are those the `trash` crate (5.4.2, `freedesktop.rs`) gives: Restore, Undo and
//! the desktop find the item as always. What cannot be done here is left to the crate.

use std::ffi::{OsStr, OsString};
use std::fs::{File, Metadata};
use std::io::{ErrorKind, Result, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::copied;
use super::linux::{note, whole, written};
use crate::source::fat_names::{self, is, swap};
use crate::source::{flag_refused, folder_on_disk, rename_flagged};

/// `item`, open as `file`, sent to the trash. `None`: not from here, it is in its place and nothing of ours
/// is left in the trash. An error: it is in its place too, or, when not even that could be written, in
/// the trash with its note.
pub(super) fn send(item: &Path, file: &File, stop: &AtomicBool) -> Option<Result<()>> {
    let (item, meta) = seen(item, file)?;
    let (bin, place) = bin_of(&item)?;
    if let Some(mark) = mark_to_copy(&item, &meta, |item| fat_names::shared(item, None))
        && let Some(sent) = copied::send((file, &item, &meta), &bin, (&place, &mark), stop)
    {
        return Some(sent);
    }
    let new = !whole(&bin);
    let not_here = |e| not_here(&item, &bin, e);
    let seat = match Seat::take((file, &item, &meta), &bin, &place, new) {
        Ok(seat) => seat,
        Err(e) => return not_here(e),
    };
    match swap((file, &item), (&seat.file, &seat.held)) {
        Ok(()) => Some(seat.left(file, &item)),
        Err((e, true)) if flag_refused(&e) => {
            match seat.renamed_to(&item) {
                Ok(()) => {
                    let new = if new { vec![bin] } else { Vec::new() };
                    Some(written(file, &item, parent(&item), &new))
                }
                Err(e) => not_here(e),
            }
        }
        Err((e, true)) => {
            seat.clear();
            not_here(e)
        }
        Err((e, false)) => Some(Err(e)),
    }
}

/// `item`, open as `file`: its real path and its state; `None`: it is not a file or a folder, or no longer that one.
pub(super) fn seen(item: &Path, file: &File) -> Option<(PathBuf, Metadata)> {
    // As the crate: a link in the way is followed, the item itself never.
    let item = item.parent()?.canonicalize().ok()?.join(item.file_name()?);
    let meta = file.metadata().ok()?;
    ((meta.is_file() || meta.is_dir()) && is(file, &item)).then_some((item, meta))
}

/// The `item_mark` of an item that is copied. One that may share its bytes with a hidden file is not deleted: moved.
/// `shared` says so, asked last.
pub(super) fn mark_to_copy(item: &Path, meta: &Metadata, shared: impl FnOnce(&Path) -> bool) -> Option<String> {
    if copied::copies(meta) && pulled_out(item) && !shared(item) { item_mark(item, meta) } else { None }
}

/// A name taken in the trash.
struct Seat {
    note: PathBuf,
    /// The empty file, or folder for a folder, held (`flock`), and its name.
    file: File,
    held: PathBuf,
}

impl Seat {
    /// The first name free for `item` in `bin`, as the crate looks for it, with its note, on the disk. An
    /// error leaves nothing. `item` is open, and `was` what it is; `new`: the trash is not there yet.
    fn take((open, item, was): (&File, &Path, &Metadata), bin: &Path, place: &Path, new: bool) -> Result<Self> {
        let (files, info) = (bin.join("files"), bin.join("info"));
        make(open, item, bin)?;
        for n in 1.. {
            let name = numbered(item, n);
            let (note, held) = (note(bin, &name), files.join(&name));
            let was_long = (fat_names::size(&info), fat_names::size(&files));
            let mut paper = match File::options().write(true).create_new(true).open(&note) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                made => made?,
            };
            // What it says before the name is there: GNOME reads it once, as it sees the name, and has no place to
            // put the item back to if it is still empty.
            let text = fat_names::grown(&info, was_long.0).and_then(|()| paper.write_all(text(place).as_bytes()));
            let file = match text.and_then(|()| empty(&held, was.is_dir())) {
                Err(e) => {
                    let _ = fat_names::remove(&note);
                    if e.kind() == ErrorKind::AlreadyExists {
                        continue;
                    }
                    return Err(e);
                }
                Ok(file) => file,
            };
            // Held until the deletion is over: the folder read meanwhile leaves the empty one alone (`left`), which could
            // take away in its place the new file of a paste (GARAVUOTO).
            if let Err(e) = file.try_lock() {
                log!("{held:?}, taken in the trash, not held: {e}");
            }
            // The date of the photo: left in its place by a deletion cut short, it is told by that (`left`).
            if was.is_file()
                && let Err(e) = was.modified().and_then(|date| file.set_modified(date))
            {
                log!("{held:?}, taken in the trash, without the date of {item:?}: {e}");
            }
            let seat = Self { note, file, held };
            let above = if new { vec![bin, parent(bin)] } else { Vec::new() };
            let folders = || [files.as_path(), &info].into_iter().chain(above).try_for_each(|d| folder_on_disk(d).map(drop));
            return match fat_names::grown(&files, was_long.1).and_then(|()| seat.on_disk(&paper)).and_then(|()| folders()) {
                Ok(()) => Ok(seat),
                Err(e) => {
                    seat.clear();
                    Err(e)
                }
            };
        }
        Err(ErrorKind::AlreadyExists.into())
    }

    /// The note, still open, on the disk, and the empty one with it. The table first by way of the trash itself, which has
    /// no new name: "info" would have that of the note, still empty there.
    fn on_disk(&self, note: &File) -> Result<()> {
        fat_names::table_first(parent(parent(&self.note)))?;
        fat_names::written(note, &self.note)?;
        fat_names::written(&self.file, &self.held)
    }

    /// The item, `file`, is in the trash, and the empty one under its name `item`: that goes. If it does
    /// not, the item has its name back: never "deleted" with something of ours in its place.
    fn left(&self, file: &File, item: &Path) -> Result<()> {
        if let Err(e) = remove_empty(&self.file, item) {
            if swap((file, &self.held), (&self.file, item)).is_ok() {
                self.clear();
            }
            return Err(e);
        }
        // The cluster of an empty folder is given back as `self` is closed, never before its name is off the disk.
        fat_names::names_on_disk(parent(item))
    }

    /// `item` renamed to the name taken, given free for it. An error leaves nothing.
    fn renamed_to(&self, item: &Path) -> Result<()> {
        let done = remove_empty(&self.file, &self.held).and_then(|()| rename_flagged(item, &self.held, libc::RENAME_NOREPLACE));
        if done.is_err() {
            self.clear();
        }
        #[cfg(test)]
        let _ = fat_names::steps::note("trashed", item);
        done
    }

    /// The name given up, the item in its place.
    fn clear(&self) {
        let gone = remove_empty(&self.file, &self.held);
        log!("{:?}, taken in the trash, given up: {gone:?}", self.held);
        // Our empty one that could not go keeps its note: a name with none says no place, and nothing tells whose it is.
        if !is(&self.file, &self.held) {
            let _ = fat_names::remove(&self.note);
        }
    }
}

/// The answer to `item` not sent to `bin` from here, nothing of ours left there: an error of the disk; with any
/// other the crate has its own ways (the trash of the home folder), or the same error.
pub(super) fn not_here(item: &Path, bin: &Path, e: std::io::Error) -> Option<Result<()>> {
    log!("{item:?} not sent to {bin:?} from here: {e}");
    (e.raw_os_error() == Some(libc::EIO)).then_some(Err(e))
}

/// Whether the disk of `item` is one that is pulled out: on USB, or a card in a slot (D463).
pub(super) fn pulled_out(item: &Path) -> bool {
    crate::devices::on_external(item) || crate::stick::on_stick(item)
}

/// The `copied::mark` of the file `item`, a real path.
pub(super) fn item_mark(item: &Path, was: &Metadata) -> Option<String> {
    let top = crate::devices::mount_of(&item.to_string_lossy())?;
    copied::mark(item.strip_prefix(top).ok()?, was)
}

/// The trash `bin` and its two folders, made if needed, before `item`, open as `file`, goes there. On a disk that is
/// pulled out each is whole on the disk before its name (29/12/2026): the kernel keeps the cluster of a new folder with
/// the folder above until that is written, and made all together "files" and "info" were names of what their clusters
/// had before, as long as the photo was being copied. So one at a time: the table, by `file`, which has nothing else
/// left to be written, then the folder above, which has the new cluster first and then the name. On exFAT any forced
/// write is of the whole disk, the name first: for a moment. Pulled out in between, the disk has no trash, or one with
/// a folder missing, which is made the next time.
pub(super) fn make(file: &File, item: &Path, bin: &Path) -> Result<()> {
    let above = parent(bin);
    // That of the home folder: what it is in may not be there yet.
    if bin.file_name() == Some(OsStr::new("Trash")) {
        std::fs::create_dir_all(above)?;
    }
    let goes = fat_names::goes(above);
    if goes {
        // One that is there may have been made by another program just now, and not be on the disk.
        if bin.is_dir() { fat_names::names_on_disk(above)? } else { fat_names::written(file, item)? }
    }
    for dir in [bin.to_path_buf(), bin.join("files"), bin.join("info")] {
        if dir.is_dir() {
            continue;
        }
        #[cfg(test)]
        if goes {
            fat_names::steps::note("folder made", &dir)?;
        }
        match std::fs::create_dir(&dir) {
            Ok(()) if goes => {
                fat_names::table_alone(file, &dir)?;
                folder_on_disk(parent(&dir))?;
            }
            Ok(()) => {}
            // Made meanwhile by another program.
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                if goes {
                    fat_names::names_on_disk(parent(&dir))?;
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// The `n`-th name the crate gives `item` in the trash: "x.jpg", then "x.jpg.2".
pub(super) fn numbered(item: &Path, n: usize) -> OsString {
    let mut name = item.file_name().unwrap_or_default().to_os_string();
    if n > 1 {
        name.push(format!(".{n}"));
    }
    name
}

/// Whether `item` is still the `file` open, as it `was`.
pub(super) fn same(file: &File, item: &Path, was: &Metadata) -> bool {
    is(file, item) && file.metadata().is_ok_and(|m| m.len() == was.len() && m.modified().ok() == was.modified().ok())
}

/// An empty file, or folder, made as `path` where nothing is. The file is open to read alone: closed after
/// writing, a disk mounted with `flush` waits 100 ms.
pub(super) fn empty(path: &Path, folder: bool) -> Result<File> {
    if !folder {
        return File::options().read(true).custom_flags(libc::O_CREAT | libc::O_EXCL).open(path);
    }
    std::fs::create_dir(path)?;
    File::open(path).inspect_err(|_| _ = std::fs::remove_dir(path))
}

/// Our empty `file` removed from `path`: not what another program put there meanwhile, or in it. Gone already is as good
/// (GARAVUOTO).
pub(super) fn remove_empty(file: &File, path: &Path) -> Result<()> {
    let meta = file.metadata()?;
    if !is(file, path) || meta.is_file() && meta.len() > 0 {
        log!("{path:?} is no longer the empty one made for the trash: left");
        return Ok(());
    }
    #[cfg(test)]
    fat_names::steps::note("removed", path)?;
    let gone = if meta.is_dir() { std::fs::remove_dir(path) } else { std::fs::remove_file(path) };
    gone.or_else(|e| if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::DirectoryNotEmpty) { Ok(()) } else { Err(e) })
}

/// Where the disk of `path` is mounted.
fn top(path: &Path) -> Option<PathBuf> {
    crate::devices::mount_of(&path.to_string_lossy()).map(PathBuf::from)
}

/// The trash of the home folder, there or not, as a real path.
fn home_bin() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = var("XDG_DATA_HOME").or_else(|| Some(var("HOME")?.join(".local/share")))?.join("Trash");
    home.ancestors().find_map(|there| Some(there.canonicalize().ok()?.join(home.strip_prefix(there).ok()?)))
}

/// The trash the crate sends `item` to, a real path, and the place its note says: whole in the trash of
/// the home folder, from the top of the disk in the disk's own.
pub(super) fn bin_of(item: &Path) -> Option<(PathBuf, PathBuf)> {
    let home = home_bin()?;
    let disk = top(item)?;
    if top(&home)? == disk {
        return Some((home, item.into()));
    }
    let place = item.strip_prefix(&disk).ok().filter(|p| !p.as_os_str().is_empty())?;
    // SAFETY: a number of this process, always given.
    Some((disk_bin(&disk, unsafe { libc::getuid() }).ok()?, place.into()))
}

/// An error when `item` would go to a trash of its disk that is not one (`real_bin`): asked before the crate too, which
/// follows the links there and copies the item to where they lead (audit of 30/12, S30b.2). Not of the trash of the home
/// folder, the user's own, a link too.
pub(super) fn bin_refused(item: &Path) -> Result<()> {
    let Some(disk) = item.parent().and_then(|dir| top(&dir.canonicalize().ok()?)) else { return Ok(()) };
    if home_bin().and_then(|home| top(&home)).is_some_and(|home| home == disk) {
        return Ok(());
    }
    // SAFETY: a number of this process, always given.
    disk_bin(&disk, unsafe { libc::getuid() }).map(drop)
}

/// `bin`, a trash of a disk, there or not, and its two folders are folders, not links: a disk made ready by others had
/// them lead to a folder of the user.
pub(super) fn real_bin(bin: &Path) -> Result<()> {
    let linked = [bin.to_path_buf(), bin.join("files"), bin.join("info")].into_iter().find(|dir| dir.is_symlink());
    match linked {
        Some(dir) => {
            log!("{dir:?} is a link: no trash");
            Err(std::io::Error::other(super::BIN_IS_LINK))
        }
        None => Ok(()),
    }
}

/// The trash of the user `uid` on the disk mounted at `top`: in the `.Trash` the administrator made for
/// all, if it is as it must be (no link, sticky) and has one, otherwise `.Trash-<uid>`, there or not (`make`). An error
/// when that is not a `real_bin`.
pub(super) fn disk_bin(top: &Path, uid: u32) -> Result<PathBuf> {
    let shared = top.join(".Trash");
    if shared.is_dir() {
        let meta = shared.symlink_metadata()?;
        let own = shared.join(uid.to_string());
        if !meta.is_symlink() && meta.permissions().mode() & 0o1000 != 0 && own.is_dir() {
            return real_bin(&own).map(|()| own);
        }
    }
    let own = top.join(format!(".Trash-{uid}"));
    real_bin(&own).map(|()| own)
}

/// The note of an item that was at `place`, deleted now.
pub(super) fn text(place: &Path) -> String {
    /// What the crate leaves as it is, and "/".
    const KEPT: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~').remove(b'/');
    let named = || jiff::tz::TimeZone::get(std::fs::read_to_string("/etc/timezone").ok()?.trim()).ok();
    let zone = jiff::tz::TimeZone::try_system().ok().or_else(named).unwrap_or(jiff::tz::TimeZone::unknown());
    let now = jiff::Timestamp::now().to_zoned_datetime(zone);
    format!("[Trash Info]\nPath={}\nDeletionDate={}\n", percent_encoding::percent_encode(OsStr::as_bytes(place.as_os_str()), KEPT), now.strftime("%Y-%m-%dT%H:%M:%S"))
}

pub(super) fn parent(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}
