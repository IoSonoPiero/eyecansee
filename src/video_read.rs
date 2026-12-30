//! Videos read from any source (disk, phone, server) without reading them whole: the preview a
//! camera stored inside, the metadata, the stream mpv plays, and a still for the thumbnails.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use tokio::runtime::Handle;
use tokio::sync::Semaphore;

use eframe::egui::ColorImage;

use crate::decode;
use crate::source::{File, Store};
use crate::thumbcache;
use crate::loader::THUMB_SIDE;

/// The videos found without a preview this session: source, path, size and modification time.
/// Each rewrite of the thumbnail queue put them back and the preview was searched again, up to
/// 13 times for a file of a NAS folder (Windows log of 9/12). Emptied past `NO_PREVIEW_KEPT`.
static NO_PREVIEW: std::sync::Mutex<Option<std::collections::HashSet<NoPreview>>> = std::sync::Mutex::new(None);
const NO_PREVIEW_KEPT: usize = 4096;

/// A video of `NO_PREVIEW`: source, path, size, modification time.
type NoPreview = (String, String, u64, String);

/// The key of `file` in `NO_PREVIEW`.
fn no_preview_key(base: &str, file: &File) -> NoPreview {
    (base.to_string(), file.path.clone(), file.size, file.modified.clone())
}

/// The preview a camera stored inside the video (`mp4::thumbnail`), saved in the cache: 64 KB
/// read instead of opening the video. A video found without one is not searched again.
pub(crate) async fn preview(op: &Store, base: &str, file: &File) -> Option<ColorImage> {
    let key = no_preview_key(base, file);
    if NO_PREVIEW.lock().unwrap().as_ref().is_some_and(|none| none.contains(&key)) {
        return None;
    }
    let start = std::time::Instant::now();
    let found = match phone_thumbnail(op, &file.path).await {
        Some(img) => Some((img, "the phone's thumbnail")),
        // A phone on Windows without partial reads: the preview, at the end with the `moov`, is
        // looked for in the whole copy the frame needs anyway (`video_still`).
        None if whole_only(op) => None,
        None => match preview_jpeg(op, &file.path, file.size).await {
            Some(jpeg) => decoded_aside(jpeg).await.map(|img| (img, "the video's preview")),
            None => None,
        },
    };
    log!("preview {:?}: {} in {:.2} s", file.path, found.as_ref().map_or("none", |f| f.1), start.elapsed().as_secs_f64());
    if found.is_none() {
        let mut none = NO_PREVIEW.lock().unwrap();
        let none = none.get_or_insert_default();
        if none.len() >= NO_PREVIEW_KEPT {
            none.clear();
        }
        none.insert(key);
    }
    let img = found?.0;
    let (base, file) = (base.to_string(), file.clone());
    tokio::task::spawn_blocking(move || {
        thumbcache::save(&base, &file, &img);
        Some(decode::to_color_image(img))
    })
    .await
    .ok()
    .flatten()
}

/// The preview of `mp4::thumbnail`: in the first bytes, or in a `moov` after the media data. Only
/// box headers are read on the way (16 bytes each), then the picture: a phone's `moov` is ~1 MB
/// of sample tables without a preview, a DJI drone's 1.5 MB with a 625 KB cover (2026-10-27).
async fn preview_jpeg(op: &Store, path: &str, size: u64) -> Option<Vec<u8>> {
    use crate::mp4;
    if whole_only(op) {
        return None;
    }
    let head = op.read_range(path, 0, size.min(mp4::HEAD)).await.ok()?;
    if let Some(jpeg) = mp4::thumbnail(&head) {
        return Some(jpeg.to_vec());
    }
    let head = &head;
    let read = |at: u64, len: u64| async move {
        match head.get(at as usize..(at + len) as usize) {
            Some(bytes) => Some(bytes.to_vec()),
            None => op.read_range(path, at, len).await.ok(),
        }
    };
    let (moov, moov_len) = find_box(&read, 0, size, b"moov").await?;
    let (udta, udta_len) = find_box(&read, moov + 8, moov + moov_len, b"udta").await?;
    let (at, len) = match find_box(&read, udta + 8, udta + udta_len, b"thmb").await {
        Some(thmb) => thmb,
        None => {
            // `meta` is a full box: 4 bytes of version and flags before its children.
            let (meta, meta_len) = find_box(&read, udta + 8, udta + udta_len, b"meta").await?;
            let (ilst, ilst_len) = find_box(&read, meta + 12, meta + meta_len, b"ilst").await?;
            find_box(&read, ilst + 8, ilst + ilst_len, b"covr").await?
        }
    };
    if len > mp4::IMAGE_MAX {
        return None;
    }
    mp4::image(&read(at + 8, len - 8).await?).map(<[u8]>::to_vec)
}

/// Offset and size of the first box of type `kind` between `start` and `end`, reading only the
/// headers (at most 16 boxes: ftyp, free, mdat, moov; mvhd, trak…, udta).
async fn find_box<F, Fut>(read: &F, start: u64, end: u64, kind: &[u8; 4]) -> Option<(u64, u64)>
where
    F: Fn(u64, u64) -> Fut,
    Fut: std::future::Future<Output = Option<Vec<u8>>>,
{
    let mut at = start;
    for _ in 0..16 {
        let header = read(at, end.checked_sub(at)?.min(16)).await?;
        let (k, len) = crate::mp4::box_header(&header)?;
        let len = if len == 0 { end - at } else { len };
        // The size comes from the file, up to the largest 64-bit number.
        if at.checked_add(len)? > end {
            return None;
        }
        if &k == kind {
            return Some((at, len));
        }
        at += len;
        if at + 8 > end {
            return None;
        }
    }
    None
}

/// The metadata panel for a video: container tags and tracks (`mpv::info`), the file not read whole.
pub(crate) async fn video_meta(op: &Store, path: &str) -> Result<Option<crate::meta::Meta>, String> {
    let size = op.size(path).await.map_err(said)?;
    let input = video_input(Handle::current(), op, path, size);
    let file = op.local_file(path);
    let srt = drone_start(op, path).await;
    tokio::task::spawn_blocking(move || {
        let info = crate::mpv::info(input)?;
        let mut meta = crate::meta::from_video(&info, size);
        // A dashcam's track beside the videos, for the files on this computer.
        if let (Some(file), Some(start)) = (file, crate::meta::video_start(&info)) {
            let end = crate::gps_track::after(start, info.duration.unwrap_or(0.0).ceil());
            crate::meta::add_track(&mut meta, &crate::gps_track::points(&file, start, end));
        }
        if meta.gps.is_none() {
            meta.gps = srt;
        }
        Ok(Some(meta))
    })
        .await
        .unwrap_or_else(|e| Err(e.to_string()))
}

