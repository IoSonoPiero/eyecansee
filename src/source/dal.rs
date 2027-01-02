//! The one door from a path of `Store::Dal` to `opendal`, which takes the blanks off both ends of
//! every path it is given (`normalize_path`: a space, a tab, the space that does not break, the
//! Japanese one…): `foto.jpg ` was read, written and deleted as `foto.jpg`, another file, and at
//! the top of a place the folder ` album` as `album` (review of 23/12: files lost). A path it would
//! change is asked of the disk itself (`by_hand`, SPZLOC); under gvfs and on Windows, which would
//! change it too, it is an error here (`exact`), before anything is touched. The methods of `Operator`
//! that take a path are called only in this file: clippy refuses them elsewhere (`clippy.toml`), the
//! tests apart, which put their files with them.
#![allow(clippy::disallowed_methods)]

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures_util::{StreamExt, stream::BoxStream};
use opendal::{Buffer, Operator};

use super::{BAD_NAME, Error, NOT_FOUND, Store, dal_error, local_path, name};

/// Whether `opendal` takes `path` as it is; else `BAD_NAME`, with the name it would change: the
/// first of the path (a blank in front) or the last (one at the end). A blank at the end of a
/// folder's name is before its "/", and one in front of a name below the top after one: both stay.
fn exact(path: &str) -> Result<(), Error> {
    if path.trim() == path {
        return Ok(());
    }
    let changed = if path.starts_with(char::is_whitespace) { path.split('/').next().unwrap_or(path) } else { name(path) };
    Err((BAD_NAME, changed.to_string()))
}

/// The file of this computer to ask of `std::fs`, `path` being one `opendal` would change; `None`: one it
/// takes as it is. Of a phone or a server under gvfs, of Windows, which drops a blank at the end too, and of
/// a place that is not a disk: the error of `exact`.
fn by_hand(op: &Operator, path: &str) -> Result<Option<PathBuf>, Error> {
    match exact(path) {
        Ok(()) => Ok(None),
        Err(_) if cfg!(not(windows)) && op.info().scheme() == "fs" && !super::fs_gvfs(op, path) => Ok(Some(local_path(op, path))),
        Err(e) => Err(e),
    }
}

/// `job` of `std::fs`, off the threads of the runtime; an error worded as `opendal`'s own
/// (`fault::recognise`).
async fn asked<T: Send + 'static>(what: &'static str, path: &str, job: impl FnOnce() -> std::io::Result<T> + Send + 'static) -> opendal::Result<T> {
    let done = tokio::task::spawn_blocking(job).await.unwrap_or_else(|e| Err(std::io::Error::other(e)));
    done.map_err(|e| opendal::raw::new_std_io_error(e).with_operation(what).with_context("path", path))
}

impl Store {
    /// Whether this place reads and writes `path` under its own name (`by_hand`): asked before a copy
    /// takes it, or a new file its name. Phones and servers, not reached through `opendal`, do.
    pub(crate) fn exact(&self, path: &str) -> Result<(), Error> {
        if let Store::Dal(op) = self { by_hand(op, path).map(drop) } else { Ok(()) }
    }
}

/// A file open to be read: by `opendal`, or by hand (`by_hand`), with its path.
pub(super) enum Reader {
    Dal(opendal::Reader),
    Disk(Arc<File>, String),
}

/// How much of a file read by hand is one piece of `Reader::into_stream`.
const PIECE: u64 = 2 << 20;

pub(super) async fn reader(op: &Operator, path: &str) -> Result<Reader, Error> {
    match by_hand(op, path)? {
        Some(full) => asked("read", path, move || File::open(full)).await.map(|f| Reader::Disk(Arc::new(f), path.to_string())),
        None => op.reader(path).await.map(Reader::Dal),
    }
    .map_err(dal_error)
}

impl Reader {
    /// The bytes of `range`; read by hand, fewer where the file ends.
    pub(super) async fn read(&self, range: Range<u64>) -> opendal::Result<Buffer> {
        match self {
            Reader::Dal(r) => r.read(range).await,
            Reader::Disk(file, path) => piece(file.clone(), path, range).await,
        }
    }

