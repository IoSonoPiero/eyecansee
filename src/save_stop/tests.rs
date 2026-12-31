//! A Save as… stopped while its file is written: the file cut short is gone, soon, and nothing else
//! is touched. On an FTP server, slow or mute, with the app: `quit_jobs::tests`.

use std::time::Instant;

use super::*;

/// Where a save stops for `source::HALF_WAY`: the pieces before are sent, those after are not yet.
pub(super) const HELD_AT: usize = 1 << 20;

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Runtime::new().unwrap()
}

tokio::task_local! {
    /// Told when a save of this task stops waiting for its write, which is dropped by then.
    static LET_GO: LetGo;
}

/// For `LET_GO`.
#[derive(Clone, Default)]
struct LetGo(Arc<tokio::sync::Notify>);

impl LetGo {
    async fn wait(&self) {
        tokio::time::timeout(crate::test_wait::limit(60), self.0.notified()).await.expect("the save lets its write go");
    }
}

/// The save has let its write go.
pub(super) fn write_let_go() {
    let _ = LET_GO.try_with(|l| l.0.notify_one());
}

/// Lets the save go on when dropped, also by a panic: held for ever, the test would never end.
struct GoOn(Arc<tokio::sync::Semaphore>);

impl Drop for GoOn {
    fn drop(&mut self) {
        self.0.close();
    }
}

