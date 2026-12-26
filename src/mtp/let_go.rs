//! EyeCanSee closing while it reads from a phone (the thumbnails of a folder): the file on its way
//! is read to its end and the phone's session closed. Cut off, the phone went on waiting for the
//! rest of the file, and the next program to open it first had to read that away (`leftover`).
//! A phone a file is being written to is left as it is: cut off there, it opens again, while the
//! session closed between two windows of the file, and one more begun after it, left it answering
//! nothing (Redmi Note 9 Pro, 25/12). What it had stays under its hidden name (`part`).
//! But after "Close anyway" over a save to a phone: cut off, GNOME opening the phone first reset it
//! out of file transfer. The file is stopped between two windows, what the phone had of it removed,
//! and then the session closed (`stop_and_close_all`).
//! At the end of the desktop's session, on Linux, SIGTERM comes instead of the ✕ (SESTEL): the phones
//! are closed the same way, then the signal does what it always did. A Save under way ends first, or its
//! limit does (`save_end`): it may be going to one of those phones.
//! Not on Windows, where the WPD driver answers for the phone.

use super::*;

/// The most the closing waits for the phones, all together: then they are left as they are.
const LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

/// The most "Close anyway" waits for a phone to stop what is being saved there: the window under way,
/// about 2 s (`paced::WINDOW`), and the removal. Then it is left as it is.
const STOP_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

impl Phone {
    /// `close_all` after "Close anyway": what is being saved to the phones stopped first.
    pub fn stop_and_close_all(rt: &tokio::runtime::Runtime) {
        rt.block_on(Phone::stop_and_close(Phone::all_open()));
    }

    async fn stop_and_close(open: Vec<Arc<Phone>>) {
        if leaving() {
            return;
        }
        let ended = futures_util::future::join_all(open.iter().map(|p| tokio::time::timeout(STOP_LIMIT, p.stop_writing()))).await;
        let (ended, mute): (Vec<_>, Vec<_>) = open.into_iter().zip(ended).partition(|(_, r)| r.is_ok());
        mute.iter().for_each(|(p, _)| log!("phone {}: still writing after {} s, left as it is", p.serial, STOP_LIMIT.as_secs()));
        Phone::close_these(ended.into_iter().map(|(p, _)| p).collect()).await;
    }

