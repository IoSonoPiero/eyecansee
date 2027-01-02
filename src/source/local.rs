//! Local disks (and gvfs mounts) of a `Store::Dal`: their paths, the reads under gvfs two at a
//! time, the names that are not valid UTF-8, and the folders listed with `std::fs`.

use std::path::{Path, PathBuf};

use opendal::Operator;

use super::{BAD_NAME, Error, Listing, NOT_FOUND, in_gvfs, name};

/// Reads under gvfs (phones, cameras, shares mounted by the desktop), two at a time like the
/// workers of `Store::Mtp`. With too many requests at once gvfs stalls: 12 file opens while a
/// 796-entry folder was being listed gave 12 files out of 30 in 31 s and the listing never ended;
/// with 8 or fewer everything took 3-6 s (script, 2026-10-20; gvfsd-fuse has 10 worker threads
/// [Inference: the limit comes from there]). More parallel reads are not faster: gvfsd-mtp serves
/// one request at a time and in a large folder every file costs ~1.5 s (FUSE_LOOKUP + FUSE_OPEN,
/// kernel trace). Listings stay out, otherwise the tree waits for the thumbnails (Pictures after 14 s).
static GVFS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

pub(super) async fn gvfs_permit(op: &Operator, path: &str) -> Option<tokio::sync::SemaphorePermit<'static>> {
    if fs_gvfs(op, path) { GVFS.acquire().await.ok() } else { None }
}

/// A path of the local file system under a gvfs mount.
pub(super) fn fs_gvfs(op: &Operator, path: &str) -> bool {
    op.info().scheme() == "fs" && in_gvfs(&op.info().root(), path)
}

/// Absolute path of a local file, pushed one element at a time: Windows' "\\?\" root does not accept "/".
pub(crate) fn local_path(op: &Operator, path: &str) -> PathBuf {
    std::iter::once(op.info().root()).chain(path.split('/').filter(|s| !s.is_empty()).map(String::from)).collect()
}

/// What tells a folder `Store::walk` has walked from another: where it really is, links followed;
/// its own path when that cannot be found (as an empty path, a second such folder was skipped,
/// audit 27/11 F.4).
pub(super) fn walked_key(dir: &Path) -> PathBuf {
    dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf())
}

/// A local name that is not valid UTF-8 on Linux (on Windows, UTF-16 with an unpaired
/// surrogate) is listed with U+FFFD in place of what cannot be read, so its path leads
/// nowhere (issue #88): the app keeps paths as text, and carrying the raw bytes everywhere is not
/// worth it for such rare names. A path of this kind that is not found is such a name, not a file
/// gone.
pub(super) fn bad_name(op: &Operator, path: &str) -> bool {
    op.info().scheme() == "fs" && path.contains(char::REPLACEMENT_CHARACTER)
}

/// One item of a local folder: path (folders end in "/"), name, folder or not, size, date, hidden
/// (Windows' attribute, `hidden`), a link that leads out of the folder copied (`items_within`).
type LocalItem = (String, String, bool, u64, String, bool, bool);

/// The data of an entry of a local folder (size, date, folder or not), asked once: `own` is what
/// came with the listing (on Windows no call to the disk, or to the share over the network; on
/// Linux one `lstat`), `follow` reads what a link points to, for links only.
fn entry_data(own: std::fs::Metadata, follow: impl FnOnce() -> std::io::Result<std::fs::Metadata>) -> std::io::Result<std::fs::Metadata> {
    if own.file_type().is_symlink() { follow() } else { Ok(own) }
}

/// Whether an entry of a local folder whose data cannot be read (`e`) fails the whole listing:
/// on a share of the network (`network`, asked only then), unless it is gone meanwhile or not
/// allowed (a share of a Windows disk has "System Volume Information"). A share that dropped
/// halfway through the reading left those entries out, and the files vanished from the grid,
/// read as there (check of 9/12 D3); failed, the listing keeps the grid (`App::network_listed`).
/// Elsewhere such an entry is left out, as before.
fn fails_listing(e: &std::io::Error, network: impl FnOnce() -> bool) -> bool {
    !matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied) && network()
}

/// Whether a link of a local folder is shown as a folder without being followed: it leads to a
/// share of the network (`there`, read from the mount table and the links of this computer, never
/// the share) and the folder listed is not on one (`here`). Following it asked the share, and one
/// that did not answer held the listing of the folder until gvfs gave up, ~40 s (P92, Piero 10/12).
/// Not on Windows, where links to shares are rare and `on_network` asks the system.
fn link_to_share(is_link: bool, here: impl FnOnce() -> bool, there: impl FnOnce() -> bool) -> bool {
    cfg!(not(windows)) && is_link && !here() && there()
}

/// Everything in a local folder, hidden items too, read without OpenDAL's lister: OpenDAL 0.59.5
/// gives a link to a folder the mode of a folder but a path without "/", and debug builds panic on
/// it (issue #82, apache/opendal#8456). A link counts as what it points to; one that leads nowhere
/// (or to itself) is left out, as OpenDAL did. A folder that is missing or not a folder is empty,
/// unless its own name cannot be read (`bad_name`).
pub(super) async fn local_items(op: &Operator, dir: &str) -> Result<Vec<LocalItem>, Error> {
    Ok(local_entries(op, dir, None).await?.unwrap_or_default())
}

/// `local_items` of a folder of the one copied, `top` (`walked_key`), each with whether it is a link to
/// something out of it (audit 30/12 L30.4), or to a share of the network, which is not asked.
pub(super) async fn items_within(op: &Operator, dir: &str, top: &Path) -> Result<Vec<LocalItem>, Error> {
    Ok(local_entries(op, dir, Some(top.to_path_buf())).await?.unwrap_or_default())
}

