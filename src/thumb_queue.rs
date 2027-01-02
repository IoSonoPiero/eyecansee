//! Thumbnails in the background: the priority queue the UI rewrites, the workers that take from
//! it (from the cache when there, otherwise made from the file: videos of slow disks two at a
//! time, after the pictures), and the upkeep of the cache. Split from `loader.rs` on 2026-11-01.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use eframe::egui::{ColorImage, Context};
use tokio::sync::Notify;

use crate::loader::{Msg, THUMB_SIDE, siblings_told};
use crate::source::{self, File, Store};
use crate::thumb_details::Read;
use crate::thumb_memory::{self, Budget, Reservation};
use crate::video_read::{SLOW, preview, slow_video, video_still};
use crate::view_memory::NotRead;
use crate::{decode, thumbcache};

/// The thumbnails of the grid kept, done, asked and queued, and their details: part of `App`
/// (moved out of `main.rs` on 2026-12-15, audit A.3).
#[derive(Default)]
pub(crate) struct ThumbState {
    /// The window of `App::thumbs` kept in memory around the visible rows.
    pub(crate) thumb_keep: std::ops::Range<usize>,
    /// Thumbnails already done (on disk), not to be queued again for background generation.
    pub(crate) generated: HashSet<usize>,
    /// The details under the thumbnails (#139) that came, by path, and those asked meanwhile.
    pub(crate) thumb_infos: HashMap<crate::thumb_details::Version, crate::thumb_details::Info>,
    pub(crate) info_asked: HashSet<crate::thumb_details::Version>,
    /// Those asked again once after an answer without details (`on_info`), in this folder.
    pub(crate) info_retried: HashSet<crate::thumb_details::Version>,
    /// Last queue sent to the loader: (visible images, selected, generation).
    pub(crate) thumb_queue_key: Option<(std::ops::Range<usize>, Option<usize>, u64)>,
}

#[derive(Default)]
pub(crate) struct ThumbQueue {
    pub(crate) generation: u64,
    /// Positions in `files`, in the order they are made.
    pub(crate) items: VecDeque<usize>,
    /// The files of the folder of this generation, copied once for all the queues of it: each
    /// row scrolled copied the file of nearly every one (audit 1.9).
    pub(crate) files: Arc<Vec<File>>,
    /// Items taken so far in this generation: the number of each one, in the order taken. Not
    /// counted from 0 again when the queue is rewritten: a video taken from the queue before
    /// still goes to `slow` with its number (audit of 9/12: it took another one's place there,
    /// which was then never made).
    pub(crate) taken: usize,
    /// Videos of a slow disk not in the cache, by their number (`taken`): made two at a time
    /// (`SLOW`), always the first one, so they come in the order taken whatever order the cache
    /// checks end in.
    pub(crate) slow: BTreeMap<usize, (usize, File)>,
    /// Source closed: the workers exit and release the source. They used to stay alive forever,
    /// and a phone stayed open: reopening it after switching elsewhere gave "device in use".
    pub(crate) closed: bool,
    /// A queue with files was given for this generation (the log says the first one).
    asked: bool,
    /// Videos of this generation whose preview is being searched, by position in `files`: not
    /// taken again meanwhile when a new queue puts them back (Windows log of 9/12).
    previewing: HashSet<usize>,
    /// Slow videos of this generation being made (`make_slow`), by position in `files`: not taken
    /// again meanwhile, nor put back among those waiting, when a new queue puts them back (audit
    /// of 9/12: one made twice held one of the two SLOW places for about 40 s).
    making: HashSet<usize>,
    /// A worker waits for a SLOW place for the slow videos (`idle`): only one, so a place asked
    /// for by the viewer meanwhile is not put behind every worker of the folder. Kept by the
    /// queues after it: it belongs to the worker, not to a queue.
    slow_waiter: bool,
    /// Tests: the workers of this queue, and those with nothing to do (`idle`).
    #[cfg(test)]
    pub(crate) workers: usize,
    #[cfg(test)]
    idle: usize,
}

impl ThumbQueue {
    /// Tests: nothing in the queue and every worker waiting: what was asked was made and sent, or
    /// waits for a SLOW place (`slow`), the worker that asks for one in its line.
    #[cfg(test)]
    pub(crate) fn at_rest(&self) -> bool {
        self.items.is_empty() && self.workers > 0 && self.idle == self.workers
    }

    /// `Loader::set_thumb_queue`: `order` in place of the queue, with the files of this
    /// generation kept, or copied by `files` for a new one.
    pub(crate) fn replace(&mut self, generation: u64, order: Vec<usize>, files: impl FnOnce() -> Vec<File>) {
        let files = if self.generation == generation && !self.files.is_empty() { self.files.clone() } else { Arc::new(files()) };
        // Piero, 9/12: the moment a folder's thumbnails are asked for, to measure each one from it.
        let first = self.first_asked(generation, &order);
        if first {
            log!("thumbnails asked: {} of {} files, generation {generation}", order.len(), files.len());
        }
        let same = self.generation == generation;
        let asked = first || (same && self.asked);
        let previewing = if same { std::mem::take(&mut self.previewing) } else { HashSet::new() };
        let making = if same { std::mem::take(&mut self.making) } else { HashSet::new() };
        let slow_waiter = self.slow_waiter;
        let taken = if same { self.taken } else { 0 };
        *self = ThumbQueue {
            generation, items: order.into(), files, taken, slow: BTreeMap::new(), closed: false, asked, previewing, making, slow_waiter,
            #[cfg(test)]
            workers: self.workers,
            #[cfg(test)]
            idle: self.idle,
        };
    }

    /// Whether `order` is the first queue with files of `generation`: `next_generation` gives
    /// an empty one first, so the log said "0 of 0" for every folder.
    fn first_asked(&self, generation: u64, order: &[usize]) -> bool {
        !order.is_empty() && (self.generation != generation || !self.asked)
    }

    /// The next file to make: its generation, its number among those taken, and its position
    /// in `files` with the file.
    /// A video's preview is then being searched (`previewing`) until `previewed`.
    fn take(&mut self) -> Option<(u64, usize, (usize, File))> {
        let (generation, at) = (self.generation, self.taken);
        let item = loop {
            let i = self.items.pop_front()?;
            if !self.previewing.contains(&i) && !self.making.contains(&i) {
                break self.files.get(i).map(|f| (i, f.clone()));
            }
        };
        if let Some((i, file)) = &item
            && decode::is_played(&file.path)
        {
            self.previewing.insert(*i);
        }
        self.taken += usize::from(item.is_some());
        item.map(|item| (generation, at, item))
    }

    /// The video at `index` of a slow disk, taken `at`, its preview searched and not found, waits
    /// for the slow videos' turn (not for a queue of another generation). Out of `previewing` here,
    /// not before: in between a new queue took it again, and it was made twice. Not if it is already
    /// waiting or being made. Whether pictures are still queued before it.
    fn wait_slow(&mut self, generation: u64, at: usize, index: usize, file: File) -> bool {
        if self.generation == generation {
            self.previewing.remove(&index);
            if !self.making.contains(&index) && !self.slow.values().any(|(i, _)| *i == index) {
                self.slow.insert(at, (index, file));
            }
        }
        !self.items.is_empty()
    }

    /// The first slow video waiting, with its generation; none for a closed queue (its loader
    /// dropped): nothing more is made for it.
    /// It is then being made (`making`) until `slow_made`.
    fn next_slow(&mut self) -> Option<(u64, (usize, File))> {
        let generation = self.generation;
        let (_, item) = if self.closed { None } else { self.slow.pop_first() }?;
        self.making.insert(item.0);
        Some((generation, item))
    }

    /// The slow video at `index` was made (or not).
    fn slow_made(&mut self, generation: u64, index: usize) {
        if self.generation == generation {
            self.making.remove(&index);
        }
    }

    /// The preview of the video at `index` was searched (found or not).
    fn previewed(&mut self, generation: u64, index: usize) {
        if self.generation == generation {
            self.previewing.remove(&index);
        }
    }
}

