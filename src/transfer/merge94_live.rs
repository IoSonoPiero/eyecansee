//! Issue #94, measured: a folder of many small files merged into a copy of itself on an SFTP
//! server or a phone, where every file is replaced, and the same files written in the two ways
//! the replace can work, to tell where the time goes:
//! - "over": each file written over the one there under its own name (0.75.0's way, which could
//!   leave a file half written);
//! - "hidden + rename": each file written whole under its hidden name, then put in its place
//!   (`replace::write_replacing`, #90), the writes and the renames timed apart.
//!
//! In a new folder, deleted at the end. The files are made by the test (made-up bytes).
//! `EYECANSEE_SFTP=sftp://user:password@host:port/folder/` or `EYECANSEE_MTP=<serial>` (then
//! `MERGE94_DIR`, a folder of the phone such as `Internal storage/Download/`, or `/Download/` in its
//! first storage), and
//! `MERGE94_FILES` (300) and `MERGE94_SIZE` (20000 bytes):
//! `cargo test --release merge94_live -- --ignored --nocapture`

use std::time::{Duration, Instant};

use bytes::Bytes;

use super::*;

/// `data` as the chunks of a write.
fn chunks_of(data: &[u8]) -> crate::source::ChunksIn {
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    tx.try_send(Ok(Bytes::copy_from_slice(data))).unwrap();
    rx
}

/// The store, its `base` and the folder to work in, from the environment.
fn place() -> (Store, String, String) {
    if let Ok(serial) = std::env::var("EYECANSEE_MTP") {
        let dir = std::env::var("MERGE94_DIR").expect("MERGE94_DIR not set (a folder of the phone)");
        return (Store::Mtp(std::sync::Arc::new(crate::mtp::Phone::new(&serial))), format!("mtp://{serial}/"), dir);
    }
    let url = std::env::var("EYECANSEE_SFTP").expect("EYECANSEE_SFTP or EYECANSEE_MTP not set");
    let s = crate::source::open(&url).unwrap();
    (s.op, s.base, s.dir)
}

/// A paste of the local folder `src` into `to_dir`, the folder there replaced (merged) if `over`.
async fn pasted(pc: &Store, src: &str, to: &Store, base: &str, to_dir: &str, over: bool) -> Duration {
    let clip = Clip { op: pc.clone(), base: "/".into(), paths: vec![src.into()], cut: false, text: String::new() };
    let choices: HashMap<String, Choice> = if over { [(src.to_string(), Choice::Replace)].into() } else { HashMap::new() };
    let p = Progress::default();
    let t = Instant::now();
    let (_, r) = run(&clip, to, base, to_dir, &choices, &p).await;
    r.unwrap();
    t.elapsed()
}

#[test]
#[ignore = "needs a real SFTP server or phone: EYECANSEE_SFTP or EYECANSEE_MTP"]
fn merge94_live() {
    let files: usize = std::env::var("MERGE94_FILES").map_or(300, |s| s.parse().unwrap());
    let size: usize = std::env::var("MERGE94_SIZE").map_or(20_000, |s| s.parse().unwrap());
    let local = std::env::temp_dir().join(format!("eyecansee-merge94-{}", std::process::id()));
    let folder = local.join("merge94");
    std::fs::create_dir_all(&folder).unwrap();
    // Made-up bytes, different in each file.
    let data = |i: usize| (0..size).map(|j| (j.wrapping_mul(31) ^ i) as u8).collect::<Vec<u8>>();
    for i in 0..files {
        std::fs::write(folder.join(format!("img_{i:04}.jpg")), data(i)).unwrap();
    }
    let pc = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(local.to_str().unwrap())).unwrap());
    let (to, base, dir) = place();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        // "/Download/": in the phone's first storage.
        let dir = match (&to, dir.strip_prefix('/')) {
            (Store::Mtp(_), Some(rel)) => format!("{}{rel}", to.list("").await.unwrap().dirs[0]),
            _ => dir,
        };
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let work = format!("{dir}eyecansee-test-94-{secs}/");
        to.create_dir(&work).await.unwrap();
        let there = format!("{work}merge94/");
        println!("{files} files of {size} bytes");
        println!("paste into a new folder: {:?}", pasted(&pc, "merge94/", &to, &base, &work, false).await);
        for run in 1..=2 {
            println!("merge, every file replaced ({run}): {:?}", pasted(&pc, "merge94/", &to, &base, &work, true).await);
        }
        let t = Instant::now();
        for i in 0..files {
            to.exists(&format!("{there}img_{i:04}.jpg")).await;
        }
        println!("one round trip (a look at a file), each: {:?}", t.elapsed() / files as u32);
        // 0.75.0's way: written over (a phone deletes the file there first, `Phone::upload`).
        let t = Instant::now();
        for i in 0..files {
            let d = data(i);
            to.write_chunks(&format!("{there}img_{i:04}.jpg"), d.len() as u64, chunks_of(&d)).await.unwrap();
        }
        println!("written over each: {:?}", t.elapsed());
        // Today's way, its two halves timed apart.
        let (mut writes, mut renames) = (Duration::ZERO, Duration::ZERO);
        for i in 0..files {
            let (path, d) = (format!("{there}img_{i:04}.jpg"), data(i));
            let new = crate::source::save_names(&path).0;
            let t = Instant::now();
            to.write_chunks(&new, d.len() as u64, chunks_of(&d)).await.unwrap();
            writes += t.elapsed();
            let t = Instant::now();
            match &to {
                Store::Sftp(server) => server.rename_over(&new, &path).await.expect("posix-rename").unwrap(),
                Store::Mtp(phone) => phone.put_in_place(&new, &path).await.unwrap(),
                _ => unreachable!(),
            }
            renames += t.elapsed();
        }
        println!("hidden + rename: writes {writes:?}, renames {renames:?}, together {:?}", writes + renames);
        to.delete(&work, crate::source::Deletion::Permanent).await.unwrap();
    });
    std::fs::remove_dir_all(&local).unwrap();
}