/// `local_items`, or `items_within` `top`; `None` for a folder that is missing or not a folder.
async fn local_entries(op: &Operator, dir: &str, top: Option<PathBuf>) -> Result<Option<Vec<LocalItem>>, Error> {
    let (full, dir, bad) = (local_path(op, dir), dir.to_string(), bad_name(op, dir));
    let io = |e: std::io::Error| (if e.kind() == std::io::ErrorKind::NotFound { NOT_FOUND } else { "error-detail" }, e.to_string());
    let request = crate::place_watch::receiving();
    tokio::task::spawn_blocking(move || {
        let entries = match std::fs::read_dir(&full) {
            Err(e) if bad && e.kind() == std::io::ErrorKind::NotFound => return Err((BAD_NAME, name(&dir).to_string())),
            // Windows says a share out of reach "not found" (ERROR_BAD_NETPATH, 53): no folder
            // missing, an error that says it (P96W, 10/12 evening: the grid of a NAS switched off
            // stayed, its folder read as missing every 5 s).
            Err(e) if missing(&e, cfg!(windows)) => return Ok(None),
            r => r.map_err(io)?,
        };
        let (mut items, mut network) = (Vec::new(), None);
        for e in entries {
            let e = e.map_err(io)?;
            // An answer of the place, each of them (Piero, 10/12).
            request.arrived(1);
            let own = match e.metadata() {
                Ok(own) => own,
                Err(e) if fails_listing(&e, || *network.get_or_insert_with(|| crate::devices::on_network(&full))) => return Err(io(e)),
                Err(_) => continue,
            };
            let hidden = hidden(&own);
            let here = || *network.get_or_insert_with(|| crate::devices::on_network(&full));
            let link = own.file_type().is_symlink();
            let share = link_to_share(link, here, || crate::devices::on_network(&e.path()));
            let out = top.as_ref().is_some_and(|top| link && (share || !e.path().canonicalize().is_ok_and(|to| to.starts_with(top))));
            let (is_dir, size, modified) = if share {
                // ponytail: a link to a single file on a share shows as a folder too; opening it says so.
                (true, 0, own.modified())
            } else {
                let Ok(m) = entry_data(own, || std::fs::metadata(e.path())) else { continue };
                (m.is_dir(), if m.is_file() { m.len() } else { 0 }, m.modified())
            };
            let name = e.file_name().to_string_lossy().into_owned();
            let path = format!("{dir}{name}{}", if is_dir { "/" } else { "" });
            let modified = modified.ok().and_then(listed_date);
            items.push((path, name, is_dir, size, modified.unwrap_or_default(), hidden, out));
        }
        Ok(Some(items))
    })
    .await
    .map_err(|e| ("error-detail", e.to_string()))?
}

/// The date of a file of this computer as its folder's listing has it (`File::modified`).
pub(crate) fn listed_date(modified: std::time::SystemTime) -> Option<String> {
    jiff::Timestamp::try_from(modified).ok().map(|t| t.to_string())
}

/// A path of this computer that is there and is neither a file nor a folder, a link followed: a
/// device such as `/dev/zero`, which never ends, a FIFO, which waits for a writer, a socket. Not
/// read as a file: a folder from elsewhere can hold one named as a picture (audit 16/12, D1).
pub(super) fn not_a_file(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| !m.is_file() && !m.is_dir())
}

/// A folder `read_dir` did not find (`e`) missing, or not a folder; not when the error says the
/// share out of reach (`fault::unreached`, by the codes of `windows` or not).
fn missing(e: &std::io::Error, windows: bool) -> bool {
    matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) && !crate::fault::unreached(windows, &e.to_string())
}

/// Whether the folder `dir` is there; `None` when the disk does not say (not allowed, an error).
fn there(op: &Operator, dir: &str) -> Option<bool> {
    match std::fs::metadata(local_path(op, dir)) {
        Ok(m) => Some(m.is_dir()),
        Err(e) => missing(&e, cfg!(windows)).then_some(false),
    }
}

/// The first folder above `dir`, which is missing, still there. `None`: not even the root (a disk
/// of Windows unplugged), the disk does not say, or `dir` is on a share of the network or under a
/// gvfs mount, which are not asked (`place_watch` has their rule).
fn above(op: &Operator, dir: &str) -> Option<String> {
    if op.info().scheme() != "fs" || fs_gvfs(op, dir) || crate::devices::on_network(&local_path(op, dir)) {
        return None;
    }
    let mut dir = dir.to_string();
    while !dir.is_empty() {
        dir = super::parent(&dir);
        if there(op, &dir)? {
            return Some(dir);
        }
    }
    None
}

/// Whether the folder `dir` of a disk of this computer is gone, asked of the disk now, away from
/// the window (`App::look_for`).
pub(crate) async fn gone(store: &super::Store, dir: &str) -> bool {
    let super::Store::Dal(op) = store else { return false };
    let (op, dir) = (op.clone(), dir.to_string());
    tokio::task::spawn_blocking(move || there(&op, &dir) == Some(false)).await.unwrap_or(false)
}

/// Subfolders (without hidden ones) and images of `dir`, sorted by name.
pub(super) async fn list(op: &Operator, dir: &str) -> Result<Listing, Error> {
    if op.info().scheme() == "fs" {
        super::share_server::note(&local_path(op, dir));
    }
    let Some(items) = local_entries(op, dir, None).await? else {
        let (op, dir) = (op.clone(), dir.to_string());
        let above = tokio::task::spawn_blocking(move || above(&op, &dir)).await.ok().flatten();
        return Ok(Listing { missing: true, above, ..Default::default() });
    };
    let full = local_path(op, dir);
    let made = tokio::task::spawn_blocking(move || std::fs::metadata(full).and_then(|m| m.created()).ok()).await.ok().flatten();
    let mut listing = Listing { made, ..Default::default() };
    for (path, name, is_dir, size, modified, hidden, _) in items {
        // A trash that is a link is none: what is there is not of this folder (audit of 30/12, S30b.4).
        let linked = is_dir && name == super::TRASH_DIR && local_path(op, &path).is_symlink();
        let shown = !hidden && !linked && !crate::batch::writing(&local_path(op, &path));
        listing.add(path, &name, is_dir, size, modified, shown);
    }
    listing.sort();
    Ok(listing)
}

/// How long, in ms, a rename Windows refuses is waited for before each new try: 1.3 s in all.
#[cfg(any(windows, test))]
const WAITS: &[u64] = &[10, 20, 40, 80, 160, 320, 640];

/// The folders where a rename was refused to the last try (`patient`).
#[cfg(any(windows, test))]
type Shut = std::sync::Mutex<std::collections::HashSet<PathBuf>>;

#[cfg(windows)]
static SHUT: std::sync::LazyLock<Shut> = std::sync::LazyLock::new(Default::default);

/// `rename`, of `from` to `to`, tried again on Windows, which refuses it for as long as another
/// program (an antivirus, the search index) has the item open, or a file in it: "access denied" (5)
/// or "in use" (32), seen on a folder just written. Any other error comes back at once. `wait`: the
/// pause before a new try. A folder that refuses for good does not cost a wait for each of its files:
/// once given up, the renames from or to it (`shut`) are tried once each, until one is done; not those
/// that give an item its name back after a failure (`always`), which would stay hidden. A `to` that was
/// free and has an item after a wait is taken: another program put it there meanwhile.
// ponytail: where files that go alternate with files that cannot, each of the latter waits again.
#[cfg(any(windows, test))]
fn patient((from, to): (&Path, &Path), (shut, always): (&Shut, bool), rename: impl Fn() -> std::io::Result<()>, wait: impl Fn(std::time::Duration)) -> std::io::Result<()> {
    let folders = || [from, to].into_iter().filter_map(Path::parent);
    let shut = || shut.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mut tries, mut free) = (1, false);
    loop {
        let Err(e) = rename() else {
            folders().for_each(|dir| _ = shut().remove(dir));
            if tries > 1 {
                log!("rename {from:?} to {to:?}: done at try {tries}");
            }
            return Ok(());
        };
        if !matches!(e.raw_os_error(), Some(5 | 32)) {
            return Err(e);
        }
        #[cfg(test)]
        super::arrived::late(&from.join("refused"));
        // Asked at the first try only: another job that gives up does not cut the wait of this one.
        if tries == 1 {
            if !always && folders().any(|dir| shut().contains(dir)) {
                return Err(e);
            }
            free = to.symlink_metadata().is_err();
        }
        let Some(ms) = WAITS.get(tries - 1) else {
            log!("rename {from:?} to {to:?}: given up at try {tries}: {e}");
            shut().extend(folders().map(Path::to_path_buf));
            return Err(e);
        };
        wait(std::time::Duration::from_millis(*ms));
        if free && to.symlink_metadata().is_ok() {
            // ERROR_ALREADY_EXISTS; EEXIST in the tests of Linux.
            return Err(std::io::Error::from_raw_os_error(if cfg!(windows) { 183 } else { 17 }));
        }
        tries += 1;
    }
}

