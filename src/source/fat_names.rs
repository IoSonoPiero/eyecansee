//! The names a rename of ours gives on a FAT or exFAT disk, and what is under them (D460, 28/12/2026).
//! An external disk whose file system is not known (through FUSE) is taken for one of them.
//! The FAT of Linux writes the new name with a size of 0 and no place on the disk, and the true ones
//! only when it writes the item itself: more than 35 seconds later, measured on a FAT32 image. A
//! stick pulled out meanwhile had an empty file under the new name, and nothing under the old one.
//! Neither the item written before the rename nor its folder written after it helps: the item written
//! after it does. A folder has the same: without its place on the disk, all it holds is lost.
//!
//! So each rename (`local::rename_free`, `local::rename_patient` and those made with them) ends here:
//! the item, then the folder it is in, then the one it left. Before "done" is said, and before an
//! original goes. On Linux, on those disks alone: on any other one call of the system (`crypt::late_names`).
//!
//! That is not enough when `to` has an item already (28/12/2026): the kernel itself writes the old name
//! erased within the rename, as it throws away the item replaced on a disk mounted with `flush` (as the
//! desktops do), and the new one only when we ask. Pulled out between the two, the file had no name
//! at all. There the two names are exchanged instead (`swap`), and nothing goes until both are written.
//! What Windows does there was not looked at: it stays as it was.

use std::path::{Path, PathBuf};

#[cfg(target_os = "linux")]
mod going;
#[cfg(target_os = "linux")]
pub(crate) use going::held;
pub(crate) use going::{Going, Left, going, together};

/// Elsewhere than on Linux nothing is held as it is deleted, nor waited for.
#[cfg(not(target_os = "linux"))]
mod going {
    #[derive(Default)]
    pub(crate) struct Going;

    impl Going {
        pub(crate) fn delete(&self, _: &std::path::Path, _: bool) -> Option<std::io::Result<()>> {
            None
        }

        pub(crate) fn flush(&self) -> std::io::Result<()> {
            Ok(())
        }
    }

    pub(crate) struct Left;

    impl Left {
        pub(crate) fn of(_: &std::path::Path, _: bool) -> Option<Self> {
            None
        }

        pub(crate) fn off(&self) -> std::io::Result<()> {
            Ok(())
        }
    }

    pub(crate) fn going() -> std::sync::Arc<Going> {
        Default::default()
    }

    pub(crate) async fn together<T>(job: impl Future<Output = T>) -> T {
        job.await
    }
}

/// The file `path`, or the link, deleted; on a stick held until its name is off the disk (`Going`).
pub(crate) fn remove(path: &Path) -> std::io::Result<()> {
    going().delete(path, false).unwrap_or_else(|| std::fs::remove_file(path))
}

/// `from` renamed `to` by `rename`, then written to the disk under its new name, with the two folders of a
/// move. `alone`: with its folder too when it stays in it; otherwise the caller writes that one, once for all
/// the files that came into it (`transfer::synced`). An error when `to` has the name: the disk may
/// not have what is in it.
/// The item is open before its rename: another program that writes to the stick between the two has the old name erased
/// there before the new one is whole, so nothing else is done in between (SPOFAT, 2/1/2027). With eight threads that write
/// without a pause 16 runs of 600 had such a moment on a FAT32, and 170 when it was opened after. Exchanged with an empty
/// file (`swap`) none had, but for half the time of a move that one is in the place of a photo, and stays there if the
/// program is killed.
#[cfg(target_os = "linux")]
pub(crate) fn renamed(from: &Path, to: &Path, alone: bool, rename: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
    let (old, new) = (parent(from), parent(to));
    if !late(new) {
        return rename();
    }
    // A link or a pipe is not opened (`item`).
    let file = from.symlink_metadata().ok().filter(|m| m.is_file() || m.is_dir()).and_then(|_| opened(from).ok());
    rename()?;
    #[cfg(test)]
    let _ = steps::note("renamed", to);
    let written = || {
        match &file {
            Some(file) => written(file, to)?,
            None => item(to)?,
        }
        if alone || old != new {
            super::folder_on_disk(new)?;
        }
        if old != new {
            // Gone meanwhile with nothing left in it: what was in it is on the disk already.
            super::folder_on_disk(old).map(drop).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })?;
        }
        Ok(())
    };
    written().inspect_err(|e| log!("rename {from:?} to {to:?}: made, not written to the disk: {e}"))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn renamed(_: &Path, _: &Path, _: bool, rename: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
    rename()
}

