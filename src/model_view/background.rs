//! Work of the viewer done in a thread of its own (audit 17/11, 6.17): the model on the processor
//! (`model_cpu`), the sharp view and the sheets of a drawing (`cad_view`), the sizes of a model
//! (`model_measure::Memo`). The thread leaves its result here and wakes the interface, which
//! takes it at its next frame.

use std::sync::{Arc, Mutex};

/// The results left, oldest first, until taken: the last with `take` (one work at a time, a
/// result not yet taken replaced by the next), all with `drain` (more works at a time).
pub(crate) struct Background<T>(Arc<Mutex<Vec<T>>>);

impl<T> Default for Background<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<T: Send + 'static> Background<T> {
    /// The result left by the last work done, once; the ones left before it are dropped.
    pub(crate) fn take(&self) -> Option<T> {
        let mut done = self.0.lock().unwrap();
        let last = done.pop();
        done.clear();
        last
    }

    /// Every result left, oldest first, once.
    pub(crate) fn drain(&self) -> Vec<T> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }

    /// Only the results left for which `keep` is true; the others dropped now.
    pub(crate) fn retain(&self, keep: impl FnMut(&T) -> bool) {
        self.0.lock().unwrap().retain(keep);
    }

    /// `work` in a thread called `name`; its result left, then `wake`.
    pub(crate) fn run(&self, name: &str, work: impl FnOnce() -> T + Send + 'static, wake: impl FnOnce() + Send + 'static) {
        let done = self.0.clone();
        crate::logging::spawn_named(name, move || {
            let result = work();
            done.lock().unwrap().push(result);
            wake();
        });
    }

    /// `run`, with `lost` left if `work` panics (the panic hook still writes it to
    /// the log): the interface takes it as work that could not be done, instead of waiting for
    /// it until the app is closed.
    pub(crate) fn run_or(&self, name: &str, lost: T, work: impl FnOnce() -> T + Send + 'static, wake: impl FnOnce() + Send + 'static) {
        self.run(name, move || std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or(lost), wake);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::Background;

    /// The result comes once, after the wake; nothing before the work is done.
    #[test]
    fn the_result_comes_once_after_the_wake() {
        let b = Background::default();
        assert_eq!(b.take(), None);
        let (tx, rx) = mpsc::channel();
        b.run("background-test", || 7, move || tx.send(()).unwrap());
        rx.recv_timeout(Duration::from_secs(30)).expect("woken");
        assert_eq!(b.take(), Some(7));
        assert_eq!(b.take(), None);
    }

    /// A result not taken is replaced by the next one, as the copies this type replaced did.
    #[test]
    fn a_result_not_taken_is_replaced() {
        let b = Background::default();
        for n in [1, 2] {
            let (tx, rx) = mpsc::channel();
            b.run("background-test", move || n, move || tx.send(()).unwrap());
            rx.recv_timeout(Duration::from_secs(30)).expect("woken");
        }
        assert_eq!(b.take(), Some(2));
        assert_eq!(b.take(), None);
    }

    /// More works at a time: every result, oldest first, once.
    #[test]
    fn every_result_drained() {
        let b = Background::default();
        for n in [1, 2] {
            let (tx, rx) = mpsc::channel();
            b.run("background-test", move || n, move || tx.send(()).unwrap());
            rx.recv_timeout(Duration::from_secs(30)).expect("woken");
        }
        assert_eq!(b.drain(), vec![1, 2]);
        assert!(b.drain().is_empty());
    }

    /// Audit 6.17: a work that panicked left nothing and woke nobody, and the viewer waited for
    /// it until the app was closed. Now `lost` is left, and the interface woken.
    #[test]
    fn a_work_that_panics_leaves_what_was_lost() {
        let b = Background::default();
        let (tx, rx) = mpsc::channel();
        b.run_or("background-test", None, || -> Option<u8> { panic!("a panic of the test") }, move || tx.send(()).unwrap());
        rx.recv_timeout(Duration::from_secs(30)).expect("woken after the panic");
        assert_eq!(b.take(), Some(None));
        // Without a panic, the result.
        let (tx, rx) = mpsc::channel();
        b.run_or("background-test", None, || Some(3), move || tx.send(()).unwrap());
        rx.recv_timeout(Duration::from_secs(30)).expect("woken");
        assert_eq!(b.take(), Some(Some(3)));
    }
}