/// `patient` for a `rename` of its own, really waiting.
#[cfg(windows)]
pub(crate) fn patiently(names: (&Path, &Path), always: bool, rename: impl Fn() -> std::io::Result<()>) -> std::io::Result<()> {
    patient(names, (&SHUT, always), rename, std::thread::sleep)
}

/// `std::fs::rename`, on Windows tried again when refused for a moment (`patient`). Never in the
/// thread of the window, which would stop meanwhile.
pub(crate) fn rename_patient(from: &Path, to: &Path) -> std::io::Result<()> {
    rename_waiting(from, to, false)
}

/// `rename_patient` of an item to the name it had, after a failure: waited for in any folder.
pub(crate) fn rename_back(from: &Path, to: &Path) -> std::io::Result<()> {
    rename_waiting(from, to, true)
}

fn rename_waiting(from: &Path, to: &Path, always: bool) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        patiently((from, to), always, || std::fs::rename(from, to))
    }
    #[cfg(not(windows))]
    {
        let _ = always;
        #[cfg(all(test, target_os = "linux"))]
        super::refused::pretend::ask_rename(to)?;
        std::fs::rename(from, to)?;
        super::fat_names::on_disk(from, to, true)
    }
}

/// Renames a local file or folder, over a file already there if any. On Windows that file's
/// creation date goes to the one taking its place (#90): the rename keeps the moved file's own,
/// while up to 0.75.0 the old file was deleted first and NTFS gave its date back (tunneling).
pub(super) fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let created = std::fs::symlink_metadata(to).ok().filter(|m| m.is_file()).and_then(|m| m.created().ok());
    rename_patient(from, to)?;
    #[cfg(windows)]
    if let Some(t) = created {
        // The file is already moved: without its old date it is still whole, so a failure stays silent.
        let _ = set_created(to, t);
    }
    Ok(())
}

/// Renames a local file or folder to a name of the same folder, never over another item. On a
/// disk that does not tell case apart (Windows, FAT, exFAT) a new name that differs only in case
/// finds the item itself: renamed anyway, through a free name, since Linux's FAT, asked directly,
/// does nothing and says it did (seen on a vfat image, 22/11). `back`: as `rename_back`.
pub(super) fn rename_new(from: &Path, to: &Path, back: bool) -> Result<(), Error> {
    let exists = || ("error-exists", to.display().to_string());
    let not_named = |e: std::io::Error| match e.kind() {
        _ if !in_gvfs("", &to.to_string_lossy()) && super::refused::refuses(to) => super::refused::error(&to.file_name().unwrap_or_default().to_string_lossy()),
        // Taken while it was waited for.
        std::io::ErrorKind::AlreadyExists => exists(),
        _ => ("error-detail", e.to_string()),
    };
    // Asked before: NTFS of Linux renames to "c:d.jpg" as "c", over a file "c", and says it did (2/1/2027).
    let own = to.file_name().unwrap_or_default().to_string_lossy();
    if !super::windows_name(&own) && !in_gvfs("", &to.to_string_lossy()) && super::refused::not_made(to) {
        return Err(super::refused::error(&own));
    }
    if to.symlink_metadata().is_err() {
        return rename_waiting(from, to, back).map_err(not_named);
    }
    if !only_case(from, to) {
        return Err(not_named(std::io::ErrorKind::AlreadyExists.into()));
    }
    rename_by_step(from, to, back).map_err(not_named)
}

/// `rename_new` of the capitals alone, through a hidden name: `from` has its own back at an error.
pub(super) fn rename_by_step(from: &Path, to: &Path, back: bool) -> std::io::Result<()> {
    let step = (0..).map(|i| from.with_file_name(format!(".eyecansee-rename-{}-{i}", std::process::id()))).find(|p| p.symlink_metadata().is_err()).unwrap_or_default();
    // The hidden name is not written to the disk (`fat_names`): a stick pulled out there had the item under that one alone.
    #[cfg(windows)]
    rename_waiting(from, &step, back)?;
    #[cfg(not(windows))]
    std::fs::rename(from, &step)?;
    rename_waiting(&step, to, back).inspect_err(|_| {
        // It can fail once done, not written to the disk: back by way of the hidden name too.
        if step.symlink_metadata().is_err() {
            let _ = rename_back(to, &step);
        }
        let _ = rename_back(&step, from);
    })
}

/// `from` renamed to `to` in the same folder, never over an item there (a plain rename replaces a
/// file, and on Linux an empty folder): `AlreadyExists` then. On a FAT disk the item is written under
/// its new name (`fat_names`); its folder is by the caller (`folder_on_disk`).
#[cfg(target_os = "linux")]
pub(crate) fn rename_free(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    super::refused::pretend::ask_rename(to)?;
    match rename_flagged(from, to, libc::RENAME_NOREPLACE) {
        Err(e) if flag_refused(&e) => rename_unflagged(from, to)?,
        done => done?,
    }
    super::fat_names::on_disk(from, to, false)
}

/// `renameat2` with `flags`, and nothing more.
#[cfg(target_os = "linux")]
pub(crate) fn rename_flagged(from: &Path, to: &Path, flags: libc::c_uint) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput));
    let (a, b) = (c(from)?, c(to)?);
    // SAFETY: two paths ending in a zero, alive for the call.
    match unsafe { libc::renameat2(libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), flags) } {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// Whether `rename_flagged` failed as its disk, or the kernel, does not take the flag (NFS, disks through
/// FUSE [Unverified]; an exchange on exFAT, and on FAT before Linux 6.0).
#[cfg(target_os = "linux")]
pub(crate) fn flag_refused(e: &std::io::Error) -> bool {
    matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP))
}

/// `rename_free`: `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING` refuses a name taken; with
/// `MOVEFILE_WRITE_THROUGH` it is asked to return once the disk has the new name (`folder_on_disk`
/// does nothing there). Tried again when refused for a moment (`patient`): not in the thread of the window.
#[cfg(windows)]
pub(crate) fn rename_free(from: &Path, to: &Path) -> std::io::Result<()> {
    rename_free_waiting(from, to, false)
}

/// `rename_free` of an item to the name it had, waited for as `rename_back`.
pub(crate) fn rename_back_free(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    return rename_free_waiting(from, to, true);
    #[cfg(not(windows))]
    rename_free(from, to)
}

