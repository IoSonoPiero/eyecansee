//! While a Save is written, logind is asked to hold back a shutdown or a restart for a moment (its
//! "delay" lock, 5 s at most unless the computer says otherwise), so that the Save may end: the one from
//! before stayed otherwise. Nothing is shown, but in `systemd-inhibit --list`. A log out is not held back
//! here (`window_close::log_out`), nor anything in a Flatpak, which may not talk to logind: there only
//! that and the wait of `save_end` are left.
//! The save never waits for logind: with no answer, or a no, it goes on the same.

use std::sync::Once;

/// Lets the shutdown go when dropped, also with logind's answer still to come.
pub(super) struct Held(tokio::task::AbortHandle);

impl Drop for Held {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// From a task: the lock asked for on one of its own, which keeps it until `Held` is dropped.
pub(super) fn while_saving() -> Held {
    let keep = async {
        match ask().await {
            Ok(_lock) => std::future::pending().await,
            Err(e) => {
                static SAID: Once = Once::new();
                SAID.call_once(|| log!("save: a shutdown is not held back: {e}"));
            }
        }
    };
    Held(tokio::spawn(keep).abort_handle())
}

/// logind's lock: it lasts until the file is closed, by the end of the process too.
#[cfg(not(test))]
async fn ask() -> zbus::Result<zbus::OwnedFd> {
    let conn = zbus::Connection::system().await?;
    let login = zbus::Proxy::new(&conn, "org.freedesktop.login1", "/org/freedesktop/login1", "org.freedesktop.login1.Manager").await?;
    let what = ("shutdown", "EyeCanSee", "A file is being saved", "delay");
    login.call_with_flags("Inhibit", zbus::proxy::MethodFlags::NO_AUTO_START, &what).await?.ok_or(zbus::Error::InvalidReply)
}

/// The tests never ask the logind of this computer.
#[cfg(test)]
use tests::ask;

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{LazyLock, Mutex};

    use tokio::sync::{oneshot, watch};

    use crate::audit_family_1::own_folder;
    use crate::save_end::under_way;

    type Answer = Result<Lock, &'static str>;
    type Saved = Result<(), &'static str>;

    /// The answer to the next that asks; none is a no.
    static ANSWER: Mutex<Option<oneshot::Receiver<Answer>>> = Mutex::new(None);
    /// How many times a lock was asked for, and how many are held now.
    static SEEN: LazyLock<watch::Sender<(usize, usize)>> = LazyLock::new(|| watch::Sender::new((0, 0)));

    /// A lock made up.
    pub(super) struct Lock;

    impl Lock {
        fn new() -> Self {
            SEEN.send_modify(|(_, held)| *held += 1);
            Lock
        }
    }

    impl Drop for Lock {
        fn drop(&mut self) {
            SEEN.send_modify(|(_, held)| *held -= 1);
        }
    }

    pub(super) async fn ask() -> Answer {
        let answer = ANSWER.lock().unwrap().take();
        SEEN.send_modify(|(asked, _)| *asked += 1);
        match answer {
            Some(answer) => answer.await.unwrap_or(Err("made up: gone")),
            None => Err("made up: no logind"),
        }
    }

    /// How many times a lock was asked for in this process.
    pub(crate) fn asked() -> usize {
        SEEN.borrow().0
    }

    /// `f`, with a limit only as a net.
    async fn soon<T>(what: &str, f: impl Future<Output = T>) -> T {
        tokio::time::timeout(crate::test_wait::limit(crate::test_wait::SECS), f).await.unwrap_or_else(|_| panic!("never: {what}"))
    }

    async fn seen(what: &str, now: (usize, usize)) {
        soon(what, async { drop(SEEN.subscribe().wait_for(|s| *s == now).await.unwrap()) }).await;
    }

    /// A Save half way: what lets it end, and its task.
    fn save() -> (oneshot::Sender<Saved>, tokio::task::JoinHandle<Saved>) {
        let (go, gone) = oneshot::channel();
        (go, tokio::spawn(under_way(async { gone.await.unwrap() })))
    }

    /// Held while the Save is half way, and let go once it has ended, failed, or was dropped. In a
    /// process of its own, as the saves of the other tests ask too. On one thread: the test looks only
    /// once the task that asked has gone as far as it can, so a lock let go at once is seen as such.
    #[test]
    fn held_until_the_save_is_over() {
        if own_folder("save_end::hold::tests::held_until_the_save_is_over") {
            return;
        }
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
            for (n, how) in ["ended", "failed", "dropped"].into_iter().enumerate() {
                let (answer, answered) = oneshot::channel();
                *ANSWER.lock().unwrap() = Some(answered);
                let (go, save) = save();
                assert!(answer.send(Ok(Lock::new())).is_ok(), "{how}: nobody asks");
                seen(&format!("{how}: held"), (n + 1, 1)).await;
                match how {
                    "ended" => go.send(Ok(())).unwrap(),
                    "failed" => go.send(Err("made up: disk full")).unwrap(),
                    _ => save.abort(),
                }
                assert_eq!(soon("the save over", save).await.is_err(), how == "dropped");
                seen(&format!("{how}: let go"), (n + 1, 0)).await;
            }
        });
    }

    /// A no, no answer at all, and one that comes once the Save is over: the Save ends the same, and
    /// nothing stays held.
    #[test]
    fn the_save_never_waits_for_the_answer() {
        if own_folder("save_end::hold::tests::the_save_never_waits_for_the_answer") {
            return;
        }
        tokio::runtime::Runtime::new().unwrap().block_on(async {
            for (n, how) in ["no", "never", "late"].into_iter().enumerate() {
                let (mut answer, answered) = oneshot::channel();
                *ANSWER.lock().unwrap() = Some(answered);
                let (go, save) = save();
                seen(&format!("{how}: asked"), (n + 1, 0)).await;
                if how == "no" {
                    let _ = answer.send(Err("made up: no"));
                    go.send(Ok(())).unwrap();
                    assert_eq!(soon("the save over", save).await.unwrap(), Ok(()), "{how}");
                    continue;
                }
                go.send(Ok(())).unwrap();
                assert_eq!(soon("the save over", save).await.unwrap(), Ok(()), "{how}");
                if how == "late" {
                    // Taken or not, it does not stay.
                    drop(answer.send(Ok(Lock::new())));
                    seen("late: let go", (n + 1, 0)).await;
                } else {
                    soon("the question dropped", answer.closed()).await;
                }
            }
        });
    }
}
