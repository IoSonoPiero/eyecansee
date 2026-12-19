//! TFS (19/12): a copy or a save to a server that fails leaves nothing half-written there, as on
//! this computer (`replace::tests::failed_write_leaves_nothing`): a new file being written goes,
//! a file it was replacing stays as it was, nothing hidden is left. Checked by hand until now
//! (`allegati/controllo-file-2026-12-11/copie.md`). Server: `fake.rs`, folder `/up/`.

use bytes::Bytes;

use super::fake;
use crate::replace::write_file;
use crate::source::Store;

/// What `/up/` holds before every write.
const UP: [&str; 2] = ["a.jpg", "full-b.jpg"];

/// The chunks of a copy whose reader stops after the first 4 KiB.
fn broken() -> tokio::sync::mpsc::Receiver<std::io::Result<Bytes>> {
    let (tx, rx) = tokio::sync::mpsc::channel(2);
    tx.try_send(Ok(Bytes::from(vec![1u8; 4096]))).unwrap();
    tx.try_send(Err(std::io::Error::other("the reader stopped"))).unwrap();
    rx
}

/// The chunks of a whole file of `data`.
fn whole(data: Vec<u8>) -> tokio::sync::mpsc::Receiver<std::io::Result<Bytes>> {
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    tx.try_send(Ok(Bytes::from(data))).unwrap();
    rx
}

/// A new file and a file replaced (both as a paste asks, the name seen free or taken, and not
/// known), the reader stopping halfway; then the server full (`fake::FULL`) under a new file and
/// under the new version of a file it replaces. Each time: an error, `/up/` as it was, and the
/// file that was there never emptied.
#[test]
fn a_failed_write_to_a_server_leaves_nothing() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let op = Store::Sftp(server);
        // The fake makes new files in /up/: a write that works stays.
        op.write_chunks("up/made.jpg", 6, whole(b"pasted".to_vec())).await.unwrap();
        assert_eq!(world.up(), ["a.jpg", "full-b.jpg", "made.jpg"]);
        op.delete("up/made.jpg", crate::source::Deletion::Permanent).await.unwrap();
        assert_eq!(world.up(), UP);
        for path in ["up/new.jpg", "up/a.jpg"] {
            for existed in [None, Some(path == "up/a.jpg")] {
                let e = write_file(&op, path, 8192, broken(), existed).await.unwrap_err();
                assert_eq!(e.1, "the reader stopped", "{path} {existed:?}: {e:?}");
                assert_eq!(world.up(), UP, "{path} {existed:?}");
            }
        }
        let big = vec![7u8; 4 << 20];
        let e = op.write_chunks("up/full-new.jpg", big.len() as u64, whole(big.clone())).await.unwrap_err();
        println!("a new file on a full server: {e:?}");
        assert_ne!(e.0, "error-not-found", "the file was never made: the test shows nothing");
        assert_eq!(world.up(), UP);
        let e = write_file(&op, "up/full-b.jpg", big.len() as u64, whole(big), Some(true)).await.unwrap_err();
        println!("a file replaced on a full server: {e:?}");
        assert_ne!(e.0, "error-not-found");
        assert_eq!(world.up(), UP);
        let written = world.written.lock().unwrap();
        assert!(!written.contains_key("/up/a.jpg") && !written.contains_key("/up/full-b.jpg"), "a file replaced was emptied: {:?}", written.keys());
    });
}

/// A copy and a move from this computer to a full server: the paste ends with an error, nothing
/// of the file stays on the server, and the original stays on this computer, whole.
#[test]
fn a_failed_paste_to_a_server_keeps_the_original() {
    use crate::transfer::{Clip, Progress, run};
    let dir = std::env::temp_dir().join(format!("eyecansee-sftp-failed-paste-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let big: Vec<u8> = (0..4u32 << 20).map(|i| (i % 251) as u8).collect();
    std::fs::write(dir.join("full-c.jpg"), &big).unwrap();
    let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
    let seen = tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (server, world) = fake::start(&[]).await;
        let server = Store::Sftp(server);
        let mut seen = Vec::new();
        for cut in [false, true] {
            let clip = Clip { op: local.clone(), base: "test-local://".into(), paths: vec!["full-c.jpg".into()], cut, text: String::new() };
            let (gone, r) = run(&clip, &server, "sftp://test-up/", "up/", &std::collections::HashMap::new(), &Progress::default()).await;
            seen.push((cut, gone, r, world.up(), std::fs::read(dir.join("full-c.jpg")).ok() == Some(big.clone())));
        }
        seen
    });
    let _ = std::fs::remove_dir_all(&dir);
    for (cut, gone, r, up, original) in seen {
        println!("cut {cut}: {r:?}, gone {gone:?}, /up/ {up:?}, original whole {original}");
        assert!(r.is_err(), "cut {cut}: the paste did not fail");
        assert_eq!(up, UP, "cut {cut}: left on the server");
        assert!(gone.is_empty() && original, "cut {cut}: the original went");
    }
}