#[cfg(windows)]
fn rename_free_waiting(from: &Path, to: &Path, always: bool) -> std::io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    let (a, b) = (wide(from)?, wide(to)?);
    // SAFETY: two paths ending in a zero, alive for the call.
    let rename = || match unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), MOVEFILE_WRITE_THROUGH) } != 0 {
        true => Ok(()),
        false => Err(std::io::Error::last_os_error()),
    };
    patiently((from, to), always, rename)
}

/// `path` for a call of Windows, ending in a zero. A long one, which Windows does not find as it is
/// (260 characters with the zero, 248 for a folder), is written with "\\?\" before it, as `std::fs` does.
#[cfg(windows)]
fn wide(path: &Path) -> std::io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Component, Prefix};
    let plain = |p: &Path| p.as_os_str().encode_wide().collect::<Vec<u16>>();
    let whole = std::path::absolute(path)?;
    let (start, cut) = match whole.components().next() {
        Some(Component::Prefix(p)) if plain(&whole).len() >= 247 => match p.kind() {
            Prefix::Disk(_) => (r"\\?\", 0),
            // "\\server\share" is "\\?\UNC\server\share".
            Prefix::UNC(..) => (r"\\?\UNC\", 2),
            _ => ("", 0),
        },
        _ => return Ok(plain(path).into_iter().chain([0]).collect()),
    };
    Ok(start.encode_utf16().chain(plain(&whole).into_iter().skip(cut)).chain([0]).collect())
}

#[cfg(not(any(target_os = "linux", windows)))]
pub(crate) fn rename_free(from: &Path, to: &Path) -> std::io::Result<()> {
    rename_unflagged(from, to)
}

/// `rename_free` on a disk that cannot be asked not to replace. A file never takes the place of
/// another here either: it gets `to` as a second name, which the disk refuses when it is taken, and
/// then loses the first one; where files have one name only (FAT), `to` is taken with an empty
/// file of ours, refused in the same way (`create_new`), and the rename replaces that one.
#[cfg(not(windows))]
pub(crate) fn rename_unflagged(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.symlink_metadata()?.is_file() {
        return rename_looked(from, to);
    }
    let link = || {
        #[cfg(test)]
        if NO_LINKS.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(std::io::ErrorKind::Unsupported.into());
        }
        std::fs::hard_link(from, to)
    };
    match link() {
        Ok(()) => {
            if let Err(e) = std::fs::remove_file(from) {
                log!("rename {from:?}: whole under its new name, the first one stays: {e}");
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => rename_onto_ours(from, to),
    }
}

/// `from` renamed over an empty file made as `to`, only if nothing is there.
#[cfg(not(windows))]
fn rename_onto_ours(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::File::options().write(true).create_new(true).open(to)?;
    std::fs::rename(from, to).inspect_err(|_| {
        if to.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() == 0) {
            let _ = std::fs::remove_file(to);
        }
    })
}

/// A rename after a look that finds `to` free: an item made between the two would be replaced.
/// For folders and links only.
#[cfg(not(windows))]
fn rename_looked(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.symlink_metadata().is_ok() {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    std::fs::rename(from, to)
}

/// Tests: the disk has no hard links, as FAT.
#[cfg(test)]
pub(crate) static NO_LINKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A second name `to`, never one taken, for the file `from`: a hard link, or a copy where the disk has
/// none (FAT, exFAT). The copy is made as `hidden` and has the name only once whole: killed in the
/// middle, half of it was taken for the original of a save (`save_left`, 25/12).
pub(super) fn link_or_copy(from: &Path, to: &Path, hidden: &Path) -> std::io::Result<()> {
    if to.symlink_metadata().is_ok() {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    let link = || {
        #[cfg(test)]
        if NO_LINKS.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(std::io::ErrorKind::Unsupported.into());
        }
        std::fs::hard_link(from, to)
    };
    link().or_else(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => Err(e),
        _ => copied(from, hidden).and_then(|()| rename_free(hidden, to)).inspect_err(|_| _ = super::fat_names::remove(hidden)),
    })
}

/// `from` copied as the new file `to`, with its permissions; on a stick its clusters are taken before its name has them
/// (`fat_names::new_on_disk`).
fn copied(from: &Path, to: &Path) -> std::io::Result<()> {
    if !to.parent().is_some_and(super::fat_names::goes) {
        return std::fs::copy(from, to).map(drop);
    }
    let mut old = std::fs::File::open(from)?;
    let mut new = std::fs::File::options().write(true).create_new(true).open(to)?;
    std::io::copy(&mut old, &mut new)?;
    new.set_permissions(old.metadata()?.permissions())?;
    super::fat_names::new_on_disk(&new, to)
}

/// The names in the folder `dir` written to the disk: whether they surely are. Windows is asked with
/// each rename (`rename_free`), here nothing is known; a disk that cannot (some FUSE and network
/// ones) is no error.
pub(crate) fn folder_on_disk(dir: &Path) -> std::io::Result<bool> {
    #[cfg(unix)]
    {
        #[cfg(all(test, target_os = "linux"))]
        super::fat_names::steps::note("folder", dir)?;
        let dir = if dir.as_os_str().is_empty() { Path::new(".") } else { dir };
        match std::fs::File::open(dir).and_then(|d| d.sync_all()) {
            Err(e) if !matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOTSUP | libc::ENOSYS | libc::EBADF | libc::EACCES)) => Err(e),
            done => Ok(done.is_ok()),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(false)
    }
}

/// Is `to`, which exists, `from` itself under a name that differs only in case? Not when the
/// folder holds the new name exactly as written: another item (a disk that tells case apart).
fn only_case(from: &Path, to: &Path) -> bool {
    let (Some(old), Some(new), Some(dir)) = (from.file_name(), to.file_name(), to.parent()) else { return false };
    if old == new || old.to_string_lossy().to_lowercase() != new.to_string_lossy().to_lowercase() {
        return false;
    }
    let Ok(mut items) = std::fs::read_dir(dir) else { return false };
    !items.any(|e| e.is_ok_and(|e| e.file_name() == new)) && same_item(from, to)
}

/// The same item on the disk, links not followed.
#[cfg(unix)]
fn same_item(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    matches!((a.symlink_metadata(), b.symlink_metadata()), (Ok(x), Ok(y)) if (x.dev(), x.ino()) == (y.dev(), y.ino()))
}