/// On this computer: stopped once its file has something in it; the file gone, the one beside kept.
#[test]
fn a_file_of_this_computer_is_removed() {
    let dir = std::env::temp_dir().join(format!("eyecansee-save-stop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("p")).unwrap();
    std::fs::write(dir.join("p/a.png"), b"the original").unwrap();
    let disk = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let (stop, watched) = (Stop::default(), dir.join("p"));
    let raising = stop.clone();
    let go = Arc::new(tokio::sync::Semaphore::new(0));
    let held = GoOn(go.clone());
    let raiser = std::thread::spawn(move || {
        crate::test_wait::Wait::new().until("something written", || {
            let hidden = std::fs::read_dir(&watched).unwrap().flatten().find(|f| crate::trash::is_paste(&f.file_name().to_string_lossy()));
            hidden.is_some_and(|f| std::fs::metadata(f.path()).is_ok_and(|m| m.len() > 0))
        });
        assert!(!watched.join("a (2).png").exists(), "its name before it is whole");
        raising.raise();
        drop(held);
    });
    // Not whole before the stop: held half way until then.
    let r = rt().block_on(crate::source::HALF_WAY.scope(go, write_free(&disk, "p/a.png", vec![7; 4 << 20], &stop)));
    raiser.join().unwrap();
    let left: Vec<_> = std::fs::read_dir(dir.join("p")).unwrap().map(|f| f.unwrap().file_name()).collect();
    let original = std::fs::read(dir.join("p/a.png")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(r, Err(stopped()));
    assert_eq!((left, original), (vec!["a.png".into()], b"the original".to_vec()));
}

/// Over SFTP, a slow server: the pieces sent before the stop go first, then the deletion.
#[test]
fn a_file_of_an_sftp_server_is_removed() {
    rt().block_on(async {
        let (server, world) = crate::sftp::tests::fake::start(&[]).await;
        let (op, stop) = (Store::Sftp(server), Stop::default());
        let (writing, stopping) = (op.clone(), stop.clone());
        let go = Arc::new(tokio::sync::Semaphore::new(0));
        let write = tokio::spawn(crate::source::HALF_WAY.scope(go.clone(), async move { write_beside(&writing, "up/slow-a.png", vec![7; 16 << 20], &stopping).await }));
        let wait = crate::test_wait::Wait::new();
        let hidden = || world.up().into_iter().find(|n| crate::trash::is_paste(n));
        while hidden().and_then(|n| world.wrote(&n)).is_none_or(|w| w.is_empty()) {
            wait.check(|| "some of the file on the server".into());
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let began = Instant::now();
        stop.raise();
        go.close();
        assert_eq!(write.await.unwrap(), Err(stopped()));
        println!("SFTP: stopped in {:.2?}", began.elapsed());
        assert!(began.elapsed() < crate::test_wait::limit(60), "stopped in {:?}", began.elapsed());
        assert!(!world.up().iter().any(|n| n.contains("slow-a.png")), "the file cut short left: {:?}", world.up());
    });
}

/// Over SFTP, stopped once the server has all of it but answers nothing yet: the write is let go, and
/// the hidden file it was made as is removed, as nothing has its name.
#[test]
fn a_hidden_file_let_go_is_removed() {
    rt().block_on(async {
        let (server, world) = crate::sftp::tests::fake::start(&[]).await;
        let (op, stop, before) = (Store::Sftp(server), Stop::default(), world.up());
        let let_go = LetGo::default();
        let wait = crate::test_wait::Wait::new();
        let stopping = async {
            while !world.steps.held() {
                wait.check(|| "the only piece at the server".into());
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            assert!(world.up().iter().any(|n| crate::trash::is_paste(n)), "{:?}", world.up());
            stop.raise();
            // The server goes on only once the save has let its write go.
            let_go.wait().await;
            world.steps.open();
        };
        let (saved, ()) = tokio::join!(LET_GO.scope(let_go.clone(), write_beside(&op, "up/held-a.png", vec![7; 1000], &stop)), stopping);
        assert_eq!(saved, Err(stopped()));
        assert_eq!(world.up(), before);
    });
}

/// A name taken by someone else's file is never deleted, stopped before or after it is tried; a
/// save already whole when the stop comes stays.
#[test]
fn only_the_file_of_the_save_is_removed() {
    let (target, seen) = crate::ftp::tests::fake::start();
    let ftp = Store::Ftp(crate::ftp::Server::shared(target));
    let stop = Stop::default();
    let rt = rt();
    let written = rt.block_on(write_beside(&ftp, "loop/a.jpg", b"ours".to_vec(), &stop));
    assert_eq!(written, Ok("loop/a (2).jpg".to_string()));
    stop.raise();
    let again = rt.block_on(write_beside(&ftp, "loop/a.jpg", b"ours".to_vec(), &stop));
    assert_eq!(again, Err(stopped()));
    assert_eq!(seen.stored.lock().unwrap().get("/loop/a (2).jpg").map(Vec::as_slice), Some(&b"ours"[..]), "a file saved whole removed");
    assert!(seen.deles.lock().unwrap().is_empty(), "deleted: {:?}", seen.deles.lock().unwrap());
}

/// ALTFIL, 25/12: under gvfs a name is only asked, nothing holds it. Someone else's item that takes it
/// before the file is really opened (here a pipe, whose opening waits for a reader) is not deleted
/// by a save stopped right then; nor is a file emptied and deleted by a write whose source failed
/// before its first bytes.
#[cfg(target_os = "linux")]
#[test]
fn under_gvfs_only_a_file_really_opened_is_removed() {
    let dir = std::env::temp_dir().join(format!("eyecansee-save-gvfs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mount = dir.join("gvfs/made-up:host=nobody");
    std::fs::create_dir_all(&mount).unwrap();
    std::fs::write(mount.join("theirs.png"), b"theirs").unwrap();
    let disk = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&mount.to_string_lossy())).unwrap());
    assert!(disk.gvfs("new.png"));
    let (stop, pipe, again) = (Stop::default(), mount.join("new.png"), dir.join("same pipe"));
    let (raising, theirs, link) = (stop.clone(), pipe.clone(), again.clone());
    crate::source::arrived::LATE.lock().unwrap().push((pipe.join("opening"), Box::new(move || {
        assert!(std::process::Command::new("mkfifo").arg(&theirs).status().unwrap().success());
        std::fs::hard_link(&theirs, &link).unwrap();
        raising.raise();
    })));
    let (rt, limit) = (rt(), crate::test_wait::limit(60));
    let saved = rt.block_on(async { tokio::time::timeout(limit, write_beside(&disk, "new.png", b"ours".to_vec(), &stop)).await }).expect("the save goes on once stopped");
    let pipe_there = pipe.exists();
    // Lets the opening end, by its other name. Open both ways, which waits for nobody: the save may
    // have been let go before it asked for the opening, and no writer would ever come.
    let _reader = std::fs::File::options().read(true).write(true).open(&again).unwrap();
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    tx.try_send(Err(std::io::Error::other("the reader stopped"))).unwrap();
    let copied = rt.block_on(async { tokio::time::timeout(limit, disk.write_chunks("theirs.png", 4, rx)).await }).expect("the write ends");
    rt.shutdown_timeout(limit);
    let theirs = std::fs::read(mount.join("theirs.png")).ok();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(saved, Err(stopped()));
    assert!(pipe_there, "the item that took the name was deleted");
    assert!(copied.is_err());
    assert_eq!(theirs.as_deref(), Some(&b"theirs"[..]), "the file there was emptied or deleted");
}

/// FERMTA, 25/12: on this computer, stopped while the file, whole, gets its name. The name given,
/// though the save does not know yet: saved, not "stopped" with the file there. Not given yet: the
/// hidden file goes, and the rename that comes after finds nothing to name.
#[test]
fn stopped_as_the_file_gets_its_name() {
    for (moment, saved) in [("named", true), ("naming", false)] {
        let dir = std::env::temp_dir().join(format!("eyecansee-save-stop-{moment}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("p")).unwrap();
        std::fs::write(dir.join("p/a.png"), b"the original").unwrap();
        let disk = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let (stop, limit) = (Stop::default(), crate::test_wait::limit(60));
        let (ended, end) = std::sync::mpsc::channel::<()>();
        let raising = stop.clone();
        crate::source::arrived::LATE.lock().unwrap().push((disk.local_file("p/a (2).png").unwrap().join(moment), Box::new(move || {
            raising.raise();
            // Held until the save has answered.
            let _ = end.recv_timeout(limit);
        })));
        let rt = rt();
        let answer = rt.block_on(write_free(&disk, "p/a.png", vec![7; 1000], &stop));
        drop(ended);
        rt.shutdown_timeout(limit);
        let mut left: Vec<_> = std::fs::read_dir(dir.join("p")).unwrap().flatten().map(|f| (f.file_name().to_string_lossy().into_owned(), f.metadata().unwrap().len())).collect();
        left.sort();
        std::fs::remove_dir_all(&dir).unwrap();
        let original = ("a.png".to_string(), 12);
        if saved {
            assert_eq!(left, [("a (2).png".to_string(), 1000), original], "{moment}");
            assert_eq!(answer, Ok("p/a (2).png".to_string()), "{moment}: the file is there, whole");
        } else {
            assert_eq!((answer, left), (Err(stopped()), vec![original]), "{moment}");
        }
    }
}

/// The same over SFTP: the rename done, its answer still to come.
#[test]
fn stopped_once_renamed_on_an_sftp_server_is_saved() {
    rt().block_on(async {
        let (server, world) = crate::sftp::tests::fake::start(&[]).await;
        let (op, stop, wait) = (Store::Sftp(server), Stop::default(), crate::test_wait::Wait::new());
        let let_go = LetGo::default();
        let stopping = async {
            while !world.steps.held() {
                wait.check(|| "the file renamed".into());
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            stop.raise();
            // The server answers only once the save has let its write go.
            let_go.wait().await;
            world.steps.open();
        };
        let (saved, ()) = tokio::join!(LET_GO.scope(let_go.clone(), write_beside(&op, "up/named-late.png", vec![7; 1000], &stop)), stopping);
        assert_eq!(world.wrote("named-late.png").map(|w| w.len()), Some(1000), "{:?}", world.up());
        assert!(!world.up().iter().any(|n| crate::trash::is_paste(n)), "{:?}", world.up());
        assert_eq!(saved, Ok("up/named-late.png".to_string()));
    });
}

/// The same over FTP, where the file has its own name from the start: the server has all of it, its
/// answer still to come. A whole file is not deleted.
#[test]
fn stopped_once_an_ftp_server_has_it_all_is_saved() {
    let (target, seen) = crate::ftp::tests::fake::start();
    let (op, stop) = (Store::Ftp(crate::ftp::Server::shared(target)), Stop::default());
    let saved = rt().block_on(async {
        let wait = crate::test_wait::Wait::new();
        let stopping = async {
            while !seen.steps.held() {
                wait.check(|| "the file at the server".into());
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            stop.raise();
        };
        tokio::join!(write_beside(&op, "loop/answered-late.png", vec![7; 1000], &stop), stopping).0
    });
    seen.steps.open();
    assert!(seen.deles.lock().unwrap().is_empty(), "deleted: {:?}", seen.deles.lock().unwrap());
    assert_eq!(seen.stored.lock().unwrap().get("/loop/answered-late.png").map(Vec::len), Some(1000));
    assert_eq!(saved, Ok("loop/answered-late.png".to_string()));
}
