//! A file of this computer replaced by a new version (#90) in about the time of a plain write:
//! the new file is written whole under its hidden name next to the old one, then takes its name
//! in one step (`rename` on Linux, `ReplaceFileW` on Windows). Until then the old file stays as it
//! was, and nothing is read again in the folder.
//!
//! Up to 0.75.0 the new content was written into the old file, which kept everything that is not
//! content; the same is kept here:
//! - a file that cannot be written (read-only, no permission, held by another program on
//!   Windows) fails the same way, before anything is written: it is opened for writing first;
//! - a link leads to the file it points to, which is the one replaced: the link stays a link. One that leads out of its
//!   folder is replaced itself, and what it leads to is not touched (`over_link`, D527);
//! - Linux: permissions, owner and group (where allowed), and the extended attributes, the ACL
//!   (`system.posix_acl_access`) and the SELinux label (`security.selinux`) among them, copied to
//!   the new file before it takes the name. Disks that have none of these (FAT, exFAT) refuse the
//!   copy, which is skipped;
//! - Windows: `ReplaceFileW` gives the new file the old one's attributes, creation time, ACL and
//!   other streams (`Zone.Identifier`);
//! - a file with more than one name (hard links), which a rename would split: the new file is
//!   written whole under the hidden name first, renamed ".name.eyecansee-inplace" once whole,
//!   then copied into the old file in place, so every name sees the new content; it is deleted
//!   only when the copy is finished. If that fails halfway (a full disk), the old bytes go back
//!   (`in_place`). If the app is closed during the copy, `Store::recover` finds the
//!   ".eyecansee-inplace" file whole and makes the copy again.
//!
//! A folder where no file can be made (no permission, as a folder of mode 555) whose file can be
//! written: the hidden file cannot be there, and the new content is written into the file in
//! place, once whole on this computer (`in_place`).

use std::fs::{File, Metadata, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::paste_stop::Cancel;
use crate::replaced::Away;
use crate::source::{self, Error, Store};

use super::Chunks;

/// `file`, the local path of `path` of `op`, replaced by the file of `chunks`; the file replaced
/// sent `away` (a paste, #377: `crate::replaced`), and where it went, or deleted for good (`None`).
pub(super) async fn write_over(op: &Store, path: &str, file: PathBuf, (size, chunks): (u64, Chunks), away: Option<source::Deletion>) -> Result<Option<Away>, Error> {
    let real = real_file(&file);
    let there = store_path(op, &real);
    // Through a link, a save of the file it leads to writes the same hidden file too (`write_here` has `path`).
    let _alone = match &there {
        Some(there) if real != file => crate::save_lock::alone(op, there)?,
        _ => None,
    };
    // `Store::recover` leaves the hidden file alone, also next to the file a link leads to.
    let saving: Vec<String> = [Some(path.to_string()), there].into_iter().flatten().collect();
    let saving = crate::save_lock::saving(op, saving);
    let cancel = crate::paste_stop::here();
    let (asked, rt, store, own) = (super::seen::asked(), tokio::runtime::Handle::current(), op.clone(), path.to_string());
    let still = move || rt.block_on(asked.still(&own, store.stamp(&own)));
    let r = tokio::task::spawn_blocking(move || replace(&file, &real, (size, chunks, cancel), away, &still)).await;
    drop(saving);
    r.map_err(|e| ("error-detail", e.to_string()))?
}

/// Can the file be written? As `replace` asks before a paste over it: a read-only file is not
/// saved over by the editor either, the same on every path (renaming it aside worked, and the
/// original then could not be deleted on Windows).
pub(super) async fn writable(file: &Path) -> Result<(), Error> {
    let asked = file.to_path_buf();
    match source::off(move || OpenOptions::new().write(true).open(asked).map(drop)).await? {
        Ok(()) => Ok(()),
        Err(e) => Err(at_aside(file, "open", e).await),
    }
}

/// Whether `file` is a link to a file out of its folder and of those in it, there or not, also by another link.
fn leads_out(file: &Path) -> bool {
    let (Ok(link), Some(dir)) = (file.read_link(), file.parent()) else { return false };
    let Ok(dir) = dir.canonicalize() else { return true };
    match file.canonicalize() {
        Ok(real) => !real.is_dir() && !real.starts_with(&dir),
        Err(_) => {
            // It leads nowhere: in the folder only when the name it says is free there.
            let to = dir.join(link);
            to.symlink_metadata().is_ok() || !to.parent().and_then(|p| p.canonicalize().ok()).is_some_and(|p| p.starts_with(&dir))
        }
    }
}

/// The file a link leads to, in its folder (`leads_out`); any other file as it is, and any other link.
fn real_file(file: &Path) -> PathBuf {
    match file.symlink_metadata() {
        Ok(m) if m.file_type().is_symlink() && !leads_out(file) => file.canonicalize().unwrap_or_else(|_| file.to_path_buf()),
        _ => file.to_path_buf(),
    }
}

/// `real` as a path of `op`, when it is below its root.
fn store_path(op: &Store, real: &Path) -> Option<String> {
    let Store::Dal(dal) = op else { return None };
    let root = PathBuf::from(dal.info().root());
    let rel = real.strip_prefix(&root).ok()?;
    Some(rel.iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>().join("/"))
}

/// An error of the disk about `file`, as OpenDAL words it: the error bar says it plainly with
/// the image's name (`fault::recognise`). Off the threads of the runtime, as it may wait
/// (`stick::told`); from a task of it, `at_aside`.
pub(super) fn at(file: &Path, what: &'static str) -> impl Fn(std::io::Error) -> Error {
    move |e| ("error-detail", crate::stick::told(file, worded(file, what, &e)))
}

/// The error `e` as `at` says it, from a task of the runtime.
pub(super) async fn at_aside(file: &Path, what: &str, e: std::io::Error) -> Error {
    ("error-detail", crate::stick::told_aside(file, worded(file, what, &e)).await)
}

fn worded(file: &Path, what: &str, e: &std::io::Error) -> String {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    format!("{what}, context: {{ path: {name} }} => {e}")
}

/// The work of `write_over`, in a thread where waiting on the disk is fine. `file` is the path
/// asked for, `real` the file it leads to. A file reached through a link, one with more than one
/// name, or one written in place is not sent `away`: it is replaced as before (#377), only `still` the
/// one it was after the answer of a paste (INCSOS).
fn replace(file: &Path, real: &Path, (size, mut chunks, cancel): (u64, Chunks, Cancel), away: Option<source::Deletion>, still: &dyn Fn() -> Result<(), Error>) -> Result<Option<Away>, Error> {
    if leads_out(file) {
        return over_link(file, (&mut chunks, &cancel), away, still);
    }
    let original = match OpenOptions::new().write(true).open(real) {
        Ok(f) => f,
        // Gone since it was seen, or a link that leads nowhere: a new file, written through the
        // link as before (the file it names is made).
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let f = File::create(file).map_err(at(file, "write"))?;
            return write_new(f, file, (&mut chunks, &cancel), None).map(|()| None);
        }
        Err(e) => return Err(at(real, "open")(e)),
    };
    let meta = original.metadata().map_err(at(real, "stat"))?;
    let shared = links(&original, &meta) > 1;
    drop(original);
    let own = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = real.with_file_name(source::fat_names::new_name(real, &own));
    // With more names too, though its bytes then go into the old file: next to it they are open to nobody else (E.47).
    let f = match new_hidden(&temp, Some(real)) {
        Ok(f) => f,
        // The file opened for writing above: it can take the new content in place.
        Err(e) if closed_folder(&e) => {
            log!("replace {real:?}: no hidden file next to it ({e}), written in place");
            return super::in_place::write(real, (size, &mut chunks, &cancel), still).map(|()| None);
        }
        Err(e) => return Err(at(&temp, "write")(e)),
    };
    write_new(f, &temp, (&mut chunks, &cancel), Some((real, &meta)))?;
    // The new file whole: the one it replaces goes to the trash, then the new one takes its name.
    let away = away.filter(|_| !shared && real == file);
    if away.is_none()
        && let Err(e) = still()
    {
        let _ = source::fat_names::remove(&temp);
        return Err(e);
    }
    // Windows: what is not content of the old file, kept for the new one (`ReplaceFileW` did it).
    let like = away.map(|_| super::like::take(real, &temp));
    let gone = match away.map(|how| crate::replaced::put_away(real, how)) {
        Some(Err(e)) => {
            let _ = source::fat_names::remove(&temp);
            return Err(e);
        }
        Some(Ok(a)) => Some(a),
        None => None,
    };
    if shared {
        // Under its own name the new file is known whole: a copy cut short is made again.
        let whole = real.with_file_name(crate::trash::in_place_name(&own));
        if let Err(e) = source::rename_patient(&temp, &whole) {
            let _ = source::fat_names::remove(&temp);
            return Err(at(real, "replace")(e));
        }
        return super::in_place::names(&whole, real).map(|()| None);
    }
    let placed = if gone.is_some() {
        source::rename_patient(&temp, real).inspect(|()| like.iter().for_each(|l| super::like::give(l, real))).inspect_err(|_| _ = source::fat_names::remove(&temp))
    } else {
        placed_over(&temp, real)
    };
    if let Err(e) = &placed
        && let Some(e) = gone.as_ref().and_then(|a| crate::replaced::not_back(a, &e.to_string()))
    {
        return Err(e);
    }
    placed.map(|()| gone).map_err(at(real, "replace"))
}

