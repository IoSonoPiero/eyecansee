//! The saves over a file under way when EyeCanSee ends with no ✕ to ask about them: its window dies by
//! itself as the session ends (its Wayland connection cut: `App::closed`, from `on_exit`; X gone, a panic
//! of winit: `Drop for App`), or SIGTERM comes (`mtp::let_go`). Cut there, the photo stayed the one from
//! before. Their end is waited for, in one limit for the whole process: these may come together.
//! Counted by the task that writes, as at SIGTERM no frame may be drawn any more: not Copy, Move,
//! Convert or Save as…, nor what is not written yet. An image kept by an earlier start, being sent
//! again by itself (`kept::start_ui`), stays kept: not counted.
//! Nothing here may panic: a panic may be what ends EyeCanSee.

#[cfg(target_os = "linux")]
pub(crate) mod code;
#[cfg(target_os = "linux")]
pub(crate) mod hold;

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The most the saves are waited for, all together.
const LIMIT: Duration = Duration::from_secs(15);

struct Saves {
    under_way: usize,
    /// When nothing is waited for any more: set by the first that waits.
    until: Option<Instant>,
}

static SAVES: Mutex<Saves> = Mutex::new(Saves { under_way: 0, until: None });
static ENDED: Condvar = Condvar::new();

fn saves() -> MutexGuard<'static, Saves> {
    SAVES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One counted, until it is dropped.
struct One;

impl Drop for One {
    fn drop(&mut self) {
        saves().under_way -= 1;
        ENDED.notify_all();
        #[cfg(target_os = "linux")]
        crate::window_close::log_out::saves_changed();
    }
}

/// The task `save`, counted from now, before it is begun, to its end. While it runs, a shutdown is held
/// back for a moment (`hold`), the desktop is asked not to log out (`window_close::log_out`), and
/// EyeCanSee's own code is kept in memory (`code`).
pub(crate) fn under_way<F: Future>(save: F) -> impl Future<Output = F::Output> {
    saves().under_way += 1;
    let one = One;
    #[cfg(target_os = "linux")]
    crate::window_close::log_out::saves_changed();
    async move {
        let _one = one;
        #[cfg(target_os = "linux")]
        code::keep();
        #[cfg(target_os = "linux")]
        let _held = hold::while_saving();
        save.await
    }
}

/// Whether a save is under way.
pub(crate) fn any() -> bool {
    saves().under_way > 0
}

/// Until no save is under way, or the limit: whether they all ended. At once with none.
pub(crate) fn wait() -> bool {
    let mut now = saves();
    if now.under_way == 0 {
        return true;
    }
    let until = *now.until.get_or_insert_with(|| Instant::now() + LIMIT);
    log!("the end waits for the files being saved");
    #[cfg(test)]
    {
        drop(now);
        crate::replace::seen::meanwhile::run(WAITS);
        now = saves();
    }
    while now.under_way > 0 {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            log!("files still being saved, left");
            return false;
        }
        now = ENDED.wait_timeout(now, left).unwrap_or_else(PoisonError::into_inner).0;
    }
    log!("every file saved");
    true
}

/// `wait`, in a task.
#[cfg(target_os = "linux")]
pub(crate) async fn waited() {
    if saves().under_way > 0 {
        let _ = tokio::task::spawn_blocking(wait).await;
    }
}

/// What `meanwhile` runs as `wait` begins, with a save under way.
#[cfg(test)]
pub(crate) const WAITS: &str = "save_end::wait";

/// The limit set by a test, from now.
#[cfg(test)]
pub(crate) fn ends_in(limit: Duration) {
    saves().until = Some(Instant::now() + limit);
}