/// What a conversion writes in the new file beyond the tags FFmpeg copies: the date as
/// `date_recorded` too (Matroska has no `creation_time`: FFmpeg turns it into DateUTC, which
/// libmpv does not report), and the position kept beside the video: the dashcam's start point,
/// altitude and speeds (`gps_track`), or the drone's start point (`.SRT`); not when the file
/// carries its own `location` (copied with the other tags). Only the drone's without libmpv.
pub(crate) async fn track_tags(op: &Store, path: &str) -> Vec<(String, String)> {
    let mut tags = Vec::new();
    let mut located = false;
    if let Some(file) = op.local_to_read(path) {
        let found = tokio::task::spawn_blocking(move || {
            let info = crate::mpv::info(crate::mpv::Input::File(file.clone())).ok()?;
            let mut tags = Vec::new();
            if let Some((_, t)) = info.tags.iter().find(|(k, _)| *k == "creation_time") {
                tags.push(("date_recorded".to_string(), crate::meta::first(t).to_string()));
            }
            if info.tags.iter().any(|(k, _)| *k == "location" || *k == "com.apple.quicktime.location.ISO6709") {
                return Some((tags, true));
            }
            let points = crate::meta::video_start(&info)
                .map(|start| crate::gps_track::points(&file, start, crate::gps_track::after(start, info.duration.unwrap_or(0.0).ceil())))
                .unwrap_or_default();
            let Some(&(_, lat, lon, alt)) = points.first() else { return Some((tags, false)) };
            tags.push(("location".to_string(), crate::gps_track::location(lat, lon, Some(alt))));
            if let Some((avg, top)) = crate::gps_track::speeds(&points) {
                tags.push(("speed_average_kmh".into(), format!("{avg:.0}")));
                tags.push(("speed_top_kmh".into(), format!("{top:.0}")));
            }
            Some((tags, true))
        })
        .await
        .ok()
        .flatten();
        if let Some((t, l)) = found {
            (tags, located) = (t, l);
        }
    }
    if !located && let Some((lat, lon)) = drone_start(op, path).await {
        tags.push(("location".into(), crate::gps_track::location(lat, lon, None)));
    }
    tags
}

/// The key under which a video's metadata are kept in the thumbnail cache: the video's own
/// (size and date), plus the files beside it that its metadata come from, the drone's `.SRT`
/// (its size) and the dashcam's `gps.sqlite` (size and date). Without them, a `.SRT` copied after
/// the folder was first opened was never read: the metadata saved before stayed (15/11; with the
/// details under the thumbnails, #139, they are saved as soon as the folder is open). Keys saved
/// before this did not have the files beside: such metadata are read again, once. A RAW photo's
/// key has its sidecar too (`sidecar::key`, #24).
pub(crate) async fn meta_key(op: &Store, file: &File) -> File {
    if !decode::is_played(&file.path) {
        let beside = crate::sidecar::key(op, &file.path).await;
        return if beside.is_empty() { file.clone() } else { File { modified: format!("{}|{beside}", file.modified), ..file.clone() } };
    }
    let mut beside = String::new();
    if let Some((stem, _)) = file.path.rsplit_once('.') {
        for ext in ["SRT", "srt"] {
            if let Some(size) = size_beside(op, &file.path, &format!("{stem}.{ext}")).await {
                beside += &format!(" srt {size}");
                break;
            }
        }
    }
    if let Some(db) = op.local_file(&file.path).and_then(|f| crate::gps_track::db_of(&f))
        && let Ok(m) = std::fs::metadata(&db)
    {
        let secs = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        beside += &format!(" gps {} {secs}", m.len());
    }
    File { modified: format!("{}|{}", file.modified, beside.trim()), ..file.clone() }
}

/// The size of `beside`, a file next to `video`, if it is there. On a phone the last reading of
/// their folder says that it is not: asked for, the whole folder was listed again, twice for each
/// video without a `.SRT`.
async fn size_beside(op: &Store, video: &str, beside: &str) -> Option<u64> {
    if let Store::Mtp(phone) = op
        && phone.known(video)
        && !phone.known(beside)
    {
        return None;
    }
    op.size(beside).await.ok()
}

/// A drone's position when the video started, from the first frame of the `.SRT` with the same
/// name (`gps_track::srt_start`); any source, only its first 2 KB read.
pub(crate) async fn drone_start(op: &Store, path: &str) -> Option<(f64, f64)> {
    let stem = path.rsplit_once('.')?.0;
    for ext in ["SRT", "srt"] {
        let srt = format!("{stem}.{ext}");
        if let Some(size) = size_beside(op, path, &srt).await {
            let head = op.read_range(&srt, 0, size.min(crate::gps_track::SRT_HEAD)).await.ok()?;
            return crate::gps_track::srt_start(&String::from_utf8_lossy(&head));
        }
    }
    None
}

/// The thumbnail a phone keeps for its files, when it decodes: a video's still in one small read.
async fn phone_thumbnail(op: &Store, path: &str) -> Option<image::DynamicImage> {
    let Store::Mtp(phone) = op else { return None };
    decoded_aside(phone.thumbnail(path).await.ok().filter(|j| !j.is_empty())?).await
}

/// A preview `jpeg` as a thumbnail, reduced as it is decoded and within the pixels of any picture
/// (`decode::thumbnail`): a phone may give one of any size (audit N11.d2). `None`: it does not decode.
fn decoded(jpeg: &[u8]) -> Option<image::DynamicImage> {
    decode::thumbnail(jpeg, "preview.jpg", THUMB_SIDE).ok()
}

/// `decoded`, off the threads of the runtime.
async fn decoded_aside(jpeg: Vec<u8>) -> Option<image::DynamicImage> {
    tokio::task::spawn_blocking(move || decoded(&jpeg)).await.ok().flatten()
}

/// A phone on Windows whose reads inside a file are slow (`Phone::ranges_slow`): without MTP
/// partial reads WPD reads the file from the start up to the offset, and the Samsung A57 dropped
/// the connection after minutes of that (2026-10-27). Such a file is read whole, in order, once.
/// With partial reads (mtp-rs 0.38.1) a phone on Windows is read as on Linux (#71).
pub(crate) fn whole_only(op: &Store) -> bool {
    cfg!(windows) && matches!(op, Store::Mtp(phone) if phone.ranges_slow())
}

/// What mpv plays: the file itself when it is on this computer (also through gvfs), otherwise
/// read a piece at a time from the phone or the server.
pub(crate) fn video_input(rt: Handle, op: &Store, path: &str, size: u64) -> crate::mpv::Input {
    input(rt, op, path, size, false).0
}

/// As `video_input`, for playing, with the bytes copied so far when the file is copied whole
/// first (a phone on Windows without partial reads): the viewer shows how far that is, since nothing plays until it is
/// done. A server's file is read ahead (`Ahead`).
pub(crate) fn video_input_copied(rt: Handle, op: &Store, path: &str, size: u64) -> (crate::mpv::Input, Option<Arc<AtomicU64>>) {
    input(rt, op, path, size, true)
}

fn input(rt: Handle, op: &Store, path: &str, size: u64, play: bool) -> (crate::mpv::Input, Option<Arc<AtomicU64>>) {
    match op.local_to_read(path) {
        Some(file) => (crate::mpv::Input::File(file), None),
        None => {
            let mut reader = StoreReader::new(rt, op, path, size, whole_only(op));
            // ponytail: servers only, where a 4K video stuttered (#77); phones read as before
            reader.ahead = (play && matches!(op, Store::Sftp(_) | Store::Ftp(_))).then(Default::default);
            let copied = reader.copy.is_some().then(|| reader.copied.clone());
            (crate::mpv::Input::Stream(Arc::new(reader)), copied)
        }
    }
}

/// A source's error as the viewer says it (`id\u{1}detail`, `I18n::load_error`): a video that
/// stops because the phone or the server failed says their own message (#209).
fn said((id, detail): crate::source::Error) -> String {
    format!("{id}\u{1}{detail}")
}

