//! Cancel of a paste, told at once to who writes the file on a server (ANNSRV, 25/12). Told among
//! the chunks, as an error of the reader, it came after those already read: some 7 MB still went to
//! the server, more than a minute on a line of 100 KB a second.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

tokio::task_local! {
    /// The Cancel of the paste under way in this task.
    static CANCEL: Arc<AtomicBool>;
}

/// `write`, which `cancel` stops: only the writers of `sftp` and `ftp` ask.
pub(crate) fn heeded<F: Future>(cancel: &Arc<AtomicBool>, write: F) -> impl Future<Output = F::Output> {
    CANCEL.scope(cancel.clone(), write)
}

/// Whether Cancel was pressed; never outside `heeded`.
pub(crate) fn asked() -> bool {
    CANCEL.try_with(|c| c.load(Ordering::Relaxed)).unwrap_or(false)
}

/// Until Cancel is pressed. Looked at ten times a second: the button only sets a flag.
pub(crate) async fn wait() {
    while !asked() {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// What the writer ends with.
pub(crate) const CANCELLED: crate::source::Error = ("error-cancelled", String::new());