/// The file or folder `path` of a FAT disk written to it. One that can be neither read nor written by
/// us is left to the system, as before.
#[cfg(target_os = "linux")]
fn item(path: &Path) -> std::io::Result<()> {
    use std::io::ErrorKind::PermissionDenied;
    // Nothing is in a link or a pipe, which would be followed or waited on (NTFS through FUSE has them).
    let kind = path.symlink_metadata()?.file_type();
    if !kind.is_file() && !kind.is_dir() {
        return Ok(());
    }
    match opened(path) {
        Err(e) if e.kind() == PermissionDenied => {
            log!("{path:?} not opened, so not written to the disk: {e}");
            Ok(())
        }
        open => written(&open?, path),
    }
}

/// `path` open to be written to its disk: to read, or to write where only that is allowed.
#[cfg(target_os = "linux")]
fn opened(path: &Path) -> std::io::Result<std::fs::File> {
    let denied = |e: &std::io::Error| e.kind() == std::io::ErrorKind::PermissionDenied;
    std::fs::File::open(path).or_else(|e| if denied(&e) { std::fs::File::options().write(true).open(path) } else { Err(e) })
}

/// The file or folder open as `file`, now `path`, written to its disk; one that cannot do it when asked is
/// no error, as for `folder_on_disk`.
#[cfg(target_os = "linux")]
pub(crate) fn written(file: &std::fs::File, path: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    steps::note("item", path)?;
    #[cfg(not(test))]
    let _ = path;
    file.sync_all().or_else(cannot)
}

/// The clusters taken on a FAT disk written to it, and no name: `file`, open, has been `written`, and nothing of it is
/// left. For the new folder `dir`, before the one above has its name written.
#[cfg(target_os = "linux")]
pub(crate) fn table_alone(file: &std::fs::File, dir: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    steps::note("table", dir)?;
    #[cfg(not(test))]
    let _ = dir;
    file.sync_data().or_else(cannot)
}

/// No error, when `e` is of a disk that cannot write when asked.
#[cfg(target_os = "linux")]
fn cannot(e: std::io::Error) -> std::io::Result<()> {
    if matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOTSUP | libc::ENOSYS)) { Ok(()) } else { Err(e) }
}

/// The clusters of a file just written, on a FAT disk as taken before its name has them: the FAT of Linux writes
/// the name of a file, with its size, before the table, and a stick pulled out between the two had a name on
/// clusters not taken, which cannot be read. Any folder `dir` of the disk, written, takes the table with it; the
/// one of the new name writes that too, empty until the file is written. Nothing on an internal disk (`goes`).
pub(crate) fn table_first(dir: &Path) -> std::io::Result<()> {
    if goes(dir) { super::folder_on_disk(dir).map(drop) } else { Ok(()) }
}

/// The size of the folder `dir`, for `grown`.
#[cfg(target_os = "linux")]
pub(crate) fn size(dir: &Path) -> u64 {
    dir.metadata().map_or(0, |m| m.len())
}

/// `dir` written to its disk if it has grown from `was` for a name just made in it, one with no clusters yet (CESTCRE). Its
/// new cluster is in the table with the first thing written to the disk, and has in it what was there before until the
/// folder itself is written: names of nothing, if the stick is pulled out between the two. So this comes before
/// anything else is written, and before another folder can grow.
#[cfg(target_os = "linux")]
pub(crate) fn grown(dir: &Path, was: u64) -> std::io::Result<()> {
    // By a cluster; the disks of the tests by some bytes for each name.
    if size(dir) >= was + 512 { table_first(dir) } else { Ok(()) }
}