pub(crate) async fn thumb_worker(
    op: Store,
    base: String,
    queue: Arc<Mutex<ThumbQueue>>,
    wake: Arc<Notify>,
    tx: Sender<Msg>,
    ctx: Context,
) {
    let send = |generation, index, image| {
        ctx.request_repaint();
        tx.send(Msg::Loaded { generation, index, thumb: true, image, halves: Vec::new() }).is_ok()
    };
    loop {
        // Register before looking at the queue: a new queue arriving in the meantime must not be lost.
        let notified = wake.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        let next = {
            let mut q = queue.lock().unwrap();
            if q.closed {
                return;
            }
            q.take()
        };
        let Some((generation, at, (index, file))) = next else {
            if !idle(&op, &base, &queue, &send, notified).await {
                return;
            }
            continue;
        };
        let start = std::time::Instant::now();
        log!("thumbnail {index} {:?}: started, {} bytes", file.path, file.size);
        // From the cache at once: a thumbnail already made never waits for a SLOW place.
        let kept = send_cached(&base, &file, |img| {
            queue.lock().unwrap().previewed(generation, index);
            log!("thumbnail {index} {:?}: from the cache, in {:.2} s", file.path, start.elapsed().as_secs_f64());
            send(generation, index, Ok(img))
        });
        match kept.await {
            Some(true) => continue,
            Some(false) => return, // window closed
            None => {}
        }
        // Then a preview inside the video: it never needs a SLOW place either.
        let found = if decode::is_played(&file.path) { preview(&op, &base, &file).await } else { None };
        // A slow video leaves `previewing` when it waits for its turn (`wait_slow`).
        let slow = found.is_none() && slow_video(&op, &file.path);
        if !slow {
            queue.lock().unwrap().previewed(generation, index);
        }
        let sent = match found {
            Some(img) => {
                log!("thumbnail {index} {:?}: the preview inside the video, in {:.2} s", file.path, start.elapsed().as_secs_f64());
                send(generation, index, Ok(img))
            }
            // Made after the pictures still queued: a phone video is copied whole first (8.8 s for
            // one on a POCO X6 Pro, Windows), and every photo waited behind it (2026-11-08).
            None if slow => {
                log!("thumbnail {index} {:?}: waits for the slow videos' turn", file.path);
                let pictures_left = queue.lock().unwrap().wait_slow(generation, at, index, file);
                pictures_left || make_slow(&op, &base, &queue, &send, None).await
            }
            None => {
                let path = file.path.clone();
                let made = generate(&op, &base, file, || wanted(&queue, generation)).await;
                done(index, &path, start, &made);
                send(generation, index, made)
            }
        };
        if !sent {
            return; // window closed
        }
    }
}

/// No pictures left: the slow videos waiting, then a wait for a new queue; while slow videos
/// still wait, one worker also waits for a SLOW place, which another loader or the viewer may
/// give back without waking anyone (audit of 9/12: a video waited until the grid rewrote the
/// queue, forever if it did not). Only one: SLOW gives its places in order of asking, and the
/// viewer's came after every worker (7 of 8 videos made before it). False if the window is closed.
async fn idle(op: &Store, base: &str, queue: &Mutex<ThumbQueue>, send: &impl Fn(u64, usize, Result<ColorImage, String>) -> bool, notified: std::pin::Pin<&mut tokio::sync::futures::Notified<'_>>) -> bool {
    if !make_slow(op, base, queue, send, None).await {
        return false;
    }
    let waiter = {
        let mut q = queue.lock().unwrap();
        let waiter = !q.slow.is_empty() && !q.slow_waiter;
        q.slow_waiter |= waiter;
        waiter
    };
    #[cfg(test)]
    let _idle = tests::Idle::new(queue);
    if !waiter {
        notified.await;
        return true;
    }
    let _waiting = SlowWaiter(queue);
    tokio::select! {
        () = notified => true,
        place = SLOW.acquire() => match place {
            Ok(place) => make_slow(op, base, queue, send, Some(place)).await,
            Err(_) => true,
        },
    }
}

/// The worker of `idle` waiting for a SLOW place: when it stops, another may.
struct SlowWaiter<'a>(&'a Mutex<ThumbQueue>);

impl Drop for SlowWaiter<'_> {
    fn drop(&mut self) {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).slow_waiter = false;
    }
}

/// While a SLOW place is free, the slow videos waiting, first position first; `first`, a place
/// already taken, is used first. Whoever adds one tries afterwards; whoever finds none gives the
/// place back and looks again, so none is left waiting. False if the window is closed.
async fn make_slow(op: &Store, base: &str, queue: &Mutex<ThumbQueue>, send: &impl Fn(u64, usize, Result<ColorImage, String>) -> bool, mut first: Option<tokio::sync::SemaphorePermit<'static>>) -> bool {
    loop {
        let Some(place) = first.take().or_else(|| SLOW.try_acquire().ok()) else { return true };
        let next = queue.lock().unwrap().next_slow();
        let Some((generation, (index, file))) = next else {
            drop(place);
            let q = queue.lock().unwrap();
            if q.closed || q.slow.is_empty() {
                return true;
            }
            continue;
        };
        let (start, path) = (std::time::Instant::now(), file.path.clone());
        log!("thumbnail {index} {path:?}: slow video started");
        let made = generate(op, base, file, || true).await;
        done(index, &path, start, &made);
        queue.lock().unwrap().slow_made(generation, index);
        if !send(generation, index, made) {
            return false;
        }
    }
}

/// Piero, 9/12: the end of a thumbnail made from the file, with its time and how it ended.
fn done(index: usize, path: &str, start: std::time::Instant, made: &Result<ColorImage, String>) {
    let how = match made {
        Ok(_) => "made".to_string(),
        Err(e) => format!("not made: {}", e.replace('\u{1}', ": ")),
    };
    log!("thumbnail {index} {path:?}: {how}, in {:.2} s", start.elapsed().as_secs_f64());
}

/// From the disk cache if present, otherwise generated and saved.
pub(crate) async fn thumbnail(op: &Store, base: &str, file: File) -> Result<ColorImage, String> {
    match cached(base, &file).await {
        Some(img) => Ok(img),
        None if decode::is_played(&file.path) => match preview(op, base, &file).await {
            Some(img) => Ok(img),
            None => generate(op, base, file, || true).await,
        },
        None => generate(op, base, file, || true).await,
    }
}

/// The details of `file` for the line under its thumbnail (#139): from the cache; else, for a
/// picture whose thumbnail is already made (a cache from before #139), read from the file once and
/// saved. `None` while its thumbnail is still to be made: `generate` saves them with it. Videos,
/// sounds, models and drawings: nothing read, nothing to show.
/// A TIFF whose details were kept before its pages were (#439) has them counted, if that costs
/// little (`count_pages`). `read`: with `No` only that, no file read for the details not kept; with
/// `Start` never a file read whole for them (`None` when its start does not say).
pub(crate) async fn file_info(op: &Store, base: &str, file: &File, read: Read) -> Option<crate::thumb_details::Info> {
    let (b, f) = (base.to_string(), file.clone());
    let (info, thumb) = tokio::task::spawn_blocking(move || match thumbcache::load_info(&b, &f) {
        Some(info) => (Some(info), None),
        None => (None, thumbcache::load(&b, &f).map(|t| (t.width(), t.height()))),
    })
    .await
    .ok()?;
    if let Some(mut info) = info {
        if info.pages.is_none() && tiff_name(&file.path) {
            info.pages = count_pages(op, file).await;
            if info.pages.is_some() {
                thumbcache::save_info(base, file, &info);
            }
        }
        return Some(info);
    }
    if read == Read::No {
        return None;
    }
    let path = &file.path;
    // A file read whole takes its turn with those of the thumbnails (`reading`), and one over half
    // the RAM is not read: the grid asked for many together (audit 30/12 N01.d1).
    let too_large = || thumb_memory::over_half(file.size, thumb_memory::ram());
    // A DWG or DXF whose thumbnail was made before its number was kept with it: read once.
    if crate::cad_convert::can_convert(path) {
        if read == Read::Start {
            return None;
        }
        if too_large() {
            return None;
        }
        let _turn = reading(base).reserve(file.size).await;
        let (bytes, name) = (op.read(path).await.ok()?, path.clone());
        let (drawing, revision) = tokio::task::spawn_blocking(move || crate::cad_meta::summary_of(&bytes, &name)).await.ok()?;
        let info = crate::thumb_details::Info { drawing, revision, ..Default::default() };
        thumbcache::save_info(base, file, &info);
        return Some(info);
    }
    if without_pixels(path) {
        return Some(Default::default());
    }
    if decode::is_played(path) {
        return video_info(op, base, file).await;
    }
    let thumb = thumb?;
    // The start of the file first: the size and the EXIF of a photo are in it. The whole file
    // only when they are not there (a TIFF or a RAW whose blocks are further on).
    let head = op.read_range(path, 0, HEAD.min(file.size)).await.ok();
    let full = file.size;
    let of = |bytes: Vec<u8>| {
        let name = file.path.clone();
        tokio::task::spawn_blocking(move || {
            let info = crate::thumb_details::Info::of(&bytes, &name, thumb, None);
            match info.pixels {
                Some(_) => info,
                // A rare format whose header is not read: decoded, as for its thumbnail.
                // Not one too large for the memory (`thumb_memory::over_half`).
                None if bytes.len() as u64 >= full => match thumb_memory::wait_for(&bytes, &name) {
                    Ok(_memory) => crate::thumb_details::Info { pixels: decode::thumbnail_sized(&bytes, &name, 1).ok().and_then(|(_, own)| own), ..info },
                    Err(_) => info,
                },
                None => info,
            }
        })
    };
    let mut info = match head {
        Some(bytes) => of(bytes).await.ok()?,
        None => crate::thumb_details::Info::default(),
    };
    if info.pixels.is_none() && file.size > HEAD && read == Read::Start {
        return None;
    }
    if info.pixels.is_none() && file.size > HEAD && !too_large() {
        let _turn = reading(base).reserve(file.size).await;
        #[cfg(test)]
        let _held = tests::Held::new(base, file.size);
        info = of(op.read(path).await.ok()?).await.ok()?;
    }
    // Not all in what was read of it.
    if info.pages.is_none() && tiff_name(path) && op.local_file(path).is_some() {
        info.pages = count_pages(op, file).await;
    }
    thumbcache::save_info(base, file, &info);
    Some(info)
}

