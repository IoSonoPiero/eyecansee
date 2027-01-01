//! A file that another program is still writing while it is copied or moved (24/12, SPG): its size
//! was read before, so only that much of it was, cut there without a word, and a move then
//! deleted the original. After the last byte expected one more is looked for: a copy never says
//! done of a part of a file. On this computer the size is read again; on a server one byte past
//! the end is asked with the last pieces, no wait more; a phone says the size as it begins, and is
//! asked again at the end.

use std::sync::atomic::{AtomicBool, AtomicU64};

use super::{Chunks, Error, NO_TRUE_SIZE, Store, name, parent};
use crate::fault::{FILE_GREW, FILE_SHRANK, LONGER_THAN_SAID};

/// What of a file a server is asked (`Server::send`): from `from` to `size`, its size as known.
#[derive(Clone, Copy)]
pub struct Span {
    pub from: u64,
    pub size: u64,
    /// A copy: a file longer than `size` is an error (`grew`), told after its last chunk.
    pub whole: bool,
}

/// The file `path` holds more than the size read before its copy.
pub(crate) fn grew(path: &str) -> Error {
    (FILE_GREW, format!("{}\u{1}", name(path)))
}

/// Whether a phone that begins to send a file of `now` bytes, listed as `size`, has more of it.
pub(super) fn more(now: u64, size: u64) -> bool {
    size != NO_TRUE_SIZE && now > size
}

/// Whether it has less of it than that: sent as if whole, it was found cut only by who wrote it, and
/// the paste stopped there (GVFSCO, 25/12).
pub(super) fn less(now: u64, size: u64) -> bool {
    now != NO_TRUE_SIZE && size != NO_TRUE_SIZE && now < size
}

/// The file `path` holds less than the size read before.
pub(super) fn shrank(path: &str) -> Error {
    (FILE_SHRANK, format!("{}\u{1}", name(path)))
}

impl Store {
    /// `send_chunks` of a file to copy: an error, after its chunks, when it is longer than `size`.
    pub(crate) async fn send_whole(&self, path: &str, size: u64, out: Chunks, done: &AtomicU64, cancel: &AtomicBool) -> Result<(), Error> {
        match self.send_sized(path, (size, true), out, done, cancel).await {
            Err((FILE_GREW, _)) => Err(self.longer(path, size).await),
            r => r,
        }
    }

    /// Why `path` is longer than `size`: it grew, only when a server that says sizes now says
    /// another one; one it still says that small, or says nothing of, nobody touched: the server
    /// is wrong. Asked only then, never for a file that arrives whole.
    async fn longer(&self, path: &str, size: u64) -> Error {
        if matches!(self, Store::Dal(_)) {
            return grew(path);
        }
        let now = self.size(path).await;
        let listed = self.list(&parent(path)).await.map(|l| l.files.iter().find(|f| f.path == path).map(|f| f.size));
        log!("copy: {path:?} is longer than its {size} bytes; its size now {now:?}, listed {listed:?}");
        match (now, listed) {
            (Ok(now), Ok(listed)) if now > size && listed != Some(size) => grew(path),
            _ => (LONGER_THAN_SAID, format!("{}\u{1}{size}", name(path))),
        }
    }
}