/// `table_first` by way of `dir`, with room in it for the new names `paths` of files that have their clusters already: for
/// them it would grow too late (`grown`). Made for empty ones, which go: a folder never gets shorter.
#[cfg(target_os = "linux")]
pub(crate) fn room<'a>(dir: &Path, paths: impl IntoIterator<Item = &'a Path>) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if !goes(dir) {
        return Ok(());
    }
    // To read alone: closed after writing, a disk mounted with `flush` waits 100 ms.
    let empty = |path: &&Path| std::fs::File::options().read(true).custom_flags(libc::O_CREAT | libc::O_EXCL).open(path).is_ok();
    // One that cannot be made is said by who makes it for good.
    let made: Vec<_> = paths.into_iter().filter(empty).collect();
    made.into_iter().try_for_each(std::fs::remove_file)?;
    table_first(dir)
}

/// `file`, just written whole as the new `path`, on the disk: its clusters as taken first (`table_first`).
pub(crate) fn new_on_disk(file: &std::fs::File, path: &Path) -> std::io::Result<()> {
    table_first(parent(path))?;
    file.sync_all()
}

/// `table_first` of the new file `path`, before its writer closes it, which writes its name. The writer of OpenDAL keeps
/// the last piece until then: the file is given its `size` here, so that all its clusters are taken, and the piece comes
/// into them.
pub(crate) async fn table_before_close(path: std::path::PathBuf, size: u64) -> std::io::Result<()> {
    let first = move || {
        if !goes(parent(&path)) {
            return Ok(());
        }
        // One with nothing in it has no clusters, and is not there yet.
        #[cfg(target_os = "linux")]
        if size > 0 {
            longer(&path, size)?;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = size;
        table_first(parent(&path))
    };
    tokio::task::spawn_blocking(first).await.map_err(std::io::Error::other)?
}

/// The file `path` given its `size` without being opened: a disk mounted with `flush`, as the desktops do, holds for a tenth
/// of a second whoever closes a file open for writing.
#[cfg(target_os = "linux")]
fn longer(path: &Path, size: u64) -> std::io::Result<()> {
    let own = std::ffi::CString::new(std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()))?;
    // SAFETY: a path ended by a zero, for the call.
    if unsafe { libc::truncate(own.as_ptr(), size.try_into().map_err(std::io::Error::other)?) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// Every name changed on the disk of `dir` written to it, then `dir` itself (`folder_on_disk`): for a name that
/// goes. The folder alone is not enough on the FAT of Linux: the first cluster of a folder made since the disk
/// was mounted is written with the folder it was made in, not with its own, and a name erased there was still on
/// the disk after the folder was written (28/12/2026). The file that goes is kept open by the caller until this
/// returns: its clusters are given back as it is closed, so never before its name is off the disk. Pulled out
/// between the two, a stick had the name on clusters given back: it cannot be read, and the kernel sets the whole
/// disk read-only when it is deleted. A disk that cannot do it when asked is no error. On an internal disk
/// `dir` alone (`goes`).
#[cfg(target_os = "linux")]
pub(crate) fn names_on_disk(dir: &Path) -> std::io::Result<()> {
    let all = goes(dir);
    #[cfg(test)]
    if all {
        steps::note("disk", dir)?;
    }
    // A folder the tests say is such a disk is on the disk of the tests: not all of that one.
    #[cfg(test)]
    let all = all && crate::crypt::pretend::said(dir).is_none();
    if all {
        going::whole_disk(&std::fs::File::open(dir)?)?;
    }
    super::folder_on_disk(dir).map(drop)
}

/// Whether `path` is the item open as `file`.
#[cfg(target_os = "linux")]
pub(crate) fn is(file: &std::fs::File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let id = |m: std::fs::Metadata| (m.dev(), m.ino());
    file.metadata().ok().map(id).is_some_and(|own| path.symlink_metadata().ok().map(id) == Some(own))
}

/// `item`, open, goes from the name `from` to `to`, of the same disk, and `other`, which has that one, to
/// `from`: in one step, then written so that at each moment the disk has `item` under one of the two, and
/// a file of the name `to`. At the end both are on the disk, their folders too.
/// An error: whether each has the name it had, surely on the disk too, so that `other` may be what is
/// kept, or what goes. If not, neither may be deleted. `source::flag_refused` of it: nothing was done.
#[cfg(target_os = "linux")]
pub(crate) fn swap((item, from): (&std::fs::File, &Path), (other, to): (&std::fs::File, &Path)) -> Result<(), (std::io::Error, bool)> {
    let exchange = || {
        #[cfg(test)]
        steps::note("swapped", to)?;
        // `to` first: the kernel tells the programs that watch the folders of each of the two moves, that of the
        // name given first before the other. The other way round the last it said of the trash was that `item`
        // had left it, and GNOME no longer showed it (28/12/2026). On the disk it is the same.
        super::rename_flagged(to, from, libc::RENAME_EXCHANGE)
    };
    // One after the other: the first is whole under its name before the other name is written.
    let both = |first: &Path, then: &Path| {
        written(item, first)?;
        super::folder_on_disk(parent(first))?;
        written(other, then)?;
        super::folder_on_disk(parent(then)).map(drop)
    };
    exchange().map_err(|e| (e, true))?;
    both(to, from).map_err(|e| {
        // Never what another program put there meanwhile.
        let back = if is(item, to) && is(other, from) { exchange().and_then(|()| both(from, to)) } else { Err(std::io::ErrorKind::NotFound.into()) };
        log!("{from:?} and {to:?} exchanged, not written to the disk: {e}; given back: {back:?}");
        (e, back.is_ok())
    })
}

/// The new file `temp`, whole on the disk, takes the name of `real`, which goes (`swap`). `None`: not on a
/// FAT disk, or one that does not exchange names, and nothing was done. An error: `temp` is gone, unless
/// it may be the only whole one.
#[cfg(target_os = "linux")]
fn take_over(temp: &Path, real: &Path) -> Option<std::io::Result<()>> {
    if !late(parent(real)) {
        return None;
    }
    let (new, old) = (opened(temp).ok()?, opened(real).ok()?);
    match swap((&new, temp), (&old, real)) {
        Err((e, _)) if super::flag_refused(&e) => return None,
        Err((e, sure)) => {
            if sure {
                let _ = remove(temp);
            }
            return Some(Err(e));
        }
        Ok(()) => {}
    }
    let remove = || {
        #[cfg(test)]
        steps::note("removed", temp)?;
        std::fs::remove_file(temp)
    };
    if is(&old, temp)
        && !shared(temp, None)
        && let Err(e) = remove()
    {
        log!("replace {real:?}: the original left as {temp:?}: {e}");
    }
    // `old` is open until its name is off the disk.
    Some(names_on_disk(parent(real)))
}

/// The new file `temp`, whole on the disk, takes the name of `real`: by `take_over`, or where the two cannot be exchanged
/// by `rename`, `real` held on a stick until its name is off the disk. An error: as of `take_over`.
pub(crate) fn over(temp: &Path, real: &Path, rename: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    if let Some(done) = take_over(temp, real) {
        return done;
    }
    #[cfg(target_os = "linux")]
    let old = if goes(parent(real)) { held(real).ok() } else { None };
    #[cfg(not(target_os = "linux"))]
    let _ = real;
    rename().inspect_err(|_| _ = remove(temp))?;
    #[cfg(target_os = "linux")]
    if old.is_some() {
        return names_on_disk(parent(real));
    }
    Ok(())
}

/// Whether the hidden `file` may be a second name of the bytes of `photo`, or of another file hidden next to
/// it: of the same size and date, on a FAT disk. A rename writes the new name before the old one is
/// erased: pulled out between the two, the disk has both, and nothing says so. One of them deleted or
/// written over, the other is lost: it stays as it is, hidden (28/12/2026). A copy has a date of its own,
/// and what the disk itself knows for one file with two names is no such thing.
pub(crate) fn shared(file: &Path, photo: Option<&Path>) -> bool {
    on_fat(file) && {
        let hidden = hidden_in(parent(file));
        shared_with(file, hidden.iter().map(PathBuf::as_path).chain(photo))
    }
}

/// Whether `file` is on a disk where a rename cut short leaves two names, or none (`shared`).
pub(crate) fn on_fat(file: &Path) -> bool {
    if on_windows(file) { untold(file) } else { late(parent(file)) }
}

/// Whether the hidden `file`, left by a command cut short, may have the bytes of another name that Windows does not
/// tell of: on any disk of this computer but NTFS and ReFS, which write a rename whole or not at all. It is not
/// deleted there, whatever its size and date: the other may have been changed since, or have another name (DUENOMIREC).
pub(crate) fn untold(file: &Path) -> bool {
    on_windows(file) && !crate::trash::on_share(file) && !matches!(crate::crypt::file_system(parent(file)).as_deref(), Some("ntfs" | "refs"))
}

/// The tests: the folders in which files are treated as on Windows.
#[cfg(test)]
pub(crate) static AS_WINDOWS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

fn on_windows(file: &Path) -> bool {
    #[cfg(test)]
    if AS_WINDOWS.lock().unwrap().iter().any(|dir| file.starts_with(dir)) {
        return true;
    }
    let _ = file;
    cfg!(windows)
}

/// The files hidden in `dir` that a command of EyeCanSee left, or is making.
pub(crate) fn hidden_in(dir: &Path) -> Vec<PathBuf> {
    #[cfg(test)]
    HIDDEN_READ.with(|n| n.set(n.get() + 1));
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|i| super::leftover(&i.file_name().to_string_lossy())).map(|i| i.path()).collect()
}

#[cfg(test)]
thread_local! {
    /// How many times this thread asked `hidden_in`.
    pub(crate) static HIDDEN_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `shared` on a FAT disk, `others` being the files that may have the bytes of `file`: those `hidden_in` its folder.
pub(crate) fn shared_with<'a>(file: &Path, others: impl IntoIterator<Item = &'a Path>) -> bool {
    #[cfg(unix)]
    let number = |m: &std::fs::Metadata| Some(std::os::unix::fs::MetadataExt::ino(m));
    // Not told there: `file` itself is known by its path.
    #[cfg(not(unix))]
    let number = |_: &std::fs::Metadata| None::<u64>;
    let what = |p: &Path| p.symlink_metadata().ok().filter(|m| m.is_file() && m.len() > 0).map(|m| (m.len(), m.modified().ok(), number(&m)));
    let Some(own) = what(file) else { return false };
    let twin = others.into_iter().find(|p| *p != file && what(p).is_some_and(|w| (w.0, w.1) == (own.0, own.1) && (w.2.is_none() || w.2 != own.2)));
    if let Some(twin) = &twin {
        log!("{file:?} has the size and date of {twin:?}: maybe the same bytes on the disk, left hidden");
    }
    twin.is_some()
}

/// The hidden name, with no folder, under which the new version of `photo`, named `own`, is written: that of
/// `save_names`, or another one (`copy_name`) when a file has it that must not be written over (`shared`).
pub(crate) fn new_name(photo: &Path, own: &str) -> String {
    let new = super::save_names(own).0;
    if shared(&photo.with_file_name(&new), Some(photo)) { crate::trash::copy_name(own) } else { new }
}

/// Every folder of the item `top`, just copied, and the one that holds it, written to a FAT disk; on any
/// other the one that holds it, which has its new name (audit 30/12 F30.2): before what it was copied from
/// goes. Its files are already, each as it was made.
pub(crate) fn tree_on_disk(top: &Path) -> std::io::Result<()> {
    if !late(parent(top)) {
        return super::folder_on_disk(parent(top)).map(drop);
    }
    let mut folders = vec![top.to_path_buf()];
    while let Some(dir) = folders.pop() {
        if dir.symlink_metadata()?.is_dir() {
            for below in std::fs::read_dir(&dir)? {
                folders.push(below?.path());
            }
            super::folder_on_disk(&dir)?;
        }
    }
    super::folder_on_disk(parent(top)).map(drop)
}

/// `std::fs::create_dir_all`, the names of the folders it makes written to a FAT disk: something is
/// about to be moved into `dir`, and to leave the place it has. On one that is pulled out, `stick_dirs`.
pub(crate) fn create_dirs(dir: &Path) -> std::io::Result<()> {
    if let Some(made) = stick_dirs(dir) {
        return made;
    }
    let new = missing(dir);
    std::fs::create_dir_all(dir)?;
    if !new.is_empty() && late(dir) {
        new.iter().rev().try_for_each(|made| super::folder_on_disk(parent(made)).map(drop))?;
    }
    Ok(())
}

/// The folders not there of `dir` and those above it, `dir` first.
fn missing(dir: &Path) -> Vec<&Path> {
    dir.ancestors().take_while(|d| !d.as_os_str().is_empty() && d.symlink_metadata().is_err()).collect()
}

/// `create_dirs` on a disk that is pulled out: each is whole there before its name (`new_dir`), and before the next is made
/// in it. `None`: `dir` is on another disk, or there already, and nothing was done.
#[cfg(target_os = "linux")]
pub(crate) fn stick_dirs(dir: &Path) -> Option<std::io::Result<()>> {
    let new = missing(dir);
    let above = new.last().map(|d| parent(d)).filter(|above| goes(above))?;
    // It may be new itself, made by another program and not written yet.
    Some(names_on_disk(above).and_then(|()| new.iter().rev().try_for_each(|made| new_dir(made))))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn stick_dirs(_: &Path) -> Option<std::io::Result<()>> {
    None
}

/// `std::fs::create_dir`, the new folder whole before its name on a disk that is pulled out (`new_dir`).
pub(crate) fn make_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    if goes(parent(dir)) {
        return new_dir(dir);
    }
    std::fs::create_dir(dir)
}

/// The folder `dir` made, or found made meanwhile: its cluster on the disk first, and taken in the table, then its name. The
/// FAT of Linux writes the name before the table when it is asked for the folder above alone (29/12/2026).
#[cfg(target_os = "linux")]
fn new_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir(dir).or_else(|e| if dir.is_dir() { Ok(()) } else { Err(e) })?;
    table_alone(&std::fs::File::open(dir)?, dir)?;
    super::folder_on_disk(parent(dir)).map(drop)
}

