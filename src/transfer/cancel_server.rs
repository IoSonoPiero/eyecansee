//! Cancel of a paste to a server (ANNSRV, 25/12), against the servers of the tests: who writes stops
//! at once, without the pieces already read, and what it wrote goes without waiting for those on
//! their way. Made-up names and contents.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::*;
use crate::sftp::tests::fake;

#[derive(Clone, Copy, Debug)]
struct How {
    cut: bool,
    /// Over a file there.
    over: bool,
}

const HOWS: [How; 4] = [How { cut: false, over: false }, How { cut: true, over: false }, How { cut: false, over: true }, How { cut: true, over: true }];
const THEIRS: &[u8] = b"theirs, there before";

/// A folder of this computer with the file to paste.
struct From(PathBuf);

impl From {
    fn new(name: &str) -> From {
        static MADE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("eyecansee-cancel-server-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::File::create(dir.join(name)).unwrap();
        From(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for From {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn store(dir: &Path) -> Store {
    Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap())
}

/// `name` of `from` pasted in the folder `to` of `op`.
async fn paste(from: &From, name: &str, (op, to): (&Store, &str), how: How, p: &Progress) -> (Vec<String>, Result<(), Error>) {
    let clip = Clip { op: store(&from.0), base: "test-cancel-a://".into(), paths: vec![name.to_string()], cut: how.cut, text: String::new() };
    Box::pin(run(&clip, op, "test-cancel-b://", to, &HashMap::from([(name.to_string(), Choice::Replace)]), p)).await
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
}

/// What a paste stopped by Cancel at any moment must have left: all of it or nothing, as it says;
/// the original of a move there until the file is whole at the other end, the file replaced as it
/// was until then; nothing else. Whether it arrived.
async fn coherent(from: &From, name: &str, (op, to): (&Store, &str), how: How, (ours, theirs, r): (&[u8], &[u8], &Result<(), Error>), what: &str) -> bool {
    let size = ours.len();
    let there = op.read(&format!("{to}{name}")).await.ok();
    match r {
        Ok(()) => assert!(there.as_deref() == Some(ours), "{what}: said done, there {:?}", there.map(|t| t.len())),
        Err(e) => {
            assert_eq!(e.0, "error-cancelled", "{what}: {e:?}");
            assert!(there.as_deref() == how.over.then_some(theirs), "{what}: said cancelled, there {:?}", there.map(|t| t.len()));
        }
    }
    let original = std::fs::metadata(from.path(name)).map(|m| m.len()).ok();
    assert_eq!(original, (!how.cut || r.is_err()).then_some(size as u64), "{what}: {r:?}, the original");
    r.is_ok()
}

/// Three pieces and a bit.
static SMALL: &[u8] = &[7; 100 << 10];

/// A paste to `/up/held-big.jpg` of the SFTP server, 16 MiB, the server holding the first piece; then
/// Cancel, pressed with chunks waiting in every hand, and `then`. Nothing may be left of it.
async fn held(how: How, op: &Store, world: &Arc<fake::World>, then: impl AsyncFnOnce()) {
    const NAME: &str = "held-big.jpg";
    let from = From::new(NAME);
    std::fs::File::options().write(true).open(from.path(NAME)).unwrap().set_len(16 << 20).unwrap();
    if how.over {
        world.steps.give();
        op.write_chunks(&format!("up/{NAME}"), THEIRS.len() as u64, crate::replace::whole(THEIRS.to_vec())).await.unwrap();
    }
    let before = world.up();
    let p = Progress::default();
    let cancel = async {
        let wait = crate::test_wait::Wait::within(60);
        // As many as the channels take: no more is read until the server writes.
        while p.done.load(Ordering::Relaxed) < 6 << 20 || !world.steps.held() {
            wait.check(|| "chunks read and not written".into());
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        p.cancel.store(true, Ordering::Relaxed);
        then().await;
    };
    let ((gone, r), ()) = tokio::join!(paste(&from, NAME, (op, "up/"), how, &p), cancel);
    assert_eq!(r.as_ref().map_err(|e| e.0), Err("error-cancelled"), "{how:?}");
    assert!(gone.is_empty(), "{how:?}: {gone:?} gone");
    assert_eq!(world.up(), before, "{how:?}: left there");
    assert_eq!(world.wrote(NAME).as_deref(), how.over.then_some(THEIRS), "{how:?}: the file there");
    assert_eq!(std::fs::metadata(from.path(NAME)).unwrap().len(), 16 << 20, "{how:?}: the original");
}

/// Every session over: all that was sent has come.
async fn over(op: Store, world: &fake::World) {
    drop(op);
    let wait = crate::test_wait::Wait::within(60);
    while world.over.load(Ordering::SeqCst) < world.connections.load(Ordering::SeqCst) {
        wait.check(|| "the sessions over".into());
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
}

/// No piece goes to the server after Cancel, of those read before: only the ones on their way,
/// `IN_FLIGHT` and the rest of a chunk (1 MiB, 32 pieces).
#[test]
fn annsrv_no_piece_goes_after_cancel() {
    rt().block_on(async {
        for how in HOWS {
            let (server, world) = fake::start(&[]).await;
            let op = Store::Sftp(server);
            held(how, &op, &world, async || world.steps.open()).await;
            over(op, &world).await;
            let writes = world.writes.load(Ordering::SeqCst);
            assert!(writes <= 16 + 32 + usize::from(how.over), "{how:?}: {writes} pieces");
        }
    });
}

/// The paste ends while the server still holds the first piece: the file goes on a new connection.
#[test]
fn annsrv_cancel_does_not_wait_for_the_pieces_on_their_way() {
    rt().block_on(async {
        for how in HOWS {
            let (server, world) = fake::start(&[]).await;
            let op = Store::Sftp(server);
            held(how, &op, &world, async || ()).await;
            assert!(world.steps.held(), "{how:?}: the first piece was given");
            world.steps.open();
            over(op, &world).await;
            // Asked of the first connection too, it would have waited for its silence (20 s).
            assert_eq!(world.removes.load(Ordering::SeqCst), 1, "{how:?}: deletions asked");
        }
    });
}

/// No second connection let in: the file goes on the first one, once the server goes on, and that
/// one stays in use.
#[test]
fn annsrv_no_new_connection_and_nothing_is_left() {
    rt().block_on(async {
        for how in HOWS {
            let (server, world) = fake::start(&[]).await;
            let op = Store::Sftp(server);
            world.alone.store(true, Ordering::SeqCst);
            let refused = async || {
                let wait = crate::test_wait::Wait::within(60);
                while world.refused.load(Ordering::SeqCst) == 0 {
                    wait.check(|| "a new connection refused".into());
                    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
                }
                world.steps.open();
            };
            held(how, &op, &world, refused).await;
            assert!(op.exists("up/a.jpg").await, "{how:?}: no connection in use");
        }
    });
}

/// Cancel at each request of a paste, the last ones too: arrived or cancelled, never half of each.
/// Also where the hidden file is not renamed, and is copied under its name.
#[test]
fn annsrv_cancel_at_any_moment_on_sftp() {
    const NAME: &str = "any.jpg";
    rt().block_on(async {
        let refused = HOWS.into_iter().filter(|h| !h.over).map(|h| (h, fake::Renames::Refused));
        for (how, renames) in HOWS.into_iter().map(|h| (h, fake::Renames::Done)).chain(refused) {
            let (mut arrived, mut cancelled) = (0, 0);
            for n in 0.. {
                assert!(n < 100, "{how:?}: no end");
                let (server, world) = fake::start(&[]).await;
                *world.renames.lock().unwrap() = renames;
                let op = Store::Sftp(server);
                let from = From::new(NAME);
                std::fs::write(from.path(NAME), SMALL).unwrap();
                if how.over {
                    op.write_chunks(&format!("up/{NAME}"), THEIRS.len() as u64, crate::replace::whole(THEIRS.to_vec())).await.unwrap();
                }
                let before = world.up();
                let p = Progress::default();
                let cancel = p.cancel.clone();
                *world.at_request.lock().unwrap() = Some((n, Box::new(move || cancel.store(true, Ordering::Relaxed))));
                let (_, r) = paste(&from, NAME, (&op, "up/"), how, &p).await;
                let reached = world.at_request.lock().unwrap().take().is_none();
                let what = format!("{how:?}, Cancel at request {n}");
                let whole = coherent(&from, NAME, (&op, "up/"), how, (SMALL, THEIRS, &r), &what).await;
                let extra: Vec<String> = world.up().into_iter().filter(|n| !before.contains(n) && n != NAME).collect();
                assert!(extra.is_empty(), "{what}: left {extra:?}");
                if !reached {
                    assert!(whole, "{what}: never pressed");
                    break;
                }
                if whole { arrived += 1 } else { cancelled += 1 }
            }
            assert!(arrived > 0 && cancelled > 0, "{how:?}: {arrived} arrived, {cancelled} cancelled");
        }
    });
}

/// Cancel at each look of who writes by path, up to after the last piece, on this computer's disk
/// (a network drive of Windows is written so) and in a folder of gvfs, where a paste replaces
/// nothing: the pieces read and not yet written stop there.
#[test]
fn annsrv_cancel_at_any_moment_by_path() {
    const NAME: &str = "any.jpg";
    // Five pieces.
    let ours: Vec<u8> = (0..5usize << 20).map(|i| (i % 251) as u8).collect();
    // The mount's name has a ':' no Windows path may hold.
    let gvfs = HOWS.into_iter().filter(|h| cfg!(unix) && !h.over).map(|h| (h, "gvfs/smb-share:server=made-up,share=x/"));
    rt().block_on(async {
        for (how, to) in HOWS.into_iter().map(|h| (h, "")).chain(gvfs) {
            let (mut arrived, mut cancelled) = (0, 0);
            for n in 0.. {
                let what = format!("{how:?} in {to:?}, Cancel at look {n}");
                assert!(n < 100, "{what}: no end");
                let (from, there) = (From::new(NAME), From::new("other.jpg"));
                std::fs::write(from.path(NAME), &ours).unwrap();
                let dir = there.path(to);
                std::fs::create_dir_all(&dir).unwrap();
                if how.over {
                    std::fs::write(dir.join(NAME), THEIRS).unwrap();
                }
                let names = || std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect::<std::collections::BTreeSet<_>>();
                let (before, op, p) = (names(), store(&there.0), Progress::default());
                crate::paste_stop::tests::press_at(&p.cancel, n);
                let (_, r) = paste(&from, NAME, (&op, to), how, &p).await;
                let pressed = crate::paste_stop::tests::pressed(&p.cancel);
                let whole = coherent(&from, NAME, (&op, to), how, (&ours, THEIRS, &r), &what).await;
                let after = names();
                assert!(after.iter().all(|a| before.contains(a) || a == NAME), "{what}: left {after:?}");
                if !pressed {
                    assert!(whole, "{what}: never pressed");
                    break;
                }
                if whole { arrived += 1 } else { cancelled += 1 }
            }
            // One look before each piece, one after the last.
            assert_eq!((cancelled, arrived), (5, 1), "{how:?} in {to:?}");
        }
    });
}

/// The same on FTP, Cancel pressed as the first bytes are there: the others are mostly sent by then.
#[test]
fn annsrv_cancel_on_ftp_is_all_or_nothing() {
    const NAME: &str = "slow-up.jpg";
    rt().block_on(async {
        for how in HOWS {
            let (target, seen) = crate::ftp::tests::fake::start();
            let op = Store::Ftp(crate::ftp::Server::shared(target));
            let from = From::new(NAME);
            std::fs::write(from.path(NAME), SMALL).unwrap();
            let to = if how.over { "annsrv/" } else { "loop/" };
            let p = Progress::default();
            let cancel = async {
                let wait = crate::test_wait::Wait::within(60);
                while !seen.stored.lock().unwrap().values().any(|f| f.first() == Some(&7)) {
                    wait.check(|| "the first bytes there".into());
                    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
                }
                p.cancel.store(true, Ordering::Relaxed);
            };
            let mut pasting = Box::pin(paste(&from, NAME, (&op, to), how, &p));
            let (_, r) = tokio::select! {
                () = cancel => pasting.await,
                (_, r) = &mut pasting => panic!("{how:?}: ended before Cancel: {r:?}"),
            };
            let whole = coherent(&from, NAME, (&op, to), how, (SMALL, crate::ftp::tests::fake::UNO, &r), &format!("{how:?}")).await;
            let left: Vec<String> = seen.stored.lock().unwrap().keys().cloned().collect();
            assert_eq!(left, if whole { vec![format!("/{to}{NAME}")] } else { vec![] }, "{how:?}");
        }
    });
}

/// Cancel in the middle of a file on FTP, a new one and one over another: who writes ends by itself,
/// cancelled, without a word from the reader (it could come first in a whole paste, and hide it), and
/// what the server had is deleted.
#[test]
fn annsrv_cancel_half_way_on_ftp() {
    rt().block_on(async {
        for (path, over) in [("loop/held-up.jpg", false), ("annsrv/held-up.jpg", true)] {
            let (target, seen) = crate::ftp::tests::fake::start();
            let op = Store::Ftp(crate::ftp::Server::shared(target));
            let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
            // Two pieces of four, and no more until the end.
            let (tx, rx) = tokio::sync::mpsc::channel(4);
            for _ in 0..2 {
                tx.try_send(Ok(vec![7u8; 1 << 20].into())).unwrap();
            }
            let press = async {
                let wait = crate::test_wait::Wait::within(60);
                while !seen.steps.held() {
                    wait.check(|| "the file begun".into());
                    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
                }
                cancel.store(true, Ordering::Relaxed);
                seen.steps.open();
                // The reader ends only once the file is deleted: it is not what stopped the writer.
                while seen.deles.lock().unwrap().is_empty() {
                    wait.check(|| "the file deleted".into());
                    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
                }
                drop(tx);
            };
            let write = crate::paste_stop::heeded(&cancel, crate::replace::write_replacing(&op, path, 4 << 20, rx, Some(over), None, None));
            let (r, ()) = tokio::join!(Box::pin(write), press);
            assert_eq!(r.map(drop), Err(crate::paste_stop::CANCELLED), "{path}");
            assert!(seen.stored.lock().unwrap().is_empty(), "{path}: left there");
            assert_eq!(op.read(path).await.ok().as_deref(), over.then_some(crate::ftp::tests::fake::UNO), "{path}: the file there");
        }
    });
}

/// A line of `RATE` bytes a second, one for all the connections, each way.
static RATE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static LINE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn narrow(mut from: tokio::net::tcp::OwnedReadHalf, mut to: tokio::net::tcp::OwnedWriteHalf, _: std::time::Duration) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buf = vec![0; 8 << 10];
    while let Ok(n @ 1..) = from.read(&mut buf).await {
        {
            let _mine = LINE.lock().await;
            tokio::time::sleep(std::time::Duration::from_secs_f64(n as f64 / RATE.load(Ordering::Relaxed) as f64)).await;
        }
        if to.write_all(&buf[..n]).await.is_err() {
            return;
        }
    }
}

/// How long a paste goes on after Cancel, pressed 3 s after its first bytes got there, on the
/// servers of the tests: SFTP behind a slow line, FTP that takes 320 KiB a second.
#[test]
#[ignore = "a measure"]
fn annsrv_cancel_measure() {
    let measured = async |what: &str, op: &Store, to: &str, name: &str, there: &dyn Fn() -> bool| {
        let from = From::new(name);
        std::fs::File::options().write(true).open(from.path(name)).unwrap().set_len(64 << 20).unwrap();
        let p = Progress::default();
        let cancel = async {
            while !there() {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            p.cancel.store(true, Ordering::Relaxed);
            Instant::now()
        };
        let (at, (_, r)) = tokio::join!(cancel, paste(&from, name, (op, to), HOWS[0], &p));
        println!("{what}: ended {:.1} s after Cancel: {r:?}", at.elapsed().as_secs_f32());
    };
    rt().block_on(async {
        let (target, seen) = crate::ftp::tests::fake::start();
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        measured("FTP, 320 KiB/s", &op, "loop/", "slow-up.jpg", &|| seen.stored.lock().unwrap().values().any(|f| !f.is_empty())).await;
        println!("FTP: left {:?}", seen.stored.lock().unwrap().keys());
        for kib in [4096, 1024, 256, 100] {
            RATE.store(kib << 10, Ordering::Relaxed);
            for limits in [None, Some(fake::LARGE)] {
                let (server, world) = fake::start_far(std::time::Duration::ZERO, narrow).await;
                *world.limits.lock().unwrap() = limits;
                let op = Store::Sftp(server);
                measured(&format!("SFTP, {kib} KiB/s, large pieces {}", limits.is_some()), &op, "up/", "big.jpg", &|| world.written.lock().unwrap().values().any(|w| !w.is_empty())).await;
                println!("SFTP: {} connections, there {:?}", world.connections.load(Ordering::SeqCst), world.up());
            }
        }
    });
}