    /// The files on their way to it stop, and no other begins; until none is being written, and no
    /// save there is between two of its steps. One whole by then is saved to its end.
    async fn stop_writing(&self) {
        self.ways.stop();
        while self.ways.writing() || crate::save_lock::saving_there(self) {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    /// The session of every phone open closed, at exit. Not after "Close EyeCanSee" with a phone
    /// at work (`leaving`), which closes at once.
    pub fn close_all(rt: &tokio::runtime::Runtime) {
        rt.block_on(Phone::close_these(Phone::all_open()));
    }

    /// `close_all` when SIGTERM comes, on a task of `rt`, once the saves under way have ended
    /// (`save_end`); then the process ends by that signal, as without this. A second one while they are
    /// waited for does nothing: systemd sends it as the launcher of an extracted AppImage dies of the
    /// first, and it cut the Save. Once they have ended, or `rt` is gone, one ends it at once.
    #[cfg(target_os = "linux")]
    pub fn close_all_at_term(rt: &tokio::runtime::Runtime) {
        use tokio::signal::unix::{SignalKind, signal};
        let _in = rt.enter();
        let mut term = match signal(SignalKind::terminate()) {
            Ok(term) => term,
            Err(e) => return log!("SIGTERM not listened for: {e}"),
        };
        let usual = UsualTerm;
        let told = async move {
            term.recv().await;
            log!("SIGTERM: any phone open is closed, then the end");
            crate::save_end::waited().await;
            drop(usual);
        };
        let end = || {
            // SAFETY: a signal to this thread, its action the system's own by now: the process ends.
            unsafe { libc::raise(libc::SIGTERM) };
        };
        rt.spawn(Phone::closed_then(told, Phone::all_open, end));
    }

    /// Once `told`, the phones `open` closed, then `end`.
    #[cfg(target_os = "linux")]
    async fn closed_then(told: impl Future<Output = ()>, open: impl FnOnce() -> Vec<Arc<Phone>>, end: impl FnOnce()) {
        told.await;
        Phone::close_these(open()).await;
        end();
    }

    fn all_open() -> Vec<Arc<Phone>> {
        PHONES.lock().unwrap().iter().filter_map(|(_, p)| p.upgrade()).filter(|p| p.open.initialized()).collect()
    }

    /// The sessions of `open` closed, in `LIMIT` at most.
    async fn close_these(open: Vec<Arc<Phone>>) {
        if open.is_empty() || leaving() {
            return;
        }
        let start = std::time::Instant::now();
        let closed = tokio::time::timeout(LIMIT, futures_util::future::join_all(open.iter().map(|p| p.close_session()))).await;
        log!("phones: {} in {:.2} s", if closed.is_ok() { "sessions closed" } else { "not all sessions closed, left" }, start.elapsed().as_secs_f32());
    }

    /// Its session closed once the call it is answering has ended; none starts after it
    /// (`take_turn`). Nothing, at once, with a file on its way to it.
    async fn close_session(&self) {
        let Some((device, _)) = self.open.get() else { return };
        if self.ways.sending() {
            log!("phone {}: a file on its way to it, its session left as it is", self.serial);
            return;
        }
        self.closing.store(true, Ordering::Relaxed);
        let _turn = self.turn.lock().await;
        if let Err(e) = device.clone().close().await {
            log!("phone: session not closed: {e}");
        }
    }
}

#[cfg(test)]
impl Phone {
    /// `stop_and_close` has asked its files to stop.
    pub(crate) fn asked_to_stop(&self) -> bool {
        self.ways.stopped()
    }

    /// Whether its session is open, asked of the phone.
    pub(crate) async fn session_open(&self) -> bool {
        self.open.get().unwrap().0.storages().await.is_ok()
    }
}

/// Dropped, SIGTERM ends the process again: tokio leaves its own handler for ever, which with nobody
/// listening does nothing.
#[cfg(target_os = "linux")]
struct UsualTerm;

#[cfg(target_os = "linux")]
impl Drop for UsualTerm {
    fn drop(&mut self) {
        // SAFETY: the system's own action for a signal, no function of ours.
        unsafe { libc::signal(libc::SIGTERM, libc::SIG_DFL) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mtp::paced_tests::step;
    use std::pin::Pin;
    use tokio::sync::Notify;

    type Chunks = tokio::sync::mpsc::UnboundedSender<std::io::Result<Bytes>>;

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

    /// SESTEL: the desktop's session ends. The signal comes, the phone is closed, and only then
    /// the end of the process is asked. Before, it died there with the phone's session open.
    #[cfg(target_os = "linux")]
    #[test]
    fn at_the_signal_the_phone_is_closed_then_the_end() {
        let _one = busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-let-go-term-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let (location, store) = crate::mtp::tests::virtual_phone(&root, "let-go-term");
        let source::Store::Mtp(phone) = &store else { unreachable!() };
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            phone.list("Internal storage/").await.unwrap();
            let device = &phone.open.get().unwrap().0;
            let (signal, told) = tokio::sync::oneshot::channel::<()>();
            let ended = AtomicBool::new(false);
            let end = || {
                // Asked of the phone from another thread, as this one is the runtime's.
                let here = tokio::runtime::Handle::current();
                let open = std::thread::scope(|s| s.spawn(|| here.block_on(device.storages()).is_ok()).join().unwrap());
                assert!(!open, "the end asked with the phone still open");
                ended.store(true, Ordering::Relaxed);
            };
            let mut term = Box::pin(Phone::closed_then(async { drop(told.await) }, || vec![phone.clone()], end));
            assert!(step(&mut term).await.is_pending());
            assert!(device.storages().await.is_ok(), "closed before the signal");
            signal.send(()).unwrap();
            term.await;
            assert!(ended.load(Ordering::Relaxed));
        });
        drop((store, rt));
        mtp_rs::virtual_device::unregister_virtual_device(location);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A phone that does not answer (its turn never given back) holds the end for `LIMIT`, on
    /// tokio's clock, which is stopped and goes on by itself when nothing else is left to do.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_phone_that_does_not_answer_holds_the_end_for_the_limit() {
        let _one = busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-let-go-mute-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let (location, store) = crate::mtp::tests::virtual_phone(&root, "let-go-mute");
        let source::Store::Mtp(phone) = &store else { unreachable!() };
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            phone.list("Internal storage/").await.unwrap();
            let _held = phone.turn.lock().await;
            tokio::time::pause();
            let (start, mut ended) = (tokio::time::Instant::now(), None);
            Phone::closed_then(async {}, || vec![phone.clone()], || ended = Some(start.elapsed())).await;
            let ended = ended.expect("the end never asked");
            assert!((LIMIT..LIMIT * 2).contains(&ended), "{ended:?}");
        });
        drop((store, rt));
        mtp_rs::virtual_device::unregister_virtual_device(location);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The signal itself, in a process of its own: with no phone it ends by SIGTERM as any program,
    /// while EyeCanSee runs and after its runtime is gone (a slow end after the ✕).
    #[cfg(target_os = "linux")]
    #[test]
    fn the_process_ends_by_the_signal() {
        use std::os::unix::process::ExitStatusExt;
        const CHILD: &str = "EYECANSEE_LET_GO_CHILD";
        if let Some(when) = std::env::var_os(CHILD) {
            let rt = tokio::runtime::Runtime::new().unwrap();
            Phone::close_all_at_term(&rt);
            let _rt = (when == "running").then_some(rt);
            // SAFETY: a signal to this process, which ends by it.
            unsafe { libc::kill(libc::getpid(), libc::SIGTERM) };
            // Only a net: ended before.
            std::thread::sleep(std::time::Duration::from_secs(60));
            std::process::exit(3);
        }
        let name = format!("{}::the_process_ends_by_the_signal", module_path!().split_once("::").unwrap().1);
        for when in ["running", "gone"] {
            let args = [name.as_str(), "--exact", "--test-threads=1"];
            let out = std::process::Command::new(std::env::current_exe().unwrap()).args(args).env(CHILD, when).output().unwrap();
            assert_eq!(out.status.signal(), Some(libc::SIGTERM), "{when}: {:?}", out.status);
        }
    }

    const MIB: u64 = 1 << 20;
    /// Written in windows: the first is over long before its end.
    const SIZE: u64 = 48 * MIB;
    const FILE: &str = "Internal storage/a.bin";

    fn chunk() -> Bytes {
        Bytes::from(vec![7u8; MIB as usize])
    }

    /// `test` with a virtual phone, its folder, and a file of `SIZE` bytes written to it: the write,
    /// what gives it its chunks, and what tells that it asks for one not given yet.
    fn writing(what: &str, test: impl AsyncFnOnce(&Arc<Phone>, &std::path::Path, Pin<Box<dyn Future<Output = Result<(), Error>> + '_>>, Chunks, &Notify)) {
        let _one = busy::TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let root = std::env::temp_dir().join(format!("eyecansee-let-go-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (location, store) = crate::mtp::tests::virtual_phone(&root, &format!("let-go-{what}"));
        let source::Store::Mtp(phone) = &store else { unreachable!() };
        // On this thread, for a test that stops tokio's clock.
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let asked = Notify::new();
            let data = futures_util::stream::poll_fn(|cx| {
                let chunk = rx.poll_recv(cx);
                if chunk.is_pending() {
                    asked.notify_one();
                }
                chunk
            });
            test(phone, &root, Box::pin(phone.upload(FILE, SIZE, None, data)), tx, &asked).await;
        });
        drop((store, rt));
        mtp_rs::virtual_device::unregister_virtual_device(location);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Chunks given one at a time, each taken, until the phone's turn is held or free as `held`
    /// says; how many.
    async fn give_until(held: bool, phone: &Phone, write: &mut Pin<Box<dyn Future<Output = Result<(), Error>> + '_>>, chunks: &Chunks, asked: &Notify) -> u64 {
        let mut given = 0;
        while given == 0 || phone.turn.try_lock().is_err() != held {
            chunks.send(Ok(chunk())).unwrap();
            given += 1;
            tokio::select! {
                biased;
                r = &mut *write => panic!("ended after {given} MiB: {r:?}"),
                () = asked.notified() => {}
                () = tokio::time::sleep(crate::test_wait::limit(60)) => panic!("chunk {given} not taken"),
            }
        }
        assert!(given < SIZE / MIB, "never {}", if held { "in a window" } else { "between two windows" });
        given
    }

    /// MTPMUTO: EyeCanSee closes while a file goes to the phone (Convert to a phone, the desktop's
    /// session ended), in a window or between two: nothing is waited for, the session stays open
    /// and the file goes on. Closed between two windows, a real phone was left mute. The file
    /// whole, or its write dropped, the session closes again.
    #[test]
    fn a_phone_being_written_to_is_left_as_it_is() {
        for held in [true, false] {
            writing(&format!("left-{held}"), async |phone, root, mut write, chunks, asked| {
                let given = give_until(held, phone, &mut write, &chunks, asked).await;
                assert!(step(&mut Box::pin(phone.close_session())).await.is_ready(), "waited for, held: {held}");
                for _ in given..SIZE / MIB {
                    chunks.send(Ok(chunk())).unwrap();
                }
                drop(chunks);
                assert_eq!(write.await, Ok(()), "held: {held}");
                assert_eq!(std::fs::metadata(root.join("a.bin")).unwrap().len(), SIZE);
                let device = &phone.open.get().unwrap().0;
                assert!(device.storages().await.is_ok(), "the session is closed");
                phone.close_session().await;
                assert!(device.storages().await.is_err(), "not closed with the file whole");
            });
        }
        writing("dropped", async |phone, _, mut write, chunks, asked| {
            give_until(false, phone, &mut write, &chunks, asked).await;
            assert!(phone.ways.sending());
            drop(write);
            assert!(!phone.ways.sending(), "still counted, its write dropped");
        });
    }

    /// TELCHIU: "Close anyway" with a file on its way to the phone. Asked in a window or between two, it
    /// stops where a window ends, never inside one: what the phone had of it goes, it is an error and
    /// not a save, and the session is closed after it. No other file begins.
    #[test]
    fn a_file_stops_between_two_windows_and_the_session_closes() {
        let mut first = 0;
        for held in [false, true] {
            writing(&format!("stopped-{held}"), async |phone, root, mut write, chunks, asked| {
                let mut given = give_until(held, phone, &mut write, &chunks, asked).await;
                if !held {
                    first = given;
                }
                let mut close = Box::pin(Phone::stop_and_close(vec![phone.clone()]));
                assert!(step(&mut close).await.is_pending(), "closed with the file on its way, held: {held}");
                let r = loop {
                    chunks.send(Ok(chunk())).unwrap();
                    given += 1;
                    tokio::select! {
                        biased;
                        r = &mut write => break r,
                        () = asked.notified() => {}
                        () = tokio::time::sleep(crate::test_wait::limit(60)) => panic!("chunk {given} not taken"),
                    }
                };
                assert_eq!((r.is_err(), given), (true, first + 1), "held: {held}: {r:?}");
                assert_eq!(std::fs::read_dir(root).unwrap().count(), 0, "held: {held}: a piece left");
                close.await;
                assert!(!phone.session_open().await, "held: {held}: the session is still open");
            });
        }
        writing("stopped-before", async |phone, root, write, _chunks, _| {
            phone.list("Internal storage/").await.unwrap();
            phone.ways.stop();
            assert!(write.await.is_err(), "a file begun while closing");
            assert_eq!(std::fs::read_dir(root).unwrap().count(), 0);
        });
    }

    /// A phone whose window never ends holds "Close anyway" for `STOP_LIMIT`, on tokio's clock,
    /// stopped; then it is left as it is, its session not closed over the file.
    #[test]
    fn a_window_that_never_ends_holds_close_anyway_for_the_limit() {
        writing("stuck", async |phone, _, mut write, chunks, asked| {
            give_until(true, phone, &mut write, &chunks, asked).await;
            tokio::time::pause();
            let start = tokio::time::Instant::now();
            tokio::select! {
                biased;
                r = &mut write => panic!("ended: {r:?}"),
                () = Phone::stop_and_close(vec![phone.clone()]) => {}
            }
            let took = start.elapsed();
            assert!((STOP_LIMIT..STOP_LIMIT * 2).contains(&took), "{took:?}");
            assert!(!phone.closing.load(Ordering::Relaxed) && phone.ways.sending(), "closed over the file");
        });
    }

    /// The other half: a file whose write began just after `close_session` looked. Once closing, no
    /// call for it begins, whatever comes next: a chunk (a window), an error of its source (the
    /// write given up) or its end.
    #[test]
    fn no_window_begins_once_closing() {
        for (what, next) in [("chunk", Some(Ok(chunk()))), ("error", Some(Err(std::io::Error::other("made up")))), ("end", None)] {
            writing(what, async |phone, root, mut write, chunks, asked| {
                give_until(false, phone, &mut write, &chunks, asked).await;
                let on_phone = || std::fs::read_dir(root).unwrap().flatten().map(|f| f.metadata().unwrap().len()).sum::<u64>();
                let there = on_phone();
                phone.closing.store(true, Ordering::Relaxed);
                if let Some(next) = next {
                    chunks.send(next).unwrap();
                }
                drop(chunks);
                // One step is enough: a call begun holds the turn, or is already over.
                assert!(step(&mut write).await.is_pending(), "{what}: the write went on");
                assert!(phone.turn.try_lock().is_ok(), "{what}: a call begun");
                assert_eq!(on_phone(), there, "{what}: written");
            });
        }
    }
}