/// Whether the file called `path` has no size in pixels to read: a model, a drawing, a PDF, one
/// that needs an engine not there, or an encrypted one, which is never read.
pub(crate) fn without_pixels(path: &str) -> bool {
    crate::model::is_model(path) || crate::cad::is_cad(path) || crate::occt::needs_engine(path) || crate::magick_addon::needs(path) || decode::is_pdf(path) || decode::is_encrypted(path)
}

/// Whether the name `path` is that of a TIFF.
pub(crate) fn tiff_name(path: &str) -> bool {
    crate::encode::Format::of_file(path) == Some(crate::encode::Format::Tiff)
}

/// The pages of the TIFF `file`, never reading it whole for that: on this computer only where its
/// directories are, elsewhere only its start (`HEAD`). `None` when that does not say, or where
/// there are only whole reads: counted when its thumbnail is made again, or it is opened.
async fn count_pages(op: &Store, file: &File) -> Option<u32> {
    if let Some(path) = op.local_file(&file.path).filter(|_| !op.gvfs(&file.path)) {
        return tokio::task::spawn_blocking(move || {
            use std::io::Read;
            let mut f = std::fs::File::open(&path).ok().filter(|f| f.metadata().is_ok_and(|m| m.is_file()))?;
            let mut head = Vec::new();
            f.by_ref().take(HEAD).read_to_end(&mut head).ok()?;
            let raw = !tiff_name(&crate::inside::real_name(&head, &path.to_string_lossy()));
            // One that does not read is not looked at again.
            Some(if raw { 1 } else { crate::tiff_file::pages(&mut f).map_or(1, |p| p.list.len() as u32) })
        })
        .await
        .ok()?;
    }
    if crate::video_read::whole_only(op) {
        return None;
    }
    let head = op.read_range(&file.path, 0, HEAD.min(file.size)).await.ok()?;
    crate::thumb_details::pages_in(&head, &file.path)
}

/// How much of a photo is read for its details when its thumbnail is already made.
pub(crate) const HEAD: u64 = 256 * 1024;

/// A video's or a sound's details: from the metadata the panel read already, else read as the
/// panel does (container and tracks, not the whole file) and kept for both. A phone on Windows
/// without partial reads would copy the whole video first: nothing then (the viewer reads it
/// when the video is opened). Without the video engine nothing is read either.
pub(crate) async fn video_info(op: &Store, base: &str, file: &File) -> Option<crate::thumb_details::Info> {
    let key = crate::video_read::meta_key(op, file).await;
    let (b, k) = (base.to_string(), key.clone());
    let saved = tokio::task::spawn_blocking(move || thumbcache::load_meta(&b, &k)).await.ok().flatten();
    let meta = match saved.as_deref().and_then(crate::meta::Meta::from_json) {
        Some(meta) => meta,
        None if crate::video_read::whole_only(op) || !crate::mpv_load::available() => return Some(Default::default()),
        None => {
            let meta = crate::video_read::video_meta(op, &file.path).await.ok().flatten()?;
            thumbcache::save_meta(base, &key, meta.to_json());
            meta
        }
    };
    let info = crate::thumb_details::Info::of_video(&meta);
    thumbcache::save_info(base, file, &info);
    Some(info)
}

/// From the disk cache, or the one a conversion just made for this file (saved to the cache now).
async fn cached(base: &str, file: &File) -> Option<ColorImage> {
    let (base, file) = (base.to_string(), file.clone());
    tokio::task::spawn_blocking(move || {
        let found = thumbcache::load(&base, &file).or_else(|| {
            let data = thumbcache::take(&file.path, file.size)?;
            thumbcache::save_data(&base, &file, data.clone());
            image::load_from_memory(&data).ok()
        });
        #[cfg(test)]
        if found.is_some() {
            let then = tests::AFTER_READ.lock().unwrap().take();
            then.into_iter().for_each(|f| f());
        }
        found
    })
    .await
    .ok()
    .flatten()
    .map(decode::to_color_image)
}

/// The thumbnail of `file` in the cache given to `send`, and what `send` said; `None` if there is
/// none. One read just before it was taken from the cache (Shift + F5, a photo saved) and sent
/// after `Msg::Forgotten` stayed on the screen: read again if any was forgotten meanwhile.
async fn send_cached(base: &str, file: &File, send: impl Fn(ColorImage) -> bool) -> Option<bool> {
    loop {
        let before = thumbcache::forgets();
        let img = cached(base, file).await?;
        if let Some(sent) = thumbcache::unless_forgotten(before, || send(img)) {
            return Some(sent);
        }
    }
}

/// Is the queue still the one of `generation` (same folder, source open)?
fn wanted(queue: &Mutex<ThumbQueue>, generation: u64) -> bool {
    let q = queue.lock().unwrap();
    q.generation == generation && !q.closed
}

/// Made from the file and saved in the cache. For a video `preview` was tried before (the
/// queue, `thumbnail`): tried again here it read the end of the file twice. `wanted` says, after
/// a wait for memory, whether the thumbnail is still wanted (the folder may have changed).
async fn generate(op: &Store, base: &str, file: File, wanted: impl Fn() -> bool) -> Result<ColorImage, String> {
    if decode::is_played(&file.path) {
        let img = video_still(op, &file.path, file.size, THUMB_SIDE).await?;
        let base = base.to_string();
        return tokio::task::spawn_blocking(move || {
            thumbcache::save(&base, &file, &img);
            decode::to_color_image(img)
        })
        .await
        .map_err(|e| e.to_string());
    }
    // Without the CAD engine a STEP, IGES or BREP gives no picture: not read for nothing, whole,
    // from a phone or a server (#71).
    if crate::occt::needs_engine(&file.path) {
        return Err(crate::occt::MISSING.into());
    }
    // The same for a file only the additional formats open, before they are downloaded (#389).
    if crate::magick_addon::needs(&file.path) {
        return Err(crate::decode::MAGICK_MISSING.into());
    }
    let picture = !crate::model::is_model(&file.path) && !crate::cad::is_cad(&file.path);
    // Given back once the thumbnail is made and its bytes are gone.
    let budget = reading(base);
    let _reading = budget.reserve(file.size).await;
    if !wanted() {
        return Err(NOT_WANTED.into());
    }
    // A PDF: its first page, drawn by the engine from its file, or from a copy of a phone's or a
    // server's within the same budget (#396).
    #[cfg(feature = "pdf")]
    if decode::is_pdf(&file.path) {
        return crate::loader::pdf_thumbnail(op, base, file).await;
    }
    if picture && let Some(img) = from_inside(op, base, &file).await {
        return Ok(img);
    }
    let read = async { if picture { read_picture(op, &file, thumb_memory::budget()).await } else { op.read(&file.path).await.map_err(|(_, detail)| not_tried(detail)) } };
    let bytes = unless_unwanted(op, read, &wanted).await?;
    #[cfg(test)]
    let _held = tests::Held::new(base, file.size);
    let (bytes, memory) = if picture {
        reserved(op, &file.path, bytes, thumb_memory::budget(), wanted).await?
    } else {
        let memory = thumb_memory::budget().reserve(model_memory(file.size)).await;
        if !wanted() {
            return Err(NOT_WANTED.into());
        }
        (bytes, Some(memory))
    };
    let base = base.to_string();
    let (op, local) = (op.clone(), crate::occt::local(op, &file.path));
    tokio::task::spawn_blocking(move || {
        // Given back when the thumbnail is made, or the decoder fails or panics.
        let memory = PicturesMemory::holding(thumb_memory::budget(), if picture { 0 } else { model_memory(file.size) }, memory);
        #[cfg(test)]
        let _made = tests::Held::new(&format!("{base}made"), file.size);
        let img = if crate::model::is_model(&file.path) {
            // The files next to it take as much, counted as each is read (audit 30/12, L30.8).
            let sibling = siblings_told(op, file.path.clone(), |size| memory.add(model_memory(size)));
            crate::occt::from_file_as(local, crate::occt_engine::Use::Thumbnail, || decode::model_picture_with(&bytes, &file.path, THUMB_SIDE, THUMB_SIDE * 3 / 4, &sibling))?
        } else if crate::cad::is_cad(&file.path) {
            let (missed, sibling) = (missed(&base), siblings_told(op, file.path.clone(), |_| ()));
            let sibling = crate::cad_text::remembering(&missed, &file.path, &sibling);
            // Its number and revision kept with it, for the line under it (#144).
            let info = |d: &crate::cad::Drawing| thumbcache::save_info(&base, &file, &crate::thumb_details::Info { drawing: d.summary.0.clone(), revision: d.summary.1.clone(), ..Default::default() });
            image::DynamicImage::ImageRgba8(drawing(&bytes, &file.path, &sibling, &memory, info)?)
        } else {
            let (img, own) = decode::thumbnail_sized(&bytes, &file.path, THUMB_SIDE)?;
            // The file is read now anyway: its details are kept with its thumbnail, for the line
            // under it (#139), so they never cost a read of their own.
            thumbcache::save_info(&base, &file, &crate::thumb_details::Info::of(&bytes, &file.path, (img.width(), img.height()), own));
            img
        };
        thumbcache::save(&base, &file, &img);
        Ok(decode::to_color_image(img))
    })
    .await
    .unwrap_or_else(|e| Err(not_tried(e)))
}

