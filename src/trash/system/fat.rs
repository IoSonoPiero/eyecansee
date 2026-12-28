//! An item sent to the trash of its own FAT disk so that at each moment the disk has it whole under a
//! name (28/12/2026): its name exchanged with that of an empty file made in the trash
//! (`fat_names::swap`), both written, and only then the empty one goes. The trash, the name and the note
//! are those the `trash` crate (5.4.2, `freedesktop.rs`) gives: Restore, Undo and the desktop find the
//! item as always. Where the names cannot be exchanged (exFAT, FUSE, Linux before 6.0) a file up to
//! `COPIED` is copied there, and goes once the copy is on the disk (D461); a larger one and a folder are
//! renamed to a free name, which writes nothing by itself. What cannot be done here is left to the crate.

use std::ffi::OsStr;
use std::fs::{File, Metadata};
use std::io::{ErrorKind, Result, Seek, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use super::linux::{note, whole, written};
use crate::source::fat_names::{self, is, swap};
use crate::source::{flag_refused, folder_on_disk, rename_flagged};

/// The largest file copied to the trash where names cannot be exchanged (D461, 28/12/2026): a copy alone is
/// never without a whole name there, but it takes the time and the room of the whole file. A photo
/// is nothing of either; a long video would be minutes on a slow stick, for a moment of danger as short.
const COPIED: u64 = 256 << 20;

/// `item`, open as `file`, sent to the trash. `None`: not from here, it is in its place and nothing of ours
/// is left in the trash. An error: it is in its place too, or, when not even that could be written, in
/// the trash with its note.
pub(super) fn send(item: &Path, file: &File) -> Option<Result<()>> {
    // As the crate: a link in the way is followed, the item itself never.
    let item = item.parent()?.canonicalize().ok()?.join(item.file_name()?);
    let meta = file.metadata().ok()?;
    if !(meta.is_file() || meta.is_dir()) || !is(file, &item) {
        return None;
    }
    let (bin, place) = bin_of(&item)?;
    let new = !whole(&bin);
    // An error of the disk is the answer; with any other the crate has its own ways (the trash of the
    // home folder), or the same error.
    let not_here = |e: std::io::Error| {
        log!("{item:?} not sent to {bin:?} from here: {e}");
        (e.raw_os_error() == Some(libc::EIO)).then_some(Err(e))
    };
    let seat = match Seat::take(&item, &meta, &bin, &place, new) {
        Ok(seat) => seat,
        Err(e) => return not_here(e),
    };
    match swap((file, &item), (&seat.file, &seat.held)) {
        Ok(()) => Some(seat.left(file, &item)),
        Err((e, true)) if flag_refused(&e) => {
            if let Some(sent) = seat.copied(file, &item) {
                return Some(sent);
            }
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

/// A name taken in the trash.
struct Seat {
    note: PathBuf,
    /// The empty file, or folder for a folder, and its name.
    file: File,
    held: PathBuf,
}

impl Seat {
    /// The first name free for `item` in `bin`, as the crate looks for it, with its note, on the disk. An
    /// error leaves nothing. `was`: what `item` is; `new`: the trash is not there yet.
    fn take(item: &Path, was: &Metadata, bin: &Path, place: &Path, new: bool) -> Result<Self> {
        let (files, info) = (bin.join("files"), bin.join("info"));
        std::fs::create_dir_all(&files)?;
        std::fs::create_dir_all(&info)?;
        let own = item.file_name().unwrap_or_default();
        for n in 1.. {
            let mut name = own.to_os_string();
            if n > 1 {
                name.push(format!(".{n}"));
            }
            let (note, held) = (note(bin, &name), files.join(&name));
            let mut paper = match File::options().write(true).create_new(true).open(&note) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                made => made?,
            };
            // What it says before the name is there: GNOME reads it once, as it sees the name, and has no place to
            // put the item back to if it is still empty.
            let file = match paper.write_all(text(place).as_bytes()).and_then(|()| empty(&held, was.is_dir())) {
                Err(e) => {
                    let _ = std::fs::remove_file(&note);
                    if e.kind() == ErrorKind::AlreadyExists {
                        continue;
                    }
                    return Err(e);
                }
                Ok(file) => file,
            };
            // The date of the photo: left in its place by a deletion cut short, it is told by that (`left`).
            if was.is_file()
                && let Err(e) = was.modified().and_then(|date| file.set_modified(date))
            {
                log!("{held:?}, taken in the trash, without the date of {item:?}: {e}");
            }
            let seat = Self { note, file, held };
            let above = if new { vec![bin, parent(bin)] } else { Vec::new() };
            let folders = || [files.as_path(), &info].into_iter().chain(above).try_for_each(|d| folder_on_disk(d).map(drop));
            return match seat.on_disk(&paper).and_then(|()| folders()) {
                Ok(()) => Ok(seat),
                Err(e) => {
                    seat.clear();
                    Err(e)
                }
            };
        }
        Err(ErrorKind::AlreadyExists.into())
    }

    /// The note, still open, on the disk, and the empty one with it.
    fn on_disk(&self, note: &File) -> Result<()> {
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
        folder_on_disk(parent(item)).map(drop)
    }

    /// `item` copied into the empty file, and gone once the copy is on the disk. `None`: not copied. Too large,
    /// or maybe with a second name (`shared`), the empty file still has the name (`renamed_to` takes it away);
    /// refused, half a copy goes at once. An error of the disk leaves `item` alone.
    fn copied(&self, file: &File, item: &Path) -> Option<Result<()>> {
        // One that may share its bytes with a hidden file is not deleted: renamed.
        let was = file.metadata().ok().filter(|m| copies(m) && !fat_names::shared(item, None))?;
        let files = parent(&self.held);
        let given_up = |e: std::io::Error| {
            log!("{item:?} not copied to {:?}: {e}", self.held);
            self.uncopied();
        };
        let copy = self.filled(file, item, &was).map_err(given_up).ok()?;
        let safe = fat_names::written(&copy, &self.held).and_then(|()| folder_on_disk(files).map(drop));
        // Closed before the original goes: a disk mounted with `flush` writes at the closing too.
        drop(copy);
        let gone = safe.and_then(|()| {
            #[cfg(test)]
            fat_names::steps::note("removed", item)?;
            // Written to since it was read: not whole in the trash.
            if same(file, item, &was) { std::fs::remove_file(item) } else { Err(ErrorKind::ResourceBusy.into()) }
        });
        match gone {
            // Gone all the same: the copy is the only one.
            Err(e) if item.symlink_metadata().is_err() => {
                log!("{item:?} copied to {:?}, and no longer there: {e}", self.held);
                Some(Err(e))
            }
            // The disk was full after all, or the file is being written: without a copy.
            Err(e) if matches!(e.kind(), ErrorKind::StorageFull | ErrorKind::QuotaExceeded | ErrorKind::ResourceBusy) => {
                given_up(e);
                None
            }
            Err(e) => {
                log!("{item:?} copied to {:?}, not on the disk: {e}", self.held);
                self.uncopied();
                self.clear();
                Some(Err(e))
            }
            Ok(()) => Some(folder_on_disk(parent(item)).map(drop)),
        }
    }

    /// The empty file with all that `item` is, `was` its state: its bytes, permissions and dates.
    fn filled(&self, mut file: &File, item: &Path, was: &Metadata) -> Result<File> {
        #[cfg(test)]
        fat_names::steps::note("copied", &self.held)?;
        if crate::transfer::free_space(parent(&self.held)).is_some_and(|free| free < was.len()) {
            return Err(ErrorKind::StorageFull.into());
        }
        let copy = File::options().write(true).custom_flags(libc::O_NOFOLLOW).open(&self.held)?;
        if !is(&copy, &self.held) || !is(&self.file, &self.held) {
            return Err(ErrorKind::ResourceBusy.into());
        }
        file.rewind()?;
        let bytes = std::io::copy(&mut file, &mut &copy)?;
        if bytes != was.len() || !same(file, item, was) {
            return Err(ErrorKind::ResourceBusy.into());
        }
        crate::replace::keep(&copy, item, was);
        let dates = std::fs::FileTimes::new().set_accessed(was.accessed()?).set_modified(was.modified()?);
        copy.set_times(dates)?;
        Ok(copy)
    }

    /// Our copy, or half of it, gone from the trash: the item is in its place.
    fn uncopied(&self) {
        if is(&self.file, &self.held) {
            let remove = || {
                #[cfg(test)]
                fat_names::steps::note("uncopied", &self.held)?;
                std::fs::remove_file(&self.held)
            };
            let gone = remove();
            log!("{:?}, a copy given up, removed: {gone:?}", self.held);
        }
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

    /// The name given up, the item in its place. A copy that could not go (`uncopied`) keeps its note, without
    /// which nothing would show it.
    fn clear(&self) {
        let gone = remove_empty(&self.file, &self.held);
        log!("{:?}, taken in the trash, given up: {gone:?}", self.held);
        if is(&self.file, &self.held) && self.file.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) {
            return;
        }
        let _ = std::fs::remove_file(&self.note);
    }
}

/// Whether an item so is copied to the trash of a disk that cannot exchange names.
pub(super) fn copies(meta: &Metadata) -> bool {
    meta.is_file() && meta.len() <= COPIED
}

/// Whether `item` is still the `file` open, as it `was`.
fn same(file: &File, item: &Path, was: &Metadata) -> bool {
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

/// Our empty `file` removed from `path`: not what another program put there meanwhile, or in it.
pub(super) fn remove_empty(file: &File, path: &Path) -> Result<()> {
    #[cfg(test)]
    fat_names::steps::note("removed", path)?;
    let meta = file.metadata()?;
    if !is(file, path) || meta.is_file() && meta.len() > 0 {
        log!("{path:?} is no longer the empty one made for the trash: left");
        return Ok(());
    }
    if !meta.is_dir() {
        return std::fs::remove_file(path);
    }
    std::fs::remove_dir(path).or_else(|e| if e.kind() == ErrorKind::DirectoryNotEmpty { Ok(()) } else { Err(e) })
}

/// The trash the crate sends `item` to, a real path, and the place its note says: whole in the trash of
/// the home folder, from the top of the disk in the disk's own.
fn bin_of(item: &Path) -> Option<(PathBuf, PathBuf)> {
    let top = |p: &Path| crate::devices::mount_of(&p.to_string_lossy()).map(PathBuf::from);
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = var("XDG_DATA_HOME").or_else(|| Some(var("HOME")?.join(".local/share")))?.join("Trash");
    let home = home.ancestors().find_map(|there| Some(there.canonicalize().ok()?.join(home.strip_prefix(there).ok()?)))?;
    let disk = top(item)?;
    if top(&home)? == disk {
        return Some((home, item.into()));
    }
    let place = item.strip_prefix(&disk).ok().filter(|p| !p.as_os_str().is_empty())?;
    // SAFETY: a number of this process, always given.
    Some((disk_bin(&disk, unsafe { libc::getuid() }).ok()?, place.into()))
}

/// The trash of the user `uid` on the disk mounted at `top`: in the `.Trash` the administrator made for
/// all, if it is as it must be (no link, sticky) and has one, otherwise `.Trash-<uid>`, made if needed.
pub(super) fn disk_bin(top: &Path, uid: u32) -> Result<PathBuf> {
    let shared = top.join(".Trash");
    if shared.is_dir() {
        let meta = shared.symlink_metadata()?;
        let own = shared.join(uid.to_string());
        if !meta.is_symlink() && meta.permissions().mode() & 0o1000 != 0 && own.is_dir() {
            return Ok(own);
        }
    }
    let own = top.join(format!(".Trash-{uid}"));
    if !own.is_dir() {
        std::fs::create_dir(&own)?;
    }
    Ok(own)
}

/// The note of an item that was at `place`, deleted now.
fn text(place: &Path) -> String {
    /// What the crate leaves as it is, and "/".
    const KEPT: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'.').remove(b'~').remove(b'/');
    let named = || jiff::tz::TimeZone::get(std::fs::read_to_string("/etc/timezone").ok()?.trim()).ok();
    let zone = jiff::tz::TimeZone::try_system().ok().or_else(named).unwrap_or(jiff::tz::TimeZone::unknown());
    let now = jiff::Timestamp::now().to_zoned_datetime(zone);
    format!("[Trash Info]\nPath={}\nDeletionDate={}\n", percent_encoding::percent_encode(OsStr::as_bytes(place.as_os_str()), KEPT), now.strftime("%Y-%m-%dT%H:%M:%S"))
}

fn parent(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}
