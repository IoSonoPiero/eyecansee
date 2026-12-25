//! The files of a conversion that are not the images themselves: the local files being
//! written (the folder watcher and the listing leave them alone), a converted video's
//! thumbnail kept for its destination, and the copies, piece by piece, from and to a phone or a
//! server. Split from `batch.rs` on 2026-12-06 (audit P.8).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex};

use crate::batch::Progress;
use crate::source::{ChunksIn, Store};

/// Local files ffmpeg is writing right now: the folder watcher ignores their changes and the
/// listing leaves them out, so no thumbnail is tried on a file half written (it was tried every
/// 0.3 s, "mpv cannot play the file"). The folder is read again once the file is closed.
static WRITING: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Default::default);

/// Whether a conversion is writing `path` at this moment.
pub fn writing(path: &std::path::Path) -> bool {
    let writing = WRITING.lock().unwrap();
    !writing.is_empty() && writing.contains(&same_form(path))
}

/// The same path whoever wrote it: OpenDAL canonicalizes its root (on Windows `\\?\C:\…` with
/// long names), the folder watcher and the temp folder do not (`C:\Users\RUNNER~1\…`). The
/// folder canonicalized, the name kept: the file may not exist yet.
fn same_form(path: &std::path::Path) -> PathBuf {
    match (path.parent().and_then(|p| p.canonicalize().ok()), path.file_name()) {
        (Some(dir), Some(name)) => dir.join(name),
        _ => path.to_path_buf(),
    }
}

/// The thumbnail of the video written into `file`, kept for `to` until the loader asks for it
/// (`thumbcache::keep`): made here, from the local file, before it goes to a phone or a server.
pub(crate) async fn keep_thumbnail(to: &str, file: &std::path::Path) {
    let input = crate::mpv::Input::File(file.to_path_buf());
    let (Ok(size), Ok(Ok(img))) = (
        std::fs::metadata(file).map(|m| m.len()),
        tokio::task::spawn_blocking(move || crate::mpv::still(input, crate::loader::THUMB_SIDE)).await,
    ) else {
        return;
    };
    if let Ok(data) = crate::thumbcache::encode(&image::DynamicImage::ImageRgba8(img)) {
        crate::thumbcache::keep(to, size, data);
    }
}

/// `path` marked as being written until the guard is dropped.
pub(crate) struct Writing(PathBuf);

impl Writing {
    pub(crate) fn start(path: PathBuf) -> Self {
        let path = same_form(&path);
        WRITING.lock().unwrap().insert(path.clone());
        Writing(path)
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        WRITING.lock().unwrap().remove(&self.0);
    }
}

/// The parts of a video's conversion on the bar: `set(phase, 0 to 1)`.
#[derive(Clone)]
pub(crate) struct Phases {
    pub(crate) p: Arc<Progress>,
    pub(crate) count: u32,
}

impl Phases {
    pub(crate) fn set(&self, phase: u32, f: f32) {
        let whole = (phase as f32 + f.clamp(0.0, 1.0)) / self.count as f32;
        self.p.part.store((whole * 1000.0) as u32, Ordering::Relaxed);
    }
}

/// `path` of `op` into the local `file`, 4 MB at a time; `progress` gets 0 to 1.
pub(crate) async fn download(op: &Store, path: &str, file: &std::path::Path, cancelled: impl Fn() -> bool, progress: impl Fn(f32)) -> std::io::Result<()> {
    let r = download_pieces(op, path, file, cancelled, progress).await;
    // Cancelled or failed: nothing half copied is left behind.
    if r.is_err() {
        let _ = std::fs::remove_file(file);
    }
    r
}

/// The error of a transfer stopped by Cancel, piece by piece (#74).
fn stopped() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::Interrupted, "cancelled")
}

async fn download_pieces(op: &Store, path: &str, file: &std::path::Path, cancelled: impl Fn() -> bool, progress: impl Fn(f32)) -> std::io::Result<()> {
    use std::io::Write;
    let size = op.size(path).await.map_err(|(_, d)| std::io::Error::other(d))?;
    let mut f = std::fs::File::create(file)?;
    let mut at = 0;
    while at < size {
        if cancelled() {
            return Err(stopped());
        }
        let piece = op.read_range(path, at, (size - at).min(4 << 20)).await.map_err(|(_, d)| std::io::Error::other(d))?;
        if piece.is_empty() {
            return Err(std::io::Error::other("short read"));
        }
        f.write_all(&piece)?;
        at += piece.len() as u64;
        progress(at as f32 / size as f32);
    }
    Ok(())
}

/// The local `file` written to `to` of `out`, 1 MB at a time; `progress` gets 0 to 1 as it is
/// read (a few MB ahead of what the server has). Cancelled, it stops at the next MB and the
/// destination deletes what it had (`write_chunks` does on an error).
pub(crate) async fn upload(out: &Store, to: &str, file: &std::path::Path, cancelled: impl Fn() -> bool + Send + 'static, progress: impl Fn(f32) + Send + 'static) -> std::io::Result<()> {
    upload_as(out, to, file, false, cancelled, progress).await
}