/// The new file in place of the link `file` itself, which is sent `away` as a file is (D527). It takes nothing of what
/// the link leads to, which is not even opened; where no hidden file can be made there is no other way, and it is refused.
/// Not sent away, only `still` what was there after the answer of a paste, by the file it leads to (INCSOSLNK).
fn over_link(file: &Path, new: (&mut Chunks, &Cancel), away: Option<source::Deletion>, still: &dyn Fn() -> Result<(), Error>) -> Result<Option<Away>, Error> {
    let own = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = file.with_file_name(source::fat_names::new_name(file, &own));
    write_new(new_hidden(&temp, None).map_err(at(&temp, "write"))?, &temp, new, None)?;
    let undone = || _ = source::fat_names::remove(&temp);
    if away.is_none() {
        still().inspect_err(|_| undone())?;
    }
    let gone = away.map(|how| crate::replaced::put_away(file, how)).transpose().inspect_err(|_| undone())?;
    if let Err(e) = source::rename_patient(&temp, file) {
        undone();
        return Err(gone.as_ref().and_then(|a| crate::replaced::not_back(a, &e.to_string())).unwrap_or_else(|| at(file, "replace")(e)));
    }
    Ok(gone)
}

/// The file of `chunks` written into `f`, just made as `to`, flushed to the disk (as OpenDAL's
/// writer did: a full disk or a network share that fails says so here at the latest) and, with
/// `like`, given what the file it replaces has (`keep`). On a FAT disk of Linux its clusters are written
/// as taken first (`fat_names::table_first`). Deleted at any failure, and by `cancel`.
fn write_new(mut f: File, to: &Path, (chunks, cancel): (&mut Chunks, &Cancel), like: Option<(&Path, &Metadata)>) -> Result<(), Error> {
    let disk = at(to, "write");
    let r = fill(&mut f, to, (chunks, cancel), &disk).and_then(|()| {
        if let Some((real, meta)) = like {
            keep(&f, real, meta);
        }
        let on_disk = || {
            source::fat_names::table_first(to.parent().unwrap_or(to))?;
            #[cfg(all(test, target_os = "linux"))]
            source::fat_names::steps::note("new", to)?;
            f.sync_all()
        };
        on_disk().map_err(&disk)
    });
    if r.is_err() {
        drop(f);
        let _ = source::fat_names::remove(to);
    }
    r
}