/// A phone's JPEG photo from the picture inside its start (`exif_thumb`, TD3): its first bytes
/// read, not the whole photo; `None` when it has none that can stand for it, and the photo is
/// read whole, as before.
async fn from_inside(op: &Store, base: &str, file: &File) -> Option<ColorImage> {
    if !matches!(op, Store::Mtp(_)) || file.size <= crate::exif_thumb::HEAD || !crate::exif_thumb::named(&file.path) {
        return None;
    }
    let head = op.read_range(&file.path, 0, crate::exif_thumb::HEAD).await.ok()?;
    let (base, file) = (base.to_string(), file.clone());
    tokio::task::spawn_blocking(move || {
        let (img, own) = crate::exif_thumb::from_head(&head, THUMB_SIDE)?;
        let img = if img.width().max(img.height()) > THUMB_SIDE { img.thumbnail(THUMB_SIDE, THUMB_SIDE) } else { img };
        log!("thumbnail of {}: the picture inside its first {} KB", file.path, head.len() >> 10);
        thumbcache::save_info(&base, &file, &crate::thumb_details::Info::of(&head, &file.path, (img.width(), img.height()), Some(own)));
        thumbcache::save(&base, &file, &img);
        Some(decode::to_color_image(img))
    })
    .await
    .ok()
    .flatten()
}

/// A drawing's thumbnail, with the memory of the pictures next to it reserved in `memory` as each
/// is read and held until the drawing is drawn (audit 8/12 V8.1): before, a drawing reserved
/// nothing, and as many as the workers (one per logical processor) each held up to a sheet of
/// pictures (`cad_image::MAX_BYTES`) two or three times. `info` gets the drawing before it is drawn.
fn drawing(bytes: &[u8], path: &str, sibling: crate::model::Sibling, memory: &PicturesMemory, info: impl FnOnce(&crate::cad::Drawing)) -> Result<image::RgbaImage, String> {
    let counted = |rel: &str| {
        let bytes = sibling(rel)?;
        if let Some(need) = crate::cad_image::memory(&bytes, rel) {
            memory.add(need);
        }
        Some(bytes)
    };
    let d = crate::cad::read_model(bytes, path, &counted)?;
    info(&d);
    decode::cad_render(&d, THUMB_SIDE, None)
}

/// The memory reserved for a model or a drawing and the files next to it, given back when it is
/// dropped: the bytes, and the reservations that hold them.
struct PicturesMemory<'a> {
    budget: &'a Budget,
    held: std::cell::RefCell<(u64, Vec<Reservation>)>,
}

impl<'a> PicturesMemory<'a> {
    #[cfg(test)]
    fn new(budget: &'a Budget) -> Self {
        Self::holding(budget, 0, None)
    }

    /// With `first`, already reserved for `need` bytes: given back too while it waits for more (`add`).
    fn holding(budget: &'a Budget, need: u64, first: Option<Reservation>) -> Self {
        PicturesMemory { budget, held: std::cell::RefCell::new((need, first.into_iter().collect())) }
    }

    /// `need` more, waiting while there is no room (on a thread that may block, as
    /// `thumb_memory::wait_for`). It waits holding nothing, then takes all it needs at once: two
    /// drawings each holding a part and waiting for more would wait for ever. Meanwhile the
    /// pictures already made stay in memory uncounted, as the bytes of a picture read before
    /// its wait (`reserved`). Outside the runtime, where it cannot wait, it goes on without.
    fn add(&self, need: u64) {
        let mut held = self.held.borrow_mut();
        if let Some(r) = self.budget.try_reserve(need) {
            held.0 = held.0.saturating_add(need);
            held.1.push(r);
            return;
        }
        let Ok(rt) = tokio::runtime::Handle::try_current() else { return };
        let all = held.0.saturating_add(need);
        log!("thumbnail of a model or a drawing: waits for {} MiB of memory for the files next to it", all >> 20);
        held.1.clear();
        let r = rt.block_on(self.budget.reserve(all));
        *held = (all, vec![r]);
    }
}

/// The memory that reading a model or a drawing of `size` bytes may take, reserved in #177's budget
/// (audit 30/12, N56.d1: as many were read together as the processors, each up to some 8 GB): the
/// formats that pack the most (3MF, a GLB with Draco) take some 60 times their file, and a small file
/// may unpack to 16 MiB (`model_3mf::may_unpack`).
// ponytail: one number for every format; an STL takes some 6 times its file, and waits for more
// memory than it needs. By format, if folders of large STLs prove slow.
fn model_memory(size: u64) -> u64 {
    size.saturating_mul(64).max(16 << 20)
}

/// The files read whole by the thumbnails at the same time, by the size listed: at most 1 GiB, a
/// larger one alone (audit 2.18). Before, every worker (one per logical processor on a disk) read
/// its whole file at once: a folder of scans or models of 1-2 GB each put up to 32 of them in
/// memory together. #177's budget, for the decoding, comes after it and never before. One for
/// each source (`base`): a big file of a server, read alone, held back the thumbnails of the
/// computer's folders too (audit 27/11 V.7).
fn reading(base: &str) -> Arc<Budget> {
    static READING: Mutex<Vec<(String, Arc<Budget>)>> = Mutex::new(Vec::new());
    let mut all = READING.lock().unwrap();
    if let Some((_, b)) = all.iter().find(|(b, _)| b == base) {
        return b.clone();
    }
    let budget = Arc::new(Budget::shared_by_reads(1 << 30));
    all.push((base.to_string(), budget.clone()));
    budget
}

/// The files next to drawings that the source `base` did not have (`cad_text::Missed`), shared
/// by the thumbnails of its drawings.
fn missed(base: &str) -> Arc<crate::cad_text::Missed> {
    static MISSED: Mutex<Vec<(String, Arc<crate::cad_text::Missed>)>> = Mutex::new(Vec::new());
    let mut all = MISSED.lock().unwrap();
    if let Some((_, m)) = all.iter().find(|(b, _)| b == base) {
        return m.clone();
    }
    let m = Arc::new(crate::cad_text::Missed::default());
    all.push((base.to_string(), m.clone()));
    m
}

