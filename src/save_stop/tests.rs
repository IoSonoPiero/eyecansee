//! A Save as… stopped while its file is written: the file cut short is gone, soon, and nothing else
//! is touched. On an FTP server, slow or mute, with the app: `quit_jobs::tests`.

use std::time::Instant;

use super::*;

/// Where a save stops for `source::HALF_WAY`: the pieces before are sent, those after are not yet.
pub(super) const HELD_AT: usize = 1 << 20;

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Runtime::new().unwrap()
}

/// On this computer: stopped once its file has something in it; the file gone, the one beside kept.
#[test]
fn a_file_of_this_computer_is_removed() {
    let dir = std::env::temp_dir().join(format!("eyecansee-save-stop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("p")).unwrap();
    std::fs::write(dir.join("p/a.png"), b"the original").unwrap();
    let disk = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
    let (stop, file) = (Stop::default(), dir.join("p/a (2).png"));
    let raising = stop.clone();
    let watched = file.clone();
    let go = Arc::new(tokio::sync::Semaphore::new(0));
    let held = go.clone();
    let raiser = std::thread::spawn(move || {
        crate::test_wait::Wait::new().until("something written", || std::fs::metadata(&watched).is_ok_and(|m| m.len() > 0));
        raising.raise();
        held.close();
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
        while world.wrote("slow-a.png").is_none_or(|w| w.is_empty()) {
            wait.check(|| "some of the file on the server".into());
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
        let began = Instant::now();
        stop.raise();
        go.close();
        assert_eq!(write.await.unwrap(), Err(stopped()));
        println!("SFTP: stopped in {:.2?}", began.elapsed());
        assert!(began.elapsed() < crate::test_wait::limit(60), "stopped in {:?}", began.elapsed());
        assert!(!world.up().iter().any(|n| n == "slow-a.png"), "the file cut short left: {:?}", world.up());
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