/// The chunks written into `f`, the file `to`, up to `cancel`: heeded before each.
pub(super) fn fill(f: &mut File, to: &Path, (chunks, cancel): (&mut Chunks, &Cancel), disk: &impl Fn(std::io::Error) -> Error) -> Result<(), Error> {
    let mut steps = crate::stick::Steps::new(to.to_path_buf());
    while let Some(chunk) = chunks.blocking_recv() {
        if cancel.asked() {
            return Err(crate::paste_stop::CANCELLED);
        }
        let chunk = chunk.map_err(|e| ("error-detail", e.to_string()))?;
        f.write_all(&chunk).map_err(disk)?;
        steps.wrote(f, chunk.len()).map_err(disk)?;
    }
    // In the tests: Cancel once the last piece is written.
    #[cfg(test)]
    cancel.asked();
    Ok(())
}

/// Could the hidden file not be made because nothing can be made in its folder? No permission
/// (a folder of mode 555, an ACL), or a disk mounted read-only.
pub(crate) fn closed_folder(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem)
}

/// `o`, that a link is not opened with (on Linux; elsewhere it is looked at before).
fn unlinked(o: &mut OpenOptions) -> &mut OpenOptions {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(o, libc::O_NOFOLLOW);
    o
}

/// What has the hidden name `to`, of a new file about to be written there, goes if it is no file: a link, which others may
/// have put there, led the new file out of the folder (audit of 30/12, L30.1). A folder stays, and the file is refused.
pub(super) fn no_link(to: &Path) -> std::io::Result<()> {
    if to.symlink_metadata().is_ok_and(|m| !m.is_file() && !m.is_dir()) { std::fs::remove_file(to) } else { Ok(()) }
}

/// The hidden file `to` opened to be written from the start (`no_link`). One that will replace the file `old` can be
/// read only by its owner on Linux until `keep` gives it the permissions of that file; on Windows it is made with them.
pub(crate) fn new_hidden(to: &Path, old: Option<&Path>) -> std::io::Result<File> {
    no_link(to)?;
    #[cfg(windows)]
    if let Some(old) = old {
        return super::like::new_as(to, old).inspect(|_| super::in_clear::made(to, old));
    }
    let mut o = OpenOptions::new();
    unlinked(o.write(true).create(true).truncate(true));
    #[cfg(unix)]
    if old.is_some() {
        // One left there would keep its own permissions, and who has it open would go on reading it.
        if let Err(e) = std::fs::remove_file(to)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e);
        }
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    }
    o.open(to)
}

/// The new version of `path` written by `write`, under its hidden name `new`: a save (`super::swap`). On this computer it
/// can be read only by its owner while it is written (`new_hidden`), then it is given what is not content of the original
/// before it takes its name, as a paste does (`keep`, `like`). A write that fails leaves nothing.
pub(super) async fn write_hidden<W: Future<Output = Result<(), Error>>>(op: &Store, path: &str, new: &str, write: impl FnOnce(String) -> W) -> Result<(), Error> {
    let Some((real, temp)) = op.local_file(path).zip(op.local_file(new)) else { return write(new.to_string()).await };
    let (old, to) = (real.clone(), temp.clone());
    if let Err(e) = source::off(move || new_hidden(&to, Some(&old)).map(drop)).await? {
        return Err(at_aside(&temp, "write", e).await);
    }
    let to = temp.clone();
    let r = match write(new.to_string()).await {
        Ok(()) => match source::off(move || like_old(&to, &real)).await? {
            Ok(()) => Ok(()),
            Err(e) => Err(at_aside(&temp, "write", e).await),
        },
        Err(e) => Err(e),
    };
    if r.is_err() {
        let gone = source::off(move || source::fat_names::remove(&temp)).await;
        log!("save {path:?}: not written; what there was of it removed: {gone:?}");
    }
    r
}

/// The new file `temp`, whole, given what is not content of `real`, which it will replace. Nothing when that is no longer
/// there: the save finds out by itself.
pub(crate) fn like_old(temp: &Path, real: &Path) -> std::io::Result<()> {
    let Ok(meta) = real.metadata() else { return Ok(()) };
    keep(&unlinked(OpenOptions::new().write(true)).open(temp)?, real, &meta);
    super::like::give(&super::like::take(real, temp), temp);
    Ok(())
}

/// How many names the file has (hard links).
#[cfg(unix)]
fn links(_: &File, meta: &Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::nlink(meta)
}

#[cfg(windows)]
fn links(file: &File, _: &Metadata) -> u64 {
    by_handle(file).map_or(1, |info| info.nNumberOfLinks.into())
}

/// What Windows says of the file open as `file`: how many names it has, its disk and number.
#[cfg(windows)]
pub(crate) fn by_handle(file: &File) -> std::io::Result<windows_sys::Win32::Storage::FileSystem::BY_HANDLE_FILE_INFORMATION> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle};
    // SAFETY: a plain struct filled by the call, on a handle that stays open meanwhile.
    unsafe {
        let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        if GetFileInformationByHandle(file.as_raw_handle(), &mut info) != 0 { Ok(info) } else { Err(std::io::Error::last_os_error()) }
    }
}

/// The new file `f` given what the file `real` it replaces has: owner and group (only root can
/// give a file away; a group of the user's own is allowed), then the permissions (a change of
/// owner clears setuid), then the extended attributes. What the disk refuses is skipped.
#[cfg(unix)]
pub(crate) fn keep(f: &File, real: &Path, meta: &Metadata) {
    use std::os::unix::fs::MetadataExt;
    if let Ok(mine) = f.metadata()
        && (mine.uid(), mine.gid()) != (meta.uid(), meta.gid())
    {
        let r = std::os::unix::fs::fchown(f, Some(meta.uid()), Some(meta.gid()));
        if r.is_err() {
            let _ = std::os::unix::fs::fchown(f, None, Some(meta.gid()));
        }
    }
    let _ = f.set_permissions(meta.permissions());
    #[cfg(target_os = "linux")]
    copy_xattrs(real, f, |_| true);
    #[cfg(not(target_os = "linux"))]
    let _ = real;
}

