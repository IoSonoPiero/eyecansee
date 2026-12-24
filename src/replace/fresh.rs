//! A file pasted under a name that is free (D16D, 24/12): it is written under a hidden name next to
//! its place (`trash::paste_name`) and gets its own only once whole, by a rename that never replaces
//! an item. Written under its own name from the start, as before, it stayed there cut short, looking
//! whole, when EyeCanSee was killed or crashed, the power went, or the disk or the server went away;
//! pasting again found a name taken, and Skip kept the half file. Now what is left is the hidden
//! file, which the grid does not show and `Store::recover` does not touch.
//!
//! On this computer's disks, the shares mounted there and SFTP servers. Not under gvfs (a rename
//! there can lose a file, #45), on phones and on FTP servers (a rename may replace the file there,
//! and a hidden name may never be listed again): there `replace::write_here`, as before.
//!
//! What could be pasted before still can: where the hidden file cannot be made (a disk with shorter
//! names, a server that refuses names with a dot), the file is written under its own name; where it
//! cannot be renamed (a folder where files can be made and nothing else, an antivirus holding it),
//! it is copied under its own name.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64};

use crate::source::{self, ChunksIn, Deletion, Error, Store};

/// Folders where a hidden file could be neither renamed nor deleted (`copied`): the next files there
/// are written under their own names, or each would leave a hidden copy.
static NO_RENAME: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// What came of the hidden file.
pub(crate) enum Made {
    /// Whole, under its own name.
    Named,
    /// Whole, still under the hidden name: the rename was refused, though its name is free.
    Hidden(Error),
    /// Not made, nothing read of the chunks: here they are.
    Not(ChunksIn),
}

/// The answer to a paste whose name is taken.
pub(crate) fn taken(path: &str) -> Error {
    ("error-exists", source::name(path).to_string())
}

/// Whether a file pasted as `path`, a name that is free, is written here (`write`).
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
/// over an item that took the name, before or meanwhile ("already exists").
pub(super) async fn write(op: &Store, path: &str, size: u64, chunks: ChunksIn) -> Result<(), Error> {
    // Asked of its own name: the hidden one has no blank at its ends.
    op.exact(path)?;
    let hidden = crate::trash::paste_name(path);
    let (chunks, relay) = source::sized(source::name(path), size, chunks);
    let written = async {
        let made = match op {
            Store::Sftp(server) => crate::place_watch::writing(op.place(path), server.write_hidden(path, &hidden, chunks)).await?,
            _ => local(op, path, &hidden, size, chunks).await?,
        };
        match made {
            Made::Named => Ok(()),
            Made::Hidden(e) => copied(op, path, &hidden, e).await,
            Made::Not(chunks) => named_first(op, path, size, chunks).await,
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
async fn named_first(op: &Store, path: &str, size: u64, chunks: ChunksIn) -> Result<(), Error> {
    super::take_name(op, path).await?;
    op.write_chunks_as(path, size, chunks, true, None).await
}

/// `write` on this computer.
async fn local(op: &Store, path: &str, hidden: &str, size: u64, chunks: ChunksIn) -> Result<Made, Error> {
    let (Some(file), Some(temp)) = (op.local_file(path), op.local_file(hidden)) else { return Ok(Made::Not(chunks)) };
    let (to, new) = (file.clone(), temp.clone());
    let free = off(move || match to.symlink_metadata() {
        Ok(_) => Ok(false),
        // Never seen before the end otherwise: a name too long, as the hidden one is cut to fit.
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        Err(_) => std::fs::OpenOptions::new().write(true).create_new(true).open(new).map(|_| true),
    });
    match free.await {
        Ok(true) => {}
        Ok(false) => return Err(taken(path)),
        Err(e) => {
            log!("paste {path:?}: no hidden file ({e}), written under its own name");
            return Ok(Made::Not(chunks));
        }
    }
    op.write_chunks(hidden, size, chunks).await?;
    let to = file.clone();
    match off(move || source::rename_free(&temp, &to)).await {
        Ok(()) => Ok(Made::Named),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let gone = op.delete(hidden, Deletion::Permanent).await;
            log!("paste {path:?}: its name taken meanwhile, the hidden file deleted: {gone:?}");
            Err(taken(path))
        }
        Err(e) => Ok(Made::Hidden(super::local::at(&file, "rename")(e))),
    }
}

/// `f`, which waits for the disk, off the threads of the runtime.
async fn off<T: Send + 'static>(f: impl FnOnce() -> std::io::Result<T> + Send + 'static) -> std::io::Result<T> {
    tokio::task::spawn_blocking(f).await.map_err(std::io::Error::other)?
}

/// The file whole as `hidden`, which could not be renamed (`e`), copied as `path`, and `hidden`
/// deleted. Its size is asked: a phone does not always tell the true one.
async fn copied(op: &Store, path: &str, hidden: &str, e: Error) -> Result<(), Error> {
    log!("paste {path:?}: the hidden file cannot be renamed, copied: {e:?}");
    let r = async {
        let size = op.size(hidden).await?;
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let (done, cancel) = (AtomicU64::new(0), AtomicBool::new(false));
        let (read, written) = tokio::join!(op.send_chunks(hidden, size, tx, &done, &cancel), named_first(op, path, size, rx));
        written.and(read)
    }
    .await;
    if let Err(left) = op.delete(hidden, Deletion::Permanent).await {
        log!("paste {path:?}: {hidden:?} left: {left:?}");
        NO_RENAME.lock().unwrap().get_or_insert_default().insert(folder(op, path));
    }
    match r {
        Err(other) if other.0 != "error-exists" => {
            log!("paste {path:?}: not copied either: {other:?}");
            Err(e)
        }
        r => r,
    }
}

#[cfg(test)]
mod speed;
#[cfg(test)]
mod tests;