/// The same item on the disk: Windows gives both paths the name the disk holds.
#[cfg(windows)]
fn same_item(a: &Path, b: &Path) -> bool {
    matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

/// Sets the modification date of a file or a folder, opening it only to write its attributes
/// (read-only files too: on Linux the owner may set the dates of a file opened for reading).
pub(crate) fn set_modified(path: &Path, t: std::time::SystemTime) -> std::io::Result<()> {
    #[cfg(windows)]
    let f = {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_WRITE_ATTRIBUTES};
        // A folder opens only with a flag of its own.
        std::fs::OpenOptions::new().access_mode(FILE_WRITE_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(path)?
    };
    #[cfg(not(windows))]
    let f = std::fs::File::open(path)?;
    f.set_modified(t)
}

/// Sets a file's creation date, opening it only to write its attributes (read-only files too).
#[cfg(windows)]
fn set_created(path: &Path, t: std::time::SystemTime) -> std::io::Result<()> {
    use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
    use windows_sys::Win32::Storage::FileSystem::FILE_WRITE_ATTRIBUTES;
    let f = std::fs::OpenOptions::new().access_mode(FILE_WRITE_ATTRIBUTES).open(path)?;
    f.set_times(std::fs::FileTimes::new().set_created(t))
}

/// On Windows, local files with the "hidden" attribute, which File Explorer does not show. Among
/// them the compatibility junctions such as `Documents\My Pictures`, which deny listing to everyone.
/// `own`: the entry's own data, a link not followed, as it comes with the listing.
#[cfg(windows)]
fn hidden(own: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    own.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
}

#[cfg(not(windows))]
fn hidden(_: &std::fs::Metadata) -> bool {
    false
}

#[cfg(test)]
mod tests {
    /// P96W (10/12 evening): Windows' "not found" for a share out of reach (53, and as `io` gives
    /// it, kind NotFound) is no folder missing; a folder gone is.
    #[test]
    fn a_share_out_of_reach_is_no_folder_missing() {
        let off = std::io::Error::new(std::io::ErrorKind::NotFound, "Impossibile trovare il percorso di rete. (os error 53)");
        assert!(!super::missing(&off, true), "out of reach taken for missing");
        let gone = std::io::Error::new(std::io::ErrorKind::NotFound, "No such file or directory (os error 2)");
        assert!(super::missing(&gone, true) && super::missing(&gone, false));
        assert!(super::missing(&off, false), "on Linux 53 is another error");
    }

    use super::*;

    /// Audit 30/12 N29.1 (Piero, 10/12): every item of a folder read is an answer of the place it is
    /// on, a network folder that lists slowly too: told as it is read, not at the end.
    #[test]
    fn a_folder_tells_each_item_read() {
        let dir = std::env::temp_dir().join(format!("eyecansee-told-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for name in ["a.jpg", "b.jpg"] {
            std::fs::write(dir.join(name), b"made up").unwrap();
        }
        let op = Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (items, told) = rt.block_on(crate::place_watch::tests::counted(local_items(&op, "")));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((items.map(|i| i.len()), told), (Ok(3), 3));
    }
    use crate::source::Store;
    use opendal::services;

    /// Check of 9/12 D3: an entry whose data cannot be read on a share of the network fails the
    /// listing; gone meanwhile or not allowed, or on this computer, it is left out.
    #[test]
    fn an_entry_unreadable_on_a_network_share_fails_the_listing() {
        use std::io::{Error, ErrorKind};
        assert!(super::fails_listing(&Error::from(ErrorKind::TimedOut), || true), "on a share");
        #[cfg(unix)]
        assert!(super::fails_listing(&Error::from_raw_os_error(5), || true), "EIO on a share");
        assert!(!super::fails_listing(&Error::from(ErrorKind::TimedOut), || false), "on this computer");
        assert!(!super::fails_listing(&Error::from(ErrorKind::NotFound), || panic!("asked")), "gone meanwhile");
        assert!(!super::fails_listing(&Error::from(ErrorKind::PermissionDenied), || panic!("asked")), "not allowed");
    }

    /// A folder gone (14/12): the listing says the first folder above still there, up to the root of
    /// the place; one there, or a file in its place, is told too. Made-up names, in a folder of
    /// this test.
    #[test]
    fn the_first_folder_above_one_gone() {
        let top = std::env::temp_dir().join(format!("eyecansee-above-{}", std::process::id()));
        std::fs::create_dir_all(top.join("one/two/three")).unwrap();
        let op = Operator::new(services::Fs::default().root(&top.to_string_lossy())).unwrap();
        let rt = tokio::runtime::Builder::new_multi_thread().build().unwrap();
        let found = |dir: &str| {
            let l = rt.block_on(super::list(&op, dir)).unwrap();
            (l.missing, l.above)
        };
        let gone = |dir: &str| rt.block_on(super::gone(&Store::Dal(op.clone()), dir));
        assert_eq!((found("one/two/three/"), gone("one/two/three/")), ((false, None), false));
        std::fs::remove_dir_all(top.join("one/two")).unwrap();
        assert_eq!((found("one/two/three/"), gone("one/two/three/")), ((true, Some("one/".into())), true));
        std::fs::remove_dir(top.join("one")).unwrap();
        std::fs::write(top.join("one"), "a file with the folder's name").unwrap();
        assert_eq!((found("one/two/three/"), gone("one/")), ((true, Some(String::new())), true));
        // The root itself gone: none (a disk of Windows unplugged).
        std::fs::remove_dir_all(&top).unwrap();
        assert_eq!(found("one/"), (true, None));
    }

    /// Windows' "not found" for a folder (2) and for one under a folder gone (3): missing; a folder
    /// not allowed, or still being deleted there (5): not.
    #[test]
    fn a_folder_not_allowed_is_not_missing() {
        use std::io::{Error, ErrorKind};
        for code in [2, 3] {
            assert!(super::missing(&Error::new(ErrorKind::NotFound, format!("(os error {code})")), true));
        }
        assert!(!super::missing(&Error::new(ErrorKind::PermissionDenied, "(os error 5)"), true));
    }

    /// P92 (Piero, 10/12): a link of a folder of this computer to a share of the network is not
    /// followed, or a share that did not answer held the listing of the folder ~40 s.
    #[test]
    fn a_link_to_a_share_not_followed() {
        assert_eq!(super::link_to_share(true, || false, || true), cfg!(not(windows)), "this computer → a share");
        assert!(!super::link_to_share(true, || false, || false), "a link to this computer");
        assert!(!super::link_to_share(true, || true, || true), "a link inside a share, followed as before");
        assert!(!super::link_to_share(false, || panic!("asked"), || panic!("asked")), "not a link");
    }

    /// A file a conversion is writing is left out of the listing until it is closed, however its
    /// path is written (OpenDAL canonicalizes the root: on Windows `\\?\` and long names, while the
    /// temp folder has short ones; on Linux a symlink in the path does the same).
    #[test]
    fn writing_left_out() {
        let top = std::env::temp_dir().join(format!("eyecansee-writing-{}", std::process::id()));
        let real = top.join("real");
        std::fs::create_dir_all(&real).unwrap();
        // On Linux the folder is reached through a symlink, which OpenDAL resolves as Windows
        // resolves the short names of the temp folder.
        #[cfg(unix)]
        let dir = {
            std::os::unix::fs::symlink(&real, top.join("link")).unwrap();
            top.join("link")
        };
        #[cfg(not(unix))]
        let dir = real.clone();
        std::fs::write(dir.join("a.jpg"), b"x").unwrap();
        std::fs::write(dir.join("b.mp4"), b"x").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let names = |l: Listing| l.files.into_iter().map(|f| f.path).collect::<Vec<_>>();
        let writing = crate::batch::Writing::start(dir.join("b.mp4"));
        assert_eq!(names(rt.block_on(op.list("")).unwrap()), ["a.jpg"]);
        drop(writing);
        assert_eq!(names(rt.block_on(op.list("")).unwrap()), ["a.jpg", "b.mp4"]);
        std::fs::remove_dir_all(&top).unwrap();
    }

    /// Audit 30/12 E.15: a server seen through gvfs can tell of folders without an end: the walk stops past `MAX_DEPTH`, as
    /// on the servers opened directly. A disk has an end: its folders are walked to the last. Made-up names.
    #[cfg(unix)]
    #[test]
    fn a_walk_through_gvfs_has_an_end() {
        let top = std::env::temp_dir().join(format!("eyecansee-walk-deep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        let op = Store::Dal(Operator::new(services::Fs::default().root(&top.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let walked = |dir: &str, deep: usize| {
            std::fs::create_dir_all(top.join(dir).join("a/".repeat(deep))).unwrap();
            rt.block_on(op.walk(dir, &crate::transfer::Progress::default())).map(|found| found.len()).map_err(|e| e.0)
        };
        let server = "gvfs/smb-share:server=made-up.invalid,share=x";
        let most = crate::source::MAX_DEPTH;
        let all = [walked(&format!("{server}/fits/"), most), walked(&format!("{server}/deep/"), most + 1), walked("disk/", most + 1)];
        std::fs::remove_dir_all(&top).unwrap();
        assert_eq!(all, [Ok(most), Err("error-too-deep"), Ok(most + 1)]);
    }

    /// Issue #82: links to folders are folders when listing (debug builds panicked inside
    /// OpenDAL) and when copying; deleting one takes the link away, never what it points to.
    #[cfg(unix)]
    #[test]
    fn links_to_folders() {
        use crate::source::{Deletion, TRASH_DIR};
        let top = std::env::temp_dir().join(format!("eyecansee-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        std::fs::create_dir_all(top.join("real/sub")).unwrap();
        std::fs::create_dir_all(top.join("folder")).unwrap();
        for f in ["real/a.jpg", "real/sub/b.jpg", "folder/c.jpg"] {
            std::fs::write(top.join(f), b"x").unwrap();
        }
        let link = |to: &str, at: &str| std::os::unix::fs::symlink(to, top.join(at)).unwrap();
        link("real", "link");
        link("nowhere", "dangling");
        link("../real", "folder/inner");
        link(".", "folder/self");
        let op = Store::Dal(Operator::new(services::Fs::default().root(&top.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let l = rt.block_on(op.list("")).unwrap();
        assert_eq!(l.dirs, ["folder/", "link/", "real/"]);
        let l = rt.block_on(op.list("link/")).unwrap();
        assert_eq!((l.dirs, l.files.len()), (vec!["link/sub/".to_string()], 1));
        let mut names: Vec<_> = rt.block_on(op.names("")).unwrap().into_iter().collect();
        names.sort();
        assert_eq!(names, ["folder", "link", "real"]);
        // A copy takes what a link points to inside the folder; a link back to a folder being copied stays empty.
        let walked = |dir: &str| {
            let p = crate::transfer::Progress::default();
            let found = rt.block_on(op.walk(dir, &p)).unwrap();
            (found.iter().map(|(p, size)| format!("{p} {size}")).collect::<Vec<_>>(), p.links_skipped.into_inner().unwrap())
        };
        assert_eq!(walked("folder/"), (["folder/c.jpg 1", "folder/self/ 0"].map(String::from).to_vec(), vec!["folder/inner".to_string()]));
        // Audit 30/12 L30.4 (D499): a link that leads out of the folder copied is left out and named, to a file or a
        // folder, hidden, or in a folder below; the folder copied may be a link itself.
        link("../folder/c.jpg", "real/out.jpg");
        link("../folder", "real/.hidden");
        link("a.jpg", "real/in.jpg");
        link("../out.jpg", "real/sub/far.jpg");
        for top in ["real", "link"] {
            let (mut found, mut skipped) = walked(&format!("{top}/"));
            found.sort();
            skipped.sort();
            assert_eq!(found, ["a.jpg 1", "in.jpg 1", "sub/ 0", "sub/b.jpg 1"].map(|f| format!("{top}/{f}")), "{top}");
            assert_eq!(skipped, [".hidden", "out.jpg", "sub/far.jpg"].map(|f| format!("{top}/{f}")), "{top}");
        }
        // Deleted for good or into the trash folder: the link goes, the folder it points to stays whole.
        rt.block_on(op.delete("link/", Deletion::Permanent)).unwrap();
        rt.block_on(op.delete("folder/inner/", Deletion::TrashFolder)).unwrap();
        assert!(top.join("link").symlink_metadata().is_err() && top.join("folder/inner").symlink_metadata().is_err());
        assert!(top.join("folder").join(TRASH_DIR).join("inner").symlink_metadata().unwrap().is_symlink());
        assert!(top.join("real/a.jpg").exists() && top.join("real/sub/b.jpg").exists());
        std::fs::remove_dir_all(&top).unwrap();
    }

    /// What makes coming back to a folder of a NAS slow on Windows (9/12: 109 files in 7.8 s): each
    /// entry was read again from the disk, over the network, for its data and once more for its
    /// "hidden" attribute. Now the data that comes with the listing is used, and only a link is
    /// followed, as before. Here with the entries of a real folder (on Linux `own` is an `lstat`).
    #[test]
    fn each_entry_asked_once_links_followed() {
        let top = std::env::temp_dir().join(format!("eyecansee-entry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        std::fs::create_dir_all(top.join("sub")).unwrap();
        std::fs::write(top.join("a.jpg"), b"abc").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("a.jpg", top.join("link.jpg")).unwrap();
        let mut seen = Vec::new();
        for e in std::fs::read_dir(&top).unwrap().map(Result::unwrap) {
            let mut followed = false;
            let m = entry_data(e.metadata().unwrap(), || {
                followed = true;
                std::fs::metadata(e.path())
            })
            .unwrap();
            seen.push((e.file_name().to_string_lossy().into_owned(), followed, m.is_dir(), m.len()));
        }
        seen.sort();
        // The link only where it was made: a `mut` changed under `cfg(unix)` alone was an unused
        // one for Windows' clippy (Windows 11, 9/12).
        let link = cfg!(unix).then(|| ("link.jpg".to_string(), true, false, 3));
        let sub = ("sub".to_string(), false, true, seen.iter().find(|s| s.0 == "sub").map_or(0, |s| s.3));
        let want: Vec<_> = [Some(("a.jpg".to_string(), false, false, 3)), link, Some(sub)].into_iter().flatten().collect();
        assert_eq!(seen, want, "(name, followed, folder, size)");
        std::fs::remove_dir_all(&top).unwrap();
    }

    /// The time to read a folder again, as on coming back to it: 5 readings of
    /// `EYECANSEE_LIST_DIR` (on Windows a folder of the NAS, `\\server\share\folder`), or of a
    /// temporary folder of 109 small files. Measure before and after a change to the listing:
    /// `cargo test listing_time_live -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measure, with a folder of the user's"]
    fn listing_time_live() {
        let given = std::env::var("EYECANSEE_LIST_DIR").ok();
        let made = std::env::temp_dir().join(format!("eyecansee-listing-time-{}", std::process::id()));
        if given.is_none() {
            std::fs::create_dir_all(&made).unwrap();
            for i in 0..109 {
                std::fs::write(made.join(format!("photo-{i:03}.jpg")), b"not really a photo").unwrap();
            }
        }
        let place = given.unwrap_or_else(|| made.to_string_lossy().into_owned());
        let s = crate::source::open(&place).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        for round in 1..=5 {
            let at = std::time::Instant::now();
            let l = rt.block_on(s.op.list(&s.dir)).unwrap();
            eprintln!("listing {round}: {} folders, {} files in {:.1} ms", l.dirs.len(), l.files.len(), at.elapsed().as_secs_f64() * 1000.0);
        }
        let _ = std::fs::remove_dir_all(&made);
    }

    /// The modification date set on a read-only file too (a copy of one: the paste gives it the
    /// original's date, notes/bozze/issue-data-di-modifica.md); on Windows through a handle that
    /// only writes the attributes.
    #[test]
    fn modified_date_of_a_read_only_file() {
        #[cfg(unix)]
        crate::test_skip::as_a_user();
        let dir = std::env::temp_dir().join(format!("eyecansee-modified-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.jpg");
        std::fs::write(&file, b"a").unwrap();
        let mut read_only = std::fs::metadata(&file).unwrap().permissions();
        read_only.set_readonly(true);
        std::fs::set_permissions(&file, read_only.clone()).unwrap();
        let then = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(981_173_106);
        super::set_modified(&file, then).unwrap();
        assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), then);
        #[allow(clippy::permissions_set_readonly_false)]
        read_only.set_readonly(false);
        std::fs::set_permissions(&file, read_only).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file renamed over another takes its place with the new content; on Windows it keeps the
    /// creation date of the one it replaced (#90).
    #[test]
    fn rename_over_a_file() {
        let dir = std::env::temp_dir().join(format!("eyecansee-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (old, new) = (dir.join("a.jpg"), dir.join("b.jpg"));
        std::fs::write(&old, b"old").unwrap();
        #[cfg(windows)]
        let created = {
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
            set_created(&old, t).unwrap();
            t
        };
        std::fs::write(&new, b"new").unwrap();
        rename(&new, &old).unwrap();
        assert_eq!(std::fs::read(&old).unwrap(), b"new");
        assert!(!new.exists());
        #[cfg(windows)]
        assert_eq!(std::fs::metadata(&old).unwrap().created().unwrap(), created);
        // Onto a free name nothing changes.
        rename(&old, &new).unwrap();
        assert_eq!(std::fs::read(&new).unwrap(), b"new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn windows_hidden() {
        use crate::source::open;
        let dir = std::env::temp_dir().join("eyecansee-hidden-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("visible")).unwrap();
        std::fs::create_dir_all(dir.join("hidden")).unwrap();
        let ok = std::process::Command::new("attrib").arg("+h").arg(dir.join("hidden")).status().unwrap();
        assert!(ok.success());
        let s = open(&dir.to_string_lossy()).unwrap();
        let Store::Dal(op) = &s.op else { unreachable!() };
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let l = rt.block_on(list(op, &s.dir)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(l.dirs, [format!("{}visible/", s.dir)]);
    }

    /// Audit F.4 (27/11): in the copy of a folder, a folder whose real place cannot be found
    /// (`canonicalize` fails: a link to a disk where it always fails, as some RAM disks on
    /// Windows) was kept as an empty path: a second one was taken for the first, skipped, and
    /// arrived empty, the copy said done. Two such folders are told apart.
    #[test]
    fn folders_without_a_real_place_are_told_apart() {
        let base = std::env::temp_dir().join(format!("eyecansee-walked-{}", std::process::id()));
        let (a, b) = (base.join("missing-a"), base.join("missing-b"));
        assert!(a.canonicalize().is_err() && b.canonicalize().is_err(), "no real place for either");
        assert_ne!(walked_key(&a), walked_key(&b), "two folders taken for one");
        // A folder that is there: where it really is, as before.
        let here = std::env::temp_dir();
        assert_eq!(walked_key(&here), here.canonicalize().unwrap());
    }

    /// D16B: the rename that gives a whole copy back its name never takes the place of an item:
    /// a file, an empty folder, a folder; a free name is taken.
    #[test]
    fn d16b_rename_never_over_an_item() {
        let dir = std::env::temp_dir().join(format!("eyecansee-local-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(dir.join("a/x.jpg"), b"photo").unwrap();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        std::fs::write(dir.join("b/f"), b"new, made up").unwrap();
        std::fs::create_dir_all(dir.join("b/d/in")).unwrap();
        std::fs::write(dir.join("c"), b"there, made up").unwrap();
        std::fs::create_dir_all(dir.join("empty")).unwrap();
        for (from, to) in [("b/f", "c"), ("b/d", "empty"), ("b/d", "a")] {
            let e = rename_free(&dir.join(from), &dir.join(to)).unwrap_err();
            assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists, "{from} to {to}: {e}");
        }
        assert_eq!(std::fs::read(dir.join("c")).unwrap(), b"there, made up");
        assert!(std::fs::read_dir(dir.join("empty")).unwrap().next().is_none() && dir.join("a/x.jpg").exists());
        assert!(dir.join("b/f").exists() && dir.join("b/d/in").exists());
        rename_free(&dir.join("b/d"), &dir.join("free")).unwrap();
        assert!(dir.join("free/in").is_dir() && !dir.join("b/d").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `a/x` renamed `b/x` by `patient`, refused with the errors `refusals`, one a try, then done:
    /// what came of it, how many tries, how long it waited in all (nothing is really waited for).
    fn tried(shut: &Shut, names: (&str, &str), refusals: &[i32]) -> (Option<i32>, usize, u128) {
        tried_as((shut, false), names, refusals)
    }

    /// `tried`, with `always` too.
    fn tried_as(shut: (&Shut, bool), (from, to): (&str, &str), refusals: &[i32]) -> (Option<i32>, usize, u128) {
        let (tries, waited) = (std::cell::Cell::new(0), std::cell::Cell::new(std::time::Duration::ZERO));
        let rename = || {
            tries.set(tries.get() + 1);
            refusals.get(tries.get() - 1).map_or(Ok(()), |code| Err(std::io::Error::from_raw_os_error(*code)))
        };
        let r = patient((Path::new(from), Path::new(to)), shut, rename, |t| waited.set(waited.get() + t));
        (r.err().and_then(|e| e.raw_os_error()), tries.get(), waited.get().as_millis())
    }

    /// WINRIN: a rename refused for a moment ("access denied", "in use") is tried again and done.
    #[test]
    fn winrin_a_rename_refused_for_a_moment_is_done() {
        let shut = Shut::default();
        assert_eq!(tried(&shut, ("a/x", "b/x"), &[]), (None, 1, 0));
        assert_eq!(tried(&shut, ("a/x", "b/x"), &[5]), (None, 2, 10));
        assert_eq!(tried(&shut, ("a/x", "b/x"), &[32, 5, 32]), (None, 4, 70));
        assert!(shut.lock().unwrap().is_empty(), "a folder that lets it is no shut one");
    }

    /// WINRIN: one refused for good ends, 1.3 s at most; the others of its folder, or to the one it
    /// was going to, do not wait again, until one is done there.
    #[test]
    fn winrin_a_folder_that_refuses_is_waited_for_once() {
        let (shut, never) = (Shut::default(), [5; 100]);
        let (r, tries, waited) = tried(&shut, ("a/x", "b/x"), &never);
        assert_eq!((r, tries), (Some(5), WAITS.len() + 1));
        assert!((1000..=1300).contains(&waited), "{waited} ms");
        for again in [("a/y", "b/y"), ("a/y", "c/y"), ("c/y", "b/y")] {
            assert_eq!(tried(&shut, again, &never), (Some(5), 1, 0), "{again:?}");
        }
        assert_eq!(tried(&shut, ("c/y", "d/y"), &[32]), (None, 2, 10), "another folder waits");
        assert_eq!(tried(&shut, ("a/y", "b/y"), &[]), (None, 1, 0));
        assert_eq!(tried(&shut, ("a/x", "b/x"), &[5]), (None, 2, 10), "waited for again");
    }

    /// WINRIN: an item given its name back after a failure is waited for also where a rename was given
    /// up: it would stay hidden.
    #[test]
    fn winrin_a_name_given_back_is_always_waited_for() {
        let (shut, never) = (Shut::default(), [5; 100]);
        tried(&shut, ("a/x", "a/y"), &never);
        assert_eq!(tried(&shut, ("a/.x", "a/x"), &[5, 5]), (Some(5), 1, 0), "the folder is shut");
        assert_eq!(tried_as((&shut, true), ("a/.x", "a/x"), &never).1, WAITS.len() + 1);
        assert_eq!(tried_as((&shut, true), ("a/.x", "a/x"), &[5, 5]), (None, 3, 30));
    }

    /// WINRIN: a file another program makes under the free name while it is waited for is never
    /// replaced; one that was there all along is, as by any rename. Made-up contents.
    #[test]
    fn winrin_a_name_taken_during_the_wait_is_not_replaced() {
        let dir = std::env::temp_dir().join(format!("eyecansee-local-winrin-{}", std::process::id()));
        for there in [false, true] {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let (from, to) = (dir.join("from"), dir.join("to"));
            std::fs::write(&from, b"moved, made up").unwrap();
            if there {
                std::fs::write(&to, b"there before, made up").unwrap();
            }
            let tries = std::cell::Cell::new(0);
            let rename = || {
                tries.set(tries.get() + 1);
                if tries.get() == 1 { Err(std::io::Error::from_raw_os_error(5)) } else { std::fs::rename(&from, &to) }
            };
            let r = patient((&from, &to), (&Shut::default(), false), rename, |_| std::fs::write(&to, b"come meanwhile, made up").unwrap());
            let read = |p: &Path| std::fs::read(p).ok();
            if there {
                r.unwrap();
                assert_eq!((read(&from), read(&to).unwrap()), (None, b"moved, made up".to_vec()));
            } else {
                assert_eq!(r.unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
                assert_eq!((read(&from).unwrap(), read(&to).unwrap()), (b"moved, made up".to_vec(), b"come meanwhile, made up".to_vec()));
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// WINRIN: `Store::rename` in a folder where a rename was given up, a file of the item open
    /// elsewhere until the first refusal: as it gives a name back (`given_back`) it waits and is done,
    /// otherwise it fails at once.
    #[cfg(windows)]
    #[test]
    fn winrin_given_back_in_a_folder_that_refused() {
        let dir = std::env::temp_dir().join(format!("eyecansee-local-winrin-back-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".f.eyecansee-moving")).unwrap();
        std::fs::write(dir.join(".f.eyecansee-moving/a.jpg"), b"made up").unwrap();
        let op = crate::source::Store::Dal(Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let hidden = op.local_file(".f.eyecansee-moving/").unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        for back in [false, true] {
            SHUT.lock().unwrap().insert(hidden.parent().unwrap().to_path_buf());
            let open = std::fs::File::open(hidden.join("a.jpg")).unwrap();
            super::super::arrived::LATE.lock().unwrap().push((hidden.join("refused"), Box::new(move || drop(open))));
            let rename = op.rename(".f.eyecansee-moving/", "f");
            let r = if back { rt.block_on(crate::source::given_back(rename)) } else { rt.block_on(rename) };
            assert_eq!(r.is_ok(), back, "{r:?}");
        }
        assert!(dir.join("f/a.jpg").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// WINRIN: any other error comes back at once: a name taken (17, 183), another disk, nothing there.
    #[test]
    fn winrin_other_errors_are_not_waited_for() {
        let shut = Shut::default();
        for code in [17, 183, 2, 18] {
            assert_eq!(tried(&shut, ("a/x", "b/x"), &[code; 100]), (Some(code), 1, 0));
        }
        // Another error after a wait ends it.
        assert_eq!(tried(&shut, ("a/x", "b/x"), &[5, 183]), (Some(183), 2, 10));
        assert!(shut.lock().unwrap().is_empty());
    }

    /// D16D: where the disk does not take the flag (NFS), a file is never renamed over another
    /// either, by its second name or, on disks without them, over an empty file of ours; a rename
    /// that fails leaves no empty file. Made-up names and contents.
    #[cfg(not(windows))]
    #[test]
    fn d16d_rename_without_the_flag_never_over_a_file() {
        let dir = std::env::temp_dir().join(format!("eyecansee-local-unflagged-{}", std::process::id()));
        for rename in [rename_unflagged, rename_onto_ours] {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("folder/in")).unwrap();
            std::fs::write(dir.join("new"), b"new, made up").unwrap();
            std::fs::write(dir.join("there"), b"there, made up").unwrap();
            for to in ["there", "folder"] {
                let e = rename(&dir.join("new"), &dir.join(to)).unwrap_err();
                assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists, "{to}: {e}");
            }
            assert_eq!(std::fs::read(dir.join("there")).unwrap(), b"there, made up");
            rename(&dir.join("new"), &dir.join("free")).unwrap();
            assert_eq!(std::fs::read(dir.join("free")).unwrap(), b"new, made up");
            assert!(!dir.join("new").exists() && dir.join("folder/in").is_dir());
            assert!(rename(&dir.join("gone"), &dir.join("left")).is_err());
            assert!(dir.join("left").symlink_metadata().is_err(), "an empty file left");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
