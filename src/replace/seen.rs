//! The file a save is made from, as it was when it was read: looked at again right before it is
//! put away, so that a save never takes the place of another file that has its name by then (one
//! renamed, moved or written there meanwhile, by this window, another one or another program).

use crate::source::stamp::Stamp;
use crate::source::{self, Store};
use crate::tiff_file::mark::sha256;

/// Taken before the file is read (`of`), then with the SHA-256 of what was read.
#[derive(Clone, Debug)]
pub(crate) struct Seen {
    /// `None`: it could not be asked.
    pub stamp: Option<Stamp>,
    /// `None` for a video, never read whole here.
    pub sha: Option<[u8; 32]>,
}

impl Seen {
    pub(crate) async fn of(op: &Store, path: &str) -> Seen {
        let stamp = op.stamp(path).await.inspect_err(|e| log!("save {path:?}: its size and date not known: {e:?}")).ok();
        Seen { stamp, sha: None }
    }

    /// The file as its folder's listing has it, which may be older than what is read: then its bytes
    /// tell.
    pub(crate) fn listed(file: &source::File) -> Seen {
        Seen { stamp: Some(Stamp { size: Some(file.size), modified: file.modified.clone() }), sha: None }
    }

    pub(crate) fn with(self, sha: [u8; 32]) -> Seen {
        Seen { sha: Some(sha), ..self }
    }

    /// `bytes`, read after `of`, and this with their SHA-256.
    pub(crate) async fn read(self, bytes: Vec<u8>) -> Result<(Vec<u8>, Seen), source::Error> {
        tokio::task::spawn_blocking(move || (sha256(&bytes), bytes)).await.map(|(sha, bytes)| (bytes, self.with(sha))).map_err(|e| ("error-detail", e.to_string()))
    }

    /// `path` is still that file (`same`), asked before a save is planned; as it is there now. An
    /// error too when it is gone.
    pub(crate) async fn unchanged(self, op: &Store, path: &str) -> Result<Seen, source::Error> {
        let now = op.stamp(path).await?;
        self.same(op, path, Some(&now), None).await?;
        Ok(Seen { stamp: Some(now), ..self })
    }

    /// The same asked right before the file is put away, for `made`. One that cannot be asked about,
    /// gone or its server with it, is not refused here: the save fails on it as it leaves its name,
    /// and puts back what it moved.
    pub(super) async fn still(&self, op: &Store, path: &str, made: Option<&[u8]>) -> Result<(), source::Error> {
        match op.stamp(path).await {
            Err(_) if self.stamp.is_some() => Ok(()),
            now => self.same(op, path, now.ok().as_ref(), made).await,
        }
    }

    /// Whether `path`, `now`, is still that file: with the same size and date, or else, only
    /// touched, with the same bytes. Those of `made`, the file being saved, pass too: an earlier try
    /// got there and its answer was lost.
    async fn same(&self, op: &Store, path: &str, now: Option<&Stamp>, made: Option<&[u8]>) -> Result<(), source::Error> {
        if now.is_some_and(|now| self.stamp.as_ref() == Some(now) && now.size.is_some() && !now.modified.is_empty()) {
            return Ok(());
        }
        let same = match self.sha {
            Some(sha) => {
                let read = op.read(path).await?;
                made == Some(&read[..]) || tokio::task::spawn_blocking(move || sha256(&read) == sha).await.map_err(|e| ("error-detail", e.to_string()))?
            }
            // Nothing to compare but the size, where the place gives no date.
            None => match (&self.stamp, now) {
                (Some(before), Some(now)) => before.size == now.size && (before.modified.is_empty() || now.modified.is_empty()),
                _ => true,
            },
        };
        let name = source::name(path);
        log!("save {path:?}: {:?} seen, {now:?} now, the same file: {same}", self.stamp);
        if same { Ok(()) } else { Err((crate::save_back::pages::changed(made.is_some_and(|m| crate::tiff_file::is_paged(m, name))), name.to_string())) }
    }
}

/// What a test does to a file while a save of it is half way: its new version written, the
/// original still under its name.
#[cfg(test)]
pub(crate) mod meanwhile {
    use std::sync::{Mutex, PoisonError};

    type Todo = (String, Box<dyn FnOnce() + Send>);
    static TODO: Mutex<Vec<Todo>> = Mutex::new(Vec::new());

    /// At the next save of `path`, a name no other test has.
    pub(crate) fn once(path: &str, f: impl FnOnce() + Send + 'static) {
        TODO.lock().unwrap_or_else(PoisonError::into_inner).push((path.to_string(), Box::new(f)));
    }

    /// The next save of `path` stops half way, until the test lets it go.
    pub(crate) struct Held {
        begun: std::sync::mpsc::Receiver<()>,
        go: std::sync::mpsc::Sender<()>,
    }

    impl Held {
        /// The save has come half way: once, `true`.
        pub(crate) fn begun(&self) -> bool {
            self.begun.try_recv().is_ok()
        }

        pub(crate) fn go(&self) {
            self.go.send(()).unwrap();
        }
    }

    /// As `once`: half way it waits for `Held::go` (a limit as a net, and none once `Held` is gone).
    pub(crate) fn held(path: &str) -> Held {
        let ((tx, begun), (go, rx)) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
        once(path, move || {
            let _ = tx.send(());
            // The runtime's other tasks go on.
            let _ = tokio::task::block_in_place(|| rx.recv_timeout(crate::test_wait::limit(crate::test_wait::SECS)));
        });
        Held { begun, go }
    }

    pub(crate) fn run(path: &str) {
        let mut todo = TODO.lock().unwrap_or_else(PoisonError::into_inner);
        let found = todo.iter().position(|(p, _)| p == path).map(|n| todo.remove(n).1);
        drop(todo);
        if let Some(f) = found {
            f();
        }
    }
}
