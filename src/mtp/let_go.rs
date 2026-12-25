//! EyeCanSee closing while it reads from a phone (the thumbnails of a folder): the file on its way
//! is read to its end and the phone's session closed. Cut off, the phone went on waiting for the
//! rest of the file, and the next program to open it first had to read that away (`leftover`).
//! Not on Windows, where the WPD driver answers for the phone.

use super::*;

/// The most the closing waits for the phones, all together: then they are left as they are.
const LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

impl Phone {
    /// The session of every phone open closed, at exit. Not after "Close EyeCanSee" with a phone
    /// at work (`leaving`), which closes at once.
    pub fn close_all(rt: &tokio::runtime::Runtime) {
        let open: Vec<Arc<Phone>> = PHONES.lock().unwrap().iter().filter_map(|(_, p)| p.upgrade()).filter(|p| p.open.initialized()).collect();
        if open.is_empty() || leaving() {
            return;
        }
        let start = std::time::Instant::now();
        let closed = rt.block_on(async { tokio::time::timeout(LIMIT, futures_util::future::join_all(open.iter().map(|p| p.close_session()))).await });
        log!("phones: {} in {:.2} s", if closed.is_ok() { "sessions closed" } else { "not all sessions closed, left" }, start.elapsed().as_secs_f32());
    }

    /// Its session closed once the call it is answering has ended; none starts after it.
    async fn close_session(&self) {
        let Some((device, _)) = self.open.get() else { return };
        self.closing.store(true, Ordering::Relaxed);
        let _turn = self.turn.lock().await;
        if let Err(e) = device.clone().close().await {
            log!("phone: session not closed: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mtp::paced_tests::step;

    /// EyeCanSee closes while the phone answers a read, another one waiting behind it: the first
    /// ends, the second never reaches the phone, and the session is closed after the first. On
    /// mtp-rs's virtual phone, which answers a closed session with an error.
    #[test]
    fn the_call_under_way_ends_and_the_session_closes() {
        let _one = busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-let-go-{}", std::process::id()));
        std::fs::create_dir_all(root.join("DCIM")).unwrap();
        let (location, store) = crate::mtp::tests::virtual_phone(&root, "let-go");
        let source::Store::Mtp(phone) = &store else { unreachable!() };
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            phone.list("Internal storage/").await.unwrap();
            let (answer, answered) = tokio::sync::oneshot::channel::<()>();
            let mut first = Box::pin(phone.queued("read", "a.jpg", async { drop(answered.await) }));
            let reached = AtomicBool::new(false);
            let mut second = Box::pin(phone.queued("read", "b.jpg", async { reached.store(true, Ordering::Relaxed) }));
            let mut close = Box::pin(phone.close_session());
            assert!(step(&mut first).await.is_pending() && step(&mut second).await.is_pending());
            assert!(step(&mut close).await.is_pending(), "closed with a read under way");
            answer.send(()).unwrap();
            first.await;
            // The turn passes through the second, which gives it back.
            let limit = std::time::Duration::from_secs(crate::test_wait::SECS);
            let done = tokio::time::timeout(limit, async {
                tokio::select! {
                    () = &mut close => true,
                    () = &mut second => false,
                }
            });
            assert_eq!(done.await, Ok(true), "the session not closed after the read");
            assert!(!reached.load(Ordering::Relaxed), "a read begun while closing");
            let device = &phone.open.get().unwrap().0;
            assert!(device.storages().await.is_err(), "the session is still open");
        });
        drop((store, rt));
        mtp_rs::virtual_device::unregister_virtual_device(location);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
