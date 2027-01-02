//! A new file under a name that is free, pasted (D16D, 24/12), saved with Save as…, converted or
//! exported (25/12): it is written under a hidden name next to its place (`trash::paste_name`) and
//! gets its own only once whole, by a rename that never replaces an item. Written under its own name
//! from the start, as before, it stayed there cut short, looking whole, when EyeCanSee was killed or
//! crashed, the power went, or the disk or the server went away; pasting again found a name taken,
//! and Skip kept the half file. Now what is left is the hidden file, which the grid does not show
//! and `Store::recover` does not touch.
//!
//! On this computer's disks, the shares mounted there and SFTP servers. Not under gvfs (a rename
//! there can lose a file, #45), on phones and on FTP servers (a rename may replace the file there,
//! and a hidden name may never be listed again): there `replace::write_here`, as before.
//!
//! What could be written before still can: where the hidden file cannot be made (a disk with shorter
//! names, a server that refuses names with a dot), the file is written under its own name; where it
//! cannot be renamed (a folder where files can be made and nothing else, an antivirus holding it),
//! it is copied under its own name.
//!
//! FFmpeg writes its files by itself: it is given the hidden one to write (`hold`), which gets its
//! name in the same way at the end (`give`).

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::time::SystemTime;

use crate::job_log;
use crate::source::{self, ChunksIn, Deletion, Error, Store};

/// Folders where a hidden file could be neither renamed nor deleted (`copied`): the next files there
/// are written under their own names, or each would leave a hidden copy.
static NO_RENAME: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// The tests: the folder of `path` takes no hidden file.
#[cfg(test)]
pub(crate) fn takes_none(op: &Store, path: &str) {
    NO_RENAME.lock().unwrap().get_or_insert_default().insert(folder(op, path));
}

/// What came of the hidden file.
pub(crate) enum Made {
    /// Whole, under its own name.
    Named,
    /// Whole, still under the hidden name: the rename was refused, though its name is free.
    Hidden(Error),
    /// Not made, nothing read of the chunks: here they are.
    Not(ChunksIn),
}

/// The answer to a new file whose name is taken.
pub(crate) fn taken(path: &str) -> Error {
    ("error-exists", source::name(path).to_string())
}

/// Whether a new file `path`, a name that is free, is written here (`write`).
pub(super) fn hides(op: &Store, path: &str) -> bool {
    let here = match op {
        Store::Sftp(_) => true,
        _ => op.local_file(path).is_some() && !op.gvfs(path),
    };
    here && !NO_RENAME.lock().unwrap().as_ref().is_some_and(|f| f.contains(&folder(op, path)))
}

/// The folder of `path`, as `NO_RENAME` tells it.
fn folder(op: &Store, path: &str) -> String {
    let dir = source::parent(path);
    match op {
        Store::Sftp(server) => format!("{} {dir}", server.place()),
        _ => op.local_file(&dir).unwrap_or_default().display().to_string(),
    }
}

/// The new file `path`, of `size` bytes, from `chunks`: never half written under its name, and never
/// over an item that took the name, before or meanwhile ("already exists"). `modified`: the date a server
/// gives it (`Store::write_chunks_as`).
pub(super) async fn write(op: &Store, path: &str, size: u64, chunks: ChunksIn, modified: Option<SystemTime>) -> Result<(), Error> {
    // Asked of its own name: the hidden one has no blank at its ends.
    op.exact(path)?;
    let hidden = crate::trash::paste_name(path);
    let (chunks, relay) = source::sized(source::name(path), size, chunks);
    let written = async {
        // Written down before it is made, for a start after a close by force.
        job_log::piece(op, path, &hidden, Some(size)).await;
        let made = match op {
            Store::Sftp(server) => crate::place_watch::writing(op.place(path), server.write_hidden(path, &hidden, chunks, modified)).await,
            _ => local(op, path, &hidden, size, chunks).await,
        };
        match &made {
            Ok(Made::Named | Made::Not(_)) => job_log::over(op, &hidden),
            Ok(Made::Hidden(_)) => {}
            Err(_) => job_log::ended(op, &hidden).await,
        }
        match made? {
            Made::Named => Ok(()),
            Made::Hidden(e) => copied(op, path, &hidden, e, modified).await,
            Made::Not(chunks) => named_first(op, path, size, chunks, modified).await,
        }
    };
    // Refused before the end, the rest is not waited for: the reader finds nobody and stops.
    let (mut written, mut relay) = (std::pin::pin!(written), std::pin::pin!(relay));
    let r = tokio::select! {
        r = &mut written => r,
        () = &mut relay => written.await,
    };
    // What was kept of a file that had this name is not this one (#357).
    crate::open_copy::forget(op, path);
    // An error names the file, never the hidden one.
    r.map_err(|(id, detail)| (id, detail.replace(source::name(&hidden), source::name(path))))
}

