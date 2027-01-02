//! The methods of `Store`: every request to a place, this computer's disk, a share of the
//! network, a phone or a server, goes through them.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use bytes::Bytes;

use super::grown::Span;
use super::*;
use crate::paste_stop::unless_cancelled;

tokio::task_local! {
    /// This task gives an item its name back (`given_back`).
    static GIVEN_BACK: ();
}

/// `ask`, which waits for a disk of this computer, off the threads of the runtime: on a stick or a share that does not
/// answer it held one of them, and with it the other work. An error: it panicked, or the program is closing.
pub(crate) async fn off<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> Result<T, Error> {
    tokio::task::spawn_blocking(ask).await.map_err(|e| ("error-detail", e.to_string()))
}

/// `work`, which gives an item of this computer the name it had after a failure: its renames
/// (`Store::rename`) are waited for in any folder (`local::rename_back`).
pub(crate) async fn given_back<T>(work: impl Future<Output = T>) -> T {
    GIVEN_BACK.scope((), work).await
}

impl Store {
    /// The place `path` is on, for `place_watch`: a phone, a server, or a share of the network of
    /// this computer (`place_watch::share_of`); `None` for this computer's own disk.
    pub fn place(&self, path: &str) -> Option<String> {
        match self {
            Store::Dal(op) if op.info().scheme() == "fs" => crate::place_watch::share_of(&local::local_path(op, path)),
            Store::Dal(op) => Some(format!("{}://{}{}", op.info().scheme(), op.info().name(), op.info().root())),
            Store::Mtp(phone) => Some(format!("phone {:p}", Arc::as_ptr(phone))),
            Store::Sftp(server) => Some(format!("sftp {:p}", Arc::as_ptr(server))),
            Store::Ftp(server) => Some(format!("ftp {:p}", Arc::as_ptr(server))),
        }
    }

