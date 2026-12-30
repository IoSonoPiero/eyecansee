//! mtp-rs #62, point 4, with a real phone: a big file written to its SD card by `Phone::upload`
//! (`paced::PACING`, as the app does) while the phone is browsed as EyeCanSee does, folders listed
//! and pictures read for thumbnails, one call 250 ms after the one before. Not run by `cargo test`
//! (`#[ignore]`):
//!
//! `EYECANSEE_MTP=<serial> MTP42SD_SIZE=<bytes> MTP42SD_RUN=<label> cargo test --release mtp42sd_live -- --ignored --nocapture`
//!
//! `MTP42SD_BROWSE=internal|none`: what is browsed (`browsed_dirs`). `MTP42SD_PICTURES=<folder>/`:
//! the pictures, in the internal storage (`Download/BingWallpaper/`).
//! `MTP42SD_PACING=window`: the file in windows of about 2 s (`UploadPacing::MaxWindowTime`,
//! `upload_windowed`), even on a phone that keeps dates, where the app sends a file with a date
//! in one piece. `MTP42SD_WHOLE=1`: the upload as EyeCanSee made it before `paced`
//! (`upload_whole`), to compare. The file is made by the test (bytes from a seed, hashed as they go), written in the
//! folder `mtp42sd-prova/` of the card, read back whole and compared, then deleted with its
//! folder. The pictures read are the phone's, only read.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use mtp_rs::mtp::{NewObjectInfo, StorageType};

use super::*;

/// The folder of the test, at the top of the card.
const DIR: &str = "mtp42sd-prova";
/// The pause after a call of the browsing, as in mtp-rs's `paced_upload` test.
const PAUSE: Duration = Duration::from_millis(250);
/// A call of the browsing that takes longer: the phone no longer answers, the test stops.
const HUNG: Duration = Duration::from_secs(60);
/// The date sent with the file: 2020-01-02 03:04:05 UTC, as in mtp-rs's tests.
const SENT: u64 = 1_577_934_245;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} not set"))
}

/// Count, median and largest of `ms`.
fn stats(ms: &[f64]) -> String {
    if ms.is_empty() {
        return "none".into();
    }
    let mut v = ms.to_vec();
    v.sort_by(f64::total_cmp);
    let median = if v.len() % 2 == 1 { v[v.len() / 2] } else { (v[v.len() / 2 - 1] + v[v.len() / 2]) / 2.0 };
    format!("{} calls, median {median:.0} ms, max {:.0} ms", v.len(), v[v.len() - 1])
}

/// The file's bytes, `size` of them in chunks of 1 MiB from a xorshift seed, added to `hash` as
/// they are made; a line every 256 MiB.
pub(super) fn made(size: u64, hash: Arc<Mutex<ring::digest::Context>>, start: Instant) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>> + Unpin + Send {
    Box::pin(futures_util::stream::unfold((0u64, 0x9E37_79B9_7F4A_7C15u64), move |(done, mut x)| {
        let hash = hash.clone();
        async move {
            if done >= size {
                return None;
            }
            let n = (size - done).min(1 << 20) as usize;
            let mut chunk = vec![0u8; n];
            for word in chunk.chunks_mut(8) {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                word.copy_from_slice(&x.to_le_bytes()[..word.len()]);
            }
            hash.lock().unwrap().update(&chunk);
            let done = done + n as u64;
            if done.is_multiple_of(256 << 20) {
                println!("{:7.1} s  upload: {} MiB handed over", start.elapsed().as_secs_f32(), done >> 20);
            }
            Some((Ok(Bytes::from(chunk)), (done, x)))
        }
    }))
}