/// The file written under its own name from the start, taken while free, as before D16D.
async fn named_first(op: &Store, path: &str, size: u64, chunks: ChunksIn, modified: Option<SystemTime>) -> Result<(), Error> {
    super::take_name(op, path).await?;
    op.write_chunks_as(path, size, chunks, true, modified).await
}

/// `write` on this computer.
async fn local(op: &Store, path: &str, hidden: &str, size: u64, chunks: ChunksIn) -> Result<Made, Error> {
    if !begin(op, path, hidden).await? {
        return Ok(Made::Not(chunks));
    }
    op.write_chunks(hidden, size, chunks).await?;
    match named(op, path, hidden).await {
        Ok(None) => Ok(Made::Named),
        Ok(Some(e)) => Ok(Made::Hidden(e)),
        Err(e) => {
            let gone = op.delete(hidden, Deletion::Permanent).await;
            log!("new file {path:?}: its name taken meanwhile, the hidden file deleted: {gone:?}");
            Err(e)
        }
    }
}

/// On this computer, the empty hidden file `hidden` made for `path`, whose name must be free
/// ("already exists"); `false` when it cannot be made.
async fn begin(op: &Store, path: &str, hidden: &str) -> Result<bool, Error> {
    let (Some(to), Some(new)) = (op.local_file(path), op.local_file(hidden)) else { return Ok(false) };
    // Before it is made: stopped meanwhile, a save would leave it.
    crate::save_stop::opened(hidden);
    let like = super::rights::here();
    // What the disk may refuse in the name, and the hidden one does not have: the end of one cut to
    // fit, a blank at the end, a name Windows keeps. Seen only at the end of the file otherwise.
    let own = source::name(path);
    let untold = !source::name(hidden).contains(own) || !source::windows_name(own);
    let free = off(move || match to.symlink_metadata() {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        // Also one the disk says is there, of another item (`refused::another`).
        _ if untold && source::refused::refuses(&to) => Err(std::io::ErrorKind::InvalidFilename.into()),
        Ok(_) => Ok(false),
        Err(_) => super::rights::file(&new, like.as_deref()).map(|_| true),
    });
    match free.await {
        Ok(true) => Ok(true),
        Ok(false) => Err(taken(path)),
        Err(e) => {
            log!("new file {path:?}: no hidden file ({e}), written under its own name");
            Ok(false)
        }
    }
}

/// The file whole as `hidden` renamed `path`, never over an item there ("already exists", `hidden`
/// left as it is); or why it could not be, though the name is free.
async fn named(op: &Store, path: &str, hidden: &str) -> Result<Option<Error>, Error> {
    if let Store::Sftp(server) = op {
        return server.name_hidden(path, hidden, server.absent(path).await).await;
    }
    let gone = || ("error-detail", source::name(path).to_string());
    let (file, temp) = (op.local_file(path).ok_or_else(gone)?, op.local_file(hidden).ok_or_else(gone)?);
    let to = file.clone();
    crate::save_stop::naming();
    let rename = move || {
        #[cfg(test)]
        source::arrived::late(&to.join("naming"));
        let r = source::rename_free(&temp, &to);
        #[cfg(test)]
        source::arrived::late(&to.join("named"));
        r
    };
    match off(rename).await {
        Ok(()) => Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(taken(path)),
        Err(e) => Ok(Some(super::local::at_aside(&file, "rename", e).await)),
    }
}

