//! A Save as… stopped while its file is written: the file cut short is gone, soon, and nothing else
//! is touched. On an FTP server, slow or mute, with the app: `quit_jobs::tests`.

use std::time::{Duration, Instant};

use super::*;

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
    let raiser = std::thread::spawn(move || {
        crate::test_wait::Wait::new().until("something written", || std::fs::metadata(&watched).is_ok_and(|m| m.len() > 0));
        raising.raise();
    });
    // Large, so that it is not whole before the stop.
    let r = rt().block_on(write_free(&disk, "p/a.png", vec![7; 256 << 20], &stop));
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
        let write = tokio::spawn(async move { write_beside(&writing, "up/slow-a.png", vec![7; 16 << 20], &stopping).await });
        while !world.up().iter().any(|n| n == "slow-a.png") {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        let began = Instant::now();
        stop.raise();
        assert_eq!(write.await.unwrap(), Err(stopped()));
        println!("SFTP: stopped in {:.2?}", began.elapsed());
        assert!(began.elapsed() < Duration::from_secs(15), "stopped in {:?}", began.elapsed());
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
