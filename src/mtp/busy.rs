//! The call a phone is answering right now, for the status bar: a call that takes long, and the
//! phone copying or moving a file by itself.

use std::sync::Mutex;

use crate::source;

/// The call a phone is answering right now (what, path, start or last data written): the status
/// bar says when it takes long.
/// A POCO X7 Pro under Windows took 377 s to delete one file (2026-10-28), with everything else queued.
static WAITING: Mutex<Option<(String, String, std::time::Instant)>> = Mutex::new(None);

/// Held by the tests that set `WAITING` or go through a phone call that does (the virtual phone
/// of `aside`), so that one does not read the other's call.
#[cfg(test)]
pub(crate) static TESTS: Mutex<()> = Mutex::new(());

/// The call in `WAITING` while it lasts, cleared however it ends (also dropped half way).
pub(super) struct Waiting;

impl Waiting {
    pub(super) fn start(what: &str, path: &str) -> Self {
        Self::start_at(what, path, std::time::Instant::now())
    }

    /// A call that goes on from `since`: the phone still copying after mtp-rs gave the call up
    /// (`across`), counted from its start, so the status line neither restarts nor disappears.
    pub(super) fn start_at(what: &str, path: &str, since: std::time::Instant) -> Self {
        *WAITING.lock().unwrap() = Some((what.to_string(), path.to_string(), since));
        Waiting
    }

    /// Data of a write reached the phone: a write that moves is not stalled. Writing 555 MB to a
    /// POCO X6 Pro under Windows was one 17 s call, and the stall message came at 15 s (2026-11-11).
    pub(super) fn moved() {
        if let Some((_, _, since)) = WAITING.lock().unwrap().as_mut() {
            *since = std::time::Instant::now();
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        *WAITING.lock().unwrap() = None;
    }
}

/// For the tests of the app without a screen (each in a process of its own, `own_folder`): a
/// phone copying `path` by itself (`working`) since `secs` seconds, until the guard is dropped.
#[cfg(test)]
pub(crate) fn copying_for_tests(path: &str, secs: u64) -> impl Drop {
    Waiting::start_at("copy", path, std::time::Instant::now().checked_sub(std::time::Duration::from_secs(secs)).expect("a clock that old"))
}

/// The phone has been copying or moving one file by itself for long enough to be waited for
/// (`LONG_WORK` seconds): what the user is then offered is a way out of the wait (#354). A file
/// of a few megabytes is done before that, and Cancel or the ✕ stop at its end as always.
pub fn working_long() -> Option<(String, String)> {
    working().filter(|(_, _, secs)| *secs >= LONG_WORK).map(|(what, name, _)| (what, name))
}

/// See `working_long`.
pub const LONG_WORK: u64 = 2;

/// Seconds after which a call still waiting on Windows is taken for WPD's stall: ~340 s
/// unless the cable is unplugged. Calls that are only slow end well before.
pub const STALL_SECS: u64 = 15;

/// The file of a call the phone has not answered for at least `secs` seconds (a write: no data
/// taken for that long), the seconds, and what the call is ("upload": a file being written to the
/// phone, which unplugged would stay there half written; "copy" and "move": done by the phone).
pub fn waiting(secs: u64) -> Option<(String, u64, String)> {
    let w = WAITING.lock().unwrap();
    let (what, path, since) = w.as_ref()?;
    let s = since.elapsed().as_secs();
    (s >= secs).then(|| (source::shown(path).to_string(), s, what.clone()))
}

/// The phone copying or moving a file itself (between its storages it can take minutes,
/// `across`): "copy" or "move", the file, the seconds. Busy, not stalled.
pub fn working() -> Option<(String, String, u64)> {
    let (name, secs, what) = waiting(0)?;
    (what == "copy" || what == "move").then_some((what, name, secs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_call() {
        let _one = super::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let old = WAITING.lock().unwrap().take();
        assert_eq!(waiting(3), None);
        let since = std::time::Instant::now() - std::time::Duration::from_secs(5);
        *WAITING.lock().unwrap() = Some(("delete".to_string(), "DCIM/.trashed-1-a.jpg".to_string(), since));
        assert_eq!(waiting(3).map(|(n, s, what)| (n, s >= 5, what)), Some(("a.jpg".to_string(), true, "delete".to_string())));
        assert_eq!(working(), None, "a delete is not a copy");
        assert_eq!(waiting(30), None);
        *WAITING.lock().unwrap() = Some(("upload".to_string(), "DCIM/b.jpg".to_string(), since));
        assert_eq!(waiting(3).map(|(_, _, what)| what).as_deref(), Some("upload"));
        Waiting::moved();
        assert_eq!(waiting(3), None, "a write whose data moves is not stalled");
        *WAITING.lock().unwrap() = Some(("move".to_string(), "SD/DCIM/v.mp4".to_string(), since));
        assert_eq!(working().map(|(w, n, s)| (w, n, s >= 5)), Some(("move".to_string(), "v.mp4".to_string(), true)));
        *WAITING.lock().unwrap() = old;
    }

    /// WT (audit 17/11, 2.32): two phones answering a call each. The status bar's line names the
    /// call of the phone waiting longest, and it stays there when the other phone answers: one
    /// call for all the phones named the other phone's file, and the first answer dropped both.
    /// No phone: `Phone::new` opens nothing, and the calls end when the test lets them.
    #[test]
    fn two_phones_keep_each_their_call() {
        let _one = super::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let named = || waiting(0).map(|(name, _, what)| (name, what));
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            let (a, b) = (std::sync::Arc::new(crate::mtp::Phone::new("wt-test-a")), std::sync::Arc::new(crate::mtp::Phone::new("wt-test-b")));
            let call = |phone: std::sync::Arc<crate::mtp::Phone>, what: &'static str, path: &'static str| {
                let (started, on) = tokio::sync::oneshot::channel::<()>();
                let (end, ended) = tokio::sync::oneshot::channel::<()>();
                let task = tokio::spawn(async move {
                    phone
                        .queued(what, path, async move {
                            let _ = started.send(());
                            let _ = ended.await;
                        })
                        .await
                });
                (on, end, task)
            };
            let (on_a, end_a, task_a) = call(a, "delete", "DCIM/a.jpg");
            on_a.await.unwrap();
            let (on_b, end_b, task_b) = call(b, "names", "Pictures/b.jpg");
            on_b.await.unwrap();
            assert_eq!(named(), Some(("a.jpg".to_string(), "delete".to_string())), "the phone waiting longest");
            end_b.send(()).unwrap();
            task_b.await.unwrap();
            assert_eq!(named(), Some(("a.jpg".to_string(), "delete".to_string())), "the other phone answered");
            end_a.send(()).unwrap();
            task_a.await.unwrap();
        });
        assert_eq!(named(), None, "both answered");
    }
}