/// The hidden file, made here empty, that another program (FFmpeg) writes for the new file `path` of
/// this computer: its path, with the extension of `path`. `None` where a new file is written under
/// its own name (`hides`). A name that is taken: "already exists".
pub(crate) async fn hold(op: &Store, path: &str) -> Result<Option<String>, Error> {
    op.exact(path)?;
    if op.local_file(path).is_none() || !hides(op, path) {
        return Ok(None);
    }
    let hidden = crate::trash::paste_name_ending(path, crate::trash::plain_ext(source::name(path)));
    job_log::piece(op, path, &hidden, None).await;
    let made = begin(op, path, &hidden).await;
    if !matches!(made, Ok(true)) {
        job_log::over(op, &hidden);
    }
    Ok(made?.then_some(hidden))
}

/// The new file `path`, of `size` bytes, from `chunks`, written whole under a hidden name, which it
/// keeps until `call`: for files that are nothing one without the other (a 3D model with its
/// pictures). `None` where it is written under its own name (`hides`), and has it already.
pub(crate) async fn stage(op: &Store, path: &str, size: u64, chunks: ChunksIn) -> Result<Option<String>, Error> {
    op.exact(path)?;
    let hidden = crate::trash::paste_name(path);
    let (mut chunks, relay) = source::sized(source::name(path), size, chunks);
    let written = async {
        if hides(op, path) {
            job_log::piece(op, path, &hidden, Some(size)).await;
            match staged(op, path, &hidden, &mut chunks).await {
                Ok(true) => {}
                Ok(false) => {
                    job_log::over(op, &hidden);
                    return named_first(op, path, size, chunks, None).await.map(|()| None);
                }
                Err(e) => {
                    job_log::ended(op, &hidden).await;
                    return Err(e);
                }
            }
            if op.local_file(&hidden).is_some()
                && let Err(e) = op.write_chunks(&hidden, size, chunks).await
            {
                job_log::ended(op, &hidden).await;
                return Err(e);
            }
            return Ok(Some(hidden.clone()));
        }
        named_first(op, path, size, chunks, None).await.map(|()| None)
    };
    // As in `write`: refused before the end, the rest is not waited for.
    let (mut written, mut relay) = (std::pin::pin!(written), std::pin::pin!(relay));
    let r = tokio::select! {
        r = &mut written => r,
        () = &mut relay => written.await,
    };
    r.map_err(|(id, detail)| (id, detail.replace(source::name(&hidden), source::name(path))))
}

/// The hidden file of `stage` made: on a server with all the `chunks`, here still empty; `false` when it
/// cannot be.
async fn staged(op: &Store, path: &str, hidden: &str, chunks: &mut ChunksIn) -> Result<bool, Error> {
    let Store::Sftp(server) = op else { return begin(op, path, hidden).await };
    match crate::place_watch::writing(op.place(path), server.hide(path, hidden, chunks, None)).await? {
        Some(false) => {
            cleared(op, path, hidden).await;
            Err(taken(path))
        }
        free => Ok(free.is_some()),
    }
}

/// The file of `hold`, whole and closed, written to the disk and given its name `path` (`call`), the
/// name written to the disk too.
pub(crate) async fn give(op: &Store, path: &str, hidden: &str) -> Result<(), Error> {
    if let Some(file) = op.local_file(hidden) {
        let written = file.clone();
        if let Err(e) = off(move || std::fs::File::options().write(true).open(written)?.sync_all()).await {
            cleared(op, path, hidden).await;
            return Err(super::local::at_aside(&op.local_file(path).unwrap_or(file), "write", e).await);
        }
    }
    call(op, path, hidden).await?;
    on_disk(op, path).await;
    Ok(())
}