/// A whole copy and the file kept open on it.
type OpenCopy = (PathBuf, std::sync::Mutex<std::fs::File>);

struct StoreReader {
    rt: Handle,
    op: Store,
    path: String,
    size: u64,
    /// Copied to a temporary file at the first read (`whole_only`), kept open: `COPIES` may remove
    /// it while it plays (thumbnails copy other videos), and an open file is still read.
    copy: Option<std::sync::OnceLock<Result<OpenCopy, String>>>,
    /// Bytes of that copy done.
    copied: Arc<AtomicU64>,
    /// For playing from a server: the file read ahead from where mpv reads.
    ahead: Option<std::sync::Mutex<Option<Ahead>>>,
    /// True once the player closes (`cancel`): the read waiting on the phone or the server and
    /// every later one end at once (#276).
    closed: tokio::sync::watch::Sender<bool>,
}

/// A file read in order from `next` on (`sftp::Server::send`, about 4 MiB asked ahead, or one
/// FTP transfer from there, `ftp::Server::send`), up to `AHEAD_CHUNKS` chunks waiting: a 4K video
/// of 6.9 MB/s stuttered when each 1 MiB mpv asked for was a request of its own, 6.4 MB/s from a
/// Storage Box with a 50 ms ping (#77). Dropped (mpv seeks elsewhere, the viewer closes) it stops.
struct Ahead {
    next: u64,
    /// What mpv did not take of the last chunk.
    left: bytes::Bytes,
    chunks: tokio::sync::mpsc::Receiver<Result<bytes::Bytes, crate::source::Error>>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
}

const AHEAD_CHUNKS: usize = 8;

impl Drop for Ahead {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl StoreReader {
    fn new(rt: Handle, op: &Store, path: &str, size: u64, whole: bool) -> Self {
        let closed = tokio::sync::watch::Sender::new(false);
        StoreReader { rt, op: op.clone(), path: path.to_string(), size, copy: whole.then(std::sync::OnceLock::new), copied: Arc::default(), ahead: None, closed }
    }

    /// `work` in a task of its own, waited for unless the player closes first: then an error at
    /// once (#276), and `work` goes on to its end by itself. A read of a phone let go half way left
    /// the phone answering nothing (Redmi Note 9 Pro, 26/11 night; audit 27/11 V.1). From mpv's
    /// threads, outside the runtime.
    fn until_closed<T: Send + 'static>(&self, work: impl std::future::Future<Output = Result<T, String>> + Send + 'static) -> Result<T, String> {
        if *self.closed.borrow() {
            return Err(said(("error-cancelled", String::new())));
        }
        let task = self.rt.spawn(work);
        self.wait_until_closed(async { task.await.unwrap_or_else(|e| Err(e.to_string())) })
    }

    /// `work`, on the runtime, unless the player closes first: then an error at once, and `work`
    /// is dropped. Only for a wait that can be let go: a channel, a whole copy followed (`copy_whole`).
    fn wait_until_closed<T>(&self, work: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
        let mut closed = self.closed.subscribe();
        // Closed already: not even started. Both ready: the closing wins (`biased`), else a
        // read after the close could still give data (once in 10 runs under load).
        if *closed.borrow() {
            return Err(said(("error-cancelled", String::new())));
        }
        self.rt.block_on(async {
            tokio::select! {
                biased;
                _ = closed.wait_for(|c| *c) => Err(said(("error-cancelled", String::new()))),
                r = work => r,
            }
        })
    }

    /// Reading in order from `from` on a server.
    fn start(&self, from: u64) -> Ahead {
        let (tx, chunks) = tokio::sync::mpsc::channel(AHEAD_CHUNKS);
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (op, path, size, stop) = (self.op.clone(), self.path.clone(), self.size, cancel.clone());
        self.rt.spawn(async move {
            let push = |b| {
                let tx = tx.clone();
                async move { tx.send(Ok(b)).await.map_err(|_| ("error-cancelled", String::new())) }
            };
            let span = crate::source::grown::Span { from, size, whole: false };
            let r = match &op {
                Store::Sftp(server) => server.send(&path, span, 1 << 20, &stop, push).await,
                Store::Ftp(server) => server.send(&path, span, 1 << 20, &stop, push).await,
                _ => Err(("error-detail", format!("{path}: no reading ahead here"))),
            };
            if let Err(e) = r {
                let _ = tx.send(Err(e)).await;
            }
        });
        Ahead { next: from, left: bytes::Bytes::new(), chunks, cancel }
    }

    /// Up to `len` bytes from `offset`, from the reading under way when it is there, else from a
    /// new one. A reading that ends with an error starts again once from there (an FTP server
    /// may close a transfer left waiting while the video is paused).
    fn read_ahead(&self, ahead: &std::sync::Mutex<Option<Ahead>>, offset: u64, len: u64) -> Result<Vec<u8>, String> {
        let mut ahead = ahead.lock().unwrap();
        let mut again = true;
        loop {
            if ahead.as_ref().is_none_or(|a| a.next != offset) {
                *ahead = Some(self.start(offset));
            }
            let a = ahead.as_mut().expect("just started");
            if a.left.is_empty() {
                let next = self.wait_until_closed(async { Ok(a.chunks.recv().await) });
                match next? {
                    Some(Ok(chunk)) => a.left = chunk,
                    end => {
                        *ahead = None;
                        if std::mem::replace(&mut again, false) {
                            continue;
                        }
                        return Err(match end {
                            Some(Err(e)) => said(e),
                            _ => "read ahead ended".into(),
                        });
                    }
                }
            }
            let data = a.left.split_to((len as usize).min(a.left.len()));
            a.next += data.len() as u64;
            return Ok(data.to_vec());
        }
    }

    async fn copy_whole(&self) -> Result<OpenCopy, String> {
        let tmp = copy_whole(&self.op, &self.path, self.size, &self.copied).await?;
        let file = std::fs::File::open(&tmp).map_err(|e| e.to_string())?;
        Ok((tmp, std::sync::Mutex::new(file)))
    }
    fn read_copy(file: &std::sync::Mutex<std::fs::File>, offset: u64, len: u64) -> Result<Vec<u8>, String> {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = file.lock().unwrap();
        file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        (&mut *file).take(len).read_to_end(&mut out).map_err(|e| e.to_string())?;
        Ok(out)
    }
}

/// A whole copy being made: whoever asks for the same file meanwhile (the viewer, a thumbnail
/// asked again after the folder was read again) waits for it and follows its bytes. Three copies
/// of the same video at once made each three times slower (2026-10-31).
#[derive(Default)]
struct InFlight {
    done: tokio::sync::watch::Sender<Option<Result<PathBuf, String>>>,
    copied: AtomicU64,
    /// Raised when nobody waits for it any more (`Waiter`): the copy stops at its next chunk.
    cancel: AtomicBool,
    /// Who waits for it now, changed under the lock of `IN_FLIGHT`.
    waiters: AtomicUsize,
}

static IN_FLIGHT: std::sync::Mutex<Vec<(String, Arc<InFlight>)>> = std::sync::Mutex::new(Vec::new());

/// One who waits for a whole copy (`copy_whole`). The copy runs in a task of its own and is never
/// dropped half way (a phone's transfer let go half way left the phone answering nothing, 26/11;
/// audit 27/11 V.1). The last one to leave before its end stops it by its own way, at its next
/// chunk (on a phone `Phone::stop_download`), and it is no longer under way: the next one asking
/// starts afresh, its bytes counted from 0 (V.5).
struct Waiter(Arc<InFlight>);