    pub(super) async fn into_stream(self, range: impl Into<opendal::BytesRange>) -> opendal::Result<BoxStream<'static, opendal::Result<Buffer>>> {
        let (file, path) = match self {
            Reader::Dal(r) => return Ok(r.into_stream(range).await?.boxed()),
            Reader::Disk(file, path) => (file, path),
        };
        let range = range.into();
        let end = range.size().map_or(u64::MAX, |n| range.offset().saturating_add(n));
        let pieces = futures_util::stream::try_unfold(range.offset(), move |at| {
            let (file, path) = (file.clone(), path.clone());
            async move {
                let got = piece(file, &path, at..end.min(at.saturating_add(PIECE))).await?;
                let next = at + got.len() as u64;
                Ok((!got.is_empty()).then_some((got, next)))
            }
        });
        Ok(pieces.boxed())
    }
}

async fn piece(file: Arc<File>, path: &str, range: Range<u64>) -> opendal::Result<Buffer> {
    let read = move || {
        let (mut file, mut got) = (&*file, Vec::new());
        file.seek(SeekFrom::Start(range.start))?;
        file.take(range.end.saturating_sub(range.start)).read_to_end(&mut got)?;
        Ok(got.into())
    };
    asked("read", path, read).await
}

/// A file being written: by `opendal`, or by hand.
pub(super) enum Writer {
    Dal(opendal::Writer),
    Disk(ByHand),
}

/// A file written by hand, opened as `opendal` opens one: at the first bytes or at the closing, with
/// the folders it goes in, emptied of what it held.
pub(super) struct ByHand {
    full: PathBuf,
    path: String,
    file: Option<Arc<File>>,
}

impl ByHand {
    async fn with(&mut self, what: &'static str, job: impl FnOnce(&File) -> std::io::Result<()> + Send + 'static) -> opendal::Result<()> {
        let file = match &self.file {
            Some(file) => file.clone(),
            None => {
                let full = self.full.clone();
                let open = move || {
                    full.parent().map_or(Ok(()), std::fs::create_dir_all)?;
                    File::create(full)
                };
                self.file.insert(Arc::new(asked(what, &self.path, open).await?)).clone()
            }
        };
        asked(what, &self.path, move || job(&file)).await
    }
}

pub(super) async fn writer(op: &Operator, path: &str) -> Result<Writer, Error> {
    match by_hand(op, path)? {
        Some(full) => Ok(Writer::Disk(ByHand { full, path: path.to_string(), file: None })),
        None => op.writer(path).await.map(Writer::Dal).map_err(dal_error),
    }
}

impl Writer {
    pub(super) async fn write(&mut self, bytes: bytes::Bytes) -> opendal::Result<()> {
        match self {
            Writer::Dal(w) => w.write(bytes).await,
            Writer::Disk(file) => file.with("write", move |mut f| f.write_all(&bytes)).await,
        }
    }

    pub(super) async fn close(&mut self) -> opendal::Result<()> {
        match self {
            Writer::Dal(w) => w.close().await.map(drop),
            Writer::Disk(file) => file.with("close", File::sync_all).await,
        }
    }

    /// Whether a write that failed has its file open, the write given up. On a disk OpenDAL gives up
    /// nothing, "unsupported", once the file is open; one that is not, it tries to open again, so that
    /// the empty file that held the name (`transfer::claim`) counts as made here, and goes. Not to be
    /// asked where nothing holds the name (gvfs): it would empty the file of someone else.
    pub(super) async fn is_open(&mut self) -> bool {
        match self {
            Writer::Dal(w) => matches!(w.abort().await, Err(e) if e.kind() == opendal::ErrorKind::Unsupported),
            Writer::Disk(file) => file.with("write", |_| Ok(())).await.is_ok(),
        }
    }
}

pub(super) async fn size(op: &Operator, path: &str) -> Result<u64, Error> {
    match by_hand(op, path)? {
        Some(full) => asked("stat", path, move || full.metadata()).await.map(|m| m.len()),
        None => op.stat(path).await.map(|m| m.content_length()),
    }
    .map_err(dal_error)
}

