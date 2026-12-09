//! Where the images come from: local disk and FTP through OpenDAL, SFTP servers (`sftp.rs`) and
//! phones connected directly over MTP (`mtp://<serial>/`).
//! Every source has its root at the top, so the folder tree can climb all the way up.
//! Folders are paths relative to the root ending in `/` ("" is the root).
//! Here the operations of every source (`Store`); local disks in `local`, addresses and paths in
//! `paths`, a folder's listing in `listing`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use opendal::Operator;

mod listing;
mod local;
mod paths;
mod share_server;
pub use listing::{File, Listing, natural};
pub(crate) use local::{local_path, set_modified};
use local::{bad_name, fs_gvfs, gvfs_permit, list, local_items};
pub use paths::{in_gvfs, name, new_name_fits, open, parent, safe_name, shown_path, typed_name_fits, windows_folder, windows_name, windows_temp_copy};

/// Translatable error: Fluent message id and technical detail.
pub type Error = (&'static str, String);

/// Id of the "not found" error, recognised by cache maintenance.
pub const NOT_FOUND: &str = "error-not-found";
/// A folder or file of this computer, typed in the address bar or given otherwise, that does not
/// exist; with the address. Not a file gone meanwhile (`NOT_FOUND`, said as `fault::Kind::NotFound`).
pub const ADDRESS_MISSING: &str = "error-address-missing";
/// A network address on Windows (`\\server\share\…`) that is not there: the network, the server
/// or its share out of reach, said so with the address instead of `ADDRESS_MISSING` (P87, 9/12).
pub const NETWORK_UNREACHED: &str = "error-network-unreached";
/// A local name that is not valid UTF-8 (`bad_name`).
pub const BAD_NAME: &str = "error-bad-name";

/// Id of the error of a server that does not answer in time (connection, login, start), with
/// the server as detail (#75).
pub const SILENT: &str = "error-server-silent";

/// Folders below the one walked or searched, at most: deeper than real trees, and an end to a
/// server that lists folders without end, such as links it does not show as links (#183).
pub const MAX_DEPTH: usize = 64;

/// An error when `dir` lies more than `MAX_DEPTH` folders below `top`: a copy stops rather than
/// leave out what is deeper, which a move would then delete with the original.
pub fn too_deep(top: &str, dir: &str) -> Result<(), Error> {
    if dir[top.len()..].matches('/').count() > MAX_DEPTH { Err(("error-too-deep", dir.to_string())) } else { Ok(()) }
}

/// Chunks of a file being copied, from the reader to the writer (`Store::send_chunks`).
pub type Chunks = tokio::sync::mpsc::Sender<std::io::Result<Bytes>>;

/// Size of the chunks read from disks and servers.
const CHUNK: u64 = 1 << 20;

pub use crate::trash::{android_trashed, aside_name, free_name, free_name_by, in_trash, is_taken, is_trash, leftover, listed_in, restore_place, same_name, save_names, saved_image, shown, taken_as, trash_of, Conflict, Deletion, SAVING, TRASH_DIR};

#[cfg(test)]
thread_local! {
    /// Folders read by `Store::names` on this thread: a paste must not read one per file (#90).
    pub static FOLDERS_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Folders listed whole (`Store::list_once`) on this thread: each is a round trip, long on a
    /// phone or a server.
    pub static LISTINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Questions "is this a folder?" (`Store::is_dir`) on this thread: on a phone, asked of a
    /// file, each is a listing of its folder (`Phone::locate`).
    pub static DIRS_ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Run once just before an empty folder is removed (`drop_empty_trash`, `remove_empty_dir`
    /// on a phone): something arriving in it after the check (audit 6/12, F.2).
    pub static REMOVING: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    /// Bytes `Store::read` and `Store::read_range` gave on this thread: a picture too large for the
    /// memory is told from its start, not read whole (#177).
    pub static BYTES_READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// Reads (`Store::read`, `Store::read_range`) on this thread: each is a round trip on a phone or
    /// a server.
    pub static READS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The largest piece of a file held at once on this thread: a read (`Store::read`,
    /// `Store::read_range`) or a chunk of `Store::send_chunks`.
    pub static LARGEST_READ: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What a test set in `REMOVING`, run now.
#[cfg(test)]
pub fn removing() {
    if let Some(arrive) = REMOVING.with(|h| h.borrow_mut().take()) {
        arrive();
    }
}

/// A piece held in memory, for `LARGEST_READ`.
#[cfg(test)]
fn held(len: usize) {
    LARGEST_READ.with(|n| n.set(n.get().max(len as u64)));
}

/// The bytes of a read, added to `BYTES_READ`.
#[cfg(test)]
fn counted(r: &Result<Vec<u8>, Error>) {
    READS.with(|n| n.set(n.get() + 1));
    if let Ok(bytes) = r {
        BYTES_READ.with(|n| n.set(n.get() + bytes.len() as u64));
        held(bytes.len());
    }
}

/// The operations the app needs, the same for all sources.
#[derive(Clone)]
pub enum Store {
    Dal(Operator),
    Mtp(Arc<crate::mtp::Phone>),
    Sftp(Arc<crate::sftp::Server>),
    Ftp(Arc<crate::ftp::Server>),
}

/// Files a read found gone: not there any more, or a stale MTP handle (the phone re-keyed the
/// object after a change made on the phone itself), or removed by a phone's event while the
/// viewer showed them (`mark_gone`). The app reads the folder again (`App::notice_gone`).
static GONE: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn mark_gone(path: String) {
    GONE.lock().unwrap().push(path);
}

pub fn is_gone((id, detail): &Error) -> bool {
    *id == NOT_FOUND || detail.contains("stale object handle")
}


/// The paths found gone since the last call.
pub fn take_gone() -> Vec<String> {
    std::mem::take(&mut *GONE.lock().unwrap())
}

pub(crate) fn dal_error(e: opendal::Error) -> Error {
    let id = match e.kind() {
        opendal::ErrorKind::NotFound => NOT_FOUND,
        // FTP "530 Not logged in" comes as an unexpected error.
        _ if e.to_string().contains("[530]") => "error-login",
        _ => "error-detail",
    };
    (id, e.to_string())
}

/// A folder link that is no longer one when a move removes it (`Store::remove_link`): left where
/// it is, said with its name (`fault::NOT_A_LINK`).
fn not_a_link(link: &str) -> Error {
    (crate::fault::NOT_A_LINK, format!("{}\u{1}", name(link)))
}

impl Store {
    /// A read's result, with a file gone noticed (`GONE`) and a local name that cannot be read
    /// (`bad_name`) said as such.
    fn noticed<T>(&self, r: Result<T, Error>, path: &str) -> Result<T, Error> {
        match r {
            Err((NOT_FOUND, _)) if matches!(self, Store::Dal(op) if bad_name(op, path)) => Err((BAD_NAME, name(path).to_string())),
            Err(e) if is_gone(&e) => {
                mark_gone(path.to_string());
                Err(e)
            }
            r => r,
        }
    }

    /// The file on this computer (gvfs mounts too), for libraries that open it themselves (libmpv).
    pub fn local_file(&self, path: &str) -> Option<PathBuf> {
        match self {
            Store::Dal(op) if op.info().scheme() == "fs" => Some(local_path(op, path)),
            _ => None,
        }
    }

    /// Where a path really leads, links resolved, to tell the same file or folder reached by two
    /// paths: on this computer and on SFTP servers; `None` where it is not known or not needed.
    /// Written as the paths of the source (without the final "/"), so a path that goes through
    /// no link is its own real path.
    pub async fn real_path(&self, path: &str) -> Option<String> {
        match self {
            Store::Dal(op) if op.info().scheme() == "fs" => {
                let (root, real) = (Path::new(&op.info().root()).canonicalize().ok()?, local_path(op, path).canonicalize().ok()?);
                let real = real.strip_prefix(&root).unwrap_or(&real);
                Some(real.iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>().join("/"))
            }
            Store::Sftp(server) => server.real_path(path).await.ok().map(|p| p.trim_start_matches('/').to_string()),
            _ => None,
        }
    }

    /// Images and folders of `dir`, after tidying up what an interrupted "Save" left there.
    pub async fn list(&self, dir: &str) -> Result<Listing, Error> {
        if is_trash(dir) {
            // Android's trashed files of the folder show up in its trash, with the trash folder's
            // own contents (if that folder exists at all).
            let trashed = self.list_once(&parent(dir)).await?.trashed;
            let mut listing = match self.list_once(dir).await {
                Ok(listing) => listing,
                Err(e) if trashed.is_empty() => return Err(e),
                Err(_) => Listing::default(),
            };
            listing.files.extend(trashed);
            listing.sort();
            return Ok(listing);
        }
        let mut listing = self.list_once(dir).await?;
        self.seen_aside(dir, &listing.leftovers);
        // The hidden files of a save on its way are left as they are: no need to read the names.
        let waiting: Vec<File> = listing.leftovers.iter().filter(|f| !crate::trash::being_saved(dir, f)).cloned().collect();
        if !waiting.is_empty() && self.recover(dir, &waiting).await {
            listing = self.list_once(dir).await?;
            self.seen_aside(dir, &listing.leftovers);
        }
        if !listing.trashed.is_empty() {
            listing.trash.get_or_insert_with(|| format!("{dir}{TRASH_DIR}/"));
        } else if let Some(trash) = &listing.trash
            && self.names(trash).await.is_ok_and(|n| n.is_empty())
        {
            listing.trash = None; // a trash folder left empty: no strip for it
        }
        Ok(listing)
    }

    async fn list_once(&self, dir: &str) -> Result<Listing, Error> {
        #[cfg(test)]
        LISTINGS.with(|n| n.set(n.get() + 1));
        match self {
            Store::Dal(op) => list(op, dir).await,
            Store::Mtp(phone) => phone.list(dir).await,
            Store::Sftp(server) => server.list(dir).await,
            Store::Ftp(server) => server.list(dir).await,
        }
    }

    /// A path under a gvfs mount: a phone, camera or network share mounted by the desktop.
    pub fn gvfs(&self, path: &str) -> bool {
        matches!(self, Store::Dal(op) if fs_gvfs(op, path))
    }

    /// A local file that is a temporary copy made by Windows (`windows_temp_copy`).
    pub fn temp_copy(&self, path: &str) -> bool {
        matches!(self, Store::Dal(op) if op.info().scheme() == "fs" && windows_temp_copy(&format!("{}/{path}", op.info().root())))
    }

    /// Why "Save" cannot overwrite `path` here: the text id, or `None` when it can. It needs
    /// renaming (not on FTP), and not under gvfs, where renaming can lose the original, nor on a
    /// temporary copy made by Windows (`replace::replace`).
    pub fn no_overwrite(&self, path: &str) -> Option<&'static str> {
        if !self.can_rename() {
            Some("save-no-rename")
        } else if self.gvfs(path) {
            Some("save-gvfs")
        } else if self.temp_copy(path) {
            Some("save-temp-copy")
        } else {
            None
        }
    }

    /// Can it rename files? OpenDAL's FTP cannot, and "Save" needs it.
    pub fn can_rename(&self) -> bool {
        match self {
            Store::Dal(op) => op.info().capability().rename,
            Store::Mtp(_) | Store::Sftp(_) | Store::Ftp(_) => true,
        }
    }

    /// A second name `to` (free) for a local file: a hard link, or a copy where the disk has none
    /// (FAT, exFAT).
    pub async fn link_or_copy(&self, from: &str, to: &str) -> Result<(), Error> {
        let Store::Dal(op) = self else { return Err(("error-detail", from.to_string())) };
        let (from, to) = (local_path(op, from), local_path(op, to));
        tokio::task::spawn_blocking(move || {
            std::fs::hard_link(&from, &to).or_else(|e| match e.kind() {
                std::io::ErrorKind::AlreadyExists => Err(e),
                _ => std::fs::copy(&from, &to).map(|_| ()),
            })
        })
        .await
        .map_err(|e| ("error-detail", e.to_string()))?
        .map_err(|e| ("error-detail", e.to_string()))
    }

    pub async fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        let r = match self {
            Store::Dal(op) => {
                let _permit = gvfs_permit(op, path).await;
                op.read(path).await.map(|b| b.to_vec()).map_err(dal_error)
            }
            Store::Mtp(phone) => phone.read(path).await,
            Store::Sftp(server) => server.read(path).await,
            Store::Ftp(server) => server.read(path).await,
        };
        #[cfg(test)]
        counted(&r);
        self.noticed(r, path)
    }

    /// `len` bytes from `offset`: videos are read a piece at a time (`mpv::Reader`).
    pub async fn read_range(&self, path: &str, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
        let r = match self {
            Store::Dal(op) => {
                let _permit = gvfs_permit(op, path).await;
                op.read_with(path).range(offset..offset + len).await.map(|b| b.to_vec()).map_err(dal_error)
            }
            Store::Mtp(phone) => phone.read_range(path, offset, len as u32).await,
            Store::Sftp(server) => server.read_range(path, offset, len).await,
            Store::Ftp(server) => server.read_range(path, offset, len).await,
        };
        #[cfg(test)]
        counted(&r);
        self.noticed(r, path)
    }

    /// Names of everything in a folder, of any type, hidden ones too (folders without the "/").
    pub async fn names(&self, dir: &str) -> Result<HashSet<String>, Error> {
        #[cfg(test)]
        FOLDERS_READ.with(|n| n.set(n.get() + 1));
        match self {
            Store::Dal(op) => Ok(local_items(op, dir).await?.into_iter().map(|i| i.1).collect()),
            Store::Mtp(phone) => phone.names(dir).await,
            Store::Sftp(server) => server.names(dir).await,
            Store::Ftp(server) => server.names(dir).await,
        }
    }

    /// Names of everything in a folder, of any type, each with whether it is a folder: one
    /// listing, where asking `is_dir` of each name was one more per name, on a phone a listing
    /// of the whole folder (audit 2.25).
    pub async fn entries(&self, dir: &str) -> Result<Vec<(String, bool)>, Error> {
        #[cfg(test)]
        FOLDERS_READ.with(|n| n.set(n.get() + 1));
        match self {
            Store::Dal(op) => Ok(local_items(op, dir).await?.into_iter().map(|i| (i.1, i.2)).collect()),
            Store::Mtp(phone) => phone.kinds(dir).await,
            Store::Sftp(server) => server.kinds(dir).await,
            Store::Ftp(server) => server.kinds(dir).await,
        }
    }

    /// Moves a file or folder (path ending in "/") into `to_dir`, created if missing, with the
    /// name `new_name`; returns the new path. The name must be free (`free_name`), except on this
    /// computer, where a file there is replaced (`local::rename`).
    pub async fn move_into(&self, path: &str, to_dir: &str, new_name: &str) -> Result<String, Error> {
        // The copy of an open picture is no longer that file (`open_copy`), here or where it goes.
        crate::open_copy::forget(self, path);
        crate::open_copy::forget(self, &format!("{to_dir}{new_name}"));
        let slash = if path.ends_with('/') { "/" } else { "" };
        let to = format!("{to_dir}{new_name}{slash}");
        match self {
            // Local and gvfs: by hand, folders too (OpenDAL renames files only).
            Store::Dal(op) if op.info().scheme() == "fs" => {
                let (from, dir, dest) = (local_path(op, path), local_path(op, to_dir), local_path(op, &to));
                tokio::task::spawn_blocking(move || {
                    std::fs::create_dir_all(&dir)?;
                    local::rename(&from, &dest)
                })
                .await
                .map_err(|e| ("error-detail", e.to_string()))?
                .map_err(|e| ("error-detail", e.to_string()))?;
            }
            // Only the tests' stores (OpenDAL's memory) come here: the program opens `fs` only.
            Store::Dal(_) if path.ends_with('/') => return Err(("error-detail", path.to_string())),
            Store::Dal(op) => {
                op.create_dir(to_dir).await.map_err(dal_error)?;
                op.rename(path, &to).await.map_err(dal_error)?;
            }
            Store::Mtp(phone) => phone.move_into(path, to_dir, new_name).await?,
            // On the server itself, folders too.
            Store::Sftp(server) => {
                server.create_dir_all(to_dir).await?;
                server.rename(path, &to).await?;
            }
            Store::Ftp(server) => {
                server.create_dir_all(to_dir).await?;
                server.rename(path, &to).await?;
            }
        }
        Ok(to)
    }

    /// Paths of everything in a folder, of any type (folders ending in "/").
    pub async fn children(&self, dir: &str) -> Result<Vec<String>, Error> {
        let mut paths = Vec::new();
        if is_trash(dir) {
            paths.extend(self.list_once(&parent(dir)).await?.trashed.into_iter().map(|f| f.path));
        }
        let entries = match self.entries(dir).await {
            Ok(entries) => entries,
            Err(e) if paths.is_empty() => return Err(e),
            Err(_) => Vec::new(), // only Android's trash, no folder of ours
        };
        paths.extend(entries.into_iter().map(|(n, folder)| format!("{dir}{n}{}", if folder { "/" } else { "" })));
        // Two objects of one name (MTP allows it) are one path, as with `names`.
        paths.sort();
        paths.dedup();
        Ok(paths)
    }

    pub(crate) async fn is_dir(&self, dir: &str) -> bool {
        #[cfg(test)]
        DIRS_ASKED.with(|n| n.set(n.get() + 1));
        match self {
            Store::Dal(op) => op.stat(dir).await.is_ok_and(|m| m.is_dir()),
            Store::Mtp(phone) => phone.check_dir(dir).await.is_ok(),
            Store::Sftp(server) => server.is_dir(dir).await,
            Store::Ftp(server) => server.is_dir(dir).await,
        }
    }

    /// Renames an image or a folder (path ending in "/") in its folder; returns the new path.
    /// Never over an existing item; on a local disk that does not tell case apart, a new name that
    /// differs only in case is the item itself (`local::rename_new`).
    pub async fn rename(&self, path: &str, new_name: &str) -> Result<String, Error> {
        crate::open_copy::forget(self, path);
        crate::open_copy::forget(self, &format!("{}{new_name}", parent(path)));
        let slash = if path.ends_with('/') { "/" } else { "" };
        let to = format!("{}{new_name}{slash}", parent(path));
        match self {
            // Local and gvfs: by hand, folders too (OpenDAL renames files only).
            Store::Dal(op) if op.info().scheme() == "fs" => {
                let (from, dest) = (local_path(op, path), local_path(op, &to));
                tokio::task::spawn_blocking(move || local::rename_new(&from, &dest))
                .await
                .map_err(|e| ("error-detail", e.to_string()))??;
            }
            // Only the tests' stores (OpenDAL's memory) come here: the program opens `fs` only.
            Store::Dal(_) if path.ends_with('/') => return Err(("error-detail", path.to_string())),
            Store::Dal(op) => {
                if op.exists(&to).await.unwrap_or(false) {
                    return Err(("error-exists", to));
                }
                op.rename(path, &to).await.map_err(dal_error)?;
            }
            Store::Mtp(phone) => phone.rename(path, new_name).await?,
            Store::Sftp(server) => {
                if server.exists(&to).await {
                    return Err(("error-exists", to));
                }
                server.rename(path, &to).await?;
            }
            Store::Ftp(server) => {
                if server.exists(&to).await {
                    return Err(("error-exists", to));
                }
                server.rename(path, &to).await?;
            }
        }
        Ok(to)
    }

    pub async fn size(&self, path: &str) -> Result<u64, Error> {
        let r = match self {
            Store::Dal(op) => op.stat(path).await.map(|m| m.content_length()).map_err(dal_error),
            Store::Mtp(phone) => phone.size(path).await,
            Store::Sftp(server) => server.size(path).await,
            Store::Ftp(server) => server.size(path).await,
        };
        self.noticed(r, path)
    }

    /// Everything below a folder, hidden items and EyeCanSee's trash folders too (a copy leaves
    /// them out, a move takes them along: `transfer::place`), folders before what they contain:
    /// path and size (folders end in "/", size 0).
    /// `counted` grows as items are found, for the progress window.
    pub async fn walk(&self, dir: &str, p: &crate::transfer::Progress) -> Result<Vec<(String, u64)>, Error> {
        match self {
            Store::Dal(op) => {
                *p.current.lock().unwrap() = dir.to_string();
                let (mut found, mut todo, mut seen) = (Vec::new(), vec![dir.to_string()], HashSet::new());
                while let Some(dir) = todo.pop() {
                    // Links to folders are followed, but a folder already walked (a link to a
                    // folder above) is not walked again.
                    if !seen.insert(local::walked_key(&local_path(op, &dir))) {
                        continue;
                    }
                    for (path, _, is_dir, size, _, _) in local_items(op, &dir).await? {
                        if p.cancel.load(Ordering::Relaxed) {
                            return Err(("error-cancelled", String::new()));
                        }
                        if is_dir {
                            todo.push(path.clone());
                        }
                        found.push((path, size));
                        p.found.fetch_add(1, Ordering::Relaxed);
                    }
                }
                // A folder before its contents, whatever order the service lists them in.
                found.sort_by(|a, b| a.0.cmp(&b.0));
                Ok(found)
            }
            Store::Mtp(phone) => phone.walk(dir, p).await,
            Store::Sftp(server) => server.walk(dir, p).await,
            Store::Ftp(server) => server.walk(dir, p).await,
        }
    }

    /// Creates a folder whose parent exists; nothing if it is already there.
    pub async fn create_dir(&self, dir: &str) -> Result<(), Error> {
        match self {
            Store::Dal(op) => {
                let _permit = gvfs_permit(op, dir).await;
                op.create_dir(dir).await.map_err(dal_error)
            }
            Store::Mtp(phone) => phone.create_dir(dir).await,
            Store::Sftp(server) => server.create_dir(dir).await,
            Store::Ftp(server) => server.create_dir(dir).await,
        }
    }

    /// Removes the folder `dir` if it is empty, never what it holds: a move deletes only what it
    /// copied (#194), an emptied trash goes (audit 6/12, F.2). A phone deletes a folder whole:
    /// there it is looked into just before, under the lock every move into a trash of the phone
    /// takes (`to_trash_folder`), so nothing deleted meanwhile goes with it; a file that arrives
    /// in between by another way (a paste, the phone itself) still would [Unverified: not seen].
    pub async fn remove_empty_dir(&self, dir: &str) -> Result<(), Error> {
        match self {
            Store::Dal(op) if op.info().scheme() == "fs" => {
                let full = local_path(op, dir);
                tokio::task::spawn_blocking(move || match std::fs::remove_dir(&full) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    r => r,
                })
                .await
                .map_err(|e| ("error-detail", e.to_string()))?
                .map_err(|e| ("error-detail", e.to_string()))
            }
            Store::Dal(op) => op.delete(dir).await.map_err(dal_error),
            Store::Mtp(phone) => {
                let _trash = phone.trash_turn.lock().await;
                if !phone.names(dir).await?.is_empty() {
                    return Err(("error-detail", format!("{dir}: not empty")));
                }
                #[cfg(test)]
                removing();
                phone.delete(dir).await
            }
            Store::Sftp(server) => server.remove_dir(dir).await,
            Store::Ftp(server) => server.remove_dir(dir).await,
        }
    }

    /// Removes the link to a folder `path` itself, never what it leads to: one a move copied
    /// through (`walk` follows them on this computer and on SFTP), #194.
    pub async fn remove_link(&self, path: &str) -> Result<(), Error> {
        let link = path.trim_end_matches('/');
        match self {
            Store::Dal(op) if op.info().scheme() == "fs" => {
                let full = local_path(op, link);
                tokio::task::spawn_blocking(move || match full.symlink_metadata() {
                    // On Windows a link to a folder goes as a folder, the folder it leads to untouched.
                    Ok(m) if m.file_type().is_symlink() => std::fs::remove_file(&full).or_else(|_| std::fs::remove_dir(&full)).map(|()| true),
                    Ok(_) => Ok(false),
                    Err(e) => Err(e),
                })
                .await
                .map_err(|e| ("error-detail", e.to_string()))?
                .map_err(|e| ("error-detail", e.to_string()))?
                .then_some(())
                .ok_or_else(|| not_a_link(link))
            }
            // Removing a link on SFTP removes the link.
            Store::Sftp(server) => server.delete(link).await,
            _ => Err(not_a_link(link)),
        }
    }

    /// Reads a file of `size` bytes in chunks into `out`, adding them to `done`; stops with
    /// `error-cancelled` when `cancel` is set. An error also goes into `out`, so the writer
    /// knows the file is incomplete.
    pub async fn send_chunks(&self, path: &str, size: u64, out: Chunks, done: &AtomicU64, cancel: &AtomicBool) -> Result<(), Error> {
        crate::open_copy::forget(self, path);
        // Also what a phone on Windows answers after a stale handle (the whole copy of a video).
        let r = self.noticed(self.send(path, size, &out, done, cancel).await, path);
        if let Err((_, detail)) = &r {
            let _ = out.send(Err(std::io::Error::other(detail.clone()))).await;
        }
        r
    }

    async fn send(&self, path: &str, size: u64, out: &Chunks, done: &AtomicU64, cancel: &AtomicBool) -> Result<(), Error> {
        let push = |chunk: Bytes| async move {
            if cancel.load(Ordering::Relaxed) {
                return Err(("error-cancelled", String::new()));
            }
            done.fetch_add(chunk.len() as u64, Ordering::Relaxed);
            #[cfg(test)]
            held(chunk.len());
            out.send(Ok(chunk)).await.map_err(|_| ("error-cancelled", String::new()))
        };
        match self {
            Store::Dal(op) => {
                let _permit = gvfs_permit(op, path).await;
                let reader = op.reader(path).await.map_err(dal_error)?;
                let mut at = 0;
                // A file that became shorter meanwhile: nothing more, or a range past its end.
                let shrank = || (crate::fault::FILE_SHRANK, format!("{}\u{1}", name(path)));
                while at < size {
                    let read = reader.read(at..(at + CHUNK).min(size)).await;
                    let chunk = match read {
                        Err(e) if e.kind() == opendal::ErrorKind::RangeNotSatisfied => {
                            log!("read: {path:?} became shorter: {e}");
                            return Err(shrank());
                        }
                        r => r.map_err(dal_error)?.to_bytes(),
                    };
                    if chunk.is_empty() {
                        return Err(shrank());
                    }
                    at += chunk.len() as u64;
                    push(chunk).await?;
                }
            }
            Store::Sftp(server) => server.send(path, 0, size, CHUNK, cancel, push).await?,
            Store::Ftp(server) => server.send(path, 0, size, CHUNK, cancel, push).await?,
            Store::Mtp(phone) => {
                let mut download = phone.download(path).await?;
                while let Some(chunk) = phone.next_chunk(&mut download).await {
                    if let Err(e) = push(chunk?).await {
                        phone.stop_download(&mut download).await;
                        return Err(e);
                    }
                }
            }
        }
        Ok(())
    }

    /// Writes a new file of `size` bytes from the chunks of `send_chunks`. At any failure (an error
    /// in the chunks, a write or the closing that fails, for example for lack of space) what was
    /// written is deleted: `path` must be a name this write owns, a file already there is replaced
    /// only through `replace::write_file` (issue #90).
    /// On this computer and on servers the bytes are counted (`sized`); a phone is told the size
    /// before the upload begins.
    pub async fn write_chunks(&self, path: &str, size: u64, chunks: tokio::sync::mpsc::Receiver<std::io::Result<Bytes>>) -> Result<(), Error> {
        self.write_chunks_as(path, size, chunks, false, None).await
    }

    /// `write_chunks`; `new`: under a name the caller saw free (a paste, `replace::write_replacing`),
    /// so an item that took it meanwhile is never replaced: "already exists" (Q42), as on this
    /// computer, where `transfer::claim` takes the name first. On phones, SFTP and FTP servers.
    /// `modified`: the date a phone gives the file (`Phone::upload`); elsewhere not used.
    pub(crate) async fn write_chunks_as(&self, path: &str, size: u64, chunks: tokio::sync::mpsc::Receiver<std::io::Result<Bytes>>, new: bool, modified: Option<std::time::SystemTime>) -> Result<(), Error> {
        crate::open_copy::forget(self, path);
        let counted = |chunks| sized(name(path), size, chunks);
        match self {
            Store::Dal(op) => {
                let (chunks, relay) = counted(chunks);
                tokio::join!(write_dal(op, path, chunks), relay).0
            }
            Store::Sftp(server) => {
                let (chunks, relay) = counted(chunks);
                tokio::join!(server.write_chunks(path, chunks, new), relay).0
            }
            Store::Ftp(server) => {
                let (chunks, relay) = counted(chunks);
                tokio::join!(server.write_chunks(path, chunks, new), relay).0
            }
            Store::Mtp(phone) => {
                if new {
                    phone.still_free(path).await?;
                }
                let stream = futures_util::stream::unfold(chunks, |mut c| async { c.recv().await.map(|x| (x, c)) });
                phone.upload(path, size, modified, Box::pin(stream)).await
            }
        }
    }

    /// Is there an item named `path`? An answer that does not come counts as no.
    pub async fn exists(&self, path: &str) -> bool {
        match self {
            Store::Dal(op) => op.exists(path).await.unwrap_or(false),
            Store::Mtp(phone) => phone.exists(path).await,
            Store::Sftp(server) => server.exists(path).await,
            Store::Ftp(server) => server.exists(path).await,
        }
    }

    /// Does the folder exist? OpenDAL (at least `fs`) lists a non-existent folder as empty.
    pub async fn check_dir(&self, dir: &str) -> Result<(), Error> {
        match self {
            Store::Dal(_) if dir.is_empty() => Ok(()),
            Store::Dal(op) => op.stat(dir).await.map(|_| ()).map_err(dal_error),
            Store::Mtp(phone) => phone.check_dir(dir).await,
            Store::Sftp(server) => server.check_dir(dir).await,
            Store::Ftp(server) => server.check_dir(dir).await,
        }
    }
}

/// The chunks of a file of `size` bytes passed on as they come, counted: more bytes than `size`,
/// or fewer when they end, is an error at the end of them, so the writer deletes what it wrote
/// (audit 2.23). The second value moves them and must run beside the writer. A size of
/// `NO_TRUE_SIZE` is not checked.
pub(crate) fn sized(name: &str, size: u64, mut chunks: ChunksIn) -> (ChunksIn, impl std::future::Future<Output = ()>) {
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    let name = name.to_string();
    let known = size != NO_TRUE_SIZE;
    let relay = async move {
        let mut got = 0u64;
        while let Some(chunk) = chunks.recv().await {
            let chunk = chunk.and_then(|c| {
                got += c.len() as u64;
                if known && got > size { Err(std::io::Error::other(format!("{name}: longer than expected ({size} bytes)"))) } else { Ok(c) }
            });
            let stop = chunk.is_err();
            // A writer that stopped has its own error.
            if tx.send(chunk).await.is_err() || stop {
                return;
            }
        }
        if known && got != size {
            let _ = tx.send(Err(std::io::Error::other(format!("{name}: {got} bytes arrived of {size}")))).await;
        }
    };
    (rx, relay)
}

/// The size a phone gives for a file of 4 GB or more when it does not tell the true one: MTP
/// has 32 bits for it, mtp-rs asks the true size apart, and a phone that does not answer leaves
/// the largest (audit 27/11 F.11). It says nothing of the file. A file of exactly this size
/// is not checked either.
const NO_TRUE_SIZE: u64 = u32::MAX as u64;

/// What a writer receives: the chunks of `Store::send_chunks`.
pub(crate) type ChunksIn = tokio::sync::mpsc::Receiver<std::io::Result<Bytes>>;

/// `Store::write_chunks` on this computer. The writer is closed before the file is deleted
/// (Windows does not delete an open file). The error of a full disk often comes only when the file
/// is closed: tokio writes in the background, the closing flushes (#90).
async fn write_dal(op: &Operator, path: &str, mut chunks: tokio::sync::mpsc::Receiver<std::io::Result<Bytes>>) -> Result<(), Error> {
    let _permit = gvfs_permit(op, path).await;
    let r = async {
        let mut writer = op.writer(path).await.map_err(dal_error)?;
        while let Some(chunk) = chunks.recv().await {
            let written = match chunk {
                Ok(c) => writer.write(c).await.map_err(dal_error),
                Err(e) => Err(("error-detail", e.to_string())),
            };
            if let Err(e) = written {
                let _ = writer.abort().await;
                return Err(e);
            }
        }
        writer.close().await.map(|_| ()).map_err(dal_error)
    }
    .await;
    if let Err(e) = &r {
        let gone = op.delete(path).await;
        log!("write {path:?} failed ({e:?}), what was written deleted: {gone:?}");
    }
    r
}

#[derive(Clone)]
pub struct Source {
    pub op: Store,
    /// Prefix shown in the address bar: "/", "C:\", "ftp://user@host/".
    pub base: String,
    /// Initial folder.
    pub dir: String,
    /// Image to open straight away, if the address pointed to a file.
    pub start: Option<String>,
    /// A server address without a folder: it opens in the folder the server starts in
    /// (`Loader::home`), which is known only once connected.
    pub home: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use opendal::services;

    /// A walk stops past `MAX_DEPTH` folders below where it started, not at it (#183).
    #[test]
    fn walk_depth_limit() {
        let deep = |n: usize| format!("top/{}", "d/".repeat(n));
        assert!(too_deep("top/", "top/").is_ok());
        assert!(too_deep("top/", &deep(MAX_DEPTH)).is_ok());
        assert_eq!(too_deep("top/", &deep(MAX_DEPTH + 1)), Err(("error-too-deep", deep(MAX_DEPTH + 1))));
    }

    /// Audit 2.24: a hidden file of a save in a folder makes a listing read it once more to tidy
    /// up (`recover`), and again only when that changed something. The new file of a save on
    /// its way (in `SAVING`) is not even looked at; an original that stays hidden (its image is
    /// there) costs the read of the names, not a second listing.
    #[test]
    fn audit_2_24_hidden_file_of_a_save_read_once() {
        let root = std::env::temp_dir().join(format!("eyecansee-2-24-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in ["saving-2-24", "aside-2-24", "cut-2-24"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("saving-2-24/a.jpg"), b"a").unwrap();
        std::fs::write(root.join("saving-2-24/.a.jpg.eyecansee-new"), b"writing").unwrap();
        std::fs::write(root.join("aside-2-24/b.jpg"), b"b").unwrap();
        std::fs::write(root.join("aside-2-24/.b.jpg.eyecansee-old"), b"b old").unwrap();
        std::fs::write(root.join("cut-2-24/.c.jpg.eyecansee-old"), b"c").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&root.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let reads = |dir: &str| {
            LISTINGS.with(|n| n.set(0));
            FOLDERS_READ.with(|n| n.set(0));
            let l = rt.block_on(op.list(dir)).unwrap();
            (l.files.len(), LISTINGS.with(|n| n.get()) + FOLDERS_READ.with(|n| n.get()))
        };
        SAVING.lock().unwrap().insert("saving-2-24/a.jpg".into());
        let saving = reads("saving-2-24/");
        SAVING.lock().unwrap().remove("saving-2-24/a.jpg");
        let aside = reads("aside-2-24/");
        let cut = reads("cut-2-24/");
        // (files, folder reads): a save on its way, one listing; an original left hidden, a
        // listing and its names; an original whose image is missing takes its name back, and
        // only then is the folder read again.
        assert_eq!([saving, aside, cut], [(1, 1), (1, 2), (1, 3)]);
        assert!(root.join("cut-2-24/c.jpg").exists() && root.join("saving-2-24/.a.jpg.eyecansee-new").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Audit 2.30 (Q30): a file of this computer that became shorter while it was read, and a
    /// folder link that is no longer one when a move removes it, are said in the user's language
    /// with the name; they reached the user as "album/a.jpg: file shorter than expected" and "not
    /// a link". The folder stays where it is.
    #[test]
    fn q30_local_errors_said_with_a_name() {
        let dir = std::env::temp_dir().join(format!("eyecansee-q30-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("album/folder")).unwrap();
        // As long as a chunk: the next read, past its end, brings nothing.
        std::fs::write(dir.join("album/a.jpg"), vec![7; CHUNK as usize]).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (tx, _rx) = tokio::sync::mpsc::channel(8);
        let r = rt.block_on(op.send_chunks("album/a.jpg", CHUNK + 100, tx, &AtomicU64::new(0), &AtomicBool::new(false)));
        assert_eq!(r, Err(("error-file-shrank", "a.jpg\u{1}".to_string())));
        assert_eq!(rt.block_on(op.remove_link("album/folder/")), Err(("error-not-a-link", "folder\u{1}".to_string())));
        assert!(dir.join("album/folder").is_dir());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The tests that take what `GONE` holds, one at a time.
    static GONE_TESTS: Mutex<()> = Mutex::new(());

    /// A read of a file that is not there any more is noticed, so the folder gets read again.
    #[test]
    fn gone_noticed() {
        let _one = GONE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        assert!(is_gone(&(NOT_FOUND, "a.jpg".into())));
        assert!(is_gone(&("error-detail", "stale object handle (device re-keyed it; re-list and retry)".into())));
        assert!(!is_gone(&("error-detail", "timeout".into())));
        let dir = std::env::temp_dir().join(format!("eyecansee-gone-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.jpg"), b"x").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let _ = take_gone();
        assert!(rt.block_on(op.read("a.jpg")).is_ok());
        // A name no other test reads: a read of a "b.jpg" missing in another test's folder would
        // put one more in the list and make four.
        let gone = "gone-noticed.jpg";
        assert_eq!(rt.block_on(op.read(gone)).unwrap_err().0, NOT_FOUND);
        assert!(rt.block_on(op.read_range(gone, 0, 1)).is_err());
        assert!(rt.block_on(op.size(gone)).is_err());
        // Only this test's names: other tests running at the same time (the editor's saves) put
        // theirs in the same list, and on Windows one came between (2026-11-14, winvm).
        let mine = || take_gone().into_iter().filter(|p| p == gone).count();
        assert_eq!(mine(), 3);
        assert_eq!(mine(), 0, "taken once");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A name that is not valid UTF-8 is listed with U+FFFD; reading it says the name cannot be
    /// read, not that the file is gone (issue #88). A folder with such a name says the same.
    #[cfg(unix)]
    #[test]
    fn name_not_utf8() {
        use std::os::unix::ffi::OsStrExt;
        let _one = GONE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("eyecansee-not-utf8-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(std::ffi::OsStr::from_bytes(b"dir\xff"))).unwrap();
        std::fs::write(dir.join("a.jpg"), b"x").unwrap();
        std::fs::write(dir.join(std::ffi::OsStr::from_bytes(b"bad\xff\xfe.jpg")), b"x").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let listing = rt.block_on(op.list("")).unwrap();
        let files: Vec<_> = listing.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(files, ["a.jpg", "bad\u{FFFD}\u{FFFD}.jpg"], "still listed, marked");
        assert_eq!(listing.dirs, ["dir\u{FFFD}/"]);
        let _ = take_gone();
        let bad = (BAD_NAME, "bad\u{FFFD}\u{FFFD}.jpg".to_string());
        assert_eq!(rt.block_on(op.read(files[1])).unwrap_err(), bad);
        assert_eq!(rt.block_on(op.read_range(files[1], 0, 1)).unwrap_err(), bad);
        assert_eq!(rt.block_on(op.size(files[1])).unwrap_err(), bad);
        assert!(!take_gone().iter().any(|p| p.contains(char::REPLACEMENT_CHARACTER)), "not taken for a file gone");
        assert_eq!(rt.block_on(op.list("dir\u{FFFD}/")).err(), Some((BAD_NAME, "dir\u{FFFD}".to_string())));
        let arg = dir.join(std::ffi::OsStr::from_bytes(b"bad\xff\xfe.jpg"));
        assert_eq!(open(&arg.to_string_lossy()).err().map(|e| e.0), Some(BAD_NAME), "the same name given to the app");
        assert!(rt.block_on(op.read("nothing.jpg")).is_err());
        assert!(take_gone().contains(&"nothing.jpg".to_string()), "a file really gone is still noticed");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Trash folder, permanent deletion and renaming, on a temporary folder.
    #[test]
    fn delete_and_rename() {
        let dir = std::env::temp_dir().join(format!("eyecansee-delete-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("photos")).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let trash = dir.join("photos").join(TRASH_DIR);
        for _ in 0..2 {
            std::fs::write(dir.join("photos/a.jpg"), b"x").unwrap();
            rt.block_on(op.delete("photos/a.jpg", Deletion::TrashFolder)).unwrap();
        }
        // The second one with the same name gets a prefix instead of replacing the first.
        assert!(!dir.join("photos/a.jpg").exists());
        assert!(trash.join("a.jpg").exists());
        assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 2);
        std::fs::write(dir.join("photos/b.jpg"), b"x").unwrap();
        rt.block_on(op.delete("photos/b.jpg", Deletion::Permanent)).unwrap();
        assert!(!dir.join("photos/b.jpg").exists());
        assert_eq!(std::fs::read_dir(&trash).unwrap().count(), 2);
        // Folders: renamed, never over an existing name, and deleted with what is inside.
        std::fs::create_dir_all(dir.join("photos/sub")).unwrap();
        std::fs::write(dir.join("photos/sub/c.jpg"), b"x").unwrap();
        assert_eq!(rt.block_on(op.rename("photos/sub/", "renamed")).unwrap(), "photos/renamed/");
        assert!(dir.join("photos/renamed/c.jpg").exists());
        std::fs::write(dir.join("photos/d.jpg"), b"x").unwrap();
        assert_eq!(rt.block_on(op.rename("photos/d.jpg", "renamed")).unwrap_err().0, "error-exists");
        rt.block_on(op.delete("photos/renamed/", Deletion::Permanent)).unwrap();
        assert!(!dir.join("photos/renamed").exists());

        // Back from the trash: a taken name is asked about, then kept both or replaced.
        assert!(trash.join("a (2).jpg").exists());
        std::fs::write(dir.join("photos/a.jpg"), b"new").unwrap();
        let t = format!("photos/{TRASH_DIR}/");
        assert_eq!(rt.block_on(op.restore(&format!("{t}a.jpg"), Conflict::Ask)).unwrap_err().0, "error-exists");
        assert_eq!(rt.block_on(op.restore(&format!("{t}a.jpg"), Conflict::KeepBoth)).unwrap(), "photos/a (3).jpg");
        assert_eq!(rt.block_on(op.restore(&format!("{t}a (2).jpg"), Conflict::Ask)).unwrap(), "photos/a (2).jpg");
        // Folders merge: what is only in the trash moves, the same name is kept twice.
        std::fs::create_dir_all(dir.join("photos/f/inner")).unwrap();
        std::fs::write(dir.join("photos/f/x.jpg"), b"1").unwrap();
        rt.block_on(op.delete("photos/f/", Deletion::TrashFolder)).unwrap();
        std::fs::create_dir_all(dir.join("photos/f")).unwrap();
        std::fs::write(dir.join("photos/f/x.jpg"), b"2").unwrap();
        assert_eq!(rt.block_on(op.restore(&format!("{t}f/"), Conflict::Merge)).unwrap(), "photos/f/");
        assert!(dir.join("photos/f/inner").is_dir() && dir.join("photos/f/x (2).jpg").exists());
        assert!(!trash.join("f").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Renaming to a name that differs only in case, on a disk that tells case apart: another
    /// file with that name is never replaced (audit 1.19).
    #[test]
    fn rename_case_not_over_another_file() {
        let dir = std::env::temp_dir().join(format!("eyecansee-rename-case-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.jpg"), b"small").unwrap();
        std::fs::write(dir.join("A.jpg"), b"CAPITAL").unwrap();
        let both = std::fs::read_dir(&dir).unwrap().count() == 2;
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let r = tokio::runtime::Runtime::new().unwrap().block_on(op.rename("a.jpg", "A.jpg"));
        let kept = (std::fs::read(dir.join("a.jpg")), std::fs::read(dir.join("A.jpg")));
        std::fs::remove_dir_all(&dir).unwrap();
        // A disk that does not tell case apart (Windows) made one file of the two: nothing to see.
        if both {
            assert_eq!(r.unwrap_err().0, "error-exists");
            assert_eq!((kept.0.unwrap(), kept.1.unwrap()), (b"small".to_vec(), b"CAPITAL".to_vec()));
        }
    }

    /// In `dir`, on a disk that does not tell case apart: a file and a folder renamed changing
    /// only the case (`IMG_1.JPG` to `img_1.jpg`), refused as "already exists" (audit 1.19).
    fn rename_only_case_in(dir: &std::path::Path) {
        let dir = dir.join(format!("eyecansee-only-case-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Sub")).unwrap();
        std::fs::write(dir.join("IMG_1.JPG"), b"x").unwrap();
        std::fs::write(dir.join("Sub/in.jpg"), b"y").unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let file = rt.block_on(op.rename("IMG_1.JPG", "img_1.jpg"));
        let folder = rt.block_on(op.rename("Sub/", "sub"));
        let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        let contents = (std::fs::read(dir.join("img_1.jpg")).ok(), std::fs::read(dir.join("sub/in.jpg")).ok());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((file, folder), (Ok("img_1.jpg".to_string()), Ok("sub/".to_string())));
        assert_eq!(names, ["img_1.jpg", "sub"], "the new names on the disk");
        assert_eq!(contents, (Some(b"x".to_vec()), Some(b"y".to_vec())));
    }

    /// Windows' own disks do not tell case apart.
    #[cfg(windows)]
    #[test]
    fn rename_only_case_windows() {
        rename_only_case_in(&std::env::temp_dir());
    }

    /// On Linux, in a folder of a disk that does not tell case apart (FAT, exFAT), given by
    /// `EYECANSEE_CASELESS_DIR`: for example an image made with `mkfs.vfat` and mounted.
    #[test]
    #[ignore = "needs a folder on FAT or exFAT: EYECANSEE_CASELESS_DIR"]
    fn rename_only_case_caseless_live() {
        let dir = std::env::var_os("EYECANSEE_CASELESS_DIR").expect("EYECANSEE_CASELESS_DIR: a folder on a FAT or exFAT disk");
        rename_only_case_in(std::path::Path::new(&dir));
    }

    /// Chunks that bring `got` bytes, then end.
    fn chunks_of(got: &[u8]) -> tokio::sync::mpsc::Receiver<std::io::Result<Bytes>> {
        let (tx, rx) = tokio::sync::mpsc::channel(2);
        tx.try_send(Ok(Bytes::copy_from_slice(got))).unwrap();
        rx
    }

    /// Audit 2.23 (a): a file written from chunks that bring fewer or more bytes than its size is
    /// an error, and nothing of it is left: a move would delete the original after a copy taken
    /// for whole. On this computer, a new file and one saved over (`replace::write_file`).
    #[test]
    fn audit_2_23_bytes_written_checked_against_the_size() {
        let dir = std::env::temp_dir().join(format!("eyecansee-sized-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let op = Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        std::fs::write(dir.join("old.jpg"), b"the original").unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let short = rt.block_on(op.write_chunks("short.jpg", 10, chunks_of(b"12345")));
        let long = rt.block_on(op.write_chunks("long.jpg", 3, chunks_of(b"12345")));
        let exact = rt.block_on(op.write_chunks("exact.jpg", 5, chunks_of(b"12345")));
        let over = rt.block_on(crate::replace::write_file(&op, "old.jpg", 10, chunks_of(b"new"), Some(true)));
        let left = |n: &str| std::fs::read(dir.join(n)).ok();
        let (short_left, long_left, exact_left, old) = (left("short.jpg"), left("long.jpg"), left("exact.jpg"), left("old.jpg"));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(short.is_err() && short_left.is_none(), "fewer bytes: {short:?}, left {short_left:?}");
        assert!(long.is_err() && long_left.is_none(), "more bytes: {long:?}, left {long_left:?}");
        assert_eq!((exact, exact_left.as_deref()), (Ok(()), Some(&b"12345"[..])));
        assert!(over.is_err(), "saved over with fewer bytes: {over:?}");
        assert_eq!(old.as_deref(), Some(&b"the original"[..]));
    }

    /// Audit F.11 (27/11): a phone gives a file's size in 32 bits, and one that does not tell the
    /// true size (mtp-rs asks it apart) leaves the largest, 4,294,967,295. A video of 5 GB from it
    /// was stopped at 4 GB, "longer than expected", and the copy broke off. That size tells
    /// nothing: the bytes are not checked against it. More than 4 GiB pass here, one MiB sent
    /// again and again, none of it held.
    #[test]
    fn a_full_32_bit_size_is_not_known() {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let (mut out, relay) = sized("v.mp4", u32::MAX as u64, rx);
        let mib = Bytes::from(vec![0u8; 1 << 20]);
        let feed = async move {
            for _ in 0..4097 {
                if tx.send(Ok(mib.clone())).await.is_err() {
                    break;
                }
            }
        };
        let read = async {
            let (mut got, mut errors) = (0u64, Vec::new());
            while let Some(chunk) = out.recv().await {
                match chunk {
                    Ok(c) => got += c.len() as u64,
                    Err(e) => errors.push(e.to_string()),
                }
            }
            (got, errors)
        };
        let ((), (), (got, errors)) = tokio::runtime::Runtime::new().unwrap().block_on(async { tokio::join!(feed, relay, read) });
        assert!(errors.is_empty(), "{errors:?} after {got} bytes");
        assert_eq!(got, 4097 << 20);
    }
}