impl Waiter {
    /// Waits for the copy of `key` under way, or starts it.
    fn join(op: &Store, path: &str, size: u64, key: &str) -> Waiter {
        let mut all = IN_FLIGHT.lock().unwrap();
        let flight = match all.iter().find(|(k, _)| k == key) {
            Some((_, f)) => f.clone(),
            None => {
                let f = Arc::new(InFlight::default());
                all.push((key.to_string(), f.clone()));
                tokio::spawn(run_copy(op.clone(), path.to_string(), size, key.to_string(), f.clone()));
                f
            }
        };
        flight.waiters.fetch_add(1, Ordering::Relaxed);
        Waiter(flight)
    }
}

impl Drop for Waiter {
    fn drop(&mut self) {
        let mut all = IN_FLIGHT.lock().unwrap();
        if self.0.waiters.fetch_sub(1, Ordering::Relaxed) == 1 && self.0.done.borrow().is_none() {
            self.0.cancel.store(true, Ordering::Relaxed);
            all.retain(|(_, f)| !Arc::ptr_eq(f, &self.0));
        }
    }
}

/// One whole copy at a time: the phone answers one request at a time, two copies shared its speed
/// and both ended late (6.4 s alone, 15 s each in pairs).
static ONE_COPY: Semaphore = Semaphore::const_new(1);

/// The whole file in a temporary file, read in order in one go (`copied` counts the bytes); one
/// copied before and still kept (`COPIES`), or being copied now, is used. Only a wait: dropped,
/// the copy goes on for the others waiting for it, or stops by its own way (`Waiter`).
async fn copy_whole(op: &Store, path: &str, size: u64, copied: &AtomicU64) -> Result<PathBuf, String> {
    // ponytail: path and size only; two phones with the same path and size would share a copy.
    let key = format!("{path}\0{size}");
    if let Some(tmp) = kept_copy(&key, size) {
        copied.store(size, Ordering::Relaxed);
        return Ok(tmp);
    }
    let waiter = Waiter::join(op, path, size, &key);
    let mut done = waiter.0.done.subscribe();
    // Its bytes passed on to this caller's counter (the viewer's bar) while it lasts.
    let r = loop {
        tokio::select! {
            r = done.wait_for(Option::is_some) => break r.ok().and_then(|d| d.clone()).unwrap_or_else(|| Err("copy ended".into())),
            () = tokio::time::sleep(std::time::Duration::from_millis(200)) => copied.store(waiter.0.copied.load(Ordering::Relaxed), Ordering::Relaxed),
        }
    };
    if r.is_ok() {
        copied.store(size, Ordering::Relaxed);
    }
    r
}

/// The copy of `copy_whole`, in its turn, to its end or until nobody waits for it.
async fn run_copy(op: Store, path: String, size: u64, key: String, flight: Arc<InFlight>) {
    let r = {
        let _one = ONE_COPY.acquire().await;
        if flight.cancel.load(Ordering::Relaxed) {
            Err(said(("error-cancelled", String::new())))
        } else {
            match kept_copy(&key, size) {
                Some(tmp) => Ok(tmp),
                None => copy_now(&op, &path, size, (&flight.copied, &flight.cancel), key.clone()).await,
            }
        }
    };
    let mut all = IN_FLIGHT.lock().unwrap();
    all.retain(|(_, f)| !Arc::ptr_eq(f, &flight));
    flight.done.send_replace(Some(r));
}

