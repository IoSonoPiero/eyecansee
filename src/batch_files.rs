//! The files of a conversion that are not the images themselves: the local files being
//! written (the folder watcher and the listing leave them alone), a converted video's
//! thumbnail kept for its destination, and the copies, piece by piece, from and to a phone or a
//! server. Split from `batch.rs` on 2026-12-06 (audit P.8).

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, LazyLock, Mutex};

use crate::batch::Progress;
use crate::source::Store;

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
    let r = out.write_chunks(to, size, rx).await.map_err(|(_, d)| std::io::Error::other(d));
    let _ = reader.await;
    r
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
}