pub(super) async fn size_and_date(op: &Operator, path: &str) -> Result<(u64, String), Error> {
    if let Some(full) = by_hand(op, path)? {
        let m = asked("stat", path, move || full.metadata()).await.map_err(dal_error)?;
        return Ok((m.len(), m.modified().ok().and_then(super::listed_date).unwrap_or_default()));
    }
    let m = op.stat(path).await.map_err(dal_error)?;
    Ok((m.content_length(), m.last_modified().map(|t| t.to_string()).unwrap_or_default()))
}

/// Whether what is at `path` is a folder; an error when nothing is. Only looked at, a path `opendal`
/// would change is asked of the disk itself: "not there" would call its name free.
pub(crate) async fn is_folder(op: &Operator, path: &str) -> Result<bool, Error> {
    if exact(path).is_ok() {
        return op.stat(path).await.map(|m| m.is_dir()).map_err(dal_error);
    }
    let full = local_path(op, path);
    let found = tokio::task::spawn_blocking(move || std::fs::metadata(full)).await.map_err(|e| ("error-detail", e.to_string()))?;
    found.map(|m| m.is_dir()).map_err(|e| (if e.kind() == std::io::ErrorKind::NotFound { NOT_FOUND } else { "error-detail" }, e.to_string()))
}

/// The folder `dir` made, with those above it; one whose name its disk refuses says so (`refused`): asked
/// first of a name that may be another folder there (`refused::another`), which would be "made" already.
pub(super) async fn create_dir(op: &Operator, dir: &str) -> Result<(), Error> {
    let disk = op.info().scheme() == "fs" && !super::fs_gvfs(op, dir);
    let refused = || {
        let full = local_path(op, dir);
        async move { tokio::task::spawn_blocking(move || super::refused::refuses(&full)).await.unwrap_or(false) }
    };
    if disk && !super::windows_name(name(dir)) && refused().await {
        return Err(super::refused::error(dir));
    }
    let made = new_dir(op, dir).await;
    if disk && made.is_err() && refused().await { Err(super::refused::error(dir)) } else { made }
}

async fn new_dir(op: &Operator, dir: &str) -> Result<(), Error> {
    let by_hand = by_hand(op, dir)?;
    if op.info().scheme() == "fs" && !super::fs_gvfs(op, dir) {
        let full = local_path(op, dir);
        #[cfg(all(test, target_os = "linux"))]
        super::refused::pretend::ask(&full).map_err(|e| dal_error(opendal::raw::new_std_io_error(e)))?;
        let made = tokio::task::spawn_blocking(move || super::fat_names::stick_dirs(&full)).await.map_err(|e| ("error-detail", e.to_string()))?;
        // One that fails is asked for again below, which says why as on any other disk.
        match made {
            Some(Ok(())) => return Ok(()),
            Some(Err(e)) => log!("new folder {dir:?} on a stick: {e}"),
            None => {}
        }
    }
    match by_hand {
        Some(full) => asked("create_dir", dir, move || std::fs::create_dir_all(full)).await,
        None => op.create_dir(dir).await,
    }
    .map_err(dal_error)
}

pub(super) async fn rename(op: &Operator, from: &str, to: &str) -> Result<(), Error> {
    exact(from)?;
    exact(to)?;
    op.rename(from, to).await.map(drop).map_err(dal_error)
}

/// Deletes a file, or a folder (path ending in "/") with everything inside it. Recursive only for
/// folders: it works by prefix, "a.jpg" would also take "a.jpg.bak".
pub(crate) async fn delete(op: &Operator, path: &str) -> Result<(), Error> {
    let by_hand = by_hand(op, path)?;
    if op.info().scheme() == "fs" && !super::fs_gvfs(op, path) {
        let (full, whole, going) = (local_path(op, path), path.ends_with('/'), super::fat_names::going());
        let gone = tokio::task::spawn_blocking(move || going.delete(&full, whole)).await.map_err(|e| ("error-detail", e.to_string()))?;
        if let Some(r) = gone {
            return r.map_err(|e| dal_error(opendal::raw::new_std_io_error(e).with_operation("delete").with_context("path", path)));
        }
    }
    match (by_hand, path.ends_with('/')) {
        (Some(full), whole) => asked("delete", path, move || take_away(&full, whole)).await,
        (None, true) => op.delete_with(path).recursive(true).await,
        (None, false) => op.delete(path).await,
    }
    .map_err(dal_error)
}