pub(super) fn hex(d: ring::digest::Digest) -> String {
    d.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// A call of the browsing: what it found (items, bytes).
type Call<'a> = std::pin::Pin<Box<dyn Future<Output = Result<usize, Error>> + Send + 'a>>;

/// What the browsing measured.
#[derive(Default)]
struct Browsed {
    lists: Vec<f64>,
    thumbs: Vec<f64>,
    reads: Vec<f64>,
    errors: Vec<String>,
    hung: Option<String>,
}

/// Browses the phone until `stop`, one call `PAUSE` after the one before, in turn: the folder being
/// written to, a folder of pictures of the internal storage, the phone's thumbnail of one of the
/// pictures, the first 256 KiB of one (what a thumbnail of a picture reads).
async fn browse(phone: &Phone, stop: &AtomicBool, dirs: &[String], pictures: &[String], start: Instant) -> Browsed {
    let mut b = Browsed::default();
    let mut i = 0usize;
    while dirs.is_empty() && !stop.load(Ordering::Relaxed) {
        tokio::time::sleep(PAUSE).await;
    }
    while !stop.load(Ordering::Relaxed) {
        let picture = &pictures[(i / 4) % pictures.len()];
        let (what, call): (&str, Call<'_>) = match i % 4 {
            0 => ("list", Box::pin(async { phone.list(&dirs[0]).await.map(|l| l.files.len() + l.dirs.len()) })),
            1 => ("list", Box::pin(async { phone.list(&dirs[1]).await.map(|l| l.files.len() + l.dirs.len()) })),
            2 => ("thumbnail", Box::pin(async { phone.thumbnail(picture).await.map(|t| t.len()) })),
            _ => ("read_range", Box::pin(async { phone.read_range(picture, 0, 256 << 10).await.map(|r| r.len()) })),
        };
        let at = start.elapsed().as_secs_f32();
        let t = Instant::now();
        let r = tokio::time::timeout(HUNG, call).await;
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let on = if what == "list" { &dirs[i % 4] } else { picture };
        match r {
            Err(_) => {
                let line = format!("{what} {on}: NO ANSWER after {} s", HUNG.as_secs());
                println!("{at:7.1} s  {line}");
                b.hung = Some(line);
                return b;
            }
            Ok(Ok(n)) => {
                println!("{at:7.1} s  {what} {on}: {ms:.0} ms ({n})");
                match what {
                    "list" => b.lists.push(ms),
                    "thumbnail" => b.thumbs.push(ms),
                    _ => b.reads.push(ms),
                }
            }
            Ok(Err(e)) => {
                println!("{at:7.1} s  {what} {on}: ERROR {e:?} after {ms:.0} ms");
                b.errors.push(format!("{what} {on}: {e:?}"));
            }
        }
        i += 1;
        tokio::time::sleep(PAUSE).await;
    }
    b
}

/// The upload as before `paced`: one mtp-rs call, `Storage::upload` with its default pacing
/// (`KeepDates`: in one piece on a phone that keeps dates, as the Redmi does), in the phone's turn
/// for the whole file.
async fn upload_whole<S>(phone: &Phone, path: &str, size: u64, data: S) -> Result<(), Error>
where
    S: futures_util::Stream<Item = Result<Bytes, std::io::Error>> + Unpin + Send,
{
    let (storage, parent) = phone.locate(&source::parent(path)).await?;
    let mut info = NewObjectInfo::file(source::name(path), size);
    info.modified = wire_date(std::time::UNIX_EPOCH + Duration::from_secs(SENT));
    let r = phone.queued("upload", path, storage.upload(parent, info, data)).await;
    match r {
        Ok(h) => {
            phone.handles.lock().unwrap().insert(path.to_string(), h);
            Ok(())
        }
        Err(e) => Err(phone.not_uploaded(&storage, path, e.source, e.partial).await),
    }
}

/// The upload in windows of about 2 s, whatever the date (`MTP42SD_PACING=window`), the
/// phone's turn held only while a window is in flight, as `Phone::upload` holds it.
async fn upload_windowed<S>(phone: &Phone, path: &str, size: u64, data: S) -> Result<(), Error>
where
    S: futures_util::Stream<Item = Result<Bytes, std::io::Error>> + Unpin + Send,
{
    let (storage, parent) = phone.locate(&source::parent(path)).await?;
    let mut info = NewObjectInfo::file(source::name(path), size);
    info.modified = wire_date(std::time::UNIX_EPOCH + Duration::from_secs(SENT));
    let sent = match phone.start_paced(&storage, parent, info, path, mtp_rs::mtp::UploadPacing::MaxWindowTime(super::paced::WINDOW)).await {
        Ok(upload) => phone.feed(upload, path, data).await,
        Err(e) => Err(e),
    };
    match sent {
        Ok(h) => {
            phone.handles.lock().unwrap().insert(path.to_string(), h);
            Ok(())
        }
        Err((cause, partial)) => Err(phone.not_uploaded(&storage, path, cause, partial).await),
    }
}

/// The folders the browsing lists, as `MTP42SD_BROWSE` says: `all` (the default) the folder being
/// written to and the pictures of the internal storage, `internal` the pictures only, `none`
/// nothing (no browsing at all: the windows alone).
fn browsed_dirs(dir: &str, pictures: &str) -> Vec<String> {
    let mode = std::env::var("MTP42SD_BROWSE").unwrap_or_else(|_| "all".into());
    println!("browsing: {mode}");
    match mode.as_str() {
        "none" => Vec::new(),
        "internal" => vec![pictures.to_string(); 4],
        _ => vec![dir.to_string(), pictures.to_string(), dir.to_string(), pictures.to_string()],
    }
}

/// The phone's thumbnail of each picture with nothing else going on: a picture whose thumbnail
/// fails here fails for itself, not for the upload. Those pictures.
async fn thumbnails_alone(phone: &Phone, pictures: &[String]) -> Vec<String> {
    let mut failed = Vec::new();
    for p in pictures {
        if let Err(e) = phone.thumbnail(p).await {
            println!("no thumbnail of {p} before the upload: {e:?}");
            failed.push(p.clone());
        }
    }
    println!("thumbnails before the upload: {} of {} ok", pictures.len() - failed.len(), pictures.len());
    failed
}

/// The folder `dir` left by a run stopped half way deleted, with its files, only ones of this test.
async fn cleared(phone: &Phone, dir: &str) {
    if phone.taken(dir).await.unwrap() {
        for name in phone.names(dir).await.unwrap() {
            assert!(name.starts_with("run-") && name.ends_with(".bin"), "{dir} holds {name}");
            phone.delete(&format!("{dir}{name}")).await.unwrap();
            println!("left by a run before, deleted: {dir}{name}");
        }
        phone.delete(dir).await.unwrap();
    }
}

/// The file at `path` read whole, as a copy to this computer reads it: its size and SHA-256.
pub(super) async fn read_back(phone: &Phone, path: &str) -> (u64, String) {
    let mut back = ring::digest::Context::new(&ring::digest::SHA256);
    let mut read = 0u64;
    let mut d = phone.download(path).await.unwrap();
    while let Some(c) = phone.next_chunk(&mut d).await {
        let c = c.unwrap();
        read += c.len() as u64;
        back.update(&c);
    }
    (read, hex(back.finish()))
}

#[test]
#[ignore = "needs the phone with an SD card, EYECANSEE_MTP=<serial> MTP42SD_SIZE=<bytes> MTP42SD_RUN=<label>"]
fn mtp42sd_live() {
    let serial = env("EYECANSEE_MTP");
    let size: u64 = env("MTP42SD_SIZE").parse().unwrap();
    let run = env("MTP42SD_RUN");
    let whole = std::env::var("MTP42SD_WHOLE").is_ok_and(|v| v == "1");
    let windows = std::env::var("MTP42SD_PACING").is_ok_and(|v| v == "window");
    assert!(size < 4 << 30, "the card is FAT32: a file under 4 GiB");
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let phone = Arc::new(Phone::new(&serial));
        let root = phone.list("").await.unwrap();
        let storages = phone.storages().await.unwrap();
        for (name, s) in storages {
            let i = s.info();
            println!("storage {name:?}: {:?}, {:?}, capacity {} MB, free {} MB", i.storage_type, i.filesystem_type, i.total_capacity / 1_000_000, i.free_space / 1_000_000);
        }
        // The card: the storage the phone says can be taken out.
        let card = storages.iter().find(|(_, s)| matches!(s.info().storage_type, StorageType::RemovableRam)).map(|(n, _)| format!("{n}/")).expect("no SD card");
        let internal = root.dirs.iter().find(|d| **d != card).unwrap().clone();
        let windowed = phone.open.get().unwrap().0.capabilities().supports_windowed_upload;
        println!("card {card:?}, internal {internal:?}; supports_windowed_upload {windowed}");
        let dir = format!("{card}{DIR}/");
        let path = format!("{dir}run-{run}.bin");
        cleared(&phone, &dir).await;
        let pictures_dir = format!("{internal}{}", std::env::var("MTP42SD_PICTURES").unwrap_or_else(|_| "Download/BingWallpaper/".into()));
        let pictures: Vec<String> = phone.list(&pictures_dir).await.unwrap().files.into_iter().map(|f| f.path).take(20).collect();
        assert!(!pictures.is_empty(), "no pictures in {pictures_dir}");
        let dirs = browsed_dirs(&dir, &pictures_dir);
        let without = thumbnails_alone(&phone, &pictures).await;

        crate::test_live::in_a_folder(&source::Store::Mtp(phone.clone()), &dir, async {
            let hash = Arc::new(Mutex::new(ring::digest::Context::new(&ring::digest::SHA256)));
            let start = Instant::now();
            let stop = AtomicBool::new(false);
            let how = match (whole, windows) {
                (true, _) => "as before: Storage::upload, default pacing, turn held for the whole file",
                (false, true) => "windows of 2 s (MaxWindowTime), turn held only during a window",
                (false, false) => "Phone::upload, as the app (paced::PACING, KeepDates)",
            };
            println!("{size} bytes to {path}, {how}");
            let up = async {
                let data = made(size, hash.clone(), start);
                let r = match (whole, windows) {
                    (true, _) => upload_whole(&phone, &path, size, data).await,
                    (false, true) => upload_windowed(&phone, &path, size, data).await,
                    (false, false) => phone.upload(&path, size, Some(std::time::UNIX_EPOCH + Duration::from_secs(SENT)), data).await,
                };
                let took = start.elapsed();
                stop.store(true, Ordering::Relaxed);
                (r, took)
            };
            let ((r, took), browsed) = tokio::join!(up, browse(&phone, &stop, &dirs, &pictures, start));
            let speed = size as f64 / took.as_secs_f64() / 1e6;
            println!("upload: {r:?} in {:.2} s, {speed:.1} MB/s", took.as_secs_f32());
            println!("listings: {}", stats(&browsed.lists));
            println!("thumbnails: {}", stats(&browsed.thumbs));
            println!("reads of 256 KiB: {}", stats(&browsed.reads));
            let all: Vec<f64> = browsed.lists.iter().chain(&browsed.thumbs).chain(&browsed.reads).copied().collect();
            println!("all calls: {}", stats(&all));
            // A picture without a thumbnail before the upload has none during it.
            let errors: Vec<_> = browsed.errors.iter().filter(|e| !without.iter().any(|p| e.starts_with(&format!("thumbnail {p}: ")))).collect();
            println!("errors: {}, {} of them the upload's", browsed.errors.len(), errors.len());
            if let Some(h) = &browsed.hung {
                panic!("the phone stopped answering: {h}");
            }
            r.unwrap();
            assert!(errors.is_empty(), "the phone browsed during the upload: {errors:#?}");
            let sent = hex(Arc::try_unwrap(hash).ok().unwrap().into_inner().unwrap().finish());

            // A `.bin` is not in a listing's files (not a picture nor a video): its object read.
            let (storage, handle) = phone.locate(&path).await.unwrap();
            let info = storage.get_object_info(handle.unwrap()).await.unwrap();
            println!("on the phone: {} bytes, modified {:?} (sent 2020-01-02 03:04:05 UTC)", info.size, info.modified);
            assert_eq!(info.size, size);

            let t = Instant::now();
            let (read, back) = read_back(&phone, &path).await;
            println!("read back: {read} bytes in {:.2} s, {:.1} MB/s", t.elapsed().as_secs_f32(), read as f64 / t.elapsed().as_secs_f64() / 1e6);
            println!("sha256 sent      {sent}");
            println!("sha256 read back {back}");
            let same = read == size && sent == back;
            println!("same: {same}");

            assert!(same, "the file read back is not the one sent");
            println!("PASSED in {:.1} s", start.elapsed().as_secs_f32());
        })
        .await;
    });
}