/// The file whole as `hidden` (`stage`) given its name `path`. That name taken: "already exists", and
/// `hidden` stays, for another name. At any other error it is gone.
pub(crate) async fn call(op: &Store, path: &str, hidden: &str) -> Result<(), Error> {
    let done = async {
        match named(op, path, hidden).await? {
            Some(e) => copy(op, path, hidden, e, None).await.map(|()| true),
            None => Ok(false),
        }
    };
    let r = done.await;
    crate::open_copy::forget(op, path);
    match r {
        // Renamed, nothing is left of it; or it waits for another name.
        Ok(false) => job_log::over(op, hidden),
        Err(("error-exists", _)) => {}
        Ok(true) | Err(_) => cleared(op, path, hidden).await,
    }
    r.map(drop).map_err(|(id, detail)| (id, detail.replace(source::name(hidden), source::name(path))))
}

/// The name `path`, just given to a whole file of this computer, written to the disk, as the paste
/// does for all its files together (`transfer::synced`): a power cut would leave the hidden one. Those
/// of a Convert together too (`together`).
pub(crate) async fn on_disk(op: &Store, path: &str) {
    let Some(dir) = op.local_file(path).filter(|_| !op.gvfs(path)).and_then(|f| Some(f.parent()?.to_path_buf())) else { return };
    if !super::together::waits(&dir).await {
        folder_written(dir).await;
    }
}

/// The names in `dir` written to the disk.
pub(super) async fn folder_written(dir: std::path::PathBuf) {
    let at = dir.clone();
    if let Err(e) = off(move || source::folder_on_disk(&at)).await {
        log!("new files in {dir:?}: their names may not be on the disk yet: {e}");
    }
}

/// `f`, which waits for the disk, off the threads of the runtime.
async fn off<T: Send + 'static>(f: impl FnOnce() -> std::io::Result<T> + Send + 'static) -> std::io::Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(std::io::Error::other)?
}

/// The file whole as `hidden`, which could not be renamed (`e`), copied as `path`, and `hidden`
/// deleted. Its size is asked: a phone does not always tell the true one.
async fn copied(op: &Store, path: &str, hidden: &str, e: Error, modified: Option<SystemTime>) -> Result<(), Error> {
    let r = copy(op, path, hidden, e, modified).await;
    cleared(op, path, hidden).await;
    r
}

/// The hidden file deleted; where it cannot be, no other is made in that folder (`NO_RENAME`).
async fn cleared(op: &Store, path: &str, hidden: &str) {
    match op.delete(hidden, Deletion::Permanent).await {
        Ok(()) => job_log::over(op, hidden),
        Err(left) => {
            log!("new file {path:?}: {hidden:?} left: {left:?}");
            NO_RENAME.lock().unwrap().get_or_insert_default().insert(folder(op, path));
            job_log::ended(op, hidden).await;
        }
    }
}

/// `copied`, `hidden` left where it is.
async fn copy(op: &Store, path: &str, hidden: &str, e: Error, modified: Option<SystemTime>) -> Result<(), Error> {
    log!("new file {path:?}: the hidden file cannot be renamed, copied: {e:?}");
    let r = async {
        let size = op.size(hidden).await?;
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let (done, cancel) = (AtomicU64::new(0), AtomicBool::new(false));
        let (read, written) = tokio::join!(op.send_chunks(hidden, size, tx, &done, &cancel), named_first(op, path, size, rx, modified));
        written.and(read)
    }
    .await;
    match r {
        Err(other) if !["error-exists", crate::fault::NAME_NOT_HERE].contains(&other.0) && other != crate::paste_stop::CANCELLED => {
            log!("new file {path:?}: not copied either: {other:?}");
            Err(e)
        }
        r => r,
    }
}

#[cfg(test)]
mod speed;
#[cfg(test)]
mod tests;