async fn copy_now(op: &Store, path: &str, size: u64, (copied, cancel): (&AtomicU64, &AtomicBool), key: String) -> Result<PathBuf, String> {
    // Only the user can read it, under a name nobody can work out, never through a link (#190).
    let (tmp, mut file) = crate::temp_file::create(&temp_prefix(), "tmp").map_err(|e| e.to_string())?;
    // Removed unless the copy ends well, also when nobody waits for it any more (#276).
    let mut partial = Partial(Some(tmp.clone()));
    let (tx, mut rx) = tokio::sync::mpsc::channel::<std::io::Result<bytes::Bytes>>(4);
    let write = async move {
        while let Some(chunk) = rx.recv().await {
            std::io::Write::write_all(&mut file, &chunk.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        }
        Ok(())
    };
    let (sent, written) = futures_util::future::join(op.send_chunks(path, size, tx, copied, cancel), write).await;
    match sent.map_err(said).and(written) {
        Ok(()) => {
            partial.0 = None;
            keep_copy(key, tmp.clone());
            Ok(tmp)
        }
        Err(e) => Err(e),
    }
}

/// A copy being written, removed when dropped unless taken out.
struct Partial(Option<PathBuf>);

impl Drop for Partial {
    fn drop(&mut self) {
        if let Some(tmp) = self.0.take() {
            let _ = std::fs::remove_file(tmp);
        }
    }
}

/// Videos copied whole (`StoreReader::copy_whole`), newest last: opened again, they play at once.
/// ponytail: a count, not a size; a cap in bytes if videos of several GB fill the disk.
static COPIES: std::sync::Mutex<Vec<(String, PathBuf)>> = std::sync::Mutex::new(Vec::new());
const KEPT_COPIES: usize = 3;

/// The copy kept for `key`, if it is still there whole (moved to the newest place).
fn kept_copy(key: &str, size: u64) -> Option<PathBuf> {
    let mut copies = COPIES.lock().unwrap();
    let i = copies.iter().position(|(k, _)| k == key)?;
    let entry = copies.remove(i);
    if std::fs::metadata(&entry.1).is_ok_and(|m| m.len() == size) {
        let tmp = entry.1.clone();
        copies.push(entry);
        Some(tmp)
    } else {
        let _ = std::fs::remove_file(&entry.1);
        None
    }
}

fn keep_copy(key: String, tmp: PathBuf) {
    let mut copies = COPIES.lock().unwrap();
    copies.push((key, tmp));
    while copies.len() > KEPT_COPIES {
        let _ = std::fs::remove_file(copies.remove(0).1);
    }
}

/// Start of the names of the temporary video copies: "eyecansee-video-" (the test copy has its
/// own, so the two copies of the app never remove each other's; `temp_file::remove_old_copies`).
pub(crate) fn temp_prefix() -> String {
    format!("{}-video-", crate::test_copy::NAME)
}

/// At exit: the copies go.
pub(crate) fn forget_copies() {
    for (_, tmp) in COPIES.lock().unwrap().drain(..) {
        let _ = std::fs::remove_file(tmp);
    }
}

impl crate::mpv::Reader for StoreReader {
    fn size(&self) -> u64 {
        self.size
    }

    /// From mpv's threads, outside the runtime: waiting here is allowed.
    fn read(&self, offset: u64, len: u64) -> Result<Vec<u8>, String> {
        match &self.copy {
            Some(copy) => match copy.get_or_init(|| self.wait_until_closed(self.copy_whole())) {
                Ok((_, file)) => Self::read_copy(file, offset, len),
                Err(e) => Err(e.clone()),
            },
            None if let Some(ahead) = &self.ahead => self.read_ahead(ahead, offset, len),
            // With the error's id: the log said only the path when the file was gone (2026-10-29).
            None => {
                let (op, path) = (self.op.clone(), self.path.clone());
                self.until_closed(async move { op.read_range(&path, offset, len).await.map_err(said) })
            }
        }
    }

    fn cancel(&self) {
        self.closed.send_replace(true);
    }

    fn received(&self) -> u64 {
        self.copied.load(Ordering::Relaxed)
    }
}

/// Video stills at a time from a slow disk (external, phone, server). Many at once make an SD card
/// on USB 2 seek among them and none ends: 32 on a dashcam all failed after 20 s (2026-10-27).
pub(crate) static SLOW: Semaphore = Semaphore::const_new(2);

/// Tests that take the places of `SLOW` themselves, one at a time.
#[cfg(test)]
pub(crate) static SLOW_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A video whose stills go through `SLOW`: not on the disk of the home folder.
pub(crate) fn slow_video(op: &Store, path: &str) -> bool {
    decode::is_played(path) && op.local_file(path).is_none_or(|f| !on_home_disk(&f))
}

#[cfg(unix)]
fn on_home_disk(file: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let dev = |p: &std::path::Path| std::fs::metadata(p).map(|m| m.dev()).ok();
    std::env::home_dir().is_some_and(|home| dev(file).is_some() && dev(file) == dev(&home))
}

/// Same drive letter as the home folder. A local folder's files come as `\\?\C:\…` (verbatim,
/// `source::paths`) and the home as `C:\…`: their first parts never matched, so every local
/// video went through `SLOW` (audit of 9/12, [Inference] from the Windows log).
#[cfg(windows)]
fn on_home_disk(file: &std::path::Path) -> bool {
    std::env::home_dir().is_some_and(|home| same_drive(&file.to_string_lossy(), &home.to_string_lossy()))
}

/// Two Windows paths on the same drive letter, verbatim (`\\?\C:\`) or not; a network path
/// (`\\server\share`, `\\?\UNC\…`) has none.
#[cfg(any(windows, test))]
fn same_drive(a: &str, b: &str) -> bool {
    let drive = |p: &str| {
        let p = p.strip_prefix(r"\\?\").unwrap_or(p).as_bytes();
        (p.len() >= 2 && p[0].is_ascii_alphabetic() && p[1] == b':').then(|| p[0].to_ascii_uppercase())
    };
    drive(a).is_some_and(|d| drive(b) == Some(d))
}

/// A frame of a video (see `mpv::still`), opaque so the cache keeps it as JPEG. On the home disk
/// one per thumbnail worker, as images: with one decoding thread each, 32 at a time make 73 a
/// second, 4 made 11 (2026-10-27).
pub(crate) async fn video_still(op: &Store, path: &str, size: u64, side: u32) -> Result<image::DynamicImage, String> {
    // A thumbnail without the video engine: no frame can be made, so the video is not read for
    // one. A phone video on Windows was copied whole first, then failed (1 GB, 32 s, #71).
    if side > 0 && !crate::mpv_load::available() {
        if whole_only(op)
            && let Some(img) = head_preview(op, path, size, side).await
        {
            return Ok(img);
        }
        return Err(NO_ENGINE.into());
    }
    if whole_only(op) {
        return still_from_copy(op, path, size, side).await;
    }
    still_tries(op, path, size, side).await.0
}

/// Where a thumbnail looks again when its frame at a tenth did not come in time. A film of a
/// network folder in Matroska without an index (3 GB, 93 minutes) is read from its start up to
/// the time asked: 310 MB to a tenth, past the 20 s of `mpv::still` at 14 MB/s. At 0.5% it reads
/// 23.5 MB (2.2 s) and its frame is the film's; at 0.25% the distributor's logo, at 0% black
/// (measured 9/12/2026, `still_reads::start_points`).
const NEAR_START: &str = "0.5%";

/// The frame of `mpv::still`, from a new reading of the file each time; a thumbnail whose frame
/// at a tenth did not come in time looks once more near the start (`NEAR_START`; Piero, 9/12).
/// A video whose frame comes, or that fails otherwise, is read once, as before. With the
/// attempts made.
async fn still_tries(op: &Store, path: &str, size: u64, side: u32) -> (Result<image::DynamicImage, String>, u32) {
    let first = still_at(op, path, size, side, None).await;
    if side == 0 || first.as_ref().err().is_none_or(|e| e != crate::mpv::STILL_TIMEOUT) {
        return (first, 1);
    }
    log!("still {path:?}: no frame at a tenth in time, again at {NEAR_START}");
    (still_at(op, path, size, side, Some(NEAR_START)).await, 2)
}

/// One attempt of `still_tries`: `mpv::still`, from `start` when given.
async fn still_at(op: &Store, path: &str, size: u64, side: u32, start: Option<&'static str>) -> Result<image::DynamicImage, String> {
    let input = video_input(Handle::current(), op, path, size);
    let begun = std::time::Instant::now();
    let more: Vec<_> = start.map(|s| ("start", s)).into_iter().collect();
    let still = tokio::task::spawn_blocking(move || crate::mpv::still_with(input, side, &more).map(|i| image::DynamicImage::ImageRgba8(i).to_rgb8().into()))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    if op.local_file(path).is_none() {
        log!("still {path:?}: {} in {:.2} s, read a piece at a time", if still.is_ok() { "a frame" } else { "failed" }, begun.elapsed().as_secs_f64());
    }
    still
}

/// The error of a video's thumbnail without the video engine: the grid shows the video sign
/// waiting for the download.
pub(crate) const NO_ENGINE: &str = "no video engine";

/// The camera's preview in the first bytes of a phone video on Windows without partial reads
/// (`preview_jpeg` skips such a phone): the start of the file is read without reading anything before it.
async fn head_preview(op: &Store, path: &str, size: u64, side: u32) -> Option<image::DynamicImage> {
    let head = op.read_range(path, 0, size.min(crate::mp4::HEAD)).await.ok()?;
    decode::thumbnail(crate::mp4::thumbnail(&head)?, "preview.jpg", side).ok()
}

/// `video_still` for a phone on Windows: the file copied whole once (kept, so the viewer opens it
/// at once), then the camera's preview looked for in the copy, then a frame of it.
async fn still_from_copy(op: &Store, path: &str, size: u64, side: u32) -> Result<image::DynamicImage, String> {
    let start = std::time::Instant::now();
    let tmp = copy_whole(op, path, size, &AtomicU64::new(0)).await?;
    let copied = start.elapsed().as_secs_f64();
    // A thumbnail only: the preview is small, the viewer's still (side 0) is the full frame.
    if side > 0 {
        let local = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&std::env::temp_dir().to_string_lossy())).map_err(|e| e.to_string())?);
        let name = tmp.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if let Some(jpeg) = preview_jpeg(&local, &name, size).await
            && let Ok(img) = decode::thumbnail(&jpeg, "preview.jpg", side)
        {
            log!("still {path:?}: the video's preview, copied in {copied:.2} s");
            return Ok(img);
        }
    }
    let input = crate::mpv::Input::File(tmp);
    let img = tokio::task::spawn_blocking(move || crate::mpv::still(input, side).map(|i| image::DynamicImage::ImageRgba8(i).to_rgb8().into()))
        .await
        .unwrap_or_else(|e| Err(e.to_string()))?;
    log!("still {path:?}: a frame, copied in {copied:.2} s, {:.2} s in all", start.elapsed().as_secs_f64());
    Ok(img)
}

