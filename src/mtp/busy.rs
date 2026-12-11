//! The call a phone is answering right now, for the status bar: a call that takes long, and the
//! phone copying or moving a file by itself.

use std::sync::Mutex;

use crate::source;

/// A call a phone is answering: the phone's serial, what, path, start or last data written.
type Call = (String, String, String, std::time::Instant);

/// The call each phone is answering right now, one per phone: the status bar says when it takes
/// long. One for all the phones named the other phone's call, and its end dropped both (WT).
/// A POCO X7 Pro under Windows took 377 s to delete one file (2026-10-28), with everything else queued.
static WAITING: Mutex<Vec<Call>> = Mutex::new(Vec::new());

/// Held by the tests that set `WAITING` or go through a phone call that does (the virtual phone
/// of `aside`), so that one does not read the other's call.
#[cfg(test)]
pub(crate) static TESTS: Mutex<()> = Mutex::new(());

/// The call of the phone with this serial in `WAITING` while it lasts, cleared however it ends
/// (also dropped half way).
pub(super) struct Waiting(String);

impl Waiting {
    pub(super) fn start(serial: &str, what: &str, path: &str) -> Self {
        Self::start_at(serial, what, path, std::time::Instant::now())
    }

    /// A call that goes on from `since`: the phone still copying after mtp-rs gave the call up
    /// (`across`), counted from its start, so the status line neither restarts nor disappears.
    pub(super) fn start_at(serial: &str, what: &str, path: &str, since: std::time::Instant) -> Self {
        let mut calls = WAITING.lock().unwrap();
        calls.retain(|(s, ..)| s != serial);
        calls.push((serial.to_string(), what.to_string(), path.to_string(), since));
        Waiting(serial.to_string())
    }

    /// Data of a write reached the phone: a write that moves is not stalled. Writing 555 MB to a
    /// POCO X6 Pro under Windows was one 17 s call, and the stall message came at 15 s (2026-11-11).
    pub(super) fn moved(serial: &str) {
        for (_, _, _, since) in WAITING.lock().unwrap().iter_mut().filter(|(s, ..)| s == serial) {
            *since = std::time::Instant::now();
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        WAITING.lock().unwrap().retain(|(s, ..)| *s != self.0);
    }
}

/// For the tests of the app without a screen (each in a process of its own, `own_folder`): a
/// phone copying `path` by itself (`working`) since `secs` seconds, until the guard is dropped.
#[cfg(test)]
pub(crate) fn copying_for_tests(path: &str, secs: u64) -> impl Drop {
    Waiting::start_at("test", "copy", path, std::time::Instant::now().checked_sub(std::time::Duration::from_secs(secs)).expect("a clock that old"))
}

/// For the tests of the app without a screen: the call `what` of the phone `serial` on `path`
/// unanswered since `secs` seconds, until the guard is dropped (the phone answers).
#[cfg(test)]
pub(crate) fn unanswered_for_tests(serial: &str, what: &str, path: &str, secs: u64) -> impl Drop + use<> {
    Waiting::start_at(serial, what, path, std::time::Instant::now().checked_sub(std::time::Duration::from_secs(secs)).expect("a clock that old"))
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
/// With more than one phone answering a call, the one waiting longest.
pub fn waiting(secs: u64) -> Option<(String, u64, String)> {
    longest(WAITING.lock().unwrap().iter(), secs)
}

/// `waiting` among `calls`: the one waiting longest, the first of those started together.
fn longest<'a>(calls: impl Iterator<Item = &'a Call>, secs: u64) -> Option<(String, u64, String)> {
    let (_, what, path, since) = calls.min_by_key(|(.., since)| *since)?;
    let s = since.elapsed().as_secs();
    (s >= secs).then(|| (source::shown(path).to_string(), s, what.clone()))
}

/// The phone copying or moving a file itself (between its storages it can take minutes,
/// `across`): "copy" or "move", the file, the seconds. Busy, not stalled. A phone copying is
/// found even while another phone waits longer on another call.
pub fn working() -> Option<(String, String, u64)> {
    let (name, secs, what) = longest(WAITING.lock().unwrap().iter().filter(|(_, what, ..)| what == "copy" || what == "move"), 0)?;
    Some((what, name, secs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_call() {
        let _one = super::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let old = std::mem::take(&mut *WAITING.lock().unwrap());
        assert_eq!(waiting(3), None);
        let since = std::time::Instant::now() - std::time::Duration::from_secs(5);
        let call = |serial: &str, what: &str, path: &str| (serial.to_string(), what.to_string(), path.to_string(), since);
        *WAITING.lock().unwrap() = vec![call("s", "delete", "DCIM/.trashed-1-a.jpg")];
        assert_eq!(waiting(3).map(|(n, s, what)| (n, s >= 5, what)), Some(("a.jpg".to_string(), true, "delete".to_string())));
        assert_eq!(working(), None, "a delete is not a copy");
        assert_eq!(waiting(30), None);
        *WAITING.lock().unwrap() = vec![call("s", "upload", "DCIM/b.jpg"), call("t", "upload", "DCIM/c.jpg")];
        assert_eq!(waiting(3).map(|(_, _, what)| what).as_deref(), Some("upload"));
        Waiting::moved("s");
        assert_eq!(waiting(3).map(|(n, ..)| n).as_deref(), Some("c.jpg"), "the data of one phone's write says nothing of the other's");
        Waiting::moved("t");
        assert_eq!(waiting(3), None, "a write whose data moves is not stalled");
        *WAITING.lock().unwrap() = vec![call("s", "move", "SD/DCIM/v.mp4")];
        assert_eq!(working().map(|(w, n, s)| (w, n, s >= 5)), Some(("move".to_string(), "v.mp4".to_string(), true)));
        let older = std::time::Instant::now() - std::time::Duration::from_secs(9);
        *WAITING.lock().unwrap() = vec![("t".to_string(), "delete".to_string(), "DCIM/d.jpg".to_string(), older), call("s", "copy", "SD/DCIM/v.mp4")];
        assert_eq!(working().map(|(w, n, _)| (w, n)), Some(("copy".to_string(), "v.mp4".to_string())), "a phone copying, while another waits longer");
        *WAITING.lock().unwrap() = old;
    }

    /// WT (audit 17/11, 2.32): two phones answering a call each. The status bar's line names the
    /// call of the phone waiting longest, and it stays there when the other phone answers: one
    /// call for all the phones named the other phone's file, and the first answer dropped both.
    /// No phone: `Phone::new` opens nothing, and the calls end when the test lets them.
    #[test]
    fn two_phones_keep_each_their_call() {
        let _one = super::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // The choice of `waiting` among this test's two phones only: other tests' virtual phones
        // may be answering calls meanwhile.
        let named = || longest(WAITING.lock().unwrap().iter().filter(|(s, ..)| s.starts_with("wt-test-")), 0).map(|(name, _, what)| (name, what));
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