/// `read`, left as soon as the thumbnail is no longer wanted (`wanted`, looked at every 100 ms):
/// a big file of a disk or a server is not read to its end for nothing (audit 27/11 V.7). Never
/// on a phone: a read let go half way left it answering nothing (26/11; V.1). Also the parts of a STEP
/// assembly (`loader::siblings`).
pub(crate) async fn unless_unwanted<T>(op: &Store, read: impl Future<Output = Result<T, String>>, wanted: &impl Fn() -> bool) -> Result<T, String> {
    if matches!(op, Store::Mtp(_)) {
        return read.await;
    }
    tokio::pin!(read);
    loop {
        tokio::select! {
            r = &mut read => return r,
            () = tokio::time::sleep(std::time::Duration::from_millis(100)) => if !wanted() {
                return Err(NOT_WANTED.into());
            },
        }
    }
}

/// A picture's bytes, unless it is too large for the memory (`thumb_memory::TOO_LARGE`): told
/// before decoding, from the bytes of a file up to `view_memory::ONCE` read at once, from the
/// start of a larger one when that holds its header, without reading the rest (Piero, 20 and
/// 21/11/2026).
async fn read_picture(op: &Store, file: &File, budget: &Budget) -> Result<Vec<u8>, String> {
    let path = &file.path;
    let too_large = |bytes: &[u8], size| thumb_memory::estimate_sized(bytes, size, path).over_half(bytes.len(), size, path, budget.ram());
    match crate::view_memory::read_unless_too_large(op, path, Some(file.size), too_large).await {
        Ok(bytes) => Ok(bytes),
        Err(NotRead::TooLarge(_)) => Err(thumb_memory::TOO_LARGE.into()),
        Err(NotRead::Failed((_, detail))) => Err(not_tried(detail)),
    }
}

/// A picture's bytes with the memory of its thumbnail reserved (`thumb_memory`), waiting while
/// there is no room. From a local disk the bytes are not kept while waiting, but read again once
/// there is room; from a phone or a server (2 to 4 workers) they are kept, not asked for twice.
/// After a wait, a thumbnail no longer `wanted` is not made: the new folder's would wait for it.
/// One `over_half` the RAM is not made at all (`thumb_memory::TOO_LARGE`).
async fn reserved(op: &Store, path: &str, bytes: Vec<u8>, budget: &Budget, wanted: impl Fn() -> bool) -> Result<(Vec<u8>, Option<Reservation>), String> {
    let name = path.to_string();
    let (bytes, need) = tokio::task::spawn_blocking(move || {
        let need = thumb_memory::estimate(&bytes, &name);
        (bytes, need)
    })
    .await
    .map_err(not_tried)?;
    if budget.too_large(need) {
        log!("thumbnail of {path}: not made, {} MiB is over half the RAM", need >> 20);
        return Err(thumb_memory::TOO_LARGE.into());
    }
    if let Some(memory) = budget.try_reserve(need) {
        return Ok((bytes, Some(memory)));
    }
    log!("thumbnail of {path}: waits for {} MiB of memory", need >> 20);
    let local = matches!(op, Store::Dal(_));
    let kept = (!local).then_some(bytes);
    let memory = Some(budget.reserve(need).await);
    if !wanted() {
        return Err(NOT_WANTED.into());
    }
    let bytes = match kept {
        Some(bytes) => bytes,
        None => op.read(path).await.map_err(|(_, detail)| not_tried(detail))?,
    };
    Ok((bytes, memory))
}

/// A thumbnail of a folder no longer open, given up after its wait for memory (never shown: its
/// generation is an old one).
pub(crate) const NOT_WANTED: &str = "thumbnail no longer wanted";

/// Before the error of a thumbnail whose picture never reached its decoder, or whose decoding
/// was cut short: a file not read (a busy phone, a server gone), a task stopped. It says nothing
/// of whether the picture opens (`slideshow::thumb_says_unreadable`).
pub(crate) const NOT_TRIED: &str = "thumbnail: picture not tried: ";

fn not_tried(detail: impl std::fmt::Display) -> String {
    format!("{NOT_TRIED}{detail}")
}

/// Compares the saved thumbnails with the current folders, read again with the same listing that
/// created them (so size and date have the same format). File gone: thumbnail deleted. File
/// changed: thumbnail redone, on a phone deleted; one saved with a phone's date as before #335
/// kept under the new key. When in doubt nothing is deleted: a folder that no longer exists
/// could be an unmounted disk, a network error means the source is unreachable.
/// Known limit: an empty mount point (disk unplugged) exists, so thumbnails saved directly
/// inside it would be deleted; those in subfolders would not.
// ponytail: one folder at a time; in parallel if it turns out too long on slow FTP
pub(crate) async fn maintain(op: &Store, base: &str) {
    let saved = {
        let base = base.to_string();
        tokio::task::spawn_blocking(move || thumbcache::entries(&base)).await.unwrap_or_default()
    };
    let mut by_dir: BTreeMap<String, Vec<File>> = BTreeMap::new();
    for f in saved {
        by_dir.entry(source::parent(&f.path)).or_default().push(f);
    }
    for (dir, saved) in by_dir {
        let listing = match op.check_dir(&dir).await {
            Ok(()) => op.list(&dir).await,
            Err(e) => Err(e),
        };
        let listing = match listing {
            Ok(l) => l,
            Err((source::NOT_FOUND, _)) => continue,
            Err(_) => return,
        };
        // Android's trashed files too: listed apart, their thumbnails show in the trash (audit 2.29).
        let current: HashMap<&str, &File> = listing.files.iter().chain(&listing.trashed).map(|f| (f.path.as_str(), f)).collect();
        for old in saved {
            match current.get(old.path.as_str()) {
                None => thumbcache::delete(base, &old.path),
                // A phone's date saved under the key it had before #335, the computer's zone
                // unchanged: the same file, its thumbnail kept under the new key.
                Some(f) if f.size == old.size && thumbcache::old_phone_key(&f.modified).as_deref() == Some(old.modified.as_str()) => {
                    thumbcache::rekey(base, &old.path, &old.modified, &f.modified);
                }
                // A phone's file is read whole for its thumbnail: not here, for every file of a
                // folder, but when it is shown (after a change of time zone, all of them).
                Some(f) if (f.size != old.size || f.modified != old.modified) && matches!(op, Store::Mtp(_)) => thumbcache::delete(base, &old.path),
                Some(f) if f.size != old.size || f.modified != old.modified => {
                    let _ = thumbnail(op, base, (*f).clone()).await;
                }
                Some(_) => {}
            }
        }
    }
}