#[cfg(test)]
mod tests {
    /// The kept copies (`COPIES`) are one list for the whole process: a test that makes a whole
    /// copy can lose it to another one running at the same time (the oldest removed past
    /// `KEPT_COPIES`, all of them by `forget_copies`). Those tests take this lock, one at a time.
    static SHARED_COPIES: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn shared_copies() -> std::sync::MutexGuard<'static, ()> {
        SHARED_COPIES.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Audit N11.d2: the thumbnail a phone gives is decoded at the size it is shown, as every
    /// thumbnail, not whole: a phone may say that any picture is one. Made up, 2000 × 2000 (12 MB).
    #[test]
    fn a_phones_thumbnail_is_not_decoded_whole() {
        let mut jpeg = Vec::new();
        image::DynamicImage::new_rgb8(2000, 2000).write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let (img, held) = crate::test_alloc::peak(|| super::decoded(&jpeg).unwrap());
        assert!(img.width() <= super::THUMB_SIDE && held < 6 << 20, "{} × {}, {held} bytes held", img.width(), img.height());
        assert!(super::decoded(b"\xFF\xD8\xFF made up, no picture").is_none());
    }

    /// Audit 27/11 V.1 on a real phone: the player closes while a read of 1 MiB of a big file of
    /// the phone is under way, 20 times, at a different moment each time; after every close the
    /// phone must still list a folder (26/11 a read let go half way left the Redmi answering
    /// nothing). The biggest file of `DCIM/Camera/` or `DCIM/EyeCanSee-guida/` of the first
    /// storage is read, never written:
    /// `EYECANSEE_MTP=<serial> cargo test closing_a_phone_read_live -- --ignored --nocapture`
    #[test]
    #[ignore = "needs the phone, EYECANSEE_MTP=<serial>"]
    fn closing_a_phone_read_live() {
        use crate::mpv::Reader;
        use std::time::{Duration, Instant};
        let serial = std::env::var("EYECANSEE_MTP").expect("EYECANSEE_MTP not set");
        let rt = tokio::runtime::Runtime::new().unwrap();
        let op = Store::Mtp(Arc::new(crate::mtp::Phone::new(&serial)));
        let (dir, file, size) = rt.block_on(async {
            let first = op.list("").await.map_err(|e| format!("{e:?}")).unwrap().dirs[0].clone();
            let mut best: Option<(String, String, u64)> = None;
            for sub in ["DCIM/Camera/", "DCIM/EyeCanSee-guida/"] {
                let dir = format!("{first}{sub}");
                if let Ok(l) = op.list(&dir).await {
                    for f in l.files {
                        if best.as_ref().is_none_or(|b| f.size > b.2) {
                            best = Some((dir.clone(), f.path.clone(), f.size));
                        }
                    }
                }
            }
            best.expect("no file in DCIM/Camera or DCIM/EyeCanSee-guida")
        });
        println!("reading {file}, {size} bytes");
        assert!(size >= 4 << 20, "{file} is too small: {size} bytes");
        for round in 0..20u64 {
            let reader = Arc::new(StoreReader::new(rt.handle().clone(), &op, &file, size, false));
            let r = reader.clone();
            let offset = (round * (37 << 20)) % (size - (1 << 20));
            let reading = std::thread::spawn(move || r.read(offset, 1 << 20).map(|b| b.len()));
            std::thread::sleep(Duration::from_millis(5 + round * 7));
            reader.cancel();
            let read = reading.join().unwrap();
            drop(reader);
            let t = Instant::now();
            let listed = rt.block_on(async { tokio::time::timeout(Duration::from_secs(20), op.list(&dir)).await });
            let ok = matches!(listed, Ok(Ok(_)));
            println!("round {round}: read {read:?}, listing {} in {:?}", if ok { "ok" } else { "FAILED" }, t.elapsed());
            assert!(ok, "round {round}: the phone did not list {dir} after the close");
        }
    }