/// On Windows `ReplaceFileW` does it (`put_over`), or `like` when the old file goes to the trash or is saved over.
#[cfg(windows)]
fn keep(_: &File, _: &Path, _: &Metadata) {}

/// Every extended attribute of `from` whose name is one of `which` set on `to`: user ones, the ACL, the SELinux label.
/// One that cannot be set (`trusted.*` without privileges, a disk without them) is skipped. Whether all are there.
#[cfg(target_os = "linux")]
pub(super) fn copy_xattrs(from: &Path, to: &File, which: impl Fn(&[u8]) -> bool) -> bool {
    use std::ffi::CString;
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    let Ok(from) = CString::new(from.as_os_str().as_bytes()) else { return true };
    // SAFETY: `from` is a C string; `xattr_bytes` passes a null buffer with length 0 (the size
    // only), or a buffer of `len` bytes.
    let Some(list) = xattr_bytes(|buf, len| unsafe { libc::listxattr(from.as_ptr(), buf.cast(), len) }) else { return true };
    let mut all = true;
    for name in list.split(|b| *b == 0).filter(|n| !n.is_empty() && which(n)) {
        let Ok(name) = CString::new(name) else { continue };
        // SAFETY: as `listxattr` above, with `name` a C string too.
        let Some(value) = xattr_bytes(|buf, len| unsafe { libc::getxattr(from.as_ptr(), name.as_ptr(), buf.cast(), len) }) else {
            all = false;
            continue;
        };
        // SAFETY: the descriptor of `to`, open for the call; `name` a C string; `value`'s bytes
        // with their length, read only.
        let set = unsafe { libc::fsetxattr(to.as_raw_fd(), name.as_ptr(), value.as_ptr().cast(), value.len(), 0) };
        if set != 0 {
            log!("replace: attribute {name:?} not kept: {}", std::io::Error::last_os_error());
            all = false;
        }
    }
    all
}

/// What a call of the `getxattr` family gives: its size asked first, then the bytes (asked again
/// if they grew in between).
#[cfg(target_os = "linux")]
fn xattr_bytes(call: impl Fn(*mut u8, usize) -> isize) -> Option<Vec<u8>> {
    for _ in 0..3 {
        let size = usize::try_from(call(std::ptr::null_mut(), 0)).ok()?;
        let mut buf = vec![0u8; size];
        if size == 0 {
            return Some(buf);
        }
        if let Ok(got) = usize::try_from(call(buf.as_mut_ptr(), size)) {
            buf.truncate(got);
            return Some(buf);
        }
    }
    None
}

/// `put_over`, on a FAT disk of Linux with a whole file under the name of `real` at each moment, where it can
/// (`fat_names::over`). An error: `temp` is gone, unless it may be the only whole one.
fn placed_over(temp: &Path, real: &Path) -> std::io::Result<()> {
    source::fat_names::over(temp, real, || put_over(temp, real))
}

/// The new file `temp` takes the name of `real` in one step; `real` is gone.
#[cfg(not(windows))]
fn put_over(temp: &Path, real: &Path) -> std::io::Result<()> {
    source::rename_patient(temp, real)
}

/// `ReplaceFileW`: the new file takes the name and what is not content (attributes, creation
/// time, ACL, other streams such as `Zone.Identifier`) of `real`, which waits as its hidden
/// ".name.eyecansee-aside" (`source::aside_name`) until then and is deleted after; a
/// ".name.eyecansee-old" left by a save cut short is never touched (issue #91). A file held open by another program
/// without sharing its deletion cannot be replaced: everything stays as it was and the error says
/// the file is in use (`fault`). Where the call is not supported (some disks or network shares)
/// a plain replace (`MoveFileExW`, what `std::fs::rename` does) follows.
#[cfg(windows)]
fn put_over(temp: &Path, real: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{REPLACEFILE_IGNORE_ACL_ERRORS, REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW};
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    let own = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let backup = real.with_file_name(source::aside_name(&own));
    // A file left aside by a replace cut short after its new version took the name: seen again
    // under a free name, never deleted (D328).
    crate::aside_back::make_way_here(real)?;
    let (r, t, b) = (wide(real), wide(temp), wide(&backup));
    let flags = REPLACEFILE_IGNORE_MERGE_ERRORS | REPLACEFILE_IGNORE_ACL_ERRORS;
    let replace = || {
        // SAFETY: three paths ending in a zero, alive for the call; the reserved pointers are null.
        if unsafe { ReplaceFileW(r.as_ptr(), t.as_ptr(), b.as_ptr(), flags, std::ptr::null(), std::ptr::null()) } != 0 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        // Asked again only with both files under their names: without its code it is not.
        let as_before = real.symlink_metadata().is_ok() && backup.symlink_metadata().is_err();
        Err(if !as_before && matches!(e.raw_os_error(), Some(5 | 32)) { std::io::Error::other(e) } else { e })
    };
    let Err(e) = source::patiently((temp, real), false, replace) else {
        if let Err(e) = std::fs::remove_file(&backup) {
            log!("replace {real:?}: the original left as {backup:?}: {e}");
        }
        return Ok(());
    };
    log!("replace {real:?}: ReplaceFileW: {e}");
    // ERROR_UNABLE_TO_MOVE_REPLACEMENT_2: the original went to the backup name, the new file did
    // not take its name. The original gets it back.
    if real.symlink_metadata().is_err() && backup.symlink_metadata().is_ok() {
        source::rename_back(&backup, real)?;
    }
    match e.raw_os_error() {
        // ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED, ERROR_INVALID_PARAMETER.
        Some(1 | 50 | 87) => source::rename_patient(temp, real),
        _ => Err(e),
    }
}