    /// A read's result, with a file gone noticed (`GONE`), and a local name that cannot be read
    /// (`bad_name`) or a disk unplugged (`stick::unread`) said as such. Not one being saved over while
    /// it was read (`saves`), nor one EyeCanSee itself has just deleted on a phone
    /// (`Phone::just_gone`).
    async fn noticed<T>(&self, r: Result<T, Error>, path: &str, saves: &crate::save_lock::Watch) -> Result<T, Error> {
        match crate::stick::unread(self, path, r).await {
            Err((NOT_FOUND, _)) if matches!(self, Store::Dal(op) if bad_name(op, path)) => Err((BAD_NAME, name(path).to_string())),
            Err(e) if is_gone(&e) && !saves.saw(self, path) && !matches!(self, Store::Mtp(phone) if phone.just_gone(path)) => {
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

    /// `local_file` to read it: `None` also for one that is not a file (`local::not_a_file`), which
    /// so is read through `read`, `read_range` or a copy, and fails there with "Cannot open".
    pub fn local_to_read(&self, path: &str) -> Option<PathBuf> {
        self.local_file(path).filter(|f| !local::not_a_file(f))
    }

    /// Where a path really leads, links resolved, to tell the same file or folder reached by two
    /// paths: on this computer and on SFTP servers; `None` where it is not known or not needed.
    /// Written as the paths of the source (without the final "/"), so a path that goes through
    /// no link is its own real path.
    pub async fn real_path(&self, path: &str) -> Option<String> {
        self.real_path_asked(path).await.ok().flatten()
    }

    /// `real_path`, with the error where it was asked and not answered (B1C, 19/12: on SFTP the
    /// end of a move does not go on without it).
    pub async fn real_path_asked(&self, path: &str) -> Result<Option<String>, Error> {
        match self {
            Store::Dal(op) if op.info().scheme() == "fs" => {
                let (root, path) = (PathBuf::from(op.info().root()), local_path(op, path));
                let both = off(move || Ok::<_, std::io::Error>((root.canonicalize()?, path.canonicalize()?))).await?;
                let (root, real) = both.map_err(|e| ("error-detail", e.to_string()))?;
                let real = real.strip_prefix(&root).unwrap_or(&real);
                Ok(Some(real.iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>().join("/")))
            }
            Store::Sftp(server) => server.real_path(path).await.map(|p| Some(p.trim_start_matches('/').to_string())),
            _ => Ok(None),
        }
    }

    /// Whether `path` (a folder: "/" at its end) is a link, where that is known: this computer and
    /// SFTP (16/12, FTL). Not FTP, which may show a link as a folder (`ftp::Teller`),
    /// nor a phone, which has none. On SFTP one that cannot be read is an error (B1 of 18/12); one
    /// not there is no link. On this computer one that cannot be read is no link, as before
    /// (Piero, 19/12: the move on this computer stays as it was).
    pub async fn is_link(&self, path: &str) -> Result<bool, Error> {
        let link = path.trim_end_matches('/');
        let r = match self {
            Store::Dal(op) if op.info().scheme() == "fs" => {
                let link = local_path(op, link);
                off(move || link.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink())).await
            }
            Store::Sftp(server) => server.is_link(link).await,
            _ => Ok(false),
        };
        match r {
            Err((NOT_FOUND, _)) => Ok(false),
            r => r,
        }
    }

    /// Whether the folder or file `path` is a link the last listing of its folder showed: on FTP only,
    /// where a listing tells links but no real path (Duplicates, 16/12, FTL).
    pub fn is_known_link(&self, path: &str) -> bool {
        matches!(self, Store::Ftp(server) if server.is_known_link(path))
    }

    /// What tells a file or folder from any other, whatever path it is reached by (a link): its
    /// real path where known (`real_path`); on FTP the `unique` of MLST (16/12, FTL).
    pub async fn identity(&self, path: &str) -> Option<String> {
        match self {
            Store::Ftp(server) => server.unique(path).await.map(|u| format!("ftp unique {u}")),
            _ => self.real_path(path).await,
        }
    }

    /// Images and folders of `dir`, after tidying up what an interrupted "Save" left there. One
    /// read while a file of it was being saved over, and was not there for a moment, is read again
    /// once that save has ended (SALVGR).
    pub async fn list(&self, dir: &str) -> Result<Listing, Error> {
        // Told by the reading that gave them up, whichever is the one kept.
        let mut cut_short = Vec::new();
        // Each time for another save: a few, never for ever.
        for _ in 0..5 {
            let saves = crate::save_lock::watch();
            // On the heap: held in the futures of all that lists, it is too much for a thread's stack.
            let mut listing = Box::pin(self.list_tidied(dir, &mut cut_short)).await?;
            // Out of `watched`: waiting for a save is no silence of the place.
            if !Box::pin(saves.read_too_soon(self, dir, &listing)).await {
                listing.cut_short = cut_short;
                return Ok(listing);
            }
        }
        let mut listing = Box::pin(self.list_tidied(dir, &mut cut_short)).await?;
        listing.cut_short = cut_short;
        Ok(listing)
    }

    async fn list_tidied(&self, dir: &str, cut_short: &mut Vec<String>) -> Result<Listing, Error> {
        crate::place_watch::watched(self.place(dir), async {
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
            let mut listing = self.list_aside(dir).await?;
            // The hidden files of a save on its way are left as they are: no need to read the names.
            let waiting: Vec<File> = listing.leftovers.iter().filter(|f| !crate::trash::being_saved(self, dir, f)).cloned().collect();
            let empties = self.deletions_left(dir, &listing.files).await;
            if !waiting.is_empty() && self.recover(dir, &waiting, cut_short).await || empties {
                listing = self.list_aside(dir).await?;
            }
            if !listing.trashed.is_empty() {
                listing.trash.get_or_insert_with(|| format!("{dir}{TRASH_DIR}/"));
            } else if let Some(trash) = &listing.trash
                && self.names(trash).await.is_ok_and(|n| n.is_empty())
            {
                listing.trash = None; // a trash folder left empty: no strip for it
            }
            Ok(listing)
        })
        .await
    }

    /// `list_once`, with the originals this process left aside in `dir` that the listing does not
    /// show but are there (`unlisted_aside`, D14 of 16/12) among its hidden files; the others
    /// forgotten (`seen_aside`).
    async fn list_aside(&self, dir: &str) -> Result<Listing, Error> {
        let mut listing = self.list_once(dir).await?;
        let unlisted = self.unlisted_aside(dir, &listing.leftovers).await;
        listing.leftovers.extend(unlisted);
        self.seen_aside(dir, &listing.leftovers);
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

    /// A second name `to` (free) for a local file, or a copy of it (`local::link_or_copy`).
    pub async fn link_or_copy(&self, from: &str, to: &str) -> Result<(), Error> {
        crate::place_watch::watched(self.place(from), async {
            let Store::Dal(op) = self else { return Err(("error-detail", from.to_string())) };
            let hidden = local_path(op, &crate::trash::copy_name(from));
            let (from, to) = (local_path(op, from), local_path(op, to));
            tokio::task::spawn_blocking(move || local::link_or_copy(&from, &to, &hidden)).await.map_err(|e| ("error-detail", e.to_string()))?.map_err(|e| ("error-detail", e.to_string()))
        })
        .await
    }

    pub async fn read(&self, path: &str) -> Result<Vec<u8>, Error> {
        let saves = crate::save_lock::watch();
        crate::place_watch::watched(self.place(path), async {
            let r = match self {
                Store::Dal(op) => {
                    let _permit = gvfs_permit(op, path).await;
                    match a_file(op, path).await {
                        Ok(()) => read_told(op, path, ..).await,
                        Err(e) => Err(e),
                    }
                }
                Store::Mtp(phone) => phone.read(path).await,
                Store::Sftp(server) => server.read(path).await,
                Store::Ftp(server) => server.read(path).await,
            };
            #[cfg(test)]
            counted(&r);
            self.noticed(r, path, &saves).await
        })
        .await
    }

    /// `len` bytes from `offset`: videos are read a piece at a time (`mpv::Reader`).
    pub async fn read_range(&self, path: &str, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
        let saves = crate::save_lock::watch();
        crate::place_watch::watched(self.place(path), async {
            #[cfg(test)]
            if tests::NEVER_READ.lock().unwrap().iter().any(|p| p == path) {
                std::future::pending::<()>().await;
            }
            let r = match self {
                Store::Dal(op) => {
                    let _permit = gvfs_permit(op, path).await;
                    match a_file(op, path).await {
                        Ok(()) => read_told(op, path, offset..offset + len).await,
                        Err(e) => Err(e),
                    }
                }
                Store::Mtp(phone) => phone.read_range(path, offset, len as u32).await,
                Store::Sftp(server) => server.read_range(path, offset, len).await,
                Store::Ftp(server) => server.read_range(path, offset, len).await,
            };
            #[cfg(test)]
            counted(&r);
            self.noticed(r, path, &saves).await
        })
        .await
    }

    /// Names of everything in a folder, of any type, hidden ones too (folders without the "/").
    pub async fn names(&self, dir: &str) -> Result<HashSet<String>, Error> {
        crate::place_watch::watched(self.place(dir), async {
            #[cfg(test)]
            FOLDERS_READ.with(|n| n.set(n.get() + 1));
            match self {
                Store::Dal(op) => Ok(local_items(op, dir).await?.into_iter().map(|i| i.1).collect()),
                Store::Mtp(phone) => phone.names(dir).await,
                Store::Sftp(server) => server.names(dir).await,
                Store::Ftp(server) => server.names(dir).await,
            }
        })
        .await
    }

    /// Names of everything in a folder, of any type, each with whether it is a folder: one
    /// listing, where asking `is_dir` of each name was one more per name, on a phone a listing
    /// of the whole folder (audit 2.25).
    pub async fn entries(&self, dir: &str) -> Result<Vec<(String, bool)>, Error> {
        crate::place_watch::watched(self.place(dir), async {
            #[cfg(test)]
            FOLDERS_READ.with(|n| n.set(n.get() + 1));
            match self {
                Store::Dal(op) => Ok(local_items(op, dir).await?.into_iter().map(|i| (i.1, i.2)).collect()),
                Store::Mtp(phone) => phone.kinds(dir).await,
                Store::Sftp(server) => server.kinds(dir).await,
                Store::Ftp(server) => server.kinds(dir).await,
            }
        })
        .await
    }

    /// Moves a file or folder (path ending in "/") into `to_dir`, created if missing, with the
    /// name `new_name`; returns the new path. The name must be free (`free_name`), except on this
    /// computer, where a file there is replaced (`local::rename`).
    pub async fn move_into(&self, path: &str, to_dir: &str, new_name: &str) -> Result<String, Error> {
        #[cfg(test)]
        crate::aside_back::tests::before_a_step();
        crate::place_watch::watched(self.place(path), async {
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
                        fat_names::create_dirs(&dir)?;
                        local::rename(&from, &dest)
                    })
                    .await
                    .map_err(|e| ("error-detail", e.to_string()))?
                    .map_err(|e| ("error-detail", e.to_string()))?;
                }
                // Only the tests' stores (OpenDAL's memory) come here: the program opens `fs` only.
                Store::Dal(_) if path.ends_with('/') => return Err(("error-detail", path.to_string())),
                Store::Dal(op) => {
                    dal::create_dir(op, to_dir).await?;
                    dal::rename(op, path, &to).await?;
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
        })
        .await
    }

    /// Paths of everything in a folder, of any type (folders ending in "/").
    pub async fn children(&self, dir: &str) -> Result<Vec<String>, Error> {
        crate::place_watch::watched(self.place(dir), async {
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
        })
        .await
    }

    pub(crate) async fn is_dir(&self, dir: &str) -> bool {
        #[cfg(test)]
        DIRS_ASKED.with(|n| n.set(n.get() + 1));
        crate::place_watch::watched(self.place(dir), async {
            Ok::<bool, Error>(match self {
                Store::Dal(op) => dal::is_folder(op, dir).await.unwrap_or(false),
                Store::Mtp(phone) => phone.check_dir(dir).await.is_ok(),
                Store::Sftp(server) => server.is_dir(dir).await,
                Store::Ftp(server) => server.is_dir(dir).await,
            })
        })
        .await
        .unwrap_or(false)
    }

    /// Renames an image or a folder (path ending in "/") in its folder; returns the new path.
    /// Never over an existing item; on a local disk that does not tell case apart, a new name that
    /// differs only in case is the item itself (`local::rename_new`); on a phone or a server it
    /// goes through a free name (`rename_capitals`).
    pub async fn rename(&self, path: &str, new_name: &str) -> Result<String, Error> {
        #[cfg(test)]
        crate::aside_back::tests::before_a_step();
        let own = name(path);
        if own != new_name && same_name(own, new_name) && !matches!(self, Store::Dal(_)) {
            return self.rename_capitals(path, new_name).await;
        }
        crate::place_watch::watched(self.place(path), async {
            crate::open_copy::forget(self, path);
            crate::open_copy::forget(self, &format!("{}{new_name}", parent(path)));
            let slash = if path.ends_with('/') { "/" } else { "" };
            let to = format!("{}{new_name}{slash}", parent(path));
            match self {
                // Local and gvfs: by hand, folders too (OpenDAL renames files only).
                Store::Dal(op) if op.info().scheme() == "fs" => {
                    let (from, dest) = (local_path(op, path), local_path(op, &to));
                    let back = GIVEN_BACK.try_with(|()| ()).is_ok();
                    tokio::task::spawn_blocking(move || local::rename_new(&from, &dest, back))
                    .await
                    .map_err(|e| ("error-detail", e.to_string()))??;
                }
                // Only the tests' stores (OpenDAL's memory) come here: the program opens `fs` only.
                Store::Dal(_) if path.ends_with('/') => return Err(("error-detail", path.to_string())),
                Store::Dal(op) => {
                    if dal::is_folder(op, &to).await.is_ok() {
                        return Err(("error-exists", to));
                    }
                    dal::rename(op, path, &to).await?;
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
        })
        .await
    }

    /// `rename` of the capitals only (`a.jpg` to `A.JPG`) on a phone or a server (#434), as
    /// `local::rename_new` on this computer: through a hidden free name, since where capitals do
    /// not count (a Windows server, Android's storage) the new name finds the item itself, and a
    /// rename straight to it is refused as "already exists" (SFTP) or may do nothing
    /// [Inference: Linux, asked to rename onto the same file, does nothing]. Where they count and
    /// another item has the new name, the second step refuses it. A second step that fails gives
    /// the item its name back (Piero, 11/12); if that fails too, it stays under the hidden name,
    /// and the error says so, with that name (`fault::RENAME_LEFT`).
    async fn rename_capitals(&self, path: &str, new_name: &str) -> Result<String, Error> {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
        let step = Box::pin(self.rename(path, &format!(".eyecansee-rename-{}-{nanos}", std::process::id()))).await?;
        match Box::pin(self.rename(&step, new_name)).await {
            Ok(to) => Ok(to),
            Err(e) => {
                let back = Box::pin(self.rename(&step, name(path))).await;
                log!("rename {path:?} to {new_name:?}: {e:?}; its name back: {back:?}");
                match back {
                    Ok(_) => Err(e),
                    Err(_) => Err((if path.ends_with('/') { crate::fault::RENAME_LEFT_FOLDER } else { crate::fault::RENAME_LEFT }, format!("{}\u{1}", name(&step)))),
                }
            }
        }
    }

    pub async fn size(&self, path: &str) -> Result<u64, Error> {
        self.size_and_date(path).await.map(|(size, _)| size)
    }

    /// The size of a file and its date, written as its listing does (`File::modified`), in the one
    /// answer the size takes: empty where there is none, and of an FTP server, whose SIZE tells
    /// no date (`listed_date`).
    pub(crate) async fn size_and_date(&self, path: &str) -> Result<(u64, String), Error> {
        let saves = crate::save_lock::watch();
        crate::place_watch::watched(self.place(path), async {
            let r = match self {
                Store::Dal(op) => match a_file(op, path).await {
                    Ok(()) => dal::size_and_date(op, path).await,
                    Err(e) => Err(e),
                },
                Store::Mtp(phone) => phone.size_and_date_of(path).await,
                Store::Sftp(server) => server.size_and_date(path).await,
                Store::Ftp(server) => server.size(path).await.map(|size| (size, String::new())),
            };
            self.noticed(r, path, &saves).await
        })
        .await
    }

    /// Everything below a folder, hidden items and EyeCanSee's trash folders too (a copy leaves
    /// them out, a move takes them along: `transfer::place`), folders before what they contain:
    /// path and size (folders end in "/", size 0). A link out of the folder is left out and named
    /// (`Progress::links_skipped`), as on the servers.
    /// `counted` grows as items are found, for the progress window.
    pub async fn walk(&self, dir: &str, p: &crate::transfer::Progress) -> Result<Vec<(String, u64)>, Error> {
        match self {
            Store::Dal(op) => {
                *p.current.lock().unwrap() = dir.to_string();
                let (mut found, mut todo, mut seen) = (Vec::new(), vec![dir.to_string()], HashSet::new());
                let (op_top, dir_top) = (op.clone(), dir.to_string());
                let top = tokio::task::spawn_blocking(move || local::walked_key(&local_path(&op_top, &dir_top))).await.map_err(|e| ("error-detail", e.to_string()))?;
                let first = dir;
                while let Some(dir) = todo.pop() {
                    // A server seen through gvfs may tell of folders without an end; a disk does not.
                    if fs_gvfs(op, &dir) {
                        super::too_deep(first, &dir)?;
                    }
                    // Links to folders are followed, but a folder already walked (a link to a
                    // folder above) is not walked again.
                    if !seen.insert(local::walked_key(&local_path(op, &dir))) {
                        continue;
                    }
                    for (path, _, is_dir, size, modified, _, out) in unless_cancelled(&p.cancel, local::items_within(op, &dir, &top)).await? {
                        if p.cancel.load(Ordering::Relaxed) {
                            return Err(("error-cancelled", String::new()));
                        }
                        if out {
                            log!("copy: {path:?} left out, a link out of the folder copied");
                            p.links_skipped.lock().unwrap().push(path.trim_end_matches('/').to_string());
                            p.links_out.store(true, Ordering::Relaxed);
                            continue;
                        }
                        if is_dir {
                            todo.push(path.clone());
                        } else if fs_gvfs(op, &path) {
                            p.dates.saw(&path, &modified);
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
            Store::Sftp(server) => unless_cancelled(&p.cancel, server.walk(dir, p)).await,
            Store::Ftp(server) => unless_cancelled(&p.cancel, server.walk(dir, p)).await,
        }
    }

    /// Creates a folder whose parent exists; nothing if it is already there.
    pub async fn create_dir(&self, dir: &str) -> Result<(), Error> {
        crate::place_watch::watched(self.place(dir), async {
            match self {
                Store::Dal(op) => {
                    let _permit = gvfs_permit(op, dir).await;
                    dal::create_dir(op, dir).await
                }
                Store::Mtp(phone) => phone.create_dir(dir).await,
                Store::Sftp(server) => server.create_dir(dir).await,
                Store::Ftp(server) => server.create_dir(dir).await,
            }
        })
        .await
    }

    /// Removes the folder `dir` if it is empty, never what it holds: a move deletes only what it
    /// copied (#194), an emptied trash goes (audit 6/12, F.2). This computer, its network folders
    /// and the servers refuse a folder that is not empty, in one step; a phone deletes a folder
    /// whole, so there it is set aside first and looked into (`mtp/remove.rs`, 16/12 D18).
    pub async fn remove_empty_dir(&self, dir: &str) -> Result<(), Error> {
        crate::place_watch::watched(self.place(dir), async {
            match self {
                Store::Dal(op) if op.info().scheme() == "fs" => {
                    let full = local_path(op, dir);
                    let going = super::fat_names::going();
                    tokio::task::spawn_blocking(move || {
                        going.delete(&full, false).unwrap_or_else(|| match std::fs::remove_dir(&full) {
                            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                            r => r,
                        })
                    })
                    .await
                    .map_err(|e| ("error-detail", e.to_string()))?
                    .map_err(|e| ("error-detail", e.to_string()))
                }
                Store::Dal(op) => dal::remove_dir(op, dir).await,
                Store::Mtp(phone) => phone.remove_empty_dir(dir).await,
                Store::Sftp(server) => server.remove_dir(dir).await,
                Store::Ftp(server) => server.remove_dir(dir).await,
            }
        })
        .await
    }

    /// Removes the link to a folder `path` itself, never what it leads to: one a move copied
    /// through (`walk` follows them on this computer and on SFTP), #194.
    pub async fn remove_link(&self, path: &str) -> Result<(), Error> {
        crate::place_watch::watched(self.place(path), async {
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
        })
        .await
    }

    /// Reads a file of `size` bytes in chunks into `out`, adding them to `done`; stops with
    /// `error-cancelled` when `cancel` is set. An error also goes into `out`, so the writer
    /// knows the file is incomplete.
    pub async fn send_chunks(&self, path: &str, size: u64, out: Chunks, done: &AtomicU64, cancel: &AtomicBool) -> Result<(), Error> {
        self.send_sized(path, (size, false), out, done, cancel).await
    }

    /// `send_chunks`; `whole`: with an error at the end of a file longer than `size` (`grown`).
    pub(super) async fn send_sized(&self, path: &str, (size, whole): (u64, bool), out: Chunks, done: &AtomicU64, cancel: &AtomicBool) -> Result<(), Error> {
        let saves = crate::save_lock::watch();
        crate::place_watch::watched_counting(self.place(path), done, async {
            crate::open_copy::forget(self, path);
            // Also what a phone on Windows answers after a stale handle (the whole copy of a video).
            let r = self.noticed(self.send(path, (size, whole), &out, done, cancel).await, path, &saves).await;
            if let Err((_, detail)) = &r {
                let _ = out.send(Err(std::io::Error::other(detail.clone()))).await;
            }
            r
        })
        .await
    }

    async fn send(&self, path: &str, (size, whole): (u64, bool), out: &Chunks, done: &AtomicU64, cancel: &AtomicBool) -> Result<(), Error> {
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
                a_file(op, path).await?;
                let reader = dal::reader(op, path).await?;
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
                    #[cfg(test)]
                    if at >= 2 * CHUNK && at < size {
                        half_way().await;
                    }
                }
                if whole && dal::size(op, path).await.is_ok_and(|now| now > size) {
                    return Err(super::grown::grew(path));
                }
            }
            Store::Sftp(server) => server.send(path, Span { from: 0, size, whole }, CHUNK, cancel, push).await?,
            Store::Ftp(server) => server.send(path, Span { from: 0, size, whole }, CHUNK, cancel, push).await?,
            Store::Mtp(phone) => {
                let mut download = phone.download(path).await?;
                if whole && super::grown::more(download.size(), size) {
                    phone.stop_download(&mut download).await;
                    return Err(super::grown::grew(path));
                }
                if whole && super::grown::less(download.size(), size) {
                    phone.stop_download(&mut download).await;
                    return Err(super::grown::shrank(path));
                }
                #[cfg(test)]
                let mut at = 0;
                while let Some(chunk) = phone.next_chunk(&mut download).await {
                    let chunk = chunk?;
                    #[cfg(test)]
                    {
                        at += chunk.len() as u64;
                    }
                    if let Err(e) = push(chunk).await {
                        phone.stop_download(&mut download).await;
                        return Err(e);
                    }
                    #[cfg(test)]
                    if at >= 2 * CHUNK && at < size {
                        half_way().await;
                    }
                }
                drop(download);
                // It ends where the file did as it began: asked again, one request per file.
                if whole && phone.size(path).await.is_ok_and(|now| super::grown::more(now, size)) {
                    return Err(super::grown::grew(path));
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
    /// `modified`: the date a phone (`Phone::upload`) or a server that takes one gives the file, whole by then;
    /// not used on this computer.
    /// What a server takes meanwhile is an answer of its place (`place_watch::writing`, 16/12 D2).
    pub(crate) async fn write_chunks_as(&self, path: &str, size: u64, chunks: tokio::sync::mpsc::Receiver<std::io::Result<Bytes>>, new: bool, modified: Option<std::time::SystemTime>) -> Result<(), Error> {
        crate::open_copy::forget(self, path);
        let counted = |chunks| sized(name(path), size, chunks);
        crate::place_watch::writing(self.place(path), async move {
            match self {
                Store::Dal(op) => {
                    let (chunks, relay) = counted(chunks);
                    tokio::join!(write_dal(op, path, chunks), relay).0
                }
                Store::Sftp(server) => {
                    let (chunks, relay) = counted(chunks);
                    tokio::join!(server.write_chunks(path, chunks, new, modified), relay).0
                }
                Store::Ftp(server) => {
                    let (chunks, relay) = counted(chunks);
                    tokio::join!(server.write_chunks(path, chunks, new), relay).0?;
                    if let Some(date) = modified {
                        server.set_date(path, date).await;
                    }
                    Ok(())
                }
                Store::Mtp(phone) => {
                    let stream = Box::pin(futures_util::stream::unfold(chunks, |mut c| async { c.recv().await.map(|x| (x, c)) }));
                    match new {
                        true => phone.upload_new(path, size, modified, stream).await,
                        false => phone.upload(path, size, modified, stream).await,
                    }
                }
            }
        })
        .await
    }

    /// Whether the item at `path` (a folder's ending in "/") is there, asked of itself, not looked
    /// for among the names of its folder as `exists` does: an FTP server may leave the hidden
    /// names out of its listings (vsftpd, `force_dot_files` off by default: D14 of 16/12). A
    /// folder by entering it, a file by its size. An answer that does not come counts as no.
    pub(crate) async fn there(&self, path: &str) -> bool {
        if path.ends_with('/') { self.is_dir(path).await } else { self.size(path).await.is_ok() }
    }

    /// Whether `path`, which the listing of its folder does not show, is there all the same: asked
    /// (`there`) on FTP only, the one whose listings may leave names out (#459).
    pub(crate) async fn unlisted(&self, path: &str) -> bool {
        matches!(self, Store::Ftp(_)) && self.there(path).await
    }

    /// Is there an item named `path`? An answer that does not come counts as no.
    pub async fn exists(&self, path: &str) -> bool {
        crate::place_watch::watched(self.place(path), async {
            Ok::<bool, Error>(match self {
                Store::Dal(op) => dal::is_folder(op, path).await.is_ok(),
                Store::Mtp(phone) => phone.exists(path).await,
                Store::Sftp(server) => server.exists(path).await,
                Store::Ftp(server) => server.exists(path).await,
            })
        })
        .await
        .unwrap_or(false)
    }

    /// Does the folder exist? OpenDAL (at least `fs`) lists a non-existent folder as empty.
    pub async fn check_dir(&self, dir: &str) -> Result<(), Error> {
        crate::place_watch::watched(self.place(dir), async {
            match self {
                // The top of a share of this computer (`\\nas\Media\`) asked too: on a NAS switched
                // off it answered at once, and the place was never left there (P96W, 10/12).
                Store::Dal(op) if dir.is_empty() && op.info().scheme() == "fs" => {
                    let top = super::local::local_path(op, dir);
                    tokio::task::spawn_blocking(move || std::fs::metadata(top)).await.map_err(|e| ("error-detail", e.to_string()))?.map(|_| ()).map_err(|e| ("error-detail", e.to_string()))
                }
                Store::Dal(_) if dir.is_empty() => Ok(()),
                Store::Dal(op) => dal::is_folder(op, dir).await.map(drop),
                Store::Mtp(phone) => phone.check_dir(dir).await,
                Store::Sftp(server) => server.check_dir(dir).await,
                Store::Ftp(server) => server.check_dir(dir).await,
            }
        })
        .await
    }
}

/// "Cannot open" `path` of this computer's disks when it is not a file (`local::not_a_file`): read,
/// a link to `/dev/zero` never ended and a FIFO waited for ever (audit 16/12, D1).
async fn a_file(op: &opendal::Operator, path: &str) -> Result<(), Error> {
    if op.info().scheme() != "fs" {
        return Ok(());
    }
    let file = local_path(op, path);
    match tokio::task::spawn_blocking(move || local::not_a_file(&file)).await {
        Ok(true) => Err(("error-path", name(path).to_string())),
        _ => Ok(()),
    }
}

/// `range` of the file `path`, read as `Operator::read` reads it, a piece at a time (2 MiB on a
/// share), each piece told to `place_watch::arrived`: a share slow that goes on sending answers
/// (audit 15/12 T.1).
async fn read_told(op: &opendal::Operator, path: &str, range: impl Into<opendal::BytesRange>) -> Result<Vec<u8>, Error> {
    use futures_util::TryStreamExt;
    let mut stream = dal::reader(op, path).await?.into_stream(range).await.map_err(dal_error)?;
    let mut pieces = Vec::new();
    while let Some(piece) = stream.try_next().await.map_err(dal_error)? {
        crate::place_watch::arrived(piece.len() as u64);
        pieces.push(piece);
    }
    Ok(pieces.into_iter().flatten().collect::<opendal::Buffer>().to_vec())
}

#[cfg(test)]
pub(crate) mod tests {
    #[cfg(target_os = "linux")]
    use std::path::Path;
    #[cfg(target_os = "linux")]
    use std::sync::atomic::{AtomicBool, AtomicU64};

    use opendal::{Operator, services};

    /// Paths whose `read_range` never ends: a read that does not end, for a test.
    pub(crate) static NEVER_READ: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    /// Audit 15/12 T.1: a file of a share read whole, or a range of it, a piece at a time, tells
    /// every byte that came (`place_watch::arrived`), so that a share slow that goes on sending is
    /// answering. Over 2 MiB, more than one piece.
    #[test]
    fn a_read_tells_what_came() {
        let dir = std::env::temp_dir().join(format!("eyecansee-read-told-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data: Vec<u8> = (0..5_000_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(dir.join("a.bin"), &data).unwrap();
        let op = Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (whole, got) = rt.block_on(crate::place_watch::tests::counted(super::read_told(&op, "a.bin", ..)));
        assert!(whole.unwrap() == data && got == data.len() as u64, "whole: {got} bytes told");
        let (part, got) = rt.block_on(crate::place_watch::tests::counted(super::read_told(&op, "a.bin", 1_000..3_000_000)));
        assert!(part.unwrap() == data[1_000..3_000_000] && got == 2_999_000, "range: {got} bytes told");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// In `dir`, `zero.jpg`, a link to `/dev/zero` (a device that never ends), and `fifo.jpg`, a
    /// FIFO nobody writes into (opened for reading, it waits for a writer): what a folder from
    /// elsewhere can hold, named as pictures (audit 16/12, D1).
    #[cfg(target_os = "linux")]
    pub(crate) fn not_files(dir: &Path) {
        std::os::unix::fs::symlink("/dev/zero", dir.join("zero.jpg")).unwrap();
        assert!(std::process::Command::new("mkfifo").arg(dir.join("fifo.jpg")).status().unwrap().success(), "the FIFO");
    }

    /// Lets go of a read waiting on the FIFO `fifo` (a writer opened and closed: the read ends),
    /// then of the runtime `rt`, without waiting for its threads.
    #[cfg(target_os = "linux")]
    pub(crate) fn let_go(fifo: &Path, rt: tokio::runtime::Runtime) {
        use std::os::unix::fs::OpenOptionsExt;
        let _ = std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(fifo);
        rt.shutdown_background();
    }

    /// What `f`, expected to end at once, gave; `None` when it goes on: past a wide limit, or once
    /// this process holds 4 GiB more, as with `/dev/zero`, which would fill the memory long before.
    #[cfg(target_os = "linux")]
    pub(crate) async fn ended<F: Future>(f: F) -> Option<F::Output> {
        let held = || {
            let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
            status.lines().find_map(|l| l.strip_prefix("VmRSS:")?.trim().strip_suffix(" kB")?.parse::<u64>().ok()).unwrap_or(0) >> 20
        };
        let (before, wait) = (held(), crate::test_wait::Wait::new());
        tokio::pin!(f);
        loop {
            tokio::select! {
                biased;
                r = &mut f => return Some(r),
                () = tokio::time::sleep(std::time::Duration::from_millis(20)) => {}
            }
            if wait.over() || held() >= before + 4 {
                return None;
            }
        }
    }

    /// Audit 16/12, D1: on this computer a link to `/dev/zero` or a FIFO named as a picture is
    /// not read as a file, by a read whole, a range, its size or a copy: each ends at once with
    /// "Cannot open". Read, `/dev/zero` never ended and filled the memory; the FIFO waited for
    /// ever. Each is left when it goes on (`ended`).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_device_or_a_fifo_is_not_read_as_a_file() {
        let dir = std::env::temp_dir().join(format!("eyecansee-not-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        not_files(&dir);
        let op = super::Store::Dal(Operator::new(services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        // What went wrong, said after the runtime is let go: a panic inside it would wait for
        // the read held by the FIFO.
        let wrong = |what: String, r: Option<Result<(), super::Error>>| match r {
            Some(Err(("error-path", _))) => None,
            Some(Err((id, detail))) => Some(format!("{what}: {id} {detail}")),
            Some(Ok(())) => Some(format!("{what}: read as a file")),
            None => Some(format!("{what}: did not end")),
        };
        let wrongs = rt.block_on(async {
            let mut wrongs = Vec::new();
            for name in ["zero.jpg", "fifo.jpg"] {
                wrongs.push(wrong(format!("{name}, whole"), ended(async { op.read(name).await.map(drop) }).await));
                wrongs.push(wrong(format!("{name}, range"), ended(async { op.read_range(name, 0, 64 << 20).await.map(drop) }).await));
                wrongs.push(wrong(format!("{name}, size"), ended(async { op.size(name).await.map(drop) }).await));
                // As a copy reads it: the size of its listing, 0.
                let (tx, mut rx) = tokio::sync::mpsc::channel(4);
                let drain = tokio::spawn(async move { while rx.recv().await.is_some() {} });
                let (done, cancel) = (AtomicU64::new(0), AtomicBool::new(false));
                wrongs.push(wrong(format!("{name}, copy"), ended(op.send_chunks(name, 0, tx, &done, &cancel)).await));
                drain.abort();
            }
            wrongs.into_iter().flatten().collect::<Vec<_>>()
        });
        let_go(&dir.join("fifo.jpg"), rt);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(wrongs.is_empty(), "{wrongs:#?}");
    }
}