    /// A video's metadata are kept under a key that changes when a `.SRT` or a `gps.sqlite` comes
    /// beside it later: they are read again instead of staying without the position (15/11).
    #[test]
    fn meta_key_counts_the_files_beside() {
        let dir = std::env::temp_dir().join(format!("eyecansee-beside-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("card/DCIM")).unwrap();
        std::fs::write(dir.join("card/DCIM/DJI_0001.MP4"), b"video").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let file = File { path: "card/DCIM/DJI_0001.MP4".into(), size: 5, modified: "m".into() };
        let key = |f: &File| rt.block_on(meta_key(&op, f)).modified;
        let alone = key(&file);
        std::fs::write(dir.join("card/DCIM/DJI_0001.SRT"), b"[latitude: 12.3] [longitude: 67.8]").unwrap();
        let with_srt = key(&file);
        std::fs::write(dir.join("card/gps.sqlite"), b"track").unwrap();
        let with_gps = key(&file);
        assert!(alone != with_srt && with_srt != with_gps && alone != with_gps, "{alone:?} {with_srt:?} {with_gps:?}");
        assert_eq!(key(&file), with_gps, "the same files beside: the same key");
        // Pictures keep their own key.
        let photo = File { path: "card/DCIM/a.jpg".into(), ..file.clone() };
        assert_eq!(key(&photo), "m");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    use super::*;
    use crate::mpv::Reader;

    /// #275: the size of a box comes from the file, up to the largest 64-bit number (size 1 and
    /// a 64-bit size after the type); added to where the box starts it went past the largest
    /// number: a panic in a debug build. Read as a box that does not fit.
    #[test]
    fn box_size_too_large() {
        let mut file = [&16u32.to_be_bytes()[..], b"ftypisomisom"].concat();
        file.extend([&1u32.to_be_bytes()[..], b"moov", &u64::MAX.to_be_bytes()].concat());
        let end = file.len() as u64 + 1000;
        let file = &file;
        let read = |at: u64, len: u64| async move { file.get(at as usize..(at as usize + len as usize).min(file.len())).map(<[u8]>::to_vec) };
        let rt = tokio::runtime::Runtime::new().unwrap();
        assert_eq!(rt.block_on(find_box(&read, 0, end, b"moov")), None);
    }

    /// The same file asked twice at once (the viewer during its thumbnail): copied once.
    #[test]
    fn one_copy_at_once() {
        let _copies = shared_copies();
        let dir = std::env::temp_dir().join(format!("eyecansee-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let data = vec![7u8; 2_000_000];
        std::fs::write(dir.join("w.mp4"), &data).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let (a, b) = (AtomicU64::new(0), AtomicU64::new(0));
        let (x, y) = rt.block_on(futures_util::future::join(copy_whole(&op, "w.mp4", 2_000_000, &a), copy_whole(&op, "w.mp4", 2_000_000, &b)));
        assert_eq!(x.unwrap(), y.unwrap(), "one copy for both");
        assert_eq!(b.load(Ordering::Relaxed), 2_000_000, "the one waiting sees it done");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A video of a phone or a server copied whole, as mpv reads it on Windows. Only the Unix
    /// tests of the permissions use it.
    #[cfg(unix)]
    fn copied(dir: &std::path::Path, name: &str) -> PathBuf {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), b"the video").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(copy_whole(&op, name, 9, &AtomicU64::new(0))).unwrap()
    }

    /// #190: the whole copy of a video goes to the temporary folder, which every user of the
    /// computer can list, with the permissions of any new file (readable by all). Only its owner
    /// must be able to read it.
    #[test]
    #[cfg(unix)]
    fn whole_copy_is_private() {
        let _copies = shared_copies();
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("eyecansee-copy-private-{}", std::process::id()));
        let tmp = copied(&dir, "private.mp4");
        let mode = std::fs::metadata(&tmp).unwrap().permissions().mode() & 0o777;
        println!("{}: permissions {mode:o}", tmp.display());
        let _ = std::fs::remove_file(&tmp);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(mode & 0o077, 0, "permissions {mode:o}");
    }

    /// #190: the name of the copy can be worked out before it is made (the process number and a
    /// count from zero) and it is made with `File::create`, which follows a link already there:
    /// someone else on the computer who leaves links under those names gets the video written
    /// over the file of ours they point to. The copy must never go through a link.
    #[test]
    #[cfg(unix)]
    fn whole_copy_follows_no_link() {
        let _copies = shared_copies();
        let dir = std::env::temp_dir().join(format!("eyecansee-copy-link-{}", std::process::id()));
        let ours = std::env::temp_dir().join(format!("eyecansee-copy-ours-{}", std::process::id()));
        std::fs::write(&ours, b"ours").unwrap();
        // The next names, wherever the count has got to in this run of the tests.
        let links: Vec<PathBuf> = (0..64).map(|n| std::env::temp_dir().join(format!("{}{}-{n}.tmp", temp_prefix(), std::process::id()))).collect();
        for link in &links {
            std::os::unix::fs::symlink(&ours, link).unwrap();
        }
        let tmp = copied(&dir, "linked.mp4");
        let after = std::fs::read(&ours).unwrap();
        println!("{}: our file now holds {:?}", tmp.display(), String::from_utf8_lossy(&after));
        for f in links.iter().chain([&tmp, &ours]) {
            let _ = std::fs::remove_file(f);
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(after, b"ours", "the copy was written through a link, over another file");
    }

    /// A reader that copies the file whole first (a phone on Windows): the reads match the file,
    /// the copy goes away with the reader.
    #[test]
    fn whole_copy_reader() {
        let _copies = shared_copies();
        let dir = std::env::temp_dir().join(format!("eyecansee-whole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let data: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(dir.join("v.mp4"), &data).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let reader = StoreReader::new(rt.handle().clone(), &op, "v.mp4", data.len() as u64, true);
        assert_eq!(reader.read(2_999_000, 5_000).unwrap(), data[2_999_000..]);
        assert_eq!(reader.read(10, 100).unwrap(), data[10..110]);
        // What the viewer's bar shows: all of it once copied.
        assert_eq!(reader.copied.load(Ordering::Relaxed), data.len() as u64);
        let tmp = reader.copy.as_ref().unwrap().get().unwrap().as_ref().unwrap().0.clone();
        assert!(tmp.exists());
        // Kept after the viewer closes: opened again, the same copy, nothing read.
        drop(reader);
        std::fs::remove_file(dir.join("v.mp4")).unwrap();
        let again = StoreReader::new(rt.handle().clone(), &op, "v.mp4", data.len() as u64, true);
        assert_eq!(again.read(10, 100).unwrap(), data[10..110]);
        assert_eq!(again.copy.as_ref().unwrap().get().unwrap().as_ref().unwrap().0, tmp);
        // Removed from the cache while open (thumbnails of other videos): still read.
        forget_copies();
        assert!(!tmp.exists() || cfg!(windows));
        assert_eq!(again.read(2_999_000, 5_000).unwrap(), data[2_999_000..]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #276: the player closes while a read waits on a phone or a server that does not answer:
    /// the read ends at once, and every later one too, with the cancelled error.
    #[test]
    fn closing_lets_a_waiting_read_go() {
        use crate::mpv::Reader;
        let dir = std::env::temp_dir().join(format!("eyecansee-closing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("v.mp4"), [1u8; 100]).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let reader = Arc::new(StoreReader::new(rt.handle().clone(), &op, "v.mp4", 100, false));
        assert_eq!(reader.read(0, 10).unwrap(), [1u8; 10]);
        // A phone that never answers: only the close can end the wait.
        let r = reader.clone();
        let (back_tx, back) = std::sync::mpsc::channel();
        std::thread::spawn(move || back_tx.send(r.until_closed(std::future::pending::<Result<(), String>>())));
        crate::test_wait::Wait::within(60).until("the read waiting", || reader.closed.receiver_count() > 0);
        assert!(back.try_recv().is_err(), "the read ended before the close");
        reader.cancel();
        let r = back.recv_timeout(crate::test_wait::limit(60)).expect("the read still waiting after the close");
        let cancelled = said(("error-cancelled", String::new()));
        assert_eq!(r, Err(cancelled.clone()));
        assert_eq!(reader.read(0, 10), Err(cancelled));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit V.1 (27/11): the player closes while a read of the phone is under way. The read is
    /// not let go half way: it ends by itself, only the waiting for it stops. A phone's transfer
    /// dropped half way left the phone answering nothing (Redmi Note 9 Pro, 26/11 night).
    #[test]
    fn closing_lets_a_read_under_way_end() {
        use std::sync::atomic::AtomicBool;
        use std::time::Duration;
        /// Raises its second flag when dropped before the first is raised: let go half way.
        struct Under(Arc<AtomicBool>, Arc<AtomicBool>);
        impl Drop for Under {
            fn drop(&mut self) {
                if !self.0.load(Ordering::Relaxed) {
                    self.1.store(true, Ordering::Relaxed);
                }
            }
        }
        // No time limits, which a loaded machine can pass (R20, 29/11/2026: the close comes back in
        // under 1 ms, but this test once failed in the whole suite): the read waits for `release`,
        // so the close must come back while the read is still under way, and the read ends only
        // after it, by itself. A close that waited for the read would never come back: past the
        // tests' limit the test fails saying so.
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&std::env::temp_dir().to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let reader = Arc::new(StoreReader::new(rt.handle().clone(), &op, "v.mp4", 100, false));
        let (ended, dropped) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (under, done) = (Under(ended.clone(), dropped.clone()), ended.clone());
        let (started_tx, started) = std::sync::mpsc::channel();
        let release = Arc::new(tokio::sync::Notify::new());
        let go = release.clone();
        let work = async move {
            let _under = under;
            let _ = started_tx.send(());
            go.notified().await;
            done.store(true, Ordering::Relaxed);
            Ok::<_, String>(())
        };
        let r = reader.clone();
        let waiting = std::thread::spawn(move || r.until_closed(work));
        // Closed only once the read is under way: before, the close would not even start it.
        started.recv_timeout(crate::test_wait::limit(60)).expect("the read did not start");
        reader.cancel();
        let (back_tx, back) = std::sync::mpsc::channel();
        std::thread::spawn(move || back_tx.send(waiting.join().unwrap()));
        let r = back.recv_timeout(crate::test_wait::limit(60)).expect("the close waited for the read");
        assert_eq!(r, Err(said(("error-cancelled", String::new()))));
        assert!(!ended.load(Ordering::Relaxed) && !dropped.load(Ordering::Relaxed), "the read ended or was let go at the close");
        release.notify_one();
        let wait = crate::test_wait::Wait::new();
        while !ended.load(Ordering::Relaxed) && !dropped.load(Ordering::Relaxed) && !wait.over() {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!dropped.load(Ordering::Relaxed), "the read was let go half way at the close");
        assert!(ended.load(Ordering::Relaxed), "the read did not end by itself");
    }

    /// Audit V.1 and V.5 (27/11): the player closes during the whole copy of a phone's video (a
    /// phone on Windows without partial reads). The copy is not let go half way: it stops by its
    /// own way, which on a phone gives the phone back clean (`Phone::stop_download`), and nothing
    /// of it is left behind: no copy waiting to be followed, whose bytes a viewer opened again
    /// counted from where the old one had got to (V.5), no whole copy made after the close.
    #[test]
    fn closing_during_a_whole_copy_stops_it_by_its_own_way() {
        let _copies = shared_copies();
        let dir = std::env::temp_dir().join(format!("eyecansee-closing-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("closing-copy.mp4"), [5u8; 1000]).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        // The copy waits for its turn while the player closes.
        let held = rt.block_on(ONE_COPY.acquire()).unwrap();
        let reader = Arc::new(StoreReader::new(rt.handle().clone(), &op, "closing-copy.mp4", 1000, true));
        let r = reader.clone();
        let waiting = std::thread::spawn(move || r.read(0, 10));
        let key = "closing-copy.mp4\u{0}1000";
        let in_flight = || IN_FLIGHT.lock().unwrap().iter().find(|(k, _)| k == key).map(|(_, f)| f.clone());
        let wait = crate::test_wait::Wait::within(60);
        // The read waits for its copy, which waits for its turn.
        wait.until("the copy asked", || in_flight().is_some_and(|f| f.waiters.load(Ordering::Relaxed) == 1));
        let copy = in_flight().unwrap();
        reader.cancel();
        let read = waiting.join().unwrap();
        drop(held);
        // Its turn come, the copy has seen the close and ended.
        wait.until("the end of the copy", || copy.done.borrow().is_some());
        let left = in_flight().is_some();
        let made = kept_copy(key, 1000);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(read, Err(said(("error-cancelled", String::new()))));
        assert!(!left, "the copy left behind, waiting to be followed, after the close");
        assert!(made.is_none(), "the copy went on to its end after the close: {made:?}");
    }

    /// Without the video engine (#71): the camera's preview in the first bytes is found; a
    /// preview after them, or none, gives nothing (the whole file is not read for it).
    #[test]
    fn preview_in_head_only() {
        let mp4_box = |kind: &[u8; 4], content: &[u8]| [&((content.len() + 8) as u32).to_be_bytes()[..], kind, content].concat();
        let mut jpeg = Vec::new();
        image::DynamicImage::new_rgb8(32, 18).write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let moov = mp4_box(b"moov", &mp4_box(b"udta", &mp4_box(b"thmb", &jpeg)));
        let (ftyp, mdat) = (mp4_box(b"ftyp", b"isomisom"), mp4_box(b"mdat", &vec![9; 200_000]));
        let dir = std::env::temp_dir().join(format!("eyecansee-head-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("first.mp4"), [&ftyp[..], &moov, &mdat].concat()).unwrap();
        std::fs::write(dir.join("last.mp4"), [&ftyp[..], &mdat, &moov].concat()).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(dir.to_str().unwrap())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        let size = |n: &str| std::fs::metadata(dir.join(n)).unwrap().len();
        let first = rt.block_on(head_preview(&op, "first.mp4", size("first.mp4"), 16)).expect("preview at the start");
        assert_eq!((first.width(), first.height()), (16, 9));
        assert!(rt.block_on(head_preview(&op, "last.mp4", size("last.mp4"), 16)).is_none(), "moov after the first bytes");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Piero, 9/12: only a thumbnail whose frame at a tenth did not come in time looks again near
    /// the start. A video whose frame comes is read once, at a tenth as before: from the home disk
    /// and from a server (the fake FTP server). Skipped without libmpv.
    #[test]
    fn a_good_video_is_read_once() {
        use crate::source::Store;
        if !crate::mpv_load::available() {
            crate::test_skip::skip("no libmpv");
            return;
        }
        let video = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("site/img/mtp-open.mp4");
        let (dir, size) = (video.parent().unwrap().to_path_buf(), std::fs::metadata(&video).unwrap().len());
        let (target, seen) = crate::ftp::tests::fake::start();
        *seen.disk.lock().unwrap() = Some(dir.clone());
        let home = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Runtime::new().unwrap();
        for (op, path) in [(home, "mtp-open.mp4"), (Store::Ftp(crate::ftp::Server::shared(target)), "disk/mtp-open.mp4")] {
            let (still, tries) = rt.block_on(super::still_tries(&op, path, size, crate::loader::THUMB_SIDE));
            assert!(still.is_ok() && tries == 1, "{path}: {:?}, {tries} attempts", still.err());
        }
    }

    /// Audit of 9/12: on Windows a local folder's video (`\\?\C:\…`) is on the home disk
    /// (`C:\…`); a network folder's is not. The comparison, on every system.
    #[test]
    fn same_drive_with_verbatim_paths() {
        use super::same_drive;
        assert!(same_drive(r"\\?\C:\Users\someone\Desktop\a.mkv", r"C:\Users\someone"));
        assert!(same_drive(r"c:\Videos\a.mp4", r"C:\Users\someone"));
        assert!(!same_drive(r"\\?\D:\Videos\a.mp4", r"C:\Users\someone"));
        assert!(!same_drive(r"\\?\UNC\nas\Media\a.mkv", r"C:\Users\someone"));
        assert!(!same_drive(r"\\nas\Media\a.mkv", r"C:\Users\someone"));
        assert!(!same_drive(r"\\nas\Media\a.mkv", r"\\nas\Media"));
    }

    /// The same on Windows with the real home folder (runs only there: Windows 11).
    #[cfg(windows)]
    #[test]
    fn home_disk_with_verbatim_paths() {
        let home = std::env::home_dir().unwrap();
        let local = format!(r"\\?\{}\a.mp4", home.display());
        assert!(super::on_home_disk(std::path::Path::new(&local)), "{local}");
        assert!(!super::on_home_disk(std::path::Path::new(r"\\?\UNC\nas\Media\a.mp4")));
    }

    /// Windows log of 9/12: the preview inside a video was searched again and again for the same
    /// file (up to 13 times). A video without one is searched once in the session: here a server's
    /// (the fake FTP server, which counts its reads), the second time with no read.
    #[test]
    fn a_video_without_preview_is_searched_once() {
        let dir = std::env::temp_dir().join(format!("eyecansee-no-preview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/site/img/mtp-open.mp4"), dir.join("a.mp4")).unwrap();
        let (target, seen) = crate::ftp::tests::fake::start();
        *seen.disk.lock().unwrap() = Some(dir.clone());
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        let file = File { path: "disk/a.mp4".into(), size: std::fs::metadata(dir.join("a.mp4")).unwrap().len(), modified: "2026-12-09 12:00".into() };
        let base = format!("ftp-no-preview-{}/", std::process::id());
        let rt = tokio::runtime::Runtime::new().unwrap();
        assert!(rt.block_on(super::preview(&op, &base, &file)).is_none(), "the video has a preview");
        let first = seen.retrs.load(Ordering::SeqCst);
        assert!(rt.block_on(super::preview(&op, &base, &file)).is_none());
        let again = seen.retrs.load(Ordering::SeqCst) - first;
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(first > 0 && again == 0, "{first} reads the first time, {again} the second");
    }
}