/// `crypt::late_names`; "FAT" in this file is any disk it says so of.
fn late(dir: &Path) -> bool {
    #[cfg(target_os = "linux")]
    return crate::crypt::late_names(dir);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = dir;
        false
    }
}

/// Whether `dir` is on a FAT disk that is pulled out, as the trash asks before it copies: on an internal one
/// nothing more is written than the names (D466). Asked of a FAT disk alone, as it reads the mounts.
pub(crate) fn goes(dir: &Path) -> bool {
    late(dir) && crate::trash::system::by_copy(dir)
}

fn parent(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

/// What the tests see written to the disk, in order.
#[cfg(all(test, target_os = "linux"))]
pub(crate) mod steps {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    static WATCHED: Mutex<Vec<(PathBuf, Vec<String>)>> = Mutex::new(Vec::new());
    static REFUSED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    static NEVER: Mutex<Vec<(PathBuf, &str, i32)>> = Mutex::new(Vec::new());
    static FAILS: Mutex<Vec<(PathBuf, usize, bool)>> = Mutex::new(Vec::new());
    type Then = std::sync::Arc<dyn Fn() + Send + Sync>;
    static THEN: Mutex<Vec<(PathBuf, &str, Then)>> = Mutex::new(Vec::new());

    /// What happens below `dir`, a real path, is noted from now on.
    pub(crate) fn watch(dir: &Path) {
        WATCHED.lock().unwrap().push((dir.to_path_buf(), Vec::new()));
    }

    /// Each item below `dir` is refused from now on, once renamed: EIO, as on a stick pulled out.
    pub(crate) fn refuse(dir: &Path) {
        REFUSED.lock().unwrap().push(dir.to_path_buf());
    }

    /// The disk of `dir` does not exchange names, as exFAT.
    pub(crate) fn no_swap(dir: &Path) {
        never(dir, "swapped", libc::EINVAL);
    }

    /// Below `dir` the step `what` always fails, with the error `code` of the system: "copied" with ENOSPC, the disk has
    /// room for no copy; "named" with EINVAL, it cannot be asked not to rename over a file, as one through FUSE.
    pub(crate) fn never(dir: &Path, what: &'static str, code: i32) {
        NEVER.lock().unwrap().push((dir.to_path_buf(), what, code));
    }

    /// The step `n` below `dir` from now, the first being 0, fails: EIO. With `on` all those after it too.
    pub(crate) fn fail(dir: &Path, n: usize, on: bool) {
        let mut fails = FAILS.lock().unwrap();
        fails.retain(|(d, ..)| d != dir);
        fails.push((dir.to_path_buf(), n, on));
    }

    /// `act` is called before each step `what` below `path`, or of it.
    pub(crate) fn then(path: &Path, what: &'static str, act: impl Fn() + Send + Sync + 'static) {
        THEN.lock().unwrap().push((path.to_path_buf(), what, std::sync::Arc::new(act)));
    }

    pub(crate) fn note(what: &str, path: &Path) -> std::io::Result<()> {
        let acts: Vec<Then> = THEN.lock().unwrap().iter().filter(|(p, w, _)| *w == what && path.starts_with(p)).map(|(.., act)| act.clone()).collect();
        acts.iter().for_each(|act| act());
        if let Some((dir, steps)) = WATCHED.lock().unwrap().iter_mut().find(|(dir, _)| path.starts_with(dir)) {
            steps.push(format!("{what} {}", path.strip_prefix(dir).unwrap().display()));
        }
        let below = |dirs: &Mutex<Vec<PathBuf>>| dirs.lock().unwrap().iter().any(|dir| path.starts_with(dir));
        let mut fails = FAILS.lock().unwrap();
        let at = fails.iter().position(|(dir, ..)| path.starts_with(dir));
        let now = at.is_some_and(|at| fails[at].1 == 0);
        match at {
            Some(at) if now && !fails[at].2 => _ = fails.remove(at),
            Some(at) => fails[at].1 = fails[at].1.saturating_sub(1),
            None => {}
        }
        if now || what == "item" && below(&REFUSED) {
            return Err(std::io::Error::from_raw_os_error(libc::EIO));
        }
        match NEVER.lock().unwrap().iter().find(|(dir, never, _)| *never == what && path.starts_with(dir)) {
            Some((.., code)) => Err(std::io::Error::from_raw_os_error(*code)),
            None => Ok(()),
        }
    }

    /// The steps below `dir` since the last time, a hidden name told as "(hidden)".
    pub(crate) fn taken(dir: &Path) -> Vec<String> {
        let steps = WATCHED.lock().unwrap().iter_mut().find(|(d, _)| d == dir).map(|(_, steps)| std::mem::take(steps)).unwrap_or_default();
        steps.into_iter().map(|s| match s.rsplit_once('/') {
            Some((dir, own)) if own.starts_with('.') && own.contains(".eyecansee-") => format!("{dir}/(hidden)"),
            _ => s,
        }).collect()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod live;
#[cfg(all(test, target_os = "linux"))]
mod live_beside;
#[cfg(all(test, target_os = "linux"))]
mod live_ex;
#[cfg(all(test, target_os = "linux"))]
pub(crate) mod live_gap;
#[cfg(all(test, target_os = "linux"))]
mod live_group;
#[cfg(all(test, target_os = "linux"))]
mod live_ways;
#[cfg(all(test, target_os = "linux"))]
mod shared_tests;
#[cfg(all(test, target_os = "linux"))]
mod tests;