/// Whether `temp` and `real` may be of a copy in place cut short: two files, no link, and `real` with more names, as
/// only such a one is written in place with its new file next to it (`replace`). The others may have gone since: then
/// what it has is the beginning of the new file.
pub(crate) fn in_place_there(temp: &Path, real: &Path) -> bool {
    let file = |p: &Path| p.symlink_metadata().is_ok_and(|m| m.is_file());
    let names = || unlinked(OpenOptions::new().read(true)).open(real).and_then(|f| Ok(links(&f, &f.metadata()?)));
    file(temp) && file(real) && (names().is_ok_and(|n| n > 1) || begins(real, temp).unwrap_or(false))
}

/// Whether all that the file `part` has in it is the beginning of `whole`; no link is followed.
pub(crate) fn begins(part: &Path, whole: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    let open = |p: &Path| unlinked(OpenOptions::new().read(true)).open(p);
    let (mut part, mut whole) = (open(part)?, open(whole)?);
    if part.metadata()?.len() > whole.metadata()?.len() {
        return Ok(false);
    }
    let (mut a, mut b) = (vec![0; 1 << 20], vec![0; 1 << 20]);
    loop {
        let n = part.read(&mut a)?;
        if n == 0 {
            return Ok(true);
        }
        whole.read_exact(&mut b[..n])?;
        if a[..n] != b[..n] {
            return Ok(false);
        }
    }
}

