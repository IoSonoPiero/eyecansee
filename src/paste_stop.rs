//! Cancel of a paste, told at once to who writes the file (ANNSRV, 25/12): on a server, and by path,
//! as on a network share, which the system mounts as a folder. Told among
//! the chunks, as an error of the reader, it came after those already read: some 7 MB still went to
//! the server, more than a minute on a line of 100 KB a second.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

tokio::task_local! {
    /// The Cancel of the paste under way in this task.
    static CANCEL: Arc<AtomicBool>;
}

/// `write`, which `cancel` stops. A save is never one, and goes on to its end.
pub(crate) fn heeded<F: Future>(cancel: &Arc<AtomicBool>, write: F) -> impl Future<Output = F::Output> {
    CANCEL.scope(cancel.clone(), write)
}

/// The Cancel of the paste under way here, for a writer on another thread; none outside `heeded`.
#[derive(Clone)]
pub(crate) struct Cancel(Option<Arc<AtomicBool>>);

pub(crate) fn here() -> Cancel {
    Cancel(CANCEL.try_with(Arc::clone).ok())
}

impl Cancel {
    /// Whether it was pressed.
    pub(crate) fn asked(&self) -> bool {
        #[cfg(test)]
        self.0.iter().for_each(tests::look);
        self.0.as_ref().is_some_and(|c| c.load(Ordering::Relaxed))
    }
}

/// Whether Cancel was pressed; never outside `heeded`.
pub(crate) fn asked() -> bool {
    here().asked()
}

/// Until Cancel is pressed. Looked at ten times a second: the button only sets a flag.
pub(crate) async fn wait() {
    while !asked() {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

/// `f`, a folder being read for a copy, or `CANCELLED` as soon as `cancel` is set (audit 30/12
/// T30c.1): looked at between two folders only, Cancel did nothing while a server went on listing one.
/// Not on a phone: a request to it dropped half way leaves its session out of step.
/// `f` on the heap, as in `place_watch::watched`.
pub(crate) async fn unless_cancelled<T>(cancel: &AtomicBool, f: impl Future<Output = Result<T, crate::source::Error>>) -> Result<T, crate::source::Error> {
    let mut f = Box::pin(f);
    loop {
        tokio::select! {
            r = &mut f => return r,
            () = tokio::time::sleep(std::time::Duration::from_millis(100)) => if cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED);
            }
        }
    }
}

/// What the writer ends with.
pub(crate) const CANCELLED: crate::source::Error = ("error-cancelled", String::new());

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The Cancel a test presses by itself, and after how many looks at it.
    static PRESSED_AT: std::sync::Mutex<Vec<(usize, usize)>> = std::sync::Mutex::new(Vec::new());

    /// `cancel` pressed as a writer looks at it once more after `looks` others.
    pub(crate) fn press_at(cancel: &Arc<AtomicBool>, looks: usize) {
        PRESSED_AT.lock().unwrap().push((Arc::as_ptr(cancel) as usize, looks));
    }

    /// No longer; whether it was pressed.
    pub(crate) fn pressed(cancel: &Arc<AtomicBool>) -> bool {
        PRESSED_AT.lock().unwrap().retain(|(c, _)| *c != Arc::as_ptr(cancel) as usize);
        cancel.load(Ordering::Relaxed)
    }

    pub(super) fn look(cancel: &Arc<AtomicBool>) {
        for (_, left) in PRESSED_AT.lock().unwrap().iter_mut().filter(|(c, _)| *c == Arc::as_ptr(cancel) as usize) {
            match left {
                0 => cancel.store(true, Ordering::Relaxed),
                n => *n -= 1,
            }
        }
    }
}