#[cfg(test)]
mod td3_live;
#[cfg(test)]
mod td3_phone;

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// What the next thumbnail read from the cache does before it goes on, once: a test in a process
    /// of its own (`own_folder`) holds it there.
    pub(crate) static AFTER_READ: Mutex<Option<Box<dyn FnOnce() + Send>>> = Mutex::new(None);

    /// The files the thumbnails of a test (its own `base`) hold in memory, by their listed size:
    /// after every change, the bytes and the files held at that moment.
    pub(super) static HELD: Mutex<Vec<(String, u64, usize)>> = Mutex::new(Vec::new());

    /// A file's bytes held by `generate`, from its read to the end of its thumbnail.
    pub(super) struct Held {
        base: String,
        size: u64,
    }

    impl Held {
        pub(super) fn new(base: &str, size: u64) -> Self {
            Self::change(base, |(bytes, files)| (bytes + size, files + 1));
            Held { base: base.to_string(), size }
        }

        fn change(base: &str, f: impl Fn((u64, usize)) -> (u64, usize)) {
            let mut held = HELD.lock().unwrap();
            let now = held.iter().rev().find(|h| h.0 == base).map_or((0, 0), |h| (h.1, h.2));
            let (bytes, files) = f(now);
            held.push((base.to_string(), bytes, files));
        }
    }

    impl Drop for Held {
        fn drop(&mut self) {
            Self::change(&self.base, |(bytes, files)| (bytes - self.size, files - 1));
        }
    }

    /// A worker counted among those with nothing to do (`ThumbQueue::at_rest`), until dropped.
    pub(super) struct Idle<'a>(&'a Mutex<ThumbQueue>);

    impl<'a> Idle<'a> {
        pub(super) fn new(queue: &'a Mutex<ThumbQueue>) -> Self {
            queue.lock().unwrap().idle += 1;
            Idle(queue)
        }
    }

    impl Drop for Idle<'_> {
        fn drop(&mut self) {
            self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).idle -= 1;
        }
    }

    /// Polls `fut` until it is in the line for the memory of `budget`: it must go on waiting there.
    async fn still_waiting<F: std::future::Future + Unpin>(fut: &mut F, budget: &Budget) {
        let wait = crate::test_wait::Wait::new();
        while budget.waiting() == 0 {
            assert!(futures_util::poll!(&mut *fut).is_pending());
            wait.check(|| "the thumbnail waiting for memory".into());
            std::thread::sleep(std::time::Duration::from_millis(1));
            tokio::task::yield_now().await;
        }
        for _ in 0..10 {
            assert!(futures_util::poll!(&mut *fut).is_pending());
            tokio::task::yield_now().await;
        }
    }

    /// With room, the bytes read are used at once. Without, the thumbnail waits; from a local
    /// disk its bytes are read again once there is room (the file changed meanwhile: the new
    /// ones), and a thumbnail no longer wanted after its wait is given up. One over half the RAM
    /// is not made.
    #[test]
    fn memory_reserved_before_decoding() {
        let dir = std::env::temp_dir().join(format!("thumb-memory-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        std::fs::write(dir.join("a.png"), b"first").unwrap();
        let budget = Budget::new(1 << 30);
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(async {
            let (bytes, memory) = reserved(&op, "a.png", b"first".to_vec(), &budget, || true).await.unwrap();
            assert_eq!(bytes, b"first");
            drop(memory.unwrap());

            let all = budget.try_reserve(u64::MAX).unwrap();
            let mut waiting = Box::pin(reserved(&op, "a.png", b"first".to_vec(), &budget, || true));
            still_waiting(&mut waiting, &budget).await;
            std::fs::write(dir.join("a.png"), b"second").unwrap();
            drop(all);
            let (bytes, memory) = waiting.await.unwrap();
            assert_eq!(bytes, b"second");
            drop(memory);

            let all = budget.try_reserve(u64::MAX).unwrap();
            let mut stale = Box::pin(reserved(&op, "a.png", b"first".to_vec(), &budget, || false));
            still_waiting(&mut stale, &budget).await;
            drop(all);
            assert_eq!(stale.await.unwrap_err(), NOT_WANTED);
            assert!(budget.try_reserve(u64::MAX).is_some(), "given back");

            // Over half the RAM (here 400 MiB; the file, unread, is estimated at 512 MiB and more):
            // not made, nothing reserved.
            let small = Budget::new(100 << 20);
            assert_eq!(reserved(&op, "a.png", b"first".to_vec(), &small, || true).await.unwrap_err(), thumb_memory::TOO_LARGE);
            assert!(small.try_reserve(100 << 20).is_some());
        });
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The thumbnail of a RAW of 230 MB too large for the memory (bytes at random, as `huge.cr3`):
    /// refused from the start of the file (it is over `view_memory::ONCE`), the rest never read
    /// (Piero, 20/11/2026).
    #[test]
    fn too_large_told_from_the_start() {
        let dir = std::env::temp_dir().join(format!("thumb-head-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let size = 230 << 20;
        // Shorter than listed: only its start may be read, and on Windows 230 MB take their room.
        std::fs::write(dir.join("huge.cr3"), vec![0; 2 * crate::view_memory::HEAD as usize]).unwrap();
        let file = File { path: "huge.cr3".into(), size, modified: String::new() };
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        source::BYTES_READ.with(|n| n.set(0));
        // 2 GiB to share, out of 8 GiB of RAM: 16.6 GB needed.
        let r = rt.block_on(read_picture(&op, &file, &Budget::new(2 << 30)));
        assert_eq!(r.unwrap_err(), thumb_memory::TOO_LARGE);
        assert_eq!(source::BYTES_READ.with(std::cell::Cell::get), crate::view_memory::HEAD);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Audit 16/12, D1: a link to `/dev/zero` or a FIFO named as a picture, listed with size 0,
    /// gives its thumbnail and the viewer an error at once. Before, both read it whole:
    /// `/dev/zero` until the memory ran out, the FIFO waiting for ever (its worker held): each is
    /// left when it goes on (`store_tests::ended`).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_device_or_a_fifo_named_as_a_picture_gives_no_thumbnail() {
        let dir = std::env::temp_dir().join(format!("thumb-not-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::source::store_tests::not_files(&dir);
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        use crate::source::store_tests::ended;
        // What went wrong, said after the runtime is let go: a panic inside it would wait for
        // the read held by the FIFO.
        let wrong = |what: String, ended: Option<bool>| match ended {
            Some(true) => None,
            Some(false) => Some(format!("{what}: read")),
            None => Some(format!("{what}: did not end")),
        };
        let wrongs = rt.block_on(async {
            let mut wrongs = Vec::new();
            for name in ["zero.jpg", "fifo.jpg"] {
                let file = File { path: name.into(), size: 0, modified: String::new() };
                let thumbnail = ended(read_picture(&op, &file, &Budget::new(2 << 30))).await;
                wrongs.push(wrong(format!("{name}, thumbnail"), thumbnail.map(|r| r.is_err())));
                let viewer = ended(crate::view_memory::read(&op, name, Some(&file), crate::view_memory::Use::View, false)).await;
                wrongs.push(wrong(format!("{name}, viewer"), viewer.map(|r| r.is_err())));
            }
            wrongs.into_iter().flatten().collect::<Vec<_>>()
        });
        crate::source::store_tests::let_go(&dir.join("fifo.jpg"), rt);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(wrongs.is_empty(), "{wrongs:#?}");
    }

    /// Audit 2.18: the thumbnail workers never hold more than 1 GiB of whole files at once (by the
    /// size listed); one larger than that is made alone. Small pictures listed as 400 MiB and 2 GiB
    /// files, so that nothing near that much is read: eight made at once.
    #[test]
    fn audit_2_18_bytes_of_the_files_read_at_once() {
        let dir = std::env::temp_dir().join(format!("thumb-reading-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbImage::new(2000, 2000).save(dir.join("0.png")).unwrap();
        for i in 1..8 {
            std::fs::copy(dir.join("0.png"), dir.join(format!("{i}.png"))).unwrap();
        }
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let base = "test-audit-2-18://";
        let listed = |i: u64| File { path: format!("{i}.png"), size: if i == 7 { 2 << 30 } else { 400 << 20 }, modified: i.to_string() };
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(8).enable_time().build().unwrap();
        let made = rt.block_on(futures_util::future::join_all((0..8).map(|i| generate(&op, base, listed(i), || true))));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(made.iter().all(Result::is_ok), "{:?}", made.iter().filter_map(|r| r.as_ref().err()).collect::<Vec<_>>());
        let held: Vec<(u64, usize)> = HELD.lock().unwrap().iter().filter(|h| h.0 == base).map(|h| (h.1 >> 20, h.2)).collect();
        let most = held.iter().map(|h| h.1).max();
        let over: Vec<_> = held.iter().filter(|(mib, files)| *files > 1 && *mib > 1024).collect();
        assert!(over.is_empty(), "more than 1 GiB held by several files at once (MiB, files): {over:?}");
        assert!(most.is_some_and(|n| n >= 2), "never two at once: {held:?}");
    }

    /// Audit 30/12, N01.d1: the files read whole for their details count among those read at once too,
    /// and one over half of the memory is not read. Made-up TIFFs, the size after the start read, listed
    /// as 600 MiB and as more than any RAM.
    #[test]
    #[cfg_attr(windows, ignore = "the app without a screen not tried on Windows yet")]
    fn files_read_whole_for_their_details_take_turns() {
        if crate::audit_family_1::own_folder("thumb_queue::tests::files_read_whole_for_their_details_take_turns") {
            return;
        }
        let mut tiff = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(40, 10).write_to(&mut tiff, image::ImageFormat::Tiff).unwrap();
        let mut far = tiff.into_inner();
        let first = u32::from_le_bytes(far[4..8].try_into().unwrap()) as usize;
        let directory = far[first..].to_vec();
        far.resize(600_000, 0);
        far[4..8].copy_from_slice(&600_000u32.to_le_bytes());
        far.extend_from_slice(&directory);
        let base = "test-details-whole://";
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build().unwrap();
        rt.block_on(async {
            let op = opendal::Operator::new(opendal::services::Memory::default()).unwrap();
            let listed = |i: u64| File { path: format!("{i}.tif"), size: if i == 3 { 1 << 60 } else { 600 << 20 }, modified: i.to_string() };
            for i in 0..4 {
                op.write(&listed(i).path, far.clone()).await.unwrap();
                thumbcache::save(base, &listed(i), &image::DynamicImage::new_rgb8(40, 20));
            }
            assert!(thumbcache::written(crate::test_wait::limit(60)));
            let store = Store::Dal(op);
            let files: Vec<File> = (0..4).map(listed).collect();
            futures_util::future::join_all(files.iter().map(|f| file_info(&store, base, f, Read::Whole))).await;
        });
        let held: Vec<(u64, usize)> = HELD.lock().unwrap().iter().filter(|h| h.0 == base).map(|h| (h.1 >> 20, h.2)).collect();
        assert_eq!(held.iter().filter(|h| h.1 == 1 && h.0 == 600).count(), 3, "each of the three read once: {held:?}");
        assert!(held.iter().all(|h| h.1 <= 1 && h.0 <= 600), "together, or the one too large read: {held:?}");
    }

    /// Audit 30/12, N56.d1: a model takes many times its file while it is read, and nothing of it was
    /// counted: a folder of large ones had as many read together as the processors. Four made-up
    /// ones of a triangle, listed as 250 MiB (all four within the 1 GiB of the files read at once):
    /// what one needs is over half of what the thumbnails may take, so never two at the same time.
    #[test]
    fn large_models_are_not_read_together() {
        let dir = crate::test_folders::Scratch::new("thumb-models");
        for i in 0..4 {
            std::fs::write(dir.join(format!("{i}.obj")), "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
        }
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let base = "test-models-n56-d1://";
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_time().build().unwrap();
        let listed = |i: u32| File { path: format!("{i}.obj"), size: 250 << 20, modified: i.to_string() };
        let made = rt.block_on(futures_util::future::join_all((0..4).map(|i| generate(&op, base, listed(i), || true))));
        assert!(made.iter().all(Result::is_ok), "{:?}", made.iter().filter_map(|r| r.as_ref().err()).collect::<Vec<_>>());
        let together = HELD.lock().unwrap().iter().filter(|h| h.0 == format!("{base}made")).map(|h| h.2).max();
        // One, but on a computer with more than 128 GB.
        let fit = (thumb_memory::ram() / 4 / ((250 * 64) << 20)).max(1) as usize;
        assert!(together.is_some_and(|n| n <= fit), "{together:?} read together");
        assert!(model_memory(1) >= 16 << 20 && model_memory(250 << 20) == (250 * 64) << 20 && model_memory(u64::MAX) == u64::MAX);
    }

    /// Audit 2.29 (c): the thumbnails of files in Android's trash (in `listing.trashed`, not in
    /// `files`) are kept by the upkeep of the cache, as those of the folder.
    #[test]
    fn audit_2_29_c_thumbnails_of_android_trash_kept() {
        let dir = std::env::temp_dir().join(format!("thumb-trashed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("d")).unwrap();
        std::fs::write(dir.join("d/b.jpg"), b"b").unwrap();
        std::fs::write(dir.join("d/.trashed-1794410026-a.jpg"), b"a").unwrap();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let base = "test-audit-2-29-c://";
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let listing = rt.block_on(op.list("d/")).unwrap();
        assert_eq!(listing.trashed.len(), 1);
        // The cache writes in a thread of its own: what was sent is in once `forget` is done.
        let settled = || {
            let (tx, rx) = std::sync::mpsc::channel();
            thumbcache::forget(base, Vec::new(), move || { let _ = tx.send(()); });
            rx.recv_timeout(std::time::Duration::from_secs(60)).expect("the cache did not write");
        };
        let img = image::DynamicImage::new_rgb8(4, 4);
        for f in listing.files.iter().chain(&listing.trashed) {
            thumbcache::save(base, f, &img);
        }
        settled();
        rt.block_on(maintain(&op, base));
        settled();
        let mut kept: Vec<String> = thumbcache::entries(base).into_iter().map(|f| f.path).collect();
        kept.sort();
        for f in listing.files.iter().chain(&listing.trashed) {
            thumbcache::delete(base, &f.path);
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(kept, ["d/.trashed-1794410026-a.jpg", "d/b.jpg"]);
    }

    /// Audit V.7 (27/11): the cap on the files read whole at once for the thumbnails (2.18) was
    /// one for the whole program: a file over 1 GiB on a server, read alone, held back every
    /// other thumbnail, those of the computer's folders too. Each source has its own. The big
    /// file here is listed as 2 GiB and held, its reading reserved, before anything of it is read.
    #[test]
    fn a_big_file_of_one_source_holds_no_other_back() {
        use std::time::Instant;
        let dir = std::env::temp_dir().join(format!("thumb-v7-sources-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbImage::new(64, 48).save(dir.join("a.png")).unwrap();
        let size = std::fs::metadata(dir.join("a.png")).unwrap().len();
        let op = Store::Dal(opendal::Operator::new(opendal::services::Fs::default().root(&dir.to_string_lossy())).unwrap());
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build().unwrap();
        let (inside, reserved) = std::sync::mpsc::channel();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let big = File { path: "a.png".into(), size: 2 << 30, modified: "v7-big".into() };
        let server = op.clone();
        let held = rt.spawn(async move {
            let wait = Mutex::new(wait);
            let wanted = move || {
                let _ = inside.send(());
                let _ = wait.lock().unwrap().recv();
                true
            };
            generate(&server, "test-v7-server://", big, wanted).await
        });
        reserved.recv_timeout(crate::test_wait::limit(60)).expect("the big file's reading reserved");
        let t = Instant::now();
        // The big one is held until `go` is dropped, however long the small one takes.
        let small = File { path: "a.png".into(), size, modified: "v7-small".into() };
        let other = rt.block_on(async { tokio::time::timeout(crate::test_wait::limit(60), generate(&op, "test-v7-disk://", small, || true)).await });
        let took = t.elapsed();
        drop(go);
        let _ = rt.block_on(held);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(other.as_ref().is_ok_and(Result::is_ok), "the thumbnail of another source waited {took:?}: {other:?}");
    }

    /// Audit V.7 (27/11): a thumbnail no longer wanted (another folder opened) was read to its
    /// end: a big file of a server held the thumbnails back for minutes. A disk's or a server's
    /// read is left as soon as the thumbnail is no longer wanted (a phone's never: a read let go
    /// half way leaves it answering nothing, V.1). The test server sends one piece of this file and
    /// no other: read on, it would never end (audit P.3).
    #[test]
    fn a_read_no_longer_wanted_is_left() {
        let (target, seen) = crate::ftp::tests::fake::start();
        let op = Store::Ftp(crate::ftp::Server::shared(target));
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let file = File { path: "slow/a.png".into(), size: 1 << 20, modified: "v7-slow".into() };
        seen.steps.give();
        // No longer wanted once the first piece came and the second is on its way.
        let wanted = || !seen.steps.held();
        let left = rt.block_on(async { tokio::time::timeout(crate::test_wait::limit(60), generate(&op, "test-v7-slow://", file, wanted)).await });
        let r = left.expect("read on after the thumbnail was no longer wanted");
        assert_eq!(r.err().as_deref(), Some(NOT_WANTED));
    }

    /// A DXF with one place of each of the pictures `names`.
    fn drawing_of(names: &[&str]) -> Vec<u8> {
        use acadrust::entities::{EntityType, RasterImage};
        use acadrust::objects::{ImageDefinition, ObjectType};
        let mut doc = acadrust::CadDocument::new();
        for (i, name) in names.iter().enumerate() {
            let h = doc.allocate_handle();
            let mut def = ImageDefinition::new(*name);
            def.handle = h;
            doc.objects.insert(h, ObjectType::ImageDefinition(def));
            let mut r = RasterImage::new(name, acadrust::types::Vector3::new(i as f64 * 20.0, 0.0, 0.0), 10.0, 10.0);
            r.definition_handle = Some(h);
            doc.add_entity(EntityType::RasterImage(r)).unwrap();
        }
        acadrust::DxfWriter::new(&doc).write_to_vec().unwrap()
    }

    /// C30b.1: the fonts of a drawing are read for its thumbnail too, by all the workers together:
    /// one made on purpose (68 KB, 1000 characters over one zone) took 60 MB for each of them.
    #[test]
    fn c30b_1_the_fonts_of_a_thumbnail() {
        use crate::cad::heavy_tests::{font, styled};
        let (font, reads) = (font(1000, 60_000), std::cell::Cell::new(0));
        let next = |n: &str| {
            reads.set(reads.get() + usize::from(n == "big.shx"));
            (n == "big.shx").then(|| font.clone())
        };
        let file = styled(&["big.shx".into(), "./big.shx".into()]);
        let budget = Budget::new(1 << 30);
        let (r, held) = crate::test_alloc::peak(|| drawing(file.as_bytes(), "a.dxf", &next, &PicturesMemory::new(&budget), |_| {}).map(|_| ()));
        assert_eq!((r, reads.get()), (Ok(()), 1));
        assert!(held < 8 << 20, "{} MB held", held >> 20);
    }

    /// Audit 8/12 V8.1: the thumbnail of a drawing reserved no memory for the pictures next to
    /// it, so as many drawings as the workers each held a sheet of them. Three pictures: while
    /// the drawing is drawn, the memory of each (`cad_image::memory`) is reserved; then given back.
    #[test]
    fn v8_1_pictures_of_a_drawing_reserved_until_drawn() {
        const MIB: u64 = 1 << 20;
        let names = ["a.png", "b.png", "c.png"];
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(1024, 768, image::Rgba([20, 120, 220, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let sibling = |n: &str| names.contains(&n).then(|| png.clone());
        let one = crate::cad_image::memory(&png, "a.png").expect("a picture");
        assert!(one >= 1024 * 768 * 16, "{one} bytes for a picture of 1024 x 768");
        let budget = Budget::new(1 << 30);
        let total = budget.free();
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let _rt = rt.enter();
        let mut seen = None;
        let img = drawing(&drawing_of(&names), "a.dxf", &sibling, &PicturesMemory::new(&budget), |_| seen = Some(budget.free())).unwrap();
        assert_eq!(img.width().max(img.height()), THUMB_SIDE);
        let reserved = u64::from(total - seen.unwrap()) * MIB;
        assert!(reserved >= 3 * one, "{} MiB reserved for three pictures of {} MiB each", reserved / MIB, one / MIB);
        assert_eq!(budget.free(), total, "given back once drawn");
    }

    /// Audit 8/12 V8.1: a drawing that needs more for its pictures than there is room for waits
    /// holding none of it, then takes it all: two drawings each holding a part and waiting for
    /// more would wait for ever.
    #[test]
    fn v8_1_a_drawing_waits_for_more_holding_nothing() {
        const MIB: u64 = 1 << 20;
        let budget = Budget::new(100 * MIB);
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let other = budget.try_reserve(60 * MIB).unwrap();
        std::thread::scope(|s| {
            let waiting = s.spawn(|| {
                let _rt = rt.enter();
                let memory = PicturesMemory::new(&budget);
                memory.add(30 * MIB);
                memory.add(30 * MIB);
                memory
            });
            let wait = crate::test_wait::Wait::new();
            while budget.waiting() == 0 && !wait.over() {
                std::thread::yield_now();
            }
            let seen = (budget.waiting(), waiting.is_finished(), budget.free());
            // Room before any assert: a failed one would wait for the thread for ever.
            drop(other);
            let memory = waiting.join().unwrap();
            assert_eq!(seen, (1, false, 40), "waiting for 60 MiB, its first 30 given back");
            assert_eq!(budget.free(), 40, "60 MiB held once there is room");
            drop(memory);
        });
        assert_eq!(budget.free(), 100);
    }

    /// Audit of 9/12 (Windows log): a closed queue (its loader dropped, another folder or source
    /// open) makes none of the slow videos it still held; an old loader's workers went on making
    /// the left folder's videos, holding the SLOW places.
    #[test]
    fn a_closed_queue_makes_no_slow_video() {
        let _one = crate::video_read::SLOW_TESTS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let op = Store::Dal(opendal::Operator::new(opendal::services::Memory::default()).unwrap());
        let video = |i: usize| (i, File { path: format!("{i}.mp4"), size: 10, modified: String::new() });
        let queue = Mutex::new(ThumbQueue { slow: (0..3).map(|i| (i, video(i))).collect(), closed: true, ..Default::default() });
        let sent = std::sync::atomic::AtomicUsize::new(0);
        let send = |_, _, _| {
            sent.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            true
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        assert!(rt.block_on(make_slow(&op, "memory-closed/", &queue, &send, None)));
        assert_eq!(sent.load(std::sync::atomic::Ordering::SeqCst), 0, "videos made for a closed queue");
    }

    /// The log says when a folder's thumbnails are asked for: at its first queue with files, not
    /// at the empty one of `next_generation`, nor at the queues after it.
    #[test]
    fn thumbnails_asked_once_a_generation() {
        let files = || vec![File { path: "a.png".into(), size: 1, modified: String::new() }; 2];
        let mut q = ThumbQueue::default();
        q.replace(5, Vec::new(), files);
        assert!(!q.first_asked(5, &[]) && q.first_asked(5, &[0, 1]));
        q.replace(5, vec![0, 1], files);
        assert!(!q.first_asked(5, &[1]));
        assert!(q.first_asked(6, &[0]) && !q.first_asked(6, &[]));
    }

    /// Windows log of 9/12: 817 searches of the preview inside a video for the 109 files of a
    /// NAS folder, up to 13 for one file. Every rewrite of the queue puts back the videos not
    /// shown yet: one whose preview is being searched is not taken again meanwhile; the pictures
    /// after it are.
    #[test]
    fn a_video_whose_preview_is_searched_is_not_taken_again() {
        let file = |path: &str| File { path: path.into(), size: 10, modified: String::new() };
        let files = || vec![file("a.mp4"), file("b.png")];
        let mut q = ThumbQueue::default();
        q.replace(1, vec![0, 1], files);
        assert_eq!(q.take().map(|t| t.2.0), Some(0));
        q.replace(1, vec![0, 1], files);
        assert_eq!(q.take().map(|t| t.2.0), Some(1), "the video taken again while its preview is searched");
        // Searched: a queue after puts it back as before.
        q.previewed(1, 0);
        q.replace(1, vec![0, 1], files);
        assert_eq!(q.take().map(|t| t.2.0), Some(0));
    }

    /// Audit of 9/12: a rewrite of the queue while videos' previews were searched (a click, an
    /// arrow, a scroll as the thumbnails of a slow folder start) numbered the queue from 0 again;
    /// a video found without a preview then went among the slow ones waiting with its number of
    /// the queue before, in place of another one, which was never made (its cell spinning).
    #[test]
    fn a_rewrite_during_previews_loses_no_video() {
        let files = || (0..4).map(|i| File { path: format!("{i}.mp4"), size: 10, modified: String::new() }).collect();
        let mut q = ThumbQueue::default();
        q.replace(1, vec![0, 1, 2, 3], files);
        let first: Vec<_> = (0..2).map(|_| q.take().unwrap()).collect();
        q.replace(1, vec![0, 1, 2, 3], files);
        let after: Vec<_> = (0..2).map(|_| q.take().unwrap()).collect();
        // Found without a preview, in any order: every one waits for its turn.
        for (generation, at, (index, file)) in after.into_iter().chain(first) {
            q.wait_slow(generation, at, index, file);
        }
        let waiting: Vec<usize> = q.slow.values().map(|(i, _)| *i).collect();
        assert_eq!(waiting, [0, 1, 2, 3], "a video lost among the slow ones waiting, or out of order");
    }

    /// Audit of 9/12: a slow video being made (about 40 s) was taken again by a queue written
    /// meanwhile, as the grid still waited for it, and made a second time, holding one of the two
    /// SLOW places. Nor is it put back among those waiting by a worker that took it before. Once
    /// made, a queue after puts it back as before.
    #[test]
    fn a_video_being_made_is_not_made_again() {
        let file = |path: &str| File { path: path.into(), size: 10, modified: String::new() };
        let files = || vec![file("a.mp4"), file("b.png")];
        let mut q = ThumbQueue::default();
        q.replace(1, vec![0, 1], files);
        let (generation, at, (index, video)) = q.take().unwrap();
        q.wait_slow(generation, at, index, video.clone());
        assert_eq!(q.next_slow().map(|n| (n.0, n.1.0)), Some((1, 0)));
        q.replace(1, vec![0, 1], files);
        assert_eq!(q.take().map(|t| t.2.0), Some(1), "the video taken again while it is made");
        q.wait_slow(generation, at + 5, index, video.clone());
        assert!(q.slow.is_empty(), "the video put back among those waiting while it is made");
        q.slow_made(1, 0);
        q.replace(1, vec![0, 1], files);
        assert_eq!(q.take().map(|t| t.2.0), Some(0));
    }

    /// A slow video found without a preview leaves `previewing` as it starts waiting, in one step:
    /// a queue written after it puts it back once (`slow` is emptied by a rewrite), not twice.
    #[test]
    fn a_slow_video_waiting_is_in_the_queue_once() {
        let files = || vec![File { path: "a.mp4".into(), size: 10, modified: String::new() }];
        let mut q = ThumbQueue::default();
        q.replace(1, vec![0], files);
        let (generation, at, (index, video)) = q.take().unwrap();
        q.wait_slow(generation, at, index, video.clone());
        q.wait_slow(generation, at + 1, index, video);
        assert_eq!(q.slow.len(), 1, "the same video waiting twice");
        q.replace(1, vec![0], files);
        assert_eq!(q.take().map(|t| t.2.0), Some(0), "the video waiting lost by a rewrite");
    }
}