/// `upload`; `new`: under a name seen free, so an item that took it since is never replaced
/// (`replace::write_replacing`, which gives the file its name only once whole where it can): an error
/// of the kind `AlreadyExists` (D17). A name the phone refuses keeps its id in the text of the error
/// (`fault::refused_name`); any other error is its detail alone.
pub(crate) async fn upload_as(out: &Store, to: &str, file: &std::path::Path, new: bool, cancelled: impl Fn() -> bool + Send + 'static, progress: impl Fn(f32) + Send + 'static) -> std::io::Result<()> {
    use std::io::Read;
    let size = std::fs::metadata(file)?.len();
    let mut f = std::fs::File::open(file)?;
    let (tx, rx) = tokio::sync::mpsc::channel(4);
    let reader = tokio::task::spawn_blocking(move || {
        let mut sent = 0;
        loop {
            if cancelled() {
                let _ = tx.blocking_send(Err(stopped()));
                return;
            }
            let mut buf = vec![0; 1 << 20];
            let n = match f.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => n,
                Err(e) => {
                    let _ = tx.blocking_send(Err(e));
                    return;
                }
            };
            buf.truncate(n);
            if tx.blocking_send(Ok(bytes::Bytes::from(buf))).is_err() {
                return;
            }
            sent += n as u64;
            progress(sent as f32 / size.max(1) as f32);
        }
    });
    let written = match new {
        true => Box::pin(crate::replace::write_replacing(out, to, size, rx, Some(false), None, None)).await.map(drop),
        false => out.write_chunks_as(to, size, rx, false, None).await,
    };
    let r = written.map_err(|(id, d)| match id {
        "error-exists" => std::io::Error::new(std::io::ErrorKind::AlreadyExists, d),
        _ if crate::fault::REFUSED_NAME.contains(&id) => std::io::Error::other(format!("{id}\u{1}{d}")),
        _ => std::io::Error::other(d),
    });
    let _ = reader.await;
    r
}

/// `data`, a picture made in memory, 1 MB at a time, as `upload` sends a file: Cancel (`p`) is an
/// error between two, and the bar goes `from` `to` (thousandths) as they are taken.
pub(crate) fn pieces(data: bytes::Bytes, p: &Arc<Progress>, (from, to): (u32, u32)) -> ChunksIn {
    const PIECE: usize = 1 << 20;
    let ((tx, rx), p) = (tokio::sync::mpsc::channel(1), p.clone());
    tokio::spawn(async move {
        for at in (0..data.len()).step_by(PIECE) {
            if p.cancel.load(Ordering::Relaxed) {
                let _ = tx.send(Err(stopped())).await;
                return;
            }
            // Before it is handed over: after the last one the bar may be the next picture's.
            p.part.store(from + (u64::from(to - from) * at as u64 / data.len() as u64) as u32, Ordering::Relaxed);
            if tx.send(Ok(data.slice(at..(at + PIECE).min(data.len())))).await.is_err() {
                return;
            }
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    /// Download, ffmpeg and upload each take a third of the video's bar.
    #[test]
    fn video_phases_share_the_bar() {
        let ph = super::Phases { p: std::sync::Arc::default(), count: 3 };
        let part = |phase, f| {
            ph.set(phase, f);
            ph.p.part.load(std::sync::atomic::Ordering::Relaxed)
        };
        assert_eq!((part(0, 0.0), part(0, 1.0), part(1, 0.5), part(2, 1.0)), (0, 333, 500, 1000));
        assert_eq!(part(1, 7.0), 666);
    }

    use super::{download, upload};
    use crate::source::Store;

    /// A store that is not on this computer, like a phone or a server.
    fn remote() -> Store {
        Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap())
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("eyecansee-batch-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A video of a server copied here 4 MB at a time, with its progress; cancelled after its
    /// first piece, nothing half copied is left (#74).
    #[test]
    fn a_download_whole_or_nothing() {
        let dir = temp("download");
        let op = remote();
        let Store::Dal(dal) = &op else { unreachable!() };
        let data: Vec<u8> = (0..(9u32 << 20)).map(|i| (i % 251) as u8).collect();
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(dal.write("v.mp4", data.clone())).unwrap();
        let file = dir.join("v.mp4");
        let seen = std::sync::Mutex::new(Vec::new());
        rt.block_on(download(&op, "v.mp4", &file, || false, |f| seen.lock().unwrap().push(f))).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), data);
        assert_eq!(seen.into_inner().unwrap().len(), 3, "three pieces: 4, 4 and 1 MB");
        std::fs::remove_file(&file).unwrap();
        let pieces = std::sync::atomic::AtomicUsize::new(0);
        let r = rt.block_on(download(&op, "v.mp4", &file, || pieces.load(std::sync::atomic::Ordering::Relaxed) > 0, |_| {
            pieces.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }));
        let left = file.exists();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(r.map_err(|e| e.kind()), Err(std::io::ErrorKind::Interrupted));
        assert!(!left, "half a video left behind");
    }

    /// A file of this computer sent to a server whole; cancelled before it starts, the server is
    /// told and keeps nothing.
    #[test]
    fn an_upload_whole_or_nothing() {
        let dir = temp("upload");
        let file = dir.join("v.mkv");
        let data: Vec<u8> = (0..(3u32 << 20)).map(|i| (i % 241) as u8).collect();
        std::fs::write(&file, &data).unwrap();
        let out = remote();
        let Store::Dal(dal) = &out else { unreachable!() };
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        rt.block_on(upload(&out, "out/v.mkv", &file, || false, |_| {})).unwrap();
        assert_eq!(rt.block_on(dal.read("out/v.mkv")).unwrap().to_vec(), data);
        let r = rt.block_on(upload(&out, "out/w.mkv", &file, || true, |_| {}));
        let there = rt.block_on(dal.exists("out/w.mkv")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(r.is_err(), "a cancelled upload said done");
        assert!(!there, "a cancelled upload left a file on the server");
    }
}