/// The whole new file `temp` copied into `real` in place again by `Store::recover`, a copy cut
/// short, so that every name of `real` sees it; `temp` deleted only after. If this one fails too,
/// `temp` takes the name instead: the new content is under it whole, and the other names keep the
/// part copied (what they had was gone with the first copy).
pub(crate) fn copy_in_place(temp: &Path, real: &Path) -> std::io::Result<()> {
    let copied = (|| {
        let mut from = unlinked(OpenOptions::new().read(true)).open(temp)?;
        let mut to = unlinked(OpenOptions::new().write(true).truncate(true)).open(real)?;
        std::io::copy(&mut from, &mut to)?;
        to.sync_all()
    })();
    match copied {
        Ok(()) => std::fs::remove_file(temp),
        Err(e) => {
            log!("replace {real:?} in place: {e}, the new file takes the name");
            std::fs::rename(temp, real).and_then(|()| source::fat_names::on_disk(temp, real, true)).and(Err(e))
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use super::super::whole;
    use super::super::{write_file, write_whole};
    use crate::source::Store;
    #[cfg(target_os = "linux")]
    use crate::source::FOLDERS_READ;
    use std::path::{Path, PathBuf};

    fn setup(tag: &str) -> (PathBuf, Store, tokio::runtime::Runtime) {
        let dir = std::env::temp_dir().join(format!("eyecansee-replace-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        (dir, op, tokio::runtime::Runtime::new().unwrap())
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    /// Piero, 27/12: a file replaced on a stick pulled out meanwhile, its folder gone: said so, with the
    /// file's name; as before where the folder is still there.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_stick_pulled_out_is_said() {
        let (dir, _, _) = setup("pulled");
        let of = |file: &Path| super::at(file, "write")(std::io::Error::from_raw_os_error(libc::EIO));
        let (pulled, failing) = (of(&dir.join("stick/.a.jpg.eyecansee-new")), of(&dir.join(".a.jpg.eyecansee-new")));
        std::fs::remove_dir_all(&dir).unwrap();
        for (lang, said) in [("en", "\"a.jpg\": the disk was disconnected."), ("it", "\"a.jpg\": il disco è stato scollegato.")] {
            assert_eq!(crate::i18n::I18n::new(lang).error(pulled.0, &pulled.1), said);
        }
        assert!(failing.1.ends_with("(os error 5)"), "{failing:?}");
    }

    /// A file replaced keeps its permissions and extended attributes; the folder is not read;
    /// nothing hidden is left.
    #[cfg(target_os = "linux")]
    #[test]
    fn replaced_keeps_what_is_not_content() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let (dir, op, rt) = setup("keeps");
        let file = dir.join("a.jpg");
        std::fs::write(&file, b"old").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
        let c = |s: &str| std::ffi::CString::new(s).unwrap();
        let (path, attr) = (c(file.to_str().unwrap()), c("user.eyecansee"));
        // SAFETY: C strings and buffers of the length given.
        let xattrs = unsafe { libc::setxattr(path.as_ptr(), attr.as_ptr(), b"kept".as_ptr().cast(), 4, 0) } == 0;
        let ino = std::fs::metadata(&file).unwrap().ino();
        FOLDERS_READ.with(|n| n.set(0));
        rt.block_on(write_file(&op, "a.jpg", 3, whole(b"new".to_vec()), Some(true))).unwrap();
        assert_eq!(FOLDERS_READ.with(|n| n.get()), 0, "no folder read");
        let meta = std::fs::metadata(&file).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        assert_ne!(meta.ino(), ino, "a new file, renamed over the old one");
        assert_eq!(meta.mode() & 0o7777, 0o640);
        if xattrs {
            let mut buf = [0u8; 16];
            // SAFETY: two C strings ending in a zero, and a buffer of the length given.
            let n = unsafe { libc::getxattr(path.as_ptr(), attr.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
            assert_eq!(&buf[..n.max(0) as usize], b"kept");
        } else {
            println!("no user xattrs on {dir:?}: not checked");
        }
        assert_eq!(names(&dir), ["a.jpg"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #377: a file replaced by a paste goes to the trash, and on Linux the new file still takes
    /// its permissions and extended attributes (given before it goes).
    #[cfg(target_os = "linux")]
    #[test]
    fn sent_to_the_trash_keeps_permissions() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let (dir, op, rt) = setup("trash-keeps");
        let file = dir.join("a.jpg");
        std::fs::write(&file, b"old").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
        let c = |s: &str| std::ffi::CString::new(s).unwrap();
        let (path, attr) = (c(file.to_str().unwrap()), c("user.eyecansee"));
        // SAFETY: C strings and buffers of the length given.
        let xattrs = unsafe { libc::setxattr(path.as_ptr(), attr.as_ptr(), b"kept".as_ptr().cast(), 4, 0) } == 0;
        let away = rt.block_on(super::super::write_replacing(&op, "a.jpg", 3, whole(b"new".to_vec()), Some(true), Some(crate::source::Deletion::TrashFolder), None)).unwrap();
        assert!(away.is_some(), "sent to the trash");
        assert_eq!(std::fs::read(dir.join(crate::source::TRASH_DIR).join("a.jpg")).unwrap(), b"old");
        assert_eq!((std::fs::read(&file).unwrap(), std::fs::metadata(&file).unwrap().mode() & 0o7777), (b"new".to_vec(), 0o640));
        if xattrs {
            let mut buf = [0u8; 16];
            // SAFETY: two C strings ending in a zero, and a buffer of the length given.
            let n = unsafe { libc::getxattr(path.as_ptr(), attr.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
            assert_eq!(&buf[..n.max(0) as usize], b"kept");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// RIMSOS: the new file of a copy finds a folder in its place, the one before already in the trash:
    /// the error says it is there, and nothing hidden is left.
    #[test]
    fn a_file_replaced_that_stays_in_the_trash_is_told() {
        let (dir, op, rt) = setup("not-back");
        let place = op.local_file("a.jpg").unwrap();
        std::fs::write(&place, b"old").unwrap();
        let taken = place.clone();
        crate::source::arrived::LATE.lock().unwrap().push((place.join("away"), Box::new(move || std::fs::create_dir(taken).unwrap())));
        let r = rt.block_on(super::super::write_replacing(&op, "a.jpg", 3, super::super::whole(b"new".to_vec()), Some(true), Some(crate::source::Deletion::TrashFolder), None));
        let (left, held) = (names(&dir), std::fs::read(dir.join(crate::source::TRASH_DIR).join("a.jpg")));
        std::fs::remove_dir_all(&dir).unwrap();
        let e = r.unwrap_err();
        assert!(e.0 == crate::fault::REPLACED_NOT_BACK && e.1.starts_with("a.jpg\u{1}"), "{e:?}");
        assert_eq!((left, held.unwrap()), (vec![crate::source::TRASH_DIR.to_string(), "a.jpg".to_string()], b"old".to_vec()));
    }

    /// Audit 30/12 F30b.2: a file, instead, that takes that name in that moment is what was asked to be replaced: the new one
    /// goes over it, the one before is in the trash, and nothing hidden is left.
    #[test]
    fn a_file_in_the_place_of_the_one_replaced_is_replaced_too() {
        let (dir, op, rt) = setup("place-taken");
        let place = op.local_file("a.jpg").unwrap();
        std::fs::write(&place, b"old").unwrap();
        let taken = place.clone();
        crate::source::arrived::LATE.lock().unwrap().push((place.join("away"), Box::new(move || std::fs::write(taken, b"theirs").unwrap())));
        let r = rt.block_on(super::super::write_replacing(&op, "a.jpg", 3, super::super::whole(b"new".to_vec()), Some(true), Some(crate::source::Deletion::TrashFolder), None));
        let (left, held, now) = (names(&dir), std::fs::read(dir.join(crate::source::TRASH_DIR).join("a.jpg")), std::fs::read(&place));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(r.is_ok_and(|away| away.is_some()));
        assert_eq!((left, held.unwrap(), now.unwrap()), (vec![crate::source::TRASH_DIR.to_string(), "a.jpg".to_string()], b"old".to_vec(), b"new".to_vec()));
    }

    /// #377 (Piero, 30/11): a file replaced by a paste goes to the trash (here the `.EyeCanSee-trash`
    /// of its folder), and the new one takes what is not content of it, as `ReplaceFileW` gave:
    /// the other streams (`Zone.Identifier`), the creation time, the attributes, the ACL.
    #[cfg(windows)]
    #[test]
    fn sent_to_the_trash_leaves_what_is_not_content() {
        use std::os::windows::fs::{FileTimesExt, MetadataExt};
        let (dir, op, rt) = setup("like");
        let file = dir.join("a.jpg");
        std::fs::write(&file, b"old").unwrap();
        let zone = b"[ZoneTransfer]\r\nZoneId=3\r\n";
        std::fs::write(dir.join("a.jpg:Zone.Identifier"), zone).unwrap();
        let created = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        std::fs::OpenOptions::new().write(true).open(&file).unwrap().set_times(std::fs::FileTimes::new().set_created(created)).unwrap();
        // An ACL of its own, not the folder's: nothing inherited, Everyone may read, the user all.
        let user = std::env::var("USERNAME").unwrap();
        let acl = std::process::Command::new("icacls").arg(&file).args(["/inheritance:r", "/grant:r", "*S-1-1-0:(R)", &format!("{user}:(F)")]).output().unwrap();
        assert!(acl.status.success(), "icacls: {}", String::from_utf8_lossy(&acl.stdout));
        assert!(std::process::Command::new("attrib").args(["+h", "-a"]).arg(&file).status().unwrap().success());
        let own = super::super::like::security(&file).unwrap();
        std::fs::write(dir.join("fresh.jpg"), b"x").unwrap();
        assert_ne!(super::super::like::security(&dir.join("fresh.jpg")), Some(own.clone()), "the folder's ACL would pass for kept");
        let away = rt.block_on(super::super::write_replacing(&op, "a.jpg", 3, super::super::whole(b"new".to_vec()), Some(true), Some(crate::source::Deletion::TrashFolder), None)).unwrap();
        assert!(away.is_some(), "sent to the trash");
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        assert_eq!(std::fs::read(dir.join(crate::source::TRASH_DIR).join("a.jpg")).unwrap(), b"old");
        assert_eq!(std::fs::read(dir.join("a.jpg:Zone.Identifier")).unwrap(), zone);
        let meta = std::fs::metadata(&file).unwrap();
        assert_eq!(meta.created().unwrap(), created);
        assert_ne!(meta.file_attributes() & 2, 0, "hidden");
        assert_ne!(meta.file_attributes() & 0x20, 0, "to be archived, as any file just written");
        assert_eq!(super::super::like::security(&file), Some(own), "the ACL");
        let _ = std::process::Command::new("attrib").arg("-h").arg(&file).status();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 30/12 E.32: the new version of a file only its owner can read, in a folder others can read, has that
    /// file's permissions while it is written under its hidden name, not only at the end; also where a hidden file
    /// was left there with the folder's.
    #[cfg(windows)]
    #[test]
    fn the_new_version_is_never_open_to_others() {
        let (dir, op, rt) = setup("private");
        let file = dir.join("a.jpg");
        std::fs::write(&file, b"old").unwrap();
        let hidden = file.with_file_name(crate::source::save_names("a.jpg").0);
        std::fs::write(&hidden, b"left there").unwrap();
        let user = std::env::var("USERNAME").unwrap();
        let acl = std::process::Command::new("icacls").arg(&file).args(["/inheritance:r", "/grant:r", &format!("{user}:(F)")]).output().unwrap();
        assert!(acl.status.success(), "icacls: {}", String::from_utf8_lossy(&acl.stdout));
        // Of the control word (bits 16 to 31 of the descriptor), only whether the folder's permissions are kept out.
        let dacl = |p: &Path| {
            let mut sd = super::super::like::security(p).unwrap();
            sd[0] &= !0xffff_0000 | 0x1000_0000;
            sd
        };
        let own = dacl(&file);
        assert_ne!(dacl(&hidden), own, "the folder's permissions would pass for the file's");
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        let saving = rt.spawn(async move { write_file(&op, "a.jpg", 6, rx, Some(true)).await });
        rt.block_on(tx.send(Ok(bytes::Bytes::from_static(b"new")))).unwrap();
        crate::test_wait::Wait::new().until("the first piece written", || std::fs::read(&hidden).is_ok_and(|b| b == b"new"));
        let meanwhile = dacl(&hidden);
        rt.block_on(tx.send(Ok(bytes::Bytes::from_static(b"est")))).unwrap();
        drop(tx);
        rt.block_on(saving).unwrap().unwrap();
        assert_eq!(meanwhile, own, "while it was written");
        assert_eq!((std::fs::read(&file).unwrap(), dacl(&file)), (b"newest".to_vec(), own));
        assert_eq!(names(&dir), ["a.jpg"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// N59.1: a file that Windows encrypts (EFS), replaced by a paste that sends it to the trash: the new one is encrypted too.
    #[cfg(windows)]
    #[test]
    #[ignore = "Windows Pro, a disk with EFS: makes a certificate of the user if there is none"]
    fn an_encrypted_file_replaced_stays_encrypted() {
        use std::os::windows::fs::MetadataExt;
        let (dir, op, rt) = setup("efs");
        let file = dir.join("a.jpg");
        std::fs::write(&file, b"old").unwrap();
        assert!(std::process::Command::new("cipher").arg("/e").arg("/a").arg(&file).status().unwrap().success());
        let encrypted = |p: &std::path::Path| std::fs::metadata(p).unwrap().file_attributes() & 0x4000 != 0;
        assert!(encrypted(&file), "no EFS on this disk");
        // R05.2: from its making, before anything is in it: encrypted at the end only, its bytes had been on the disk in clear.
        let new = dir.join("new.jpg");
        drop(super::new_hidden(&new, Some(&file)).unwrap());
        assert!(encrypted(&new), "made in clear");
        std::fs::remove_file(&new).unwrap();
        rt.block_on(super::super::write_replacing(&op, "a.jpg", 3, super::super::whole(b"new".to_vec()), Some(true), Some(crate::source::Deletion::TrashFolder), None)).unwrap();
        assert_eq!((std::fs::read(&file).unwrap(), encrypted(&file)), (b"new".to_vec(), true));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// EFSDIR: a file that Windows encrypts, in a folder whose `Desktop.ini` then refuses the encryption: pasted over, the new
    /// one is there in clear, and written down to be told.
    #[cfg(windows)]
    #[test]
    #[ignore = "Windows Pro, a disk with EFS: makes a certificate of the user if there is none"]
    fn an_encrypted_file_left_in_clear_is_written_down() {
        let (dir, op, rt) = setup("efs-refused");
        let file = dir.join("a.jpg");
        std::fs::write(&file, b"old").unwrap();
        assert!(std::process::Command::new("cipher").arg("/e").arg("/a").arg(&file).status().unwrap().success());
        std::fs::write(dir.join("Desktop.ini"), "[Encryption]\r\nDisable=1\r\n").unwrap();
        rt.block_on(super::super::write_replacing(&op, "a.jpg", 3, super::super::whole(b"new".to_vec()), Some(true), Some(crate::source::Deletion::TrashFolder), None)).unwrap();
        let told = crate::replace::in_clear::take();
        let now = std::fs::read(&file).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(now, b"new");
        assert!(told.len() == 1 && told[0].ends_with("a.jpg"), "{told:?}");
    }

    /// A link stays a link and the file it leads to gets the new content; a file with two names
    /// is written in place, both names see it; a link that leads nowhere is written through.
    #[cfg(unix)]
    #[test]
    fn links_kept() {
        use std::os::unix::fs::MetadataExt;
        let (dir, op, rt) = setup("links");
        std::fs::create_dir_all(dir.join("real")).unwrap();
        std::fs::write(dir.join("real/a.jpg"), b"old").unwrap();
        std::os::unix::fs::symlink(dir.join("real/a.jpg"), dir.join("link.jpg")).unwrap();
        rt.block_on(write_whole(&op, "link.jpg", b"new".to_vec())).unwrap();
        assert!(dir.join("link.jpg").symlink_metadata().unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(dir.join("real/a.jpg")).unwrap(), b"new");
        assert_eq!(names(&dir.join("real")), ["a.jpg"]);

        std::fs::hard_link(dir.join("real/a.jpg"), dir.join("real/b.jpg")).unwrap();
        let ino = std::fs::metadata(dir.join("real/a.jpg")).unwrap().ino();
        rt.block_on(write_whole(&op, "real/a.jpg", b"newer".to_vec())).unwrap();
        assert_eq!(std::fs::read(dir.join("real/b.jpg")).unwrap(), b"newer");
        assert_eq!(std::fs::metadata(dir.join("real/a.jpg")).unwrap().ino(), ino);
        assert_eq!(names(&dir.join("real")), ["a.jpg", "b.jpg"]);

        std::os::unix::fs::symlink(dir.join("real/gone.jpg"), dir.join("dangling.jpg")).unwrap();
        rt.block_on(write_file(&op, "dangling.jpg", 1, whole(b"x".to_vec()), Some(true))).unwrap();
        assert_eq!(std::fs::read(dir.join("real/gone.jpg")).unwrap(), b"x");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file that cannot be written fails as before 0.76.0, before anything is written: it stays
    /// as it was, nothing hidden is left, and the error says it plainly with its name.
    #[cfg(unix)]
    #[test]
    fn read_only_stays() {
        use std::os::unix::fs::PermissionsExt;
        crate::test_skip::as_a_user();
        let (dir, op, rt) = setup("read-only");
        let file = dir.join("a.jpg");
        std::fs::write(&file, b"old").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
        let e = rt.block_on(write_whole(&op, "a.jpg", b"new".to_vec())).unwrap_err();
        assert_eq!(crate::fault::recognise(&e.1), Some((crate::fault::Kind::Denied, Some("a.jpg".into()))), "{e:?}");
        assert_eq!(std::fs::read(&file).unwrap(), b"old");
        assert_eq!(names(&dir), ["a.jpg"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A folder where no file can be made (mode 555): a file that can be written is replaced in
    /// place, as up to 0.75.0; a read-only file there is refused and stays as it was.
    #[cfg(unix)]
    #[test]
    fn closed_folder_written_in_place() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        crate::test_skip::as_a_user();
        let (dir, op, rt) = setup("closed");
        let closed = dir.join("closed");
        std::fs::create_dir_all(&closed).unwrap();
        std::fs::write(closed.join("a.jpg"), b"old").unwrap();
        std::fs::write(closed.join("b.jpg"), b"old").unwrap();
        std::fs::set_permissions(closed.join("b.jpg"), std::fs::Permissions::from_mode(0o444)).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().mode() & 0o7777;
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o555)).unwrap();
        let ino = std::fs::metadata(closed.join("a.jpg")).unwrap().ino();
        rt.block_on(write_whole(&op, "closed/a.jpg", b"new".to_vec())).unwrap();
        assert_eq!(std::fs::read(closed.join("a.jpg")).unwrap(), b"new");
        assert_eq!(std::fs::metadata(closed.join("a.jpg")).unwrap().ino(), ino, "written in place");
        // A paste cancelled there: the old one stays. Not once the new one is whole: it arrives.
        let paste = |cancel: &std::sync::Arc<std::sync::atomic::AtomicBool>| {
            let over = crate::replace::write_replacing(&op, "closed/a.jpg", 5, crate::replace::whole(b"newer".to_vec()), Some(true), None, None);
            rt.block_on(crate::paste_stop::heeded(cancel, over)).map(drop)
        };
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        assert_eq!(paste(&cancel), Err(crate::paste_stop::CANCELLED));
        assert_eq!(std::fs::read(closed.join("a.jpg")).unwrap(), b"new");
        let cancel = std::sync::Arc::default();
        // The look before its only piece, then the one after it.
        crate::paste_stop::tests::press_at(&cancel, 1);
        let r = paste(&cancel);
        assert!(crate::paste_stop::tests::pressed(&cancel), "Cancel not pressed");
        assert_eq!((r, std::fs::read(closed.join("a.jpg")).unwrap()), (Ok(()), b"newer".to_vec()));
        let e = rt.block_on(write_whole(&op, "closed/b.jpg", b"new".to_vec())).unwrap_err();
        assert_eq!(crate::fault::recognise(&e.1), Some((crate::fault::Kind::Denied, Some("b.jpg".into()))), "{e:?}");
        assert_eq!(std::fs::read(closed.join("b.jpg")).unwrap(), b"old");
        assert_eq!((names(&closed), mode(&closed)), (vec!["a.jpg".to_string(), "b.jpg".to_string()], 0o555));
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A name so long that ".name.eyecansee-new" would not fit (disks take 255 bytes): replaced
    /// through a cut hidden name, nothing left.
    #[test]
    fn long_name_replaced() {
        let (dir, op, rt) = setup("long");
        let long = format!("{}.jpg", "é".repeat(124));
        assert_eq!(long.len(), 252);
        std::fs::write(dir.join(&long), b"old").unwrap();
        rt.block_on(write_whole(&op, &long, b"new".to_vec())).unwrap();
        assert_eq!(std::fs::read(dir.join(&long)).unwrap(), b"new");
        assert_eq!(names(&dir), [long]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// WINRIN: another program has the old file open, lending all but its deletion, until Windows
    /// first refuses the new one its name: the new one takes it then, nothing hidden is left.
    #[cfg(windows)]
    #[test]
    fn winrin_a_file_replaced_once_it_is_let_go() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("eyecansee-replace-winrin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.jpg"), b"old, made up").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let (file, refused) = (op.local_file("a.jpg").unwrap(), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        // FILE_SHARE_READ and FILE_SHARE_WRITE, not FILE_SHARE_DELETE.
        let open = std::fs::OpenOptions::new().read(true).share_mode(3).open(&file).unwrap();
        let (new, was) = (file.with_file_name(crate::source::save_names("a.jpg").0), refused.clone());
        crate::source::arrived::LATE.lock().unwrap().push((new.join("refused"), Box::new(move || {
            drop(open);
            was.store(true, std::sync::atomic::Ordering::Relaxed);
        })));
        let r = tokio::runtime::Runtime::new().unwrap().block_on(write_whole(&op, "a.jpg", b"new, made up".to_vec()));
        assert!(refused.load(std::sync::atomic::Ordering::Relaxed), "Windows did not refuse with 5 or 32: {r:?}");
        r.unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new, made up");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "something hidden left");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
