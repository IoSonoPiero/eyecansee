//! The viewer's requests to the engine ahead of the thumbnails (PDF35).

use std::sync::Mutex;
use std::time::Duration;

/// The viewer's requests waiting for the engine or being answered: the thumbnails wait for them
/// (`after_viewer`), so that the pages on screen come first (PDF35). A count, not a queue: one
/// thumbnail may slip in between two pages of the viewer.
pub(crate) struct Ahead {
    viewer: Mutex<u32>,
    done: std::sync::Condvar,
    /// How many times a thumbnail found requests of the viewer, and waits for them.
    #[cfg(test)]
    pub(super) waiting: std::sync::atomic::AtomicU32,
}

/// The longest a thumbnail waits for the viewer: a page of the viewer takes 20 s at most.
const BEHIND: Duration = Duration::from_secs(25);

impl Ahead {
    pub(crate) const fn new() -> Self {
        Ahead {
            viewer: Mutex::new(0),
            done: std::sync::Condvar::new(),
            #[cfg(test)]
            waiting: std::sync::atomic::AtomicU32::new(0),
        }
    }

    /// `ask` for the viewer: the thumbnails wait until it has its answer.
    pub(crate) fn first<T>(&self, ask: impl FnOnce() -> T) -> T {
        *self.viewer.lock().unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
        // Counted down also when `ask` panics: a thumbnail never waits for a request gone.
        struct Done<'a>(&'a Ahead);
        impl Drop for Done<'_> {
            fn drop(&mut self) {
                let mut n = self.0.viewer.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                *n = n.saturating_sub(1);
                self.0.done.notify_all();
            }
        }
        let _done = Done(self);
        ask()
    }

    /// Waits while the viewer has requests (at most `wait`).
    pub(crate) fn after(&self, wait: Duration) {
        let n = self.viewer.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        #[cfg(test)]
        self.waiting.fetch_add(u32::from(*n > 0), std::sync::atomic::Ordering::SeqCst);
        let _ = self.done.wait_timeout_while(n, wait, |n| *n > 0);
    }
}

static AHEAD: Ahead = Ahead::new();

/// `ask` for the viewer, ahead of the thumbnails.
pub(crate) fn for_viewer<T>(ask: impl FnOnce() -> T) -> T {
    AHEAD.first(ask)
}

/// Before a thumbnail: the viewer's requests first.
pub(crate) fn after_viewer() {
    AHEAD.after(BEHIND);
}