/// `delete` by hand: a folder asked as a file goes only if empty, a link never with what it leads to,
/// and what is not there is no error, as of `opendal`.
fn take_away(full: &Path, whole: bool) -> std::io::Result<()> {
    let gone = match full.symlink_metadata() {
        Ok(m) if m.is_dir() && whole => std::fs::remove_dir_all(full),
        Ok(m) if m.is_dir() => std::fs::remove_dir(full),
        Ok(_) => std::fs::remove_file(full),
        Err(e) => Err(e),
    };
    gone.or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

/// Deletes the folder `dir` of a place that is not a disk (the tests' memory), if empty.
pub(super) async fn remove_dir(op: &Operator, dir: &str) -> Result<(), Error> {
    exact(dir)?;
    op.delete(dir).await.map_err(dal_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Deletion;

    /// `exact` tells the paths this version of `opendal` changes, all of them and no other: each
    /// written in its memory, the name it is listed under. Made-up names.
    #[test]
    fn the_paths_opendal_changes_are_told() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        for path in [
            "foto.jpg", "foto.jpg ", " foto.jpg", "foto.jpg\t", "foto.jpg\u{a0}", "foto.jpg\u{3000}", "\u{3000}foto.jpg", "foto.jpg\u{2003}", "foto.jpg\u{85}", "foto.jpg\n",
            "foto.jpg\u{200b}", "foto.jpg\u{feff}", "foto.jpg.", "fo to.jpg", "album/foto.jpg ", "album/ foto.jpg", "album /foto.jpg", " album/foto.jpg", "album\u{3000}/\u{a0}foto.jpg",
        ] {
            let op = Operator::new(opendal::services::Memory::default()).unwrap();
            let kept = rt.block_on(async {
                op.write(path, "x").await.unwrap();
                op.list_with("").recursive(true).await.unwrap().iter().any(|e| e.path() == path)
            });
            assert_eq!(exact(path).is_ok(), kept, "{path:?}");
        }
        let told = |path: &str| exact(path).unwrap_err();
        assert_eq!(told("album/foto.jpg "), (BAD_NAME, "foto.jpg ".to_string()));
        assert_eq!(told(" album/foto.jpg"), (BAD_NAME, " album".to_string()));
        assert!(exact("").is_ok() && exact("album /").is_ok());
    }

    /// At the top of a place (a disk of Windows, a share), the folder ` album` beside `album`:
    /// looked for, it is itself; deleted for good or made, it alone, an error on Windows, and `album`
    /// stays whole. A space in front, which Windows writes too.
    #[test]
    fn a_folder_with_a_space_in_front_is_never_the_other() {
        let dir = std::env::temp_dir().join(format!("eyecansee-dal-top-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("album")).unwrap();
        std::fs::write(dir.join("album/a.jpg"), b"made up").unwrap();
        let op = Store::Dal(Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let done = if cfg!(windows) { Err((BAD_NAME, " album".to_string())) } else { Ok(()) };
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            assert!(!op.exists(" album").await && !op.is_dir(" album/").await);
            assert_eq!(op.check_dir(" album/").await.unwrap_err().0, NOT_FOUND);
            assert_eq!(op.create_dir(" album/").await, done);
            std::fs::create_dir_all(dir.join(" album")).unwrap();
            std::fs::write(dir.join(" album/b.jpg"), b"made up too").unwrap();
            assert!(op.exists(" album").await && op.is_dir(" album/").await && op.exists(" album/b.jpg").await);
            assert_eq!(op.check_dir(" album/").await, Ok(()));
            assert!(!op.exists(" album/a.jpg").await && !op.is_dir(" album/b.jpg").await);
            assert_eq!(op.delete(" album/", Deletion::Permanent).await, done);
        });
        assert_eq!((dir.join("album/a.jpg").exists(), dir.join(" album/b.jpg").exists()), (true, cfg!(windows)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
