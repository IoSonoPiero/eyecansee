//! Tests only: waiting for something to happen (a frame painted, a result arrived), with one time
//! limit for all of them (audit P.7: the same loop with its own limit was written in many tests).
//! On the CI (`CI` set, as GitHub sets it and `tools/build-appimage.sh` passes into its container)
//! the tests run beside each other on a few cores: the limit is three times as long there.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The usual limit, in seconds: a safety net for what never comes, not a time the tests are held to.
/// With 10 s tests failed on a computer busy with other work (Piero, 24/12).
pub(crate) const SECS: u64 = 60;

/// `secs`, three times as long on the CI.
pub(crate) fn limit(secs: u64) -> Duration {
    Duration::from_secs(if std::env::var_os("CI").is_some() { secs * 3 } else { secs })
}

/// A wait started now: `check` in each turn of the loop fails the test once the limit is past.
pub(crate) struct Wait {
    start: Instant,
    limit: Duration,
}

impl Wait {
    /// With the usual limit, `SECS`.
    pub(crate) fn new() -> Self {
        Self::within(SECS)
    }

    /// With a limit of `secs` (three times as long on the CI).
    pub(crate) fn within(secs: u64) -> Self {
        Wait { start: Instant::now(), limit: limit(secs) }
    }

    /// The limit is past: for a loop that ends there and leaves the asserts after it to say what
    /// was not reached (and print what was seen), instead of failing at once as `check` does.
    pub(crate) fn over(&self) -> bool {
        self.start.elapsed() >= self.limit
    }

    /// Waits until `done`, asked every millisecond; past the limit the test fails, saying `what`.
    #[track_caller]
    pub(crate) fn until(&self, what: &str, done: impl Fn() -> bool) {
        while !done() {
            self.check(|| what.into());
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Fails the test, saying `what` was not reached, once the limit is past.
    #[track_caller]
    pub(crate) fn check(&self, what: impl FnOnce() -> String) {
        let took = self.start.elapsed();
        assert!(took < self.limit, "not reached in {took:.1?}: {}", what());
    }
}

/// What `probe` found (`ffmpeg::probed`, `ffmpeg::copy_probed`), once FFmpeg is looked at: the live
/// tests asked for ever where it never ends. Every encoder is tried, so its limit is a longer one.
#[track_caller]
pub(crate) fn probed<T>(probe: impl Fn() -> Option<T>) -> T {
    let wait = Wait::within(5 * SECS);
    loop {
        if let Some(found) = probe() {
            return found;
        }
        wait.check(|| "FFmpeg looked at".into());
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The pieces of a slow server, given by the test one at a time instead of by a clock: the server
/// asks for the next one (`take`), the test sees it asked (`held`) and gives it (`give`).
pub(crate) struct Steps {
    gate: tokio::sync::Semaphore,
    asked: AtomicUsize,
    given: AtomicUsize,
}

impl Default for Steps {
    fn default() -> Self {
        Steps { gate: tokio::sync::Semaphore::new(0), asked: AtomicUsize::new(0), given: AtomicUsize::new(0) }
    }
}

impl Steps {
    /// The server, before a piece: waits until it is given, or at once after `open`.
    pub(crate) async fn take(&self) {
        self.asked.fetch_add(1, Ordering::SeqCst);
        if let Ok(piece) = self.gate.acquire().await {
            piece.forget();
        }
    }

    /// `take` of a server of plain threads.
    pub(crate) fn take_blocking(&self) {
        tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(self.take());
    }

    /// One piece more.
    pub(crate) fn give(&self) {
        self.given.fetch_add(1, Ordering::SeqCst);
        self.gate.add_permits(1);
    }

    /// All the pieces still to come, without waiting any more.
    pub(crate) fn open(&self) {
        self.gate.close();
    }

    /// Whether the server is waiting for a piece not given yet: those given before were sent.
    pub(crate) fn held(&self) -> bool {
        !self.gate.is_closed() && self.asked.load(Ordering::SeqCst) > self.given.load(Ordering::SeqCst)
    }
}

/// The file at `path` as if last written an hour ago: written again, its time is another one at
/// once, whatever the steps of the disk's clock.
pub(crate) fn an_hour_old(path: &std::path::Path) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(std::time::SystemTime::now() - Duration::from_secs(3600)).unwrap();
}

#[test]
fn the_limit_is_kept() {
    Wait::new().check(|| "in time".into());
    Wait::new().until("done", || true);
    assert!(!Wait::new().over());
    let late = Wait { start: Instant::now() - limit(SECS), limit: limit(SECS) };
    assert!(late.over());
    let failed = std::panic::catch_unwind(|| late.check(|| "late".into())).unwrap_err();
    assert!(failed.downcast_ref::<String>().is_some_and(|m| m.ends_with(": late")), "{failed:?}");
    assert_eq!(probed(|| Some(1)), 1);
    let failed = std::panic::catch_unwind(|| late.until("never", || false)).unwrap_err();
    assert!(failed.downcast_ref::<String>().is_some_and(|m| m.ends_with(": never")), "{failed:?}");
}
